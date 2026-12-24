//! The security services: the `entity` user provider of the security
//! extension, and the services it defines.
//!
//! Upstream: none

#![expect(
    clippy::disallowed_types,
    reason = "the kernel and its services are shared (Arc)"
)]

use std::sync::Arc;

use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use php2rs_doctrine_dbal::ParameterTypes;
use php2rs_doctrine_doctrinebundle::DoctrineBundle;
use php2rs_doctrine_orm::exception::from_dbal;
use php2rs_doctrine_orm::run_now::run_now;
use symfony_config::composer::set_installed_versions;
use symfony_dependency_injection::class_metadata::ClassMetadata;
use symfony_dependency_injection::kernel::{BundleInterface as _, KernelInterface as _};
use symfony_dependency_injection::service_object::initialize_lazy_object;
use symfony_dependency_injection::{ContainerBuilder, Definition, Reference};
use symfony_doctrine_bridge::form::values::ObjectManagerObject;
use symfony_security_bundle::dependency_injection::SecurityExtension;
use symfony_security_bundle::services::{ServiceObject, user_provider_of};
use symfony_security_core::authentication::remember_me::TokenProviderInterface;

use crate::orm_fixtures::{self, POST};
use crate::test_kernel::{TestKernel, get};

const TOKEN_PROVIDER: &str =
    "Symfony\\Bridge\\Doctrine\\Security\\RememberMe\\DoctrineTokenProvider";

#[test]
fn security_extension_gets_the_entity_provider() {
    set_installed_versions([("symfony/security-bundle", Some("8.1.9.0"))]);
    let mut container = ContainerBuilder::new();
    container
        .set_parameter("kernel.debug", Value::Bool(false))
        .unwrap();
    let security = Arc::new(SecurityExtension::new());
    container.register_extension(Arc::clone(&security) as _);
    DoctrineBundle::new().build(&mut container).unwrap();

    container
        .load_from_extension(
            "security",
            Some(php_array![
                "providers" => php_array![
                    "users" => php_array![
                        "entity" => php_array!["class" => POST, "property" => "title"],
                    ],
                ],
                "firewalls" => php_array!["main" => php_array!["security" => false]],
            ]),
        )
        .unwrap();
    let configs = container.get_extension_config("security");
    container
        .get_extension("security")
        .unwrap()
        .load(&configs, &mut container)
        .unwrap();

    let definition = container
        .get_definition("security.user.provider.concrete.users")
        .unwrap();
    assert_eq!(
        definition.parent().as_deref(),
        Some("doctrine.orm.security.user.provider")
    );
    assert_eq!(
        definition.arguments().values().cloned().collect::<Vec<_>>(),
        [Value::from(POST), Value::from("title"), Value::Null]
    );
}

#[test]
fn services_load_users_and_tokens() {
    let kernel = TestKernel::functional_kernel(
        |classes| {
            for class in [
                "Symfony\\Bridge\\Doctrine\\Security\\User\\EntityUserProvider",
                TOKEN_PROVIDER,
            ] {
                classes.add_class(ClassMetadata::class(class));
            }
        },
        |container| {
            container.load_from_extension(
                "framework",
                Some(php_array![
                    "secret" => "F00",
                    "http_method_override" => false,
                    "handle_all_throwables" => true,
                ]),
            )?;
            container.load_from_extension(
                "doctrine",
                Some(php_array![
                    "dbal" => php_array![
                        "driver" => "pdo_sqlite",
                        "memory" => true,
                        "schema_manager_factory" => "doctrine.dbal.default_schema_manager_factory",
                    ],
                    "orm" => php_array![
                        "mappings" => php_array![
                            "PostFixtures" => php_array![
                                "type" => "attribute",
                                "dir" => orm_fixtures::path("tests/ArgumentResolver/Fixtures"),
                                "prefix" => "Doctrine\\Bundle\\DoctrineBundle\\Tests\\ArgumentResolver\\Fixtures",
                            ],
                        ],
                    ],
                ]),
            )?;
            container.register("logger", Some("Psr\\Log\\NullLogger"))?;
            let provider = container.set_definition(
                "test.users",
                Definition::child("doctrine.orm.security.user.provider"),
            )?;
            provider.set_public(true);
            for argument in [Value::from(POST), Value::from("title"), Value::Null] {
                provider.add_argument(argument);
            }
            container
                .register("test.tokens", Some(TOKEN_PROVIDER))?
                .add_argument(Reference::new("doctrine.dbal.default_connection"))
                .set_public(true);
            Ok(())
        },
    )
    .boot();
    let container = kernel.get_container().unwrap();

    let em =
        initialize_lazy_object(&get(&container, "doctrine.orm.default_entity_manager")).unwrap();
    let em = ObjectManagerObject::entity_manager_of(&em).unwrap();
    run_now(async {
        for sql in [
            "CREATE TABLE posts (id INTEGER NOT NULL, title VARCHAR(255) NOT NULL, PRIMARY KEY(id))",
            "INSERT INTO posts (id, title) VALUES (7, 'alice')",
            "CREATE TABLE rememberme_token (series VARCHAR(88), value VARCHAR(88), lastUsed DATETIME, class VARCHAR(100), username VARCHAR(200))",
            "INSERT INTO rememberme_token VALUES ('s', 'v', '2026-01-02 03:04:05', '', 'alice')",
        ] {
            em.get_connection()
                .execute_statement(sql, &PhpArray::new(), &ParameterTypes::new())
                .await
                .map_err(|e| from_dbal(&e))?;
        }
        Ok(())
    })
    .unwrap();

    let users = user_provider_of(&get(&container, "test.users")).unwrap();
    assert!(users.supports_class(POST));
    let user = users.load_user_by_identifier("alice").unwrap();
    assert_eq!(user.class(), POST);
    let error = users.load_user_by_identifier("bob").unwrap_err();
    assert_eq!(error.message, "User \"bob\" not found.");

    let tokens = ServiceObject::<dyn TokenProviderInterface>::of(&get(&container, "test.tokens"));
    let token = tokens.unwrap().load_token_by_series("s").unwrap();
    assert_eq!(token.get_user_identifier(), "alice");
    kernel.shutdown().unwrap();
}

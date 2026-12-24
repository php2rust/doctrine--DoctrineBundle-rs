//! The schema listeners of `config/orm.php` in a booted kernel: the ORM's
//! schema gets the tables of the cache pool, the lock store, the session
//! handler and the remember-me token provider.
//!
//! Upstream: none

use php2rs_compatibility_tools::value::php_array;
use php2rs_doctrine_orm::entity_manager_interface::entity_manager_of;
use php2rs_doctrine_orm::tools::SchemaTool;
use symfony_dependency_injection::class_metadata::ClassMetadata;
use symfony_dependency_injection::exception::Result;
use symfony_dependency_injection::kernel::KernelInterface as _;
use symfony_dependency_injection::service_object::initialize_lazy_object;
use symfony_dependency_injection::{ContainerBuilder, Reference};
use symfony_doctrine_bridge::form::values::ObjectManagerObject;
use symfony_doctrine_bridge::schema_listener::PdoSessionHandlerSchemaListener;

use crate::orm_fixtures;
use crate::test_kernel::{TestKernel, get};

const LOCK_STORE: &str = "Symfony\\Component\\Lock\\PersistingStoreInterface";
const STORE_FACTORY: &str = "Symfony\\Component\\Lock\\Store\\StoreFactory";
const CACHE_ADAPTER: &str = "Symfony\\Component\\Cache\\Adapter\\DoctrineDbalAdapter";
const REMEMBER_ME_HANDLER: &str =
    "Symfony\\Component\\Security\\Http\\RememberMe\\PersistentRememberMeHandler";
const USER_PROVIDER: &str = "Symfony\\Bridge\\Doctrine\\Security\\User\\EntityUserProvider";
const TOKEN_PROVIDER: &str =
    "Symfony\\Bridge\\Doctrine\\Security\\RememberMe\\DoctrineTokenProvider";

/// The names of `tables` that the ORM's schema has, in a kernel whose
/// container `configure` completes.
fn tables(
    configure: impl Fn(&mut ContainerBuilder) -> Result<()> + Send + Sync + 'static,
) -> Vec<String> {
    let kernel = TestKernel::functional_kernel(
        |classes| {
            for class in [
                STORE_FACTORY,
                CACHE_ADAPTER,
                REMEMBER_ME_HANDLER,
                TOKEN_PROVIDER,
                USER_PROVIDER,
                PdoSessionHandlerSchemaListener::CLASS,
            ] {
                if classes.class(class).is_none() {
                    classes.add_class(ClassMetadata::class(class));
                }
            }
            if classes.class(LOCK_STORE).is_none() {
                classes.add_class(ClassMetadata::interface(LOCK_STORE));
            }
        },
        move |container| {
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
            configure(container)
        },
    )
    .boot();
    let container = kernel.get_container().unwrap();
    let em = get(&container, "doctrine.orm.default_entity_manager");
    let em = initialize_lazy_object(&em).unwrap();
    let em = entity_manager_of(ObjectManagerObject::manager_of(&em).unwrap()).unwrap();
    let schema = SchemaTool::new(&em).get_schema_from_metadata(&[]).unwrap();
    let tables = ["cache_items", "lock_keys", "sessions", "rememberme_token"]
        .into_iter()
        .filter(|table| schema.has_table(table))
        .map(str::to_owned)
        .collect();
    kernel.shutdown().unwrap();
    tables
}

#[test]
fn cache_pool_on_the_connection_has_its_table() {
    let tables = tables(|container| {
        container
            .register("test.pool", Some(CACHE_ADAPTER))?
            .set_arguments(php_array![Reference::new("database_connection")])
            .set_public(true);
        Ok(())
    });
    assert_eq!(tables, ["cache_items"]);
}

/// The definitions of `FrameworkExtension::registerLockConfiguration()`.
#[cfg(feature = "lock")]
#[test]
fn lock_store_on_the_connection_has_its_table() {
    use php2rs_compatibility_tools::value::{PhpArray, Value};

    let tables = tables(|container| {
        for (id, connection) in [
            (
                ".lock.default.store.dbal",
                Value::from(Reference::new("database_connection")),
            ),
            (".lock.default.store.memory", Value::from("in-memory")),
        ] {
            container
                .register(id, Some(LOCK_STORE))?
                .set_factory(php_array![STORE_FACTORY, "createStore"])
                .set_arguments(php_array![connection])
                .add_tag("lock.store", PhpArray::new());
        }
        Ok(())
    });
    assert_eq!(tables, ["lock_keys"]);
}

#[cfg(feature = "session")]
#[expect(
    clippy::disallowed_types,
    reason = "the kernel and its services are shared (Arc)"
)]
mod session {
    use std::sync::Arc;

    use php2rs_compatibility_tools::value::Value;
    use symfony_http_foundation::php_session::SessionHandler;
    use symfony_http_foundation::session::storage::handler::pdo_session_handler::{
        self, Options, PdoOrDsn, PdoSessionHandler,
    };
    use symfony_http_foundation::session::storage::handler::strict_session_handler::{
        self, StrictSessionHandler,
    };
    use symfony_http_foundation::session_object::SessionHandlerObject;

    use super::*;

    /// Registers the service `session.handler` of `class` that `new` makes.
    fn tables_with(
        class: &'static str,
        new: impl Fn() -> Value + Clone + Send + Sync + 'static,
    ) -> Vec<String> {
        tables(move |container| {
            let new = new.clone();
            let mut classes = (*container.class_registry()).clone();
            classes.add_class(ClassMetadata::class(class).with_constructor(move |_| Ok(new())));
            container.set_class_registry(Arc::new(classes));
            container
                .register("session.handler", Some(class))?
                .set_public(true);
            Ok(())
        })
    }

    /// The handler has a database of its own: its table is not the
    /// connection's.
    #[test]
    fn handler_on_another_database_has_no_table() {
        let tables = tables_with(pdo_session_handler::CLASS, || {
            let dsn = PdoOrDsn::Dsn("sqlite::memory:".to_owned());
            let handler = PdoSessionHandler::new(dsn, Options::default()).unwrap();
            SessionHandlerObject::value(Arc::new(handler))
        });
        assert_eq!(tables, Vec::<String>::new());
    }

    #[test]
    fn another_handler_is_skipped() {
        let tables = tables_with(strict_session_handler::CLASS, || {
            let handler = StrictSessionHandler::new(Arc::new(SessionHandler)).unwrap();
            SessionHandlerObject::value(Arc::new(handler))
        });
        assert_eq!(tables, Vec::<String>::new());
    }
}

#[cfg(feature = "security-bundle")]
#[expect(
    clippy::disallowed_types,
    reason = "the kernel and its services are shared (Arc)"
)]
mod security {
    use std::sync::Arc;

    use php2rs_compatibility_tools::value::{PhpArray, php_array};
    use symfony_dependency_injection::Reference;
    use symfony_dependency_injection::class_metadata::ClassRegistry;
    use symfony_security_bundle::services;

    use super::{REMEMBER_ME_HANDLER, TOKEN_PROVIDER, USER_PROVIDER, tables};

    #[test]
    fn remember_me_token_provider_has_its_table() {
        let tables = tables(|container| {
            let mut constructors = ClassRegistry::new();
            services::register_classes(&mut constructors);
            let mut classes = (*container.class_registry()).clone();
            classes.adopt_implementations(&constructors);
            container.set_class_registry(Arc::new(classes));

            container
                .register("test.tokens", Some(TOKEN_PROVIDER))?
                .set_arguments(php_array![Reference::new("database_connection")]);
            container
                .register("test.users", Some(USER_PROVIDER))?
                .set_arguments(php_array![Reference::new("doctrine"), "App\\User", "name"]);
            container
                .register("test.remember_me", Some(REMEMBER_ME_HANDLER))?
                .set_arguments(php_array![
                    Reference::new("test.tokens"),
                    Reference::new("test.users"),
                    Reference::new("request_stack"),
                    PhpArray::new()
                ])
                .add_tag("security.remember_me_handler", PhpArray::new());
            Ok(())
        });
        assert_eq!(tables, ["rememberme_token"]);
    }
}

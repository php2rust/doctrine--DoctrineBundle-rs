//! `ServiceRepositoryTest`: an entity's custom repository class, a
//! generic `EntityRepository` and a `ServiceEntityRepository` service, in
//! a container that `FrameworkExtension` and `DoctrineExtension` load
//! ([`extensions_container`]) with `ServiceRepositoryCompilerPass`.
//!
//! `TestCustomServiceRepoRepository` is declared with its Rust
//! constructor (`parent::__construct($registry,
//! TestCustomServiceRepoEntity::class)`), as PHP autoloads it. The
//! repositories are compared by the ORM repository they are.
//!
//! Upstream: doctrine/doctrine-bundle tests/ServiceRepositoryTest.php

#![expect(
    clippy::disallowed_types,
    reason = "the builder is shared (Arc), as a lazy proxy needs it"
)]

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Value, php_array};
use php2rs_doctrine_doctrinebundle::dependency_injection::compiler::{
    RegisterDbalTypePass, ServiceRepositoryCompilerPass,
};
use php2rs_doctrine_doctrinebundle::repository::{ServiceEntityRepository, repository_of};
use php2rs_doctrine_doctrinebundle::services::registry::registry_of;
use symfony_dependency_injection::alias::Alias;
use symfony_dependency_injection::compiler::{Pass, PassType};
use symfony_dependency_injection::service_object::initialize_lazy_object;
use symfony_dependency_injection::{ClassMetadata, ClassRegistry, InvalidBehavior, loader};
use symfony_doctrine_bridge::form::values::ObjectManagerObject;

use crate::orm_fixtures;
use crate::test_kernel::extensions_container;

/// `TestCustomClassRepoEntity::class`.
const TEST_CUSTOM_CLASS_REPO_ENTITY: &str =
    "Fixtures\\Bundles\\RepositoryServiceBundle\\Entity\\TestCustomClassRepoEntity";

/// `TestCustomServiceRepoEntity::class`.
const TEST_CUSTOM_SERVICE_REPO_ENTITY: &str =
    "Fixtures\\Bundles\\RepositoryServiceBundle\\Entity\\TestCustomServiceRepoEntity";

/// `TestDefaultRepoEntity::class`.
const TEST_DEFAULT_REPO_ENTITY: &str =
    "Fixtures\\Bundles\\RepositoryServiceBundle\\Entity\\TestDefaultRepoEntity";

/// `TestCustomClassRepoRepository::class`.
const TEST_CUSTOM_CLASS_REPO_REPOSITORY: &str =
    "Fixtures\\Bundles\\RepositoryServiceBundle\\Repository\\TestCustomClassRepoRepository";

/// `TestCustomServiceRepoRepository::class`.
const TEST_CUSTOM_SERVICE_REPO_REPOSITORY: &str =
    "Fixtures\\Bundles\\RepositoryServiceBundle\\Repository\\TestCustomServiceRepoRepository";

/// `EntityRepository::class`.
const ENTITY_REPOSITORY: &str = "Doctrine\\ORM\\EntityRepository";

/// `TestCustomServiceRepoRepository`, with its Rust constructor
/// (`parent::__construct($registry, TestCustomServiceRepoEntity::class)`).
fn declare_test_custom_service_repo_repository(registry: &mut ClassRegistry) {
    let class = registry
        .class(TEST_CUSTOM_SERVICE_REPO_REPOSITORY)
        .map_or_else(
            || ClassMetadata::class(TEST_CUSTOM_SERVICE_REPO_REPOSITORY),
            |class| (*class).clone(),
        )
        .with_constructor(|arguments| {
            let registry = arguments.values().next().cloned().unwrap_or_default();
            let registry = registry_of(&registry).expect("a ManagerRegistry");
            Ok(Value::new_object(ServiceEntityRepository::with_class(
                registry,
                TEST_CUSTOM_SERVICE_REPO_ENTITY,
                TEST_CUSTOM_SERVICE_REPO_REPOSITORY,
            )))
        });
    registry.add_class(class);
}

#[test]
fn testRepositoryServiceWiring() {
    let mut container = extensions_container(
        php_array!["RepositoryServiceBundle" => "Fixtures\\Bundles\\RepositoryServiceBundle\\RepositoryServiceBundle"],
        true,
        declare_test_custom_service_repo_repository,
        php_array![
            "http_method_override" => false,
            "php_errors" => php_array!["log" => true],
            "handle_all_throwables" => true,
        ],
        php_array![
            "dbal" => php_array![
                "driver" => "pdo_sqlite",
                "charset" => "UTF8",
                "schema_manager_factory" => "doctrine.dbal.default_schema_manager_factory",
            ],
            "orm" => php_array![
                "mappings" => php_array![
                    "RepositoryServiceBundle" => php_array![
                        "type" => "attribute",
                        "dir" => orm_fixtures::path("tests/DependencyInjection/Fixtures/Bundles/RepositoryServiceBundle/Entity"),
                        "prefix" => "Fixtures\\Bundles\\RepositoryServiceBundle\\Entity",
                    ],
                ],
            ],
        ],
    );

    let def = container
        .register(
            TEST_CUSTOM_SERVICE_REPO_REPOSITORY,
            Some(TEST_CUSTOM_SERVICE_REPO_REPOSITORY),
        )
        .unwrap();
    def.set_public(false);

    def.set_autowired(true);
    def.set_autoconfigured(true);

    // create a public alias, so we can use it below for testing
    container
        .set_alias(
            &format!("test_alias__{TEST_CUSTOM_SERVICE_REPO_REPOSITORY}"),
            Alias::new(TEST_CUSTOM_SERVICE_REPO_REPOSITORY, true),
        )
        .unwrap();

    container
        .add_compiler_pass(
            Pass::new(ServiceRepositoryCompilerPass),
            PassType::BeforeOptimization,
            0,
        )
        .unwrap();
    container
        .add_compiler_pass(
            Pass::new(RegisterDbalTypePass),
            PassType::BeforeOptimization,
            -10,
        )
        .unwrap();
    container.compile(false).unwrap();

    let shared = loader::shared(container);
    loader::lock(&shared).set_shared(Arc::downgrade(&shared));
    let get = |id: &str| -> Value {
        loader::lock(&shared)
            .get(id, InvalidBehavior::Exception)
            .unwrap_or_else(|e| panic!("{id}: {}: {}", e.class(), e.message()))
            .unwrap_or_else(|| panic!("{id} is not set"))
    };

    let em = ObjectManagerObject::entity_manager_of(
        &initialize_lazy_object(&get("doctrine.orm.default_entity_manager")).unwrap(),
    )
    .unwrap();

    // traditional custom class repository
    let custom_class_repo = em.get_repository(TEST_CUSTOM_CLASS_REPO_ENTITY).unwrap();
    assert!(custom_class_repo.instance_of(TEST_CUSTOM_CLASS_REPO_REPOSITORY));
    // a smoke test, trying some methods
    assert_eq!(
        custom_class_repo.get_class_name(),
        TEST_CUSTOM_CLASS_REPO_ENTITY
    );
    custom_class_repo.create_query_builder("tc", None).unwrap();

    // generic EntityRepository
    let generic_repository = em.get_repository(TEST_DEFAULT_REPO_ENTITY).unwrap();
    assert!(generic_repository.instance_of(ENTITY_REPOSITORY));
    assert!(Arc::ptr_eq(
        &generic_repository,
        &em.get_repository(TEST_DEFAULT_REPO_ENTITY).unwrap()
    ));
    // a smoke test, trying one of the methods
    assert_eq!(
        generic_repository.get_class_name(),
        TEST_DEFAULT_REPO_ENTITY
    );

    // custom service repository
    let custom_service_repo = em.get_repository(TEST_CUSTOM_SERVICE_REPO_ENTITY).unwrap();
    let service = repository_of(&get(&format!(
        "test_alias__{TEST_CUSTOM_SERVICE_REPO_REPOSITORY}"
    )))
    .expect("an EntityRepository")
    .unwrap();
    assert!(Arc::ptr_eq(&custom_service_repo, &service));
    // a smoke test, trying some methods
    assert_eq!(
        custom_service_repo.get_class_name(),
        TEST_CUSTOM_SERVICE_REPO_ENTITY
    );
    custom_service_repo
        .create_query_builder("tc", None)
        .unwrap();
}

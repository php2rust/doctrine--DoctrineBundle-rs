//! `ServiceRepositoryTest`: the repositories of a container that
//! `FrameworkExtension` and `DoctrineExtension` load
//! ([`extensions_container`]), with `TestCustomServiceRepoRepository`
//! (tests/DependencyInjection/Fixtures/Bundles/RepositoryServiceBundle/Repository)
//! a service.
//!
//! Upstream: doctrine/doctrine-bundle tests/ServiceRepositoryTest.php

#![expect(
    clippy::disallowed_types,
    reason = "the container shares the repositories (Arc)"
)]

use std::sync::Arc;

use doctrine_bundle::dependency_injection::compiler::{
    RegisterDbalTypePass, ServiceRepositoryCompilerPass,
};
use doctrine_bundle::repository::{ServiceEntityRepository, repository_of};
use doctrine_bundle::services::registry::registry_of;
use php_value::{Key, Value, php_array};
use php2rust_doctrine_orm::entity_manager_interface::entity_manager_of;
use symfony_dependency_injection::alias::Alias;
use symfony_dependency_injection::class_metadata::{ClassMetadata, ClassRegistry};
use symfony_dependency_injection::compiler::{Pass, PassType};
use symfony_dependency_injection::container_interface::InvalidBehavior;
use symfony_dependency_injection::service_object::initialize_lazy_object;
use symfony_dependency_injection::{Error, ErrorKind};
use symfony_doctrine_bridge::form::values::ObjectManagerObject;

use crate::orm_fixtures;
use crate::test_kernel::extensions_container;

/// `RepositoryServiceBundle::class`.
const REPOSITORY_SERVICE_BUNDLE: &str =
    "Fixtures\\Bundles\\RepositoryServiceBundle\\RepositoryServiceBundle";

/// `TestCustomClassRepoEntity::class`.
const TEST_CUSTOM_CLASS_REPO_ENTITY: &str =
    "Fixtures\\Bundles\\RepositoryServiceBundle\\Entity\\TestCustomClassRepoEntity";

/// `TestCustomClassRepoRepository::class`.
const TEST_CUSTOM_CLASS_REPO_REPOSITORY: &str =
    "Fixtures\\Bundles\\RepositoryServiceBundle\\Repository\\TestCustomClassRepoRepository";

/// `TestDefaultRepoEntity::class`.
const TEST_DEFAULT_REPO_ENTITY: &str =
    "Fixtures\\Bundles\\RepositoryServiceBundle\\Entity\\TestDefaultRepoEntity";

/// `TestCustomServiceRepoEntity::class`.
const TEST_CUSTOM_SERVICE_REPO_ENTITY: &str =
    "Fixtures\\Bundles\\RepositoryServiceBundle\\Entity\\TestCustomServiceRepoEntity";

/// `TestCustomServiceRepoRepository::class`.
const TEST_CUSTOM_SERVICE_REPO_REPOSITORY: &str =
    "Fixtures\\Bundles\\RepositoryServiceBundle\\Repository\\TestCustomServiceRepoRepository";

/// `EntityRepository::class`.
const ENTITY_REPOSITORY: &str = "Doctrine\\ORM\\EntityRepository";

/// `TestCustomServiceRepoRepository::__construct(ManagerRegistry $registry)`:
/// `parent::__construct($registry, TestCustomServiceRepoEntity::class)`.
fn test_custom_service_repo_repository(registry: &mut ClassRegistry) {
    let class = registry
        .class(TEST_CUSTOM_SERVICE_REPO_REPOSITORY)
        .map_or_else(
            || ClassMetadata::class(TEST_CUSTOM_SERVICE_REPO_REPOSITORY),
            |class| (*class).clone(),
        )
        .with_constructor(|arguments| {
            let registry = arguments
                .get(&Key::Int(0))
                .and_then(registry_of)
                .ok_or_else(|| {
                    Error::new(
                        ErrorKind::Other("TypeError".to_owned()),
                        format!("{TEST_CUSTOM_SERVICE_REPO_REPOSITORY}::__construct(): Argument #1 ($registry) must be of type Doctrine\\Persistence\\ManagerRegistry"),
                    )
                })?;
            Ok(Value::Object(Arc::new(ServiceEntityRepository::with_class(
                registry,
                TEST_CUSTOM_SERVICE_REPO_ENTITY,
                TEST_CUSTOM_SERVICE_REPO_REPOSITORY,
            ))))
        });
    registry.add_class(class);
}

#[test]
fn testRepositoryServiceWiring() {
    let mut container = extensions_container(
        php_array!["RepositoryServiceBundle" => REPOSITORY_SERVICE_BUNDLE],
        true,
        test_custom_service_repo_repository,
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
    // create a public alias, so we can use it below for testing
    container
        .set_alias(
            &format!("test_alias__{TEST_CUSTOM_SERVICE_REPO_REPOSITORY}"),
            Alias::new(TEST_CUSTOM_SERVICE_REPO_REPOSITORY, true),
        )
        .unwrap();

    def.set_autowired(true);
    def.set_autoconfigured(true);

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

    let em = container
        .get("doctrine.orm.default_entity_manager", InvalidBehavior::Exception)
        .unwrap()
        .unwrap();
    let em = initialize_lazy_object(&em).unwrap();
    let em = entity_manager_of(ObjectManagerObject::manager_of(&em).unwrap()).unwrap();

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
    assert_eq!(generic_repository.get_class_name(), TEST_DEFAULT_REPO_ENTITY);

    // custom service repository
    let custom_service_repo = em.get_repository(TEST_CUSTOM_SERVICE_REPO_ENTITY).unwrap();
    let service = container
        .get(
            &format!("test_alias__{TEST_CUSTOM_SERVICE_REPO_REPOSITORY}"),
            InvalidBehavior::Exception,
        )
        .unwrap()
        .unwrap();
    assert!(Arc::ptr_eq(
        &custom_service_repo,
        &repository_of(&service).unwrap().unwrap()
    ));
    // a smoke test, trying some methods
    assert_eq!(
        custom_service_repo.get_class_name(),
        TEST_CUSTOM_SERVICE_REPO_ENTITY
    );
    custom_service_repo
        .create_query_builder("tc", None)
        .unwrap();
}

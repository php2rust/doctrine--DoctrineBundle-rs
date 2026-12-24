//! `ServiceEntityRepositoryTest`, with the fixture entity `Article`
//! (recorded: `data/orm_fixtures.json`).
//!
//! `VerifyDeprecations`: `expectDeprecationWithIdentifier()` enables the
//! tracking of deprecations and checks, at the end of the test, that the
//! deprecation was triggered; `expectNoDeprecationWithIdentifier()` that
//! it was not.
//!
//! Upstream: doctrine/doctrine-bundle tests/Repository/ServiceEntityRepositoryTest.php
//! Upstream: doctrine/doctrine-bundle tests/Repository/Fixtures/Article.php

#![expect(
    clippy::disallowed_types,
    reason = "the registry, the repository and the test share the entity manager (Arc)"
)]

use std::sync::Arc;

use php2rs_compatibility_tools::value::value::same_object;
use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_doctrine_dbal::{DriverManager, LockMode};
use php2rs_doctrine_doctrinebundle::deprecations;
use php2rs_doctrine_doctrinebundle::repository::ServiceEntityRepository;
use php2rs_doctrine_orm::configuration::Configuration;
use php2rs_doctrine_orm::entity_manager::EntityManager;
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rs_doctrine_orm::mapping::ClassMetadata;
use php2rs_doctrine_orm::mapping::driver::AttributeDriver;
use php2rs_doctrine_orm::object::{EntityObject, construct};
use php2rs_doctrine_orm::run_now::run_now;
use php2rs_doctrine_orm::tools::SchemaTool;
use php2rs_doctrine_persistence::{ManagerRegistry, ObjectManager};

use crate::orm_fixtures::{self, ARTICLE};
use crate::stub_entity_manager::{StubEntityManager, StubManagerRegistry};

/// `TestEntity::class` (no such class).
const TEST_ENTITY: &str = "Doctrine\\Bundle\\DoctrineBundle\\Tests\\Repository\\TestEntity";

/// The deprecation of `find($id, null)`.
const NULL_LOCK_MODE: &str = "https://github.com/doctrine/DoctrineBundle/pull/2284";

/// `expectDeprecationWithIdentifier($identifier)`, checked by `then`.
fn expect_deprecation_with_identifier(identifier: &str, then: impl FnOnce()) {
    deprecations::enable_tracking_deprecations();
    let before = deprecations::count(identifier);
    then();
    assert!(
        deprecations::count(identifier) > before,
        "Expected deprecation with identifier \"{identifier}\" was not triggered"
    );
}

/// `expectNoDeprecationWithIdentifier($identifier)`, checked by `then`.
fn expect_no_deprecation_with_identifier(identifier: &str, then: impl FnOnce()) {
    deprecations::enable_tracking_deprecations();
    let before = deprecations::count(identifier);
    then();
    assert_eq!(
        deprecations::count(identifier),
        before,
        "Unexpected deprecation with identifier \"{identifier}\" was triggered"
    );
}

#[test]
fn testConstructorThrowsExceptionWhenNoManagerFound() {
    let registry = StubManagerRegistry::registry(None);
    let repo = ServiceEntityRepository::new(registry, TEST_ENTITY);
    let error = repo.get_class_name().unwrap_err();
    assert_eq!(error.class, "LogicException");
    assert_eq!(
        error.message.to_string_lossy(),
        "Could not find the entity manager for class \"Doctrine\\Bundle\\DoctrineBundle\\Tests\\Repository\\TestEntity\". Check your Doctrine configuration to make sure it is configured to load this entity’s metadata."
    );
}

#[test]
fn testFindTriggersDeprecationWhenPassingNullAsLockMode() {
    expect_deprecation_with_identifier(NULL_LOCK_MODE, || {
        let repo = ServiceEntityRepository::new(create_registry(), TEST_ENTITY);

        assert!(
            run_now(repo.find_with_lock(Value::Int(1), None, None))
                .unwrap()
                .is_none()
        );
    });
}

#[test]
fn testFindDoesNotTriggerDeprecationWhenOmittingLockMode() {
    expect_no_deprecation_with_identifier(NULL_LOCK_MODE, || {
        let repo = ServiceEntityRepository::new(create_registry(), TEST_ENTITY);

        assert!(run_now(repo.find(Value::Int(1))).unwrap().is_none());
        assert!(
            run_now(repo.find_with_lock(Value::Int(1), Some(LockMode::None), None))
                .unwrap()
                .is_none()
        );
    });
}

/// `createRegistry()`.
fn create_registry() -> Arc<dyn ManagerRegistry> {
    let em = StubEntityManager::new(|_| Ok(Arc::new(ClassMetadata::new(TEST_ENTITY, None, None))));

    let em: Arc<dyn ObjectManager> = em;
    StubManagerRegistry::registry(Some(em))
}

#[test]
fn testFindDoesNotRefreshAManagedEntity() {
    // `property_exists(EntityRepository::class, '_entityName')` is ORM 2's
    orm_fixtures::declare();

    let config = Configuration::new();
    config.set_metadata_driver_impl(Arc::new(
        AttributeDriver::new(vec![orm_fixtures::path("tests/Repository/Fixtures")], true).unwrap(),
    ));
    config.enable_native_lazy_objects(true).unwrap();

    let mut params = PhpArray::new();
    params.insert("driver", Value::string("pdo_sqlite"));
    params.insert("memory", Value::Bool(true));
    let connection = Arc::new(DriverManager::get_connection(params, None).unwrap());
    let em = EntityManager::create(connection, config, None).unwrap();
    let em_interface: Arc<dyn EntityManagerInterface> = em.clone();
    run_now(
        SchemaTool::new(&em_interface)
            .create_schema(&[em_interface.get_class_metadata(ARTICLE).unwrap()]),
    )
    .unwrap();

    let article = construct(ARTICLE, &[Value::Int(1), Value::string("Original title")]).unwrap();
    em_interface.persist(&article).unwrap();
    run_now(em_interface.flush()).unwrap();

    let entity = article.downcast_ref::<EntityObject>().unwrap();
    assert!(
        entity
            .assign("title", Value::string("Changed title"))
            .unwrap()
    );

    let manager: Arc<dyn ObjectManager> = em;
    let registry = StubManagerRegistry::registry(Some(manager));

    let repository = ServiceEntityRepository::new(registry, ARTICLE);

    let found = run_now(repository.find(Value::Int(1))).unwrap().unwrap();
    assert!(same_object(&article, &found));
    assert_eq!(
        entity.read("title").unwrap(),
        Some(Value::string("Changed title"))
    );
}

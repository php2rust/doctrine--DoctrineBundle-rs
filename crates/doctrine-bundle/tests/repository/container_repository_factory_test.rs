//! `ContainerRepositoryFactoryTest`, with the fixtures `StubRepository`
//! and `StubServiceRepository` (classes that extend `EntityRepository`,
//! the second implementing `ServiceEntityRepositoryInterface`).
//!
//! `new StubRepository($em, $metadata)` and `createStub(EntityRepository::class)`
//! are the ORM's `EntityRepository` of that class, as the container holds
//! it ([`RepositoryObject`]).
//!
//! Upstream: doctrine/doctrine-bundle tests/Repository/ContainerRepositoryFactoryTest.php
//! Upstream: doctrine/doctrine-bundle tests/Repository/Fixtures/StubRepository.php
//! Upstream: doctrine/doctrine-bundle tests/Repository/Fixtures/StubServiceRepository.php

#![expect(
    clippy::disallowed_types,
    reason = "the factory, the container and the test share the repositories (Arc)"
)]

use std::collections::HashMap;
use std::sync::Arc;

use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::{PhpArray, PhpObject, Thrown, Value};
use php2rs_doctrine_doctrinebundle::repository::{
    ContainerRepositoryFactory, RepositoryObject, SERVICE_ENTITY_REPOSITORY_INTERFACE,
};
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rs_doctrine_orm::entity_repository::EntityRepository;
use php2rs_doctrine_orm::mapping::ClassMetadata;
use php2rs_doctrine_orm::repository::RepositoryFactory;
use php2rs_doctrine_persistence::php_reflection::{ClassInfo, register_class};
use symfony_dependency_injection::Container;

use crate::stub_entity_manager::StubEntityManager;

/// `StubRepository::class`.
const STUB_REPOSITORY: &str =
    "Doctrine\\Bundle\\DoctrineBundle\\Tests\\Repository\\Fixtures\\StubRepository";

/// `StubServiceRepository::class`.
const STUB_SERVICE_REPOSITORY: &str =
    "Doctrine\\Bundle\\DoctrineBundle\\Tests\\Repository\\Fixtures\\StubServiceRepository";

/// `EntityRepository::class`.
const ENTITY_REPOSITORY: &str = "Doctrine\\ORM\\EntityRepository";

/// The fixture classes.
fn fixtures() {
    register_class(ClassInfo::class(STUB_REPOSITORY).extends(ENTITY_REPOSITORY));
    register_class(
        ClassInfo::class(STUB_SERVICE_REPOSITORY)
            .extends(ENTITY_REPOSITORY)
            .implements(SERVICE_ENTITY_REPOSITORY_INTERFACE),
    );
}

/// `createContainer($services)`.
fn create_container(services: Vec<(&str, Value)>) -> Arc<Container> {
    let container = Container::new(None);

    for (id, service) in services {
        container.set(id, Some(service)).unwrap();
    }

    container
}

/// `createEntityManager($entityRepositoryClasses)`.
fn create_entity_manager(
    entity_repository_classes: &[(&str, Option<&str>)],
) -> Arc<dyn EntityManagerInterface> {
    fixtures();
    let mut class_metadatas = HashMap::new();
    for &(entity_class, entity_repository_class) in entity_repository_classes {
        let metadata = ClassMetadata::new(entity_class, None, None);
        metadata.write().custom_repository_class_name = entity_repository_class.map(str::to_owned);

        class_metadatas.insert(entity_class.to_owned(), Arc::new(metadata));
    }

    StubEntityManager::new(move |class| {
        Ok(Arc::clone(
            class_metadatas
                .get(class)
                .unwrap_or_else(|| panic!("no metadata for {class}")),
        ))
    })
}

/// `new $class($em, new ClassMetadata($entityClass))`.
fn new_repository(
    class: &str,
    em: &Arc<dyn EntityManagerInterface>,
    entity_class: &str,
) -> Arc<EntityRepository> {
    Arc::new(EntityRepository::with_class(
        em,
        Arc::new(ClassMetadata::new(entity_class, None, None)),
        class.to_owned(),
    ))
}

/// `expectException(RuntimeException::class)` and `expectExceptionMessage($message)`.
fn assert_runtime_exception<T>(result: Result<T, Thrown>, message: &str) {
    let Err(error) = result else {
        panic!("RuntimeException expected");
    };
    assert_eq!(error.class, "RuntimeException");
    assert_eq!(error.message.to_string_lossy(), message);
}

#[test]
fn testGetRepositoryReturnsService() {
    let em = create_entity_manager(&[("Foo\\CoolEntity", Some("my_repo"))]);
    let repo = new_repository(STUB_REPOSITORY, &em, "Foo\\CoolEntity");
    let container = create_container(vec![(
        "my_repo",
        RepositoryObject::value(Arc::clone(&repo)),
    )]);

    let factory = ContainerRepositoryFactory::new(container);
    assert!(Arc::ptr_eq(
        &repo,
        &factory.get_repository(&em, "Foo\\CoolEntity").unwrap()
    ));
}

#[test]
fn testGetRepositoryReturnsEntityRepository() {
    let container = create_container(Vec::new());
    let em = create_entity_manager(&[("Foo\\BoringEntity", None)]);

    let factory = ContainerRepositoryFactory::new(container);
    let actual_repo = factory.get_repository(&em, "Foo\\BoringEntity").unwrap();
    assert!(actual_repo.instance_of(ENTITY_REPOSITORY));
    // test the same instance is returned
    assert!(Arc::ptr_eq(
        &actual_repo,
        &factory.get_repository(&em, "Foo\\BoringEntity").unwrap()
    ));
}

#[test]
fn testCustomRepositoryIsReturned() {
    let container = create_container(Vec::new());
    let em = create_entity_manager(&[("Foo\\CustomNormalRepoEntity", Some(STUB_REPOSITORY))]);

    let factory = ContainerRepositoryFactory::new(container);
    let actual_repo = factory
        .get_repository(&em, "Foo\\CustomNormalRepoEntity")
        .unwrap();
    assert!(actual_repo.instance_of(STUB_REPOSITORY));
    // test the same instance is returned
    assert!(Arc::ptr_eq(
        &actual_repo,
        &factory
            .get_repository(&em, "Foo\\CustomNormalRepoEntity")
            .unwrap()
    ));
}

#[test]
fn testServiceRepositoriesMustExtendObjectRepository() {
    let repo = StdClass::object(PhpArray::new());

    let container = create_container(vec![("my_repo", repo)]);

    let em = create_entity_manager(&[("Foo\\CoolEntity", Some("my_repo"))]);

    let factory = ContainerRepositoryFactory::new(container);
    // RepositoryFactory::getRepository() has a return type
    assert_runtime_exception(
        factory.get_repository(&em, "Foo\\CoolEntity"),
        "The service \"my_repo\" must extend EntityRepository (e.g. by extending ServiceEntityRepository), \"stdClass\" given.",
    );
}

/// A service of an application's own class that extends `EntityRepository`.
#[derive(Debug)]
struct ApplicationRepository;

impl PhpObject for ApplicationRepository {
    fn class(&self) -> &'static str {
        STUB_REPOSITORY
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    fn instance_of(&self, class: &str) -> bool {
        [STUB_REPOSITORY, ENTITY_REPOSITORY].contains(&class)
    }
}

#[test]
fn a_service_of_the_application_is_the_repository() {
    let service = Value::new_object(ApplicationRepository);
    let container = create_container(vec![("my_repo", service.clone())]);
    let em = create_entity_manager(&[("Foo\\CoolEntity", Some("my_repo"))]);

    let factory = ContainerRepositoryFactory::new(container);
    let repository = factory.get_repository(&em, "Foo\\CoolEntity").unwrap();

    assert!(repository.get_object().unwrap().identical(&service));
}

#[test]
fn testServiceRepositoriesCanNotExtendsEntityRepository() {
    let em = create_entity_manager(&[("Foo\\CoolEntity", Some("my_repo"))]);
    let repo = new_repository(ENTITY_REPOSITORY, &em, "Foo\\CoolEntity");

    let container = create_container(vec![(
        "my_repo",
        RepositoryObject::value(Arc::clone(&repo)),
    )]);

    let factory = ContainerRepositoryFactory::new(container);
    factory.get_repository(&em, "Foo\\CoolEntity").unwrap();
    let actual_repo = factory.get_repository(&em, "Foo\\CoolEntity").unwrap();
    assert!(Arc::ptr_eq(&repo, &actual_repo));
}

#[test]
fn testRepositoryMatchesServiceInterfaceButServiceNotFound() {
    let container = create_container(Vec::new());

    let em = create_entity_manager(&[("Foo\\CoolEntity", Some(STUB_SERVICE_REPOSITORY))]);

    let factory = ContainerRepositoryFactory::new(container);
    assert_runtime_exception(
        factory.get_repository(&em, "Foo\\CoolEntity"),
        "The \"Doctrine\\Bundle\\DoctrineBundle\\Tests\\Repository\\Fixtures\\StubServiceRepository\" entity repository implements \"Doctrine\\Bundle\\DoctrineBundle\\Repository\\ServiceEntityRepositoryInterface\", but its service could not be found. Make sure the service exists and is tagged with \"doctrine.repository_service\".",
    );
}

#[test]
fn testCustomRepositoryIsNotAValidClass() {
    let container = create_container(Vec::new());

    let em = create_entity_manager(&[("Foo\\CoolEntity", Some("not_a_real_class"))]);

    let factory = ContainerRepositoryFactory::new(container);
    assert_runtime_exception(
        factory.get_repository(&em, "Foo\\CoolEntity"),
        "The \"Foo\\CoolEntity\" entity has a repositoryClass set to \"not_a_real_class\", but this is not a valid class. Check your class naming. If this is meant to be a service id, make sure this service exists and is tagged with \"doctrine.repository_service\".",
    );
}

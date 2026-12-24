//! `RegistryTest`: the unit tests over a plain container, and the tests
//! that boot `TestKernel` ([`crate::test_kernel`]).
//!
//! `createStub(Connection::class)` is a `Connection` over an in-memory
//! SQLite database, `createStub(ObjectManager::class)` an object manager
//! whose methods return their defaults, and
//! `createMock(EntityManagerInterface::class)` a [`StubEntityManager`].
//!
//! Upstream: doctrine/doctrine-bundle tests/RegistryTest.php

#![expect(
    clippy::disallowed_types,
    reason = "the registry and the test share the container and its services (Arc)"
)]

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_dbal::{Configuration, Connection};
use php2rs_doctrine_doctrinebundle::services::dbal::{self, ConnectionFactory};
use php2rs_doctrine_doctrinebundle::services::object::ServiceObject;
use php2rs_doctrine_doctrinebundle::services::registry::{Registry, RegistryService, registry_of};
use php2rs_doctrine_orm::decorator::{Decorated, EntityManagerDecorator};
use php2rs_doctrine_orm::entity_manager_interface::{EntityManagerInterface, entity_manager_of};
use php2rs_doctrine_orm::mapping::class_metadata_factory::{
    ClassMetadataFactory as OrmClassMetadataFactory, ClassMetadataFactorySubclass,
    register_class_metadata_factory_class,
};
use php2rs_doctrine_orm::object::construct;
use php2rs_doctrine_orm::php_view::ClassView;
use php2rs_doctrine_orm::run_now::run_now;
use php2rs_doctrine_persistence::mapping::{ClassMetadata, ClassMetadataFactory};
use php2rs_doctrine_persistence::{
    ConnectionRegistry, ManagerRegistry, ObjectManager, ObjectRepository,
};
use rstest::rstest;
use symfony_dependency_injection::Container;
use symfony_dependency_injection::class_metadata::ClassMetadata as DiClassMetadata;
use symfony_dependency_injection::container_interface::{ContainerInterface, InvalidBehavior};
use symfony_dependency_injection::kernel::KernelInterface as _;
use symfony_dependency_injection::reference::Reference;
use symfony_dependency_injection::service_object::{
    ServiceObject as LazyServiceObject, initialize_lazy_object, is_uninitialized_lazy_object,
};
use symfony_doctrine_bridge::form::values::ObjectManagerObject;

use crate::orm_fixtures;
use crate::stub_entity_manager::StubEntityManager;
use crate::test_kernel::{TestKernel, doctrine_orm, get};

/// `createStub(ObjectManager::class)`.
struct StubObjectManager;

impl ObjectManager for StubObjectManager {
    fn find(&self, _: &str, _: &Value) -> Result<Option<Object>, Thrown> {
        Ok(None)
    }

    fn persist(&self, _: &Object) -> Result<(), Thrown> {
        Ok(())
    }

    fn remove(&self, _: &Object) -> Result<(), Thrown> {
        Ok(())
    }

    fn clear(&self) -> Result<(), Thrown> {
        Ok(())
    }

    fn detach(&self, _: &Object) -> Result<(), Thrown> {
        Ok(())
    }

    fn refresh(&self, _: &Object) -> Result<(), Thrown> {
        Ok(())
    }

    fn flush(&self) -> Result<(), Thrown> {
        Ok(())
    }

    fn get_repository(&self, _: &str) -> Result<Arc<dyn ObjectRepository>, Thrown> {
        panic!("getRepository() is not expected")
    }

    fn get_class_metadata(&self, _: &str) -> Result<Arc<dyn ClassMetadata>, Thrown> {
        panic!("getClassMetadata() is not expected")
    }

    fn get_metadata_factory(&self) -> Arc<dyn ClassMetadataFactory> {
        panic!("getMetadataFactory() is not expected")
    }

    fn initialize_object(&self, _: &Object) -> Result<(), Thrown> {
        Ok(())
    }

    fn is_uninitialized_object(&self, _: &Value) -> bool {
        false
    }

    fn contains(&self, _: &Object) -> bool {
        false
    }
}

/// `new Registry($container, $connections, $entityManagers, 'default', 'default')`.
fn registry(
    container: Arc<Container>,
    connections: &[(&str, &str)],
    entity_managers: &[(&str, &str)],
) -> RegistryService {
    let pairs = |pairs: &[(&str, &str)]| {
        pairs
            .iter()
            .map(|&(name, id)| (name.to_owned(), id.to_owned()))
            .collect()
    };
    RegistryService(Registry::new(
        container,
        pairs(connections),
        pairs(entity_managers),
        "default",
        "default",
        None,
        Vec::new(),
    ))
}

/// `$this->createStub(Connection::class)`, as the container holds it.
fn connection() -> (Arc<Connection>, Value) {
    let connection = ConnectionFactory::new(None, None)
        .create_connection(
            php_array! { "driver" => "pdo_sqlite", "memory" => true },
            Some(Configuration::default()),
            &PhpArray::new(),
        )
        .unwrap();
    let connection = Arc::new(connection);
    let value = ServiceObject::value(dbal::CONNECTION, &[], Arc::clone(&connection));
    (connection, value)
}

/// `$this->createStub(ObjectManager::class)`, as the container holds it.
fn object_manager() -> (Arc<dyn ObjectManager>, Value) {
    let manager: Arc<dyn ObjectManager> = Arc::new(StubObjectManager);
    let value = ObjectManagerObject::value(&manager);
    (manager, value)
}

/// `assertSame()` of two shared objects.
fn same<T: ?Sized, U: ?Sized>(a: &Arc<T>, b: &Arc<U>) -> bool {
    Arc::as_ptr(a).cast::<()>() == Arc::as_ptr(b).cast::<()>()
}

/// `expectException(InvalidArgumentException::class)` and `expectExceptionMessage($message)`.
fn assert_invalid_argument<T>(result: Result<T, Thrown>, message: &str) {
    let Err(error) = result else {
        panic!("InvalidArgumentException expected");
    };
    assert_eq!(error.class, "InvalidArgumentException");
    assert!(error.message.to_string_lossy().contains(message));
}

#[test]
fn testGetDefaultConnectionName() {
    let registry = registry(Container::new(None), &[], &[]);

    assert_eq!(registry.get_default_connection_name(), "default");
}

#[test]
fn testGetDefaultEntityManagerName() {
    let registry = registry(Container::new(None), &[], &[]);

    assert_eq!(registry.get_default_manager_name(), "default");
}

#[test]
fn testGetDefaultConnection() {
    let (conn, value) = connection();
    let container = Container::new(None);
    container
        .set("doctrine.dbal.default_connection", Some(value))
        .unwrap();

    let registry = registry(
        container,
        &[("default", "doctrine.dbal.default_connection")],
        &[],
    );

    assert!(same(&conn, &registry.get_connection(None).unwrap()));
}

#[test]
fn testGetConnection() {
    let (conn, value) = connection();
    let container = Container::new(None);
    container
        .set("doctrine.dbal.default_connection", Some(value))
        .unwrap();

    let registry = registry(
        container,
        &[("default", "doctrine.dbal.default_connection")],
        &[],
    );

    assert!(same(
        &conn,
        &registry.get_connection(Some("default")).unwrap()
    ));
}

#[test]
fn testGetUnknownConnection() {
    let registry = registry(Container::new(None), &[], &[]);

    assert_invalid_argument(
        registry.get_connection(Some("default")),
        "Doctrine ORM Connection named \"default\" does not exist.",
    );
}

#[test]
fn testGetConnectionNames() {
    let registry = registry(
        Container::new(None),
        &[("default", "doctrine.dbal.default_connection")],
        &[],
    );

    assert_eq!(
        registry.get_connection_names(),
        [(
            "default".to_owned(),
            "doctrine.dbal.default_connection".to_owned()
        )]
    );
}

#[test]
fn testGetDefaultEntityManager() {
    let (em, value) = object_manager();
    let container = Container::new(None);
    container
        .set("doctrine.orm.default_entity_manager", Some(value))
        .unwrap();

    let registry = registry(
        container,
        &[],
        &[("default", "doctrine.orm.default_entity_manager")],
    );

    assert!(same(&em, &registry.get_manager(None).unwrap()));
}

#[test]
fn testGetEntityManager() {
    let (em, value) = object_manager();
    let container = Container::new(None);
    container
        .set("doctrine.orm.default_entity_manager", Some(value))
        .unwrap();

    let registry = registry(
        container,
        &[],
        &[("default", "doctrine.orm.default_entity_manager")],
    );

    assert!(same(&em, &registry.get_manager(Some("default")).unwrap()));
}

#[test]
fn testGetUnknownEntityManager() {
    let registry = registry(Container::new(None), &[], &[]);

    assert_invalid_argument(
        registry.get_manager(Some("default")),
        "Doctrine ORM Manager named \"default\" does not exist.",
    );
}

#[test]
fn testResetUnknownEntityManager() {
    let registry = registry(Container::new(None), &[], &[]);

    assert_invalid_argument(
        registry.reset_manager(Some("default")),
        "Doctrine ORM Manager named \"default\" does not exist.",
    );
}

/// `createMock(EntityManagerInterface::class)` with `isOpen()` returning
/// `true` and `expects($this->once())->method('clear')`; the inner
/// manager is `newLazyGhost()` of `EntityManager` with an empty
/// initializer.
#[test]
fn testResetClearsDecoratedEntityManagerWhoseInnerManagerIsUnused() {
    // A decorator can work on another entity manager than the one it decorates, which then stays uninitialized
    let decorator = StubEntityManager::mock(true);

    let inner_manager = LazyServiceObject::lazy(
        "Doctrine\\ORM\\EntityManager",
        Vec::new(),
        Vec::new(),
        || Ok(LazyServiceObject::new("Doctrine\\ORM\\EntityManager").into_value()),
    )
    .into_value();

    let container = Container::new(None);
    let manager: Arc<dyn ObjectManager> = decorator.clone();
    container
        .set(
            "doctrine.orm.default_entity_manager",
            Some(ObjectManagerObject::value(&manager)),
        )
        .unwrap();
    container
        .set("decorator.inner", Some(inner_manager))
        .unwrap();

    let registry = Registry::new(
        container,
        Vec::new(),
        vec![(
            "default".to_owned(),
            "doctrine.orm.default_entity_manager".to_owned(),
        )],
        "default",
        "default",
        None,
        vec![(
            "doctrine.orm.default_entity_manager".to_owned(),
            "decorator.inner".to_owned(),
        )],
    );
    registry.reset().unwrap();

    assert_eq!(decorator.clears(), 1);
}

/// `TestCustomClassRepoEntity::class`.
const TEST_CUSTOM_CLASS_REPO_ENTITY: &str =
    "Fixtures\\Bundles\\RepositoryServiceBundle\\Entity\\TestCustomClassRepoEntity";

/// `TestCustomClassRepoRepository::class`.
const TEST_CUSTOM_CLASS_REPO_REPOSITORY: &str =
    "Fixtures\\Bundles\\RepositoryServiceBundle\\Repository\\TestCustomClassRepoRepository";

/// `TestDefaultRepoEntityProxy::class`.
const TEST_DEFAULT_REPO_ENTITY_PROXY: &str = "Doctrine\\Bundle\\DoctrineBundle\\Tests\\DependencyInjection\\Fixtures\\TestDefaultRepoEntityProxy";

/// The `doctrine` service, as the registry it is.
fn doctrine(container: &Arc<dyn ContainerInterface>) -> Arc<dyn ManagerRegistry> {
    registry_of(&get(container, "doctrine")).expect("a Registry")
}

/// `assertSame($em, $manager)`, `$em` the container's (lazy) service:
/// the registry hands out that manager (the ORM's lazy ghost), or the one
/// a lazy proxy of another class proxies.
fn same_manager(em: &Value, manager: Option<Arc<dyn ObjectManager>>) -> bool {
    let em = initialize_lazy_object(em).unwrap();
    let em = ObjectManagerObject::manager_of(&em).expect("an object manager");
    manager.is_some_and(|manager| same(&em, &manager))
}

/// `self::isUninitialized($manager)`: a lazy proxy not initialized yet,
/// or the ORM's lazy ghost of an entity manager
/// (`isUninitializedLazyObject()`).
fn is_uninitialized(manager: &Value) -> bool {
    is_uninitialized_lazy_object(manager)
        || ObjectManagerObject::entity_manager_of(manager)
            .is_some_and(|manager| manager.is_uninitialized_lazy_object())
}

/// `self::bootKernel($orm)`.
fn boot_kernel(orm: PhpArray) -> Arc<dyn ContainerInterface> {
    let kernel = TestKernel::with(move |container| doctrine_orm(container, orm.clone())).boot();
    kernel.get_container().unwrap()
}

#[test]
fn testIdentityMapsStayConsistentAfterReset() {
    let kernel = TestKernel::new().boot();

    let container = kernel.get_container().unwrap();
    let registry = get(&container, "doctrine");
    let entity_manager = entity_manager_of(
        ObjectManagerObject::manager_of(
            &initialize_lazy_object(&get(&container, "doctrine.orm.default_entity_manager"))
                .unwrap(),
        )
        .unwrap(),
    )
    .unwrap();

    let repository = entity_manager
        .get_repository(TEST_CUSTOM_CLASS_REPO_ENTITY)
        .unwrap();
    assert!(repository.instance_of(TEST_CUSTOM_CLASS_REPO_REPOSITORY));

    let entity = construct(TEST_CUSTOM_CLASS_REPO_ENTITY, &[]).unwrap();
    repository
        .get_entity_manager()
        .unwrap()
        .persist(&entity)
        .unwrap();

    assert!(
        entity_manager
            .get_unit_of_work()
            .is_entity_scheduled(&entity)
    );
    assert!(
        repository
            .get_entity_manager()
            .unwrap()
            .get_unit_of_work()
            .is_entity_scheduled(&entity)
    );

    registry
        .as_object()
        .unwrap()
        .call_method("reset", &[])
        .unwrap()
        .unwrap();

    assert!(
        !entity_manager
            .get_unit_of_work()
            .is_entity_scheduled(&entity)
    );
    assert!(
        !repository
            .get_entity_manager()
            .unwrap()
            .get_unit_of_work()
            .is_entity_scheduled(&entity)
    );

    run_now(entity_manager.flush()).unwrap();
}

#[test]
fn testGetManagerForClassDoesNotInitializeManagersThatDoNotMapTheClass() {
    let container = boot_kernel(PhpArray::new());
    let registry = doctrine(&container);
    let em = get(&container, "doctrine.orm.default_entity_manager");

    assert!(
        registry
            .get_manager_for_class(TEST_CUSTOM_CLASS_REPO_REPOSITORY)
            .unwrap()
            .is_none()
    );
    assert!(is_uninitialized(&em));

    assert!(same_manager(
        &em,
        registry
            .get_manager_for_class(TEST_CUSTOM_CLASS_REPO_ENTITY)
            .unwrap()
    ));
    assert!(same_manager(
        &em,
        registry
            .get_manager_for_class(TEST_DEFAULT_REPO_ENTITY_PROXY)
            .unwrap()
    ));
}

/// `CustomClassMetadataFactory::class`.
const CUSTOM_CLASS_METADATA_FACTORY: &str = "Doctrine\\Bundle\\DoctrineBundle\\Tests\\DependencyInjection\\Fixtures\\CustomClassMetadataFactory";

/// `class CustomClassMetadataFactory extends ClassMetadataFactory` (the
/// ORM's).
struct CustomClassMetadataFactory;

impl ClassMetadataFactorySubclass for CustomClassMetadataFactory {
    fn is_transient(
        &self,
        this: &OrmClassMetadataFactory,
        class_name: &str,
    ) -> Result<bool, Thrown> {
        Ok(class_name != "stdClass" && this.parent_is_transient(class_name)?)
    }
}

#[test]
fn testGetManagerForClassUsesCustomMetadataFactories() {
    register_class_metadata_factory_class(
        CUSTOM_CLASS_METADATA_FACTORY,
        Arc::new(|| Arc::new(CustomClassMetadataFactory)),
    );

    let container =
        boot_kernel(php_array!["class_metadata_factory_name" => CUSTOM_CLASS_METADATA_FACTORY]);

    assert!(same_manager(
        &get(&container, "doctrine.orm.default_entity_manager"),
        doctrine(&container)
            .get_manager_for_class("stdClass")
            .unwrap()
    ));
}

/// `TestCustomIdGeneratorEntity::class`.
const TEST_CUSTOM_ID_GENERATOR_ENTITY: &str =
    "Fixtures\\Bundles\\AttributesBundle\\Entity\\TestCustomIdGeneratorEntity";

/// `TestDefaultRepoEntity::class`.
const TEST_DEFAULT_REPO_ENTITY: &str =
    "Fixtures\\Bundles\\RepositoryServiceBundle\\Entity\\TestDefaultRepoEntity";

/// `TestClass::class`.
const TEST_CLASS: &str = "Fixtures\\Bundles\\AttributesBundle\\Entity\\TestClass";

#[test]
fn testGetManagerForClassWithSeveralManagers() {
    let container = boot_kernel(php_array![
        "entity_managers" => php_array![
            "other" => php_array![
                "mappings" => php_array![
                    "AttributesBundle" => php_array![
                        "type" => "attribute",
                        "dir" => orm_fixtures::path("tests/DependencyInjection/Fixtures/Bundles/AttributesBundle/Entity"),
                        "prefix" => "Fixtures\\Bundles\\AttributesBundle\\Entity",
                    ],
                    "RepositoryServiceBundle" => php_array![
                        "type" => "attribute",
                        "dir" => orm_fixtures::path("tests/DependencyInjection/Fixtures/Bundles/RepositoryServiceBundle/Entity"),
                        "prefix" => "Fixtures\\Bundles\\RepositoryServiceBundle\\Entity",
                    ],
                ],
            ],
        ],
    ]);

    let registry = doctrine(&container);
    let default = get(&container, "doctrine.orm.default_entity_manager");
    let other = get(&container, "doctrine.orm.other_entity_manager");

    assert!(same_manager(
        &other,
        registry
            .get_manager_for_class(TEST_CUSTOM_ID_GENERATOR_ENTITY)
            .unwrap()
    ));
    assert!(same_manager(
        &default,
        registry
            .get_manager_for_class(TEST_DEFAULT_REPO_ENTITY)
            .unwrap()
    ));
    assert!(
        registry
            .get_manager_for_class(TEST_CLASS)
            .unwrap()
            .is_none()
    );
    assert!(is_uninitialized(&default));
    assert!(is_uninitialized(&other));

    registry
        .get_manager(Some("other"))
        .unwrap()
        .get_metadata_factory();

    assert!(same_manager(
        &other,
        registry
            .get_manager_for_class(TEST_CUSTOM_ID_GENERATOR_ENTITY)
            .unwrap()
    ));
    assert!(same_manager(
        &default,
        registry
            .get_manager_for_class(TEST_DEFAULT_REPO_ENTITY)
            .unwrap()
    ));
    assert!(
        registry
            .get_manager_for_class(TEST_CLASS)
            .unwrap()
            .is_none()
    );
    assert!(is_uninitialized(&default));
}

/// `TestEntityManagerDecorator::class`.
const TEST_ENTITY_MANAGER_DECORATOR: &str = "Doctrine\\Bundle\\DoctrineBundle\\Tests\\DependencyInjection\\Fixtures\\TestEntityManagerDecorator";

/// `class TestEntityManagerDecorator extends EntityManagerDecorator`.
struct TestEntityManagerDecorator(Arc<dyn EntityManagerInterface>);

impl EntityManagerDecorator for TestEntityManagerDecorator {
    fn wrapped(&self) -> &Arc<dyn EntityManagerInterface> {
        &self.0
    }

    fn php_object(&self) -> Object {
        ClassView::new(
            TEST_ENTITY_MANAGER_DECORATOR,
            &[
                "Doctrine\\ORM\\Decorator\\EntityManagerDecorator",
                "Doctrine\\ORM\\EntityManagerInterface",
            ],
        )
        .object()
    }
}

/// `createKernelWithDecoratedEntityManager()`: the decorator, with the
/// Rust constructor of its class (PHP autoloads it).
fn create_kernel_with_decorated_entity_manager() -> TestKernel {
    TestKernel::with(|container| {
        let mut classes = (*container.class_registry()).clone();
        let class = classes
            .class(TEST_ENTITY_MANAGER_DECORATOR)
            .map_or_else(
                || DiClassMetadata::class(TEST_ENTITY_MANAGER_DECORATOR),
                |class| (*class).clone(),
            )
            .with_constructor(|arguments| {
                let inner = arguments.values().next().cloned().unwrap_or_default();
                let inner = initialize_lazy_object(&inner)?;
                let wrapped = ObjectManagerObject::entity_manager_of(&inner)
                    .expect("an EntityManagerInterface");
                let decorator: Arc<dyn ObjectManager> =
                    Arc::new(Decorated(TestEntityManagerDecorator(wrapped)));
                Ok(ObjectManagerObject::value(&decorator))
            });
        classes.add_class(class);
        container.set_class_registry(Arc::new(classes));

        container
            .register(
                TEST_ENTITY_MANAGER_DECORATOR,
                Some(TEST_ENTITY_MANAGER_DECORATOR),
            )?
            .set_decorated_service(
                Some("doctrine.orm.default_entity_manager"),
                None,
                0,
                InvalidBehavior::Exception,
            )?
            .set_arguments(php_array![Reference::new(".inner")]);
        Ok(())
    })
}

/// `resetProvider()`: `resetManager()`, and `kernel.reset` (`reset()`,
/// then `getManager()`), on the `doctrine` service.
fn reset_manager(registry: &Value) -> Arc<dyn ObjectManager> {
    registry_of(registry).unwrap().reset_manager(None).unwrap()
}

/// `kernel.reset` of `resetProvider()`.
fn kernel_reset(registry: &Value) -> Arc<dyn ObjectManager> {
    registry
        .as_object()
        .unwrap()
        .call_method("reset", &[])
        .unwrap()
        .unwrap();

    registry_of(registry).unwrap().get_manager(None).unwrap()
}

#[rstest]
#[case::resetManager(reset_manager)]
#[case::kernel_reset(kernel_reset)]
fn testResetClosedDecoratedEntityManager(#[case] reset: fn(&Value) -> Arc<dyn ObjectManager>) {
    let kernel = create_kernel_with_decorated_entity_manager().boot();

    let container = kernel.get_container().unwrap();
    let registry = get(&container, "doctrine");

    let entity_manager = registry_of(&registry).unwrap().get_manager(None).unwrap();
    let decorator = entity_manager_of(Arc::clone(&entity_manager)).unwrap();
    assert_eq!(
        decorator.php_object().class(),
        TEST_ENTITY_MANAGER_DECORATOR
    );

    decorator.close();

    assert!(same(&entity_manager, &reset(&registry)));
    assert!(decorator.is_open());
}

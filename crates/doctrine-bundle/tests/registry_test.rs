//! `RegistryTest`: the unit tests over a plain container. The tests that
//! boot `TestKernel` are not ported (see the parity table).
//!
//! `createStub(Connection::class)` is a `Connection` over an in-memory
//! SQLite database, and `createStub(ObjectManager::class)` an object
//! manager whose methods return their defaults.
//!
//! Upstream: doctrine/doctrine-bundle tests/RegistryTest.php

#![expect(
    clippy::disallowed_types,
    reason = "the registry and the test share the container and its services (Arc)"
)]

use std::sync::Arc;

use doctrine_bundle::services::dbal::{self, ConnectionFactory};
use doctrine_bundle::services::object::ServiceObject;
use doctrine_bundle::services::registry::{Registry, RegistryService};
use php_value::{Object, PhpArray, Thrown, Value, php_array};
use php2rust_doctrine_dbal::{Configuration, Connection};
use php2rust_doctrine_persistence::mapping::{ClassMetadata, ClassMetadataFactory};
use php2rust_doctrine_persistence::{
    ConnectionRegistry, ManagerRegistry, ObjectManager, ObjectRepository,
};
use symfony_dependency_injection::Container;
use symfony_doctrine_bridge::form::values::ObjectManagerObject;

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

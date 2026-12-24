//! `ConnectionFactoryTest`: the parameters of the connections the
//! factory creates, and the types the container gives it.
//!
//! `FakeConnection` (`class FakeConnection extends Connection`) is a
//! wrapper class registered with the DBAL port, whose constructor counts
//! its instances.
//!
//! Upstream: doctrine/doctrine-bundle tests/ConnectionFactoryTest.php

#![expect(
    clippy::disallowed_types,
    reason = "a DBAL type and a service locator are shared (Arc)"
)]

use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use php2rs_compatibility_tools::value::{Key, PhpArray, PhpString, Value, php_array};
use php2rs_doctrine_dbal::platforms::AbstractPlatform;
use php2rs_doctrine_dbal::schema::{DefaultSchemaManagerFactory, TypeObject};
use php2rs_doctrine_dbal::types::{Type, get_type, has_type};
use php2rs_doctrine_dbal::{
    Configuration, Connection, Exception, WrapperClass, deprecations, register_wrapper_class,
};
use php2rs_doctrine_deprecations::Deprecation;
use php2rs_doctrine_doctrinebundle::services::dbal::ConnectionFactory;
use symfony_dependency_injection::service_locator::{LocatorEntry, ServiceLocator};

/// `ConnectionFactoryConfigType::class`.
const CONFIG_TYPE: &str = "Doctrine\\Bundle\\DoctrineBundle\\Tests\\ConnectionFactoryConfigType";

/// `class ConnectionFactoryConfigType extends Type`.
#[derive(Debug)]
struct ConnectionFactoryConfigType;

impl Type for ConnectionFactoryConfigType {
    fn class(&self) -> &str {
        CONFIG_TYPE
    }

    fn get_sql_declaration(
        &self,
        _column: &PhpArray,
        _platform: &dyn AbstractPlatform,
    ) -> Result<PhpString, Exception> {
        Ok(PhpString::from("VARCHAR(255)"))
    }
}

/// `setUp()`: `(new Configuration())->setSchemaManagerFactory(new
/// DefaultSchemaManagerFactory())`.
fn configuration() -> Configuration {
    let mut configuration = Configuration::default();
    configuration.set_schema_manager_factory(Arc::new(DefaultSchemaManagerFactory));
    configuration
}

#[test]
fn testConfigTypesAreRegisteredAsInstances() {
    // self::requiresNoTypeProvider(): the static methods of Type still read the same registry.
    let locator = ServiceLocator::new(vec![(
        "global_config_type".to_owned(),
        LocatorEntry::new(|_| Ok(TypeObject::value(Arc::new(ConnectionFactoryConfigType)))),
    )]);

    ConnectionFactory::new(Some(Arc::new(locator)), None)
        .create_connection(
            php_array! { "driver" => "pdo_mysql", "serverVersion" => "9.4.0" },
            Some(configuration()),
            &PhpArray::new(),
        )
        .expect("createConnection()");

    // The container builds the configured types, and the factory registers the instances
    // in the global registry.
    assert!(has_type("global_config_type"));
    assert_eq!(
        get_type("global_config_type").expect("getType()").class(),
        CONFIG_TYPE
    );
}

/// `ConnectionFactoryGlobalType::class`.
const GLOBAL_TYPE: &str = "Doctrine\\Bundle\\DoctrineBundle\\Tests\\ConnectionFactoryGlobalType";

/// `class ConnectionFactoryGlobalType extends Type`.
#[derive(Debug)]
struct ConnectionFactoryGlobalType {
    dependency: String,
}

impl Type for ConnectionFactoryGlobalType {
    fn class(&self) -> &str {
        GLOBAL_TYPE
    }

    fn get_sql_declaration(
        &self,
        _column: &PhpArray,
        _platform: &dyn AbstractPlatform,
    ) -> Result<PhpString, Exception> {
        Ok(PhpString::from("VARCHAR(255)"))
    }
}

/// `(new ConnectionFactory($locator))->createConnection(...)` with a
/// locator of `global_type`. The global registry is the process's, so each
/// test uses a type name of its own.
fn create_connection_with_type(name: &str, dbal_type: Arc<dyn Type>) {
    let locator = ServiceLocator::new(vec![(
        name.to_owned(),
        LocatorEntry::new(move |_| Ok(TypeObject::value(Arc::clone(&dbal_type)))),
    )]);

    ConnectionFactory::new(Some(Arc::new(locator)), None)
        .create_connection(
            php_array! { "driver" => "pdo_mysql", "serverVersion" => "9.4.0" },
            Some(configuration()),
            &PhpArray::new(),
        )
        .expect("createConnection()");
}

#[test]
fn testServiceTypesAreRegisteredAsInstances() {
    let global_type = Arc::new(ConnectionFactoryGlobalType {
        dependency: "injected value".to_owned(),
    });
    let dbal_type: Arc<dyn Type> = Arc::clone(&global_type) as Arc<dyn Type>;

    create_connection_with_type("global_type", Arc::clone(&dbal_type));

    let registry = Configuration::new().get_type_provider();
    assert!(registry.as_type_registry().is_some());

    // The instance built by the container is registered, so it keeps its injected dependency.
    assert!(registry.has("global_type"));
    assert!(Arc::ptr_eq(
        &dbal_type,
        &registry.get("global_type").expect("get()")
    ));
    assert_eq!("injected value", global_type.dependency);
}

#[test]
fn testServiceTypesAreRegisteredWithoutDeprecation() {
    deprecations::enable_tracking_deprecations();
    let triggered = Deprecation::get_triggered_deprecations();

    create_connection_with_type(
        "global_type_without_deprecation",
        Arc::new(ConnectionFactoryConfigType),
    );

    // The static methods of Type are deprecated on DBAL 4.6, and they trigger the deprecation
    // whatever the error reporting configuration. The counter of doctrine/deprecations is read
    // instead of relying on failOnDeprecation, which ignores the deprecations of the
    // dependencies.
    let after = Deprecation::get_triggered_deprecations();
    deprecations::disable();
    assert_eq!(
        triggered, after,
        "Registering a type must not trigger a deprecation."
    );

    let registry = Configuration::new().get_type_provider();
    assert!(registry.as_type_registry().is_some());
    assert_eq!(
        CONFIG_TYPE,
        registry
            .get("global_type_without_deprecation")
            .expect("get()")
            .class()
    );
}

/// `FakeConnection::class`.
const FAKE_CONNECTION: &str = "Doctrine\\Bundle\\DoctrineBundle\\Tests\\FakeConnection";

/// `FakeConnection::$creationCount`.
static CREATION_COUNT: AtomicI64 = AtomicI64::new(0);

/// `class FakeConnection extends Connection`, declared to the DBAL port:
/// its constructor counts the instances (`++self::$creationCount`).
fn declare_fake_connection() {
    register_wrapper_class(WrapperClass {
        name: FAKE_CONNECTION,
        construct: |params, driver, config| {
            CREATION_COUNT.fetch_add(1, Ordering::SeqCst);

            Ok(Connection::new(params, driver, config))
        },
    });
}

#[test]
fn testDefaultCharsetNonMySql() {
    declare_fake_connection();
    let factory = ConnectionFactory::new(None, None);
    let params = php_array! {
        "driverClass" => "Doctrine\\DBAL\\Driver\\PDO\\SQLite\\Driver",
        "wrapperClass" => FAKE_CONNECTION,
    };

    let creation_count = CREATION_COUNT.load(Ordering::SeqCst);
    let connection = factory
        .create_connection(params, Some(configuration()), &PhpArray::new())
        .expect("createConnection()");

    assert!(connection.instance_of(FAKE_CONNECTION));
    let params = connection.get_params();
    assert_eq!(param(params, "charset"), &Value::from("utf8"));
    assert_eq!(1 + creation_count, CREATION_COUNT.load(Ordering::SeqCst));
}

/// `(new ConnectionFactory())->createConnection($params, $this->configuration)`.
fn create_connection(params: PhpArray) -> Connection {
    ConnectionFactory::new(None, None)
        .create_connection(params, Some(configuration()), &PhpArray::new())
        .expect("createConnection()")
}

/// `$params[$key]`.
fn param<'a>(params: &'a PhpArray, key: &str) -> &'a Value {
    params.get(&Key::from(key)).expect(key)
}

/// `$params[$key]`, an array.
fn array_param<'a>(params: &'a PhpArray, key: &str) -> &'a PhpArray {
    param(params, key).as_array().expect(key)
}

#[test]
fn testDefaultCharsetMySql() {
    let connection =
        create_connection(php_array! { "driver" => "pdo_mysql", "serverVersion" => "9.4.0" });
    let params = connection.get_params();

    assert_eq!(param(params, "charset"), &Value::from("utf8mb4"));
}

#[test]
fn testDefaultCollationMySql() {
    let connection =
        create_connection(php_array! { "driver" => "pdo_mysql", "serverVersion" => "9.4.0" });
    let params = connection.get_params();

    let default_table_options = array_param(params, "defaultTableOptions");
    assert_eq!(
        param(default_table_options, "collation"),
        &Value::from("utf8mb4_unicode_ci")
    );
}

#[test]
fn testConnectionCharsetFromUrl() {
    let connection = create_connection(php_array! {
        "url" => "mysql://root:password@database:3306/main?charset=utf8mb4_unicode_ci",
    });
    let params = connection.get_params();

    assert_eq!(param(params, "charset"), &Value::from("utf8mb4_unicode_ci"));
}

#[test]
fn testDbnameSuffix() {
    let connection = create_connection(php_array! {
        "url" => "mysql://root:password@database:3306/main?serverVersion=mariadb-12.1.1",
        "dbname_suffix" => "_test",
    });
    let params = connection.get_params();

    assert_eq!(param(params, "dbname"), &Value::from("main_test"));
}

#[test]
fn testDbnameSuffixWithCharsetDoesNotResolveThePlatformWithoutServerVersion() {
    // $this->expectNoDeprecationWithIdentifier('https://github.com/doctrine/dbal/pull/6343')
    deprecations::enable_tracking_deprecations();

    let connection = create_connection(php_array! {
        "url" => "mysql://root:password@database:3306/main?charset=utf8mb4",
        "dbname_suffix" => "_test",
    });
    let params = connection.get_params();

    assert_eq!(param(params, "dbname"), &Value::from("main_test"));
    assert_eq!(param(params, "charset"), &Value::from("utf8mb4"));

    let triggered = deprecations::count("https://github.com/doctrine/dbal/pull/6343");
    deprecations::disable();
    assert_eq!(
        triggered, 0,
        "Expected deprecation with identifier \"https://github.com/doctrine/dbal/pull/6343\" was triggered"
    );
}

#[test]
fn testDbnameSuffixForReplicas() {
    let connection = create_connection(php_array! {
        "driver" => "pdo_mysql",
        "serverVersion" => "9.4.0",
        "primary" => php_array! {
            "url" => "mysql://root:password@database:3306/primary?serverVersion=mariadb-12.1.1",
            "dbname_suffix" => "_test",
        },
        "replica" => php_array! {
            "replica1" => php_array! {
                "url" => "mysql://root:password@database:3306/replica?serverVersion=mariadb-12.1.1",
                "dbname_suffix" => "_test",
            },
        },
    });
    let parsed_params = connection.get_params();

    let primary = array_param(parsed_params, "primary");
    let replica = array_param(parsed_params, "replica");
    let replica1 = array_param(replica, "replica1");
    assert_eq!(param(primary, "dbname"), &Value::from("primary_test"));
    assert_eq!(param(replica1, "dbname"), &Value::from("replica_test"));
}

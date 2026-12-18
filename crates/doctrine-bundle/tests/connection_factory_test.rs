//! `ConnectionFactoryTest`: the parameters of the connections the
//! factory creates, and the types the container gives it.
//!
//! `testDefaultCharsetNonMySql` is not ported: its `FakeConnection`
//! wrapper class extends `Doctrine\DBAL\Connection`, which the DBAL port
//! cannot subclass.
//!
//! Upstream: doctrine/doctrine-bundle tests/ConnectionFactoryTest.php

#![expect(
    clippy::disallowed_types,
    reason = "a DBAL type and a service locator are shared (Arc)"
)]

use std::sync::Arc;

use doctrine_bundle::services::dbal::ConnectionFactory;
use php_value::{Key, PhpArray, PhpString, Value, php_array};
use php2rust_doctrine_dbal::platforms::AbstractPlatform;
use php2rust_doctrine_dbal::schema::{DefaultSchemaManagerFactory, TypeObject};
use php2rust_doctrine_dbal::types::{Type, get_type, has_type};
use php2rust_doctrine_dbal::{Configuration, Connection, Exception, deprecations};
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
    // self::requiresNoTypeProvider(): the DBAL port has no type provider.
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
    // in the global registry when the DBAL version has no type provider.
    assert!(has_type("global_config_type"));
    assert_eq!(
        get_type("global_config_type").expect("getType()").class(),
        CONFIG_TYPE
    );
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

//! `ConnectionFactoryTest`: the types the container gives the factory.
//!
//! Upstream: doctrine/doctrine-bundle tests/ConnectionFactoryTest.php

#![expect(
    clippy::disallowed_types,
    reason = "a DBAL type and a service locator are shared (Arc)"
)]

use std::sync::Arc;

use doctrine_bundle::services::dbal::ConnectionFactory;
use php_value::{PhpArray, PhpString, php_array};
use php2rust_doctrine_dbal::platforms::AbstractPlatform;
use php2rust_doctrine_dbal::schema::{DefaultSchemaManagerFactory, TypeObject};
use php2rust_doctrine_dbal::types::{Type, get_type, has_type};
use php2rust_doctrine_dbal::{Configuration, Exception};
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

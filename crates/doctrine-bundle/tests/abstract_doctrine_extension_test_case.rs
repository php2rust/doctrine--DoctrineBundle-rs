//! `AbstractDoctrineExtensionTestCase`: the tests each loader's subclass
//! runs on its `Fixtures/config` files. The abstract class is a trait
//! whose provided methods are the tests; a subclass implements
//! `loadFromFile()` (`yaml_doctrine_extension_test.rs`).
//!
//! `getContainer()`'s bundles are the fixture bundles under `upstream/`;
//! the classes are `di_support`'s.
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project; distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle tests/DependencyInjection/AbstractDoctrineExtensionTestCase.php

#![expect(
    clippy::disallowed_types,
    reason = "extensions and compiler passes are shared as an Arc, as the container holds them"
)]

use std::env;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use php2rs_doctrine_doctrinebundle::dependency_injection::DoctrineExtension;
use php2rs_doctrine_doctrinebundle::dependency_injection::compiler::{
    DbalSchemaFilterPass, EntityListenerPass, RegisterDbalTypePass,
};
use php2rs_doctrine_doctrinebundle::services::dbal::ConnectionService;
use php2rs_doctrine_doctrinebundle::services::object::ServiceObject;
use php2rs_doctrine_doctrinebundle::services::orm::pool_class;
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use symfony_dependency_injection::class_metadata::{ClassMetadata, MethodMetadata};
use symfony_dependency_injection::compiler::{
    CompilerPassInterface, Pass, PassType, ResolveChildDefinitionsPass,
};
use symfony_dependency_injection::service_object::initialize_lazy_object;
use symfony_dependency_injection::{
    ContainerBuilder, Definition, InvalidBehavior, ParameterBag, Result, loader,
};
use symfony_doctrine_bridge::dependency_injection::compiler_pass::RegisterEventListenersAndSubscribersPass;
use symfony_doctrine_bridge::form::values::ObjectManagerObject;

use crate::di_support::{
    TESTS, arr, assert_dic_constructor_arguments, assert_dic_definition_class,
    assert_dic_definition_method_call_at, assert_dic_definition_method_call_count,
    assert_dic_definition_method_call_once, assert_equals, assert_same, assert_throws, at, bundles,
    classes, dir, instance_of, method_calls, reference,
};

const ORM_CONFIGURATION: &str = "Doctrine\\ORM\\Configuration";
const SCHEMA: &str = "Doctrine\\DBAL\\Schema\\Schema";
const ENTITY_MANAGER: &str = "Doctrine\\ORM\\EntityManager";
const PRIMARY_READ_REPLICA_CONNECTION: &str =
    "Doctrine\\DBAL\\Connections\\PrimaryReadReplicaConnection";
const DEFAULT_CACHE_FACTORY: &str = "Doctrine\\ORM\\Cache\\DefaultCacheFactory";
const CACHE_LOGGER_CHAIN: &str = "Doctrine\\ORM\\Cache\\Logging\\CacheLoggerChain";
const STATISTICS_CACHE_LOGGER: &str = "Doctrine\\ORM\\Cache\\Logging\\StatisticsCacheLogger";
const DEFAULT_REGION: &str = "Doctrine\\ORM\\Cache\\Region\\DefaultRegion";
const FILE_LOCK_REGION: &str = "Doctrine\\ORM\\Cache\\Region\\FileLockRegion";
const REGIONS_CONFIGURATION: &str = "Doctrine\\ORM\\Cache\\RegionsConfiguration";
const ARRAY_ADAPTER: &str = "Symfony\\Component\\Cache\\Adapter\\ArrayAdapter";
const PHP_ARRAY_ADAPTER: &str = "Symfony\\Component\\Cache\\Adapter\\PhpArrayAdapter";
const POSTGRESQL_PLATFORM: &str = "Doctrine\\DBAL\\Platforms\\PostgreSQLPlatform";
const SERVICE_LOCATOR: &str = "Symfony\\Component\\DependencyInjection\\ServiceLocator";
const USER_INTERFACE: &str = "Symfony\\Component\\Security\\Core\\User\\UserInterface";
const INVALID_CONFIGURATION_EXCEPTION: &str =
    "Symfony\\Component\\Config\\Definition\\Exception\\InvalidConfigurationException";

/// `ClassMetadata::GENERATOR_TYPE_SEQUENCE`, `GENERATOR_TYPE_IDENTITY`.
const GENERATOR_TYPE_SEQUENCE: i64 = 2;
const GENERATOR_TYPE_IDENTITY: i64 = 4;

/// `SimplifiedXmlDriver::DEFAULT_FILE_EXTENSION`.
const XML_DEFAULT_FILE_EXTENSION: &str = ".orm.xml";

/// `DIRECTORY_SEPARATOR` on the platform PHP ran on.
const DIRECTORY_SEPARATOR: &str = "/";

/// `TestType::class` and the other test classes.
fn test_class(name: &str) -> String {
    format!("{TESTS}\\{name}")
}

/// `$container->getDefinition($id)`.
fn definition(container: &ContainerBuilder, id: &str) -> Definition {
    container
        .get_definition(id)
        .unwrap_or_else(|e| panic!("{id}: {}", e.message()))
}

/// `$definition->getArgument($index)`.
fn argument(definition: &Definition, index: i64) -> Value {
    definition
        .argument(index)
        .unwrap_or_else(|e| panic!("argument {index}: {}", e.message()))
}

/// `$container->getDefinition((string) $container->getAlias($id))`.
fn aliased_definition(container: &ContainerBuilder, id: &str) -> Definition {
    let alias = container
        .get_alias(id)
        .unwrap_or_else(|e| panic!("{id}: {}", e.message()));
    definition(container, &alias.id())
}

/// A compiler pass for `loadContainer()`.
pub fn pass(pass: impl CompilerPassInterface + 'static) -> Pass {
    Pass::new(pass)
}

/// The tests of `AbstractDoctrineExtensionTestCase`; a subclass gives
/// `loadFromFile()`.
pub trait AbstractDoctrineExtensionTestCase {
    /// `loadFromFile($container, $file)`: the container, which the
    /// loader shares while it loads.
    fn load_from_file(&self, container: ContainerBuilder, file: &str) -> Result<ContainerBuilder>;

    fn testDbalLoadFromXmlMultipleConnections(&self) {
        let container = self.load_container("dbal_service_multiple_connections");

        // doctrine.dbal.mysql_connection
        let config = arr(&argument(
            &definition(&container, "doctrine.dbal.mysql_connection"),
            0,
        ));

        assert_equals("mysql_s3cr3t", at(&config, "password"), "");
        assert_equals("mysql_user", at(&config, "user"), "");
        assert_equals("mysql_db", at(&config, "dbname"), "");
        assert_equals("/path/to/mysqld.sock", at(&config, "unix_socket"), "");

        // doctrine.dbal.sqlite_connection
        let config = arr(&argument(
            &definition(&container, "doctrine.dbal.sqlite_connection"),
            0,
        ));
        assert_same("pdo_sqlite", at(&config, "driver"), "");
        assert_same("sqlite_db", at(&config, "dbname"), "");
        assert_same("sqlite_user", at(&config, "user"), "");
        assert_same("sqlite_s3cr3t", at(&config, "password"), "");
        assert_same("/tmp/db.sqlite", at(&config, "path"), "");
        assert_same(true, at(&config, "memory"), "");
        let driver_options = arr(&at(&config, "driverOptions"));
        assert_same(
            php_array!["asin" => php_array!["callback" => "asin", "numArgs" => 1]],
            at(&driver_options, "userDefinedFunctions"),
            "",
        );
        assert_same("foo", at(&driver_options, "arbitraryValue"), "");

        // doctrine.dbal.oci8_connection
        let config = arr(&argument(
            &definition(&container, "doctrine.dbal.oci_connection"),
            0,
        ));
        assert_same("oci8", at(&config, "driver"), "");
        assert_same("oracle_db", at(&config, "dbname"), "");
        assert_same("oracle_user", at(&config, "user"), "");
        assert_same("oracle_s3cr3t", at(&config, "password"), "");
        assert_same("oracle_service", at(&config, "servicename"), "");
        assert_same(true, at(&config, "service"), "");
        assert_same(true, at(&config, "pooled"), "");
        assert_same("utf8", at(&config, "charset"), "");

        // doctrine.dbal.ibmdb2_connection
        let config = arr(&argument(
            &definition(&container, "doctrine.dbal.ibmdb2_connection"),
            0,
        ));
        assert_same("ibm_db2", at(&config, "driver"), "");
        assert_same("ibmdb2_db", at(&config, "dbname"), "");
        assert_same("ibmdb2_user", at(&config, "user"), "");
        assert_same("ibmdb2_s3cr3t", at(&config, "password"), "");
        assert_same("TCPIP", at(&config, "protocol"), "");

        // doctrine.dbal.pgsql_connection
        let config = arr(&argument(
            &definition(&container, "doctrine.dbal.pgsql_connection"),
            0,
        ));
        assert_same("pdo_pgsql", at(&config, "driver"), "");
        assert_same("pgsql_schema", at(&config, "dbname"), "");
        assert_same("pgsql_user", at(&config, "user"), "");
        assert_same("pgsql_s3cr3t", at(&config, "password"), "");
        assert_same("pgsql_db", at(&config, "default_dbname"), "");
        assert_same("require", at(&config, "sslmode"), "");
        assert_same("postgresql-ca.pem", at(&config, "sslrootcert"), "");
        assert_same("postgresql-cert.pem", at(&config, "sslcert"), "");
        assert_same("postgresql-key.pem", at(&config, "sslkey"), "");
        assert_same("postgresql.crl", at(&config, "sslcrl"), "");
        assert_same("utf8", at(&config, "charset"), "");

        // doctrine.dbal.sqlanywhere_connection
        let config = arr(&argument(
            &definition(&container, "doctrine.dbal.sqlanywhere_connection"),
            0,
        ));
        assert_same("sqlanywhere", at(&config, "driver"), "");
        assert_same("localhost", at(&config, "host"), "");
        assert_same(2683, at(&config, "port"), "");
        assert_same("sqlanywhere_server", at(&config, "server"), "");
        assert_same("sqlanywhere_db", at(&config, "dbname"), "");
        assert_same("sqlanywhere_user", at(&config, "user"), "");
        assert_same("sqlanywhere_s3cr3t", at(&config, "password"), "");
        assert_same(true, at(&config, "persistent"), "");
        assert_same("utf8", at(&config, "charset"), "");
    }

    fn testDbalLoadFromXmlSingleConnections(&self) {
        let container = self.load_container("dbal_service_single_connection");
        let config = arr(&argument(
            &definition(&container, "doctrine.dbal.default_connection"),
            0,
        ));

        assert_equals("mysql_s3cr3t", at(&config, "password"), "");
        assert_equals("mysql_user", at(&config, "user"), "");
        assert_equals("mysql_db", at(&config, "dbname"), "");
        assert_equals("/path/to/mysqld.sock", at(&config, "unix_socket"), "");
        assert_equals("9.4.0", at(&config, "serverVersion"), "");
    }

    fn testDbalDbnameSuffix(&self) {
        let container = self.load_container("dbal_dbname_suffix");
        let config = arr(&argument(
            &definition(&container, "doctrine.dbal.default_connection"),
            0,
        ));

        assert_same(
            "mysql://root:password@database:3306/main?serverVersion=mariadb-12.1.1",
            at(&config, "url"),
            "",
        );
        assert_same("_test", at(&config, "dbname_suffix"), "");
    }

    fn testDbalDriverScheme(&self) {
        let container = self.load_container("dbal_driver_schemes");
        let schemes = arr(&argument(
            &definition(&container, "doctrine.dbal.connection_factory.dsn_parser"),
            0,
        ));

        assert_same("my_driver", at(&schemes, "my-scheme"), "");
        assert_same(
            "pgsql",
            at(&schemes, "postgresql"),
            "Overriding a default mapping should be supported.",
        );
        assert_same("pdo_mysql", at(&schemes, "mysql"), "");
    }

    fn testDbalLoadSinglePrimaryReplicaConnection(&self) {
        let container = self.load_container("dbal_service_single_primary_replica_connection");
        let param = arr(&argument(
            &definition(&container, "doctrine.dbal.default_connection"),
            0,
        ));

        assert_equals(
            PRIMARY_READ_REPLICA_CONNECTION,
            at(&param, "wrapperClass"),
            "",
        );
        assert_same(true, at(&param, "keepReplica"), "");
        // PDO::ATTR_STRINGIFY_FETCHES
        let driver_options = php_array![17 => 1];
        assert_equals(
            php_array![
                "user" => "mysql_user",
                "password" => "mysql_s3cr3t",
                "port" => Value::Null,
                "dbname" => "mysql_db",
                "host" => "localhost",
                "unix_socket" => "/path/to/mysqld.sock",
                "driverOptions" => driver_options.clone(),
                "idle_connection_ttl" => 600,
            ],
            at(&param, "primary"),
            "",
        );
        assert_equals(
            php_array![
                "user" => "replica_user",
                "password" => "replica_s3cr3t",
                "port" => Value::Null,
                "dbname" => "replica_db",
                "host" => "localhost",
                "unix_socket" => "/path/to/mysqld_replica.sock",
                "driverOptions" => driver_options,
            ],
            at(&arr(&at(&param, "replica")), "replica1"),
            "",
        );
        assert_equals(
            php_array!["engine" => "InnoDB"],
            at(&param, "defaultTableOptions"),
            "",
        );
    }

    fn testDbalSchemaManagerFactory(&self) {
        let container = self.load_container("dbal_schema_manager_factory");

        assert_dic_definition_method_call_once(
            &definition(
                &container,
                "doctrine.dbal.default_schema_manager_factory_connection.configuration",
            ),
            "setSchemaManagerFactory",
            Some(php_array![reference(
                "doctrine.dbal.default_schema_manager_factory"
            )]),
        );

        assert_dic_definition_method_call_once(
            &definition(
                &container,
                "doctrine.dbal.custom_schema_manager_factory_connection.configuration",
            ),
            "setSchemaManagerFactory",
            Some(php_array![reference("custom_factory")]),
        );
    }

    fn testDbalResultCache(&self) {
        let container = self.load_container("dbal_result_cache");

        assert_dic_definition_method_call_once(
            &definition(
                &container,
                "doctrine.dbal.connection_with_cache_connection.configuration",
            ),
            "setResultCache",
            Some(php_array![reference("example.cache")]),
        );

        assert_dic_definition_method_call_count(
            &definition(
                &container,
                "doctrine.dbal.connection_without_cache_connection.configuration",
            ),
            "setResultCache",
            &[],
            0,
        );
    }

    fn testLoadSimpleSingleConnection(&self) {
        let container = self.load_container("orm_service_simple_single_entity_manager");

        let def = definition(&container, "doctrine.dbal.default_connection");

        assert_dic_constructor_arguments(
            &def,
            php_array![
                php_array![
                    "dbname" => "db",
                    "host" => "localhost",
                    "port" => Value::Null,
                    "user" => "root",
                    "password" => Value::Null,
                    "driver" => "pdo_mysql",
                    "driverOptions" => php_array![],
                    "defaultTableOptions" => php_array![],
                    "idle_connection_ttl" => 600,
                ],
                reference("doctrine.dbal.default_connection.configuration"),
                php_array![],
            ],
        );

        let def = definition(&container, "doctrine.orm.default_entity_manager");
        assert_equals(ENTITY_MANAGER, class(&def), "");
        assert_same(Value::Null, def.factory(), "");

        assert_dic_constructor_arguments(
            &def,
            php_array![
                reference("doctrine.dbal.default_connection"),
                reference("doctrine.orm.default_configuration"),
                reference("doctrine.dbal.default_connection.event_manager"),
            ],
        );
    }

    /// The PDO driver doesn't require a database name to be to set when
    /// connecting to a database server
    fn testLoadSimpleSingleConnectionWithoutDbName(&self) {
        let container =
            self.load_container("orm_service_simple_single_entity_manager_without_dbname");

        assert_dic_constructor_arguments(
            &definition(&container, "doctrine.dbal.default_connection"),
            php_array![
                php_array![
                    "host" => "localhost",
                    "port" => Value::Null,
                    "user" => "root",
                    "password" => Value::Null,
                    "driver" => "pdo_mysql",
                    "driverOptions" => php_array![],
                    "defaultTableOptions" => php_array![],
                    "idle_connection_ttl" => 600,
                ],
                reference("doctrine.dbal.default_connection.configuration"),
                php_array![],
            ],
        );

        let def = definition(&container, "doctrine.orm.default_entity_manager");
        assert_equals(ENTITY_MANAGER, class(&def), "");

        assert_dic_constructor_arguments(
            &def,
            php_array![
                reference("doctrine.dbal.default_connection"),
                reference("doctrine.orm.default_configuration"),
                reference("doctrine.dbal.default_connection.event_manager"),
            ],
        );
    }

    fn testLoadSingleConnection(&self) {
        let container = self.load_container("orm_service_single_entity_manager");

        let def = definition(&container, "doctrine.dbal.default_connection");

        assert_dic_constructor_arguments(
            &def,
            php_array![
                php_array![
                    "host" => "localhost",
                    "driver" => "pdo_sqlite",
                    "driverOptions" => php_array![],
                    "user" => "sqlite_user",
                    "port" => Value::Null,
                    "password" => "sqlite_s3cr3t",
                    "dbname" => "sqlite_db",
                    "memory" => true,
                    "defaultTableOptions" => php_array![],
                    "idle_connection_ttl" => 600,
                ],
                reference("doctrine.dbal.default_connection.configuration"),
                php_array![],
            ],
        );

        let def = definition(&container, "doctrine.orm.default_entity_manager");
        assert_equals(ENTITY_MANAGER, class(&def), "");

        assert_dic_constructor_arguments(
            &def,
            php_array![
                reference("doctrine.dbal.default_connection"),
                reference("doctrine.orm.default_configuration"),
                reference("doctrine.dbal.default_connection.event_manager"),
            ],
        );

        let config_def = definition(&container, "doctrine.orm.default_configuration");
        assert_dic_definition_method_call_once(
            &config_def,
            "setDefaultRepositoryClassName",
            Some(php_array!["Acme\\Doctrine\\Repository"]),
        );
    }

    fn testLoadMultipleConnections(&self) {
        let container = self.load_container("orm_service_multiple_entity_managers");

        let def = definition(&container, "doctrine.dbal.conn1_connection");

        let args = def.arguments();
        let args0 = arr(&at(&args, 0));
        assert_equals("pdo_sqlite", at(&args0, "driver"), "");
        assert_equals("localhost", at(&args0, "host"), "");
        assert_equals("sqlite_user", at(&args0, "user"), "");
        assert_equals(
            "doctrine.dbal.conn1_connection.configuration",
            reference_id(&at(&args, 1)),
            "",
        );
        assert_equals(
            "doctrine.orm.em2_entity_manager",
            container
                .get_alias("doctrine.orm.entity_manager")
                .expect("alias")
                .id(),
            "",
        );

        let def = definition(&container, "doctrine.orm.em1_entity_manager");
        assert_equals(ENTITY_MANAGER, class(&def), "");

        let arguments = def.arguments();
        assert!(is_reference(&at(&arguments, 0)));
        assert_equals(
            "doctrine.dbal.conn1_connection",
            reference_id(&at(&arguments, 0)),
            "",
        );
        assert!(is_reference(&at(&arguments, 1)));
        assert_equals(
            "doctrine.orm.em1_configuration",
            reference_id(&at(&arguments, 1)),
            "",
        );

        let def = definition(&container, "doctrine.dbal.conn2_connection");

        let args = def.arguments();
        let args0 = arr(&at(&args, 0));
        assert_equals("pdo_sqlite", at(&args0, "driver"), "");
        assert_equals("localhost", at(&args0, "host"), "");
        assert_equals("sqlite_user", at(&args0, "user"), "");
        assert_equals(
            "doctrine.dbal.conn2_connection.configuration",
            reference_id(&at(&args, 1)),
            "",
        );

        let def = definition(&container, "doctrine.orm.em2_entity_manager");
        assert_equals(ENTITY_MANAGER, class(&def), "");

        let arguments = def.arguments();
        assert!(is_reference(&at(&arguments, 0)));
        assert_equals(
            "doctrine.dbal.conn2_connection",
            reference_id(&at(&arguments, 0)),
            "",
        );
        assert!(is_reference(&at(&arguments, 1)));
        assert_equals(
            "doctrine.orm.em2_configuration",
            reference_id(&at(&arguments, 1)),
            "",
        );

        let def = aliased_definition(&container, "doctrine.orm.em1_metadata_cache");
        assert_equals(PHP_ARRAY_ADAPTER, class(&def), "");

        let def = aliased_definition(&container, "doctrine.orm.em1_query_cache");
        assert_same(ARRAY_ADAPTER, class(&def), "");

        let def = aliased_definition(&container, "doctrine.orm.em1_result_cache");
        assert_same(ARRAY_ADAPTER, class(&def), "");
    }

    fn testEntityManagerMetadataCacheDriverConfiguration(&self) {
        let container = self.load_container("orm_service_multiple_entity_managers");

        let def = aliased_definition(&container, "doctrine.orm.em1_metadata_cache");
        assert_dic_definition_class(&def, PHP_ARRAY_ADAPTER);

        let def = aliased_definition(&container, "doctrine.orm.em2_metadata_cache");
        assert_dic_definition_class(&def, PHP_ARRAY_ADAPTER);
    }

    fn testSingleEntityManagerMultipleMappingBundleDefinitions(&self) {
        let container = self.load_container_with(
            "orm_single_em_bundle_mappings",
            &["XmlBundle", "AttributesBundle"],
            None,
        );

        let def = definition(&container, "doctrine.orm.default_metadata_driver");

        assert_dic_definition_method_call_at(
            0,
            &def,
            "addDriver",
            Some(php_array![
                reference("doctrine.orm.default_attribute_metadata_driver"),
                "Fixtures\\Bundles\\AttributesBundle\\Entity",
            ]),
            true,
        );

        assert_dic_definition_method_call_at(
            1,
            &def,
            "addDriver",
            Some(php_array![
                reference("doctrine.orm.default_xml_metadata_driver"),
                "Fixtures\\Bundles\\XmlBundle\\Entity",
            ]),
            true,
        );

        assert_dic_definition_method_call_at(
            2,
            &def,
            "addDriver",
            Some(php_array![
                reference("doctrine.orm.default_xml_metadata_driver"),
                "Fixtures\\Bundles\\XmlBundle",
            ]),
            true,
        );

        let dir = dir().expect("upstream/");
        let sep = DIRECTORY_SEPARATOR;
        let attr_def = definition(&container, "doctrine.orm.default_attribute_metadata_driver");
        assert_dic_constructor_arguments(
            &attr_def,
            php_array![php_array![format!(
                "{dir}{sep}Fixtures{sep}Bundles{sep}AttributesBundle{sep}Entity"
            )]],
        );

        let xml_def = definition(&container, "doctrine.orm.default_xml_metadata_driver");
        assert_dic_constructor_arguments(
            &xml_def,
            php_array![
                php_array![format!("{dir}{sep}Fixtures{sep}Bundles{sep}XmlBundle{sep}Resources{sep}config{sep}doctrine") => "Fixtures\\Bundles\\XmlBundle"],
                XML_DEFAULT_FILE_EXTENSION,
                true,
            ],
        );
    }

    /// Remove the attribute and keep the test in 3.0.x
    fn testMultipleEntityManagersMappingBundleDefinitions(&self) {
        let container = self.load_container_with(
            "orm_multiple_em_bundle_mappings",
            &["XmlBundle", "AttributesBundle"],
            None,
        );

        assert_equals(
            php_array![
                "em1" => "doctrine.orm.em1_entity_manager",
                "em2" => "doctrine.orm.em2_entity_manager",
            ],
            parameter(&container, "doctrine.entity_managers"),
            "Set of the existing EntityManagers names is incorrect.",
        );
        assert_equals(
            php_array!["em1" => "default", "em2" => "default"],
            parameter(&container, "doctrine.entity_manager_connections"),
            "Set of the connections used by the EntityManagers is incorrect.",
        );
        assert_equals(
            "%doctrine.entity_managers%",
            argument(&definition(&container, "doctrine"), 2),
            "Set of the existing EntityManagers names is incorrect.",
        );

        let def1 = definition(&container, "doctrine.orm.em1_metadata_driver");
        let def2 = definition(&container, "doctrine.orm.em2_metadata_driver");

        assert_dic_definition_method_call_at(
            0,
            &def1,
            "addDriver",
            Some(php_array![
                reference("doctrine.orm.em1_attribute_metadata_driver"),
                "Fixtures\\Bundles\\AttributesBundle\\Entity",
            ]),
            true,
        );

        assert_dic_definition_method_call_at(
            0,
            &def2,
            "addDriver",
            Some(php_array![
                reference("doctrine.orm.em2_xml_metadata_driver"),
                "Fixtures\\Bundles\\XmlBundle\\Entity",
            ]),
            true,
        );

        assert_dic_definition_method_call_at(
            1,
            &def2,
            "addDriver",
            Some(php_array![
                reference("doctrine.orm.em2_xml_metadata_driver"),
                "Fixtures\\Bundles\\XmlBundle",
            ]),
            true,
        );

        let dir = dir().expect("upstream/");
        let sep = DIRECTORY_SEPARATOR;
        let xml_def = definition(&container, "doctrine.orm.em2_xml_metadata_driver");
        assert_dic_constructor_arguments(
            &xml_def,
            php_array![
                php_array![format!("{dir}{sep}Fixtures{sep}Bundles{sep}XmlBundle{sep}Resources{sep}config{sep}doctrine") => "Fixtures\\Bundles\\XmlBundle"],
                XML_DEFAULT_FILE_EXTENSION,
                true,
            ],
        );
    }

    fn testSingleEntityManagerDefaultTableOptions(&self) {
        let container = self.load_container_with(
            "orm_single_em_default_table_options",
            &["XmlBundle", "AttributesBundle"],
            None,
        );

        let param = arr(&argument(
            &definition(&container, "doctrine.dbal.default_connection"),
            0,
        ));

        assert!(param.contains_key(&"defaultTableOptions".into()));

        let defaults = arr(&at(&param, "defaultTableOptions"));

        assert!(defaults.contains_key(&"charset".into()));
        assert!(defaults.contains_key(&"collation".into()));
        assert!(defaults.contains_key(&"engine".into()));

        assert_equals("utf8mb4", at(&defaults, "charset"), "");
        assert_equals("utf8mb4_unicode_ci", at(&defaults, "collation"), "");
        assert_equals("InnoDB", at(&defaults, "engine"), "");
    }

    fn testSetTypes(&self) {
        let container = self.load_container("dbal_types");

        assert_equals(
            php_array!["test" => php_array!["class" => test_class("TestType")]],
            parameter(&container, "doctrine.dbal.connection_factory.types"),
            "",
        );
        assert!(
            !argument(
                &definition(&container, "doctrine.dbal.connection_factory"),
                0
            )
            .is_null()
        );
    }

    fn testSetCustomFunctions(&self) {
        let container = self.load_container("orm_functions");

        let def = definition(&container, "doctrine.orm.default_configuration");
        assert_dic_definition_method_call_once(
            &def,
            "addCustomStringFunction",
            Some(php_array!["test_string", test_class("TestStringFunction")]),
        );
        assert_dic_definition_method_call_once(
            &def,
            "addCustomNumericFunction",
            Some(php_array![
                "test_numeric",
                test_class("TestNumericFunction")
            ]),
        );
        assert_dic_definition_method_call_once(
            &def,
            "addCustomDatetimeFunction",
            Some(php_array![
                "test_datetime",
                test_class("TestDatetimeFunction")
            ]),
        );
    }

    fn testSetNamingStrategy(&self) {
        let container = self.load_container("orm_namingstrategy");

        let def1 = definition(&container, "doctrine.orm.em1_configuration");
        let def2 = definition(&container, "doctrine.orm.em2_configuration");

        assert_dic_definition_method_call_once(
            &def1,
            "setNamingStrategy",
            Some(php_array![0 => reference("doctrine.orm.naming_strategy.default")]),
        );
        assert_dic_definition_method_call_once(
            &def2,
            "setNamingStrategy",
            Some(php_array![0 => reference("doctrine.orm.naming_strategy.underscore")]),
        );
    }

    fn testSetIdentityGenerationPreferences(&self) {
        let container = self.load_container("orm_identity_generation_preferences");

        let def1 = definition(&container, "doctrine.orm.em1_configuration");
        let def2 = definition(&container, "doctrine.orm.em2_configuration");

        assert_dic_definition_method_call_once(
            &def1,
            "setIdentityGenerationPreferences",
            Some(php_array![0 => php_array![POSTGRESQL_PLATFORM => GENERATOR_TYPE_IDENTITY]]),
        );
        assert_dic_definition_method_call_once(
            &def2,
            "setIdentityGenerationPreferences",
            Some(php_array![0 => php_array![POSTGRESQL_PLATFORM => GENERATOR_TYPE_SEQUENCE]]),
        );
    }

    fn testSetQuoteStrategy(&self) {
        let container = self.load_container("orm_quotestrategy");

        let def1 = definition(&container, "doctrine.orm.em1_configuration");
        let def2 = definition(&container, "doctrine.orm.em2_configuration");

        assert_dic_definition_method_call_once(
            &def1,
            "setQuoteStrategy",
            Some(php_array![0 => reference("doctrine.orm.quote_strategy.default")]),
        );
        assert_dic_definition_method_call_once(
            &def2,
            "setQuoteStrategy",
            Some(php_array![0 => reference("doctrine.orm.quote_strategy.ansi")]),
        );
    }

    fn testSetTypedFieldMapper(&self) {
        let container = self.load_container("orm_typedfieldmapper");

        let def = definition(&container, "doctrine.orm.default_configuration");

        assert_dic_definition_method_call_once(
            &def,
            "setTypedFieldMapper",
            Some(php_array![0 => reference("doctrine.orm.typed_field_mapper.default")]),
        );
    }

    fn testCacheConfig(
        &self,
        expected_class: Option<&str>,
        entity_manager_name: &str,
        cache_getter: Option<&str>,
    ) {
        let container = self.load_container("orm_caches");

        let entity_manager_id = format!("doctrine.orm.{entity_manager_name}_entity_manager");

        let em = get_entity_manager(container, &entity_manager_id);

        let Some(cache_getter) = cache_getter else {
            return;
        };

        let configuration = em.get_configuration();
        let cache = match cache_getter {
            "getMetadataCache" => configuration.get_metadata_cache(),
            other => panic!("{other} is not a cache getter of the provider"),
        };

        match expected_class {
            None => assert!(cache.is_none()),
            Some(expected_class) => {
                let cache = cache.expect("a cache");
                assert_eq!(Some(expected_class.to_owned()), pool_class(&cache));
            }
        }
    }

    #[expect(
        clippy::too_many_lines,
        reason = "upstream's test, assertion by assertion"
    )]
    fn testSecondLevelCache(&self) {
        let container = self.load_container("orm_second_level_cache");

        for id in [
            "doctrine.orm.default_configuration",
            "doctrine.orm.default_second_level_cache.cache_configuration",
            "doctrine.orm.default_second_level_cache.region_cache_driver",
            "doctrine.orm.default_second_level_cache.regions_configuration",
            "doctrine.orm.default_second_level_cache.default_cache_factory",
            "doctrine.orm.default_second_level_cache.logger_chain",
            "doctrine.orm.default_second_level_cache.logger_statistics",
            "doctrine.orm.default_second_level_cache.logger.my_service_logger1",
            "doctrine.orm.default_second_level_cache.logger.my_service_logger2",
            "doctrine.orm.default_second_level_cache.region.my_entity_region",
            "doctrine.orm.default_second_level_cache.region.my_service_region",
            "doctrine.orm.default_second_level_cache.region.my_query_region_filelock",
        ] {
            assert!(container.has(id), "{id}");
        }

        let slc_factory_def = definition(
            &container,
            "doctrine.orm.default_second_level_cache.default_cache_factory",
        );
        let slc_regions_conf_def = definition(
            &container,
            "doctrine.orm.default_second_level_cache.regions_configuration",
        );
        let my_entity_region_def = definition(
            &container,
            "doctrine.orm.default_second_level_cache.region.my_entity_region",
        );
        let logger_chain_def = definition(
            &container,
            "doctrine.orm.default_second_level_cache.logger_chain",
        );
        let logger_statistics_def = definition(
            &container,
            "doctrine.orm.default_second_level_cache.logger_statistics",
        );
        let my_query_region_def = definition(
            &container,
            "doctrine.orm.default_second_level_cache.region.my_query_region_filelock",
        );
        let cache_driver_def = aliased_definition(
            &container,
            "doctrine.orm.default_second_level_cache.region_cache_driver",
        );
        let config_def = definition(&container, "doctrine.orm.default_configuration");
        let slc_regions_conf_args = slc_regions_conf_def.arguments();
        let my_entity_region_args = my_entity_region_def.arguments();
        let my_query_region_args = my_query_region_def.arguments();
        let slc_factory_args = slc_factory_def.arguments();

        assert_dic_definition_class(&slc_factory_def, DEFAULT_CACHE_FACTORY);
        assert_dic_definition_class(&slc_regions_conf_def, REGIONS_CONFIGURATION);
        assert_dic_definition_class(&my_query_region_def, FILE_LOCK_REGION);
        assert_dic_definition_class(&my_entity_region_def, DEFAULT_REGION);
        assert_dic_definition_class(&logger_chain_def, CACHE_LOGGER_CHAIN);
        assert_dic_definition_class(&logger_statistics_def, STATISTICS_CACHE_LOGGER);
        assert_dic_definition_class(&cache_driver_def, ARRAY_ADAPTER);
        assert_dic_definition_method_call_once(
            &config_def,
            "setSecondLevelCacheConfiguration",
            None,
        );
        assert_dic_definition_method_call_count(&slc_factory_def, "setRegion", &[], 3);
        assert_dic_definition_method_call_count(&logger_chain_def, "setLogger", &[], 3);

        assert_equals(php_array![3600, 60], slc_regions_conf_args, "");

        assert!(is_reference(&at(&slc_factory_args, 0)));
        assert!(is_reference(&at(&slc_factory_args, 1)));

        assert!(is_reference(&at(&my_entity_region_args, 1)));
        assert!(is_reference(&at(&my_query_region_args, 0)));

        assert_equals("my_entity_region", at(&my_entity_region_args, 0), "");
        assert_equals(
            "doctrine.orm.default_second_level_cache.region.my_entity_region_driver",
            reference_id(&at(&my_entity_region_args, 1)),
            "",
        );
        assert_equals(600, at(&my_entity_region_args, 2), "");

        assert_equals(
            "doctrine.orm.default_second_level_cache.region.my_query_region",
            reference_id(&at(&my_query_region_args, 0)),
            "",
        );
        let lock_path = at(&my_query_region_args, 1);
        assert!(
            string(&lock_path).contains("/doctrine/orm/slc/filelock"),
            "{lock_path:?}"
        );
        assert_equals(60, at(&my_query_region_args, 2), "");

        assert_equals(
            "doctrine.orm.default_second_level_cache.regions_configuration",
            reference_id(&at(&slc_factory_args, 0)),
            "",
        );
        assert_equals(
            "doctrine.orm.default_second_level_cache.region_cache_driver",
            reference_id(&at(&slc_factory_args, 1)),
            "",
        );

        assert_same(
            php_array!["custom_slc_factory", "default"],
            argument(&definition(&container, "data_collector.doctrine"), 3),
            "",
        );
    }

    fn testSingleEMSetCustomFunctions(&self) {
        let container = self.load_container("orm_single_em_dql_functions");

        let def = definition(&container, "doctrine.orm.default_configuration");
        assert_dic_definition_method_call_once(
            &def,
            "addCustomStringFunction",
            Some(php_array!["test_string", test_class("TestStringFunction")]),
        );
    }

    fn testAddCustomHydrationMode(&self) {
        let container = self.load_container("orm_hydration_mode");

        let def = definition(&container, "doctrine.orm.default_configuration");
        assert_dic_definition_method_call_once(
            &def,
            "addCustomHydrationMode",
            Some(php_array![
                "test_hydrator",
                "Symfony\\Bundle\\DoctrineBundle\\Tests\\DependencyInjection\\TestHydrator"
            ]),
        );
    }

    fn testAddFilter(&self) {
        let container = self.load_container("orm_filters");

        let def = definition(&container, "doctrine.orm.default_configuration");
        let args = [
            php_array!["soft_delete", test_class("TestFilter")],
            php_array!["myFilter", test_class("TestFilter")],
        ];
        assert_dic_definition_method_call_count(&def, "addFilter", &args, 2);

        let def = definition(&container, "doctrine.orm.default_manager_configurator");
        assert_dic_constructor_arguments(
            &def,
            php_array![
                php_array!["soft_delete", "myFilter"],
                php_array!["myFilter" => php_array!["myParameter" => "myValue", "mySecondParameter" => "mySecondValue"]],
            ],
        );

        let entity_manager = get_entity_manager(container, "doctrine.orm.entity_manager");
        assert_eq!(2, entity_manager.get_filters().get_enabled_filters().len());
    }

    fn testResolveTargetEntity(&self) {
        let container = self.load_container("orm_resolve_target_entity");

        let def = definition(&container, "doctrine.orm.listeners.resolve_target_entity");
        assert_dic_definition_method_call_once(
            &def,
            "addResolveTargetEntity",
            Some(php_array![USER_INTERFACE, "MyUserClass", php_array![]]),
        );

        let mut tags = def.tags();
        tags.remove(&"container.no_preload".into());
        assert_equals(
            php_array![
                "doctrine.event_listener" => php_array![
                    php_array!["event" => "loadClassMetadata"],
                    php_array!["event" => "onClassMetadataNotFound"],
                ],
            ],
            tags,
            "",
        );
    }

    fn testSchemaIgnoreClasses(&self) {
        let container = self.load_container("orm_schema_ignore_classes");

        let def1 = definition(&container, "doctrine.orm.em1_configuration");

        assert_dic_definition_method_call_once(
            &def1,
            "setSchemaIgnoreClasses",
            Some(php_array![0 => php_array!["Class\\A", "Class\\B"]]),
        );
    }

    fn testFetchModeSubselectBatchSize(&self) {
        let container = self.load_container("orm_fetch_mode_subselect_batch_size");

        let def1 = definition(&container, "doctrine.orm.default_configuration");

        assert_dic_definition_method_call_once(
            &def1,
            "setEagerFetchBatchSize",
            Some(php_array![10000]),
        );
    }

    /// Upstream needs an ORM whose `Configuration` has
    /// `setUseSchemaEditorApi()` (3.8): the class registry declares it.
    fn testUseSchemaEditorApi(&self) {
        let container = self
            .load_container_of(ORM_CONFIGURATION, "orm_use_schema_editor_api", |class| {
                class
                    .methods
                    .push(MethodMetadata::public("setUseSchemaEditorApi"));
            })
            .expect("loadContainer()");

        let def1 = definition(&container, "doctrine.orm.em1_configuration");
        let def2 = definition(&container, "doctrine.orm.em2_configuration");

        assert_dic_definition_method_call_once(
            &def1,
            "setUseSchemaEditorApi",
            Some(php_array![true]),
        );
        assert_dic_definition_method_call_once(
            &def2,
            "setUseSchemaEditorApi",
            Some(php_array![false]),
        );
    }

    /// Upstream needs DBAL before 4.5, whose `Schema` has no `edit()`.
    fn testUseSchemaEditorApiRequiresDbal45(&self) {
        let result = self.load_container_of(SCHEMA, "orm_use_schema_editor_api", |class| {
            class.methods.retain(|method| method.name != "edit");
        });

        let Err(error) = result else {
            panic!("an exception was expected");
        };
        assert_eq!(error.class(), INVALID_CONFIGURATION_EXCEPTION);
        let message = error.message();
        assert!(
            message.contains(
                "The setting \"use_schema_editor_api\" requires doctrine/dbal 4.5 or higher."
            ),
            "{message}"
        );
    }

    fn testAttachEntityListeners(&self) {
        let container = self.load_container("orm_attach_entity_listener");

        let def = definition(
            &container,
            "doctrine.orm.default_listeners.attach_entity_listeners",
        );
        let calls = method_calls(&def);

        assert_dic_definition_method_call_count(&def, "addEntityListener", &[], 6);
        let mut tags = def.tags();
        tags.remove(&"container.no_preload".into());
        assert_equals(
            php_array![
                "doctrine.event_listener" => php_array![php_array!["event" => "loadClassMetadata"]],
            ],
            tags,
            "",
        );

        let expected = |entity: &str, listener: &str, event: &str, method: Value| {
            php_array![
                "addEntityListener",
                php_array![entity, listener, event, method]
            ]
        };
        let foo_entity = "ExternalBundles\\Entities\\FooEntity";
        let bar_entity = "ExternalBundles\\Entities\\BarEntity";
        let foo_listener = "MyBundles\\Listeners\\FooEntityListener";
        let bar_listener = "MyBundles\\Listeners\\BarEntityListener";

        assert_equals(
            calls[0].clone(),
            expected(foo_entity, foo_listener, "prePersist", Value::Null),
            "",
        );
        assert_equals(
            calls[1].clone(),
            expected(
                foo_entity,
                foo_listener,
                "postPersist",
                "postPersist".into(),
            ),
            "",
        );
        assert_equals(
            calls[2].clone(),
            expected(
                foo_entity,
                foo_listener,
                "postLoad",
                "postLoadHandler".into(),
            ),
            "",
        );
        assert_equals(
            calls[3].clone(),
            expected(bar_entity, bar_listener, "prePersist", "prePersist".into()),
            "",
        );
        assert_equals(
            calls[4].clone(),
            expected(
                bar_entity,
                bar_listener,
                "prePersist",
                "prePersistHandler".into(),
            ),
            "",
        );
        assert_equals(
            calls[5].clone(),
            expected(
                bar_entity,
                "MyBundles\\Listeners\\LogDeleteEntityListener",
                "postDelete",
                "postDelete".into(),
            ),
            "",
        );
    }

    fn testDbalAutoCommit(&self) {
        let container = self.load_container("dbal_auto_commit");

        let def = definition(&container, "doctrine.dbal.default_connection.configuration");
        assert_dic_definition_method_call_once(&def, "setAutoCommit", Some(php_array![false]));
    }

    fn testDbalOracleConnectstring(&self) {
        let container = self.load_container("dbal_oracle_connectstring");

        let config = arr(&argument(
            &definition(&container, "doctrine.dbal.default_connection"),
            0,
        ));
        assert_same(
            "scott@sales-server:1521/sales.us.example.com",
            at(&config, "connectstring"),
            "",
        );
    }

    fn testDbalOracleInstancename(&self) {
        let container = self.load_container("dbal_oracle_instancename");

        let config = arr(&argument(
            &definition(&container, "doctrine.dbal.default_connection"),
            0,
        ));
        assert_same("mySuperInstance", at(&config, "instancename"), "");
    }

    fn testDbalSchemaFilterNewConfig(&self) {
        let mut container = get_container(&[]);
        container.register_extension(Arc::new(DoctrineExtension::new()));
        add_pass(&mut container, Pass::new(DbalSchemaFilterPass));

        // ignore table1 table on "default" connection
        container
            .register(
                "dummy_filter1",
                Some(&test_class("DummySchemaAssetsFilter")),
            )
            .expect("register()")
            .set_arguments(php_array!["table1"])
            .add_tag("doctrine.dbal.schema_filter", PhpArray::new());

        // ignore table2 table on "connection2" connection
        container
            .register(
                "dummy_filter2",
                Some(&test_class("DummySchemaAssetsFilter")),
            )
            .expect("register()")
            .set_arguments(php_array!["table2"])
            .add_tag(
                "doctrine.dbal.schema_filter",
                php_array!["connection" => "connection2"],
            );

        let mut container = self
            .load_from_file(container, "dbal_schema_filter")
            .unwrap_or_else(|e| panic!("{}: {}", e.class(), e.message()));

        let asset_names = ["table1", "table2", "table3", "t_ignored"];
        let expected_connection_assets = [
            // ignores table1 + schema_filter applies
            ("connection1", vec!["table2", "table3"]),
            // ignores table2, no schema_filter applies
            ("connection2", vec!["table1", "table3", "t_ignored"]),
            // connection3 has no ignores, handled separately
        ];

        compile_container(&mut container)
            .unwrap_or_else(|e| panic!("{}: {}", e.class(), e.message()));

        for (connection_name, expected_tables) in expected_connection_assets {
            let id = format!("doctrine.dbal.{connection_name}_connection");
            let connection = container
                .get(&id, InvalidBehavior::Exception)
                .unwrap_or_else(|e| panic!("{id}: {}: {}", e.class(), e.message()))
                .and_then(|connection| ServiceObject::<ConnectionService>::of(&connection))
                .unwrap_or_else(|| panic!("{id} is not a connection"));
            let conn_config = connection.get_configuration();
            let filter = conn_config.get_schema_assets_filter();
            let filtered: Vec<&str> = asset_names
                .into_iter()
                .filter(|asset_name| filter(asset_name))
                .collect();
            assert_eq!(
                expected_tables, filtered,
                "Filtering for connection \"{connection_name}\""
            );
        }
    }

    fn testEntityListenerResolver(&self) {
        let container = self.load_container_with(
            "orm_entity_listener_resolver",
            &["XmlBundle"],
            Some(pass(EntityListenerPass)),
        );

        let def = definition(&container, "doctrine.orm.em1_configuration");
        assert_dic_definition_method_call_once(
            &def,
            "setEntityListenerResolver",
            Some(php_array!["doctrine.orm.em1_entity_listener_resolver"]),
        );

        let def = definition(&container, "doctrine.orm.em2_configuration");
        assert_dic_definition_method_call_once(
            &def,
            "setEntityListenerResolver",
            Some(php_array!["doctrine.orm.em2_entity_listener_resolver"]),
        );

        let listener = definition(&container, "doctrine.orm.em1_entity_listener_resolver");
        assert_dic_definition_method_call_once(
            &listener,
            "registerService",
            Some(php_array!["EntityListener", "entity_listener1"]),
        );

        let listener = definition(&container, "entity_listener_resolver");
        assert_dic_definition_method_call_once(
            &listener,
            "register",
            Some(php_array!["entity_listener2"]),
        );
    }

    fn testAttachEntityListenerTag(&self) {
        let mut container = get_container(&[]);
        container.register_extension(Arc::new(DoctrineExtension::new()));
        add_pass(&mut container, pass(EntityListenerPass));

        let mut container = self
            .load_from_file(container, "orm_attach_entity_listener_tag")
            .unwrap_or_else(|e| panic!("{}: {}", e.class(), e.message()));

        compile_container(&mut container).expect("compile");

        let invokable = test_class("Fixtures\\InvokableEntityListener");
        let listener = definition(&container, "doctrine.orm.em1_entity_listener_resolver");
        assert_dic_definition_method_call_count(
            &listener,
            "registerService",
            &[
                php_array!["ParentEntityListener", "children_entity_listener"],
                php_array!["EntityListener1", "entity_listener1"],
                php_array![invokable.as_str(), "invokable_entity_listener"],
                php_array![invokable.as_str(), "invokable_entity_listener"],
            ],
            4,
        );

        let listener = definition(&container, "doctrine.orm.em2_entity_listener_resolver");
        assert_dic_definition_method_call_once(
            &listener,
            "registerService",
            Some(php_array!["EntityListener2", "entity_listener2"]),
        );

        let attach_listener = definition(
            &container,
            "doctrine.orm.em1_listeners.attach_entity_listeners",
        );
        assert_dic_definition_method_call_at(
            1,
            &attach_listener,
            "addEntityListener",
            Some(php_array!["My/Entity1", "EntityListener1", "postLoad"]),
            true,
        );
        assert_dic_definition_method_call_at(
            2,
            &attach_listener,
            "addEntityListener",
            Some(php_array![
                "My/Entity1",
                invokable.as_str(),
                "loadClassMetadata",
                "__invoke"
            ]),
            true,
        );
        assert_dic_definition_method_call_at(
            3,
            &attach_listener,
            "addEntityListener",
            Some(php_array!["My/Entity1", invokable.as_str(), "postPersist"]),
            true,
        );
        assert_dic_definition_method_call_at(
            0,
            &attach_listener,
            "addEntityListener",
            Some(php_array!["My/Entity3", "ParentEntityListener", "postLoad"]),
            true,
        );

        let attach_listener = definition(
            &container,
            "doctrine.orm.em2_listeners.attach_entity_listeners",
        );
        assert_dic_definition_method_call_once(
            &attach_listener,
            "addEntityListener",
            Some(php_array![
                "My/Entity2",
                "EntityListener2",
                "preFlush",
                "preFlushHandler"
            ]),
        );
    }

    fn testAttachEntityListenersTwoConnections(&self) {
        let mut container = get_container(&["XmlBundle"]);
        container.register_extension(Arc::new(DoctrineExtension::new()));
        add_pass(
            &mut container,
            pass(RegisterEventListenersAndSubscribersPass::new(
                "doctrine.connections",
                "doctrine.dbal.%s_connection.event_manager",
                "doctrine",
            )),
        );

        let mut container = self
            .load_from_file(container, "orm_attach_entity_listeners_two_connections")
            .unwrap_or_else(|e| panic!("{}: {}", e.class(), e.message()));

        compile_container(&mut container).expect("compile");

        assert_same(
            php_array!["em1" => "default", "em2" => "foobar"],
            parameter(&container, "doctrine.entity_manager_connections"),
            "",
        );

        let default_event_manager =
            definition(&container, "doctrine.dbal.default_connection.event_manager");
        assert!(default_event_manager.method_calls().is_empty());
        let default_event_manager_arguments = default_event_manager.arguments();

        assert_same(
            php_array![
                php_array!["loadClassMetadata"],
                "doctrine.orm.em1_listeners.attach_entity_listeners"
            ],
            end(&arr(&at(&default_event_manager_arguments, 1))),
            "",
        );

        let foobar_event_manager =
            definition(&container, "doctrine.dbal.foobar_connection.event_manager");
        assert!(foobar_event_manager.method_calls().is_empty());
        let foobar_event_manager_arguments = foobar_event_manager.arguments();
        assert_same(
            php_array![
                php_array!["loadClassMetadata"],
                "doctrine.orm.em2_listeners.attach_entity_listeners"
            ],
            end(&arr(&at(&foobar_event_manager_arguments, 1))),
            "",
        );
    }

    fn testAttachLazyEntityListener(&self) {
        let mut container = get_container(&[]);
        container.register_extension(Arc::new(DoctrineExtension::new()));
        add_pass(&mut container, pass(EntityListenerPass));

        let mut container = self
            .load_from_file(container, "orm_attach_lazy_entity_listener")
            .unwrap_or_else(|e| panic!("{}: {}", e.class(), e.message()));

        compile_container(&mut container).expect("compile");

        let resolver1 = definition(&container, "doctrine.orm.em1_entity_listener_resolver");
        assert_dic_definition_method_call_at(
            0,
            &resolver1,
            "registerService",
            Some(php_array!["EntityListener1", "entity_listener1"]),
            true,
        );
        assert_dic_definition_method_call_at(
            1,
            &resolver1,
            "register",
            Some(php_array!["entity_listener3"]),
            true,
        );
        assert_dic_definition_method_call_at(
            2,
            &resolver1,
            "registerService",
            Some(php_array!["EntityListener4", "entity_listener4"]),
            true,
        );

        let service_locator_reference = argument(&resolver1, 0);
        assert!(is_reference(&service_locator_reference));
        let service_locator_definition =
            definition(&container, &reference_id(&service_locator_reference));
        assert_same(SERVICE_LOCATOR, class(&service_locator_definition), "");
        let service_locator_map = arr(&argument(&service_locator_definition, 0));
        assert_same(
            php_array!["entity_listener1", "entity_listener4"],
            PhpArray::list(service_locator_map.keys().map(Key::to_value)),
            "",
        );

        let resolver2 = container
            .find_definition("custom_entity_listener_resolver")
            .expect("custom_entity_listener_resolver");
        assert_dic_definition_method_call_once(
            &resolver2,
            "registerService",
            Some(php_array!["EntityListener2", "entity_listener2"]),
        );
    }

    fn testAttachLazyEntityListenerForCustomResolver(&self) {
        let mut container = get_container(&[]);
        container.register_extension(Arc::new(DoctrineExtension::new()));
        add_pass(&mut container, pass(EntityListenerPass));

        let mut container = self
            .load_from_file(container, "orm_entity_listener_custom_resolver")
            .unwrap_or_else(|e| panic!("{}: {}", e.class(), e.message()));

        compile_container(&mut container).expect("compile");

        let resolver = definition(&container, "custom_entity_listener_resolver");
        assert!(resolver.is_public());
        assert!(
            resolver.arguments().is_empty(),
            "We must not change the arguments for custom services."
        );
        assert_dic_definition_method_call_once(
            &resolver,
            "registerService",
            Some(php_array!["EntityListener", "entity_listener"]),
        );
        assert!(definition(&container, "entity_listener").is_public());
    }

    fn testLazyEntityListenerResolverWithoutCorrectInterface(&self) {
        let mut container = get_container(&[]);
        container.register_extension(Arc::new(DoctrineExtension::new()));
        add_pass(&mut container, pass(EntityListenerPass));

        let mut container = self
            .load_from_file(
                container,
                "orm_entity_listener_lazy_resolver_without_interface",
            )
            .unwrap_or_else(|e| panic!("{}: {}", e.class(), e.message()));

        assert_throws(
            compile_container(&mut container),
            "InvalidArgumentException",
            Some("EntityListenerServiceResolver"),
        );
    }

    fn testPrivateLazyEntityListener(&self) {
        let mut container = get_container(&[]);
        container.register_extension(Arc::new(DoctrineExtension::new()));
        add_pass(&mut container, pass(EntityListenerPass));

        let mut container = self
            .load_from_file(container, "orm_entity_listener_lazy_private")
            .unwrap_or_else(|e| panic!("{}: {}", e.class(), e.message()));

        compile_container(&mut container).expect("compile");

        assert!(definition(&container, "doctrine.orm.em1_entity_listener_resolver").is_public());
    }

    fn testAbstractEntityListener(&self) {
        let mut container = get_container(&[]);
        container.register_extension(Arc::new(DoctrineExtension::new()));
        add_pass(&mut container, pass(EntityListenerPass));

        let mut container = self
            .load_from_file(container, "orm_entity_listener_abstract")
            .unwrap_or_else(|e| panic!("{}: {}", e.class(), e.message()));

        match compile_container(&mut container) {
            Ok(()) => panic!(
                "Failed asserting that exception of type \"InvalidArgumentException\" is thrown."
            ),
            Err(e) => {
                assert!(
                    instance_of(&e.class(), "InvalidArgumentException"),
                    "{}",
                    e.class()
                );
                let message = e.message();
                // '/The service ".*" must not be abstract\./'
                assert!(
                    message
                        .strip_prefix("The service \"")
                        .and_then(|rest| rest.split_once("\" must not be abstract."))
                        .is_some(),
                    "{message}"
                );
            }
        }
    }

    fn testRepositoryFactory(&self) {
        let container = self.load_container("orm_repository_factory");

        let def = definition(&container, "doctrine.orm.default_configuration");
        assert_dic_definition_method_call_once(
            &def,
            "setRepositoryFactory",
            Some(php_array!["repository_factory"]),
        );
    }

    fn testDisableSchemaValidation(&self) {
        let container = self.load_container("dbal_collect_schema_errors_enable");
        let collector_definition = definition(&container, "data_collector.doctrine");
        assert_same(true, at(&collector_definition.arguments(), 1), "");

        let container = self.load_container("dbal_collect_schema_errors_disable");
        let collector_definition = definition(&container, "data_collector.doctrine");
        assert_same(false, at(&collector_definition.arguments(), 1), "");

        let container = self.load_container("dbal_collect_schema_errors_disable_no_profiling");
        let collector_definition = definition(&container, "data_collector.doctrine");
        assert_same(false, at(&collector_definition.arguments(), 1), "");
    }

    fn testNativeLazyObjectsWithoutConfig(&self) {
        assert!(native_lazy_objects_enabled(
            self.load_container("orm_native_lazy_objects_default")
        ));
    }

    fn testNativeLazyObjectsWithConfigTrue(&self) {
        assert!(native_lazy_objects_enabled(
            self.load_container("orm_native_lazy_objects_enable")
        ));
    }

    fn testNativeLazyObjectsWithConfigFalse(&self) {
        assert_throws(
            self.try_load_container("orm_native_lazy_objects_disable", &["XmlBundle"], None),
            INVALID_CONFIGURATION_EXCEPTION,
            None,
        );
    }

    /// `loadContainer($fixture)`.
    fn load_container(&self, fixture: &str) -> ContainerBuilder {
        self.load_container_with(fixture, &["XmlBundle"], None)
    }

    /// `loadContainer($fixture, $bundles, $compilerPass)`.
    fn load_container_with(
        &self,
        fixture: &str,
        bundles: &[&str],
        compiler_pass: Option<Pass>,
    ) -> ContainerBuilder {
        self.try_load_container(fixture, bundles, compiler_pass)
            .unwrap_or_else(|e| panic!("{fixture}: {}: {}", e.class(), e.message()))
    }

    /// `loadContainer($fixture)` where the class `class` is as `change`
    /// makes it, or what it throws.
    fn load_container_of(
        &self,
        class: &str,
        fixture: &str,
        change: impl FnOnce(&mut ClassMetadata),
    ) -> Result<ContainerBuilder> {
        let mut container = get_container(&["XmlBundle"]);
        let mut classes = (*container.class_registry()).clone();
        let mut metadata = classes.class(class).map_or_else(
            || ClassMetadata::class(class),
            |metadata| (*metadata).clone(),
        );
        change(&mut metadata);
        classes.add_class(metadata);
        container.set_class_registry(Arc::new(classes));
        container.register_extension(Arc::new(DoctrineExtension::new()));

        let mut container = self.load_from_file(container, fixture)?;
        compile_container(&mut container)?;

        Ok(container)
    }

    /// `loadContainer()`, or what it throws.
    fn try_load_container(
        &self,
        fixture: &str,
        bundles: &[&str],
        compiler_pass: Option<Pass>,
    ) -> Result<ContainerBuilder> {
        let mut container = get_container(bundles);
        container.register_extension(Arc::new(DoctrineExtension::new()));

        let mut container = self.load_from_file(container, fixture)?;

        if let Some(compiler_pass) = compiler_pass {
            add_pass(&mut container, compiler_pass);
        }

        compile_container(&mut container)?;

        Ok(container)
    }
}

/// `$container->get('doctrine.orm.entity_manager')->getConfiguration()->isNativeLazyObjectsEnabled()`.
fn native_lazy_objects_enabled(container: ContainerBuilder) -> bool {
    get_entity_manager(container, "doctrine.orm.entity_manager")
        .get_configuration()
        .is_native_lazy_objects_enabled()
}

/// `$container->get($id)` of an entity manager, initialized: the entity
/// managers are lazy services, whose proxy the builder makes only once
/// it is shared (PHP's builder makes the proxy itself).
fn get_entity_manager(container: ContainerBuilder, id: &str) -> Arc<dyn EntityManagerInterface> {
    let shared = loader::shared(container);
    let proxy = {
        let mut builder = loader::lock(&shared);
        builder.set_shared(Arc::downgrade(&shared));
        builder
            .get(id, InvalidBehavior::Exception)
            .unwrap_or_else(|e| panic!("{id}: {}: {}", e.class(), e.message()))
            .unwrap_or_else(|| panic!("{id} is not set"))
    };
    let entity_manager = initialize_lazy_object(&proxy)
        .unwrap_or_else(|e| panic!("{id}: {}: {}", e.class(), e.message()));
    ObjectManagerObject::entity_manager_of(&entity_manager)
        .unwrap_or_else(|| panic!("{id} is not an EntityManager"))
}

/// `$container->addCompilerPass($pass)`.
fn add_pass(container: &mut ContainerBuilder, pass: Pass) {
    container
        .add_compiler_pass(pass, PassType::BeforeOptimization, 0)
        .expect("addCompilerPass()");
}

/// `getContainer($bundles)`.
pub fn get_container(bundles: &[&str]) -> ContainerBuilder {
    let dir = dir().expect("upstream/");
    let (map, metadata_map) = self::bundles(bundles);
    let temp_dir = env::temp_dir()
        .to_string_lossy()
        .trim_end_matches(['/', '\\'])
        .to_owned();

    let mut container = ContainerBuilder::with_parameter_bag(
        ParameterBag::new(&php_array![
        "kernel.debug" => false,
        "kernel.bundles" => map,
        "kernel.cache_dir" => temp_dir.as_str(),
        "kernel.build_dir" => temp_dir.as_str(),
        "kernel.environment" => "test",
        "kernel.root_dir" => format!("{dir}/../../"), // src dir
        "kernel.project_dir" => format!("{dir}/../../"), // src dir
        "kernel.bundles_metadata" => metadata_map,
        "container.build_id" => uniqid(),
        ])
        .expect("ParameterBag"),
    );
    container.set_class_registry(classes());

    // Register dummy cache services so we don't have to load the FrameworkExtension
    for id in ["cache.system", "cache.app"] {
        let def = Definition::new(Some(ARRAY_ADAPTER), PhpArray::new());
        def.set_public(true);
        container.set_definition(id, def).expect("setDefinition()");
    }

    container
}

/// `uniqid()`.
fn uniqid() -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    format!("{:08x}{:05x}", now.as_secs(), now.subsec_micros())
}

/// `compileContainer($container)`.
pub fn compile_container(container: &mut ContainerBuilder) -> Result<()> {
    let pass_config = container.get_compiler_pass_config();
    pass_config.set_optimization_passes(vec![Pass::new(ResolveChildDefinitionsPass::new())]);
    pass_config.set_removing_passes(Vec::new());
    pass_config.add_pass(
        Pass::new(RegisterDbalTypePass),
        PassType::BeforeOptimization,
        -10,
    );
    container.compile(false)
}

/// `$definition->getClass()`.
fn class(definition: &Definition) -> Value {
    definition.class().map_or(Value::Null, Value::from)
}

/// `$container->getParameter($name)`.
fn parameter(container: &ContainerBuilder, name: &str) -> Value {
    container
        .get_parameter(name)
        .unwrap_or_else(|e| panic!("{name}: {}", e.message()))
}

/// `$value instanceof Reference`.
fn is_reference(value: &Value) -> bool {
    symfony_dependency_injection::Reference::from_value(value).is_some()
}

/// `(string) $reference`.
fn reference_id(value: &Value) -> String {
    symfony_dependency_injection::Reference::from_value(value)
        .map_or_else(|| string(value), |reference| reference.id().to_owned())
}

/// `(string) $value`.
fn string(value: &Value) -> String {
    value
        .to_php_string()
        .map_or_else(String::new, |s| s.to_string_lossy().into_owned())
}

/// `end($array)`.
fn end(array: &PhpArray) -> Value {
    array.values().last().cloned().unwrap_or(Value::Bool(false))
}

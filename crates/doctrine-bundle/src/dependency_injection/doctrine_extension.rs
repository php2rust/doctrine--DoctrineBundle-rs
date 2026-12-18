//! Port of Doctrine\Bundle\DoctrineBundle\DependencyInjection\DoctrineExtension:
//! the DBAL and ORM service definitions of the `doctrine` configuration.
//!
//! `class_exists()`, `interface_exists()` and `method_exists()` look in the
//! container's class registry (what the application has installed).
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project; distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle src/DependencyInjection/DoctrineExtension.php

#![expect(
    clippy::disallowed_types,
    reason = "attribute configurators and loaders are shared callables (Arc), as the container stores them"
)]

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use php_value::{Key, PhpArray, Value, ops, path, php_array};
use symfony_config::FileLocator;
use symfony_config::definition::ConfigurationInterface;
use symfony_config::loader::LoaderInterface;
use symfony_dependency_injection::argument::ServiceLocatorArgument;
use symfony_dependency_injection::class_metadata::{
    AttributeMetadata, ClassKind, ClassRegistry, Reflector,
};
use symfony_dependency_injection::compiler::attribute_argument;
use symfony_dependency_injection::container_builder::{
    AttributeConfiguratorReflector, TrackContents,
};
use symfony_dependency_injection::extension::extension_trait::with_shared;
use symfony_dependency_injection::extension::{Extension, ExtensionInterface};
use symfony_dependency_injection::loader::{
    PhpFileLoader, SharedContainer, from_config_error, lock,
};
use symfony_dependency_injection::{
    Alias, ContainerBuilder, Definition, Error, ErrorKind, Reference, Result,
};
use symfony_finder::fs;

use super::compiler::{
    entity_auto_discovery_pass, id_generator_pass, register_dbal_type_pass,
    service_repository_compiler_pass,
};
use super::configuration::Configuration;
use crate::config::{CONFIG_DIR, php_files};

/// `DoctrineExtension::class`.
pub const CLASS: &str = "Doctrine\\Bundle\\DoctrineBundle\\DependencyInjection\\DoctrineExtension";

const AS_DBAL_TYPE: &str = "Doctrine\\Bundle\\DoctrineBundle\\Attribute\\AsDbalType";
const AS_DOCTRINE_LISTENER: &str =
    "Doctrine\\Bundle\\DoctrineBundle\\Attribute\\AsDoctrineListener";
const AS_ENTITY_LISTENER: &str = "Doctrine\\Bundle\\DoctrineBundle\\Attribute\\AsEntityListener";
const AS_MIDDLEWARE: &str = "Doctrine\\Bundle\\DoctrineBundle\\Attribute\\AsMiddleware";
const DOCTRINE_METADATA_CACHE_WARMER: &str =
    "Doctrine\\Bundle\\DoctrineBundle\\CacheWarmer\\DoctrineMetadataCacheWarmer";
const REGEX_SCHEMA_ASSET_FILTER: &str =
    "Doctrine\\Bundle\\DoctrineBundle\\Dbal\\RegexSchemaAssetFilter";
const BUNDLE_CLASS_METADATA_FACTORY: &str =
    "Doctrine\\Bundle\\DoctrineBundle\\Mapping\\ClassMetadataFactory";
const CONTAINER_ENTITY_LISTENER_RESOLVER: &str =
    "Doctrine\\Bundle\\DoctrineBundle\\Mapping\\ContainerEntityListenerResolver";
const DOCTRINE_EXTRACTOR: &str =
    "Doctrine\\Bundle\\DoctrineBundle\\PropertyInfo\\DoctrineExtractor";
const SERVICE_ENTITY_REPOSITORY_INTERFACE: &str =
    "Doctrine\\Bundle\\DoctrineBundle\\Repository\\ServiceEntityRepositoryInterface";
const DBAL_CONNECTION: &str = "Doctrine\\DBAL\\Connection";
const PRIMARY_READ_REPLICA_CONNECTION: &str =
    "Doctrine\\DBAL\\Connections\\PrimaryReadReplicaConnection";
const DBAL_MIDDLEWARE: &str = "Doctrine\\DBAL\\Driver\\Middleware";
const CACHE_CONFIGURATION: &str = "Doctrine\\ORM\\Cache\\CacheConfiguration";
const DEFAULT_CACHE_FACTORY: &str = "Doctrine\\ORM\\Cache\\DefaultCacheFactory";
const CACHE_LOGGER_CHAIN: &str = "Doctrine\\ORM\\Cache\\Logging\\CacheLoggerChain";
const STATISTICS_CACHE_LOGGER: &str = "Doctrine\\ORM\\Cache\\Logging\\StatisticsCacheLogger";
const DEFAULT_REGION: &str = "Doctrine\\ORM\\Cache\\Region\\DefaultRegion";
const FILE_LOCK_REGION: &str = "Doctrine\\ORM\\Cache\\Region\\FileLockRegion";
const REGIONS_CONFIGURATION: &str = "Doctrine\\ORM\\Cache\\RegionsConfiguration";
const ORM_CONFIGURATION: &str = "Doctrine\\ORM\\Configuration";
const ENTITY_MANAGER_INTERFACE: &str = "Doctrine\\ORM\\EntityManagerInterface";
const ABSTRACT_ID_GENERATOR: &str = "Doctrine\\ORM\\Id\\AbstractIdGenerator";
const ORM_CLASS_METADATA_FACTORY: &str = "Doctrine\\ORM\\Mapping\\ClassMetadataFactory";
const ATTRIBUTE_DRIVER: &str = "Doctrine\\ORM\\Mapping\\Driver\\AttributeDriver";
const SIMPLIFIED_XML_DRIVER: &str = "Doctrine\\ORM\\Mapping\\Driver\\SimplifiedXmlDriver";
const EMBEDDABLE: &str = "Doctrine\\ORM\\Mapping\\Embeddable";
const ENTITY: &str = "Doctrine\\ORM\\Mapping\\Entity";
const MAPPED_SUPERCLASS: &str = "Doctrine\\ORM\\Mapping\\MappedSuperclass";
const AUTOLOADER: &str = "Doctrine\\ORM\\Proxy\\Autoloader";
const ATTACH_ENTITY_LISTENERS_LISTENER: &str =
    "Doctrine\\ORM\\Tools\\AttachEntityListenersListener";
const DEBUG_EVENT_MANAGER_DOCTRINE_COMMAND: &str =
    "Doctrine\\ORM\\Tools\\Console\\Command\\Debug\\DebugEventManagerDoctrineCommand";
const UNIT_OF_WORK: &str = "Doctrine\\ORM\\UnitOfWork";
const CLASS_NAMES: &str = "Doctrine\\Persistence\\Mapping\\Driver\\ClassNames";
const MAPPING_DRIVER_CHAIN: &str = "Doctrine\\Persistence\\Mapping\\Driver\\MappingDriverChain";
const PHP_DRIVER: &str = "Doctrine\\Persistence\\Mapping\\Driver\\PHPDriver";
const STATIC_PHP_DRIVER: &str = "Doctrine\\Persistence\\Mapping\\Driver\\StaticPHPDriver";
const CONSOLE_ENTITY_VALUE_RESOLVER: &str =
    "Symfony\\Bridge\\Doctrine\\ArgumentResolver\\Console\\EntityValueResolver";
const MAP_ENTITY: &str = "Symfony\\Bridge\\Doctrine\\Attribute\\MapEntity";
const ULID_GENERATOR: &str = "Symfony\\Bridge\\Doctrine\\IdGenerator\\UlidGenerator";
const UUID_GENERATOR: &str = "Symfony\\Bridge\\Doctrine\\IdGenerator\\UuidGenerator";
const DEBUG_QUERY: &str = "Symfony\\Bridge\\Doctrine\\Middleware\\Debug\\Query";
const IDLE_CONNECTION_LISTENER: &str =
    "Symfony\\Bridge\\Doctrine\\Middleware\\IdleConnection\\Listener";
const ENTITY_EXISTS_VALIDATOR: &str =
    "Symfony\\Bridge\\Doctrine\\Validator\\Constraints\\EntityExistsValidator";
const DOCTRINE_LOADER: &str = "Symfony\\Bridge\\Doctrine\\Validator\\DoctrineLoader";
const ARRAY_ADAPTER: &str = "Symfony\\Component\\Cache\\Adapter\\ArrayAdapter";
const PHP_ARRAY_ADAPTER: &str = "Symfony\\Component\\Cache\\Adapter\\PhpArrayAdapter";
const CONSOLE_VALUE_RESOLVER_INTERFACE: &str =
    "Symfony\\Component\\Console\\ArgumentResolver\\ValueResolver\\ValueResolverInterface";
const SERVICES_RESETTER_INTERFACE: &str =
    "Symfony\\Component\\DependencyInjection\\ServicesResetterInterface";
const SHUTDOWN_INTERFACE: &str = "Symfony\\Contracts\\Service\\ShutdownInterface";
const COMPILED_EXPRESSION_LANGUAGE: &str =
    "Symfony\\Component\\ExpressionLanguage\\CompiledExpressionLanguage";
const EXPRESSION_LANGUAGE: &str = "Symfony\\Component\\ExpressionLanguage\\ExpressionLanguage";
const ABSTRACT_TYPE: &str = "Symfony\\Component\\Form\\AbstractType";
const FORM_TYPE_GUESSER_INTERFACE: &str = "Symfony\\Component\\Form\\FormTypeGuesserInterface";
const MESSAGE_BUS_INTERFACE: &str = "Symfony\\Component\\Messenger\\MessageBusInterface";
const POSTGRE_SQL_NOTIFY_ON_IDLE_LISTENER: &str =
    "Symfony\\Component\\Messenger\\Bridge\\Doctrine\\EventListener\\PostgreSqlNotifyOnIdleListener";
const DOCTRINE_TRANSPORT_FACTORY: &str =
    "Symfony\\Component\\Messenger\\Bridge\\Doctrine\\Transport\\DoctrineTransportFactory";
const PROPERTY_INFO_EXTRACTOR_INTERFACE: &str =
    "Symfony\\Component\\PropertyInfo\\PropertyInfoExtractorInterface";
const CONSTRAINT_VALIDATOR: &str = "Symfony\\Component\\Validator\\ConstraintValidator";
const VALIDATOR_LOADER_INTERFACE: &str =
    "Symfony\\Component\\Validator\\Mapping\\Loader\\LoaderInterface";

/// `ConnectionFactory::DEFAULT_SCHEME_MAP`.
const DEFAULT_SCHEME_MAP: [(&str, &str); 9] = [
    ("db2", "ibm_db2"),
    ("mssql", "pdo_sqlsrv"),
    ("mysql", "pdo_mysql"),
    ("mysql2", "pdo_mysql"),
    ("postgres", "pdo_pgsql"),
    ("postgresql", "pdo_pgsql"),
    ("pgsql", "pdo_pgsql"),
    ("sqlite", "pdo_sqlite"),
    ("sqlite3", "pdo_sqlite"),
];

/// `SimplifiedXmlDriver::DEFAULT_FILE_EXTENSION`.
const XML_DEFAULT_FILE_EXTENSION: &str = ".orm.xml";

/// `Events::loadClassMetadata`, `Events::onClassMetadataNotFound`.
const LOAD_CLASS_METADATA: &str = "loadClassMetadata";
const ON_CLASS_METADATA_NOT_FOUND: &str = "onClassMetadataNotFound";

/// The extension's state between calls (upstream's private properties).
#[derive(Debug, Default)]
struct State {
    /// `$aliasMap`: alias => namespace.
    alias_map: PhpArray,
    /// `$drivers`: driver type => prefix => path.
    drivers: Vec<(String, PhpArray)>,
    default_connection: String,
    /// `$entityManagerConnections`: entity manager => connection.
    entity_manager_connections: PhpArray,
}

/// `final class DoctrineExtension extends Extension`.
#[derive(Debug)]
pub struct DoctrineExtension {
    base: Extension,
    state: Mutex<State>,
}

impl Default for DoctrineExtension {
    fn default() -> Self {
        Self::new()
    }
}

/// `$array[$key] ?? null`.
fn get<'a>(array: &'a PhpArray, key: &str) -> &'a Value {
    static NULL: Value = Value::Null;
    array.get(&Key::from(key)).unwrap_or(&NULL)
}

/// `$array[$key]` as an array (`[]` for anything else).
fn array(array: &PhpArray, key: &str) -> PhpArray {
    get(array, key).as_array().cloned().unwrap_or_default()
}

/// `isset($array[$key])`.
fn isset(array: &PhpArray, key: &str) -> bool {
    !get(array, key).is_null()
}

/// A value as a string (PHP's string conversion of a scalar).
fn string(v: &Value) -> String {
    v.to_php_string()
        .map_or_else(String::new, |s| s.to_string_lossy().into_owned())
}

/// A key as a string.
fn key_string(key: &Key) -> String {
    String::from_utf8_lossy(&key.bytes()).into_owned()
}

/// `new Reference($id)` as a value.
fn reference(id: &str) -> Value {
    Value::from(Reference::new(id))
}

/// `new Alias($id, false)`.
fn private_alias(id: &str) -> Alias {
    Alias::new(id, false)
}

/// `class_exists($class)` (or `interface_exists()` with `interface`)
/// through the class registry.
fn exists(registry: &ClassRegistry, class: &str, interface: bool) -> bool {
    registry.class(class).is_some_and(|c| {
        if interface {
            c.kind == ClassKind::Interface
        } else {
            matches!(c.kind, ClassKind::Class | ClassKind::Enum)
        }
    })
}

/// `method_exists($class, $method)` through the class registry.
fn method_exists(registry: &ClassRegistry, class: &str, method: &str) -> bool {
    registry
        .class(class)
        .is_some_and(|c| registry.find_method(&c, method).is_some())
}

/// `getObjectManagerElementName($name)`.
fn element_name(name: &str) -> String {
    format!("doctrine.orm.{name}")
}

/// `getMappingObjectDefaultName()`.
const MAPPING_OBJECT_DEFAULT_NAME: &str = "Entity";

/// `getMappingResourceExtension()`.
const MAPPING_RESOURCE_EXTENSION: &str = "orm";

/// `getMappingResourceConfigDirectory($bundleDir)`.
fn mapping_resource_config_directory(bundle_dir: Option<&str>) -> &'static str {
    if bundle_dir.is_some_and(|dir| fs::is_dir(format!("{dir}/config/doctrine").as_bytes())) {
        return "config/doctrine";
    }

    "Resources/config/doctrine"
}

/// `getMetadataDriverClass($driverType)`.
fn metadata_driver_class(driver_type: &str) -> Result<&'static str> {
    Ok(match driver_type {
        "driver_chain" => MAPPING_DRIVER_CHAIN,
        "xml" => SIMPLIFIED_XML_DRIVER,
        "php" => PHP_DRIVER,
        "staticphp" => STATIC_PHP_DRIVER,
        "attribute" => ATTRIBUTE_DRIVER,
        _ => {
            return Err(logic_exception(format!(
                "Unknown \"{driver_type}\" metadata driver type."
            )));
        }
    })
}

/// PHP's `\LogicException` (upstream's `use LogicException;`).
fn logic_exception(message: impl Into<String>) -> Error {
    Error::new(ErrorKind::Other("LogicException".to_owned()), message)
}

/// PHP's `\InvalidArgumentException` (upstream's `use InvalidArgumentException;`).
fn invalid_argument_exception(message: impl Into<String>) -> Error {
    Error::new(
        ErrorKind::Other("InvalidArgumentException".to_owned()),
        message,
    )
}

/// `missingEntityAutoDiscoveryRequirement()`. The ported container has
/// `findTaggedResourceIds()`; the type of `AttributeDriver::__construct()`'s
/// `$paths` comes from the class registry.
fn missing_entity_auto_discovery_requirement(registry: &ClassRegistry) -> Option<&'static str> {
    let union = registry
        .class(ATTRIBUTE_DRIVER)
        .and_then(|class| registry.find_method(&class, "__construct"))
        .and_then(|(_, method)| method.parameters.into_iter().find(|p| p.name == "paths"))
        .and_then(|paths| paths.type_)
        .is_some_and(|type_| type_.contains('|'));
    if union {
        return None;
    }
    Some("doctrine/orm 3.6 (AttributeDriver accepting a ClassLocator)")
}

/// `$x !== null ? ... : ...` for an attribute argument with a default.
fn attribute_value(
    attribute: &AttributeMetadata,
    position: i64,
    name: &str,
    default: Value,
) -> Value {
    attribute_argument(attribute, position, name).unwrap_or(default)
}

impl DoctrineExtension {
    /// `new DoctrineExtension()`.
    pub fn new() -> Self {
        Self {
            base: Extension::new(CLASS),
            state: Mutex::new(State::default()),
        }
    }

    /// The `Extension` base.
    pub const fn base(&self) -> &Extension {
        &self.base
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "the state holds plain data, so a panic while it is locked leaves it usable"
    )]
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `load()` on the shared container.
    fn load_shared(&self, configs: &[PhpArray], shared: &SharedContainer) -> Result<()> {
        let debug = lock(shared).get_parameter("kernel.debug")?.is_truthy();
        let configuration = Configuration::new(debug);
        let config = self.process_configuration_prepending_defaults(configuration, configs)?;

        let ctx = Ctx::new(shared);
        let dbal = array(&config, "dbal");
        if !dbal.is_empty() {
            self.dbal_load(dbal.clone(), &ctx)?;

            load_messenger_services(&ctx)?;
        }

        let orm = array(&config, "orm");
        if orm.is_empty() {
            return Ok(());
        }

        if dbal.is_empty() {
            return Err(logic_exception(
                "Configuring the ORM layer requires to configure the DBAL layer as well.",
            ));
        }

        self.orm_load(orm, &ctx)
    }

    /// `processConfigurationPrependingDefaults($configuration, $configs)`.
    fn process_configuration_prepending_defaults(
        &self,
        configuration: Configuration,
        configs: &[PhpArray],
    ) -> Result<PhpArray> {
        let config = self.base.process_configuration(&configuration, configs)?;
        let mut config_to_add = PhpArray::new();

        // if no DB connection defined, prepend an empty one for the default
        // connection name in order to make Symfony Config resolve the default
        // values
        if isset(&config, "dbal") && array(&array(&config, "dbal"), "connections").is_empty() {
            let default = match get(&array(&config, "dbal"), "default_connection") {
                Value::Null => "default".to_owned(),
                v => string(v),
            };
            config_to_add.insert(
                "dbal",
                Value::from(
                    php_array!["connections" => php_array![default.as_str() => PhpArray::new()]],
                ),
            );
        }

        // if no EM defined, prepend an empty one for the default EM name in
        // order to make Symfony Config resolve the default values
        if isset(&config, "orm") && array(&array(&config, "orm"), "entity_managers").is_empty() {
            let default = match get(&array(&config, "orm"), "default_entity_manager") {
                Value::Null => "default".to_owned(),
                v => string(v),
            };
            config_to_add.insert(
                "orm",
                Value::from(
                    php_array!["entity_managers" => php_array![default.as_str() => PhpArray::new()]],
                ),
            );
        }

        if config_to_add.is_empty() {
            return Ok(config);
        }

        let mut configs_with_defaults = vec![config_to_add];
        configs_with_defaults.extend(configs.iter().cloned());
        self.base
            .process_configuration(&configuration, &configs_with_defaults)
    }

    /// `dbalLoad($config, $container)`.
    #[expect(
        clippy::too_many_lines,
        reason = "one upstream method, kept in its order"
    )]
    fn dbal_load(&self, mut config: PhpArray, ctx: &Ctx) -> Result<()> {
        ctx.load("dbal.php")?;

        if !get(&config, "default_connection").is_truthy() {
            let first = array(&config, "connections")
                .keys()
                .next()
                .map_or(Value::Bool(false), Key::to_value);
            config.insert("default_connection", first);
        }

        let default_connection = string(get(&config, "default_connection"));
        self.state()
            .default_connection
            .clone_from(&default_connection);

        let connections_config = array(&config, "connections");
        let mut conn_with_logging = Vec::new();
        let mut conn_with_profiling = Vec::new();
        let mut conn_with_backtrace = Vec::new();
        let mut ttl_by_connection = PhpArray::new();
        {
            let mut c = ctx.c();
            c.set_alias(
                "database_connection",
                format!("doctrine.dbal.{default_connection}_connection"),
            )?;
            c.get_alias("database_connection")?.set_public(true);
            c.set_alias(
                "doctrine.dbal.event_manager",
                private_alias(&format!(
                    "doctrine.dbal.{default_connection}_connection.event_manager"
                )),
            )?;

            c.set_parameter(
                "doctrine.dbal.connection_factory.types",
                get(&config, "types").clone(),
            )?;

            let mut scheme_map = PhpArray::new();
            for (scheme, driver) in DEFAULT_SCHEME_MAP {
                scheme_map.insert(scheme, Value::from(driver));
            }
            for (scheme, driver) in array(&config, "driver_schemes").iter() {
                scheme_map.insert(scheme.clone(), driver.clone());
            }
            c.get_definition("doctrine.dbal.connection_factory.dsn_parser")?
                .set_argument(0, Value::from(scheme_map));

            let mut connections = PhpArray::new();
            for name in connections_config.keys() {
                connections.insert(
                    name.clone(),
                    Value::from(format!("doctrine.dbal.{}_connection", key_string(name))),
                );
            }

            c.set_parameter("doctrine.connections", Value::from(connections))?;
            c.set_parameter(
                "doctrine.default_connection",
                Value::from(default_connection.as_str()),
            )?;

            for (name, connection) in connections_config.iter() {
                let connection = connection.as_array().cloned().unwrap_or_default();
                if get(&connection, "logging").is_truthy() {
                    conn_with_logging.push(name.to_value());
                }

                if get(&connection, "profiling").is_truthy() {
                    conn_with_profiling.push(name.to_value());

                    if get(&connection, "profiling_collect_backtrace").is_truthy() {
                        conn_with_backtrace.push(name.to_value());
                    }
                }

                if ops::to_int(get(&connection, "idle_connection_ttl")) > 0 {
                    ttl_by_connection.insert(
                        name.clone(),
                        get(&connection, "idle_connection_ttl").clone(),
                    );
                }

                self.load_dbal_connection(&key_string(name), connection, &mut c)?;
            }

            c.register_attribute_for_autoconfiguration_with_reflector(
                AS_DBAL_TYPE,
                Arc::new(register_dbal_type_pass::autoconfigure_from_attribute),
                AttributeConfiguratorReflector::Typed(vec!["ReflectionClass".to_owned()]),
            );

            c.register_for_autoconfiguration(DBAL_MIDDLEWARE)
                .add_tag("doctrine.middleware", PhpArray::new());

            c.register_attribute_for_autoconfiguration(
                AS_MIDDLEWARE,
                Arc::new(
                    |definition: &Definition, attribute: &AttributeMetadata, _: &Reflector| {
                        let priority = match attribute_argument(attribute, 1, "priority") {
                            Some(priority) if !priority.is_null() => {
                                php_array!["priority" => priority]
                            }
                            _ => PhpArray::new(),
                        };
                        let connections = attribute_argument(attribute, 0, "connections")
                            .and_then(|c| c.as_array().cloned())
                            .unwrap_or_default();

                        if connections.is_empty() {
                            definition.add_tag("doctrine.middleware", priority);

                            return Ok(());
                        }

                        for conn_name in connections.values() {
                            let mut tag = priority.clone();
                            tag.insert("connection", conn_name.clone());
                            definition.add_tag("doctrine.middleware", tag);
                        }
                        Ok(())
                    },
                ),
            );
        }

        ctx.load("middlewares.php")?;
        let mut c = ctx.c();
        register_dbal_middlewares(
            &c,
            &conn_with_logging,
            &conn_with_profiling,
            &conn_with_backtrace,
            &ttl_by_connection
                .keys()
                .map(Key::to_value)
                .collect::<Vec<_>>(),
        )?;

        c.get_definition("doctrine.dbal.idle_connection_middleware")?
            .set_argument(1, Value::from(ttl_by_connection));

        if exists(&c.class_registry(), IDLE_CONNECTION_LISTENER, false) {
            return Ok(());
        }

        c.remove_definition("doctrine.dbal.idle_connection_listener");
        c.remove_definition("doctrine.dbal.idle_connection_middleware");
        drop(c);
        Ok(())
    }

    /// `loadDbalConnection($name, $connection, $container)`.
    #[expect(clippy::unused_self, reason = "upstream's instance method")]
    fn load_dbal_connection(
        &self,
        name: &str,
        mut connection: PhpArray,
        container: &mut ContainerBuilder,
    ) -> Result<()> {
        let configuration = container.set_definition(
            &format!("doctrine.dbal.{name}_connection.configuration"),
            Definition::child("doctrine.dbal.connection.configuration"),
        )?;
        connection.remove(&Key::from("logging"));

        let data_collector_definition = container.get_definition("data_collector.doctrine")?;
        data_collector_definition.replace_argument(
            1,
            get(&connection, "profiling_collect_schema_errors").clone(),
        )?;
        for key in [
            "profiling",
            "profiling_collect_backtrace",
            "profiling_collect_schema_errors",
        ] {
            connection.remove(&Key::from(key));
        }

        if isset(&connection, "auto_commit") {
            configuration.add_method_call(
                "setAutoCommit",
                PhpArray::list([get(&connection, "auto_commit").clone()]),
                false,
            )?;
        }

        connection.remove(&Key::from("auto_commit"));

        if isset(&connection, "schema_filter") && get(&connection, "schema_filter").is_truthy() {
            let definition = Definition::new(
                Some(REGEX_SCHEMA_ASSET_FILTER),
                PhpArray::list([get(&connection, "schema_filter").clone()]),
            );
            definition.add_tag(
                "doctrine.dbal.schema_filter",
                php_array!["connection" => name],
            );
            container.set_definition(
                &format!("doctrine.dbal.{name}_regex_schema_filter"),
                definition,
            )?;
        }

        connection.remove(&Key::from("schema_filter"));

        // event manager
        container.set_definition(
            &format!("doctrine.dbal.{name}_connection.event_manager"),
            Definition::child("doctrine.dbal.connection.event_manager"),
        )?;

        // connection
        let options = get_connection_options(&connection);

        let connection_id = format!("doctrine.dbal.{name}_connection");

        let def = container.set_definition(
            &connection_id,
            Definition::child("doctrine.dbal.connection"),
        )?;
        def.set_public(true).set_arguments(PhpArray::list([
            Value::from(options.clone()),
            reference(&format!("doctrine.dbal.{name}_connection.configuration")),
            get(&connection, "mapping_types").clone(),
        ]));

        // Container shutdown callbacks are available since Symfony 8.2.
        if container
            .class_registry()
            .is_a(SERVICES_RESETTER_INTERFACE, SHUTDOWN_INTERFACE)
        {
            def.add_tag(
                "kernel.reset",
                php_array!["method" => "close", "on_shutdown" => "only"],
            );
        }

        container.register_alias_for_argument(
            &connection_id,
            DBAL_CONNECTION,
            Some(&format!("{name}.connection")),
            Some(name),
        )?;

        // Set class in case "wrapper_class" option was used to assist IDEs
        if isset(&options, "wrapperClass") {
            def.set_class(Some(&string(get(&options, "wrapperClass"))));
        }

        configuration.add_method_call(
            "setSchemaManagerFactory",
            PhpArray::list([reference(&string(get(
                &connection,
                "schema_manager_factory",
            )))]),
            false,
        )?;

        if !isset(&connection, "result_cache") {
            return Ok(());
        }

        configuration.add_method_call(
            "setResultCache",
            PhpArray::list([reference(&string(get(&connection, "result_cache")))]),
            false,
        )?;
        Ok(())
    }

    /// `ormLoad($config, $container)`.
    #[expect(
        clippy::too_many_lines,
        reason = "one upstream method, kept in its order"
    )]
    fn orm_load(&self, mut config: PhpArray, ctx: &Ctx) -> Result<()> {
        if !exists(&ctx.classes, UNIT_OF_WORK, false) {
            return Err(logic_exception(
                "To configure the ORM layer, you must first install the doctrine/orm package.",
            ));
        }

        self.state().entity_manager_connections = PhpArray::new();

        ctx.load("orm.php")?;

        let mut c = ctx.c();
        let classes = c.class_registry();

        if exists(&classes, ABSTRACT_TYPE, false) {
            c.get_definition("form.type.entity")?
                .add_tag("kernel.reset", php_array!["method" => "reset"]);
        }

        // EntityExistsValidator exists since symfony/doctrine-bridge 8.2
        if !exists(&classes, CONSTRAINT_VALIDATOR, false)
            || !exists(&classes, ENTITY_EXISTS_VALIDATOR, false)
        {
            c.remove_definition("doctrine.orm.validator.entity_exists");
        }

        if !exists(&classes, ULID_GENERATOR, false) {
            c.remove_definition("doctrine.ulid_generator");
        }

        if !exists(&classes, UUID_GENERATOR, false) {
            c.remove_definition("doctrine.uuid_generator");
        }

        if !exists(&classes, EXPRESSION_LANGUAGE, false) {
            c.remove_definition("doctrine.orm.entity_value_resolver.expression_language");
        } else if exists(&classes, COMPILED_EXPRESSION_LANGUAGE, false) {
            // CompiledExpressionLanguage exists since symfony/expression-language 8.2
            c.get_definition("doctrine.orm.entity_value_resolver.expression_language")?
                .add_tag(
                    "expression_language.compiled",
                    php_array!["string_expressions" => php_array![MAP_ENTITY => php_array!["expr"]]],
                );
        }

        if !exists(&classes, DEBUG_EVENT_MANAGER_DOCTRINE_COMMAND, false) {
            c.remove_definition("doctrine.event_manager_debug_command");
            c.remove_definition("doctrine.entity_listeners_debug_command");
        }

        if !exists(&classes, FORM_TYPE_GUESSER_INTERFACE, true) {
            c.remove_definition("form.type_guesser.doctrine");
        }

        if !exists(&classes, ABSTRACT_TYPE, false) {
            c.remove_definition("form.type.entity");
        }

        let controller_resolver = array(&config, "controller_resolver");
        let disabled = !get(&controller_resolver, "enabled").is_truthy();
        let evict_cache = get(&controller_resolver, "evict_cache").is_truthy();
        let map_entity = || {
            Value::from(Definition::new(
                Some(MAP_ENTITY),
                php_array![
                    "$evictCache" => if evict_cache { Value::Bool(true) } else { Value::Null },
                    "$disabled" => disabled,
                ],
            ))
        };

        let controller_value_resolver_definition =
            c.get_definition("doctrine.orm.entity_value_resolver")?;
        controller_value_resolver_definition.set_argument(2, map_entity());

        // Symfony 7.3 and higher expose type alias support in the EntityValueResolver
        controller_value_resolver_definition
            .set_argument(3, get(&config, "resolve_target_entities").clone());

        // The Console ValueResolverInterface and EntityValueResolver is available in Symfony 8.1 and higher
        if exists(&classes, CONSOLE_VALUE_RESOLVER_INTERFACE, true)
            && exists(&classes, CONSOLE_ENTITY_VALUE_RESOLVER, false)
        {
            let console_value_resolver_definition =
                c.get_definition("doctrine.orm.entity_value_resolver.console")?;
            console_value_resolver_definition.set_argument(2, map_entity());

            console_value_resolver_definition
                .set_argument(3, get(&config, "resolve_target_entities").clone());
        } else {
            c.remove_definition("doctrine.orm.entity_value_resolver.console");
        }

        let mut entity_managers = PhpArray::new();
        for name in array(&config, "entity_managers").keys() {
            entity_managers.insert(
                name.clone(),
                Value::from(format!("doctrine.orm.{}_entity_manager", key_string(name))),
            );
        }

        c.set_parameter(
            "doctrine.entity_managers",
            Value::from(entity_managers.clone()),
        )?;

        if !get(&config, "default_entity_manager").is_truthy() {
            let first = entity_managers
                .keys()
                .next()
                .map_or(Value::Bool(false), Key::to_value);
            config.insert("default_entity_manager", first);
        }

        let default_entity_manager = string(get(&config, "default_entity_manager"));
        c.set_parameter(
            "doctrine.default_entity_manager",
            get(&config, "default_entity_manager").clone(),
        )?;

        let default_entity_manager_definition_id =
            format!("doctrine.orm.{default_entity_manager}_entity_manager");
        c.set_alias(
            "doctrine.orm.entity_manager",
            default_entity_manager_definition_id.as_str(),
        )?;
        c.get_alias("doctrine.orm.entity_manager")?.set_public(true);

        let bundles = c
            .get_parameter("kernel.bundles")?
            .as_array()
            .cloned()
            .unwrap_or_default();
        let managers = fix_managers_auto_mappings(array(&config, "entity_managers"), &bundles)?;
        config.insert("entity_managers", Value::from(managers.clone()));

        let mut metadata_drivers = PhpArray::new();

        for (name, entity_manager) in managers.iter() {
            let name = key_string(name);
            let mut entity_manager = entity_manager.as_array().cloned().unwrap_or_default();
            entity_manager.insert("name", Value::from(name.as_str()));
            self.load_orm_entity_manager(&entity_manager, &mut c)?;

            let class_metadata_factory_name =
                string(get(&entity_manager, "class_metadata_factory_name"));
            // A custom metadata factory might not use the metadata driver to decide which classes are transient
            if [ORM_CLASS_METADATA_FACTORY, BUNDLE_CLASS_METADATA_FACTORY]
                .contains(&class_metadata_factory_name.as_str())
            {
                metadata_drivers.insert(
                    name.as_str(),
                    reference(&format!("doctrine.orm.{name}_metadata_driver")),
                );
            }

            if exists(&classes, PROPERTY_INFO_EXTRACTOR_INTERFACE, true) {
                load_property_info_extractor(&name, &class_metadata_factory_name, &mut c)?;
            }

            if !exists(&classes, VALIDATOR_LOADER_INTERFACE, true) {
                continue;
            }

            load_validator_loader(&name, &mut c)?;
        }

        c.set_parameter(
            "doctrine.entity_manager_connections",
            Value::from(self.state().entity_manager_connections.clone()),
        )?;

        c.get_definition("doctrine")?.set_argument(
            5,
            Value::from(ServiceLocatorArgument::new(metadata_drivers)),
        );

        let resolve_target_entities = array(&config, "resolve_target_entities");
        if !resolve_target_entities.is_empty() {
            let def = c.find_definition("doctrine.orm.listeners.resolve_target_entity")?;
            for (name, implementation) in resolve_target_entities.iter() {
                def.add_method_call(
                    "addResolveTargetEntity",
                    PhpArray::list([
                        name.to_value(),
                        implementation.clone(),
                        Value::from(PhpArray::new()),
                    ]),
                    false,
                )?;
            }

            def.add_tag(
                "doctrine.event_listener",
                php_array!["event" => LOAD_CLASS_METADATA],
            )
            .add_tag(
                "doctrine.event_listener",
                php_array!["event" => ON_CLASS_METADATA_NOT_FOUND],
            );
        }

        c.register_for_autoconfiguration(SERVICE_ENTITY_REPOSITORY_INTERFACE)
            .add_tag(
                service_repository_compiler_pass::REPOSITORY_SERVICE_TAG,
                PhpArray::new(),
            );

        c.register_for_autoconfiguration(ABSTRACT_ID_GENERATOR)
            .add_tag(id_generator_pass::ID_GENERATOR_TAG, PhpArray::new());

        c.register_attribute_for_autoconfiguration(
            AS_ENTITY_LISTENER,
            Arc::new(|definition: &Definition, attribute: &AttributeMetadata, _: &Reflector| {
                definition.add_tag(
                    "doctrine.orm.entity_listener",
                    php_array![
                        "event" => attribute_value(attribute, 0, "event", Value::Null),
                        "method" => attribute_value(attribute, 1, "method", Value::Null),
                        "lazy" => attribute_value(attribute, 2, "lazy", Value::Null),
                        "entity_manager" => attribute_value(attribute, 3, "entityManager", Value::Null),
                        "entity" => attribute_value(attribute, 4, "entity", Value::Null),
                        "priority" => attribute_value(attribute, 5, "priority", Value::Null),
                    ],
                );
                Ok(())
            }),
        );
        // symfony/doctrine-bridge 8.2 added the "before" and "after" options of the tag, and Query::ranOnPrimary() in the same version
        let bridge_orders_listeners = method_exists(&classes, DEBUG_QUERY, "ranOnPrimary");

        c.register_attribute_for_autoconfiguration_with_reflector(
            AS_DOCTRINE_LISTENER,
            Arc::new(
                move |definition: &Definition, attribute: &AttributeMetadata, reflector: &Reflector| {
                    let before = attribute_value(attribute, 3, "before", Value::Null);
                    let after = attribute_value(attribute, 4, "after", Value::Null);
                    if !bridge_orders_listeners && (!before.is_null() || !after.is_null()) {
                        let name = match reflector {
                            Reflector::Class(class) => class.name.clone(),
                            _ => String::new(),
                        };
                        return Err(logic_exception(format!(
                            "Using \"before\" or \"after\" in #[AsDoctrineListener] on \"{name}\" requires symfony/doctrine-bridge 8.2 or higher."
                        )));
                    }

                    definition.add_tag(
                        "doctrine.event_listener",
                        php_array![
                            "event" => attribute_value(attribute, 0, "event", Value::Null),
                            "priority" => attribute_value(attribute, 1, "priority", Value::Null),
                            "connection" => attribute_value(attribute, 2, "connection", Value::Null),
                            "before" => before,
                            "after" => after,
                        ],
                    );
                    Ok(())
                },
            ),
            AttributeConfiguratorReflector::Typed(vec!["ReflectionClass".to_owned()]),
        );

        for attribute_class in [EMBEDDABLE, ENTITY, MAPPED_SUPERCLASS] {
            c.register_attribute_for_autoconfiguration(
                attribute_class,
                Arc::new(
                    move |definition: &Definition, _: &AttributeMetadata, _: &Reflector| {
                        definition.set_abstract(true).add_tag(
                            "container.excluded",
                            php_array!["source" => format!("with #[{attribute_class}] attribute")],
                        );
                        Ok(())
                    },
                ),
            );
        }

        // @see DoctrineBundle::boot()
        c.get_definition(&default_entity_manager_definition_id)?
            .add_tag("container.preload", php_array!["class" => AUTOLOADER]);
        drop(c);
        Ok(())
    }

    /// `loadOrmEntityManager($entityManager, $container)`.
    #[expect(
        clippy::too_many_lines,
        reason = "one upstream method, kept in its order"
    )]
    fn load_orm_entity_manager(
        &self,
        entity_manager: &PhpArray,
        container: &mut ContainerBuilder,
    ) -> Result<()> {
        let mut entity_manager = entity_manager.clone();
        let name = string(get(&entity_manager, "name"));
        let orm_config_def = container.set_definition(
            &format!("doctrine.orm.{name}_configuration"),
            Definition::child("doctrine.orm.configuration"),
        )?;
        orm_config_def.add_tag(id_generator_pass::CONFIGURATION_TAG, PhpArray::new());

        self.load_orm_entity_manager_mapping_information(
            &entity_manager,
            &orm_config_def,
            container,
        )?;
        load_orm_cache_drivers(&entity_manager, container)?;

        if isset(&entity_manager, "entity_listener_resolver")
            && get(&entity_manager, "entity_listener_resolver").is_truthy()
        {
            container.set_alias(
                &format!("doctrine.orm.{name}_entity_listener_resolver"),
                string(get(&entity_manager, "entity_listener_resolver")),
            )?;
        } else {
            let definition =
                Definition::new(Some(CONTAINER_ENTITY_LISTENER_RESOLVER), PhpArray::new());
            definition.add_argument(Reference::new("service_container"));
            container.set_definition(
                &format!("doctrine.orm.{name}_entity_listener_resolver"),
                definition,
            )?;
        }

        let mut methods: Vec<(&str, Value)> = vec![
            ("enableNativeLazyObjects", Value::Bool(true)),
            (
                "setMetadataCache",
                reference(&format!("doctrine.orm.{name}_metadata_cache")),
            ),
            (
                "setQueryCache",
                reference(&format!("doctrine.orm.{name}_query_cache")),
            ),
            (
                "setResultCache",
                reference(&format!("doctrine.orm.{name}_result_cache")),
            ),
            (
                "setMetadataDriverImpl",
                reference(&format!("doctrine.orm.{name}_metadata_driver")),
            ),
            (
                "setSchemaIgnoreClasses",
                get(&entity_manager, "schema_ignore_classes").clone(),
            ),
            (
                "setClassMetadataFactoryName",
                get(&entity_manager, "class_metadata_factory_name").clone(),
            ),
            (
                "setDefaultRepositoryClassName",
                get(&entity_manager, "default_repository_class").clone(),
            ),
            (
                "setNamingStrategy",
                reference(&string(get(&entity_manager, "naming_strategy"))),
            ),
            (
                "setQuoteStrategy",
                reference(&string(get(&entity_manager, "quote_strategy"))),
            ),
            (
                "setTypedFieldMapper",
                reference(&string(get(&entity_manager, "typed_field_mapper"))),
            ),
            (
                "setEntityListenerResolver",
                reference(&format!("doctrine.orm.{name}_entity_listener_resolver")),
            ),
            (
                "setIdentityGenerationPreferences",
                get(&entity_manager, "identity_generation_preferences").clone(),
            ),
        ];

        if isset(&entity_manager, "fetch_mode_subselect_batch_size") {
            methods.push((
                "setEagerFetchBatchSize",
                get(&entity_manager, "fetch_mode_subselect_batch_size").clone(),
            ));
        }

        if !get(&entity_manager, "use_schema_editor_api").is_null() {
            if !method_exists(
                &container.class_registry(),
                ORM_CONFIGURATION,
                "setUseSchemaEditorApi",
            ) {
                return Err(logic_exception(
                    "The \"use_schema_editor_api\" option requires doctrine/orm 3.8 or higher.",
                ));
            }

            methods.push((
                "setUseSchemaEditorApi",
                get(&entity_manager, "use_schema_editor_api").clone(),
            ));
        }

        let listener_id = format!("doctrine.orm.{name}_listeners.attach_entity_listeners");
        let listener_def = container.set_definition(
            &listener_id,
            Definition::new(Some(ATTACH_ENTITY_LISTENERS_LISTENER), PhpArray::new()),
        )?;
        let mut listener_tag_params = php_array!["event" => "loadClassMetadata"];
        if isset(&entity_manager, "connection") {
            listener_tag_params.insert("connection", get(&entity_manager, "connection").clone());
        }

        listener_def.add_tag("doctrine.event_listener", listener_tag_params);

        if isset(&entity_manager, "second_level_cache") {
            load_orm_second_level_cache(&entity_manager, &orm_config_def, container)?;
        }

        if get(&entity_manager, "repository_factory").is_truthy() {
            methods.push((
                "setRepositoryFactory",
                reference(&string(get(&entity_manager, "repository_factory"))),
            ));
        }

        for (method, arg) in methods {
            orm_config_def.add_method_call(method, PhpArray::list([arg]), false)?;
        }

        for (hydrator_name, class) in array(&entity_manager, "hydrators").iter() {
            orm_config_def.add_method_call(
                "addCustomHydrationMode",
                PhpArray::list([hydrator_name.to_value(), class.clone()]),
                false,
            )?;
        }

        let dql = array(&entity_manager, "dql");
        if !dql.is_empty() {
            for (key, method) in [
                ("string_functions", "addCustomStringFunction"),
                ("numeric_functions", "addCustomNumericFunction"),
                ("datetime_functions", "addCustomDatetimeFunction"),
            ] {
                for (function_name, function) in array(&dql, key).iter() {
                    orm_config_def.add_method_call(
                        method,
                        PhpArray::list([function_name.to_value(), function.clone()]),
                        false,
                    )?;
                }
            }
        }

        let mut enabled_filters = PhpArray::new();
        let mut filters_parameters = PhpArray::new();
        for (filter_name, filter) in array(&entity_manager, "filters").iter() {
            let filter = filter.as_array().cloned().unwrap_or_default();
            orm_config_def.add_method_call(
                "addFilter",
                PhpArray::list([filter_name.to_value(), get(&filter, "class").clone()]),
                false,
            )?;
            if get(&filter, "enabled").is_truthy() {
                let _ = enabled_filters.push(filter_name.to_value());
            }

            if !get(&filter, "parameters").is_truthy() {
                continue;
            }

            filters_parameters.insert(filter_name.clone(), get(&filter, "parameters").clone());
        }

        let manager_configurator_name = format!("doctrine.orm.{name}_manager_configurator");
        container
            .set_definition(
                &manager_configurator_name,
                Definition::child("doctrine.orm.manager_configurator.abstract"),
            )?
            .replace_argument(0, Value::from(enabled_filters))?
            .replace_argument(1, Value::from(filters_parameters))?;

        if !isset(&entity_manager, "connection") {
            let default_connection = self.state().default_connection.clone();
            entity_manager.insert("connection", Value::from(default_connection));
        }

        let connection = string(get(&entity_manager, "connection"));
        self.state()
            .entity_manager_connections
            .insert(name.as_str(), Value::from(connection.as_str()));

        let entity_manager_id = format!("doctrine.orm.{name}_entity_manager");

        container
            .set_definition(
                &entity_manager_id,
                Definition::child("doctrine.orm.entity_manager.abstract"),
            )?
            .set_public(true)
            .set_arguments(PhpArray::list([
                reference(&format!("doctrine.dbal.{connection}_connection")),
                reference(&format!("doctrine.orm.{name}_configuration")),
                reference(&format!(
                    "doctrine.dbal.{connection}_connection.event_manager"
                )),
            ]))
            .set_configurator(Value::from(PhpArray::list([
                reference(&manager_configurator_name),
                Value::from("configure"),
            ])));

        container.register_alias_for_argument(
            &entity_manager_id,
            ENTITY_MANAGER_INTERFACE,
            Some(&format!("{name}.entity_manager")),
            Some(&name),
        )?;

        container.set_alias(
            &format!("doctrine.orm.{name}_entity_manager.event_manager"),
            private_alias(&format!(
                "doctrine.dbal.{connection}_connection.event_manager"
            )),
        )?;

        if !isset(&entity_manager, "entity_listeners") {
            return Ok(());
        }

        let entities = array(&array(&entity_manager, "entity_listeners"), "entities");

        for (entity_listener_class, entity) in entities.iter() {
            let entity = entity.as_array().cloned().unwrap_or_default();
            for (listener_class, listener) in array(&entity, "listeners").iter() {
                let listener = listener.as_array().cloned().unwrap_or_default();
                for listener_event in array(&listener, "events").values() {
                    let listener_event = listener_event.as_array().cloned().unwrap_or_default();
                    listener_def.add_method_call(
                        "addEntityListener",
                        PhpArray::list([
                            entity_listener_class.to_value(),
                            listener_class.to_value(),
                            get(&listener_event, "type").clone(),
                            get(&listener_event, "method").clone(),
                        ]),
                        false,
                    )?;
                }
            }
        }
        Ok(())
    }

    /// `loadOrmEntityManagerMappingInformation($entityManager, $ormConfigDef, $container)`.
    fn load_orm_entity_manager_mapping_information(
        &self,
        entity_manager: &PhpArray,
        orm_config_def: &Definition,
        container: &mut ContainerBuilder,
    ) -> Result<()> {
        // reset state of drivers and alias map. They are only used by this methods and children.
        {
            let mut state = self.state();
            state.drivers = Vec::new();
            state.alias_map = PhpArray::new();
        }

        self.load_mapping_information(entity_manager, container)?;
        self.register_mapping_drivers(entity_manager, container)?;

        let name = string(get(entity_manager, "name"));
        let auto_discover_entities = match get(entity_manager, "auto_discover_entities") {
            Value::Null => {
                array(entity_manager, "mappings").is_empty()
                    && !get(entity_manager, "auto_mapping").is_truthy()
                    && missing_entity_auto_discovery_requirement(&container.class_registry())
                        .is_none()
            }
            v => v.is_truthy(),
        };

        if auto_discover_entities {
            register_entity_auto_discovery_driver(&name, container)?;
        }

        container.get_definition(&element_name(&format!("{name}_metadata_driver")))?;
        let driver_types: Vec<String> = self
            .state()
            .drivers
            .iter()
            .map(|(t, _)| t.clone())
            .collect();
        for driver_type in driver_types {
            let mapping_service = element_name(&format!("{name}_{driver_type}_metadata_driver"));
            let mapping_driver_def = container.get_definition(&mapping_service)?;
            let mut args = mapping_driver_def.arguments();
            if driver_type != "xml" {
                continue;
            }

            if args.get(&Key::Int(1)).is_none_or(Value::is_null) {
                args.insert(1, Value::from(XML_DEFAULT_FILE_EXTENSION));
            }
            args.insert(2, get(entity_manager, "validate_xml_mapping").clone());

            mapping_driver_def.set_arguments(args);
        }

        let alias_map = self.state().alias_map.clone();
        orm_config_def.add_method_call(
            "setEntityNamespaces",
            PhpArray::list([Value::from(alias_map)]),
            false,
        )?;
        Ok(())
    }

    /// `loadMappingInformation($objectManager, $container)`.
    fn load_mapping_information(
        &self,
        object_manager: &PhpArray,
        container: &mut ContainerBuilder,
    ) -> Result<()> {
        let mut mappings = array(object_manager, "mappings");
        if get(object_manager, "auto_mapping").is_truthy() {
            // automatically register bundle mappings
            let bundles = container.get_parameter("kernel.bundles")?;
            for bundle in bundles.as_array().into_iter().flat_map(PhpArray::keys) {
                if mappings.contains_key(bundle) {
                    continue;
                }

                mappings.insert(
                    bundle.clone(),
                    Value::from(php_array!["mapping" => true, "is_bundle" => true]),
                );
            }
        }

        let object_manager_name = string(get(object_manager, "name"));
        for (mapping_name, mapping_config) in mappings.iter() {
            let mapping_name = key_string(mapping_name);
            if let Some(config) = mapping_config.as_array()
                && matches!(get(config, "mapping"), Value::Bool(false))
            {
                continue;
            }

            let mut config = php_array!["dir" => false, "type" => false, "prefix" => false];
            for (key, value) in mapping_config
                .as_array()
                .into_iter()
                .flat_map(PhpArray::iter)
            {
                config.insert(key.clone(), value.clone());
            }

            let dir = container
                .get_parameter_bag()
                .resolve_value(get(&config, "dir"), &[])?;
            config.insert("dir", dir);
            // a bundle configuration is detected by realizing that the specified dir is not absolute and existing
            if !isset(&config, "is_bundle") {
                let is_bundle = !fs::is_dir(string(get(&config, "dir")).as_bytes());
                config.insert("is_bundle", Value::Bool(is_bundle));
            }

            if get(&config, "is_bundle").is_truthy() {
                let kernel_bundles = container.get_parameter("kernel.bundles")?;
                let kernel_bundles_metadata = container.get_parameter("kernel.bundles_metadata")?;
                let bundle = kernel_bundles
                    .as_array()
                    .and_then(|b| b.get(&Key::from(mapping_name.as_str())))
                    .map(string);
                let Some(bundle) = bundle else {
                    return Err(invalid_argument_exception(format!(
                        "Bundle \"{mapping_name}\" does not exist or it is not enabled."
                    )));
                };
                let bundle_metadata = kernel_bundles_metadata
                    .as_array()
                    .and_then(|m| m.get(&Key::from(mapping_name.as_str())))
                    .cloned()
                    .unwrap_or(Value::Null);

                if let Some(bundle_metadata) = bundle_metadata.as_array() {
                    let bundle_dir = string(get(bundle_metadata, "path"));
                    match get_mapping_driver_bundle_config_defaults(
                        config,
                        &bundle,
                        container,
                        &bundle_dir,
                    )? {
                        Some(defaults) => config = defaults,
                        None => continue,
                    }
                }
            } else if !get(&config, "type").is_truthy() {
                config.insert("type", Value::from("attribute"));
            }

            assert_valid_mapping_configuration(&config, &object_manager_name)?;
            self.set_mapping_driver_config(&config, &mapping_name)?;
            self.set_mapping_driver_alias(&config, &mapping_name);
        }
        Ok(())
    }

    /// `setMappingDriverAlias($mappingConfig, $mappingName)`.
    fn set_mapping_driver_alias(&self, mapping_config: &PhpArray, mapping_name: &str) {
        let prefix = get(mapping_config, "prefix").clone();
        let mut state = self.state();
        if isset(mapping_config, "alias") {
            let alias =
                Key::from_value(get(mapping_config, "alias")).unwrap_or_else(|| Key::from(""));
            state.alias_map.insert(alias, prefix);
        } else {
            state.alias_map.insert(mapping_name, prefix);
        }
    }

    /// `setMappingDriverConfig($mappingConfig, $mappingName)`.
    fn set_mapping_driver_config(
        &self,
        mapping_config: &PhpArray,
        mapping_name: &str,
    ) -> Result<()> {
        let mapping_directory = string(get(mapping_config, "dir"));
        if !fs::is_dir(mapping_directory.as_bytes()) {
            return Err(invalid_argument_exception(format!(
                "Invalid Doctrine mapping path given. Cannot load Doctrine mapping/bundle named \"{mapping_name}\"."
            )));
        }

        let path = fs::realpath(mapping_directory.as_bytes())
            .filter(|p| !p.is_empty())
            .map_or_else(
                || Value::from(mapping_directory.as_str()),
                |p| Value::from(String::from_utf8_lossy(&p).into_owned()),
            );
        let driver_type = string(get(mapping_config, "type"));
        let prefix =
            Key::from_value(get(mapping_config, "prefix")).unwrap_or_else(|| Key::from(""));
        let mut state = self.state();
        if let Some((_, paths)) = state.drivers.iter_mut().find(|(t, _)| *t == driver_type) {
            paths.insert(prefix, path);
        } else {
            let mut paths = PhpArray::new();
            paths.insert(prefix, path);
            state.drivers.push((driver_type, paths));
        }
        drop(state);
        Ok(())
    }

    /// `registerMappingDrivers($objectManager, $container)`.
    fn register_mapping_drivers(
        &self,
        object_manager: &PhpArray,
        container: &mut ContainerBuilder,
    ) -> Result<()> {
        let name = string(get(object_manager, "name"));
        let chain_id = element_name(&format!("{name}_metadata_driver"));
        // configure metadata driver for each bundle based on the type of mapping files found
        let chain_driver_def = if container.has_definition(&chain_id) {
            container.get_definition(&chain_id)?
        } else {
            Definition::new(
                Some(metadata_driver_class("driver_chain")?),
                PhpArray::new(),
            )
        };

        let drivers = self.state().drivers.clone();
        for (driver_type, driver_paths) in drivers {
            let mapping_service = element_name(&format!("{name}_{driver_type}_metadata_driver"));
            let mapping_driver_def = Definition::new(
                Some(metadata_driver_class(&driver_type)?),
                PhpArray::list([Value::from(PhpArray::list(driver_paths.values().cloned()))]),
            );

            if mapping_driver_def.class().as_deref() == Some(SIMPLIFIED_XML_DRIVER) {
                let mut flipped = PhpArray::new();
                for (prefix, path) in driver_paths.iter() {
                    if let Some(path) = Key::from_value(path) {
                        flipped.insert(path, prefix.to_value());
                    }
                }
                mapping_driver_def.set_arguments(PhpArray::list([Value::from(flipped)]));
                mapping_driver_def.add_method_call(
                    "setGlobalBasename",
                    PhpArray::list([Value::from("mapping")]),
                    false,
                )?;
            }

            container.set_definition(&mapping_service, mapping_driver_def)?;

            for prefix in driver_paths.keys() {
                chain_driver_def.add_method_call(
                    "addDriver",
                    PhpArray::list([reference(&mapping_service), prefix.to_value()]),
                    false,
                )?;
            }
        }

        container.set_definition(&chain_id, chain_driver_def)?;
        Ok(())
    }
}

/// `getMappingDriverBundleConfigDefaults($bundleConfig, $bundle, $container, $bundleDir)`:
/// `None` when no mapping information was found.
fn get_mapping_driver_bundle_config_defaults(
    mut bundle_config: PhpArray,
    bundle: &str,
    container: &mut ContainerBuilder,
    bundle_dir: &str,
) -> Result<Option<PhpArray>> {
    let classes = container.class_registry();
    let Some(class) = classes.class(bundle) else {
        return Err(Error::runtime(format!("Class \"{bundle}\" does not exist")));
    };
    let file_name = class.file.clone().unwrap_or_default();
    let bundle_class_dir = path::dirname_str(&file_name);
    let bundle_dir = if bundle_dir.is_empty() {
        bundle_class_dir.clone()
    } else {
        bundle_dir.to_owned()
    };

    if !get(&bundle_config, "type").is_truthy() {
        let mut driver = detect_metadata_driver(&bundle_dir, container)?;

        if driver.is_none() && bundle_dir != bundle_class_dir {
            driver = detect_metadata_driver(&bundle_class_dir, container)?;
        }
        bundle_config.insert("type", driver.map_or(Value::Null, Value::from));
    }

    if !get(&bundle_config, "type").is_truthy() {
        // skip this bundle, no mapping information was found.
        return Ok(None);
    }

    let driver_type = string(get(&bundle_config, "type"));
    if get(&bundle_config, "dir").is_truthy() {
        let dir = format!("{bundle_dir}/{}", string(get(&bundle_config, "dir")));
        bundle_config.insert("dir", Value::from(dir));
    } else {
        let dir = if ["staticphp", "attribute"].contains(&driver_type.as_str()) {
            format!("{bundle_class_dir}/{MAPPING_OBJECT_DEFAULT_NAME}")
        } else {
            format!(
                "{bundle_dir}/{}",
                mapping_resource_config_directory(Some(&bundle_dir))
            )
        };
        bundle_config.insert("dir", Value::from(dir));
    }

    if !get(&bundle_config, "prefix").is_truthy() {
        let namespace = class
            .name
            .rsplit_once('\\')
            .map_or("", |(namespace, _)| namespace);
        bundle_config.insert(
            "prefix",
            Value::from(format!("{namespace}\\{MAPPING_OBJECT_DEFAULT_NAME}")),
        );
    }

    Ok(Some(bundle_config))
}

/// `assertValidMappingConfiguration($mappingConfig, $objectManagerName)`.
fn assert_valid_mapping_configuration(
    mapping_config: &PhpArray,
    object_manager_name: &str,
) -> Result<()> {
    if !get(mapping_config, "type").is_truthy()
        || !get(mapping_config, "dir").is_truthy()
        || !get(mapping_config, "prefix").is_truthy()
    {
        return Err(invalid_argument_exception(format!(
            "Mapping definitions for Doctrine manager \"{object_manager_name}\" require at least the \"type\", \"dir\" and \"prefix\" options."
        )));
    }

    let dir = string(get(mapping_config, "dir"));
    if !fs::is_dir(dir.as_bytes()) {
        return Err(invalid_argument_exception(format!(
            "Specified non-existing directory \"{dir}\" as Doctrine mapping source."
        )));
    }

    if !["xml", "php", "staticphp", "attribute"]
        .contains(&string(get(mapping_config, "type")).as_str())
    {
        return Err(invalid_argument_exception(format!(
            "Can only configure \"xml\", \"php\", \"staticphp\" or \"attribute\" through the DoctrineBundle. Use your own bundle to configure other metadata drivers. You can register them by adding a new driver to the \"{}\" service definition.",
            element_name(&format!("{object_manager_name}_metadata_driver"))
        )));
    }
    Ok(())
}

/// `detectMetadataDriver($dir, $container)`.
fn detect_metadata_driver(
    dir: &str,
    container: &mut ContainerBuilder,
) -> Result<Option<&'static str>> {
    let config_path = mapping_resource_config_directory(Some(dir));
    let extension = MAPPING_RESOURCE_EXTENSION;

    let found = |suffix: &str| {
        !fs::glob(
            format!("{dir}/{config_path}/*.{extension}.{suffix}").as_bytes(),
            false,
        )
        .is_empty()
    };
    let driver = if found("xml") {
        "xml"
    } else if found("yml") {
        "yml"
    } else if found("php") {
        "php"
    } else {
        // add the closest existing directory as a resource
        let mut resource = format!("{dir}/{config_path}");
        while !fs::is_dir(resource.as_bytes()) {
            let parent = path::dirname_str(&resource);
            if parent == resource {
                break;
            }
            resource = parent;
        }

        container.file_exists(&resource, &TrackContents::No)?;

        if container.file_exists(
            &format!("{dir}/{MAPPING_OBJECT_DEFAULT_NAME}"),
            &TrackContents::No,
        )? {
            return Ok(Some("attribute"));
        }

        return Ok(None);
    };

    container.file_exists(&format!("{dir}/{config_path}"), &TrackContents::No)?;

    Ok(Some(driver))
}

/// `fixManagersAutoMappings($managerConfigs, $bundles)`.
fn fix_managers_auto_mappings(
    mut manager_configs: PhpArray,
    bundles: &PhpArray,
) -> Result<PhpArray> {
    let auto_mapped_manager = validate_auto_mapping(&manager_configs)?;

    if let Some(auto_mapped_manager) = auto_mapped_manager {
        let mut added = Vec::new();
        'bundles: for bundle in bundles.keys() {
            for manager in manager_configs.values() {
                let mappings = manager
                    .as_array()
                    .map_or_else(PhpArray::new, |m| array(m, "mappings"));
                if mappings.get(bundle).is_some_and(|m| !m.is_null()) {
                    continue 'bundles;
                }
            }

            added.push(bundle.clone());
        }

        let mut manager = manager_configs
            .get(&auto_mapped_manager)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let mut mappings = array(&manager, "mappings");
        for bundle in added {
            mappings.insert(
                bundle,
                Value::from(php_array!["mapping" => true, "is_bundle" => true]),
            );
        }
        manager.insert("mappings", Value::from(mappings));
        manager.insert("auto_mapping", Value::Bool(false));
        manager_configs.insert(auto_mapped_manager, Value::from(manager));
    }

    Ok(manager_configs)
}

/// `validateAutoMapping($managerConfigs)`.
fn validate_auto_mapping(manager_configs: &PhpArray) -> Result<Option<Key>> {
    let mut auto_mapped_manager: Option<Key> = None;
    for (name, manager) in manager_configs.iter() {
        if !manager
            .as_array()
            .is_some_and(|m| get(m, "auto_mapping").is_truthy())
        {
            continue;
        }

        if let Some(auto_mapped_manager) = &auto_mapped_manager {
            return Err(logic_exception(format!(
                "You cannot enable \"auto_mapping\" on more than one manager at the same time (found in \"{}\" and \"{}\"\").",
                key_string(auto_mapped_manager),
                key_string(name)
            )));
        }

        auto_mapped_manager = Some(name.clone());
    }

    Ok(auto_mapped_manager)
}

/// `getConnectionOptions($connection)`.
fn get_connection_options(connection: &PhpArray) -> PhpArray {
    let mut options = connection.clone();

    let connection_defaults = php_array![
        "host" => "localhost",
        "port" => Value::Null,
        "user" => "root",
        "password" => Value::Null,
    ];
    // `$a += $b`: the keys of $b that $a lacks.
    let add_defaults = |target: &mut PhpArray| {
        for (key, value) in connection_defaults.iter() {
            if !target.contains_key(key) {
                target.insert(key.clone(), value.clone());
            }
        }
    };

    options.remove(&Key::from("schema_manager_factory"));

    add_defaults(&mut options);

    let mut replicas = array(&options, "replicas");
    let replica_keys: Vec<Key> = replicas.keys().cloned().collect();
    for key in &replica_keys {
        if let Some(Value::Array(replica)) = replicas.get_mut(key) {
            add_defaults(replica);
        }
    }
    if options.contains_key(&Key::from("replicas")) {
        options.insert("replicas", Value::from(replicas));
    }

    options.remove(&Key::from("mapping_types"));

    for (old, new) in [
        ("options", "driverOptions"),
        ("driver_class", "driverClass"),
        ("wrapper_class", "wrapperClass"),
        ("keep_replica", "keepReplica"),
        ("replicas", "replica"),
        ("server_version", "serverVersion"),
        ("default_table_options", "defaultTableOptions"),
    ] {
        if !isset(&options, old) {
            continue;
        }

        let value = get(&options, old).clone();
        options.insert(new, value);
        options.remove(&Key::from(old));
    }

    let mut replica = array(&options, "replica");
    let parent_driver_options = array(&options, "driverOptions");
    let replica_keys: Vec<Key> = replica.keys().cloned().collect();
    for key in &replica_keys {
        let Some(Value::Array(value)) = replica.get_mut(key) else {
            continue;
        };
        let driver_options = array(value, "driverOptions");
        if driver_options.is_empty() && parent_driver_options.is_empty() {
            continue;
        }

        let mut merged = driver_options;
        for (key, option) in parent_driver_options.iter() {
            if !merged.contains_key(key) {
                merged.insert(key.clone(), option.clone());
            }
        }
        value.insert("driverOptions", Value::from(merged));
    }
    if options.contains_key(&Key::from("replica")) {
        options.insert("replica", Value::from(replica.clone()));
    }

    if replica.is_empty() {
        options.remove(&Key::from("replica"));
    } else {
        const NON_REWRITTEN_KEYS: [&str; 14] = [
            "driver",
            "driverClass",
            "wrapperClass",
            "keepReplica",
            "platform",
            "primary",
            "replica",
            "serverVersion",
            "defaultTableOptions",
            // included by safety but should have been unset already
            "logging",
            "profiling",
            "mapping_types",
            "platform_service",
            "",
        ];
        let mut primary = array(&options, "primary");
        let keys: Vec<Key> = options.keys().cloned().collect();
        for key in keys {
            if NON_REWRITTEN_KEYS[..13].contains(&key_string(&key).as_str()) {
                continue;
            }

            if let Some(value) = options.remove(&key) {
                primary.insert(key, value);
            }
        }
        options.insert("primary", Value::from(primary));

        if !get(&options, "wrapperClass").is_truthy() {
            // Change the wrapper class only if user did not configure custom one.
            options.insert("wrapperClass", Value::from(PRIMARY_READ_REPLICA_CONNECTION));
        }
    }

    options
}

/// `registerEntityAutoDiscoveryDriver($entityManager, $container)`.
fn register_entity_auto_discovery_driver(
    name: &str,
    container: &mut ContainerBuilder,
) -> Result<()> {
    if let Some(missing_requirement) =
        missing_entity_auto_discovery_requirement(&container.class_registry())
    {
        return Err(logic_exception(format!(
            "The \"auto_discover_entities\" option requires {missing_requirement}."
        )));
    }

    let locator_id = element_name(&format!("{name}_auto_discover_class_locator"));
    let locator_def = Definition::new(
        Some(CLASS_NAMES),
        PhpArray::list([Value::from(PhpArray::new())]),
    );
    locator_def.add_tag(entity_auto_discovery_pass::TAG, PhpArray::new());
    container.set_definition(&locator_id, locator_def)?;

    let driver_id = element_name(&format!("{name}_auto_discover_metadata_driver"));
    container.set_definition(
        &driver_id,
        Definition::new(
            Some(ATTRIBUTE_DRIVER),
            PhpArray::list([reference(&locator_id)]),
        ),
    )?;

    container
        .get_definition(&element_name(&format!("{name}_metadata_driver")))?
        .add_method_call(
            "setDefaultDriver",
            PhpArray::list([reference(&driver_id)]),
            false,
        )?;
    Ok(())
}

/// `loadOrmSecondLevelCache($entityManager, $ormConfigDef, $container)`.
#[expect(
    clippy::too_many_lines,
    reason = "one upstream method, kept in its order"
)]
fn load_orm_second_level_cache(
    entity_manager: &PhpArray,
    orm_config_def: &Definition,
    container: &mut ContainerBuilder,
) -> Result<()> {
    let name = string(get(entity_manager, "name"));
    let second_level_cache = array(entity_manager, "second_level_cache");
    let mut driver_id = None;
    let enabled = get(&second_level_cache, "enabled").clone();

    if isset(&second_level_cache, "region_cache_driver") {
        let driver_map = array(&second_level_cache, "region_cache_driver");
        driver_id = Some(load_cache_driver(
            "second_level_cache.region_cache_driver",
            &name,
            &driver_map,
            container,
        )?);
    }

    let config_id = format!("doctrine.orm.{name}_second_level_cache.cache_configuration");
    let regions_config_id = format!("doctrine.orm.{name}_second_level_cache.regions_configuration");
    let driver_id = driver_id
        .filter(|id| !id.is_empty())
        .unwrap_or_else(|| format!("doctrine.orm.{name}_second_level_cache.region_cache_driver"));
    let config_def = container.set_definition(
        &config_id,
        Definition::new(Some(CACHE_CONFIGURATION), PhpArray::new()),
    )?;
    let regions_def = container.set_definition(
        &regions_config_id,
        Definition::new(Some(REGIONS_CONFIGURATION), PhpArray::new()),
    )?;
    regions_def.set_arguments(PhpArray::list([
        get(&second_level_cache, "region_lifetime").clone(),
        get(&second_level_cache, "region_lock_lifetime").clone(),
    ]));

    let slc_factory_id = format!("doctrine.orm.{name}_second_level_cache.default_cache_factory");
    let factory_class = match get(&second_level_cache, "factory") {
        Value::Null => DEFAULT_CACHE_FACTORY.to_owned(),
        v => string(v),
    };

    let definition = Definition::new(
        Some(&factory_class),
        PhpArray::list([reference(&regions_config_id), reference(&driver_id)]),
    );

    let slc_factory_def = container.set_definition(&slc_factory_id, definition)?;

    if isset(&second_level_cache, "regions") {
        for (region_name, region) in array(&second_level_cache, "regions").iter() {
            let region_name = key_string(region_name);
            let region = region.as_array().cloned().unwrap_or_default();
            let mut region_ref = Value::Null;
            let region_type = string(get(&region, "type"));

            if region_type == "service" {
                let region_id =
                    format!("doctrine.orm.{name}_second_level_cache.region.{region_name}");
                let service = string(get(&region, "service"));
                region_ref = reference(&service);

                container.set_alias(&region_id, private_alias(&service))?;
            }

            if region_type == "default" || region_type == "filelock" {
                let region_id =
                    format!("doctrine.orm.{name}_second_level_cache.region.{region_name}");
                let driver_name = format!("second_level_cache.region.{region_name}_driver");
                let driver_map = array(&region, "cache_driver");
                let region_driver_id =
                    load_cache_driver(&driver_name, &name, &driver_map, container)?;
                region_ref = reference(&region_id);

                let lifetime = match get(&region, "lifetime") {
                    Value::Null => get(&second_level_cache, "region_lifetime").clone(),
                    v => v.clone(),
                };
                container
                    .set_definition(
                        &region_id,
                        Definition::new(Some(DEFAULT_REGION), PhpArray::new()),
                    )?
                    .set_arguments(PhpArray::list([
                        Value::from(region_name.as_str()),
                        reference(&region_driver_id),
                        lifetime,
                    ]));
            }

            if region_type == "filelock" {
                let region_id =
                    format!("doctrine.orm.{name}_second_level_cache.region.{region_name}_filelock");

                container
                    .set_definition(
                        &region_id,
                        Definition::new(Some(FILE_LOCK_REGION), PhpArray::new()),
                    )?
                    .set_arguments(PhpArray::list([
                        region_ref,
                        get(&region, "lock_path").clone(),
                        get(&region, "lock_lifetime").clone(),
                    ]));

                region_ref = reference(&region_id);
                regions_def.add_method_call(
                    "getLockLifetime",
                    PhpArray::list([
                        Value::from(region_name.as_str()),
                        get(&region, "lock_lifetime").clone(),
                    ]),
                    false,
                )?;
            }

            if !get(&region, "lifetime").is_null() {
                regions_def.add_method_call(
                    "setLifetime",
                    PhpArray::list([
                        Value::from(region_name.as_str()),
                        get(&region, "lifetime").clone(),
                    ]),
                    false,
                )?;
            }

            slc_factory_def.add_method_call("setRegion", PhpArray::list([region_ref]), false)?;
        }
    }

    if get(&second_level_cache, "log_enabled").is_truthy() {
        let logger_chain_id = format!("doctrine.orm.{name}_second_level_cache.logger_chain");
        let logger_stats_id = format!("doctrine.orm.{name}_second_level_cache.logger_statistics");
        let logger_chain_def = container.set_definition(
            &logger_chain_id,
            Definition::new(Some(CACHE_LOGGER_CHAIN), PhpArray::new()),
        )?;
        let logger_stats_def = container.set_definition(
            &logger_stats_id,
            Definition::new(Some(STATISTICS_CACHE_LOGGER), PhpArray::new()),
        )?;

        logger_chain_def.add_method_call(
            "setLogger",
            PhpArray::list([Value::from("statistics"), Value::from(&logger_stats_def)]),
            false,
        )?;
        config_def.add_method_call(
            "setCacheLogger",
            PhpArray::list([Value::from(&logger_chain_def)]),
            false,
        )?;

        for (logger_name, logger) in array(&second_level_cache, "loggers").iter() {
            let logger_name = key_string(logger_name);
            let logger = logger.as_array().cloned().unwrap_or_default();
            let logger_id = format!("doctrine.orm.{name}_second_level_cache.logger.{logger_name}");
            let service = string(get(&logger, "service"));

            container.set_alias(&logger_id, private_alias(&service))?;
            logger_chain_def.add_method_call(
                "setLogger",
                PhpArray::list([Value::from(logger_name.as_str()), reference(&service)]),
                false,
            )?;
        }
    }

    config_def.add_method_call(
        "setCacheFactory",
        PhpArray::list([Value::from(&slc_factory_def)]),
        false,
    )?;
    config_def.add_method_call(
        "setRegionsConfiguration",
        PhpArray::list([Value::from(&regions_def)]),
        false,
    )?;
    orm_config_def.add_method_call(
        "setSecondLevelCacheEnabled",
        PhpArray::list([enabled.clone()]),
        false,
    )?;
    orm_config_def.add_method_call(
        "setSecondLevelCacheConfiguration",
        PhpArray::list([Value::from(&config_def)]),
        false,
    )?;

    if !enabled.is_truthy() {
        return Ok(());
    }

    let data_collector_definition = container.get_definition("data_collector.doctrine")?;
    let mut managers = data_collector_definition
        .argument(3)?
        .as_array()
        .cloned()
        .unwrap_or_default();
    let _ = managers.push(Value::from(name.as_str()));
    data_collector_definition.replace_argument(3, Value::from(managers))?;
    Ok(())
}

/// `loadCacheDriver($cacheName, $objectManagerName, $cacheDriver, $container)`.
fn load_cache_driver(
    cache_name: &str,
    object_manager_name: &str,
    cache_driver: &PhpArray,
    container: &mut ContainerBuilder,
) -> Result<String> {
    let alias_id = element_name(&format!("{object_manager_name}_{cache_name}"));

    let driver_type = match get(cache_driver, "type") {
        Value::Null => "pool".to_owned(),
        v => string(v),
    };
    let service_id = match driver_type.as_str() {
        "service" => string(get(cache_driver, "id")),
        "pool" => match get(cache_driver, "pool") {
            Value::Null => {
                create_array_adapter_cache_pool(container, object_manager_name, cache_name)?
            }
            pool => string(pool),
        },
        _ => {
            return Err(invalid_argument_exception(format!(
                "Unknown cache of type \"{driver_type}\" configured for cache \"{cache_name}\" in entity manager \"{object_manager_name}\"."
            )));
        }
    };

    container.set_alias(&alias_id, private_alias(&service_id))?;

    Ok(alias_id)
}

/// `loadOrmCacheDrivers($entityManager, $container)`.
fn load_orm_cache_drivers(
    entity_manager: &PhpArray,
    container: &mut ContainerBuilder,
) -> Result<()> {
    let name = string(get(entity_manager, "name"));
    if isset(entity_manager, "metadata_cache_driver") {
        load_cache_driver(
            "metadata_cache",
            &name,
            &array(entity_manager, "metadata_cache_driver"),
            container,
        )?;
    } else {
        create_metadata_cache(&name, container)?;
    }

    load_cache_driver(
        "result_cache",
        &name,
        &array(entity_manager, "result_cache_driver"),
        container,
    )?;
    load_cache_driver(
        "query_cache",
        &name,
        &array(entity_manager, "query_cache_driver"),
        container,
    )?;
    Ok(())
}

/// `createMetadataCache($objectManagerName, $container)`.
fn create_metadata_cache(
    object_manager_name: &str,
    container: &mut ContainerBuilder,
) -> Result<()> {
    let alias_id = element_name(&format!("{object_manager_name}_metadata_cache"));
    let cache_id = format!("cache.doctrine.orm.{object_manager_name}.metadata");

    let mut cache = Definition::new(Some(ARRAY_ADAPTER), PhpArray::new());

    if !container.get_parameter("kernel.debug")?.is_truthy() {
        let php_array_file =
            format!("%kernel.build_dir%/doctrine/orm/{object_manager_name}_metadata.php");
        let cache_warmer_service_id =
            element_name(&format!("{object_manager_name}_metadata_cache_warmer"));

        container
            .register(
                &cache_warmer_service_id,
                Some(DOCTRINE_METADATA_CACHE_WARMER),
            )?
            .set_arguments(PhpArray::list([
                reference(&format!(
                    "doctrine.orm.{object_manager_name}_entity_manager"
                )),
                Value::from(php_array_file.as_str()),
            ]))
            .add_tag("kernel.cache_warmer", php_array!["priority" => 1000]);

        cache = Definition::new(
            Some(PHP_ARRAY_ADAPTER),
            PhpArray::list([Value::from(php_array_file.as_str()), Value::from(cache)]),
        );
    }

    container.set_definition(&cache_id, cache)?;
    container.set_alias(&alias_id, cache_id.as_str())?;
    Ok(())
}

/// `loadPropertyInfoExtractor($entityManagerName, $classMetadataFactoryName, $container)`.
fn load_property_info_extractor(
    entity_manager_name: &str,
    class_metadata_factory_name: &str,
    container: &mut ContainerBuilder,
) -> Result<()> {
    let property_extractor_definition = container.register(
        &format!("doctrine.orm.{entity_manager_name}_entity_manager.property_info_extractor"),
        Some(DOCTRINE_EXTRACTOR),
    )?;
    let argument_id = format!("doctrine.orm.{entity_manager_name}_entity_manager");

    property_extractor_definition.add_argument(Reference::new(argument_id.as_str()));
    property_extractor_definition
        .add_argument(Reference::new(format!("{argument_id}.event_manager")));

    // A custom metadata factory might not use the metadata driver to decide which classes are mapped
    if [ORM_CLASS_METADATA_FACTORY, BUNDLE_CLASS_METADATA_FACTORY]
        .contains(&class_metadata_factory_name)
    {
        property_extractor_definition.add_argument(Reference::new(format!(
            "doctrine.orm.{entity_manager_name}_metadata_driver"
        )));
    }

    property_extractor_definition
        .add_tag(
            "property_info.list_extractor",
            php_array!["priority" => -1001],
        )
        .add_tag(
            "property_info.type_extractor",
            php_array!["priority" => -999],
        )
        .add_tag(
            "property_info.access_extractor",
            php_array!["priority" => -999],
        );
    Ok(())
}

/// `loadValidatorLoader($entityManagerName, $container)`.
fn load_validator_loader(
    entity_manager_name: &str,
    container: &mut ContainerBuilder,
) -> Result<()> {
    let validator_loader_definition = container.register(
        &format!("doctrine.orm.{entity_manager_name}_entity_manager.validator_loader"),
        Some(DOCTRINE_LOADER),
    )?;
    validator_loader_definition.add_argument(Reference::new(format!(
        "doctrine.orm.{entity_manager_name}_entity_manager"
    )));

    validator_loader_definition.add_tag("validator.auto_mapper", php_array!["priority" => -100]);
    Ok(())
}

/// `loadMessengerServices($container)`.
fn load_messenger_services(ctx: &Ctx) -> Result<()> {
    // If the Messenger component is installed, wire it:

    if !exists(&ctx.classes, MESSAGE_BUS_INTERFACE, true) {
        return Ok(());
    }

    ctx.load("messenger.php")?;

    // The DBAL middlewares exist since symfony/doctrine-bridge 8.2
    let dbal_middlewares = [
        "messenger.middleware.doctrine_dbal_transaction",
        "messenger.middleware.doctrine_dbal_ping_connection",
        "messenger.middleware.doctrine_dbal_close_connection",
        "messenger.middleware.doctrine_dbal_open_transaction_logger",
    ];

    let mut container = ctx.c();
    for middleware_id in dbal_middlewares {
        // (string) $container->getDefinition($middlewareId)->getClass()
        let class = container
            .get_definition(middleware_id)?
            .class()
            .unwrap_or_default();
        if exists(&ctx.classes, &class, false) {
            continue;
        }

        container.remove_definition(middleware_id);
    }

    if !exists(&ctx.classes, POSTGRE_SQL_NOTIFY_ON_IDLE_LISTENER, false) {
        container.remove_definition("messenger.transport.doctrine.pg_notify_on_idle_listener");
    }

    // The Doctrine transport component (symfony/doctrine-messenger) is optional.
    // Remove service definition, if it is not available
    if exists(&ctx.classes, DOCTRINE_TRANSPORT_FACTORY, false) {
        return Ok(());
    }

    container.remove_definition("messenger.transport.doctrine.factory");
    container.remove_definition("doctrine.orm.messenger.doctrine_schema_listener");
    Ok(())
}

/// `createArrayAdapterCachePool($container, $objectManagerName, $cacheName)`.
fn create_array_adapter_cache_pool(
    container: &mut ContainerBuilder,
    object_manager_name: &str,
    cache_name: &str,
) -> Result<String> {
    let id = format!(
        "cache.doctrine.orm.{object_manager_name}.{}",
        cache_name.replace("_cache", "")
    );

    let pool_definition = container.register(&id, Some(ARRAY_ADAPTER))?;
    pool_definition.add_tag("cache.pool", PhpArray::new());
    container.set_definition(&id, pool_definition)?;

    Ok(id)
}

/// `registerDbalMiddlewares(...)`, after its `middlewares.php` load.
fn register_dbal_middlewares(
    container: &ContainerBuilder,
    conn_with_logging: &[Value],
    conn_with_profiling: &[Value],
    conn_with_backtrace: &[Value],
    conn_with_ttl: &[Value],
) -> Result<()> {
    let logging_middleware_abstract_def =
        container.get_definition("doctrine.dbal.logging_middleware")?;
    for conn_name in conn_with_logging {
        logging_middleware_abstract_def.add_tag(
            "doctrine.middleware",
            php_array!["connection" => conn_name.clone(), "priority" => 10],
        );
    }

    container
        .get_definition("doctrine.debug_data_holder")?
        .replace_argument(
            0,
            Value::from(PhpArray::list(conn_with_backtrace.iter().cloned())),
        )?;
    let debug_middleware_abstract_def =
        container.get_definition("doctrine.dbal.debug_middleware")?;
    for conn_name in conn_with_profiling {
        debug_middleware_abstract_def.add_tag(
            "doctrine.middleware",
            php_array!["connection" => conn_name.clone(), "priority" => 10],
        );
    }

    let idle_connection_middleware_abstract_def =
        container.get_definition("doctrine.dbal.idle_connection_middleware")?;
    for conn_name in conn_with_ttl {
        idle_connection_middleware_abstract_def.add_tag(
            "doctrine.middleware",
            php_array!["connection" => conn_name.clone(), "priority" => 10],
        );
    }
    Ok(())
}

/// The loader of the service files, over the shared container.
struct Ctx {
    shared: SharedContainer,
    classes: Arc<ClassRegistry>,
    loader: Arc<PhpFileLoader>,
}

impl Ctx {
    /// `new PhpFileLoader($container, new FileLocator(__DIR__ . '/../../config'))`.
    fn new(shared: &SharedContainer) -> Self {
        let classes = lock(shared).class_registry();
        let dir = format!("vendor://{CONFIG_DIR}");
        let loader = PhpFileLoader::new(
            shared.clone(),
            Arc::new(FileLocator::new([dir.as_bytes()])),
            None,
            false,
        );
        for (path, php) in php_files() {
            loader.register(&path, php);
        }
        Self {
            shared: shared.clone(),
            classes,
            loader,
        }
    }

    fn c(&self) -> MutexGuard<'_, ContainerBuilder> {
        lock(&self.shared)
    }

    /// `$loader->load($file)`.
    fn load(&self, file: &str) -> Result<()> {
        self.loader
            .load(&Value::from(file), None)
            .map(|_| ())
            .map_err(|e| from_config_error(&e))
    }
}

impl ExtensionInterface for DoctrineExtension {
    fn class(&self) -> &str {
        CLASS
    }

    /// `load($configs, $container)`.
    fn load(&self, configs: &[PhpArray], container: &mut ContainerBuilder) -> Result<()> {
        with_shared(container, |shared| self.load_shared(configs, shared))
    }

    /// `getAlias()`: "doctrine", by the naming convention.
    fn get_alias(&self) -> String {
        "doctrine".to_owned()
    }

    fn is_extension(&self) -> bool {
        true
    }

    fn get_processed_configs(&self) -> Option<Vec<PhpArray>> {
        Some(self.base.get_processed_configs())
    }

    fn get_configuration_class(
        &self,
        _config: &[PhpArray],
        _container: &mut ContainerBuilder,
    ) -> Option<String> {
        Some(super::configuration::CLASS.to_owned())
    }

    /// `getConfiguration($config, $container)`: `new
    /// Configuration((bool) $container->getParameter('kernel.debug'))`.
    fn get_configuration(
        &self,
        _config: &[PhpArray],
        container: &ContainerBuilder,
    ) -> Option<Box<dyn ConfigurationInterface>> {
        let debug = container
            .get_parameter("kernel.debug")
            .is_ok_and(|d| d.is_truthy());
        Some(Box::new(Configuration::new(debug)))
    }
}

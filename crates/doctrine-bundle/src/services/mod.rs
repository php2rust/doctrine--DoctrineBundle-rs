//! Run-time constructors of the services `DoctrineBundle` defines.
//!
//! These are its own services and the DBAL, ORM and bridge services its
//! configuration defines. Not
//! upstream's: PHP's container runs `new $class(...$arguments)`; a Rust
//! container calls these. [`DoctrineBundle`](crate::DoctrineBundle)'s
//! `build()` adds them to the container's classes.
//!
//! Each service is a PHP object that holds the Rust one
//! ([`ServiceObject`]); an entity manager is the bridge's
//! `ObjectManagerObject`.
//!
//! Upstream: none

#![expect(
    clippy::disallowed_types,
    reason = "services are shared by the container and the services that get them (Arc), as PHP shares objects"
)]

pub mod bridge;
pub mod cache_warmer;
pub mod classes;
pub mod connection;
pub mod dbal;
pub mod expression_language;
#[cfg(feature = "messenger")]
pub mod messenger;
pub mod object;
pub mod orm;
pub mod property_info;
pub mod query_builder;
pub mod registry;
mod repository;
pub mod schema_listeners;
#[cfg(feature = "security-bundle")]
pub mod security;

use std::any::Any;
use std::result::Result as StdResult;
use std::sync::{Arc, Mutex, PoisonError};

use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value};
use php2rs_doctrine_dbal::Connection;
use php2rs_doctrine_dbal::cache::pool::{ArrayAdapter, CacheItemPool};
use php2rs_doctrine_dbal::logging::Middleware as LoggingMiddleware;
use php2rs_doctrine_dbal::schema::SchemaManagerFactory;
use php2rs_doctrine_dbal::tools::DsnParser;
use php2rs_doctrine_dbal::tools::console::ConnectionProvider;
use php2rs_doctrine_dbal::tools::console::command::{RunSqlCommand, run_sql_command};
use php2rs_doctrine_dbal::types::TypeProvider;
use php2rs_doctrine_event_manager::{EventListener, EventManagerInterface, ListenerError};
use php2rs_doctrine_orm::cache::logging::{CacheLogger, CacheLoggerChain, StatisticsCacheLogger};
use php2rs_doctrine_orm::cache::{
    CacheConfiguration, CacheFactory, DefaultCacheFactory, DefaultRegion, FileLockRegion, Region,
    RegionsConfiguration,
};
use php2rs_doctrine_orm::configuration::Configuration as OrmConfiguration;
use php2rs_doctrine_orm::mapping::driver::xml_driver::DEFAULT_FILE_EXTENSION;
use php2rs_doctrine_orm::mapping::entity_listener_resolver::EntityListenerResolver;
use php2rs_doctrine_orm::mapping::naming_strategy::{
    DefaultNamingStrategy, NamingStrategy, UnderscoreNamingStrategy,
};
use php2rs_doctrine_orm::mapping::quote_strategy::{
    AnsiQuoteStrategy, DefaultQuoteStrategy, QuoteStrategy,
};
use php2rs_doctrine_orm::mapping::typed_field_mapper::{
    ChainTypedFieldMapper, DefaultTypedFieldMapper, TypedFieldMapper,
};
use php2rs_doctrine_orm::repository::RepositoryFactory;
use php2rs_doctrine_orm::tools::ResolveTargetEntityListener;
use php2rs_doctrine_orm::tools::attach_entity_listeners_listener::AttachEntityListenersListener;
use php2rs_doctrine_orm::tools::console::{EntityManagerProvider, command as orm_commands};
use php2rs_doctrine_persistence::ManagerRegistry;
use php2rs_doctrine_persistence::event::EventManagerObject;
use php2rs_doctrine_persistence::mapping::driver::{PHPDriver, StaticPHPDriver};
use symfony_console::application::SharedCommand;
use symfony_console::command::command::Command;
use symfony_dependency_injection::InvalidBehavior;
use symfony_dependency_injection::class_metadata::{
    ClassMetadata, ClassRegistry, current_class_registry,
};
use symfony_dependency_injection::container_builder::container_handle_of;
use symfony_dependency_injection::exception::{Error, ErrorKind, Result};
use symfony_dependency_injection::logger_object::logger_of;
use symfony_dependency_injection::service_locator::ServiceLocator;
use symfony_doctrine_bridge::container_aware_event_manager::{
    ContainerAwareEventManager, InitialListener, ListenerLocator, ListenerRef,
};
#[cfg(feature = "serializer")]
use symfony_doctrine_bridge::serializer;
use symfony_doctrine_bridge::{id_generator, types as bridge_types};
use symfony_event_dispatcher::EventSubscriber;
use symfony_event_dispatcher::dependency_injection::CallableObject;
use symfony_http_kernel::debug::services::StopwatchObject;
use symfony_http_kernel::profiler::collector::collector;
use symfony_http_kernel::profiler::services::{ProfilerObject, collector_value};
use symfony_http_kernel::services::{arc_of, argument};
use symfony_twig_bridge::service::EnvironmentObject;

use self::dbal::{
    ConfigurationService, ConnectionExpiries, ConnectionFactory, IdleConnectionListener,
    IdleConnectionMiddleware, MiddlewareService,
};
pub use self::object::ServiceObject;
use self::object::SharedMethods;
use self::orm::{
    AttachEntityListeners, DriverObject, ListenerObject, ManagerConfigurator, listener_of_service,
};
use self::query_builder::SharedConnection;
use self::registry::{Registry, RegistryContainer, RegistryService};
use crate::command::{
    CreateDatabaseDoctrineCommand, DropDatabaseDoctrineCommand, create_database_doctrine_command,
    drop_database_doctrine_command,
};
use crate::container::psr_container_of;
use crate::controller::ProfilerController;
use crate::data_collector::DoctrineDataCollector;
use crate::dbal::{
    ManagerRegistryAwareConnectionProvider, RegexSchemaAssetFilter, SchemaAssetsFilterManager,
    TypeProviderGlobalFallback,
};
use crate::mapping::{ContainerEntityListenerResolver, EntityListenerServiceResolver};
use crate::middleware::{BacktraceDebugDataHolder, DebugMiddleware};
use crate::orm::ManagerRegistryAwareEntityManagerProvider;
use crate::repository::ContainerRepositoryFactory;

const CONNECTION_FACTORY: &str = "Doctrine\\Bundle\\DoctrineBundle\\ConnectionFactory";
const CONNECTION_PROVIDER: &str = "Doctrine\\DBAL\\Tools\\Console\\ConnectionProvider";
const DSN_PARSER: &str = "Doctrine\\DBAL\\Tools\\DsnParser";
const DBAL_CONFIGURATION: &str = "Doctrine\\DBAL\\Configuration";
const SCHEMA_MANAGER_FACTORY: &str = "Doctrine\\DBAL\\Schema\\DefaultSchemaManagerFactory";
const LOGGING_MIDDLEWARE: &str = "Doctrine\\DBAL\\Logging\\Middleware";
const DEBUG_MIDDLEWARE: &str = "Doctrine\\Bundle\\DoctrineBundle\\Middleware\\DebugMiddleware";
const IDLE_CONNECTION_MIDDLEWARE: &str =
    "Doctrine\\Bundle\\DoctrineBundle\\Middleware\\IdleConnectionMiddleware";
const DEBUG_DATA_HOLDER: &str =
    "Doctrine\\Bundle\\DoctrineBundle\\Middleware\\BacktraceDebugDataHolder";
const ARRAY_OBJECT: &str = "ArrayObject";
const ORM_CONFIGURATION: &str = "Doctrine\\ORM\\Configuration";
const ARRAY_ADAPTER: &str = "Symfony\\Component\\Cache\\Adapter\\ArrayAdapter";
const PHP_ARRAY_ADAPTER: &str = "Symfony\\Component\\Cache\\Adapter\\PhpArrayAdapter";
const CACHE_CONFIGURATION: &str = "Doctrine\\ORM\\Cache\\CacheConfiguration";
const REGIONS_CONFIGURATION: &str = "Doctrine\\ORM\\Cache\\RegionsConfiguration";
const DEFAULT_CACHE_FACTORY: &str = "Doctrine\\ORM\\Cache\\DefaultCacheFactory";
const DEFAULT_REGION: &str = "Doctrine\\ORM\\Cache\\Region\\DefaultRegion";
const FILE_LOCK_REGION: &str = "Doctrine\\ORM\\Cache\\Region\\FileLockRegion";
const CACHE_LOGGER_CHAIN: &str = "Doctrine\\ORM\\Cache\\Logging\\CacheLoggerChain";
const STATISTICS_CACHE_LOGGER: &str = "Doctrine\\ORM\\Cache\\Logging\\StatisticsCacheLogger";
const NAMING_STRATEGY: &str = "Doctrine\\ORM\\Mapping\\DefaultNamingStrategy";
const QUOTE_STRATEGY: &str = "Doctrine\\ORM\\Mapping\\DefaultQuoteStrategy";
const UNDERSCORE_NAMING_STRATEGY: &str = "Doctrine\\ORM\\Mapping\\UnderscoreNamingStrategy";
const ANSI_QUOTE_STRATEGY: &str = "Doctrine\\ORM\\Mapping\\AnsiQuoteStrategy";
const TYPED_FIELD_MAPPER: &str = "Doctrine\\ORM\\Mapping\\DefaultTypedFieldMapper";
const CHAIN_TYPED_FIELD_MAPPER: &str = "Doctrine\\ORM\\Mapping\\ChainTypedFieldMapper";
const TYPED_FIELD_MAPPER_INTERFACE: &str = "Doctrine\\ORM\\Mapping\\TypedFieldMapper";
const ENTITY_LISTENER_RESOLVER: &str =
    "Doctrine\\Bundle\\DoctrineBundle\\Mapping\\ContainerEntityListenerResolver";
const REPOSITORY_FACTORY: &str =
    "Doctrine\\Bundle\\DoctrineBundle\\Repository\\ContainerRepositoryFactory";
const MANAGER_CONFIGURATOR: &str = "Doctrine\\Bundle\\DoctrineBundle\\ManagerConfigurator";
const ATTACH_ENTITY_LISTENERS: &str = "Doctrine\\ORM\\Tools\\AttachEntityListenersListener";
const ENTITY_MANAGER: &str = "Doctrine\\ORM\\EntityManager";
const RESET_INTERFACE: &str = "Symfony\\Contracts\\Service\\ResetInterface";
const EVENT_SUBSCRIBER_INTERFACE: &str =
    "Symfony\\Component\\EventDispatcher\\EventSubscriberInterface";

/// A thrown PHP error as the container's error.
fn error(e: &Thrown) -> Error {
    Error::new(
        ErrorKind::Other(e.class.clone()),
        e.message.to_string_lossy().into_owned(),
    )
}

/// `TypeError` for a constructor argument of the wrong type.
fn type_error(class: &str, position: i64, name: &str, type_name: &str, given: &Value) -> Error {
    Error::new(
        ErrorKind::Other("TypeError".to_owned()),
        format!(
            "{class}::__construct(): Argument #{} (${name}) must be of type {type_name}, {} given",
            position + 1,
            given.debug_type()
        ),
    )
}

/// An argument that must be an object of the kind `of` reads.
fn required<T: ?Sized>(
    arguments: &PhpArray,
    class: &str,
    position: i64,
    name: &str,
    type_name: &str,
    of: impl Fn(&Value) -> Option<Arc<T>>,
) -> Result<Arc<T>> {
    let value = argument(arguments, position, name);
    of(&value).ok_or_else(|| type_error(class, position, name, type_name, &value))
}

/// An array argument (`[]` when it is not given).
fn array(arguments: &PhpArray, class: &str, position: i64, name: &str) -> Result<PhpArray> {
    match argument(arguments, position, name) {
        Value::Array(array) => Ok(array),
        Value::Null => Ok(PhpArray::new()),
        other => Err(type_error(class, position, name, "array", &other)),
    }
}

/// The guard of a poisoned lock: the data as the panic left it.
#[expect(
    clippy::disallowed_methods,
    reason = "a panic in another thread leaves the data usable, as PHP has no poisoning"
)]
fn ignore_poison<T>(error: PoisonError<T>) -> T {
    error.into_inner()
}

/// The string of a value (`(string)`), lossy.
fn string(value: &Value) -> String {
    value
        .to_php_string()
        .map_or_default(|s| s.to_string_lossy().into_owned())
}

/// The string pairs of an array (key => value).
fn string_map(array: &PhpArray) -> Vec<(String, String)> {
    array
        .iter()
        .map(|(key, value)| (string(&key.to_value()), string(value)))
        .collect()
}

/// A `LogicException` for a part of a service that is not ported.
fn not_ported(class: &str, what: &str) -> Error {
    Error::new(
        ErrorKind::Other("LogicException".to_owned()),
        format!("{class}: {what} is not ported."),
    )
}

/// The parents and interfaces of the bundle's `DoctrineDataCollector`.
const DATA_COLLECTOR_PARENTS: &[&str] = &[
    "Symfony\\Bridge\\Doctrine\\DataCollector\\DoctrineDataCollector",
    "Symfony\\Component\\HttpKernel\\DataCollector\\DataCollector",
    "Symfony\\Component\\HttpKernel\\DataCollector\\DataCollectorInterface",
    "Symfony\\Contracts\\Service\\ResetInterface",
    "Symfony\\Component\\HttpKernel\\DataCollector\\LateDataCollectorInterface",
];

/// The class's metadata with the constructor `constructor`.
fn add(
    registry: &mut ClassRegistry,
    class: &str,
    constructor: impl Fn(&PhpArray) -> Result<Value> + Send + Sync + 'static,
) {
    let metadata = registry
        .class(class)
        .map_or_else(|| ClassMetadata::class(class), |c| (*c).clone())
        .with_constructor(constructor);
    registry.add_class(metadata);
}

/// An ORM console command of `doctrine.orm.command.entity_manager_provider`.
type OrmCommand = fn(Arc<dyn EntityManagerProvider>) -> symfony_console::Result<Command>;

/// The ORM console commands `config/orm.php` declares, with their
/// `new $class($entityManagerProvider)`.
const ORM_COMMANDS: &[(&str, OrmCommand)] = &[
    (
        orm_commands::clear_cache::metadata_command::CLASS,
        orm_commands::clear_cache::MetadataCommand::command,
    ),
    (
        orm_commands::clear_cache::query_command::CLASS,
        orm_commands::clear_cache::QueryCommand::command,
    ),
    (
        orm_commands::clear_cache::result_command::CLASS,
        orm_commands::clear_cache::ResultCommand::command,
    ),
    (
        orm_commands::clear_cache::collection_region_command::CLASS,
        orm_commands::clear_cache::CollectionRegionCommand::command,
    ),
    (
        orm_commands::clear_cache::entity_region_command::CLASS,
        orm_commands::clear_cache::EntityRegionCommand::command,
    ),
    (
        orm_commands::clear_cache::query_region_command::CLASS,
        orm_commands::clear_cache::QueryRegionCommand::command,
    ),
    (
        orm_commands::schema_tool::create_command::CLASS,
        orm_commands::schema_tool::CreateCommand::command,
    ),
    (
        orm_commands::schema_tool::drop_command::CLASS,
        orm_commands::schema_tool::DropCommand::command,
    ),
    (
        orm_commands::schema_tool::update_command::CLASS,
        orm_commands::schema_tool::UpdateCommand::command,
    ),
    (
        orm_commands::info_command::CLASS,
        orm_commands::InfoCommand::command,
    ),
    (
        orm_commands::mapping_describe_command::CLASS,
        orm_commands::MappingDescribeCommand::command,
    ),
    (
        orm_commands::run_dql_command::CLASS,
        orm_commands::RunDqlCommand::command,
    ),
    (
        orm_commands::validate_schema_command::CLASS,
        orm_commands::ValidateSchemaCommand::command,
    ),
];

/// The entity manager provider of the ORM console commands, and the
/// commands.
fn register_orm_commands(registry: &mut ClassRegistry) {
    add(
        registry,
        ManagerRegistryAwareEntityManagerProvider::CLASS,
        |arguments| {
            let manager_registry = required(
                arguments,
                ManagerRegistryAwareEntityManagerProvider::CLASS,
                0,
                "managerRegistry",
                "Doctrine\\Persistence\\ManagerRegistry",
                registry::registry_of,
            )?;
            let provider: Arc<dyn EntityManagerProvider> = Arc::new(
                ManagerRegistryAwareEntityManagerProvider::new(manager_registry),
            );
            Ok(ServiceObject::value(
                ManagerRegistryAwareEntityManagerProvider::CLASS,
                &["Doctrine\\ORM\\Tools\\Console\\EntityManagerProvider"],
                provider,
            ))
        },
    );
    for &(class, command) in ORM_COMMANDS {
        add(registry, class, move |arguments| {
            let provider = required(
                arguments,
                class,
                0,
                "entityManagerProvider",
                "Doctrine\\ORM\\Tools\\Console\\EntityManagerProvider",
                ServiceObject::<dyn EntityManagerProvider>::of,
            )?;
            let command = command(provider)
                .map_err(|e| Error::new(ErrorKind::Other(e.class().to_owned()), e.message()))?;
            Ok(SharedCommand::new(command).to_value())
        });
    }
}

/// `doctrine:database:create` and `doctrine:database:drop`.
fn register_database_commands(registry: &mut ClassRegistry) {
    type NewCommand = fn(Arc<dyn ManagerRegistry>) -> symfony_console::Result<Command>;

    let commands: [(&'static str, NewCommand); 2] = [
        (
            create_database_doctrine_command::CLASS,
            CreateDatabaseDoctrineCommand::command,
        ),
        (
            drop_database_doctrine_command::CLASS,
            DropDatabaseDoctrineCommand::command,
        ),
    ];
    for (class, new) in commands {
        add(registry, class, move |arguments| {
            let doctrine = required(
                arguments,
                class,
                0,
                "doctrine",
                "Doctrine\\Persistence\\ManagerRegistry",
                registry::registry_of,
            )?;
            let command = new(doctrine)
                .map_err(|e| Error::new(ErrorKind::Other(e.class().to_owned()), e.message()))?;
            Ok(SharedCommand::new(command).to_value())
        });
    }
}

/// The connection provider of `dbal:run-sql`, and the command.
fn register_run_sql_command(registry: &mut ClassRegistry) {
    add(
        registry,
        ManagerRegistryAwareConnectionProvider::CLASS,
        |arguments| {
            let manager_registry = required(
                arguments,
                ManagerRegistryAwareConnectionProvider::CLASS,
                0,
                "managerRegistry",
                "Doctrine\\Persistence\\AbstractManagerRegistry",
                registry::registry_of,
            )?;
            let provider: Arc<dyn ConnectionProvider> = Arc::new(
                ManagerRegistryAwareConnectionProvider::new(manager_registry),
            );
            Ok(ServiceObject::value(
                ManagerRegistryAwareConnectionProvider::CLASS,
                &[CONNECTION_PROVIDER],
                provider,
            ))
        },
    );
    add(registry, run_sql_command::CLASS, |arguments| {
        let provider = required(
            arguments,
            run_sql_command::CLASS,
            0,
            "connectionProvider",
            CONNECTION_PROVIDER,
            ServiceObject::<dyn ConnectionProvider>::of,
        )?;
        let command = RunSqlCommand::command(provider)
            .map_err(|e| Error::new(ErrorKind::Other(e.class().to_owned()), e.message()))?;
        Ok(SharedCommand::new(command).to_value())
    });
}

/// `doctrine.profiler_controller`.
fn register_profiler_controller(registry: &mut ClassRegistry) {
    add(registry, ProfilerController::CLASS, |arguments| {
        let class = ProfilerController::CLASS;
        let twig = required(
            arguments,
            class,
            0,
            "twig",
            "Twig\\Environment",
            EnvironmentObject::of,
        )?;
        let manager_registry = required(
            arguments,
            class,
            1,
            "registry",
            "Doctrine\\Persistence\\ConnectionRegistry",
            registry::registry_of,
        )?;
        let profiler = required(
            arguments,
            class,
            2,
            "profiler",
            "Symfony\\Component\\HttpKernel\\Profiler\\Profiler",
            ProfilerObject::of,
        )?;
        Ok(ServiceObject::value(
            class,
            &[],
            Arc::new(ProfilerController::new(twig, manager_registry, profiler)),
        ))
    });
}

/// The methods of `ContainerEntityListenerResolver` the container calls.
const ENTITY_LISTENER_RESOLVER_METHODS: &[object::Method<ContainerEntityListenerResolver>] = &[
    ("register", |resolver, args| {
        resolver
            .register_value(&args.first().cloned().unwrap_or_default())
            .map(|()| Value::Null)
    }),
    ("registerService", |resolver, args| {
        let class_name = args.first().map_or_else(String::new, string);
        let service_id = args.get(1).map_or_else(String::new, string);
        resolver.register_service(&class_name, &service_id);
        Ok(Value::Null)
    }),
    ("clear", |resolver, args| {
        let class_name = args.first().filter(|v| !v.is_null()).map(string);
        resolver.clear(class_name.as_deref());
        Ok(Value::Null)
    }),
    ("resolve", |resolver, args| {
        let class_name = args.first().map_or_else(String::new, string);
        resolver.resolve(&class_name).map(Value::Object)
    }),
];

/// Adds the constructors of the services to `registry`.
pub fn register_classes(registry: &mut ClassRegistry) {
    register_dbal(registry);
    register_database_commands(registry);
    register_run_sql_command(registry);
    register_profiler_controller(registry);
    register_orm(registry);
    cache_warmer::register_classes(registry);
    register_listeners(registry);
    bridge::register_classes(registry);
    #[cfg(feature = "messenger")]
    messenger::register_classes(registry);
    #[cfg(feature = "security-bundle")]
    security::register_classes(registry);
    #[cfg(feature = "serializer")]
    serializer::register_classes(registry);
    expression_language::register(registry);
    bridge_types::register_classes(registry);
    id_generator::register_classes(registry);
    // `new $class()` of the ORM, for a generator that is no service.
    id_generator::register();
}

/// `ConnectionFactory`'s `?ServiceProviderInterface $types`.
fn types_argument(arguments: &PhpArray) -> Result<Option<Arc<ServiceLocator>>> {
    let types = argument(arguments, 0, "types");
    if types.is_null() {
        return Ok(None);
    }
    arc_of::<ServiceLocator>(&types).map(Some).ok_or_else(|| {
        type_error(
            CONNECTION_FACTORY,
            0,
            "types",
            "?Symfony\\Contracts\\Service\\ServiceProviderInterface",
            &types,
        )
    })
}

/// `data_collector.doctrine`: the bundle's `DoctrineDataCollector`, a
/// late profiler collector.
fn register_data_collector(registry: &mut ClassRegistry) {
    add(registry, DoctrineDataCollector::CLASS, |arguments| {
        let class = DoctrineDataCollector::CLASS;
        let registry = required(
            arguments,
            class,
            0,
            "registry",
            "Doctrine\\Persistence\\ManagerRegistry",
            registry::registry_of,
        )?;
        let should_validate_schema = match argument(arguments, 1, "shouldValidateSchema") {
            Value::Null => true,
            Value::Bool(validate) => validate,
            other => return Err(type_error(class, 1, "shouldValidateSchema", "bool", &other)),
        };
        let debug_data_holder = match argument(arguments, 2, "debugDataHolder") {
            Value::Null => None,
            given => Some(Arc::clone(
                ServiceObject::<BacktraceDebugDataHolder>::of(&given)
                    .ok_or_else(|| {
                        type_error(
                            class,
                            2,
                            "debugDataHolder",
                            "?Symfony\\Bridge\\Doctrine\\Middleware\\Debug\\DebugDataHolder",
                            &given,
                        )
                    })?
                    .parent(),
            )),
        };
        let second_level_cache_managers: Vec<String> =
            array(arguments, class, 3, "secondLevelCacheManagers")?
                .values()
                .map(string)
                .collect();
        let data_collector = DoctrineDataCollector::new(
            registry,
            should_validate_schema,
            debug_data_holder,
            &second_level_cache_managers,
        );
        Ok(collector_value(
            DoctrineDataCollector::CLASS,
            collector(Box::new(data_collector)),
            DATA_COLLECTOR_PARENTS,
            Vec::new(),
            None,
        ))
    });
}

/// `new TypeProviderGlobalFallback($services)`.
fn register_type_provider(registry: &mut ClassRegistry) {
    add(registry, TypeProviderGlobalFallback::CLASS, |arguments| {
        let services = required(
            arguments,
            TypeProviderGlobalFallback::CLASS,
            0,
            "services",
            "Symfony\\Contracts\\Service\\ServiceProviderInterface",
            arc_of::<ServiceLocator>,
        )?;
        let provider: Arc<dyn TypeProvider> = Arc::new(TypeProviderGlobalFallback::new(services));
        Ok(ServiceObject::value(
            TypeProviderGlobalFallback::CLASS,
            &[
                "Doctrine\\DBAL\\Types\\TypeProvider",
                "IteratorAggregate",
                "Traversable",
            ],
            provider,
        ))
    });
}

fn register_dbal(registry: &mut ClassRegistry) {
    register_data_collector(registry);
    add(registry, registry::CLASS, |arguments| {
        let container = required(
            arguments,
            registry::CLASS,
            0,
            "container",
            "Symfony\\Component\\DependencyInjection\\Container",
            RegistryContainer::of,
        )?;
        let connections = string_map(&array(arguments, registry::CLASS, 1, "connections")?);
        let managers = string_map(&array(arguments, registry::CLASS, 2, "entityManagers")?);
        let default_connection = string(&argument(arguments, 3, "defaultConnection"));
        let default_manager = string(&argument(arguments, 4, "defaultEntityManager"));
        let drivers = argument(arguments, 5, "metadataDrivers");
        let drivers = if drivers.is_null() {
            None
        } else {
            Some(arc_of::<ServiceLocator>(&drivers).ok_or_else(|| {
                type_error(
                    registry::CLASS,
                    5,
                    "metadataDrivers",
                    "?Psr\\Container\\ContainerInterface",
                    &drivers,
                )
            })?)
        };
        let decorated = string_map(&array(arguments, registry::CLASS, 6, "decoratedManagers")?);
        let registry = Registry::new(
            RegistryContainer::clone(&container),
            connections,
            managers,
            &default_connection,
            &default_manager,
            drivers,
            decorated,
        );
        Ok(registry::value(Arc::new(RegistryService(registry))))
    });
    add(registry, DSN_PARSER, |arguments| {
        let map = string_map(&array(arguments, DSN_PARSER, 0, "schemeMapping")?);
        Ok(ServiceObject::value(
            DSN_PARSER,
            &[],
            Arc::new(DsnParser::new(map)),
        ))
    });
    add(registry, CONNECTION_FACTORY, |arguments| {
        let types = types_argument(arguments)?;
        let parser = argument(arguments, 1, "dsnParser");
        let parser = if parser.is_null() {
            None
        } else {
            let parser = ServiceObject::<DsnParser>::of(&parser).ok_or_else(|| {
                type_error(
                    CONNECTION_FACTORY,
                    1,
                    "dsnParser",
                    "?Doctrine\\DBAL\\Tools\\DsnParser",
                    &parser,
                )
            })?;
            Some((*parser).clone())
        };
        Ok(ServiceObject::with_methods(
            CONNECTION_FACTORY,
            &[],
            Arc::new(ConnectionFactory::new(types, parser)),
            CONNECTION_FACTORY_METHODS,
        ))
    });
    add(registry, DBAL_CONFIGURATION, |_| {
        Ok(ServiceObject::with_methods(
            DBAL_CONFIGURATION,
            &[],
            Arc::new(Mutex::new(php2rs_doctrine_dbal::Configuration::default())),
            dbal::CONFIGURATION_METHODS,
        ))
    });
    add(registry, SCHEMA_MANAGER_FACTORY, |_| {
        let factory: Arc<dyn SchemaManagerFactory> = dbal::default_schema_manager_factory();
        Ok(ServiceObject::value(
            SCHEMA_MANAGER_FACTORY,
            &["Doctrine\\DBAL\\Schema\\SchemaManagerFactory"],
            factory,
        ))
    });
    register_type_provider(registry);
    register_schema_filters(registry);
    register_middlewares(registry);
}

/// `RegexSchemaAssetFilter::__invoke()` and
/// `SchemaAssetsFilterManager::__invoke()` on an asset's name.
#[expect(
    clippy::unnecessary_wraps,
    reason = "the signature of a method of the service's method table"
)]
fn invoke_filter<T: SchemaAssetFilterService>(
    filter: &T,
    args: &[Value],
) -> StdResult<Value, Thrown> {
    let asset_name = args.first().map_or_else(String::new, string);
    Ok(Value::Bool(filter.filter(&asset_name)))
}

/// A schema asset filter service of the bundle.
trait SchemaAssetFilterService: Send + Sync + 'static {
    fn filter(&self, asset_name: &str) -> bool;
}

impl SchemaAssetFilterService for RegexSchemaAssetFilter {
    fn filter(&self, asset_name: &str) -> bool {
        self.invoke(asset_name)
    }
}

impl SchemaAssetFilterService for SchemaAssetsFilterManager {
    fn filter(&self, asset_name: &str) -> bool {
        self.invoke(asset_name)
    }
}

fn register_schema_filters(registry: &mut ClassRegistry) {
    add(registry, RegexSchemaAssetFilter::CLASS, |arguments| {
        let filter_expression = string(&argument(arguments, 0, "filterExpression"));
        Ok(ServiceObject::with_methods(
            RegexSchemaAssetFilter::CLASS,
            &[],
            Arc::new(RegexSchemaAssetFilter::new(&filter_expression)),
            &[("__invoke", invoke_filter::<RegexSchemaAssetFilter>)],
        ))
    });
    add(registry, SchemaAssetsFilterManager::CLASS, |arguments| {
        let filters = array(
            arguments,
            SchemaAssetsFilterManager::CLASS,
            0,
            "schemaAssetFilters",
        )?
        .values()
        .map(|filter| dbal::schema_asset_filter(filter.clone()))
        .collect();
        Ok(ServiceObject::with_methods(
            SchemaAssetsFilterManager::CLASS,
            &[],
            Arc::new(SchemaAssetsFilterManager::new(filters)),
            &[("__invoke", invoke_filter::<SchemaAssetsFilterManager>)],
        ))
    });
}

fn register_middlewares(registry: &mut ClassRegistry) {
    add(registry, LOGGING_MIDDLEWARE, |arguments| {
        let logger = required(
            arguments,
            LOGGING_MIDDLEWARE,
            0,
            "logger",
            "Psr\\Log\\LoggerInterface",
            logger_of,
        )?;
        let middleware = LoggingMiddleware::new(logger);
        Ok(middleware_value(
            LOGGING_MIDDLEWARE,
            MiddlewareService::Other(Arc::new(middleware)),
        ))
    });
    add(registry, DEBUG_MIDDLEWARE, |arguments| {
        let debug_data_holder = required(
            arguments,
            DEBUG_MIDDLEWARE,
            0,
            "debugDataHolder",
            "Symfony\\Bridge\\Doctrine\\Middleware\\Debug\\DebugDataHolder",
            ServiceObject::<BacktraceDebugDataHolder>::of,
        )?;
        let stopwatch = match argument(arguments, 1, "stopwatch") {
            Value::Null => None,
            given => Some(StopwatchObject::of(&given).ok_or_else(|| {
                type_error(
                    DEBUG_MIDDLEWARE,
                    1,
                    "stopwatch",
                    "?Symfony\\Component\\Stopwatch\\Stopwatch",
                    &given,
                )
            })?),
        };
        Ok(middleware_value(
            DEBUG_MIDDLEWARE,
            MiddlewareService::Debug(DebugMiddleware::new(debug_data_holder, stopwatch)),
        ))
    });
    add(registry, IDLE_CONNECTION_MIDDLEWARE, |arguments| {
        let expiries = required(
            arguments,
            IDLE_CONNECTION_MIDDLEWARE,
            0,
            "connectionExpiries",
            "ArrayObject",
            ServiceObject::<ConnectionExpiries>::of,
        )?;
        let ttls = array(arguments, IDLE_CONNECTION_MIDDLEWARE, 1, "ttlByConnection")?
            .iter()
            .map(|(key, ttl)| {
                (
                    string(&key.to_value()),
                    match ttl {
                        Value::Int(ttl) => *ttl,
                        _ => 0,
                    },
                )
            })
            .collect();
        Ok(middleware_value(
            IDLE_CONNECTION_MIDDLEWARE,
            MiddlewareService::Idle(IdleConnectionMiddleware::new(expiries, ttls)),
        ))
    });
    add(registry, DEBUG_DATA_HOLDER, |arguments| {
        let conn_with_backtraces = array(arguments, DEBUG_DATA_HOLDER, 0, "connWithBacktraces")?
            .values()
            .map(string)
            .collect();
        Ok(ServiceObject::with_methods(
            DEBUG_DATA_HOLDER,
            &[RESET_INTERFACE],
            Arc::new(BacktraceDebugDataHolder::new(conn_with_backtraces)),
            &[
                ("reset", |holder: &BacktraceDebugDataHolder, _| {
                    holder.reset();
                    Ok(Value::Null)
                }),
                ("getData", |holder: &BacktraceDebugDataHolder, _| {
                    Ok(Value::Array(holder.get_data()))
                }),
            ],
        ))
    });
    add(registry, ARRAY_OBJECT, |arguments| {
        if !array(arguments, ARRAY_OBJECT, 0, "array")?.is_empty() {
            return Err(not_ported(ARRAY_OBJECT, "an array object with values"));
        }
        let expiries: ConnectionExpiries = Mutex::new(Vec::new());
        Ok(ServiceObject::value(ARRAY_OBJECT, &[], Arc::new(expiries)))
    });
}

fn middleware_value(class: &str, middleware: MiddlewareService) -> Value {
    ServiceObject::with_methods(
        class,
        dbal::MIDDLEWARE_INTERFACES,
        Arc::new(middleware),
        dbal::MIDDLEWARE_METHODS,
    )
}

/// `ConnectionFactory::createConnection()`.
const CONNECTION_FACTORY_METHODS: &[object::Method<ConnectionFactory>] = &[(
    "createConnection",
    |factory, args| {
        let Some(Value::Array(params)) = args.first() else {
            return Err(Thrown::new(
                "TypeError",
                "Doctrine\\Bundle\\DoctrineBundle\\ConnectionFactory::createConnection(): Argument #1 ($params) must be of type array",
                0,
            ));
        };
        let config = match args.get(1) {
            None | Some(Value::Null) => None,
            Some(config) => {
                let config = ServiceObject::<ConfigurationService>::of(config).ok_or_else(|| {
                    Thrown::new(
                        "TypeError",
                        "Doctrine\\Bundle\\DoctrineBundle\\ConnectionFactory::createConnection(): Argument #2 ($config) must be of type ?Doctrine\\DBAL\\Configuration",
                        0,
                    )
                })?;
                let config = config.lock().unwrap_or_else(ignore_poison).clone();
                Some(config)
            }
        };
        let mapping_types = match args.get(2) {
            Some(Value::Array(types)) => types.clone(),
            _ => PhpArray::new(),
        };
        let connection = factory.create_connection(params.clone(), config, &mapping_types)?;
        Ok(connection_object(Arc::new(connection)))
    },
)];

/// The object of a connection.
fn connection_object(connection: Arc<Connection>) -> Value {
    ServiceObject::with_shared_methods(
        dbal::CONNECTION,
        &[
            "Doctrine\\DBAL\\Connection",
            "Doctrine\\DBAL\\Driver\\Connection",
        ],
        connection,
        connection::CONNECTION_METHODS,
        SharedMethods {
            names: query_builder::SHARED_METHODS,
            call: |connection, name, arguments| {
                let this = connection_object(Arc::clone(connection));
                let connection: SharedConnection = Arc::clone(connection) as _;
                query_builder::call_shared(&connection, &this, name, arguments)
            },
        },
    )
}

/// An integer argument, `default` when it is not given.
fn int(arguments: &PhpArray, position: i64, name: &str, default: i64) -> i64 {
    match argument(arguments, position, name) {
        Value::Null => default,
        value => to_int(&value),
    }
}

/// The second level cache's configuration, regions configuration and
/// default cache factory.
fn register_second_level_cache(registry: &mut ClassRegistry) {
    register_cache_regions(registry);
    register_cache_loggers(registry);
    add(registry, CACHE_CONFIGURATION, |_| {
        Ok(ServiceObject::with_methods(
            CACHE_CONFIGURATION,
            &[],
            Arc::new(CacheConfiguration::new()),
            orm::CACHE_CONFIGURATION_METHODS,
        ))
    });
    add(registry, REGIONS_CONFIGURATION, |arguments| {
        let regions = RegionsConfiguration::new(
            int(arguments, 0, "defaultLifetime", 3600),
            int(arguments, 1, "defaultLockLifetime", 60),
        );
        Ok(ServiceObject::with_methods(
            REGIONS_CONFIGURATION,
            &[],
            Arc::new(regions),
            orm::REGIONS_CONFIGURATION_METHODS,
        ))
    });
    add(registry, DEFAULT_CACHE_FACTORY, |arguments| {
        let regions = required(
            arguments,
            DEFAULT_CACHE_FACTORY,
            0,
            "cacheConfig",
            REGIONS_CONFIGURATION,
            ServiceObject::<RegionsConfiguration>::of,
        )?;
        let pool = required(
            arguments,
            DEFAULT_CACHE_FACTORY,
            1,
            "cacheItemPool",
            "Psr\\Cache\\CacheItemPoolInterface",
            orm::cache_pool,
        )?;
        let factory: Arc<dyn CacheFactory> = Arc::new(DefaultCacheFactory::new(regions, pool));
        Ok(ServiceObject::with_methods(
            DEFAULT_CACHE_FACTORY,
            &["Doctrine\\ORM\\Cache\\CacheFactory"],
            factory,
            orm::DEFAULT_CACHE_FACTORY_METHODS,
        ))
    });
}

/// The regions of the second level cache.
fn register_cache_regions(registry: &mut ClassRegistry) {
    add(registry, DEFAULT_REGION, |arguments| {
        let pool = required(
            arguments,
            DEFAULT_REGION,
            1,
            "cacheItemPool",
            "Psr\\Cache\\CacheItemPoolInterface",
            orm::cache_pool,
        )?;
        let region: Arc<dyn Region> = Arc::new(DefaultRegion::new(
            string(&argument(arguments, 0, "name")),
            pool,
            int(arguments, 2, "lifetime", 0),
        ));
        Ok(ServiceObject::value(
            DEFAULT_REGION,
            &["Doctrine\\ORM\\Cache\\Region"],
            region,
        ))
    });
    add(registry, FILE_LOCK_REGION, |arguments| {
        let region = required(
            arguments,
            FILE_LOCK_REGION,
            0,
            "region",
            "Doctrine\\ORM\\Cache\\Region",
            ServiceObject::<dyn Region>::of,
        )?;
        let region: Arc<dyn Region> = Arc::new(
            FileLockRegion::new(
                region,
                string(&argument(arguments, 1, "directory")),
                int(arguments, 2, "lockLifetime", 0),
            )
            .map_err(|e| error(&e))?,
        );
        Ok(ServiceObject::value(
            FILE_LOCK_REGION,
            &[
                "Doctrine\\ORM\\Cache\\ConcurrentRegion",
                "Doctrine\\ORM\\Cache\\Region",
            ],
            region,
        ))
    });
}

/// The loggers of the second level cache.
fn register_cache_loggers(registry: &mut ClassRegistry) {
    add(registry, CACHE_LOGGER_CHAIN, |_| {
        Ok(ServiceObject::with_methods(
            CACHE_LOGGER_CHAIN,
            &["Doctrine\\ORM\\Cache\\Logging\\CacheLogger"],
            Arc::new(CacheLoggerChain::new()),
            orm::CACHE_LOGGER_CHAIN_METHODS,
        ))
    });
    add(registry, STATISTICS_CACHE_LOGGER, |_| {
        let logger: Arc<dyn CacheLogger> = Arc::new(StatisticsCacheLogger::new());
        Ok(ServiceObject::value(
            STATISTICS_CACHE_LOGGER,
            &["Doctrine\\ORM\\Cache\\Logging\\CacheLogger"],
            logger,
        ))
    });
}

/// `ArrayAdapter` and `PhpArrayAdapter`.
fn register_cache_adapters(registry: &mut ClassRegistry) {
    add(registry, ARRAY_ADAPTER, |arguments| {
        let lifetime = match argument(arguments, 0, "defaultLifetime") {
            Value::Int(lifetime) => lifetime,
            _ => 0,
        };
        let pool: Arc<dyn CacheItemPool> = Arc::new(ArrayAdapter::with_default_lifetime(lifetime));
        Ok(ServiceObject::value(
            ARRAY_ADAPTER,
            &[
                "Psr\\Cache\\CacheItemPoolInterface",
                "Symfony\\Contracts\\Cache\\CacheInterface",
            ],
            pool,
        ))
    });
    add(registry, PHP_ARRAY_ADAPTER, |arguments| {
        // The values the ORM caches are Rust objects, which the PHP file
        // cannot hold: the adapter is its fallback pool.
        let pool = required(
            arguments,
            PHP_ARRAY_ADAPTER,
            1,
            "fallbackPool",
            "Symfony\\Component\\Cache\\Adapter\\AdapterInterface",
            orm::cache_pool,
        )?;
        Ok(ServiceObject::value(
            PHP_ARRAY_ADAPTER,
            &[
                "Psr\\Cache\\CacheItemPoolInterface",
                "Symfony\\Contracts\\Cache\\CacheInterface",
            ],
            pool,
        ))
    });
}

#[expect(clippy::too_many_lines, reason = "one constructor per service class")]
fn register_orm(registry: &mut ClassRegistry) {
    register_orm_commands(registry);
    add(registry, ORM_CONFIGURATION, |_| {
        Ok(ServiceObject::with_methods(
            ORM_CONFIGURATION,
            &[],
            Arc::new(OrmConfiguration::new()),
            orm::CONFIGURATION_METHODS,
        ))
    });
    register_cache_adapters(registry);
    register_second_level_cache(registry);
    add(registry, NAMING_STRATEGY, |_| {
        let strategy: Arc<dyn NamingStrategy> = Arc::new(DefaultNamingStrategy::new());
        Ok(ServiceObject::value(
            NAMING_STRATEGY,
            &["Doctrine\\ORM\\Mapping\\NamingStrategy"],
            strategy,
        ))
    });
    add(registry, UNDERSCORE_NAMING_STRATEGY, |arguments| {
        // CASE_LOWER is 0
        let case = match argument(arguments, 0, "case") {
            Value::Null => 0,
            case => to_int(&case),
        };
        let strategy: Arc<dyn NamingStrategy> = Arc::new(UnderscoreNamingStrategy::new(case));
        Ok(ServiceObject::value(
            UNDERSCORE_NAMING_STRATEGY,
            &["Doctrine\\ORM\\Mapping\\NamingStrategy"],
            strategy,
        ))
    });
    add(registry, ANSI_QUOTE_STRATEGY, |_| {
        let strategy: Arc<dyn QuoteStrategy> = Arc::new(AnsiQuoteStrategy::new());
        Ok(ServiceObject::value(
            ANSI_QUOTE_STRATEGY,
            &["Doctrine\\ORM\\Mapping\\QuoteStrategy"],
            strategy,
        ))
    });
    add(registry, QUOTE_STRATEGY, |_| {
        let strategy: Arc<dyn QuoteStrategy> = Arc::new(DefaultQuoteStrategy::new());
        Ok(ServiceObject::value(
            QUOTE_STRATEGY,
            &["Doctrine\\ORM\\Mapping\\QuoteStrategy"],
            strategy,
        ))
    });
    add(registry, TYPED_FIELD_MAPPER, |arguments| {
        let mappings = string_map(&array(
            arguments,
            TYPED_FIELD_MAPPER,
            0,
            "typedFieldMappings",
        )?);
        let mapper: Arc<dyn TypedFieldMapper> = Arc::new(DefaultTypedFieldMapper::new(mappings));
        Ok(ServiceObject::value(
            TYPED_FIELD_MAPPER,
            &[TYPED_FIELD_MAPPER_INTERFACE],
            mapper,
        ))
    });
    // the mapper of the application, then the one of the date point types
    add(registry, CHAIN_TYPED_FIELD_MAPPER, |arguments| {
        let mappers = (0..)
            .zip(arguments.values())
            .map(|(position, mapper)| {
                ServiceObject::<dyn TypedFieldMapper>::of(mapper).ok_or_else(|| {
                    type_error(
                        CHAIN_TYPED_FIELD_MAPPER,
                        position,
                        "typedFieldMappers",
                        TYPED_FIELD_MAPPER_INTERFACE,
                        mapper,
                    )
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let mapper: Arc<dyn TypedFieldMapper> = Arc::new(ChainTypedFieldMapper::new(mappers));
        Ok(ServiceObject::value(
            CHAIN_TYPED_FIELD_MAPPER,
            &[TYPED_FIELD_MAPPER_INTERFACE],
            mapper,
        ))
    });
    add(registry, ENTITY_LISTENER_RESOLVER, |arguments| {
        let container = required(
            arguments,
            ENTITY_LISTENER_RESOLVER,
            0,
            "container",
            "Psr\\Container\\ContainerInterface",
            psr_container_of,
        )?;
        Ok(ServiceObject::with_methods(
            ENTITY_LISTENER_RESOLVER,
            &[
                "Doctrine\\Bundle\\DoctrineBundle\\Mapping\\EntityListenerServiceResolver",
                "Doctrine\\ORM\\Mapping\\EntityListenerResolver",
            ],
            Arc::new(ContainerEntityListenerResolver::new(container)),
            ENTITY_LISTENER_RESOLVER_METHODS,
        ))
    });
    add(registry, REPOSITORY_FACTORY, |arguments| {
        let container = required(
            arguments,
            REPOSITORY_FACTORY,
            0,
            "container",
            "Psr\\Container\\ContainerInterface",
            psr_container_of,
        )?;
        let factory: Arc<dyn RepositoryFactory> =
            Arc::new(ContainerRepositoryFactory::new(container));
        Ok(ServiceObject::value(
            REPOSITORY_FACTORY,
            &["Doctrine\\ORM\\Repository\\RepositoryFactory"],
            factory,
        ))
    });
    add(registry, MANAGER_CONFIGURATOR, |arguments| {
        let enabled_filters = array(arguments, MANAGER_CONFIGURATOR, 0, "enabledFilters")?
            .values()
            .map(string)
            .collect();
        let filters_parameters = array(arguments, MANAGER_CONFIGURATOR, 1, "filtersParameters")?
            .iter()
            .map(|(name, parameters)| {
                let parameters = match parameters {
                    Value::Array(parameters) => parameters.clone(),
                    _ => PhpArray::new(),
                };
                (string(&name.to_value()), parameters)
            })
            .collect();
        Ok(ServiceObject::with_methods(
            MANAGER_CONFIGURATOR,
            &[],
            Arc::new(ManagerConfigurator::new(
                enabled_filters,
                filters_parameters,
            )),
            orm::MANAGER_CONFIGURATOR_METHODS,
        ))
    });
    register_drivers(registry);
    add(registry, ENTITY_MANAGER, |arguments| {
        let (connection, config, event_manager) = entity_manager_arguments(arguments)?;
        orm::entity_manager(connection, &config, event_manager).map_err(|e| error(&e))
    });
    // `newLazyGhost()`: the `doctrine.orm.*_entity_manager` services are lazy.
    let metadata = registry
        .class(ENTITY_MANAGER)
        .map_or_else(|| ClassMetadata::class(ENTITY_MANAGER), |c| (*c).clone())
        .with_lazy_ghost(|arguments, initializer| {
            let (connection, config, event_manager) = entity_manager_arguments(arguments)?;
            orm::entity_manager_ghost(connection, &config, event_manager, initializer)
                .map_err(|e| error(&e))
        });
    registry.add_class(metadata);
}

/// `$conn`, `$config` and `$eventManager` of `new EntityManager()`.
type EntityManagerArguments = (
    Arc<dbal::ConnectionService>,
    Arc<OrmConfiguration>,
    Option<Arc<dyn EventManagerInterface>>,
);

/// The arguments of `new EntityManager($conn, $config, $eventManager)`.
fn entity_manager_arguments(arguments: &PhpArray) -> Result<EntityManagerArguments> {
    let connection = required(
        arguments,
        ENTITY_MANAGER,
        0,
        "conn",
        "Doctrine\\DBAL\\Connection",
        ServiceObject::<dbal::ConnectionService>::of,
    )?;
    let config = required(
        arguments,
        ENTITY_MANAGER,
        1,
        "config",
        "Doctrine\\ORM\\Configuration",
        ServiceObject::<OrmConfiguration>::of,
    )?;
    let event_manager = argument(arguments, 2, "eventManager");
    let event_manager = if event_manager.is_null() {
        None
    } else {
        Some(EventManagerObject::of(&event_manager).ok_or_else(|| {
            type_error(
                ENTITY_MANAGER,
                2,
                "eventManager",
                "?Doctrine\\Common\\EventManager",
                &event_manager,
            )
        })?)
    };
    Ok((connection, config, event_manager))
}

/// The drivers of `DoctrineOrmMappingsPass`'s factories.
fn register_file_drivers(registry: &mut ClassRegistry) {
    const LOCATOR: &str = "Doctrine\\Persistence\\Mapping\\Driver\\FileLocator|array|string";
    const PATHS: &str = "Doctrine\\Persistence\\Mapping\\Driver\\ClassLocator|array|string";

    add(registry, orm::SYMFONY_FILE_LOCATOR, |arguments| {
        let prefixes = array(arguments, orm::SYMFONY_FILE_LOCATOR, 0, "prefixes")?;
        let extension = argument(arguments, 1, "fileExtension");
        let separator = match argument(arguments, 2, "nsSeparator") {
            Value::Null => ".".to_owned(),
            separator => string(&separator),
        };
        orm::symfony_file_locator(&prefixes, Some(&string(&extension)), &separator)
            .map_err(|e| error(&e))
    });
    add(registry, orm::XML_DRIVER, |arguments| {
        let locator = argument(arguments, 0, "locator");
        let locator = orm::file_driver_locator(&locator)
            .ok_or_else(|| type_error(orm::XML_DRIVER, 0, "locator", LOCATOR, &locator))?;
        let extension = match argument(arguments, 1, "fileExtension") {
            Value::Null => DEFAULT_FILE_EXTENSION.to_owned(),
            extension => string(&extension),
        };
        let validate = match argument(arguments, 2, "isXsdValidationEnabled") {
            Value::Null => true,
            validate => validate.is_truthy(),
        };
        Ok(orm::xml_driver(locator, &extension, validate))
    });
    add(registry, PHPDriver::CLASS, |arguments| {
        let locator = argument(arguments, 0, "locator");
        orm::file_driver_locator(&locator)
            .map(orm::php_driver)
            .ok_or_else(|| type_error(PHPDriver::CLASS, 0, "locator", LOCATOR, &locator))
    });
    add(registry, StaticPHPDriver::CLASS, |arguments| {
        let paths = argument(arguments, 0, "paths");
        orm::static_php_driver_paths(&paths)
            .map(orm::static_php_driver)
            .ok_or_else(|| type_error(StaticPHPDriver::CLASS, 0, "paths", PATHS, &paths))
    });
}

fn register_drivers(registry: &mut ClassRegistry) {
    add(registry, orm::ATTRIBUTE_DRIVER, |arguments| {
        // `array|ClassLocator $paths`
        if let Some(locator) = orm::ClassLocatorObject::of(&argument(arguments, 0, "paths")) {
            return orm::attribute_driver_of_locator(locator).map_err(|e| error(&e));
        }
        let paths = array(arguments, orm::ATTRIBUTE_DRIVER, 0, "paths")?;
        orm::attribute_driver(&paths).map_err(|e| error(&e))
    });
    add(registry, orm::CLASS_NAMES, |arguments| {
        let class_names = array(arguments, orm::CLASS_NAMES, 0, "classNames")?;
        Ok(orm::class_names(&class_names))
    });
    add(registry, orm::SIMPLIFIED_XML_DRIVER, |arguments| {
        let prefixes = array(arguments, orm::SIMPLIFIED_XML_DRIVER, 0, "prefixes")?;
        let extension = match argument(arguments, 1, "fileExtension") {
            Value::Null => ".orm.xml".to_owned(),
            extension => string(&extension),
        };
        let validate = match argument(arguments, 2, "isXsdValidationEnabled") {
            Value::Null => true,
            validate => validate.is_truthy(),
        };
        orm::simplified_xml_driver(&prefixes, &extension, validate).map_err(|e| error(&e))
    });
    register_file_drivers(registry);
    add(registry, orm::MAPPING_DRIVER_CHAIN, |_| {
        Ok(orm::mapping_driver_chain())
    });
    add(registry, orm::BUNDLE_MAPPING_DRIVER, |arguments| {
        let driver = required(
            arguments,
            orm::BUNDLE_MAPPING_DRIVER,
            0,
            "driver",
            "Doctrine\\Persistence\\Mapping\\Driver\\MappingDriver",
            DriverObject::of,
        )?;
        let locator = required(
            arguments,
            orm::BUNDLE_MAPPING_DRIVER,
            1,
            "idGeneratorLocator",
            "Psr\\Container\\ContainerInterface",
            arc_of::<ServiceLocator>,
        )?;
        Ok(orm::bundle_mapping_driver(driver, locator))
    });
}

/// A function that gets a service of `ContainerAwareEventManager`'s
/// container.
type GetService = Arc<dyn Fn(&str) -> StdResult<Value, ListenerError> + Send + Sync>;

/// `ContainerAwareEventManager`'s `ContainerInterface $container`: a
/// service locator, or the `service_container` itself.
fn listener_container(container: &Value, class: &str) -> Result<GetService> {
    if let Some(locator) = arc_of::<ServiceLocator>(container) {
        return Ok(Arc::new(move |id: &str| {
            locator
                .get(id)
                .map_err(|e| Box::new(Thrown::new(e.class(), e.message(), 0)) as ListenerError)
        }));
    }
    if let Some(container) = container_handle_of(container) {
        return Ok(Arc::new(move |id: &str| {
            container
                .get(id, InvalidBehavior::Exception)
                .map(Option::unwrap_or_default)
                .map_err(|e| Box::new(Thrown::new(e.class(), e.message(), 0)) as ListenerError)
        }));
    }
    Err(type_error(
        class,
        0,
        "container",
        "Psr\\Container\\ContainerInterface",
        container,
    ))
}

/// `doctrine.orm.listeners.resolve_target_entity`: the ORM's
/// `ResolveTargetEntityListener`, which `addResolveTargetEntity()` fills.
fn register_resolve_target_entity_listener(registry: &mut ClassRegistry) {
    add(registry, orm::RESOLVE_TARGET_ENTITY_LISTENER, |_| {
        Ok(ListenerObject::with_methods(
            orm::RESOLVE_TARGET_ENTITY_LISTENER,
            &["Doctrine\\Common\\EventSubscriber"],
            Arc::new(orm::ResolveTargetEntities(
                ResolveTargetEntityListener::new(),
            )),
            &[("addResolveTargetEntity", |listener, arguments| {
                (listener as &dyn Any)
                    .downcast_ref::<orm::ResolveTargetEntities>()
                    .map_or(Ok(Value::Null), |listener| {
                        listener.add_resolve_target_entity(arguments)
                    })
            })],
        ))
    });
}

fn register_listeners(registry: &mut ClassRegistry) {
    add(registry, ContainerAwareEventManager::CLASS, |arguments| {
        let class = ContainerAwareEventManager::CLASS;
        let locator = listener_container(&argument(arguments, 0, "container"), class)?;
        let mut listeners = Vec::new();
        for entry in array(arguments, class, 1, "listeners")?.values() {
            let Value::Array(entry) = entry else {
                listeners.push(InitialListener::Other(entry.debug_type()));
                continue;
            };
            let mut values = entry.values();
            match (values.next(), values.next()) {
                (Some(Value::Array(names)), Some(Value::String(id))) => {
                    let names: Vec<String> = names.values().map(string).collect();
                    listeners.push(InitialListener::Listener(
                        names,
                        ListenerRef::Service(id.to_string_lossy().into_owned()),
                    ));
                }
                _ => listeners.push(InitialListener::Other("array".to_owned())),
            }
        }
        let locate = move |id: &str| -> StdResult<Arc<dyn EventListener>, ListenerError> {
            let (locator, service) = (Arc::clone(&locator), id.to_owned());
            let (listener, value) = listener_of_service(move || locator(&service))?;
            listener.ok_or_else(|| {
                Box::new(Thrown::new(
                    "TypeError",
                    format!(
                        "The listener \"{id}\" is a {}, not an event listener",
                        value.debug_type()
                    ),
                    0,
                )) as ListenerError
            })
        };
        let locate: ListenerLocator = Arc::new(locate);
        Ok(EventManagerObject::value(
            class,
            Arc::new(ContainerAwareEventManager::new(locate, listeners)),
        ))
    });
    add(registry, ATTACH_ENTITY_LISTENERS, |_| {
        Ok(ListenerObject::with_methods(
            ATTACH_ENTITY_LISTENERS,
            &[],
            Arc::new(AttachEntityListeners {
                listener: Arc::new(AttachEntityListenersListener::new()),
                classes: current_class_registry(),
            }),
            &[("addEntityListener", |listener, arguments| {
                (listener as &dyn Any)
                    .downcast_ref::<AttachEntityListeners>()
                    .map_or(Ok(Value::Null), |listener| {
                        listener.add_entity_listener(arguments)
                    })
            })],
        ))
    });
    register_resolve_target_entity_listener(registry);
    schema_listeners::register_classes(registry);
    add(registry, dbal::IDLE_CONNECTION_LISTENER, |arguments| {
        let class = dbal::IDLE_CONNECTION_LISTENER;
        let expiries = required(
            arguments,
            class,
            0,
            "connectionExpiries",
            "ArrayObject",
            ServiceObject::<ConnectionExpiries>::of,
        )?;
        let container = required(
            arguments,
            class,
            1,
            "container",
            "Symfony\\Component\\DependencyInjection\\ContainerInterface",
            container_handle_of,
        )?;
        let listener: Arc<dyn EventSubscriber> =
            Arc::new(IdleConnectionListener::new(expiries, container));
        Ok(CallableObject::subscriber(listener)
            .with_interfaces(&[EVENT_SUBSCRIBER_INTERFACE])
            .into_value())
    });
}

/// The run-time classes: a registry with the constructors of
/// [`register_classes`].
#[must_use]
pub fn run_time_classes() -> ClassRegistry {
    let mut registry = ClassRegistry::new();
    register_classes(&mut registry);
    registry
}

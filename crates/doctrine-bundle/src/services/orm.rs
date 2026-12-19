//! The ORM services of an entity manager.
//!
//! `DoctrineBundle`'s configuration defines them: the ORM `Configuration` with the setters
//! the container calls, the mapping drivers (attribute, simplified XML,
//! the chain and the bundle's `MappingDriver`), the caches, the
//! strategies, the bundle's `ManagerConfigurator`, the event
//! manager and the entity manager.
//!
//! Rust differences:
//! - The ORM's entity manager takes doctrine/event-manager's
//!   `EventManager`, not the bridge's `ContainerAwareEventManager`: it
//!   gets each listener service as a listener of its own, which makes
//!   the service when the event is first dispatched (or its class is
//!   asked for), as in PHP. Each entity manager has its own list, so a
//!   listener added to or removed from one is not for the others of the
//!   same connection, nor for the event manager service.
//!   `getAllListeners()` gives the object that removes a listener; the
//!   service itself does not.
//! - The schema listeners of the cache, lock and remember-me stores do
//!   nothing: they only add tables for stores of those kinds, which are
//!   not ported.
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project;
//! distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle src/Mapping/MappingDriver.php
//! Upstream: doctrine/doctrine-bundle src/ManagerConfigurator.php

#![expect(
    clippy::disallowed_types,
    reason = "services are shared by the container and the services that get them (Arc), as PHP shares objects"
)]

use std::any::Any;
use std::ptr;
use std::sync::{Arc, Mutex, OnceLock, Weak};

use php_value::{PhpArray, PhpObject, Thrown, Value};
use php2rust_doctrine_event_manager::{
    EventArgs, EventListener, EventListenerRegistry, EventManager, ListenerError,
};
use php2rust_doctrine_orm::cache::pool::{ArrayAdapter, CacheItemPool};
use php2rust_doctrine_orm::cache::{CacheConfiguration, CacheFactory, RegionsConfiguration};
use php2rust_doctrine_orm::configuration::Configuration;
use php2rust_doctrine_orm::entity_manager::EntityManager;
use php2rust_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rust_doctrine_orm::event::{LoadClassMetadataEventArgs, OnClassMetadataNotFoundEventArgs};
use php2rust_doctrine_orm::mapping::ClassMetadata as OrmClassMetadata;
use php2rust_doctrine_orm::mapping::class_metadata::{GENERATOR_TYPE_CUSTOM, GENERATOR_TYPE_NONE};
use php2rust_doctrine_orm::mapping::driver::attribute_driver::Paths;
use php2rust_doctrine_orm::mapping::driver::{AttributeDriver, XmlDriver};
use php2rust_doctrine_orm::mapping::entity_listener_resolver::EntityListenerResolver;
use php2rust_doctrine_orm::mapping::naming_strategy::NamingStrategy;
use php2rust_doctrine_orm::mapping::quote_strategy::QuoteStrategy;
use php2rust_doctrine_orm::mapping::typed_field_mapper::TypedFieldMapper;
use php2rust_doctrine_orm::query::SqlFilter;
use php2rust_doctrine_orm::repository::RepositoryFactory;
use php2rust_doctrine_orm::tools::ResolveTargetEntityListener;
use php2rust_doctrine_orm::tools::attach_entity_listeners_listener::AttachEntityListenersListener;
use php2rust_doctrine_persistence::mapping::ClassMetadata;
use php2rust_doctrine_persistence::mapping::driver::{
    ClassLocator, ClassNames, FileDriver, FileDriverLocator, FileLocator, MappingDriver,
    MappingDriverChain, PHPDriver, StaticPHPDriver, StaticPHPDriverPaths, SymfonyFileLocator,
};
use symfony_dependency_injection::class_metadata::{ClassRegistry, GhostInitializer};
use symfony_dependency_injection::exception::to_thrown;
use symfony_dependency_injection::service_locator::ServiceLocator;
use symfony_dependency_injection::service_object;
use symfony_doctrine_bridge::container_aware_event_manager::{
    ContainerAwareEventManager, InitialListener, ListenerLocator, ListenerRef,
};
use symfony_doctrine_bridge::form::values::ObjectManagerObject;

use super::classes::declare_class;
use super::object::{Method, ServiceObject};
use crate::mapping::{
    ClassMetadataFactory as BundleClassMetadataFactory, ContainerEntityListenerResolver,
};

/// A `TypeError` for an argument of a method.
fn type_error(method: &str, position: usize, name: &str, type_name: &str, given: &Value) -> Thrown {
    Thrown::new(
        "TypeError",
        format!(
            "{method}(): Argument #{position} (${name}) must be of type {type_name}, {} given",
            given.debug_type()
        ),
        0,
    )
}

/// The argument at `position` (from 0), `null` when it is not given.
fn arg(arguments: &[Value], position: usize) -> Value {
    arguments.get(position).cloned().unwrap_or_default()
}

/// An object argument that `of` reads.
fn object<T: ?Sized>(
    arguments: &[Value],
    method: &str,
    position: usize,
    name: &str,
    type_name: &str,
    of: impl Fn(&Value) -> Option<Arc<T>>,
) -> Result<Arc<T>, Thrown> {
    let value = arg(arguments, position);
    of(&value).ok_or_else(|| type_error(method, position + 1, name, type_name, &value))
}

/// An array argument.
fn array(
    arguments: &[Value],
    method: &str,
    position: usize,
    name: &str,
) -> Result<PhpArray, Thrown> {
    match arg(arguments, position) {
        Value::Array(array) => Ok(array),
        other => Err(type_error(method, position + 1, name, "array", &other)),
    }
}

/// The string of a value (`(string)`), lossy.
fn string(value: &Value) -> String {
    value
        .to_php_string()
        .map_or_default(|s| s.to_string_lossy().into_owned())
}

/// A string argument.
fn string_arg(
    arguments: &[Value],
    method: &str,
    position: usize,
    name: &str,
) -> Result<String, Thrown> {
    match arg(arguments, position) {
        value @ Value::String(_) => Ok(string(&value)),
        other => Err(type_error(method, position + 1, name, "string", &other)),
    }
}

/// The string pairs of an array (key => value).
fn string_map(array: &PhpArray) -> Vec<(String, String)> {
    array
        .iter()
        .map(|(key, value)| (string(&key.to_value()), string(value)))
        .collect()
}

/// A mapping driver service.
pub type DriverObject = ServiceObject<dyn MappingDriver>;

/// The interfaces of a mapping driver.
pub const DRIVER_INTERFACES: &[&str] = &["Doctrine\\Persistence\\Mapping\\Driver\\MappingDriver"];

/// `Doctrine\ORM\Mapping\Driver\AttributeDriver`.
pub const ATTRIBUTE_DRIVER: &str = "Doctrine\\ORM\\Mapping\\Driver\\AttributeDriver";
/// `Doctrine\ORM\Mapping\Driver\SimplifiedXmlDriver`.
pub const SIMPLIFIED_XML_DRIVER: &str = "Doctrine\\ORM\\Mapping\\Driver\\SimplifiedXmlDriver";
/// `Doctrine\Persistence\Mapping\Driver\MappingDriverChain`.
pub const MAPPING_DRIVER_CHAIN: &str = "Doctrine\\Persistence\\Mapping\\Driver\\MappingDriverChain";
/// `Doctrine\Bundle\DoctrineBundle\Mapping\MappingDriver`.
pub const BUNDLE_MAPPING_DRIVER: &str = "Doctrine\\Bundle\\DoctrineBundle\\Mapping\\MappingDriver";

/// `Doctrine\Persistence\Mapping\Driver\ClassNames`.
pub const CLASS_NAMES: &str = "Doctrine\\Persistence\\Mapping\\Driver\\ClassNames";

/// A class locator object.
pub type ClassLocatorObject = ServiceObject<dyn ClassLocator>;

/// `new ClassNames($classNames)`.
#[must_use]
pub fn class_names(class_names: &PhpArray) -> Value {
    let locator: Arc<dyn ClassLocator> =
        Arc::new(ClassNames::new(class_names.values().map(string)));
    ClassLocatorObject::value(
        CLASS_NAMES,
        &["Doctrine\\Persistence\\Mapping\\Driver\\ClassLocator"],
        locator,
    )
}

/// `new AttributeDriver($classLocator)`.
pub fn attribute_driver_of_locator(locator: Arc<dyn ClassLocator>) -> Result<Value, Thrown> {
    let driver = AttributeDriver::new(Paths::Locator(locator), true)?;
    let driver: Arc<dyn MappingDriver> = Arc::new(driver);
    Ok(DriverObject::value(
        ATTRIBUTE_DRIVER,
        DRIVER_INTERFACES,
        driver,
    ))
}

/// `new AttributeDriver($paths)`.
pub fn attribute_driver(paths: &PhpArray) -> Result<Value, Thrown> {
    let paths: Vec<String> = paths.values().map(string).collect();
    let driver = AttributeDriver::new(paths, true)?;
    let driver: Arc<dyn MappingDriver> = Arc::new(driver);
    Ok(DriverObject::value(
        ATTRIBUTE_DRIVER,
        DRIVER_INTERFACES,
        driver,
    ))
}

/// `new SimplifiedXmlDriver($prefixes, $fileExtension,
/// $isXsdValidationEnabled)`.
pub fn simplified_xml_driver(
    prefixes: &PhpArray,
    file_extension: &str,
    is_xsd_validation_enabled: bool,
) -> Result<Value, Thrown> {
    let driver = XmlDriver::simplified(
        &string_map(prefixes),
        file_extension,
        is_xsd_validation_enabled,
    )?;
    let driver: Arc<dyn MappingDriver> = Arc::new(driver);
    Ok(DriverObject::with_methods(
        SIMPLIFIED_XML_DRIVER,
        DRIVER_INTERFACES,
        driver,
        XML_DRIVER_METHODS,
    ))
}

/// `Doctrine\ORM\Mapping\Driver\XmlDriver`.
pub const XML_DRIVER: &str = "Doctrine\\ORM\\Mapping\\Driver\\XmlDriver";
/// `Doctrine\Persistence\Mapping\Driver\SymfonyFileLocator`.
pub const SYMFONY_FILE_LOCATOR: &str =
    "Doctrine\\Persistence\\Mapping\\Driver\\SymfonyFileLocator";

/// A file locator object.
pub type FileLocatorObject = ServiceObject<dyn FileLocator>;

/// `new SymfonyFileLocator($prefixes, $fileExtension, $nsSeparator)`.
pub fn symfony_file_locator(
    prefixes: &PhpArray,
    file_extension: Option<&str>,
    ns_separator: &str,
) -> Result<Value, Thrown> {
    let locator = SymfonyFileLocator::new(string_map(prefixes), file_extension, ns_separator)?;
    let locator: Arc<dyn FileLocator> = Arc::new(locator);
    Ok(FileLocatorObject::value(
        SYMFONY_FILE_LOCATOR,
        &["Doctrine\\Persistence\\Mapping\\Driver\\FileLocator"],
        locator,
    ))
}

/// `(array) $paths`, as strings.
fn paths(value: &Value) -> Option<Vec<String>> {
    match value {
        Value::Array(paths) => Some(paths.values().map(string).collect()),
        Value::String(_) => Some(vec![string(value)]),
        _ => None,
    }
}

/// A `string|array|FileLocator $locator`; `None` for another type.
#[must_use]
pub fn file_driver_locator(value: &Value) -> Option<FileDriverLocator> {
    FileLocatorObject::of(value)
        .map(FileDriverLocator::Locator)
        .or_else(|| paths(value).map(FileDriverLocator::Paths))
}

/// An `array|string|ClassLocator $paths`; `None` for another type.
#[must_use]
pub fn static_php_driver_paths(value: &Value) -> Option<StaticPHPDriverPaths> {
    ClassLocatorObject::of(value)
        .map(StaticPHPDriverPaths::Locator)
        .or_else(|| paths(value).map(StaticPHPDriverPaths::Paths))
}

/// `new XmlDriver($locator, $fileExtension, $isXsdValidationEnabled)`.
#[must_use]
pub fn xml_driver(
    locator: FileDriverLocator,
    file_extension: &str,
    is_xsd_validation_enabled: bool,
) -> Value {
    let driver: Arc<dyn MappingDriver> = Arc::new(XmlDriver::create(
        locator,
        file_extension,
        is_xsd_validation_enabled,
    ));
    DriverObject::with_methods(XML_DRIVER, DRIVER_INTERFACES, driver, XML_DRIVER_METHODS)
}

/// `new PHPDriver($locator)`.
#[must_use]
pub fn php_driver(locator: FileDriverLocator) -> Value {
    let driver: Arc<dyn MappingDriver> = Arc::new(PHPDriver::new(locator));
    DriverObject::with_methods(
        PHPDriver::CLASS,
        DRIVER_INTERFACES,
        driver,
        PHP_DRIVER_METHODS,
    )
}

/// `new StaticPHPDriver($paths)`.
#[must_use]
pub fn static_php_driver(paths: StaticPHPDriverPaths) -> Value {
    let driver: Arc<dyn MappingDriver> = Arc::new(StaticPHPDriver::new(paths));
    DriverObject::value(StaticPHPDriver::CLASS, DRIVER_INTERFACES, driver)
}

const PHP_DRIVER_METHODS: &[Method<dyn MappingDriver>] =
    &[("setGlobalBasename", |driver, args| {
        let file = string_arg(
            args,
            "Doctrine\\Persistence\\Mapping\\Driver\\FileDriver::setGlobalBasename",
            0,
            "file",
        )?;
        if let Some(driver) = driver.downcast_ref::<PHPDriver>() {
            driver.set_global_basename(&file);
        }
        Ok(Value::Null)
    })];

const XML_DRIVER_METHODS: &[Method<dyn MappingDriver>] =
    &[("setGlobalBasename", |driver, args| {
        let file = string_arg(
            args,
            "Doctrine\\Persistence\\Mapping\\Driver\\FileDriver::setGlobalBasename",
            0,
            "file",
        )?;
        if let Some(driver) = driver.downcast_ref::<FileDriver<XmlDriver>>() {
            driver.set_global_basename(&file);
        }
        Ok(Value::Null)
    })];

/// `new MappingDriverChain()`.
#[must_use]
pub fn mapping_driver_chain() -> Value {
    let chain: Arc<dyn MappingDriver> = Arc::new(MappingDriverChain::new());
    DriverObject::with_methods(
        MAPPING_DRIVER_CHAIN,
        DRIVER_INTERFACES,
        chain,
        CHAIN_METHODS,
    )
}

const CHAIN_METHODS: &[Method<dyn MappingDriver>] = &[
    ("addDriver", |chain, args| {
        const METHOD: &str =
            "Doctrine\\Persistence\\Mapping\\Driver\\MappingDriverChain::addDriver";
        let driver = object(
            args,
            METHOD,
            0,
            "nestedDriver",
            "Doctrine\\Persistence\\Mapping\\Driver\\MappingDriver",
            DriverObject::of,
        )?;
        let namespace = string_arg(args, METHOD, 1, "namespace")?;
        if let Some(chain) = chain.downcast_ref::<MappingDriverChain>() {
            chain.add_driver(driver, &namespace);
        }
        Ok(Value::Null)
    }),
    ("setDefaultDriver", |chain, args| {
        const METHOD: &str =
            "Doctrine\\Persistence\\Mapping\\Driver\\MappingDriverChain::setDefaultDriver";
        let driver = object(
            args,
            METHOD,
            0,
            "driver",
            "Doctrine\\Persistence\\Mapping\\Driver\\MappingDriver",
            DriverObject::of,
        )?;
        if let Some(chain) = chain.downcast_ref::<MappingDriverChain>() {
            chain.set_default_driver(driver);
        }
        Ok(Value::Null)
    }),
];

/// `Doctrine\Bundle\DoctrineBundle\Mapping\MappingDriver`: the driver,
/// which gives a custom id generator class the service of that id.
pub struct BundleMappingDriver {
    driver: Arc<dyn MappingDriver>,
    id_generator_locator: Arc<ServiceLocator>,
}

impl BundleMappingDriver {
    /// `new MappingDriver($driver, $idGeneratorLocator)`.
    #[must_use]
    pub fn new(driver: Arc<dyn MappingDriver>, id_generator_locator: Arc<ServiceLocator>) -> Self {
        Self {
            driver,
            id_generator_locator,
        }
    }

    /// `getDriver()`: the inner driver.
    #[must_use]
    pub fn get_driver(&self) -> &Arc<dyn MappingDriver> {
        &self.driver
    }
}

impl MappingDriver for BundleMappingDriver {
    fn load_metadata_for_class(
        &self,
        class_name: &str,
        metadata: &dyn ClassMetadata,
    ) -> Result<(), Thrown> {
        self.driver.load_metadata_for_class(class_name, metadata)?;

        let Some(metadata) = metadata.downcast_ref::<OrmClassMetadata>() else {
            return Ok(());
        };
        let class = {
            let info = metadata.read();
            if info.generator_type != GENERATOR_TYPE_CUSTOM {
                return Ok(());
            }
            info.custom_generator_definition
                .as_ref()
                .and_then(|d| d.get(&php_value::Key::from("class")))
                .map(string)
        };
        let Some(class) = class else {
            return Ok(());
        };
        if !self.id_generator_locator.has(&class) {
            return Ok(());
        }

        let id_generator = self
            .id_generator_locator
            .get(&class)
            .map_err(|e| Thrown::new(e.class(), e.message(), e.code()))?;
        let mut definition = PhpArray::new();
        definition.insert("instance", id_generator);
        if let Some(custom) = &metadata.read().custom_generator_definition {
            for (key, value) in custom.iter() {
                if definition.get(key).is_none() {
                    definition.insert(key.clone(), value.clone());
                }
            }
        }
        let mut info = metadata.write();
        info.set_custom_generator_definition(definition);
        info.set_id_generator_type(GENERATOR_TYPE_NONE);
        drop(info);
        Ok(())
    }

    fn get_all_class_names(&self) -> Result<Vec<String>, Thrown> {
        self.driver.get_all_class_names()
    }

    fn is_transient(&self, class_name: &str) -> Result<bool, Thrown> {
        self.driver.is_transient(class_name)
    }
}

/// The bundle's mapping driver service.
#[must_use]
pub fn bundle_mapping_driver(
    driver: Arc<dyn MappingDriver>,
    locator: Arc<ServiceLocator>,
) -> Value {
    let driver: Arc<dyn MappingDriver> = Arc::new(BundleMappingDriver::new(driver, locator));
    DriverObject::value(BUNDLE_MAPPING_DRIVER, DRIVER_INTERFACES, driver)
}

/// `Doctrine\Bundle\DoctrineBundle\ManagerConfigurator`: enables the
/// configured filters of an entity manager, with their default
/// parameters.
#[derive(Debug, Default)]
pub struct ManagerConfigurator {
    enabled_filters: Vec<String>,
    filters_parameters: Vec<(String, PhpArray)>,
}

impl ManagerConfigurator {
    /// `new ManagerConfigurator($enabledFilters, $filtersParameters)`.
    #[must_use]
    pub const fn new(
        enabled_filters: Vec<String>,
        filters_parameters: Vec<(String, PhpArray)>,
    ) -> Self {
        Self {
            enabled_filters,
            filters_parameters,
        }
    }

    /// `configure($entityManager)`.
    pub fn configure(&self, entity_manager: &dyn EntityManagerInterface) -> Result<(), Thrown> {
        self.enable_filters(entity_manager)
    }

    /// `enableFilters($entityManager)`: enables filters for a given entity
    /// manager.
    fn enable_filters(&self, entity_manager: &dyn EntityManagerInterface) -> Result<(), Thrown> {
        if self.enabled_filters.is_empty() {
            return Ok(());
        }

        let filter_collection = entity_manager.get_filters();
        for filter in &self.enabled_filters {
            let enabled = filter_collection.enable(filter)?;
            self.set_filter_parameters(filter, &enabled)?;
        }
        Ok(())
    }

    /// `setFilterParameters($name, $filter)`: sets default parameters for a
    /// given filter.
    fn set_filter_parameters(&self, name: &str, filter: &SqlFilter) -> Result<(), Thrown> {
        let Some((_, parameters)) = self
            .filters_parameters
            .iter()
            .find(|(filter, parameters)| filter == name && !parameters.is_empty())
        else {
            return Ok(());
        };

        for (param_name, param_value) in parameters.iter() {
            let param_name = param_name.to_value();
            filter.set_parameter(&string(&param_name), param_value.clone(), None)?;
        }
        Ok(())
    }
}

/// `ManagerConfigurator::configure($entityManager)`.
pub const MANAGER_CONFIGURATOR_METHODS: &[Method<ManagerConfigurator>] = &[(
    "configure",
    |configurator, args| {
        let entity_manager = arg(args, 0);
        let entity_manager = ObjectManagerObject::entity_manager_of(&entity_manager).ok_or_else(|| {
            Thrown::new(
                "TypeError",
                format!(
                    "Doctrine\\Bundle\\DoctrineBundle\\ManagerConfigurator::configure(): Argument #1 ($entityManager) must be of type Doctrine\\ORM\\EntityManagerInterface, {} given",
                    entity_manager.debug_type()
                ),
                0,
            )
        })?;
        configurator.configure(entity_manager.as_ref())?;
        Ok(Value::Null)
    },
)];

/// The second level cache configuration's setters the container calls.
pub const CACHE_CONFIGURATION_METHODS: &[Method<CacheConfiguration>] = &[
    ("setCacheFactory", |config, args| {
        let factory = object(
            args,
            "Doctrine\\ORM\\Cache\\CacheConfiguration::setCacheFactory",
            0,
            "factory",
            "Doctrine\\ORM\\Cache\\CacheFactory",
            ServiceObject::<dyn CacheFactory>::of,
        )?;
        config.set_cache_factory(factory);
        Ok(Value::Null)
    }),
    ("setRegionsConfiguration", |config, args| {
        let regions = object(
            args,
            "Doctrine\\ORM\\Cache\\CacheConfiguration::setRegionsConfiguration",
            0,
            "regionsConfig",
            "Doctrine\\ORM\\Cache\\RegionsConfiguration",
            ServiceObject::<RegionsConfiguration>::of,
        )?;
        config.set_regions_configuration(regions);
        Ok(Value::Null)
    }),
];

/// The ORM configuration setters the container calls.
pub const CONFIGURATION_METHODS: &[Method<Configuration>] = &[
    ("setEntityNamespaces", |config, args| {
        let namespaces = array(
            args,
            "Doctrine\\ORM\\Configuration::setEntityNamespaces",
            0,
            "entityNamespaces",
        )?;
        config.set_entity_namespaces(string_map(&namespaces));
        Ok(Value::Null)
    }),
    ("addFilter", |config, args| {
        config.add_filter(&string(&arg(args, 0)), &string(&arg(args, 1)));
        Ok(Value::Null)
    }),
    ("setSecondLevelCacheEnabled", |config, args| {
        config.set_second_level_cache_enabled(arg(args, 0).is_truthy());
        Ok(Value::Null)
    }),
    ("setSecondLevelCacheConfiguration", |config, args| {
        let cache_config = object(
            args,
            "Doctrine\\ORM\\Configuration::setSecondLevelCacheConfiguration",
            0,
            "cacheConfig",
            "Doctrine\\ORM\\Cache\\CacheConfiguration",
            ServiceObject::<CacheConfiguration>::of,
        )?;
        config.set_second_level_cache_configuration(cache_config);
        Ok(Value::Null)
    }),
    ("enableNativeLazyObjects", |config, args| {
        config.enable_native_lazy_objects(arg(args, 0).is_truthy())?;
        Ok(Value::Null)
    }),
    ("setMetadataCache", |config, args| {
        config.set_metadata_cache(cache(args, "setMetadataCache")?);
        Ok(Value::Null)
    }),
    ("setQueryCache", |config, args| {
        config.set_query_cache(cache(args, "setQueryCache")?);
        Ok(Value::Null)
    }),
    ("setResultCache", |config, args| {
        config.set_result_cache(cache(args, "setResultCache")?);
        Ok(Value::Null)
    }),
    ("setMetadataDriverImpl", |config, args| {
        let driver = object(
            args,
            "Doctrine\\ORM\\Configuration::setMetadataDriverImpl",
            0,
            "driverImpl",
            "Doctrine\\Persistence\\Mapping\\Driver\\MappingDriver",
            DriverObject::of,
        )?;
        config.set_metadata_driver_impl(driver);
        Ok(Value::Null)
    }),
    ("setSchemaIgnoreClasses", |config, args| {
        let classes = array(
            args,
            "Doctrine\\ORM\\Configuration::setSchemaIgnoreClasses",
            0,
            "schemaIgnoreClasses",
        )?;
        config.set_schema_ignore_classes(classes.values().map(string).collect());
        Ok(Value::Null)
    }),
    ("setClassMetadataFactoryName", |config, args| {
        let name = string_arg(
            args,
            "Doctrine\\ORM\\Configuration::setClassMetadataFactoryName",
            0,
            "cmfName",
        )?;
        // The bundle's factory is declared when a configuration can name it.
        BundleClassMetadataFactory::register();
        config.set_class_metadata_factory_name(&name);
        Ok(Value::Null)
    }),
    ("setDefaultRepositoryClassName", |config, args| {
        let name = string_arg(
            args,
            "Doctrine\\ORM\\Configuration::setDefaultRepositoryClassName",
            0,
            "className",
        )?;
        config.set_default_repository_class_name(&name)?;
        Ok(Value::Null)
    }),
    ("setNamingStrategy", |config, args| {
        let strategy = object(
            args,
            "Doctrine\\ORM\\Configuration::setNamingStrategy",
            0,
            "namingStrategy",
            "Doctrine\\ORM\\Mapping\\NamingStrategy",
            ServiceObject::<dyn NamingStrategy>::of,
        )?;
        config.set_naming_strategy(strategy);
        Ok(Value::Null)
    }),
    ("setQuoteStrategy", |config, args| {
        let strategy = object(
            args,
            "Doctrine\\ORM\\Configuration::setQuoteStrategy",
            0,
            "quoteStrategy",
            "Doctrine\\ORM\\Mapping\\QuoteStrategy",
            ServiceObject::<dyn QuoteStrategy>::of,
        )?;
        config.set_quote_strategy(strategy);
        Ok(Value::Null)
    }),
    ("setTypedFieldMapper", |config, args| {
        let value = arg(args, 0);
        if value.is_null() {
            config.set_typed_field_mapper(None);
            return Ok(Value::Null);
        }
        let mapper = object(
            args,
            "Doctrine\\ORM\\Configuration::setTypedFieldMapper",
            0,
            "typedFieldMapper",
            "?Doctrine\\ORM\\Mapping\\TypedFieldMapper",
            ServiceObject::<dyn TypedFieldMapper>::of,
        )?;
        config.set_typed_field_mapper(Some(mapper));
        Ok(Value::Null)
    }),
    ("setEntityListenerResolver", |config, args| {
        let resolver = object(
            args,
            "Doctrine\\ORM\\Configuration::setEntityListenerResolver",
            0,
            "resolver",
            "Doctrine\\ORM\\Mapping\\EntityListenerResolver",
            |value| {
                ServiceObject::<dyn EntityListenerResolver>::of(value).or_else(|| {
                    ServiceObject::<ContainerEntityListenerResolver>::of(value)
                        .map(|resolver| resolver as Arc<dyn EntityListenerResolver>)
                })
            },
        )?;
        config.set_entity_listener_resolver(resolver);
        Ok(Value::Null)
    }),
    ("setIdentityGenerationPreferences", |config, args| {
        let preferences = array(
            args,
            "Doctrine\\ORM\\Configuration::setIdentityGenerationPreferences",
            0,
            "value",
        )?;
        config.set_identity_generation_preferences(
            preferences
                .iter()
                .map(|(key, value)| {
                    (
                        string(&key.to_value()),
                        match value {
                            Value::Int(i) => *i,
                            _ => 0,
                        },
                    )
                })
                .collect(),
        );
        Ok(Value::Null)
    }),
    ("setRepositoryFactory", |config, args| {
        let factory = object(
            args,
            "Doctrine\\ORM\\Configuration::setRepositoryFactory",
            0,
            "repositoryFactory",
            "Doctrine\\ORM\\Repository\\RepositoryFactory",
            ServiceObject::<dyn RepositoryFactory>::of,
        )?;
        config.set_repository_factory(factory);
        Ok(Value::Null)
    }),
];

/// A cache pool argument of a configuration setter.
fn cache(args: &[Value], method: &str) -> Result<Arc<dyn CacheItemPool>, Thrown> {
    object(
        args,
        &format!("Doctrine\\ORM\\Configuration::{method}"),
        0,
        "cache",
        "Psr\\Cache\\CacheItemPoolInterface",
        cache_pool,
    )
}

/// The ORM pool of a PSR-6 cache service, whose class
/// [`pool_class()`] tells afterwards.
pub fn cache_pool(value: &Value) -> Option<Arc<dyn CacheItemPool>> {
    let pool =
        ServiceObject::<dyn CacheItemPool>::of(value).or_else(|| symfony_array_pool(value))?;
    if let Value::Object(object) = value {
        let mut classes = POOL_CLASSES.lock().unwrap_or_else(super::ignore_poison);
        classes.retain(|(pool, _)| pool.strong_count() > 0);
        classes.push((Arc::downgrade(&pool), object.class().to_owned()));
    }
    Some(pool)
}

/// The service class of each pool a setter got.
static POOL_CLASSES: Mutex<Vec<(Weak<dyn CacheItemPool>, String)>> = Mutex::new(Vec::new());

/// `get_class($cache)`: the class of the cache service an ORM pool came
/// from (Rust: the pool is the Rust object, the service PHP's).
#[must_use]
pub fn pool_class(pool: &Arc<dyn CacheItemPool>) -> Option<String> {
    POOL_CLASSES
        .lock()
        .unwrap_or_else(super::ignore_poison)
        .iter()
        .rev()
        .find(|(known, _)| ptr::addr_eq(known.as_ptr(), Arc::as_ptr(pool)))
        .map(|(_, class)| class.clone())
}

/// `Symfony\Component\Cache\Adapter\ArrayAdapter`.
const SYMFONY_ARRAY_ADAPTER: &str = "Symfony\\Component\\Cache\\Adapter\\ArrayAdapter";

/// The pools of Symfony `ArrayAdapter` services, by service object.
static SYMFONY_ARRAY_POOLS: Mutex<ServicePools> = Mutex::new(Vec::new());

/// Each service object with its pool.
type ServicePools = Vec<(Weak<dyn PhpObject>, Arc<dyn CacheItemPool>)>;

/// The pool of a Symfony `ArrayAdapter` service (the bundle's default
/// `cache.doctrine.orm.*` pools). The ORM keeps Rust objects in its pools,
/// which the Symfony adapter cannot hold: each such service gets an
/// in-memory pool of its own, one per service object.
#[expect(
    clippy::significant_drop_tightening,
    reason = "the list stays locked until the pool is found or added"
)]
fn symfony_array_pool(value: &Value) -> Option<Arc<dyn CacheItemPool>> {
    let Value::Object(object) = value else {
        return None;
    };
    if !object.class().eq_ignore_ascii_case(SYMFONY_ARRAY_ADAPTER) {
        return None;
    }
    let mut pools = SYMFONY_ARRAY_POOLS
        .lock()
        .unwrap_or_else(super::ignore_poison);
    pools.retain(|(service, _)| service.strong_count() > 0);
    if let Some((_, pool)) = pools
        .iter()
        .find(|(service, _)| ptr::addr_eq(service.as_ptr(), Arc::as_ptr(object)))
    {
        return Some(Arc::clone(pool));
    }
    let pool: Arc<dyn CacheItemPool> = Arc::new(ArrayAdapter::new());
    pools.push((Arc::downgrade(object), Arc::clone(&pool)));
    Some(pool)
}

/// An event listener service of the event manager.
pub type ListenerObject = ServiceObject<dyn EventListener>;

/// `Doctrine\ORM\Tools\AttachEntityListenersListener` as a
/// `loadClassMetadata` listener.
pub struct AttachEntityListeners {
    /// The ORM's listener.
    pub listener: Arc<AttachEntityListenersListener>,
    /// The classes of the container that made the service: a listener
    /// class of them is declared for the ORM ([`declare_class`]).
    pub classes: Option<Arc<ClassRegistry>>,
}

impl AttachEntityListeners {
    /// `addEntityListener($entityClass, $listenerClass, $eventName = null,
    /// $listenerCallback = null)`: the method calls `DoctrineExtension`
    /// adds for the `entity_listeners` configuration.
    ///
    /// # Errors
    ///
    /// PHP's `TypeError` for an argument of another type.
    pub fn add_entity_listener(&self, arguments: &[Value]) -> Result<Value, Thrown> {
        const METHOD: &str =
            "Doctrine\\ORM\\Tools\\AttachEntityListenersListener::addEntityListener";
        let optional = |position: usize, name: &str| -> Result<Option<String>, Thrown> {
            match arg(arguments, position) {
                Value::Null => Ok(None),
                value @ Value::String(_) => Ok(Some(string(&value))),
                other => Err(type_error(METHOD, position + 1, name, "?string", &other)),
            }
        };
        let entity_class = string_arg(arguments, METHOD, 0, "entityClass")?;
        let listener_class = string_arg(arguments, METHOD, 1, "listenerClass")?;
        let event_name = optional(2, "eventName")?;
        let listener_callback = optional(3, "listenerCallback")?;
        if let Some(classes) = &self.classes {
            declare_class(classes, &listener_class);
        }
        self.listener.add_entity_listener(
            &entity_class,
            &listener_class,
            event_name.as_deref(),
            listener_callback.as_deref(),
        );
        Ok(Value::Null)
    }
}

impl EventListener for AttachEntityListeners {
    fn call(&self, event_name: &str, event_args: &dyn EventArgs) -> Result<(), ListenerError> {
        if event_name != "loadClassMetadata" {
            return Err(php2rust_doctrine_event_manager::undefined_method(
                self.class(),
                event_name,
            ));
        }
        let Some(args) = (event_args as &dyn Any).downcast_ref::<LoadClassMetadataEventArgs>()
        else {
            return Ok(());
        };
        let hook = self.listener.hook();
        hook(args.get_class_metadata()).map_err(|e| Box::new(e) as ListenerError)
    }

    fn class(&self) -> &'static str {
        "Doctrine\\ORM\\Tools\\AttachEntityListenersListener"
    }
}

/// `Doctrine\ORM\Tools\ResolveTargetEntityListener::class`.
pub const RESOLVE_TARGET_ENTITY_LISTENER: &str =
    "Doctrine\\ORM\\Tools\\ResolveTargetEntityListener";

/// `Doctrine\ORM\Tools\ResolveTargetEntityListener` as a
/// `loadClassMetadata` and `onClassMetadataNotFound` listener.
pub struct ResolveTargetEntities(pub ResolveTargetEntityListener);

impl ResolveTargetEntities {
    /// `addResolveTargetEntity($originalEntity, $newEntity, $mapping)`.
    pub fn add_resolve_target_entity(&self, arguments: &[Value]) -> Result<Value, Thrown> {
        let string = |position: usize, name: &str| -> Result<String, Thrown> {
            match arguments.get(position) {
                Some(Value::String(value)) => Ok(value.to_string_lossy().into_owned()),
                other => Err(Thrown::new(
                    "TypeError",
                    format!(
                        "{RESOLVE_TARGET_ENTITY_LISTENER}::addResolveTargetEntity(): Argument #{} (${name}) must be of type string, {} given",
                        position + 1,
                        other.map_or_else(|| "null".into(), Value::debug_type)
                    ),
                    0,
                )),
            }
        };
        let original_entity = string(0, "originalEntity")?;
        let new_entity = string(1, "newEntity")?;
        let mapping = match arguments.get(2) {
            Some(Value::Array(mapping)) => mapping.clone(),
            other => {
                return Err(Thrown::new(
                    "TypeError",
                    format!(
                        "{RESOLVE_TARGET_ENTITY_LISTENER}::addResolveTargetEntity(): Argument #3 ($mapping) must be of type array, {} given",
                        other.map_or_else(|| "null".into(), Value::debug_type)
                    ),
                    0,
                ));
            }
        };
        self.0
            .add_resolve_target_entity(&original_entity, &new_entity, mapping);
        Ok(Value::Null)
    }
}

impl EventListener for ResolveTargetEntities {
    fn call(&self, event_name: &str, event_args: &dyn EventArgs) -> Result<(), ListenerError> {
        let event_args = event_args as &dyn Any;
        match event_name {
            "loadClassMetadata" => {
                let Some(args) = event_args.downcast_ref::<LoadClassMetadataEventArgs>() else {
                    return Ok(());
                };
                self.0
                    .load_class_metadata(&mut args.get_class_metadata().write())
                    .map_err(|e| Box::new(e) as ListenerError)
            }
            "onClassMetadataNotFound" => {
                let Some(args) = event_args.downcast_ref::<OnClassMetadataNotFoundEventArgs>()
                else {
                    return Ok(());
                };
                let em = Arc::clone(args.get_object_manager());
                let found = self
                    .0
                    .on_class_metadata_not_found(args.get_class_name(), |class| {
                        em.get_class_metadata(class)
                    })
                    .map_err(|e| Box::new(e) as ListenerError)?;
                if found.is_some() {
                    args.set_found_metadata(found);
                }
                Ok(())
            }
            _ => Err(php2rust_doctrine_event_manager::undefined_method(
                self.class(),
                event_name,
            )),
        }
    }

    fn class(&self) -> &'static str {
        RESOLVE_TARGET_ENTITY_LISTENER
    }
}

/// A schema listener of a store kind that is not ported: it adds no
/// table.
pub struct SchemaListener(pub &'static str);

impl EventListener for SchemaListener {
    fn call(&self, event_name: &str, _: &dyn EventArgs) -> Result<(), ListenerError> {
        if event_name == "postGenerateSchema" {
            return Ok(());
        }
        Err(php2rust_doctrine_event_manager::undefined_method(
            self.0, event_name,
        ))
    }

    fn class(&self) -> &str {
        self.0
    }
}

/// The event manager service: the bridge's manager, and its listeners as
/// the entity managers get them.
pub struct EventManagerService {
    /// The bridge's manager.
    pub manager: Arc<ContainerAwareEventManager>,
    /// The events and the listener of each entry the constructor got.
    listeners: Vec<(Vec<String>, Arc<dyn EventListener>)>,
}

/// A listener service: the bridge's manager with that one listener, which
/// makes the service when an event first needs it.
struct ListenerService {
    id: String,
    events: Vec<String>,
    manager: ContainerAwareEventManager,
}

/// A listener service as a listener of the ORM's `EventManager`.
struct LazyListener {
    /// The listener services of the same event manager.
    services: Arc<[ListenerService]>,
    index: usize,
    class: OnceLock<String>,
}

impl EventListener for LazyListener {
    fn call(&self, event_name: &str, event_args: &dyn EventArgs) -> Result<(), ListenerError> {
        // `initializeListeners()` makes all listeners of an event before
        // it calls the first one.
        for service in &*self.services {
            if service.events.iter().any(|event| event == event_name) {
                service.manager.try_get_listeners(event_name)?;
            }
        }
        self.services[self.index]
            .manager
            .try_dispatch_event(event_name, Some(event_args))
    }

    /// The service's class: this makes the service, as PHP's
    /// `getAllListeners()` does. Its id when it cannot be made.
    fn class(&self) -> &str {
        self.class.get_or_init(|| {
            let service = &self.services[self.index];
            service
                .events
                .first()
                .and_then(|event| service.manager.try_get_listeners(event).ok())
                .and_then(|listeners| listeners.first().map(|(_, l)| l.class().to_owned()))
                .unwrap_or_else(|| service.id.clone())
        })
    }
}

impl EventManagerService {
    /// `new ContainerAwareEventManager($container, $listeners)`.
    #[must_use]
    pub fn new(container: &ListenerLocator, listeners: Vec<InitialListener>) -> Self {
        // `(id, events)` of each service; each entry's service or object.
        let mut services: Vec<(String, Vec<String>)> = Vec::new();
        let mut entries = Vec::new();
        for listener in &listeners {
            let (events, id) = match listener {
                InitialListener::Listener(events, ListenerRef::Service(id)) => (events, id),
                InitialListener::Listener(events, ListenerRef::Object(object)) => {
                    entries.push((events.clone(), Err(Arc::clone(object))));
                    continue;
                }
                InitialListener::Other(_) => continue,
            };
            let index = services
                .iter()
                .position(|(known, _)| known == id)
                .unwrap_or_else(|| {
                    services.push((id.clone(), Vec::new()));
                    services.len() - 1
                });
            services[index].1.extend(events.iter().cloned());
            entries.push((events.clone(), Ok(index)));
        }
        // A subscriber is refused on first use, whichever listener that is.
        let refused: Vec<InitialListener> = listeners
            .iter()
            .filter(|listener| matches!(listener, InitialListener::Other(_)))
            .cloned()
            .collect();
        let services: Arc<[ListenerService]> = services
            .into_iter()
            .map(|(id, events)| {
                let mut listeners = refused.clone();
                listeners.push(InitialListener::Listener(
                    events.clone(),
                    ListenerRef::Service(id.clone()),
                ));
                ListenerService {
                    manager: ContainerAwareEventManager::new(Arc::clone(container), listeners),
                    id,
                    events,
                }
            })
            .collect();
        let lazy: Vec<Arc<dyn EventListener>> = (0..services.len())
            .map(|index| {
                Arc::new(LazyListener {
                    services: Arc::clone(&services),
                    index,
                    class: OnceLock::new(),
                }) as Arc<dyn EventListener>
            })
            .collect();
        Self {
            manager: Arc::new(ContainerAwareEventManager::new(
                Arc::clone(container),
                listeners,
            )),
            listeners: entries
                .into_iter()
                .map(|(events, listener)| {
                    let listener = listener.map_or_else(|object| object, |i| Arc::clone(&lazy[i]));
                    (events, listener)
                })
                .collect(),
        }
    }

    /// The event manager the ORM's entity manager gets: each listener is
    /// listed and removed on its own.
    #[must_use]
    pub fn event_manager(&self) -> EventManager {
        let mut manager = EventManager::new();
        for (events, listener) in &self.listeners {
            let events: Vec<&str> = events.iter().map(String::as_str).collect();
            manager.add_event_listener(&events, Arc::clone(listener));
        }
        manager
    }
}

/// `ReflectionClass::isUninitializedLazyObject($object)` of a service: a
/// lazy proxy not initialized yet, or the ORM's lazy ghost of an entity
/// manager (`EntityManager::is_uninitialized_lazy_object()`).
pub fn is_uninitialized_lazy_object(object: &Value) -> bool {
    service_object::is_uninitialized_lazy_object(object)
        || ObjectManagerObject::entity_manager_of(object)
            .is_some_and(|manager| manager.is_uninitialized_lazy_object())
}

/// `newLazyGhost()` of `new EntityManager($conn, $config, $eventManager)`.
///
/// It is the ORM's lazy ghost over `$conn` and `$config`
/// (`EntityManager::new_lazy_ghost()`). Its initializer gives it `$eventManager`, as the constructor would, then
/// runs the container's `initializer` on it.
pub fn entity_manager_ghost(
    connection: Arc<php2rust_doctrine_dbal::Connection>,
    config: &Configuration,
    event_manager: Option<Arc<EventManagerService>>,
    initializer: GhostInitializer,
) -> Result<Value, Thrown> {
    let this: Arc<OnceLock<Weak<EntityManager>>> = Arc::default();
    let ghost = Arc::clone(&this);
    let em = EntityManager::new_lazy_ghost(
        connection,
        config.clone(),
        Arc::new(move |em: &EntityManager| {
            if let Some(event_manager) = &event_manager {
                em.with_event_manager(|manager| *manager = event_manager.event_manager());
            }
            let Some(em) = ghost.get().and_then(Weak::upgrade) else {
                return Ok(());
            };
            let manager: Arc<dyn php2rust_doctrine_persistence::ObjectManager> = em;
            initializer(&ObjectManagerObject::value(&manager)).map_err(to_thrown)
        }),
    )?;
    let _ = this.set(Arc::downgrade(&em));
    let manager: Arc<dyn php2rust_doctrine_persistence::ObjectManager> = em;
    Ok(ObjectManagerObject::value(&manager))
}

/// `new EntityManager($conn, $config, $eventManager)`.
pub fn entity_manager(
    connection: Arc<php2rust_doctrine_dbal::Connection>,
    config: &Configuration,
    event_manager: Option<&EventManagerService>,
) -> Result<Value, Thrown> {
    let em = EntityManager::create(
        connection,
        config.clone(),
        event_manager.map(EventManagerService::event_manager),
    )?;
    let manager: Arc<dyn php2rust_doctrine_persistence::ObjectManager> = em;
    Ok(ObjectManagerObject::value(&manager))
}

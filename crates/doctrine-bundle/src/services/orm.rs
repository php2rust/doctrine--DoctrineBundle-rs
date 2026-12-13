//! The ORM services of an entity manager.
//!
//! `DoctrineBundle`'s configuration defines them: the ORM `Configuration` with the setters
//! the container calls, the mapping drivers (attribute, simplified XML,
//! the chain and the bundle's `MappingDriver`), the caches, the
//! strategies, the bundle's `ContainerEntityListenerResolver`,
//! `ContainerRepositoryFactory` and `ManagerConfigurator`, the event
//! manager and the entity manager.
//!
//! Rust differences:
//! - The ORM's entity manager takes doctrine/event-manager's
//!   `EventManager`: the entity manager gets one that sends each event
//!   the bridge's `ContainerAwareEventManager` has listeners for to that
//!   manager, which loads its listener services when the event is first
//!   dispatched, as in PHP.
//! - The ORM builds its own metadata factory: the bundle's
//!   `ClassMetadataFactory` only differs from it for an id generator
//!   service, which the bundle's `MappingDriver` refuses here.
//! - The schema listeners of the cache, lock and remember-me stores do
//!   nothing: they only add tables for stores of those kinds, which are
//!   not ported.
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project;
//! distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle src/Mapping/MappingDriver.php
//! Upstream: doctrine/doctrine-bundle src/Mapping/ContainerEntityListenerResolver.php
//! Upstream: doctrine/doctrine-bundle src/Repository/ContainerRepositoryFactory.php
//! Upstream: doctrine/doctrine-bundle src/ManagerConfigurator.php

#![expect(
    clippy::disallowed_types,
    reason = "services are shared by the container and the services that get them (Arc), as PHP shares objects"
)]

use std::any::Any;
use std::sync::{Arc, Mutex, Weak};
use std::{fmt, ptr};

use php_value::{Object, PhpArray, PhpObject, Thrown, Value};
use php2rust_doctrine_event_manager::{
    EventArgs, EventListener, EventListenerRegistry, EventManager, ListenerError,
};
use php2rust_doctrine_orm::cache::pool::{ArrayAdapter, CacheItemPool};
use php2rust_doctrine_orm::configuration::Configuration;
use php2rust_doctrine_orm::entity_manager::EntityManager;
use php2rust_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rust_doctrine_orm::entity_repository::EntityRepository;
use php2rust_doctrine_orm::event::LoadClassMetadataEventArgs;
use php2rust_doctrine_orm::mapping::ClassMetadata as OrmClassMetadata;
use php2rust_doctrine_orm::mapping::driver::{AttributeDriver, XmlDriver};
use php2rust_doctrine_orm::mapping::entity_listener_resolver::{
    DefaultEntityListenerResolver, EntityListenerResolver,
};
use php2rust_doctrine_orm::mapping::naming_strategy::NamingStrategy;
use php2rust_doctrine_orm::mapping::quote_strategy::QuoteStrategy;
use php2rust_doctrine_orm::mapping::typed_field_mapper::TypedFieldMapper;
use php2rust_doctrine_orm::repository::{DefaultRepositoryFactory, RepositoryFactory};
use php2rust_doctrine_orm::tools::attach_entity_listeners_listener::AttachEntityListenersListener;
use php2rust_doctrine_persistence::mapping::ClassMetadata;
use php2rust_doctrine_persistence::mapping::driver::{
    FileDriver, MappingDriver, MappingDriverChain,
};
use symfony_dependency_injection::service_locator::ServiceLocator;
use symfony_doctrine_bridge::container_aware_event_manager::ContainerAwareEventManager;
use symfony_doctrine_bridge::form::values::ObjectManagerObject;

use super::object::{Method, ServiceObject};

/// `Doctrine\ORM\Mapping\ClassMetadata::GENERATOR_TYPE_CUSTOM`.
const GENERATOR_TYPE_CUSTOM: i64 = 7;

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

const CHAIN_METHODS: &[Method<dyn MappingDriver>] = &[("addDriver", |chain, args| {
    const METHOD: &str = "Doctrine\\Persistence\\Mapping\\Driver\\MappingDriverChain::addDriver";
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
})];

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
        // The id generator services (`doctrine.uuid_generator`,
        // `doctrine.ulid_generator`) are not ported.
        Err(Thrown::new(
            "LogicException",
            format!("{BUNDLE_MAPPING_DRIVER}: the id generator service \"{class}\" is not ported."),
            0,
        ))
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

/// `Doctrine\Bundle\DoctrineBundle\Mapping\ContainerEntityListenerResolver`:
/// the default resolver; listener services (`registerService()`) are not
/// ported.
#[derive(Debug, Default)]
pub struct ContainerEntityListenerResolver {
    instances: DefaultEntityListenerResolver,
}

impl EntityListenerResolver for ContainerEntityListenerResolver {
    fn clear(&self, class_name: Option<&str>) {
        self.instances.clear(class_name);
    }

    fn resolve(&self, class_name: &str) -> Result<Object, Thrown> {
        self.instances.resolve(class_name)
    }

    fn register(&self, object: Object) {
        self.instances.register(object);
    }
}

/// `Doctrine\Bundle\DoctrineBundle\Repository\ContainerRepositoryFactory`.
///
/// A repository class that is a service of the locator is not ported;
/// other repositories are made as the ORM's default factory makes them.
pub struct ContainerRepositoryFactory {
    container: Arc<ServiceLocator>,
    default: DefaultRepositoryFactory,
}

impl fmt::Debug for ContainerRepositoryFactory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ContainerRepositoryFactory")
            .finish_non_exhaustive()
    }
}

impl ContainerRepositoryFactory {
    /// `new ContainerRepositoryFactory($container)`.
    #[must_use]
    pub fn new(container: Arc<ServiceLocator>) -> Self {
        Self {
            container,
            default: DefaultRepositoryFactory::new(),
        }
    }
}

impl RepositoryFactory for ContainerRepositoryFactory {
    fn get_repository(
        &self,
        entity_manager: &Arc<dyn EntityManagerInterface>,
        entity_name: &str,
    ) -> Result<Arc<EntityRepository>, Thrown> {
        let metadata = entity_manager.get_class_metadata(entity_name)?;
        let custom = metadata.read().custom_repository_class_name.clone();
        if let Some(custom) = custom
            && self.container.has(&custom)
        {
            return Err(Thrown::new(
                "LogicException",
                format!(
                    "Doctrine\\Bundle\\DoctrineBundle\\Repository\\ContainerRepositoryFactory: the repository service \"{custom}\" is not ported."
                ),
                0,
            ));
        }
        self.default.get_repository(entity_manager, entity_name)
    }
}

/// `Doctrine\Bundle\DoctrineBundle\ManagerConfigurator`: enables the
/// configured filters. Filters are not ported: a configurator with
/// filters is refused.
#[derive(Debug, Default)]
pub struct ManagerConfigurator;

/// `ManagerConfigurator::configure($entityManager)`.
pub const MANAGER_CONFIGURATOR_METHODS: &[Method<ManagerConfigurator>] =
    &[("configure", |_, _| Ok(Value::Null))];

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
            ServiceObject::<dyn EntityListenerResolver>::of,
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
        |value| ServiceObject::<dyn CacheItemPool>::of(value).or_else(|| symfony_array_pool(value)),
    )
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
pub struct AttachEntityListeners(pub Arc<AttachEntityListenersListener>);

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
        let hook = self.0.hook();
        hook(args.get_class_metadata()).map_err(|e| Box::new(e) as ListenerError)
    }

    fn class(&self) -> &'static str {
        "Doctrine\\ORM\\Tools\\AttachEntityListenersListener"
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

/// The event manager service: the bridge's manager, and the events it
/// has listeners for.
pub struct EventManagerService {
    /// The bridge's manager.
    pub manager: Arc<ContainerAwareEventManager>,
    /// The events of its listeners, as the constructor got them.
    pub events: Vec<String>,
}

/// A listener that sends an event to the bridge's manager.
struct Forward(Arc<ContainerAwareEventManager>);

impl EventListener for Forward {
    fn call(&self, event_name: &str, event_args: &dyn EventArgs) -> Result<(), ListenerError> {
        self.0.try_dispatch_event(event_name, Some(event_args))
    }

    fn class(&self) -> &'static str {
        ContainerAwareEventManager::CLASS
    }
}

impl EventManagerService {
    /// The event manager the ORM's entity manager gets.
    #[must_use]
    pub fn event_manager(&self) -> EventManager {
        let mut manager = EventManager::new();
        let forward: Arc<dyn EventListener> = Arc::new(Forward(Arc::clone(&self.manager)));
        let events: Vec<&str> = self.events.iter().map(String::as_str).collect();
        manager.add_event_listener(&events, forward);
        manager
    }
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

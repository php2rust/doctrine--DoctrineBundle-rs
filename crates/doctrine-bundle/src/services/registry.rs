//! Port of `Doctrine\Bundle\DoctrineBundle\Registry`.
//!
//! It is the `doctrine` service, the bridge's [`ManagerRegistry`] over the container, whose
//! `getManagerForClass()` asks a manager's metadata driver while the
//! manager is not built.
//!
//! The container holds the connections and managers as PHP objects: a
//! connection is a [`ConnectionService`](super::dbal::ConnectionService)
//! object and a manager the bridge's `ObjectManagerObject`. A lazy
//! entity manager service is the ORM's lazy ghost (the container makes it
//! with `EntityManager::new_lazy_ghost()`, as PHP 8.4 makes a ghost of
//! it), which the registry hands out uninitialized; a lazy service of
//! another class is the container's lazy proxy, whose manager the
//! registry hands out, initialized. Resetting a manager of a compiled
//! container resets its lazy object in place, as PHP resets the lazy
//! object (the bridge's `reset_container_service()`); on another
//! container, the built service is removed, so that the next `get()`
//! builds a new one.
//!
//! `new ReflectionClass($class)`: a class persistence's class registry
//! declares is reflected there; another class the application's class
//! registry has (a component, a DTO) is a plain class (not anonymous, no
//! `Proxy`); any other class does not exist (`ReflectionException`).
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project;
//! distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle src/Registry.php

#![expect(
    clippy::disallowed_types,
    reason = "the registry shares the container and its services (Arc), as PHP shares objects"
)]

use std::any::Any;
use std::fmt;
use std::sync::Arc;

use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value};
use php2rs_doctrine_orm::entity_manager_interface::entity_manager_of;
use php2rs_doctrine_persistence::{
    AbstractManagerRegistry, ConnectionRegistry, ManagerRegistry as ManagerRegistryInterface,
    ManagerRegistryState, Managers, ObjectManager, ObjectRepository, Service, php_reflection,
};
use symfony_dependency_injection::container_builder::ServiceContainer;
use symfony_dependency_injection::container_interface::{ContainerProtected, InvalidBehavior};
use symfony_dependency_injection::service_locator::ServiceLocator;
use symfony_dependency_injection::service_object::{
    initialize_lazy_object, is_uninitialized_lazy_object,
};
use symfony_dependency_injection::{Container as DiContainer, object};
use symfony_doctrine_bridge::form::values::ObjectManagerObject;
use symfony_doctrine_bridge::manager_registry::{
    ManagerContainer, ManagerRegistry, reset_container_service,
};
use symfony_doctrine_bridge::manager_registry_object::{ManagerRegistryObject, Method};

use super::dbal::ConnectionService;
use super::object::ServiceObject;
use super::orm::DriverObject;
use super::repository::repository_value;
use super::string;

/// `Doctrine\Persistence\Proxy`.
const PROXY: &str = "Doctrine\\Persistence\\Proxy";

/// `Doctrine\Bundle\DoctrineBundle\Registry`.
pub const CLASS: &str = "Doctrine\\Bundle\\DoctrineBundle\\Registry";

/// The interfaces of the `doctrine` service.
pub const INTERFACES: &[&str] = &[
    "Doctrine\\Persistence\\ManagerRegistry",
    "Doctrine\\Persistence\\ConnectionRegistry",
    "Doctrine\\Persistence\\AbstractManagerRegistry",
    "Symfony\\Bridge\\Doctrine\\ManagerRegistry",
    "Symfony\\Contracts\\Service\\ResetInterface",
];

/// `$container` of the registry. The registry is a service of the container
/// it holds, so it holds it as a service does: else neither is ever freed.
#[derive(Clone)]
pub enum RegistryContainer {
    /// A container that the caller gives.
    Given(Arc<dyn ContainerProtected>),
    /// The container that made the registry.
    Service(ServiceContainer),
}

impl RegistryContainer {
    /// The container a `service_container` value is.
    pub fn of(value: &Value) -> Option<Arc<Self>> {
        ServiceContainer::from_value(value).map(|container| Arc::new(Self::Service(container)))
    }

    fn container(&self) -> Result<Arc<dyn ContainerProtected>, Thrown> {
        match self {
            Self::Given(container) => Ok(Arc::clone(container)),
            Self::Service(container) => container.upgrade().ok_or_else(|| {
                Thrown::new(
                    "LogicException",
                    "The container of the Doctrine registry is gone.",
                    0,
                )
            }),
        }
    }

    /// `$this->container->get($id)`
    fn get(&self, id: &str) -> Result<Value, Thrown> {
        self.container()?
            .get(id, InvalidBehavior::Exception)
            .map(Option::unwrap_or_default)
            .map_err(|e| Thrown::new(e.class(), e.message(), e.code()))
    }

    fn initialized(&self, id: &str) -> bool {
        self.container()
            .is_ok_and(|container| container.initialized(id))
    }
}

impl<C: ContainerProtected + 'static> From<Arc<C>> for RegistryContainer {
    fn from(container: Arc<C>) -> Self {
        Self::Given(container)
    }
}

/// The container, as the registry reads it.
struct Container(RegistryContainer);

impl ManagerContainer for Container {
    fn get(&self, id: &str) -> Result<Service, Thrown> {
        let value = self.0.get(id)?;
        // A lazy service that is a proxy gives the real manager; the
        // ORM's lazy ghost is the manager itself.
        let value = initialize_lazy_object(&value)
            .map_err(|e| Thrown::new(e.class(), e.message(), e.code()))?;
        if let Some(manager) = ObjectManagerObject::manager_of(&value) {
            return Ok(Service::Manager(manager));
        }
        if let Some(connection) = ServiceObject::<ConnectionService>::of(&value) {
            let connection: Arc<dyn Any + Send + Sync> = connection;
            return Ok(Service::Connection(connection));
        }
        Err(Thrown::new(
            "AssertionError",
            format!(
                "The service \"{id}\" is a {}, not a connection or an object manager",
                value.debug_type()
            ),
            1,
        ))
    }

    fn initialized(&self, id: &str) -> bool {
        self.0.initialized(id)
    }

    fn reset(&self, id: &str) -> Result<(), Thrown> {
        // The ORM's entity manager is reset in place as a lazy ghost, as
        // PHP resets the lazy object: the services that hold it (a
        // decorator) keep it.
        let value = self.0.get(id)?;
        if is_uninitialized_lazy_object(&value) {
            return Ok(());
        }
        let value = initialize_lazy_object(&value)
            .map_err(|e| Thrown::new(e.class(), e.message(), e.code()))?;
        if let Some(manager) = ObjectManagerObject::entity_manager_of(&value)
            && let Some(entity_manager) = manager.as_entity_manager()
        {
            if !entity_manager.is_uninitialized_lazy_object() {
                entity_manager.reset_as_lazy_ghost(Arc::new(|_| Ok(())));
            }
            return Ok(());
        }
        // A compiled container resets another lazy manager in place;
        // another container builds a new one at the next get().
        let container = self.0.container()?;
        let this = container.to_value();
        if let Some(compiled) = object::downcast::<DiContainer>(&this) {
            return reset_container_service(compiled, id);
        }
        let _ = container.set(id, None);
        Ok(())
    }
}

/// `class Registry extends ManagerRegistry implements ResetInterface`.
pub struct Registry {
    base: ManagerRegistry,
    container: RegistryContainer,
    metadata_drivers: Option<Arc<ServiceLocator>>,
    decorated_managers: Vec<(String, String)>,
}

impl fmt::Debug for Registry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Registry")
            .field("base", &self.base)
            .finish_non_exhaustive()
    }
}

impl Registry {
    /// `new Registry($container, $connections, $entityManagers,
    /// $defaultConnection, $defaultEntityManager, $metadataDrivers,
    /// $decoratedManagers)`.
    pub fn new(
        container: impl Into<RegistryContainer>,
        connections: Vec<(String, String)>,
        entity_managers: Vec<(String, String)>,
        default_connection: &str,
        default_entity_manager: &str,
        metadata_drivers: Option<Arc<ServiceLocator>>,
        decorated_managers: Vec<(String, String)>,
    ) -> Self {
        let container = container.into();
        let state = ManagerRegistryState::new(
            "ORM",
            connections,
            entity_managers,
            default_connection,
            default_entity_manager,
            Some(PROXY.to_owned()),
        );
        Self {
            base: ManagerRegistry::new(state, Arc::new(Container(container.clone()))),
            container,
            metadata_drivers,
            decorated_managers,
        }
    }

    /// `reset()`: clears the built entity managers (a closed one is reset).
    pub fn reset(&self) -> Result<(), Thrown> {
        for (manager_name, service_id) in self.get_manager_names() {
            self.reset_or_clear_manager(&manager_name, &service_id)?;
        }
        Ok(())
    }

    fn reset_or_clear_manager(&self, manager_name: &str, service_id: &str) -> Result<(), Thrown> {
        // `$r->isUninitializedLazyObject($manager)`
        if self.is_uninitialized(service_id)? {
            return Ok(());
        }
        let Service::Manager(manager) = self.base.container().get(service_id)? else {
            return Err(Thrown::new(
                "AssertionError",
                "assert($manager instanceof EntityManagerInterface)",
                1,
            ));
        };
        let Some(entity_manager) = entity_manager_of(manager) else {
            return Err(Thrown::new(
                "AssertionError",
                "assert($manager instanceof EntityManagerInterface)",
                1,
            ));
        };
        if entity_manager.is_open() {
            entity_manager.clear()?;
            return Ok(());
        }
        self.reset_manager(Some(manager_name))?;
        Ok(())
    }

    fn is_transient(&self, class: &str, name: &str, service_id: &str) -> Result<bool, Thrown> {
        if let Some(drivers) = &self.metadata_drivers
            && drivers.has(name)
            && self.is_uninitialized(service_id)?
        {
            let driver = drivers
                .get(name)
                .map_err(|e| Thrown::new(e.class(), e.message(), e.code()))?;
            let Some(driver) = DriverObject::of(&driver) else {
                return Err(Thrown::new(
                    "AssertionError",
                    "assert($driver instanceof MappingDriver)",
                    1,
                ));
            };
            return driver.is_transient(class);
        }

        let manager = match self.base.container().get(service_id)? {
            Service::Manager(manager) => manager,
            Service::Connection(_) => {
                return Err(Thrown::new(
                    "AssertionError",
                    "assert($manager instanceof ObjectManager)",
                    1,
                ));
            }
        };
        manager.get_metadata_factory().is_transient(class)
    }

    /// `isUninitialized($serviceId)`: the service is not built, or is a
    /// lazy object not initialized yet.
    fn is_uninitialized(&self, service_id: &str) -> Result<bool, Thrown> {
        if !self.container.initialized(service_id) {
            return Ok(true);
        }
        let manager = self.container.get(service_id)?;
        if manager.is_null() {
            return Ok(false);
        }
        if is_uninitialized_lazy_object(&manager) {
            return Ok(true);
        }
        // An entity manager reset as a lazy ghost.
        let manager = initialize_lazy_object(&manager)
            .map_err(|e| Thrown::new(e.class(), e.message(), e.code()))?;
        Ok(ObjectManagerObject::entity_manager_of(&manager)
            .is_some_and(|manager| manager.is_uninitialized_lazy_object()))
    }
}

/// `new ReflectionClass($class)`: whether the class is anonymous or a
/// `Proxy`.
///
/// The Rust port knows the classes that the mapping declares, and the
/// container's classes. Another class (a `Form` that the validator
/// initializes, ...) is a class of another package: PHP has it, and it is
/// neither anonymous nor a Doctrine proxy (the ORM declares those).
fn is_anonymous_or_proxy(class: &str) -> bool {
    php_reflection::class_info(class)
        .is_some_and(|info| info.is_anonymous() || php_reflection::is_a(info.name(), PROXY))
}

impl AbstractManagerRegistry for Registry {
    fn registry_state(&self) -> &ManagerRegistryState {
        self.base.registry_state()
    }

    fn get_service(&self, name: &str) -> Result<Service, Thrown> {
        self.base.get_service(name)
    }

    fn reset_service(&self, name: &str) {
        // Resetting a decorator would only rebuild it around the very same
        // manager instance.
        let name = self
            .decorated_managers
            .iter()
            .find(|(decorator, _)| decorator == name)
            .map_or(name, |(_, decorated)| decorated.as_str());
        self.base.reset_service(name);
    }
}

/// The registry, whose `getManagerForClass()` is its own.
pub struct RegistryService(pub Registry);

impl fmt::Debug for RegistryService {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl ConnectionRegistry for RegistryService {
    fn get_default_connection_name(&self) -> String {
        self.0.get_default_connection_name()
    }

    fn get_connection(
        &self,
        name: Option<&str>,
    ) -> Result<php2rs_doctrine_persistence::Connection, Thrown> {
        self.0.get_connection(name)
    }

    fn get_connections(
        &self,
    ) -> Result<Vec<(String, php2rs_doctrine_persistence::Connection)>, Thrown> {
        self.0.get_connections()
    }

    fn get_connection_names(&self) -> Vec<(String, String)> {
        self.0.get_connection_names()
    }
}

impl ManagerRegistryInterface for RegistryService {
    fn get_default_manager_name(&self) -> String {
        self.0.get_default_manager_name()
    }

    fn get_manager(&self, name: Option<&str>) -> Result<Arc<dyn ObjectManager>, Thrown> {
        self.0.get_manager(name)
    }

    fn get_managers(&self) -> Result<Managers, Thrown> {
        self.0.get_managers()
    }

    fn reset_manager(&self, name: Option<&str>) -> Result<Arc<dyn ObjectManager>, Thrown> {
        self.0.reset_manager(name)
    }

    fn get_manager_names(&self) -> Vec<(String, String)> {
        self.0.get_manager_names()
    }

    fn get_repository(
        &self,
        persistent_object: &str,
        persistent_manager_name: Option<&str>,
    ) -> Result<Arc<dyn ObjectRepository>, Thrown> {
        self.0
            .get_repository(persistent_object, persistent_manager_name)
    }

    fn get_manager_for_class(&self, class: &str) -> Result<Option<Arc<dyn ObjectManager>>, Thrown> {
        if self.0.metadata_drivers.is_none() || is_anonymous_or_proxy(class) {
            return self.0.get_manager_for_class(class);
        }

        for (name, service_id) in self.0.get_manager_names() {
            if self.0.is_transient(class, &name, &service_id)? {
                continue;
            }
            return match self.0.get_service(&service_id)? {
                Service::Manager(manager) => Ok(Some(manager)),
                Service::Connection(_) => Err(Thrown::new(
                    "AssertionError",
                    "assert($manager instanceof ObjectManager)",
                    1,
                )),
            };
        }
        Ok(None)
    }
}

/// A method of the registry that PHP code calls.
type RegistryMethod = fn(&RegistryService, &[Value]) -> Result<Value, Thrown>;

/// `$name = null`.
fn optional_name(arguments: &[Value], index: usize) -> Option<String> {
    let name = arguments.get(index).filter(|name| !name.is_null());
    name.map(string)
}

fn names(names: Vec<(String, String)>) -> Value {
    names
        .into_iter()
        .map(|(name, id)| (name, Value::from(id)))
        .collect::<PhpArray>()
        .into()
}

impl RegistryService {
    /// `getConnection($name)`: the container's connection object.
    fn connection(&self, name: Option<&str>) -> Result<Value, Thrown> {
        // the error for a name that does not exist
        self.get_connection(name)?;
        let name = name.map_or_else(|| self.get_default_connection_name(), str::to_owned);
        let names = self.get_connection_names();
        let id = names.into_iter().find(|(known, _)| *known == name);
        let id = id.map_or_default(|(_, id)| id);
        self.0.container.get(&id)
    }
}

/// The methods of `ManagerRegistry` and `ConnectionRegistry`
/// (`ManagerRegistryObject` has `getManagerForClass()`), and `reset()`.
const METHODS: &[(&str, RegistryMethod)] = &[
    ("reset", |registry, _| {
        registry.0.reset().map(|()| Value::Null)
    }),
    ("getDefaultConnectionName", |registry, _| {
        Ok(registry.get_default_connection_name().into())
    }),
    ("getConnection", |registry, arguments| {
        registry.connection(optional_name(arguments, 0).as_deref())
    }),
    ("getConnections", |registry, _| {
        let mut connections = PhpArray::new();
        for (name, _) in registry.get_connection_names() {
            let connection = registry.connection(Some(&name))?;
            connections.insert(name, connection);
        }
        Ok(connections.into())
    }),
    ("getConnectionNames", |registry, _| {
        Ok(names(registry.get_connection_names()))
    }),
    ("getDefaultManagerName", |registry, _| {
        Ok(registry.get_default_manager_name().into())
    }),
    ("getManager", |registry, arguments| {
        registry
            .get_manager(optional_name(arguments, 0).as_deref())
            .map(|manager| ObjectManagerObject::value(&manager))
    }),
    ("getManagers", |registry, _| {
        let managers = registry.get_managers()?;
        Ok(managers
            .into_iter()
            .map(|(name, manager)| (name, ObjectManagerObject::value(&manager)))
            .collect::<PhpArray>()
            .into())
    }),
    ("getManagerNames", |registry, _| {
        Ok(names(registry.get_manager_names()))
    }),
    ("resetManager", |registry, arguments| {
        registry
            .reset_manager(optional_name(arguments, 0).as_deref())
            .map(|manager| ObjectManagerObject::value(&manager))
    }),
    ("getRepository", |registry, arguments| {
        let class = arguments.first().map_or_default(string);
        let manager = match optional_name(arguments, 1) {
            Some(name) => registry.get_manager(Some(&name))?,
            // `$this->getManagerForClass($class) ?? $this->getManager()`
            None => match registry.get_manager_for_class(&class)? {
                Some(manager) => manager,
                None => registry.get_manager(None)?,
            },
        };
        repository_value(&manager, &class)
    }),
];

/// The registry service: a `ManagerRegistryObject` with the methods that
/// PHP code calls (the factory `[service('doctrine'), 'getManager']`).
#[must_use]
pub fn value(registry: Arc<RegistryService>) -> Value {
    let methods = METHODS.iter().map(|&(name, method)| {
        let registry = Arc::clone(&registry);
        let method: Method = Arc::new(move |arguments| method(&registry, arguments));
        (name, method)
    });
    let methods = methods.collect();
    ManagerRegistryObject::value(CLASS, INTERFACES, registry, methods)
}

/// The registry, as the `ManagerRegistry` the bridge's services take.
#[must_use]
pub fn registry_of(value: &Value) -> Option<Arc<dyn ManagerRegistryInterface>> {
    ManagerRegistryObject::of(value)
}

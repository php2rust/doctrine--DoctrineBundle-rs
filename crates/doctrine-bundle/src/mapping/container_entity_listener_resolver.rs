//! Port of Doctrine\Bundle\DoctrineBundle\Mapping\ContainerEntityListenerResolver:
//! the entity listeners of an entity manager, from the listener services
//! of a service locator, or instantiated by class name.
//!
//! `new $className()` is the ORM's listener object: an instance of a
//! class persistence's class registry declares, with its properties'
//! defaults, as `DefaultEntityListenerResolver` makes it; an unknown
//! class fails as PHP does (`Class "..." not found`).
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project;
//! distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle src/Mapping/ContainerEntityListenerResolver.php

#![expect(
    clippy::disallowed_types,
    reason = "the resolver shares the container that holds the listener services (Arc), as PHP shares objects"
)]

use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use php_value::{Object, Thrown, Value};
use php2rust_doctrine_orm::mapping::entity_listener_resolver::EntityListenerResolver;
use php2rust_doctrine_orm::object::EntityObject;
use psr_container::ContainerInterface;

use super::EntityListenerServiceResolver;
use crate::container::thrown;

/// `class ContainerEntityListenerResolver implements
/// EntityListenerServiceResolver` (`@final`).
pub struct ContainerEntityListenerResolver {
    container: Arc<dyn ContainerInterface>,
    /// Map to store entity listener instances.
    instances: Mutex<Vec<(String, Object)>>,
    /// Map to store registered service ids.
    service_ids: Mutex<Vec<(String, String)>>,
}

impl fmt::Debug for ContainerEntityListenerResolver {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ContainerEntityListenerResolver")
            .field("instances", &self.instances)
            .field("service_ids", &self.service_ids)
            .finish_non_exhaustive()
    }
}

/// The guard of a lock; a poisoned one as the panic left it.
#[expect(
    clippy::disallowed_methods,
    reason = "a panic in another thread leaves the data usable, as PHP has no poisoning"
)]
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `trim($className, '\\')`.
fn normalize_class_name(class_name: &str) -> String {
    class_name.trim_matches('\\').to_owned()
}

impl ContainerEntityListenerResolver {
    /// `ContainerEntityListenerResolver::class`.
    pub const CLASS: &'static str =
        "Doctrine\\Bundle\\DoctrineBundle\\Mapping\\ContainerEntityListenerResolver";

    /// `new ContainerEntityListenerResolver($container)`: `$container` is
    /// a service locator for listeners.
    pub fn new(container: Arc<dyn ContainerInterface>) -> Self {
        Self {
            container,
            instances: Mutex::new(Vec::new()),
            service_ids: Mutex::new(Vec::new()),
        }
    }

    /// `register($object)`: an `InvalidArgumentException` when `$object`
    /// is not an object.
    pub fn register_value(&self, object: &Value) -> Result<(), Thrown> {
        let Value::Object(object) = object else {
            return Err(Thrown::new(
                "InvalidArgumentException",
                format!(
                    "An object was expected, but got \"{}\".",
                    gettype(object)
                ),
                0,
            ));
        };
        let class_name = normalize_class_name(object.class());
        let mut instances = lock(&self.instances);
        match instances.iter_mut().find(|(c, _)| *c == class_name) {
            Some(entry) => entry.1 = object.clone(),
            None => instances.push((class_name, object.clone())),
        }
        Ok(())
    }

    fn resolve_service(&self, service_id: &str) -> Result<Object, Thrown> {
        if !self.container.has(service_id.as_bytes()) {
            return Err(Thrown::new(
                "RuntimeException",
                format!("There is no service named \"{service_id}\""),
                0,
            ));
        }

        match self
            .container
            .get(service_id.as_bytes())
            .map_err(|e| thrown(e.as_ref()))?
        {
            Value::Object(object) => Ok(object),
            other => Err(Thrown::new(
                "TypeError",
                format!(
                    "{}::resolveService(): Return value must be of type object, {} returned",
                    Self::CLASS,
                    other.debug_type()
                ),
                0,
            )),
        }
    }
}

/// `gettype($value)`.
const fn gettype(value: &Value) -> &'static str {
    match value {
        Value::Null => "NULL",
        Value::Bool(_) => "boolean",
        Value::Int(_) => "integer",
        Value::Float(_) => "double",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
        Value::Resource(_) => "resource",
    }
}

impl EntityListenerResolver for ContainerEntityListenerResolver {
    fn clear(&self, class_name: Option<&str>) {
        let Some(class_name) = class_name else {
            lock(&self.instances).clear();
            return;
        };

        let class_name = normalize_class_name(class_name);
        lock(&self.instances).retain(|(c, _)| *c != class_name);
    }

    fn register(&self, object: Object) {
        // An object is always accepted.
        let _ = self.register_value(&Value::Object(object));
    }

    fn resolve(&self, class_name: &str) -> Result<Object, Thrown> {
        let class_name = normalize_class_name(class_name);

        if let Some((_, instance)) = lock(&self.instances).iter().find(|(c, _)| *c == class_name) {
            return Ok(instance.clone());
        }

        let service_id = lock(&self.service_ids)
            .iter()
            .find(|(c, _)| *c == class_name)
            .map(|(_, id)| id.clone());
        let instance = match service_id {
            Some(service_id) => self.resolve_service(&service_id)?,
            None => EntityObject::object(&class_name).ok_or_else(|| {
                Thrown::new("Error", format!("Class \"{class_name}\" not found"), 0)
            })?,
        };
        lock(&self.instances).push((class_name, instance.clone()));
        Ok(instance)
    }
}

impl EntityListenerServiceResolver for ContainerEntityListenerResolver {
    fn register_service(&self, class_name: &str, service_id: &str) {
        let class_name = normalize_class_name(class_name);
        let mut service_ids = lock(&self.service_ids);
        match service_ids.iter_mut().find(|(c, _)| *c == class_name) {
            Some(entry) => service_id.clone_into(&mut entry.1),
            None => service_ids.push((class_name, service_id.to_owned())),
        }
    }
}

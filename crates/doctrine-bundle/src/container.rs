//! The PSR-11 containers the bundle's services get: a service locator,
//! or the container itself.
//!
//! Upstream: none

#![expect(
    clippy::disallowed_types,
    reason = "a container is shared by the services that get it (Arc), as PHP shares objects"
)]

use std::error::Error as StdError;
use std::str;
use std::sync::Arc;

use php2rs_compatibility_tools::value::{Thrown, Value};
use psr_container::{ContainerInterface, Throwable};
use symfony_dependency_injection::Error;
use symfony_dependency_injection::container_builder::container_handle_of;
use symfony_dependency_injection::container_interface::{
    ContainerInterface as Container, InvalidBehavior,
};
use symfony_dependency_injection::service_locator::ServiceLocator;
use symfony_http_kernel::services::arc_of;

/// A thrown container error as PHP's exception: its class and message.
pub fn thrown(e: &(dyn StdError + Send + Sync + 'static)) -> Thrown {
    if let Some(e) = e.downcast_ref::<Error>() {
        return Thrown::new(e.class(), e.message(), e.code());
    }
    if let Some(e) = e.downcast_ref::<Thrown>() {
        return e.clone();
    }
    Thrown::new("Exception", e.to_string(), 0)
}

/// A `Container` as PSR-11's container.
struct Psr(Arc<dyn Container>);

impl ContainerInterface for Psr {
    fn get(&self, id: &[u8]) -> Result<Value, Throwable> {
        let id = String::from_utf8_lossy(id);
        self.0
            .get(&id, InvalidBehavior::Exception)
            .map(Option::unwrap_or_default)
            .map_err(|e| Arc::new(e) as Throwable)
    }

    fn has(&self, id: &[u8]) -> bool {
        str::from_utf8(id).is_ok_and(|id| self.0.has(id))
    }
}

/// The PSR-11 container a value is: a service locator or a container.
pub fn psr_container_of(value: &Value) -> Option<Arc<dyn ContainerInterface>> {
    if let Some(locator) = arc_of::<ServiceLocator>(value) {
        return Some(locator);
    }
    container_handle_of(value)
        .map(|container| Arc::new(Psr(container)) as Arc<dyn ContainerInterface>)
}

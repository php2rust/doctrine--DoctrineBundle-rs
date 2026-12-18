//! Port of Doctrine\Bundle\DoctrineBundle\Mapping: the entity listener
//! resolvers.
//!
//! Upstream: none

pub mod container_entity_listener_resolver;
pub mod entity_listener_service_resolver;

pub use container_entity_listener_resolver::ContainerEntityListenerResolver;
pub use entity_listener_service_resolver::EntityListenerServiceResolver;

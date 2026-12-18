//! Port of Doctrine\Bundle\DoctrineBundle\Orm: the entity manager
//! provider of the ORM console commands.
//!
//! Upstream: none

pub mod manager_registry_aware_entity_manager_provider;

pub use manager_registry_aware_entity_manager_provider::ManagerRegistryAwareEntityManagerProvider;

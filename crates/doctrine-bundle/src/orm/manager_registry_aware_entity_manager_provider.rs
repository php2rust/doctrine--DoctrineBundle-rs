//! Port of `Doctrine\Bundle\DoctrineBundle\Orm\ManagerRegistryAwareEntityManagerProvider`.
//!
//! It is the ORM console commands' entity manager provider over the
//! `doctrine` registry.
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project;
//! distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle src/Orm/ManagerRegistryAwareEntityManagerProvider.php

#![expect(
    clippy::disallowed_types,
    reason = "the registry and its managers are shared (Arc), as PHP shares objects"
)]

use std::fmt;
use std::sync::Arc;

use php2rs_compatibility_tools::value::Thrown;
use php2rs_doctrine_orm::entity_manager_interface::{EntityManagerInterface, entity_manager_of};
use php2rs_doctrine_orm::tools::console::EntityManagerProvider;
use php2rs_doctrine_persistence::ManagerRegistry;
use symfony_doctrine_bridge::form::values::ObjectManagerObject;

/// `final class ManagerRegistryAwareEntityManagerProvider implements
/// EntityManagerProvider`.
pub struct ManagerRegistryAwareEntityManagerProvider {
    manager_registry: Arc<dyn ManagerRegistry>,
}

impl fmt::Debug for ManagerRegistryAwareEntityManagerProvider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ManagerRegistryAwareEntityManagerProvider")
            .finish_non_exhaustive()
    }
}

impl ManagerRegistryAwareEntityManagerProvider {
    /// `ManagerRegistryAwareEntityManagerProvider::class`.
    pub const CLASS: &'static str =
        "Doctrine\\Bundle\\DoctrineBundle\\Orm\\ManagerRegistryAwareEntityManagerProvider";

    /// `new ManagerRegistryAwareEntityManagerProvider($managerRegistry)`.
    #[must_use]
    pub fn new(manager_registry: Arc<dyn ManagerRegistry>) -> Self {
        Self { manager_registry }
    }
}

impl EntityManagerProvider for ManagerRegistryAwareEntityManagerProvider {
    fn get_default_manager(&self) -> Result<Arc<dyn EntityManagerInterface>, Thrown> {
        self.get_manager(&self.manager_registry.get_default_manager_name())
    }

    fn get_manager(&self, name: &str) -> Result<Arc<dyn EntityManagerInterface>, Thrown> {
        let em = self.manager_registry.get_manager(Some(name))?;
        // `get_debug_type($em)`
        let debug_type = ObjectManagerObject::value(&em).debug_type();

        if let Some(em) = entity_manager_of(em) {
            return Ok(em);
        }

        Err(Thrown::new(
            "RuntimeException",
            format!(
                "Only managers of type \"Doctrine\\ORM\\EntityManagerInterface\" are supported. Instance of \"{debug_type} given."
            ),
            0,
        ))
    }
}

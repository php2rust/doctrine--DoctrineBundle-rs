//! Port of `Doctrine\Bundle\DoctrineBundle\Dbal\ManagerRegistryAwareConnectionProvider`.
//!
//! It is the connection provider of `dbal:run-sql` over the `doctrine`
//! registry.
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project;
//! distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle src/Dbal/ManagerRegistryAwareConnectionProvider.php

#![expect(
    clippy::disallowed_types,
    reason = "the registry and its connections are shared (Arc), as PHP shares objects"
)]

use std::fmt;
use std::sync::Arc;

use php2rs_compatibility_tools::value::Thrown;
use php2rs_doctrine_dbal::Connection;
use php2rs_doctrine_dbal::tools::console::ConnectionProvider;
use php2rs_doctrine_persistence::ManagerRegistry;

/// `class ManagerRegistryAwareConnectionProvider implements
/// ConnectionProvider`.
pub struct ManagerRegistryAwareConnectionProvider {
    manager_registry: Arc<dyn ManagerRegistry>,
}

impl fmt::Debug for ManagerRegistryAwareConnectionProvider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ManagerRegistryAwareConnectionProvider")
            .finish_non_exhaustive()
    }
}

impl ManagerRegistryAwareConnectionProvider {
    /// `ManagerRegistryAwareConnectionProvider::class`.
    pub const CLASS: &'static str =
        "Doctrine\\Bundle\\DoctrineBundle\\Dbal\\ManagerRegistryAwareConnectionProvider";

    /// `new ManagerRegistryAwareConnectionProvider($managerRegistry)`.
    #[must_use]
    pub fn new(manager_registry: Arc<dyn ManagerRegistry>) -> Self {
        Self { manager_registry }
    }

    /// The registry's connection, `assert($connection instanceof
    /// Connection)`.
    fn connection(&self, name: Option<&str>) -> Result<Arc<Connection>, Thrown> {
        self.manager_registry
            .get_connection(name)?
            .downcast()
            .map_err(|_| {
                Thrown::new(
                    "AssertionError",
                    "assert($connection instanceof Connection)",
                    1,
                )
            })
    }
}

impl ConnectionProvider for ManagerRegistryAwareConnectionProvider {
    fn get_default_connection(&self) -> Result<Arc<Connection>, Thrown> {
        self.connection(None)
    }

    fn get_connection(&self, name: &str) -> Result<Arc<Connection>, Thrown> {
        self.connection(Some(name))
    }
}

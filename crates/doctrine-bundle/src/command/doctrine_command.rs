//! Port of Doctrine\Bundle\DoctrineBundle\Command\DoctrineCommand: the
//! base of the bundle's commands, which holds the `ManagerRegistry`.
//!
//! The commands are symfony-console `CommandHandler`s, which hold a
//! `DoctrineCommand` (Rust has no inheritance).
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project;
//! distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle src/Command/DoctrineCommand.php

#![expect(
    clippy::disallowed_types,
    reason = "the registry and its connections are shared objects (Arc), as in PHP"
)]

use std::fmt;
use std::sync::Arc;

use php_value::Thrown;
use php2rust_doctrine_dbal::Connection;
use php2rust_doctrine_persistence::{ConnectionRegistry as _, ManagerRegistry};
use symfony_console::exception::ConsoleError;

/// `abstract class DoctrineCommand extends Command`.
pub struct DoctrineCommand {
    doctrine: Arc<dyn ManagerRegistry>,
}

impl fmt::Debug for DoctrineCommand {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DoctrineCommand").finish_non_exhaustive()
    }
}

impl DoctrineCommand {
    /// `new DoctrineCommand($doctrine)`.
    #[must_use]
    pub fn new(doctrine: Arc<dyn ManagerRegistry>) -> Self {
        Self { doctrine }
    }

    /// `getDoctrineConnection($name)`: a DBAL connection by its Symfony
    /// name (`assert($connection instanceof Connection)`).
    pub fn get_doctrine_connection(&self, name: &str) -> Result<Arc<Connection>, ConsoleError> {
        let connection = self
            .get_doctrine()
            .get_connection(Some(name))
            .map_err(ConsoleError::Thrown)?;
        connection.downcast::<Connection>().map_err(|_| {
            ConsoleError::Thrown(Thrown::new(
                "AssertionError",
                "assert($connection instanceof Connection)",
                1,
            ))
        })
    }

    /// `getDoctrine()`.
    #[must_use]
    pub fn get_doctrine(&self) -> &Arc<dyn ManagerRegistry> {
        &self.doctrine
    }
}

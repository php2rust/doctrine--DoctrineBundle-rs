//! Port of Doctrine\Bundle\DoctrineBundle\DependencyInjection\Compiler\RemoveLoggingMiddlewarePass:
//! removes the logging middleware without a logger.
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project; distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle src/DependencyInjection/Compiler/RemoveLoggingMiddlewarePass.php

use symfony_dependency_injection::compiler::CompilerPassInterface;
use symfony_dependency_injection::{ContainerBuilder, Result};

/// `final class RemoveLoggingMiddlewarePass implements CompilerPassInterface`.
#[derive(Debug, Clone, Copy, Default)]
pub struct RemoveLoggingMiddlewarePass;

impl RemoveLoggingMiddlewarePass {
    /// The class name.
    pub const CLASS: &'static str = "Doctrine\\Bundle\\DoctrineBundle\\DependencyInjection\\Compiler\\RemoveLoggingMiddlewarePass";
}

impl CompilerPassInterface for RemoveLoggingMiddlewarePass {
    fn class(&self) -> &str {
        Self::CLASS
    }

    fn process(&mut self, container: &mut ContainerBuilder) -> Result<()> {
        if container.has("logger") {
            return Ok(());
        }

        container.remove_definition("doctrine.dbal.logging_middleware");
        Ok(())
    }
}

//! Port of Doctrine\Bundle\DoctrineBundle\DependencyInjection\Compiler\RemoveProfilerControllerPass:
//! removes the profiler controller without Twig or the profiler.
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project; distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle src/DependencyInjection/Compiler/RemoveProfilerControllerPass.php

use symfony_dependency_injection::compiler::CompilerPassInterface;
use symfony_dependency_injection::{ContainerBuilder, Result};

/// `final class RemoveProfilerControllerPass implements CompilerPassInterface`.
#[derive(Debug, Clone, Copy, Default)]
pub struct RemoveProfilerControllerPass;

impl RemoveProfilerControllerPass {
    /// The class name.
    pub const CLASS: &'static str = "Doctrine\\Bundle\\DoctrineBundle\\DependencyInjection\\Compiler\\RemoveProfilerControllerPass";
}

impl CompilerPassInterface for RemoveProfilerControllerPass {
    fn class(&self) -> &str {
        Self::CLASS
    }

    fn process(&mut self, container: &mut ContainerBuilder) -> Result<()> {
        if container.has("twig") && container.has("profiler") {
            return Ok(());
        }

        container.remove_definition("doctrine.profiler_controller");
        Ok(())
    }
}

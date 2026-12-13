//! Port of Doctrine\Bundle\DoctrineBundle\DependencyInjection\Compiler\EntityAutoDiscoveryPass:
//! the classes of the entities for the auto-discovery class locators.
//!
//! The ported container has no `findTaggedResourceIds()`
//! (symfony/dependency-injection 8.2), so the pass does nothing, as
//! upstream on symfony/dependency-injection 8.1.
//!
//! `DoctrineBundle` source copyright (c) Doctrine Project; distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle src/DependencyInjection/Compiler/EntityAutoDiscoveryPass.php

use symfony_dependency_injection::compiler::CompilerPassInterface;
use symfony_dependency_injection::{ContainerBuilder, Result};

/// `EntityAutoDiscoveryPass::TAG`.
pub const TAG: &str = "doctrine.orm.auto_discover_class_locator";

/// `final class EntityAutoDiscoveryPass implements CompilerPassInterface`.
#[derive(Debug, Clone, Copy, Default)]
pub struct EntityAutoDiscoveryPass;

impl EntityAutoDiscoveryPass {
    /// `EntityAutoDiscoveryPass::class`.
    pub const CLASS: &'static str =
        "Doctrine\\Bundle\\DoctrineBundle\\DependencyInjection\\Compiler\\EntityAutoDiscoveryPass";
}

impl CompilerPassInterface for EntityAutoDiscoveryPass {
    fn class(&self) -> &str {
        Self::CLASS
    }

    fn process(&mut self, container: &mut ContainerBuilder) -> Result<()> {
        // `! method_exists($container, 'findTaggedResourceIds')`
        let _locator_ids = container.find_tagged_service_ids(TAG, false)?;
        Ok(())
    }
}

//! Port of Doctrine\Bundle\DoctrineBundle\DependencyInjection\Compiler\EntityAutoDiscoveryPass:
//! the classes of the entities for the auto-discovery class locators.
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project; distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle src/DependencyInjection/Compiler/EntityAutoDiscoveryPass.php

use php2rs_compatibility_tools::value::{PhpArray, Value};
use symfony_dependency_injection::compiler::CompilerPassInterface;
use symfony_dependency_injection::{ContainerBuilder, Error, Result};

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
        let locator_ids: Vec<String> = container
            .find_tagged_service_ids(TAG, false)?
            .keys()
            .map(str::to_owned)
            .collect();
        if locator_ids.is_empty() {
            return Ok(());
        }

        let mut classes: Vec<String> = Vec::new();
        let ids: Vec<String> = container
            .find_tagged_resource_ids("doctrine.orm.entity", false)?
            .keys()
            .map(str::to_owned)
            .collect();
        for id in ids {
            let class = container
                .get_definition(&id)?
                .class()
                .ok_or_else(|| Error::logic(format!("The resource \"{id}\" has no class.")))?;
            if !classes.contains(&class) {
                classes.push(class);
            }
        }

        let classes = PhpArray::list(classes.into_iter().map(Value::from));
        for locator_id in locator_ids {
            container
                .get_definition(&locator_id)?
                .replace_argument(0, Value::from(classes.clone()))?;
        }
        Ok(())
    }
}

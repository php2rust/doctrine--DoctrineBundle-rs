//! Port of Doctrine\Bundle\DoctrineBundle\DependencyInjection\Compiler\CacheSchemaSubscriberPass:
//! gives the DBAL cache adapters to the schema listener that creates their tables.
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project; distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle src/DependencyInjection/Compiler/CacheSchemaSubscriberPass.php

use php2rs_compatibility_tools::value::{PhpArray, Value};
use symfony_dependency_injection::compiler::CompilerPassInterface;
use symfony_dependency_injection::{ContainerBuilder, Reference, Result};

const DOCTRINE_DBAL_ADAPTER: &str = "Symfony\\Component\\Cache\\Adapter\\DoctrineDbalAdapter";

/// `final class CacheSchemaSubscriberPass implements CompilerPassInterface`.
#[derive(Debug, Clone, Copy, Default)]
pub struct CacheSchemaSubscriberPass;

impl CacheSchemaSubscriberPass {
    /// The class name.
    pub const CLASS: &'static str = "Doctrine\\Bundle\\DoctrineBundle\\DependencyInjection\\Compiler\\CacheSchemaSubscriberPass";
}

impl CompilerPassInterface for CacheSchemaSubscriberPass {
    fn class(&self) -> &str {
        Self::CLASS
    }

    fn process(&mut self, container: &mut ContainerBuilder) -> Result<()> {
        const LISTENER: &str = "doctrine.orm.listeners.doctrine_dbal_cache_adapter_schema_listener";
        if !container.has_definition(LISTENER) {
            return Ok(());
        }

        let subscriber = container.get_definition(LISTENER)?;

        let mut cache_adapters_references = PhpArray::new();
        for (id, definition) in container.get_definitions().iter() {
            if definition.is_abstract() || definition.is_synthetic() {
                continue;
            }

            if definition.class().as_deref() != Some(DOCTRINE_DBAL_ADAPTER) {
                continue;
            }

            let _ = cache_adapters_references.push(Value::from(Reference::new(id)));
        }

        subscriber.replace_argument(0, Value::from(cache_adapters_references))?;
        Ok(())
    }
}

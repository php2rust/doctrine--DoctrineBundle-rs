//! Port of Doctrine\Bundle\DoctrineBundle\DependencyInjection\Compiler\DbalSchemaFilterPass:
//! the schema asset filter manager of each connection with filters.
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project; distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle src/DependencyInjection/Compiler/DbalSchemaFilterPass.php

use php2rs_compatibility_tools::value::{Key, PhpArray, Value};
use symfony_dependency_injection::compiler::CompilerPassInterface;
use symfony_dependency_injection::{ContainerBuilder, Definition, Reference, Result};

/// `final class DbalSchemaFilterPass implements CompilerPassInterface`.
#[derive(Debug, Clone, Copy, Default)]
pub struct DbalSchemaFilterPass;

impl DbalSchemaFilterPass {
    /// The class name.
    pub const CLASS: &'static str =
        "Doctrine\\Bundle\\DoctrineBundle\\DependencyInjection\\Compiler\\DbalSchemaFilterPass";
}

impl CompilerPassInterface for DbalSchemaFilterPass {
    fn class(&self) -> &str {
        Self::CLASS
    }

    fn process(&mut self, container: &mut ContainerBuilder) -> Result<()> {
        let filters = container.find_tagged_service_ids("doctrine.dbal.schema_filter", false)?;

        let mut connection_filters: Vec<(Key, PhpArray)> = Vec::new();
        for (id, tag_attributes) in filters.iter() {
            for attributes in tag_attributes.values() {
                let connection = attributes
                    .as_array()
                    .and_then(|a| a.get(&Key::from("connection")))
                    .filter(|c| !c.is_null())
                    .cloned();
                let name = match connection {
                    Some(name) => name,
                    None => container.get_parameter("doctrine.default_connection")?,
                };
                let name = Key::from_value(&name).unwrap_or_else(|| Key::from(""));

                let reference = Value::from(Reference::new(id));
                if let Some((_, references)) =
                    connection_filters.iter_mut().find(|(n, _)| *n == name)
                {
                    let _ = references.push(reference);
                } else {
                    connection_filters.push((name, PhpArray::list([reference])));
                }
            }
        }

        for (name, references) in connection_filters {
            let name = String::from_utf8_lossy(&name.bytes()).into_owned();
            let configuration_id = format!("doctrine.dbal.{name}_connection.configuration");

            if !container.has_definition(&configuration_id) {
                continue;
            }

            let definition = Definition::child("doctrine.dbal.schema_asset_filter_manager");
            definition.set_argument(0, Value::from(references));

            let id = format!("doctrine.dbal.{name}_schema_asset_filter_manager");
            container.set_definition(&id, definition)?;
            container
                .find_definition(&configuration_id)?
                .add_method_call(
                    "setSchemaAssetsFilter",
                    PhpArray::list([Value::from(Reference::new(id))]),
                    false,
                )?;
        }
        Ok(())
    }
}

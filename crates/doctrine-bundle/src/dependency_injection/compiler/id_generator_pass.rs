//! Port of Doctrine\Bundle\DoctrineBundle\DependencyInjection\Compiler\IdGeneratorPass:
//! the service locator of the id generator services, and the mapping driver that gives them to the class metadata.
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project; distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle src/DependencyInjection/Compiler/IdGeneratorPass.php

use php2rs_compatibility_tools::value::{Key, PhpArray, Value};
use symfony_dependency_injection::compiler::{CompilerPassInterface, ServiceLocatorTagPass};
use symfony_dependency_injection::{Alias, ContainerBuilder, InvalidBehavior, Reference, Result};

/// `ID_GENERATOR_TAG`.
pub const ID_GENERATOR_TAG: &str = "doctrine.id_generator";
/// `CONFIGURATION_TAG`.
pub const CONFIGURATION_TAG: &str = "doctrine.orm.configuration";

const ORM_CLASS_METADATA_FACTORY: &str = "Doctrine\\ORM\\Mapping\\ClassMetadataFactory";
const CLASS_METADATA_FACTORY: &str =
    "Doctrine\\Bundle\\DoctrineBundle\\Mapping\\ClassMetadataFactory";
const MAPPING_DRIVER: &str = "Doctrine\\Bundle\\DoctrineBundle\\Mapping\\MappingDriver";

/// `final class IdGeneratorPass implements CompilerPassInterface`.
#[derive(Debug, Clone, Copy, Default)]
pub struct IdGeneratorPass;

impl IdGeneratorPass {
    /// The class name.
    pub const CLASS: &'static str =
        "Doctrine\\Bundle\\DoctrineBundle\\DependencyInjection\\Compiler\\IdGeneratorPass";
}

/// `(string) $value` of a reference or a string.
fn string(value: &Value) -> String {
    if let Some(reference) = Reference::from_value(value) {
        return reference.id().to_owned();
    }
    value
        .to_php_string()
        .map_or_else(String::new, |s| s.to_string_lossy().into_owned())
}

impl CompilerPassInterface for IdGeneratorPass {
    fn class(&self) -> &str {
        Self::CLASS
    }

    fn process(&mut self, container: &mut ContainerBuilder) -> Result<()> {
        let generator_ids: Vec<String> = container
            .find_tagged_service_ids(ID_GENERATOR_TAG, false)?
            .iter()
            .map(|(id, _)| id.to_owned())
            .collect();

        // when ORM is not enabled
        if !container.has_definition("doctrine.orm.configuration") || generator_ids.is_empty() {
            return Ok(());
        }

        let mut generator_refs = PhpArray::new();
        for id in &generator_ids {
            generator_refs.insert(id.as_str(), Value::from(Reference::new(id.as_str())));
        }

        let reference = ServiceLocatorTagPass::register(container, &generator_refs, None)?;
        let locator_id = reference.id().to_owned();
        container.set_alias(
            "doctrine.id_generator_locator",
            Alias::new(locator_id, false),
        )?;

        let configurations: Vec<String> = container
            .find_tagged_service_ids(CONFIGURATION_TAG, false)?
            .iter()
            .map(|(id, _)| id.to_owned())
            .collect();
        'configurations: for id in configurations {
            let configuration_def = container.get_definition(&id)?;
            let mut method_calls = configuration_def.method_calls();
            let mut metadata_driver_impl = None;

            let keys: Vec<Key> = method_calls.keys().cloned().collect();
            for i in keys {
                let call = method_calls
                    .get(&i)
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let method = string(call.get(&Key::Int(0)).unwrap_or(&Value::Null));
                let arguments = call
                    .get(&Key::Int(1))
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let first = arguments.get(&Key::Int(0)).cloned().unwrap_or(Value::Null);
                if method == "setMetadataDriverImpl" {
                    metadata_driver_impl = Some(string(&first));
                }

                if method != "setClassMetadataFactoryName" {
                    continue;
                }

                let factory = string(&first);
                if factory != ORM_CLASS_METADATA_FACTORY && factory != CLASS_METADATA_FACTORY {
                    let class = container.get_reflection_class(Some(&factory), true)?;

                    if class.is_some_and(|c| {
                        c.name != CLASS_METADATA_FACTORY
                            && container
                                .class_registry()
                                .is_a(&c.name, CLASS_METADATA_FACTORY)
                    }) {
                        break;
                    }

                    continue 'configurations;
                }

                method_calls.insert(
                    i,
                    Value::from(PhpArray::list([
                        Value::from("setClassMetadataFactoryName"),
                        Value::from(PhpArray::list([Value::from(CLASS_METADATA_FACTORY)])),
                    ])),
                );
            }

            let Some(metadata_driver_impl) = metadata_driver_impl else {
                continue;
            };

            configuration_def.set_method_calls(&method_calls)?;
            container
                .register(&format!(".{metadata_driver_impl}"), Some(MAPPING_DRIVER))?
                .set_decorated_service(
                    Some(&metadata_driver_impl),
                    None,
                    0,
                    InvalidBehavior::Exception,
                )?
                .set_arguments(PhpArray::list([
                    Value::from(Reference::new(format!(".{metadata_driver_impl}.inner"))),
                    Value::from(Reference::new("doctrine.id_generator_locator")),
                ]));
        }
        Ok(())
    }
}

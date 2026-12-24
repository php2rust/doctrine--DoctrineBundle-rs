//! Port of Doctrine\Bundle\DoctrineBundle\DependencyInjection\Compiler\RegisterDbalTypePass:
//! gives the connection factory the DBAL types (`doctrine.dbal.types` and the services tagged `doctrine.dbal.type`).
//!
//! `method_exists()`, `class_exists()` and `interface_exists()` look in the
//! container's class registry: they tell DBAL before 4.6, which has no type
//! provider, and Doctrine ORM before 3.8, which reads the global type
//! registry.
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project; distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle src/DependencyInjection/Compiler/RegisterDbalTypePass.php

use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use php2rs_doctrine_dbal::Configuration;
use php2rs_doctrine_dbal::types::{TypeProvider, TypeRegistry};
use symfony_dependency_injection::class_metadata::{AttributeMetadata, Reflector};
use symfony_dependency_injection::compiler::{CompilerPassInterface, ServiceLocatorTagPass};
use symfony_dependency_injection::exception::ErrorKind;
use symfony_dependency_injection::parameter_bag::ParameterBag;
use symfony_dependency_injection::{ContainerBuilder, Definition, Error, Reference, Result};

use crate::attribute::{AsDbalType, nullable};
use crate::dbal::TypeProviderGlobalFallback;

const TAG: &str = "doctrine.dbal.type";
const DBAL_CONFIGURATION: &str = "Doctrine\\DBAL\\Configuration";
const DBAL_TYPE: &str = "Doctrine\\DBAL\\Types\\Type";
const ENTITY_MANAGER_INTERFACE: &str = "Doctrine\\ORM\\EntityManagerInterface";
/// Doctrine ORM 3.8 and later has it.
const TYPE_PROVIDER_LOCATOR: &str = "Doctrine\\ORM\\Internal\\TypeProviderLocator";

/// `final class RegisterDbalTypePass implements CompilerPassInterface`.
#[derive(Debug, Clone, Copy, Default)]
pub struct RegisterDbalTypePass;

impl RegisterDbalTypePass {
    /// The class name.
    pub const CLASS: &'static str =
        "Doctrine\\Bundle\\DoctrineBundle\\DependencyInjection\\Compiler\\RegisterDbalTypePass";
}

fn string(value: &Value) -> String {
    value
        .to_php_string()
        .map_or_else(String::new, |s| s.to_string_lossy().into_owned())
}

/// `RegisterDbalTypePass::autoconfigureFromAttribute($definition, $type, $reflector)`.
///
/// # Errors
///
/// PHP's `Error` or `TypeError` for arguments that `#[AsDbalType]` does not
/// take.
pub fn autoconfigure_from_attribute(
    definition: &Definition,
    attribute: &AttributeMetadata,
    reflector: &Reflector,
) -> Result<()> {
    let AsDbalType { name, connection } = AsDbalType::from_attribute(attribute)?;
    let type_name = name.or_else(|| match reflector {
        Reflector::Class(class) => Some(class.name.clone()),
        _ => None,
    });
    definition.add_tag(
        TAG,
        php_array![
            "type_name" => nullable(type_name),
            "connection" => nullable(connection),
        ],
    );
    Ok(())
}

impl CompilerPassInterface for RegisterDbalTypePass {
    fn class(&self) -> &str {
        Self::CLASS
    }

    fn process(&mut self, container: &mut ContainerBuilder) -> Result<()> {
        // Per-connection type providers require DBAL >= 4.6.
        let registry = container.class_registry();
        let builtin_types: Vec<String> = if registry
            .class(DBAL_CONFIGURATION)
            .is_some_and(|c| registry.find_method(&c, "setTypeProvider").is_some())
        {
            register_in_type_registry(container)?;
            // A new registry only holds the built-in types
            type_classes(&TypeRegistry::new())?
        } else {
            register_in_config(container)?;
            // The global registry may also hold the types of code that ran earlier in this process
            type_classes(&*Configuration::new().get_type_provider())?
                .into_iter()
                .filter(|class| class.starts_with("Doctrine\\DBAL\\Types\\"))
                .collect()
        };

        preload_types(container, &builtin_types)
    }
}

/// The classes of the types of a provider.
fn type_classes(provider: &dyn TypeProvider) -> Result<Vec<String>> {
    provider
        .types()
        .map(|entry| match entry {
            Ok((_, dbal_type)) => Ok(dbal_type.class().to_owned()),
            Err(e) => Err(Error::new(
                ErrorKind::Other(e.class().to_owned()),
                e.message(),
            )),
        })
        .collect()
}

/// `assertServiceHasSingleTypeName($typeNamesByServiceId, $id, $typeName)`.
fn assert_service_has_single_type_name(
    type_names_by_service_id: &mut Vec<(String, String)>,
    id: &str,
    type_name: &str,
) -> Result<()> {
    if let Some((_, existing)) = type_names_by_service_id.iter().find(|(i, _)| i == id) {
        if existing != type_name {
            return Err(Error::invalid_argument(format!(
                "The DBAL type service \"{id}\" is registered under both \"{existing}\" and \"{type_name}\". The global type registry cannot hold the same instance under two names."
            )));
        }
        return Ok(());
    }

    type_names_by_service_id.push((id.to_owned(), type_name.to_owned()));
    Ok(())
}

/// `preloadTypes($container, $builtinTypes)`.
fn preload_types(container: &ContainerBuilder, builtin_types: &[String]) -> Result<()> {
    if !container.has_definition("doctrine.dbal.connection_factory") {
        return Ok(());
    }

    let factory = container.get_definition("doctrine.dbal.connection_factory")?;

    for class in builtin_types {
        factory.add_tag("container.preload", php_array!["class" => class.as_str()]);
    }
    Ok(())
}

/// `interface_exists(EntityManagerInterface::class) && ! class_exists(TypeProviderLocator::class)`:
/// Doctrine ORM before 3.8 resolves the types through the global type
/// registry.
fn orm_reads_global_registry(container: &ContainerBuilder) -> bool {
    let registry = container.class_registry();
    registry.class(ENTITY_MANAGER_INTERFACE).is_some()
        && registry.class(TYPE_PROVIDER_LOCATOR).is_none()
}

/// `$tag[$name] ?? null` of a tag.
fn tag_attribute(tag: &Value, name: &str) -> Option<String> {
    tag.as_array()?
        .get(&Key::from(name))
        .filter(|value| !value.is_null())
        .map(string)
}

/// The types of the `doctrine.dbal.types` option as inline definitions.
fn config_services(config_types: &[(Key, String)]) -> PhpArray {
    let mut services = PhpArray::new();
    for (type_name, class) in config_types {
        services.insert(
            type_name.clone(),
            Value::from(Definition::new(Some(class), PhpArray::new())),
        );
    }
    services
}

/// The types of the `doctrine.dbal.types` option: their names and their
/// classes, resolved and checked.
fn config_types(container: &ContainerBuilder) -> Result<Vec<(Key, String)>> {
    let types = container.get_parameter("doctrine.dbal.connection_factory.types")?;
    types
        .as_array()
        .into_iter()
        .flat_map(PhpArray::iter)
        .map(|(type_name, type_config)| {
            let class = type_config
                .as_array()
                .and_then(|c| c.get(&Key::from("class")))
                .map_or_else(String::new, string);
            let location = format!(
                "of the type \"{}\"",
                String::from_utf8_lossy(&type_name.bytes())
            );
            let class =
                resolve_type_class(container, container.get_parameter_bag(), &class, &location)?;
            Ok((type_name.clone(), class))
        })
        .collect()
}

/// `registerInTypeRegistry($container)`: injects a type provider with lazy
/// services into each connection (DBAL >= 4.6).
fn register_in_type_registry(container: &mut ContainerBuilder) -> Result<()> {
    if !container.has_parameter("doctrine.connections") {
        return Ok(());
    }

    // The types feed the global registry and the provider of each connection: resolve their
    // class and check it once.
    let config_types = config_types(container)?;

    let mut tagged_services: Vec<(String, Vec<Value>)> = Vec::new();
    for (id, tags) in container.find_tagged_service_ids(TAG, false)?.iter() {
        let definition = container.get_definition(id)?;

        // An abstract definition cannot be referenced by a service locator.
        if definition.is_abstract() {
            continue;
        }

        if let Some(class) = definition.class() {
            resolve_type_class(
                container,
                container.get_parameter_bag(),
                &class,
                &format!("of the service \"{id}\""),
            )?;
        }
        tagged_services.push((id.to_owned(), tags.values().cloned().collect()));
    }

    if config_types.is_empty() && tagged_services.is_empty() {
        return Ok(());
    }

    register_global_types(container, &config_types, &tagged_services)?;

    // Doctrine ORM before 3.8 resolves the types through the global type registry, which the
    // factory fills. It does not read the type provider of a connection, so injecting one
    // would only register the same types twice.
    if orm_reads_global_registry(container) {
        return Ok(());
    }

    let connections = container.get_parameter("doctrine.connections")?;
    for (name, _) in connections.as_array().into_iter().flat_map(PhpArray::iter) {
        let name = String::from_utf8_lossy(&name.bytes()).into_owned();

        // Config-based types become inline definitions in the ServiceLocator
        let mut services = config_services(&config_types);

        // Service-tagged types: global (no connection restriction) or matching this connection
        for (id, tags) in &tagged_services {
            for tag in tags {
                if tag_attribute(tag, "connection").is_some_and(|connection| connection != name) {
                    continue;
                }

                let type_name = tag_attribute(tag, "type_name").unwrap_or_else(|| id.clone());
                services.insert(type_name.as_str(), Value::from(Reference::new(id)));
            }
        }

        let provider_id = format!("doctrine.dbal.{name}_connection.type_provider");

        // The locator is keyed by type name: the provider falls back to the global registry for
        // the other names, so an override of a built-in type in the global registry applies.
        let locator = ServiceLocatorTagPass::register(container, &services, None)?;

        container.set_definition(
            &provider_id,
            Definition::new(Some(TypeProviderGlobalFallback::CLASS), php_array![locator]),
        )?;

        container
            .get_definition(&format!("doctrine.dbal.{name}_connection.configuration"))?
            .add_method_call(
                "setTypeProvider",
                php_array![Value::from(Reference::new(&provider_id))],
                false,
            )?;
    }
    Ok(())
}

/// `registerGlobalTypes($container, $configTypes, $taggedServiceIds)`:
/// gives the connection factory the types to register in the global type
/// registry.
///
/// The `doctrine.dbal.types` option always goes there, so that the code
/// calling `Type::getType()` keeps finding those types. The tagged services
/// are added for Doctrine ORM before 3.8. That registry is shared by every
/// connection, so the types apply to all of them, and two services cannot
/// provide the same type name.
fn register_global_types(
    container: &mut ContainerBuilder,
    config_types: &[(Key, String)],
    tagged_services: &[(String, Vec<Value>)],
) -> Result<()> {
    let mut services = config_services(config_types);

    // Only Doctrine ORM before 3.8 needs the tagged services in the global registry, because
    // it resolves the types there. ORM 3.8 and DBAL alone resolve them through the type
    // provider of the connection.
    if orm_reads_global_registry(container) {
        let mut service_ids: Vec<(String, &str)> = Vec::new();
        let mut type_names_by_service_id = Vec::new();
        for (id, tags) in tagged_services {
            for tag in tags {
                let type_name = tag_attribute(tag, "type_name").unwrap_or_else(|| id.clone());

                assert_service_has_single_type_name(&mut type_names_by_service_id, id, &type_name)?;

                match service_ids.iter().find(|(name, _)| *name == type_name) {
                    Some((_, existing)) if *existing != id => {
                        return Err(Error::invalid_argument(format!(
                            "The DBAL type \"{type_name}\" is registered by both \"{existing}\" and \"{id}\". The global type registry, which Doctrine ORM before 3.8 reads, cannot hold two implementations of the same type name."
                        )));
                    }
                    Some(_) => {}
                    None => service_ids.push((type_name.clone(), id)),
                }

                services.insert(type_name.as_str(), Value::from(Reference::new(id)));
            }
        }
    }

    if services.is_empty() {
        return Ok(());
    }

    let locator = ServiceLocatorTagPass::register(container, &services, None)?;
    container
        .get_definition("doctrine.dbal.connection_factory")?
        .set_argument(0, locator);
    Ok(())
}

/// `registerInConfig($container)`: the fallback for DBAL < 4.6.
fn register_in_config(container: &mut ContainerBuilder) -> Result<()> {
    let mut services = config_services(&config_types(container)?);

    let mut type_names_by_service_id = Vec::new();
    for (id, tags) in container.find_tagged_service_ids(TAG, false)?.iter() {
        let definition = container.get_definition(id)?;

        let Some(class) = definition.class().filter(|c| !c.is_empty() && c != "0") else {
            return Err(Error::invalid_argument(format!(
                "The definition of \"{id}\" must define its class."
            )));
        };

        resolve_type_class(
            container,
            container.get_parameter_bag(),
            &class,
            &format!("of the service \"{id}\""),
        )?;

        for tag in tags.values() {
            let type_name = tag_attribute(tag, "type_name").unwrap_or_else(|| id.to_owned());

            assert_service_has_single_type_name(&mut type_names_by_service_id, id, &type_name)?;

            services.insert(type_name.as_str(), Value::from(Reference::new(id)));
        }
    }

    if services.is_empty() || !container.has_definition("doctrine.dbal.connection_factory") {
        return Ok(());
    }

    let locator = ServiceLocatorTagPass::register(container, &services, None)?;
    container
        .get_definition("doctrine.dbal.connection_factory")?
        .set_argument(0, locator);
    Ok(())
}

/// `resolveTypeClass($parameterBag, $class, $location)`.
fn resolve_type_class(
    container: &ContainerBuilder,
    parameter_bag: &ParameterBag,
    class: &str,
    location: &str,
) -> Result<String> {
    let resolved_class = parameter_bag.resolve_value(&Value::from(class), &[])?;

    let registry = container.class_registry();
    let is_type = resolved_class.to_php_string().is_some_and(|resolved| {
        let resolved = resolved.to_string_lossy();
        !resolved.eq_ignore_ascii_case(DBAL_TYPE) && registry.is_a(&resolved, DBAL_TYPE)
    });
    if !is_type {
        return Err(Error::invalid_argument(format!(
            "The class \"{class}\" {location} must extend \"{DBAL_TYPE}\"."
        )));
    }

    Ok(string(&resolved_class))
}

//! Port of Doctrine\Bundle\DoctrineBundle\DependencyInjection\Compiler\RegisterDbalTypePass:
//! gives the connection factory the DBAL types (`doctrine.dbal.types` and the services tagged `doctrine.dbal.type`).
//!
//! Only DBAL before 4.6 is ported (`registerInConfig()`): with
//! `Configuration::setTypeProvider()` in the class registry the pass
//! refuses to run.
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project; distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle src/DependencyInjection/Compiler/RegisterDbalTypePass.php

use php_value::{Key, PhpArray, Value, php_array};
use php2rust_doctrine_dbal::types;
use symfony_dependency_injection::class_metadata::{AttributeMetadata, Reflector};
use symfony_dependency_injection::compiler::{
    CompilerPassInterface, ServiceLocatorTagPass, attribute_argument,
};
use symfony_dependency_injection::parameter_bag::ParameterBag;
use symfony_dependency_injection::{ContainerBuilder, Definition, Error, Reference, Result};

const TAG: &str = "doctrine.dbal.type";
const DBAL_CONFIGURATION: &str = "Doctrine\\DBAL\\Configuration";
const DBAL_TYPE: &str = "Doctrine\\DBAL\\Types\\Type";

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
/// None: the signature is that of an attribute configurator.
#[expect(
    clippy::unnecessary_wraps,
    reason = "the signature of an attribute configurator, which may fail"
)]
pub fn autoconfigure_from_attribute(
    definition: &Definition,
    attribute: &AttributeMetadata,
    reflector: &Reflector,
) -> Result<()> {
    let name = attribute_argument(attribute, 0, "name").filter(|n| !n.is_null());
    let type_name = match (name, reflector) {
        (Some(name), _) => name,
        (None, Reflector::Class(class)) => Value::from(class.name.as_str()),
        (None, _) => Value::Null,
    };
    definition.add_tag(
        TAG,
        php_array![
            "type_name" => type_name,
            "connection" => attribute_argument(attribute, 1, "connection").unwrap_or(Value::Null),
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
        if registry
            .class(DBAL_CONFIGURATION)
            .is_some_and(|c| registry.find_method(&c, "setTypeProvider").is_some())
        {
            return Err(Error::logic(
                "RegisterDbalTypePass::registerInTypeRegistry() (DBAL 4.6) is not ported.",
            ));
        }
        register_in_config(container)?;
        // The global registry may also hold the types of code that ran earlier in this process
        let builtin_types: Vec<String> = types::get_types_map()
            .into_iter()
            .map(|(_, class)| class)
            .filter(|class| class.starts_with("Doctrine\\DBAL\\Types\\"))
            .collect();

        preload_types(container, &builtin_types)
    }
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

/// `registerInConfig($container)`.
fn register_in_config(container: &mut ContainerBuilder) -> Result<()> {
    let config_types = container.get_parameter("doctrine.dbal.connection_factory.types")?;

    let mut services = PhpArray::new();
    for (type_name, type_config) in config_types.as_array().into_iter().flat_map(PhpArray::iter) {
        let class = type_config
            .as_array()
            .and_then(|c| c.get(&Key::from("class")))
            .map_or_else(String::new, string);
        let type_name_string = String::from_utf8_lossy(&type_name.bytes()).into_owned();
        let class = resolve_type_class(
            container,
            container.get_parameter_bag(),
            &class,
            &format!("of the type \"{type_name_string}\""),
        )?;

        services.insert(
            type_name.clone(),
            Value::from(Definition::new(Some(&class), PhpArray::new())),
        );
    }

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
            let type_name = tag
                .as_array()
                .and_then(|t| t.get(&Key::from("type_name")))
                .filter(|t| !t.is_null())
                .map_or_else(|| id.to_owned(), string);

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

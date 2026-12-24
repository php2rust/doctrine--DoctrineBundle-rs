//! Port of Doctrine\Bundle\DoctrineBundle\DependencyInjection\Compiler\EntityListenerPass:
//! registers the services tagged `doctrine.orm.entity_listener` with the entity listener resolvers.
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project; distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle src/DependencyInjection/Compiler/EntityListenerPass.php

use std::cmp::Reverse;

use php2rs_compatibility_tools::value::{Key, PhpArray, Value, ops};
use symfony_dependency_injection::compiler::{CompilerPassInterface, ServiceLocatorTagPass};
use symfony_dependency_injection::{ContainerBuilder, Definition, Error, Reference, Result};

const ENTITY_LISTENER_SERVICE_RESOLVER: &str =
    "Doctrine\\Bundle\\DoctrineBundle\\Mapping\\EntityListenerServiceResolver";
const CONTAINER_ENTITY_LISTENER_RESOLVER: &str =
    "Doctrine\\Bundle\\DoctrineBundle\\Mapping\\ContainerEntityListenerResolver";

/// `final class EntityListenerPass implements CompilerPassInterface`.
#[derive(Debug, Clone, Copy, Default)]
pub struct EntityListenerPass;

impl EntityListenerPass {
    /// The class name.
    pub const CLASS: &'static str =
        "Doctrine\\Bundle\\DoctrineBundle\\DependencyInjection\\Compiler\\EntityListenerPass";
}

/// `$attributes[$key] ?? null`.
fn attribute<'a>(attributes: &'a PhpArray, key: &str) -> Option<&'a Value> {
    attributes.get(&Key::from(key)).filter(|v| !v.is_null())
}

fn string(value: &Value) -> String {
    value
        .to_php_string()
        .map_or_else(String::new, |s| s.to_string_lossy().into_owned())
}

/// `method_exists($class, $method)` through the class registry.
fn method_exists(container: &ContainerBuilder, class: &str, method: &str) -> bool {
    let registry = container.class_registry();
    registry
        .class(class)
        .is_some_and(|c| registry.find_method(&c, method).is_some())
}

impl CompilerPassInterface for EntityListenerPass {
    fn class(&self) -> &str {
        Self::CLASS
    }

    fn process(&mut self, container: &mut ContainerBuilder) -> Result<()> {
        let mut lazy_service_references_by_resolver: Vec<(String, PhpArray)> = Vec::new();

        let mut service_tags: Vec<(String, PhpArray)> = Vec::new();
        for (id, tags) in container
            .find_tagged_service_ids("doctrine.orm.entity_listener", true)?
            .iter()
        {
            for attributes in tags.values() {
                service_tags.push((
                    id.to_owned(),
                    attributes.as_array().cloned().unwrap_or_default(),
                ));
            }
        }

        let priority =
            |attributes: &PhpArray| attribute(attributes, "priority").map_or(0, ops::to_int);
        service_tags.sort_by_key(|(_, attributes)| Reverse(priority(attributes)));

        for (id, attributes) in service_tags {
            let name = match attribute(&attributes, "entity_manager") {
                Some(name) => string(name),
                None => string(&container.get_parameter("doctrine.default_entity_manager")?),
            };
            let entity_manager = format!("doctrine.orm.{name}_entity_manager");

            if !container.has_definition(&entity_manager) {
                continue;
            }

            let resolver_id = format!("doctrine.orm.{name}_entity_listener_resolver");

            if !container.has(&resolver_id) {
                continue;
            }

            let resolver = container.find_definition(&resolver_id)?;
            resolver.set_public(true);

            if attribute(&attributes, "entity").is_some() {
                let listener = container.find_definition(&id)?;
                let class = concrete_definition_class(&listener, container, &id)?;
                attach_to_listener(container, &name, &class, &attributes)?;
            }

            let resolver_class = resolver_class(&resolver, container, &resolver_id)?;
            let resolver_supports_lazy_listeners = container
                .class_registry()
                .is_a(&resolver_class, ENTITY_LISTENER_SERVICE_RESOLVER);

            let lazy_by_attribute = attribute(&attributes, "lazy").is_some_and(Value::is_truthy);
            if lazy_by_attribute && !resolver_supports_lazy_listeners {
                return Err(Error::invalid_argument(format!(
                    "Lazy-loaded entity listeners can only be resolved by a resolver implementing {ENTITY_LISTENER_SERVICE_RESOLVER}."
                )));
            }

            if (attribute(&attributes, "lazy").is_none() && resolver_supports_lazy_listeners)
                || lazy_by_attribute
            {
                let listener = container.find_definition(&id)?;

                resolver.add_method_call(
                    "registerService",
                    PhpArray::list([
                        Value::from(concrete_definition_class(&listener, container, &id)?),
                        Value::from(id.as_str()),
                    ]),
                    false,
                )?;

                // if the resolver uses the default class we will use a service locator for all listeners
                if resolver_class == CONTAINER_ENTITY_LISTENER_RESOLVER {
                    let reference = Value::from(Reference::new(id.as_str()));
                    if let Some((_, refs)) = lazy_service_references_by_resolver
                        .iter_mut()
                        .find(|(r, _)| *r == resolver_id)
                    {
                        refs.insert(id.as_str(), reference);
                    } else {
                        let mut refs = PhpArray::new();
                        refs.insert(id.as_str(), reference);
                        lazy_service_references_by_resolver.push((resolver_id, refs));
                    }
                } else {
                    listener.set_public(true);
                }
            } else {
                resolver.add_method_call(
                    "register",
                    PhpArray::list([Value::from(Reference::new(id.as_str()))]),
                    false,
                )?;
            }
        }

        for (resolver_id, listener_references) in lazy_service_references_by_resolver {
            let locator = ServiceLocatorTagPass::register(container, &listener_references, None)?;
            container
                .find_definition(&resolver_id)?
                .set_argument(0, locator);
        }
        Ok(())
    }
}

/// `attachToListener($container, $name, $class, $attributes)`.
fn attach_to_listener(
    container: &ContainerBuilder,
    name: &str,
    class: &str,
    attributes: &PhpArray,
) -> Result<()> {
    let listener_id = format!("doctrine.orm.{name}_listeners.attach_entity_listeners");

    if !container.has(&listener_id) {
        return Ok(());
    }

    let mut args = PhpArray::list([
        attribute(attributes, "entity")
            .cloned()
            .unwrap_or(Value::Null),
        Value::from(class),
        attribute(attributes, "event")
            .cloned()
            .unwrap_or(Value::Null),
    ]);

    if let Some(method) = attribute(attributes, "method") {
        let _ = args.push(method.clone());
    } else if let Some(event) = attribute(attributes, "event")
        && !method_exists(container, class, &string(event))
        && method_exists(container, class, "__invoke")
    {
        let _ = args.push(Value::from("__invoke"));
    }

    container
        .find_definition(&listener_id)?
        .add_method_call("addEntityListener", args, false)?;
    Ok(())
}

/// `getResolverClass($resolver, $container, $id)`.
fn resolver_class(resolver: &Definition, container: &ContainerBuilder, id: &str) -> Result<String> {
    let resolver_class = concrete_definition_class(resolver, container, id)?;

    if resolver_class.starts_with('%') {
        // resolve container parameter first
        let parameter_value = container
            .get_parameter_bag()
            .resolve_value(&Value::from(resolver_class.as_str()), &[])?;
        return Ok(string(&parameter_value));
    }

    Ok(resolver_class)
}

/// `getConcreteDefinitionClass($definition, $container, $id)`.
fn concrete_definition_class(
    definition: &Definition,
    container: &ContainerBuilder,
    id: &str,
) -> Result<String> {
    if let Some(class) = definition.class().filter(|c| !c.is_empty() && c != "0") {
        return Ok(class);
    }

    let mut definition = definition.clone();
    while let Some(parent) = definition.parent() {
        definition = container.find_definition(&parent)?;

        if let Some(class) = definition.class().filter(|c| !c.is_empty() && c != "0") {
            return Ok(class);
        }
    }

    Err(Error::invalid_argument(format!(
        "The service \"{id}\" must define its class."
    )))
}

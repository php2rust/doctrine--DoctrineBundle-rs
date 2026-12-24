//! Port of Doctrine\Bundle\DoctrineBundle\DependencyInjection\Compiler\MiddlewaresPass:
//! the DBAL middlewares of each connection, by priority.
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project; distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle src/DependencyInjection/Compiler/MiddlewaresPass.php

use php2rs_compatibility_tools::value::{Key, PhpArray, Value, ops};
use symfony_dependency_injection::compiler::CompilerPassInterface;
use symfony_dependency_injection::{ContainerBuilder, Definition, Reference, Result};

const CONNECTION_NAME_AWARE_INTERFACE: &str =
    "Doctrine\\Bundle\\DoctrineBundle\\Middleware\\ConnectionNameAwareInterface";

/// `final class MiddlewaresPass implements CompilerPassInterface`.
#[derive(Debug, Clone, Copy, Default)]
pub struct MiddlewaresPass;

impl MiddlewaresPass {
    /// The class name.
    pub const CLASS: &'static str =
        "Doctrine\\Bundle\\DoctrineBundle\\DependencyInjection\\Compiler\\MiddlewaresPass";
}

impl CompilerPassInterface for MiddlewaresPass {
    fn class(&self) -> &str {
        Self::CLASS
    }

    fn process(&mut self, container: &mut ContainerBuilder) -> Result<()> {
        if !container.has_parameter("doctrine.connections") {
            return Ok(());
        }

        let mut middleware_abstract_defs: Vec<(String, Definition)> = Vec::new();
        // id => connection => priority
        let mut middleware_connections: Vec<(String, PhpArray)> = Vec::new();
        let mut middleware_priorities: Vec<(String, Value)> = Vec::new();
        for (id, tags) in container
            .find_tagged_service_ids("doctrine.middleware", false)?
            .iter()
        {
            middleware_abstract_defs.push((id.to_owned(), container.get_definition(id)?));
            // When a def has doctrine.middleware tags with connection attributes equal to connection names
            // registration of this middleware is limited to the connections with these names
            for tag in tags.values() {
                let tag = tag.as_array().cloned().unwrap_or_default();
                let priority = tag
                    .get(&Key::from("priority"))
                    .filter(|p| !p.is_null())
                    .cloned();
                let Some(connection) = tag.get(&Key::from("connection")).filter(|c| !c.is_null())
                else {
                    if let Some(priority) = priority
                        && !middleware_priorities.iter().any(|(i, _)| i == id)
                    {
                        middleware_priorities.push((id.to_owned(), priority));
                    }

                    continue;
                };

                let connection = Key::from_value(connection).unwrap_or_else(|| Key::from(""));
                let priority = priority.unwrap_or(Value::Null);
                if let Some((_, connections)) =
                    middleware_connections.iter_mut().find(|(i, _)| i == id)
                {
                    connections.insert(connection, priority);
                } else {
                    let mut connections = PhpArray::new();
                    connections.insert(connection, priority);
                    middleware_connections.push((id.to_owned(), connections));
                }
            }
        }

        let connections = container.get_parameter("doctrine.connections")?;
        for name in connections.as_array().into_iter().flat_map(PhpArray::keys) {
            let name_string = String::from_utf8_lossy(&name.bytes()).into_owned();
            // [priority, position, reference]
            let mut middleware_refs: Vec<(i64, i64, Value)> = Vec::new();
            let mut i = 0;
            for (id, abstract_def) in &middleware_abstract_defs {
                let limited = middleware_connections
                    .iter()
                    .find(|(c, _)| c == id)
                    .map(|(_, c)| c);
                if limited.is_some_and(|c| !c.contains_key(name)) {
                    continue;
                }

                let child_id = format!("{id}.{name_string}");
                let child = Definition::child(id);
                child
                    .set_tags(abstract_def.tags())
                    .clear_tag("doctrine.middleware")
                    .set_autoconfigured(abstract_def.is_autoconfigured())
                    .set_autowired(abstract_def.is_autowired());
                let child_def = container.set_definition(&child_id, child)?;
                i += 1;

                // $middlewareConnections[$id][$name] ?? $middlewarePriorities[$id] ?? 0
                let priority = limited
                    .and_then(|c| c.get(name))
                    .filter(|p| !p.is_null())
                    .or_else(|| {
                        middleware_priorities
                            .iter()
                            .find(|(p, _)| p == id)
                            .map(|(_, priority)| priority)
                    })
                    .map_or(0, ops::to_int);
                middleware_refs.push((priority, i, Value::from(Reference::new(child_id.as_str()))));

                let Some(class) = abstract_def.class() else {
                    continue;
                };
                let registry = container.class_registry();
                if class == CONNECTION_NAME_AWARE_INTERFACE
                    || !registry.is_a(&class, CONNECTION_NAME_AWARE_INTERFACE)
                {
                    continue;
                }

                child_def.add_method_call(
                    "setConnectionName",
                    PhpArray::list([name.to_value()]),
                    false,
                )?;
            }

            middleware_refs.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
            let middleware_refs = PhpArray::list(middleware_refs.into_iter().map(|(_, _, r)| r));

            container
                .get_definition(&format!(
                    "doctrine.dbal.{name_string}_connection.configuration"
                ))?
                .add_method_call(
                    "setMiddlewares",
                    PhpArray::list([Value::from(middleware_refs)]),
                    false,
                )?;
        }
        Ok(())
    }
}

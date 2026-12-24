//! Port of Doctrine\Bundle\DoctrineBundle\DependencyInjection\Compiler\DecoratedEntityManagersPass:
//! gives the registry the inner service of each decorated entity manager.
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project; distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle src/DependencyInjection/Compiler/DecoratedEntityManagersPass.php

use php2rs_compatibility_tools::value::{Key, PhpArray, Value};
use symfony_dependency_injection::compiler::CompilerPassInterface;
use symfony_dependency_injection::{ContainerBuilder, Definition, Result};

/// `final class DecoratedEntityManagersPass implements CompilerPassInterface`.
#[derive(Debug, Clone, Copy, Default)]
pub struct DecoratedEntityManagersPass;

impl DecoratedEntityManagersPass {
    /// The class name.
    pub const CLASS: &'static str = "Doctrine\\Bundle\\DoctrineBundle\\DependencyInjection\\Compiler\\DecoratedEntityManagersPass";
}

impl CompilerPassInterface for DecoratedEntityManagersPass {
    fn class(&self) -> &str {
        Self::CLASS
    }

    fn process(&mut self, container: &mut ContainerBuilder) -> Result<()> {
        if !container.has_parameter("doctrine.entity_managers")
            || !container.has_definition("doctrine")
        {
            return Ok(());
        }

        let mut decorated_managers = PhpArray::new();

        let entity_managers = container.get_parameter("doctrine.entity_managers")?;
        for id in entity_managers
            .as_array()
            .into_iter()
            .flat_map(PhpArray::values)
        {
            let id = id
                .to_php_string()
                .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
            let Some(definition_id) = find_definition_id(container, &id)? else {
                continue;
            };

            let Some(inner_id) =
                find_innermost_id(container, &container.get_definition(&definition_id)?)?
            else {
                continue;
            };

            container.get_definition(&inner_id)?.set_public(true);

            decorated_managers.insert(id.as_str(), Value::from(inner_id));
        }

        if decorated_managers.is_empty() {
            return Ok(());
        }

        container
            .get_definition("doctrine")?
            .set_argument(6, Value::from(decorated_managers));
        Ok(())
    }
}

/// `findInnermostId($container, $definition)`.
fn find_innermost_id(
    container: &ContainerBuilder,
    definition: &Definition,
) -> Result<Option<String>> {
    let inner_id = definition
        .tag("container.decorator")
        .get(&Key::Int(0))
        .and_then(Value::as_array)
        .and_then(|t| t.get(&Key::from("inner")))
        .filter(|v| !v.is_null())
        .and_then(Value::to_php_string)
        .map(|s| s.to_string_lossy().into_owned());

    let Some(inner_id) = inner_id else {
        return Ok(None);
    };

    // The inner service can have been decorated in turn, making its id an alias
    let Some(inner_id) = find_definition_id(container, &inner_id)? else {
        return Ok(None);
    };

    // The inner service can itself be a decorator, the entity manager is at the end of the chain
    Ok(Some(
        find_innermost_id(container, &container.get_definition(&inner_id)?)?.unwrap_or(inner_id),
    ))
}

/// `findDefinitionId($container, $id)`.
fn find_definition_id(container: &ContainerBuilder, id: &str) -> Result<Option<String>> {
    let mut id = id.to_owned();
    while container.has_alias(&id) {
        id = container.get_alias(&id)?.to_string();
    }

    Ok(container.has_definition(&id).then_some(id))
}

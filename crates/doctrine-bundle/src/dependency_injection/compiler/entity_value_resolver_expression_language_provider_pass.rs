//! Port of Doctrine\Bundle\DoctrineBundle\DependencyInjection\Compiler\EntityValueResolverExpressionLanguageProviderPass:
//! registers the expression language providers of the entity value resolver.
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project; distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle src/DependencyInjection/Compiler/EntityValueResolverExpressionLanguageProviderPass.php

use php2rs_compatibility_tools::value::{PhpArray, Value};
use symfony_dependency_injection::compiler::CompilerPassInterface;
use symfony_dependency_injection::{ContainerBuilder, Reference, Result};

/// `EXPRESSION_LANGUAGE_PROVIDER_TAG`.
pub const EXPRESSION_LANGUAGE_PROVIDER_TAG: &str =
    "doctrine.orm.entity_value_resolver.expression_language_provider";

const EXPRESSION_LANGUAGE_SERVICE: &str = "doctrine.orm.entity_value_resolver.expression_language";

const SECURITY_PROVIDER_SERVICE: &str = "security.expression_language_provider";

/// `final class EntityValueResolverExpressionLanguageProviderPass`.
#[derive(Debug, Clone, Copy, Default)]
pub struct EntityValueResolverExpressionLanguageProviderPass;

impl EntityValueResolverExpressionLanguageProviderPass {
    /// The class name.
    pub const CLASS: &'static str = "Doctrine\\Bundle\\DoctrineBundle\\DependencyInjection\\Compiler\\EntityValueResolverExpressionLanguageProviderPass";
}

impl CompilerPassInterface for EntityValueResolverExpressionLanguageProviderPass {
    fn class(&self) -> &str {
        Self::CLASS
    }

    fn process(&mut self, container: &mut ContainerBuilder) -> Result<()> {
        // The service is removed by the extension when the ExpressionLanguage
        // component is not installed, in which case expressions cannot be used.
        if !container.has_definition(EXPRESSION_LANGUAGE_SERVICE) {
            return Ok(());
        }

        let definition = container.get_definition(EXPRESSION_LANGUAGE_SERVICE)?;

        if container.has(SECURITY_PROVIDER_SERVICE) {
            definition.add_method_call(
                "registerProvider",
                PhpArray::list([Value::from(Reference::new(SECURITY_PROVIDER_SERVICE))]),
                false,
            )?;
        }

        let tagged = container.find_tagged_service_ids(EXPRESSION_LANGUAGE_PROVIDER_TAG, true)?;
        for (id, _) in tagged.iter() {
            definition.add_method_call(
                "registerProvider",
                PhpArray::list([Value::from(Reference::new(id))]),
                false,
            )?;
        }
        Ok(())
    }
}

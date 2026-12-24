//! Port of Doctrine\Bundle\DoctrineBundle\Dbal\TypeProviderGlobalFallback:
//! the types that the container gives a connection, and the global type
//! registry for every other name.
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project; distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle src/Dbal/TypeProviderGlobalFallback.php

#![expect(
    clippy::disallowed_types,
    reason = "the types and their locator are shared (Arc), as PHP shares objects"
)]

use std::sync::{Arc, LazyLock};

use php2rs_compatibility_tools::value::{Thrown, Value};
use php2rs_doctrine_dbal::Configuration;
use php2rs_doctrine_dbal::schema::TypeObject;
use php2rs_doctrine_dbal::types::{Type, TypeIterator, TypeProvider, TypesException};
use symfony_dependency_injection::service_locator::ServiceLocator;

/// `TypeProviderGlobalFallback::$globalFallback`.
///
/// The default provider of a DBAL `Configuration` is the global type
/// registry, which is the instance that `Type::addType()` and
/// `Type::getType()` use. Reading it this way does not trigger the
/// deprecation of `Type::getTypeRegistry()`.
static GLOBAL_FALLBACK: LazyLock<Arc<dyn TypeProvider>> =
    LazyLock::new(|| Configuration::new().get_type_provider());

/// `final class TypeProviderGlobalFallback implements TypeProvider, IteratorAggregate`.
///
/// A connection that has its own type provider does not read the global
/// type registry anymore, so the fallback keeps those types available, for
/// example a type registered by another bundle or by the application
/// itself.
///
/// Only the types of the connection take precedence: a registry also knows
/// the built-in types, so querying one first would hide a built-in type
/// overridden with `Type::overrideType()`.
#[derive(Debug, Clone)]
pub struct TypeProviderGlobalFallback {
    services: Arc<ServiceLocator>,
}

impl TypeProviderGlobalFallback {
    /// The class name.
    pub const CLASS: &'static str =
        "Doctrine\\Bundle\\DoctrineBundle\\Dbal\\TypeProviderGlobalFallback";

    /// `new TypeProviderGlobalFallback($services)`.
    #[must_use]
    pub const fn new(services: Arc<ServiceLocator>) -> Self {
        Self { services }
    }

    /// `$this->services->get($name)`.
    fn service(&self, name: &str) -> Result<Arc<dyn Type>, TypesException> {
        let service: Value = self
            .services
            .get(name)
            .map_err(|e| TypesException::Thrown(Thrown::new(e.class(), e.message(), e.code())))?;
        TypeObject::of(&service).cloned().ok_or_else(|| {
            TypesException::Thrown(Thrown::new(
                "TypeError",
                format!(
                    "{}::get(): Return value must be of type Doctrine\\DBAL\\Types\\Type, {} returned",
                    Self::CLASS,
                    service.debug_type()
                ),
                0,
            ))
        })
    }
}

impl TypeProvider for TypeProviderGlobalFallback {
    fn get(&self, name: &str) -> Result<Arc<dyn Type>, TypesException> {
        if self.services.has(name) {
            return self.service(name);
        }

        GLOBAL_FALLBACK.get(name)
    }

    fn has(&self, name: &str) -> bool {
        self.services.has(name) || GLOBAL_FALLBACK.has(name)
    }

    fn types(&self) -> TypeIterator<'_> {
        let services = self
            .services
            .get_provided_services()
            .into_iter()
            .map(|(name, _)| self.service(&name).map(|dbal_type| (name, dbal_type)));
        let global = GLOBAL_FALLBACK
            .types()
            .filter(|entry| !matches!(entry, Ok((name, _)) if self.services.has(name)));

        Box::new(services.chain(global))
    }
}

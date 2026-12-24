//! Port of `Doctrine\Bundle\DoctrineBundle\Attribute\AsMiddleware`:
//! registers a DBAL driver middleware.
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project; distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle src/Attribute/AsMiddleware.php

use php2rs_compatibility_tools::value::PhpArray;
use symfony_dependency_injection::Result;
use symfony_dependency_injection::class_metadata::AttributeMetadata;

use super::Arguments;

/// `#[AsMiddleware]`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AsMiddleware {
    /// The connections of the middleware; every connection when empty.
    pub connections: PhpArray,
    /// The priority of the middleware.
    pub priority: Option<i64>,
}

impl AsMiddleware {
    /// `AsMiddleware::class`.
    pub const CLASS: &'static str = "Doctrine\\Bundle\\DoctrineBundle\\Attribute\\AsMiddleware";

    /// `new AsMiddleware(...$arguments)`, as
    /// `\ReflectionAttribute::newInstance()` runs it.
    ///
    /// # Errors
    ///
    /// PHP's `Error`, `ArgumentCountError` or `TypeError` for arguments
    /// the constructor does not take.
    pub fn from_attribute(attribute: &AttributeMetadata) -> Result<Self> {
        let arguments = Arguments::bind(Self::CLASS, ["connections", "priority"], attribute)?;
        Ok(Self {
            connections: arguments.array(0)?,
            priority: arguments.nullable_int(1)?,
        })
    }
}

//! Port of `Doctrine\Bundle\DoctrineBundle\Attribute\AsDbalType`:
//! registers a DBAL type service.
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project; distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle src/Attribute/AsDbalType.php

use symfony_dependency_injection::Result;
use symfony_dependency_injection::class_metadata::AttributeMetadata;

use super::Arguments;

/// `#[AsDbalType]`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AsDbalType {
    /// The DBAL type name used in column mappings; the class of the type
    /// when `None`.
    pub name: Option<String>,
    /// The connection to restrict the type to; every connection when
    /// `None`.
    pub connection: Option<String>,
}

impl AsDbalType {
    /// `AsDbalType::class`.
    pub const CLASS: &'static str = "Doctrine\\Bundle\\DoctrineBundle\\Attribute\\AsDbalType";

    /// `new AsDbalType(...$arguments)`, as
    /// `\ReflectionAttribute::newInstance()` runs it.
    ///
    /// # Errors
    ///
    /// PHP's `Error`, `ArgumentCountError` or `TypeError` for arguments
    /// the constructor does not take.
    pub fn from_attribute(attribute: &AttributeMetadata) -> Result<Self> {
        let arguments = Arguments::bind(Self::CLASS, ["name", "connection"], attribute)?;
        Ok(Self {
            name: arguments.nullable_string(0)?,
            connection: arguments.nullable_string(1)?,
        })
    }
}

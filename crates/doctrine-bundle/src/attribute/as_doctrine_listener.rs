//! Port of `Doctrine\Bundle\DoctrineBundle\Attribute\AsDoctrineListener`:
//! registers a Doctrine event listener.
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project; distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle src/Attribute/AsDoctrineListener.php

use php2rs_compatibility_tools::value::Value;
use symfony_dependency_injection::Result;
use symfony_dependency_injection::class_metadata::AttributeMetadata;

use super::Arguments;

/// `#[AsDoctrineListener]`.
#[derive(Debug, Clone, PartialEq)]
pub struct AsDoctrineListener {
    /// The event to listen to.
    pub event: String,
    /// The priority of the listener.
    pub priority: Option<i64>,
    /// The connection to listen on; every connection when `None`.
    pub connection: Option<String>,
    /// The listeners to run before, as service ids or classes: a string,
    /// a list or null; requires symfony/doctrine-bridge 8.2.
    pub before: Value,
    /// The listeners to run after, like `before`.
    pub after: Value,
}

impl AsDoctrineListener {
    /// `AsDoctrineListener::class`.
    pub const CLASS: &'static str =
        "Doctrine\\Bundle\\DoctrineBundle\\Attribute\\AsDoctrineListener";

    /// `new AsDoctrineListener(...$arguments)`, as
    /// `\ReflectionAttribute::newInstance()` runs it.
    ///
    /// # Errors
    ///
    /// PHP's `Error`, `ArgumentCountError` or `TypeError` for arguments
    /// the constructor does not take.
    pub fn from_attribute(attribute: &AttributeMetadata) -> Result<Self> {
        let arguments = Arguments::bind(
            Self::CLASS,
            ["event", "priority", "connection", "before", "after"],
            attribute,
        )?;
        Ok(Self {
            event: arguments.string(0)?,
            priority: arguments.nullable_int(1)?,
            connection: arguments.nullable_string(2)?,
            before: arguments.string_or_array(3)?,
            after: arguments.string_or_array(4)?,
        })
    }
}

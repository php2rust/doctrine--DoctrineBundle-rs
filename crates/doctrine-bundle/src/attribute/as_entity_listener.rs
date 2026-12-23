//! Port of `Doctrine\Bundle\DoctrineBundle\Attribute\AsEntityListener`:
//! registers an entity listener.
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project; distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle src/Attribute/AsEntityListener.php

use symfony_dependency_injection::Result;
use symfony_dependency_injection::class_metadata::AttributeMetadata;

use super::Arguments;

/// `#[AsEntityListener]`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AsEntityListener {
    /// The event to listen to.
    pub event: Option<String>,
    /// The method to call.
    pub method: Option<String>,
    /// Whether the listener is loaded when it is first needed.
    pub lazy: Option<bool>,
    /// The entity manager of the entity.
    pub entity_manager: Option<String>,
    /// The entity to listen to.
    pub entity: Option<String>,
    /// The priority of the listener.
    pub priority: Option<i64>,
}

impl AsEntityListener {
    /// `AsEntityListener::class`.
    pub const CLASS: &'static str = "Doctrine\\Bundle\\DoctrineBundle\\Attribute\\AsEntityListener";

    /// `new AsEntityListener(...$arguments)`, as
    /// `\ReflectionAttribute::newInstance()` runs it.
    ///
    /// # Errors
    ///
    /// PHP's `Error`, `ArgumentCountError` or `TypeError` for arguments
    /// the constructor does not take.
    pub fn from_attribute(attribute: &AttributeMetadata) -> Result<Self> {
        let arguments = Arguments::bind(
            Self::CLASS,
            [
                "event",
                "method",
                "lazy",
                "entityManager",
                "entity",
                "priority",
            ],
            attribute,
        )?;
        Ok(Self {
            event: arguments.nullable_string(0)?,
            method: arguments.nullable_string(1)?,
            lazy: arguments.nullable_bool(2)?,
            entity_manager: arguments.nullable_string(3)?,
            entity: arguments.nullable_string(4)?,
            priority: arguments.nullable_int(5)?,
        })
    }
}

//! Port of `DoctrineBundle`'s `DoctrineExtractor`: the bridge's extractor
//! that skips unmapped classes while the entity manager is still lazy
//! (the ORM's lazy ghost, or a lazy proxy).
//!
//! Upstream: doctrine/doctrine-bundle src/PropertyInfo/DoctrineExtractor.php

#![expect(
    clippy::disallowed_types,
    reason = "services are shared by the container and the services that get them (Arc), as PHP shares objects"
)]

use std::sync::{Arc, OnceLock};

use php2rs_compatibility_tools::value::Value;
use php2rs_doctrine_orm::mapping::attributes::{MappingAttribute, class_attributes};
use php2rs_doctrine_persistence::mapping::driver::MappingDriver;
use php2rs_doctrine_persistence::php_reflection::class_exists;
use symfony_dependency_injection::service_object::initialize_lazy_object;
use symfony_doctrine_bridge::container_aware_event_manager::ContainerAwareEventManager;
use symfony_doctrine_bridge::form::values::ObjectManagerObject;
use symfony_doctrine_bridge::property_info::DoctrineExtractor as BaseDoctrineExtractor;
use symfony_property_info::{
    Context, PropertyAccessExtractor, PropertyListExtractor, PropertyTypeExtractor,
};
use symfony_type_info::{Exception, Type};

use super::orm::is_uninitialized_lazy_object;

/// `Doctrine\Bundle\DoctrineBundle\PropertyInfo\DoctrineExtractor`.
pub const CLASS: &str = "Doctrine\\Bundle\\DoctrineBundle\\PropertyInfo\\DoctrineExtractor";

/// `Doctrine\Persistence\Proxy::MARKER`.
const PROXY_MARKER: &str = "__CG__";

/// `Doctrine\ORM\Events::onClassMetadataNotFound`.
const ON_CLASS_METADATA_NOT_FOUND: &str = "onClassMetadataNotFound";

/// The bundle's extractor.
pub struct DoctrineExtractor {
    entity_manager: Value,
    event_manager: Arc<ContainerAwareEventManager>,
    metadata_driver: Option<Arc<dyn MappingDriver>>,
    /// The bridge's extractor, made with the real manager on first use.
    parent: OnceLock<Option<BaseDoctrineExtractor>>,
}

impl DoctrineExtractor {
    /// `new DoctrineExtractor($entityManager, $eventManager, $metadataDriver)`.
    #[must_use]
    pub fn new(
        entity_manager: Value,
        event_manager: Arc<ContainerAwareEventManager>,
        metadata_driver: Option<Arc<dyn MappingDriver>>,
    ) -> Self {
        Self {
            entity_manager,
            event_manager,
            metadata_driver,
            parent: OnceLock::new(),
        }
    }

    /// The bridge's extractor (`parent::`), which initializes the entity
    /// manager.
    fn parent(&self) -> Option<&BaseDoctrineExtractor> {
        self.parent
            .get_or_init(|| {
                let manager = initialize_lazy_object(&self.entity_manager).ok()?;
                ObjectManagerObject::entity_manager_of(&manager).map(BaseDoctrineExtractor::new)
            })
            .as_ref()
    }

    /// `isUnmapped($class)`.
    fn is_unmapped(&self, class: &str) -> bool {
        let Some(metadata_driver) = &self.metadata_driver else {
            return false;
        };
        if !is_uninitialized_lazy_object(&self.entity_manager) {
            return false;
        }

        let class = class.trim_start_matches('\\');
        // Proxy class names and onClassMetadataNotFound listeners can
        // resolve to mapped classes.
        if class.contains(&format!("\\{PROXY_MARKER}\\"))
            || self
                .event_manager
                .try_has_listeners(ON_CLASS_METADATA_NOT_FOUND)
                .unwrap_or_default()
        {
            return false;
        }

        if !class_exists(class) {
            return true;
        }

        // Embeddables are transient for metadata drivers, yet they have
        // metadata.
        metadata_driver.is_transient(class).unwrap_or_default()
            && !class_attributes(class)
                .iter()
                .any(|attribute| matches!(attribute, MappingAttribute::Embeddable(_)))
    }
}

impl PropertyListExtractor for DoctrineExtractor {
    fn get_properties(
        &self,
        class: &str,
        context: &Context,
    ) -> Result<Option<Vec<String>>, Exception> {
        if self.is_unmapped(class) {
            return Ok(None);
        }
        self.parent()
            .map_or(Ok(None), |parent| parent.get_properties(class, context))
    }
}

impl PropertyTypeExtractor for DoctrineExtractor {
    fn get_type(
        &self,
        class: &str,
        property: &str,
        context: &Context,
    ) -> Result<Option<Type>, Exception> {
        if self.is_unmapped(class) {
            return Ok(None);
        }
        self.parent()
            .map_or(Ok(None), |parent| parent.get_type(class, property, context))
    }
}

impl PropertyAccessExtractor for DoctrineExtractor {
    fn is_readable(&self, _: &str, _: &str, _: &Context) -> Result<Option<bool>, Exception> {
        Ok(None)
    }

    fn is_writable(
        &self,
        class: &str,
        property: &str,
        context: &Context,
    ) -> Result<Option<bool>, Exception> {
        if self.is_unmapped(class) {
            return Ok(None);
        }
        self.parent().map_or(Ok(None), |parent| {
            parent.is_writable(class, property, context)
        })
    }
}

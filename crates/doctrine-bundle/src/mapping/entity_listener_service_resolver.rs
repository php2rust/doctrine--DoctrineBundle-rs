//! Port of Doctrine\Bundle\DoctrineBundle\Mapping\EntityListenerServiceResolver:
//! an entity listener resolver that also resolves listener services.
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project;
//! distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle src/Mapping/EntityListenerServiceResolver.php

use php2rust_doctrine_orm::mapping::entity_listener_resolver::EntityListenerResolver;

/// `interface EntityListenerServiceResolver extends EntityListenerResolver`.
pub trait EntityListenerServiceResolver: EntityListenerResolver {
    /// `registerService($className, $serviceId)`.
    fn register_service(&self, class_name: &str, service_id: &str);
}

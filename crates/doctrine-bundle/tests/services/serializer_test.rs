//! The denormalizer of Doctrine collections, which the serializer's
//! `config/serializer.php` declares when its class exists.
//!
//! Upstream: none

#![expect(
    clippy::disallowed_types,
    reason = "the container shares its class registry (Arc)"
)]

use std::sync::Arc;

use php2rs_doctrine_doctrinebundle::services::register_classes;
use symfony_dependency_injection::class_metadata::ClassRegistry;
use symfony_dependency_injection::{ContainerBuilder, InvalidBehavior};
use symfony_doctrine_bridge::serializer::normalizer::CollectionDenormalizer;
use symfony_serializer::component_object::ComponentObject;

#[test]
fn collection_denormalizer_is_a_service() {
    let mut classes = ClassRegistry::new();
    register_classes(&mut classes);
    assert!(classes.class(CollectionDenormalizer::CLASS).is_some());

    let mut container = ContainerBuilder::new();
    container.set_class_registry(Arc::new(classes));
    container
        .register(
            "serializer.denormalizer.doctrine_collection",
            Some(CollectionDenormalizer::CLASS),
        )
        .unwrap()
        .set_public(true);
    container.compile(false).unwrap();

    let denormalizer = container
        .get(
            "serializer.denormalizer.doctrine_collection",
            InvalidBehavior::Exception,
        )
        .unwrap()
        .unwrap();
    assert!(ComponentObject::of(&denormalizer).is_some());
}

//! `DoctrineExtractorTest`: the bundle's `DoctrineExtractor` of a booted
//! [`TestKernel`] reads unmapped classes without initializing the entity
//! manager.
//!
//! Upstream: doctrine/doctrine-bundle tests/PropertyInfo/DoctrineExtractorTest.php

#![expect(
    clippy::disallowed_types,
    reason = "the kernel API shares the container (Arc)"
)]

use std::sync::Arc;

use php_value::{PhpArray, Value};
use symfony_dependency_injection::compiler::{Pass, PassType};
use symfony_dependency_injection::container_interface::ContainerInterface;
use symfony_dependency_injection::kernel::KernelInterface as _;
use symfony_dependency_injection::service_object::is_uninitialized_lazy_object;
use symfony_property_info::Context;
use symfony_property_info::dependency_injection::extractor_service::ExtractorService;
use symfony_type_info::Type;

use crate::test_case_all_public_compiler_pass::TestCaseAllPublicCompilerPass;
use crate::test_kernel::{TestKernel, doctrine_orm, get};

/// `DoctrineExtractor::class` (the bundle's).
const DOCTRINE_EXTRACTOR: &str =
    "Doctrine\\Bundle\\DoctrineBundle\\PropertyInfo\\DoctrineExtractor";

/// `TestCustomClassRepoRepository::class`.
const TEST_CUSTOM_CLASS_REPO_REPOSITORY: &str =
    "Fixtures\\Bundles\\RepositoryServiceBundle\\Repository\\TestCustomClassRepoRepository";

/// `TestDefaultRepoEntity::class`.
const TEST_DEFAULT_REPO_ENTITY: &str =
    "Fixtures\\Bundles\\RepositoryServiceBundle\\Entity\\TestDefaultRepoEntity";

/// `self::bootKernel($orm)`: the anonymous subclass of `TestKernel`
/// loads `['orm' => $orm]` and its `build()` adds
/// `TestCaseAllPublicCompilerPass`.
fn boot_kernel(orm: PhpArray) -> Arc<dyn ContainerInterface> {
    let kernel = TestKernel::with(move |container| {
        doctrine_orm(container, orm.clone())?;
        container.get_compiler_pass_config().add_pass(
            Pass::new(TestCaseAllPublicCompilerPass),
            PassType::BeforeOptimization,
            0,
        );
        Ok(())
    })
    .boot();
    kernel.get_container().unwrap()
}

/// `self::isUninitialized($manager)`.
fn is_uninitialized(manager: &Value) -> bool {
    is_uninitialized_lazy_object(manager)
}

#[test]
fn testUnmappedClassesDoNotInitializeTheEntityManager() {
    let container = boot_kernel(PhpArray::new());
    let extractor = get(
        &container,
        "doctrine.orm.default_entity_manager.property_info_extractor",
    );
    let em = get(&container, "doctrine.orm.default_entity_manager");

    let extractor = ExtractorService::of(&extractor).unwrap();
    assert_eq!(extractor.class, DOCTRINE_EXTRACTOR);
    let list = extractor.list.as_ref().unwrap();
    let access = extractor.access.as_ref().unwrap();
    let context = Context::default();
    assert_eq!(
        list.get_properties(TEST_CUSTOM_CLASS_REPO_REPOSITORY, &context),
        None
    );
    assert_eq!(
        access.is_writable(TEST_CUSTOM_CLASS_REPO_REPOSITORY, "id", &context),
        None
    );
    assert_eq!(
        list.get_properties(
            "Fixtures\\Bundles\\RepositoryServiceBundle\\Entity\\Missing",
            &context
        ),
        None
    );
    assert!(is_uninitialized(&em));

    assert_eq!(
        list.get_properties(TEST_DEFAULT_REPO_ENTITY, &context),
        Some(vec!["id".to_owned()])
    );
    assert_eq!(
        access.is_writable(TEST_DEFAULT_REPO_ENTITY, "id", &context),
        Some(false)
    );
    assert!(!is_uninitialized(&em));
    assert_eq!(
        list.get_properties(TEST_CUSTOM_CLASS_REPO_REPOSITORY, &context),
        None
    );
}

#[test]
fn testGetTypeOfUnmappedClassesDoesNotInitializeTheEntityManager() {
    let container = boot_kernel(PhpArray::new());
    let extractor = get(
        &container,
        "doctrine.orm.default_entity_manager.property_info_extractor",
    );
    let em = get(&container, "doctrine.orm.default_entity_manager");

    let extractor = ExtractorService::of(&extractor).unwrap();
    assert_eq!(extractor.class, DOCTRINE_EXTRACTOR);
    let types = extractor.types.as_ref().unwrap();
    let context = Context::default();
    assert_eq!(
        types
            .get_type(TEST_CUSTOM_CLASS_REPO_REPOSITORY, "id", &context)
            .unwrap(),
        None
    );
    assert!(is_uninitialized(&em));

    assert_eq!(
        types
            .get_type(TEST_DEFAULT_REPO_ENTITY, "id", &context)
            .unwrap(),
        Some(Type::int())
    );
    assert!(!is_uninitialized(&em));
}

//! `DoctrineExtractorTest`: the bundle's `DoctrineExtractor` of a booted
//! [`TestKernel`] reads unmapped classes without initializing the entity
//! manager, and gives the properties of the classes the entity manager
//! resolves. `AliasClassMetadataFactory` is a subclass of the bundle's
//! metadata factory (`ClassMetadataFactorySubclass`); `TestEmbeddable` is
//! a recorded fixture class.
//!
//! Upstream: doctrine/doctrine-bundle tests/PropertyInfo/DoctrineExtractorTest.php

#![expect(
    clippy::disallowed_types,
    reason = "the kernel API shares the container (Arc)"
)]

use std::sync::Arc;

use php2rs_compatibility_tools::value::{PhpArray, PhpObject as _, Thrown, Value, php_array};
use php2rs_doctrine_doctrinebundle::mapping::class_metadata_factory::ClassMetadataFactory as BundleClassMetadataFactory;
use php2rs_doctrine_orm::mapping::ClassMetadata as OrmClassMetadata;
use php2rs_doctrine_orm::mapping::class_metadata_factory::{
    ClassMetadataFactory as OrmClassMetadataFactory, ClassMetadataFactorySubclass,
    register_class_metadata_factory_class,
};
use rstest::rstest;
use symfony_dependency_injection::compiler::{Pass, PassType};
use symfony_dependency_injection::container_interface::ContainerInterface;
use symfony_dependency_injection::kernel::KernelInterface as _;
use symfony_dependency_injection::service_object::is_uninitialized_lazy_object;
use symfony_doctrine_bridge::form::values::ObjectManagerObject;
use symfony_property_info::Context;
use symfony_property_info::dependency_injection::extractor_service::ExtractorService;
use symfony_type_info::Type;

use crate::orm_fixtures;
use crate::test_case_all_public_compiler_pass::TestCaseAllPublicCompilerPass;
use crate::test_kernel::{TestKernel, doctrine_orm, get};

/// `DoctrineExtractor::class` (the bundle's).
const DOCTRINE_EXTRACTOR: &str =
    "Doctrine\\Bundle\\DoctrineBundle\\PropertyInfo\\DoctrineExtractor";

/// `DoctrineExtractor::class` (the bridge's, which the bundle's extends).
const BRIDGE_DOCTRINE_EXTRACTOR: &str =
    "Symfony\\Bridge\\Doctrine\\PropertyInfo\\DoctrineExtractor";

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

/// `self::isUninitialized($manager)`: a lazy proxy not initialized yet,
/// or the ORM's lazy ghost of an entity manager
/// (`isUninitializedLazyObject()`).
fn is_uninitialized(manager: &Value) -> bool {
    is_uninitialized_lazy_object(manager)
        || ObjectManagerObject::entity_manager_of(manager)
            .is_some_and(|manager| manager.is_uninitialized_lazy_object())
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
        Ok(None)
    );
    assert_eq!(
        access.is_writable(TEST_CUSTOM_CLASS_REPO_REPOSITORY, "id", &context),
        Ok(None)
    );
    assert_eq!(
        list.get_properties(
            "Fixtures\\Bundles\\RepositoryServiceBundle\\Entity\\Missing",
            &context
        ),
        Ok(None)
    );
    assert!(is_uninitialized(&em));

    assert_eq!(
        list.get_properties(TEST_DEFAULT_REPO_ENTITY, &context),
        Ok(Some(vec!["id".to_owned()]))
    );
    assert_eq!(
        access.is_writable(TEST_DEFAULT_REPO_ENTITY, "id", &context),
        Ok(Some(false))
    );
    assert!(!is_uninitialized(&em));
    assert_eq!(
        list.get_properties(TEST_CUSTOM_CLASS_REPO_REPOSITORY, &context),
        Ok(None)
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

/// `UserInterface::class`.
const USER_INTERFACE: &str = "Symfony\\Component\\Security\\Core\\User\\UserInterface";

/// `AliasClassMetadataFactory::class`.
const ALIAS_CLASS_METADATA_FACTORY: &str =
    "Doctrine\\Bundle\\DoctrineBundle\\Tests\\PropertyInfo\\Fixtures\\AliasClassMetadataFactory";

/// `TestEmbeddable::class`.
const TEST_EMBEDDABLE: &str =
    "Doctrine\\Bundle\\DoctrineBundle\\Tests\\PropertyInfo\\Fixtures\\TestEmbeddable";

/// `class AliasClassMetadataFactory extends ClassMetadataFactory` (the
/// bundle's): the metadata of `stdClass` is `TestDefaultRepoEntity`'s.
struct AliasClassMetadataFactory;

impl ClassMetadataFactorySubclass for AliasClassMetadataFactory {
    fn get_metadata_for(
        &self,
        this: &OrmClassMetadataFactory,
        class_name: &str,
    ) -> Result<Arc<OrmClassMetadata>, Thrown> {
        this.parent_get_metadata_for(if class_name == "stdClass" {
            TEST_DEFAULT_REPO_ENTITY
        } else {
            class_name
        })
    }

    fn do_load_metadata(
        &self,
        this: &OrmClassMetadataFactory,
        class: &Arc<OrmClassMetadata>,
        parent: Option<&Arc<OrmClassMetadata>>,
        root_entity_found: bool,
        non_superclass_parents: &[String],
    ) -> Result<(), Thrown> {
        BundleClassMetadataFactory.do_load_metadata(
            this,
            class,
            parent,
            root_entity_found,
            non_superclass_parents,
        )
    }
}

/// `provideClassesTheEntityManagerResolves()`.
#[rstest]
#[case::leading_backslash(PhpArray::new(), format!("\\{TEST_DEFAULT_REPO_ENTITY}"), &["id"])]
#[case::proxy(PhpArray::new(), format!("Proxies\\__CG__\\{TEST_DEFAULT_REPO_ENTITY}"), &["id"])]
#[case::resolved_target_entity(
    php_array!["resolve_target_entities" => php_array![USER_INTERFACE => TEST_DEFAULT_REPO_ENTITY]],
    USER_INTERFACE.to_owned(),
    &["id"],
)]
#[case::custom_metadata_factory(
    php_array!["class_metadata_factory_name" => ALIAS_CLASS_METADATA_FACTORY],
    "stdClass".to_owned(),
    &["id"],
)]
#[case::embeddable(
    php_array![
        "mappings" => php_array![
            "PropertyInfo" => php_array![
                "type" => "attribute",
                "dir" => orm_fixtures::path("tests/PropertyInfo/Fixtures"),
                "prefix" => "Doctrine\\Bundle\\DoctrineBundle\\Tests\\PropertyInfo\\Fixtures",
            ],
        ],
    ],
    TEST_EMBEDDABLE.to_owned(),
    &["value"],
)]
fn testClassesTheEntityManagerResolves(
    #[case] orm: PhpArray,
    #[case] class: String,
    #[case] properties: &[&str],
) {
    register_class_metadata_factory_class(
        ALIAS_CLASS_METADATA_FACTORY,
        Arc::new(|| Arc::new(AliasClassMetadataFactory)),
    );
    let container = boot_kernel(orm);
    let extractor = get(
        &container,
        "doctrine.orm.default_entity_manager.property_info_extractor",
    );

    let extractor = ExtractorService::of(&extractor).unwrap();
    assert!(extractor.instance_of(BRIDGE_DOCTRINE_EXTRACTOR));
    assert_eq!(
        extractor
            .list
            .as_ref()
            .unwrap()
            .get_properties(&class, &Context::default()),
        Ok(Some(properties.iter().map(|&p| p.to_owned()).collect()))
    );
}

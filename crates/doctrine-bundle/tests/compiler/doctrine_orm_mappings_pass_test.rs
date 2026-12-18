//! `DoctrineOrmMappingsPassTest`. `testAttributeDriverIsRegistered` gets
//! the metadata driver of `createXmlBundleTestContainer()` (`test_case.rs`).
//!
//! Upstream: doctrine/doctrine-bundle tests/DependencyInjection/Compiler/DoctrineOrmMappingsPassTest.php

use doctrine_bundle::dependency_injection::compiler::DoctrineOrmMappingsPass;
use doctrine_bundle::services::orm::DriverObject;
use php_value::{Key, PhpArray, Value, php_array};
use php2rust_doctrine_orm::mapping::driver::AttributeDriver;
use php2rust_doctrine_persistence::mapping::driver::MappingDriverChain;
use symfony_dependency_injection::compiler::{CompilerPassInterface, Pass, PassType};
use symfony_dependency_injection::{ContainerBuilder, Definition, InvalidBehavior};

use super::support::method_calls;
use crate::test_case::create_xml_bundle_test_container;

/// `SymfonyFileLocator::class`.
const SYMFONY_FILE_LOCATOR: &str = "Doctrine\\Persistence\\Mapping\\Driver\\SymfonyFileLocator";

/// Runs `pass` over a container with the default chain driver, and gives
/// the driver it adds.
fn process(mut pass: DoctrineOrmMappingsPass) -> Definition {
    let mut container = ContainerBuilder::new();
    container
        .set_parameter("doctrine.default_entity_manager", "default")
        .unwrap();

    let chain_driver_def = Definition::new(None, PhpArray::new());
    container
        .set_definition(
            "doctrine.orm.default_metadata_driver",
            chain_driver_def.clone(),
        )
        .unwrap();

    pass.process(&mut container).unwrap();

    let method_calls = method_calls(&chain_driver_def);
    assert_eq!(method_calls.len(), 1);
    assert_eq!(method_calls[0].0, "addDriver");

    let driver_def = method_calls[0].1.values().next().unwrap();
    Definition::from_value(driver_def).expect("a Definition")
}

/// `$args[$index]`.
fn arg(args: &PhpArray, index: i64) -> &Value {
    args.get(&Key::Int(index)).unwrap()
}

#[test]
fn testCreateXmlMappingDriver() {
    let namespaces = [("App\\Entity".to_owned(), "/path/to/mapping".to_owned())];
    let pass =
        DoctrineOrmMappingsPass::create_xml_mapping_driver(&namespaces, Vec::new(), None, false);

    let driver_def = process(pass);

    assert_eq!(
        driver_def.class().as_deref(),
        Some("Doctrine\\ORM\\Mapping\\Driver\\XmlDriver")
    );

    let args = driver_def.arguments();
    let locator_def = Definition::from_value(arg(&args, 0)).expect("a Definition");
    assert_eq!(locator_def.class().as_deref(), Some(SYMFONY_FILE_LOCATOR));
    assert_eq!(
        locator_def.argument(0).unwrap(),
        Value::from(php_array! { "App\\Entity" => "/path/to/mapping" })
    );
    assert_eq!(locator_def.argument(1).unwrap(), Value::from(".orm.xml"));

    assert_eq!(*arg(&args, 1), Value::from(".dcm.xml"));
    assert_eq!(*arg(&args, 2), Value::from(false));
}

#[test]
fn testCreatePhpMappingDriver() {
    let namespaces = [("App\\Entity".to_owned(), "/path/to/mapping".to_owned())];
    let pass = DoctrineOrmMappingsPass::create_php_mapping_driver(&namespaces, Vec::new(), None);

    let driver_def = process(pass);

    assert_eq!(
        driver_def.class().as_deref(),
        Some("Doctrine\\Persistence\\Mapping\\Driver\\PHPDriver")
    );

    let args = driver_def.arguments();
    let locator_def = Definition::from_value(arg(&args, 0)).expect("a Definition");
    assert_eq!(locator_def.class().as_deref(), Some(SYMFONY_FILE_LOCATOR));
    assert_eq!(
        locator_def.argument(0).unwrap(),
        Value::from(php_array! { "App\\Entity" => "/path/to/mapping" })
    );
    assert_eq!(locator_def.argument(1).unwrap(), Value::from(".php"));
}

#[test]
fn testCreateAttributeMappingDriver() {
    let namespaces = vec!["App\\Entity".to_owned()];
    let directories = ["/path/to/mapping".to_owned()];
    let pass = DoctrineOrmMappingsPass::create_attribute_mapping_driver(
        namespaces,
        &directories,
        Vec::new(),
        None,
    );

    let driver_def = process(pass);

    assert_eq!(
        driver_def.class().as_deref(),
        Some("Doctrine\\ORM\\Mapping\\Driver\\AttributeDriver")
    );

    let args = driver_def.arguments();
    assert_eq!(*arg(&args, 0), Value::from(php_array!["/path/to/mapping"]));
}

#[test]
fn testCreateStaticPhpMappingDriver() {
    let namespaces = vec!["App\\Entity".to_owned()];
    let directories = ["/path/to/mapping".to_owned()];
    let pass = DoctrineOrmMappingsPass::create_static_php_mapping_driver(
        namespaces,
        &directories,
        Vec::new(),
        None,
    );

    let driver_def = process(pass);

    assert_eq!(
        driver_def.class().as_deref(),
        Some("Doctrine\\Persistence\\Mapping\\Driver\\StaticPHPDriver")
    );

    let args = driver_def.arguments();
    assert_eq!(*arg(&args, 0), Value::from(php_array!["/path/to/mapping"]));
}

#[test]
fn testAttributeDriverIsRegistered() {
    let driver_namespace = "DoctrineBundle\\Entity";
    let Some(mut container) =
        create_xml_bundle_test_container(Some(&|container_builder: &mut ContainerBuilder| {
            container_builder
                .add_compiler_pass(
                    Pass::new(DoctrineOrmMappingsPass::create_attribute_mapping_driver(
                        vec![driver_namespace.to_owned()],
                        &["dummy/path".to_owned()],
                        Vec::new(),
                        None,
                    )),
                    PassType::BeforeOptimization,
                    0,
                )
                .unwrap();
        }))
    else {
        return;
    };

    let metadata_driver = container
        .get(
            "doctrine.orm.default_metadata_driver",
            InvalidBehavior::Exception,
        )
        .unwrap()
        .and_then(|driver| DriverObject::of(&driver))
        .expect("a metadata driver");
    let metadata_driver = metadata_driver
        .downcast_ref::<MappingDriverChain>()
        .expect("assert($metadataDriver instanceof MappingDriverChain)");

    let driver = metadata_driver
        .get_drivers()
        .into_iter()
        .find(|(namespace, _)| namespace == driver_namespace)
        .map(|(_, driver)| driver)
        .expect("the namespace's driver");
    assert!(driver.downcast_ref::<AttributeDriver>().is_some());
}

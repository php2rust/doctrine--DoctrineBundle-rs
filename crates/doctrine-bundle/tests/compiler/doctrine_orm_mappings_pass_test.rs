//! `DoctrineOrmMappingsPassTest`. `testAttributeDriverIsRegistered` gets
//! the metadata driver of `createXmlBundleTestContainer()` (`test_case.rs`).
//! The recorded cases load a real mapping (`scripts/record.sh
//! mappings-pass`).
//!
//! Upstream: doctrine/doctrine-bundle tests/DependencyInjection/Compiler/DoctrineOrmMappingsPassTest.php

#![expect(
    clippy::disallowed_types,
    reason = "the container's class registry and a declared mapping file are shared as an Arc"
)]

use std::sync::Arc;

use doctrine_bundle::dependency_injection::compiler::{
    DoctrineOrmMappingsPass, MappedClasses, MappedNamespace,
};
use doctrine_bundle::services::orm::DriverObject;
use doctrine_bundle::services::run_time_classes;
use php_value::{Key, PhpArray, Thrown, Value, php_array};
use php2rust_doctrine_orm::mapping::ClassMetadata;
use php2rust_doctrine_orm::mapping::driver::AttributeDriver;
use php2rust_doctrine_persistence::mapping::RuntimeReflectionService;
use php2rust_doctrine_persistence::mapping::driver::{
    Included, MappingDriverChain, register_mapping_file,
};
use serde_json::{Value as Json, json};
use symfony_dependency_injection::compiler::{CompilerPassInterface, Pass, PassType};
use symfony_dependency_injection::{ContainerBuilder, Definition, InvalidBehavior};

use super::support::method_calls;
use crate::orm_fixtures;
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

/// `[$directory => $namespace]`.
fn mapped(directory: &str, namespace: &str) -> MappedNamespace {
    MappedNamespace {
        directory: directory.to_owned(),
        namespace: namespace.to_owned(),
    }
}

/// `$args[$index]`.
fn arg(args: &PhpArray, index: i64) -> &Value {
    args.get(&Key::Int(index)).unwrap()
}

#[test]
fn testCreateXmlMappingDriver() {
    // As upstream's test has them: the wrong way round.
    let namespaces = [mapped("App\\Entity", "/path/to/mapping")];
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
    // As upstream's test has them: the wrong way round.
    let namespaces = [mapped("App\\Entity", "/path/to/mapping")];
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
    let classes = MappedClasses {
        namespaces: vec!["App\\Entity".to_owned()],
        directories: vec!["/path/to/mapping".to_owned()],
    };
    let pass = DoctrineOrmMappingsPass::create_attribute_mapping_driver(classes, Vec::new(), None);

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
    let classes = MappedClasses {
        namespaces: vec!["App\\Entity".to_owned()],
        directories: vec!["/path/to/mapping".to_owned()],
    };
    let pass = DoctrineOrmMappingsPass::create_static_php_mapping_driver(classes, Vec::new(), None);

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
                        MappedClasses {
                            namespaces: vec![driver_namespace.to_owned()],
                            directories: vec!["dummy/path".to_owned()],
                        },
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

/// Where the recorded cases' mapping files are (`DIR` in the recording).
const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/mappings_pass");

/// A value in the recording's form: a definition as its class and
/// arguments, an array as its key and value pairs.
fn plain(value: &Value) -> Json {
    if let Some(definition) = Definition::from_value(value) {
        let arguments: Vec<Json> = definition.arguments().values().map(plain).collect();
        return json!([definition.class(), arguments]);
    }
    match value {
        Value::Array(array) => array
            .iter()
            .map(|(key, value)| json!([plain(&key.to_value()), plain(value)]))
            .collect(),
        Value::Bool(value) => json!(value),
        value => json!(written(&value.to_php_string().unwrap().to_string_lossy())),
    }
}

/// `text` with the directory written `DIR`.
fn written(text: &str) -> String {
    text.replace(DIR, "DIR")
}

/// The result, or `["throws", class, message]`.
fn attempt(result: Result<Json, Thrown>) -> Json {
    result.unwrap_or_else(|e| json!(["throws", e.class, written(&e.message.to_string_lossy())]))
}

/// `include 'Article.php'`.
fn declare_php_mapping() {
    register_mapping_file(
        &format!("{DIR}/Article.php"),
        Arc::new(|metadata| {
            if let Some(metadata) = metadata.and_then(|m| m.downcast_ref::<ClassMetadata>()) {
                let mut metadata = metadata.write();
                metadata.set_primary_table(&php_array! { "name" => "articles" });
                metadata.map_field(
                    php_array! { "fieldName" => "id", "type" => "integer", "id" => true },
                )?;
                metadata.map_field(php_array! { "fieldName" => "title", "type" => "string" })?;
                drop(metadata);
            }
            Ok(Included::Value(Value::from(1)))
        }),
    );
}

/// What the recorder records of a pass.
fn outcome(mut pass: DoctrineOrmMappingsPass) -> Json {
    let mut container = ContainerBuilder::new();
    container.set_class_registry(Arc::new(run_time_classes()));
    container
        .set_parameter("doctrine.default_entity_manager", "default")
        .unwrap();
    let chain = container
        .register(
            "doctrine.orm.default_metadata_driver",
            Some("Doctrine\\Persistence\\Mapping\\Driver\\MappingDriverChain"),
        )
        .unwrap();
    chain.set_public(true);
    pass.process(&mut container).unwrap();
    let calls: Vec<Json> = method_calls(&chain)
        .iter()
        .map(|(method, arguments)| {
            let mut call = vec![json!(method)];
            call.extend(arguments.values().map(plain));
            Json::Array(call)
        })
        .collect();
    container.compile(false).unwrap();

    let driver = container
        .get(
            "doctrine.orm.default_metadata_driver",
            InvalidBehavior::Exception,
        )
        .unwrap()
        .and_then(|driver| DriverObject::of(&driver))
        .expect("a metadata driver");
    let namespaces: Vec<String> = driver
        .downcast_ref::<MappingDriverChain>()
        .unwrap()
        .get_drivers()
        .iter()
        .map(|(namespace, _)| written(namespace))
        .collect();
    let metadata = ClassMetadata::new(orm_fixtures::ARTICLE, None, None);
    metadata
        .write()
        .initialize_reflection(&RuntimeReflectionService)
        .unwrap();
    let loaded = driver.load_metadata_for_class(orm_fixtures::ARTICLE, &metadata);

    json!({
        "calls": calls,
        "namespaces": namespaces,
        "classes": attempt(driver.get_all_class_names().map(Json::from)),
        "metadata": attempt(loaded.and_then(|()| {
            let metadata = metadata.read();
            Ok(json!({ "table": metadata.get_table_name()?, "fields": metadata.get_field_names() }))
        })),
    })
}

/// Upstream's docblock has the map as directory => namespace and its test
/// the other way round; PHP loads a mapping with the first only.
#[test]
fn a_real_mapping_loads_as_in_php() {
    orm_fixtures::declare();
    declare_php_mapping();
    let namespace = orm_fixtures::ARTICLE.strip_suffix("\\Article").unwrap();
    let recorded: Json = serde_json::from_str(include_str!("../data/mappings_pass.json")).unwrap();

    let cases = recorded["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 4);
    for case in cases {
        let map = match case[1].as_str().unwrap() {
            "directory => namespace" => [mapped(DIR, namespace)],
            _ => [mapped(namespace, DIR)],
        };
        let pass = match case[0].as_str().unwrap() {
            "xml" => DoctrineOrmMappingsPass::create_xml_mapping_driver(&map, vec![], None, false),
            _ => DoctrineOrmMappingsPass::create_php_mapping_driver(&map, vec![], None),
        };
        assert_eq!(outcome(pass), case[2], "{} {}", case[0], case[1]);
    }
}

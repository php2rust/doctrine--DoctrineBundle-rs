//! `EntityAutoDiscoveryPassTest`.
//!
//! Upstream: doctrine/doctrine-bundle tests/DependencyInjection/Compiler/EntityAutoDiscoveryPassTest.php

use php2rs_compatibility_tools::value::{Value, php_array};
use php2rs_doctrine_doctrinebundle::dependency_injection::compiler::EntityAutoDiscoveryPass;
use php2rs_doctrine_doctrinebundle::dependency_injection::compiler::entity_auto_discovery_pass::TAG;
use symfony_dependency_injection::compiler::CompilerPassInterface;
use symfony_dependency_injection::{ContainerBuilder, Definition};

#[test]
fn testPopulatesAutoDiscoverLocatorsWithTaggedEntityClasses() {
    // symfony/dependency-injection 8.2's findTaggedResourceIds() is ported.
    let mut container = ContainerBuilder::new();

    let locator = Definition::new(Some("ClassNames"), php_array![php_array![]]);
    locator.add_tag(TAG, php_array![]);
    container
        .set_definition("doctrine.orm.default_auto_discover_class_locator", locator)
        .unwrap();

    let stub = Definition::with_class("App\\Entity\\Book");
    stub.add_tag("container.excluded", php_array![]);
    stub.add_tag("doctrine.orm.entity", php_array![]);
    container.set_definition("App\\Entity\\Book", stub).unwrap();

    let stub = Definition::with_class("App\\Entity\\AbstractContent");
    stub.set_abstract(true);
    stub.add_tag("container.excluded", php_array![]);
    stub.add_tag("doctrine.orm.entity", php_array![]);
    container
        .set_definition(".abstract.App\\Entity\\AbstractContent", stub)
        .unwrap();

    EntityAutoDiscoveryPass.process(&mut container).unwrap();

    assert_eq!(
        container
            .get_definition("doctrine.orm.default_auto_discover_class_locator")
            .unwrap()
            .argument(0)
            .unwrap(),
        Value::from(php_array![
            "App\\Entity\\Book",
            "App\\Entity\\AbstractContent"
        ])
    );
}

#[test]
fn testIgnoresExcludedClassesWithoutTheEntityTag() {
    let mut container = ContainerBuilder::new();

    let locator = Definition::new(Some("ClassNames"), php_array![php_array![]]);
    locator.add_tag(TAG, php_array![]);
    container
        .set_definition("doctrine.orm.default_auto_discover_class_locator", locator)
        .unwrap();

    let stub = Definition::with_class("App\\Entity\\Legacy");
    stub.set_abstract(true);
    stub.add_tag("container.excluded", php_array![]);
    container
        .set_definition("App\\Entity\\Legacy", stub)
        .unwrap();

    EntityAutoDiscoveryPass.process(&mut container).unwrap();

    assert_eq!(
        container
            .get_definition("doctrine.orm.default_auto_discover_class_locator")
            .unwrap()
            .argument(0)
            .unwrap(),
        Value::from(php_array![])
    );
}

#[test]
fn testNoOpWithoutAutoDiscoverLocators() {
    let mut container = ContainerBuilder::new();

    let stub = Definition::with_class("App\\Entity\\Book");
    stub.set_abstract(true);
    stub.add_tag("container.excluded", php_array![]);
    stub.add_tag("doctrine.orm.entity", php_array![]);
    container.set_definition("App\\Entity\\Book", stub).unwrap();

    EntityAutoDiscoveryPass.process(&mut container).unwrap();

    assert!(container.has_definition("App\\Entity\\Book"));
}

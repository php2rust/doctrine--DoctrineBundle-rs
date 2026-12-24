//! `EntityListenerPassTest`.
//!
//! Upstream: doctrine/doctrine-bundle tests/DependencyInjection/Compiler/EntityListenerPassTest.php

use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use php2rs_doctrine_doctrinebundle::dependency_injection::compiler::EntityListenerPass;
use php2rs_doctrine_doctrinebundle::mapping::ContainerEntityListenerResolver;
use rstest::rstest;
use symfony_dependency_injection::ContainerBuilder;
use symfony_dependency_injection::class_metadata::{ClassMetadata, MethodMetadata};
use symfony_dependency_injection::compiler::{Pass, PassType};

use super::support::{container, method_calls};

/// `TestListener::class`.
const TEST_LISTENER: &str =
    "Doctrine\\Bundle\\DoctrineBundle\\Tests\\DependencyInjection\\Compiler\\TestListener";
/// `TestListener2::class`.
const TEST_LISTENER2: &str =
    "Doctrine\\Bundle\\DoctrineBundle\\Tests\\DependencyInjection\\Compiler\\TestListener2";

/// The listener classes the test file declares.
fn fixtures() -> Vec<ClassMetadata> {
    vec![
        ClassMetadata::class(TEST_LISTENER)
            .with_method(MethodMetadata::public("prePersist"))
            .with_method(MethodMetadata::public("postPersist"))
            .with_method(MethodMetadata::public("postLoadHandler"))
            .with_method(MethodMetadata::public("__invoke")),
        ClassMetadata::class(TEST_LISTENER2)
            .with_method(MethodMetadata::public("prePersist"))
            .with_method(MethodMetadata::public("postPersist")),
    ]
}

/// The container both tests build before registering the listeners.
fn create_container() -> ContainerBuilder {
    let mut container = container(&php_array![], fixtures());
    container
        .add_compiler_pass(
            Pass::new(EntityListenerPass),
            PassType::BeforeOptimization,
            0,
        )
        .unwrap();

    container
        .set_parameter("doctrine.default_entity_manager", "default")
        .unwrap();
    container
        .register(
            "doctrine.orm.default_entity_manager",
            Some("Doctrine\\ORM\\EntityManager"),
        )
        .unwrap();
    container
        .register(
            "doctrine.orm.default_entity_listener_resolver",
            Some(ContainerEntityListenerResolver::CLASS),
        )
        .unwrap();
    container
        .register(
            "doctrine.orm.default_listeners.attach_entity_listeners",
            Some("Doctrine\\ORM\\Tools\\AttachEntityListenersListener"),
        )
        .unwrap()
        .set_public(true);
    container
}

/// A tag's attribute: the string, or `null`.
fn nullable(value: Option<&str>) -> Value {
    value.map_or(Value::Null, Value::from)
}

#[rstest]
#[case::with_event_and_matching_method(Some("prePersist"), None, None)]
#[case::without_event(None, None, None)]
#[case::with_event_and_custom_method(
    Some("postLoad"),
    Some("postLoadHandler"),
    Some("postLoadHandler")
)]
#[case::with_event_and_no_matching_method(Some("postLoad"), None, Some("__invoke"))]
fn testEntityListenersAreRegistered(
    #[case] event: Option<&str>,
    #[case] method: Option<&str>,
    #[case] expected_method: Option<&str>,
) {
    let mut container = create_container();

    let tag_attributes = php_array! {
        "entity" => "stdClass",
        "event" => nullable(event),
        "method" => nullable(method),
    };
    container
        .register(TEST_LISTENER, None)
        .unwrap()
        .add_tag("doctrine.orm.entity_listener", tag_attributes);

    container.compile(false).unwrap();

    let definition = container
        .get_definition("doctrine.orm.default_listeners.attach_entity_listeners")
        .unwrap();

    let method_calls = method_calls(&definition);
    let arguments: Vec<Value> = method_calls[0].1.values().cloned().collect();
    assert_eq!(method_calls[0].0, "addEntityListener");
    assert_eq!(arguments[0], Value::from("stdClass"));
    assert_eq!(arguments[1], Value::from(TEST_LISTENER));
    assert_eq!(arguments[2], nullable(event));
    assert_eq!(
        arguments.get(3).cloned().unwrap_or_default(),
        nullable(expected_method)
    );
}

#[test]
fn testMultipleAttributesOnSameClassKeepTheCorrectOrder() {
    let mut container = create_container();

    container
        .register(TEST_LISTENER, None)
        .unwrap()
        .add_tag(
            "doctrine.orm.entity_listener",
            php_array! { "entity" => "stdClass", "event" => "prePersist" },
        )
        .add_tag(
            "doctrine.orm.entity_listener",
            php_array! { "entity" => "stdClass", "event" => "postPersist" },
        );
    container
        .register(TEST_LISTENER2, None)
        .unwrap()
        .add_tag(
            "doctrine.orm.entity_listener",
            php_array! { "entity" => "stdClass", "event" => "prePersist", "priority" => 1 },
        )
        .add_tag(
            "doctrine.orm.entity_listener",
            php_array! { "entity" => "stdClass", "event" => "postPersist", "priority" => -1 },
        );

    container.compile(false).unwrap();

    let definition = container
        .get_definition("doctrine.orm.default_listeners.attach_entity_listeners")
        .unwrap();
    let expected: Vec<(String, PhpArray)> = [
        (TEST_LISTENER2, "prePersist"),
        (TEST_LISTENER, "prePersist"),
        (TEST_LISTENER, "postPersist"),
        (TEST_LISTENER2, "postPersist"),
    ]
    .into_iter()
    .map(|(class, event)| {
        (
            "addEntityListener".to_owned(),
            php_array!["stdClass", class, event],
        )
    })
    .collect();
    assert_eq!(method_calls(&definition), expected);
}

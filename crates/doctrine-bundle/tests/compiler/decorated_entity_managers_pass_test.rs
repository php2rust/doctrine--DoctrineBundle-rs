//! `DecoratedEntityManagersPassTest`.
//!
//! Upstream: doctrine/doctrine-bundle tests/DependencyInjection/Compiler/DecoratedEntityManagersPassTest.php

use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::{Value, php_array};
use php2rs_doctrine_doctrinebundle::dependency_injection::compiler::DecoratedEntityManagersPass;
use php2rs_doctrine_doctrinebundle::services::registry;
use symfony_dependency_injection::compiler::{CompilerPassInterface, DecoratorServicePass};
use symfony_dependency_injection::{ContainerBuilder, InvalidBehavior, Reference};

/// `EntityManager::class`.
const ENTITY_MANAGER: &str = "Doctrine\\ORM\\EntityManager";

/// `TestEntityManagerDecorator::class`.
const TEST_ENTITY_MANAGER_DECORATOR: &str = "Doctrine\\Bundle\\DoctrineBundle\\Tests\\DependencyInjection\\Fixtures\\TestEntityManagerDecorator";

fn create_container() -> ContainerBuilder {
    let mut container = ContainerBuilder::new();
    container
        .set_parameter(
            "doctrine.entity_managers",
            php_array! {
                "default" => "doctrine.orm.default_entity_manager",
                "other" => "doctrine.orm.other_entity_manager",
            },
        )
        .unwrap();

    container
        .register("doctrine", Some(registry::CLASS))
        .unwrap()
        .set_public(true)
        .set_arguments(php_array![
            Reference::new("service_container"),
            php_array![],
            "%doctrine.entity_managers%",
            "default",
            "default",
            Value::Null
        ]);

    container
        .register("doctrine.orm.default_entity_manager", Some(ENTITY_MANAGER))
        .unwrap()
        .set_public(true);
    container
        .register("doctrine.orm.other_entity_manager", Some(ENTITY_MANAGER))
        .unwrap()
        .set_public(true);

    container
}

fn decorate(container: &mut ContainerBuilder, id: &str, decorated_id: &str, priority: i64) {
    container
        .register(id, Some(TEST_ENTITY_MANAGER_DECORATOR))
        .unwrap()
        .set_decorated_service(
            Some(decorated_id),
            None,
            priority,
            InvalidBehavior::Exception,
        )
        .unwrap()
        .set_arguments(php_array![Reference::new(".inner")]);
}

fn process(container: &mut ContainerBuilder) {
    DecoratorServicePass::new().process(container).unwrap();
    DecoratedEntityManagersPass.process(container).unwrap();
}

/// `$container->getDefinition('doctrine')->getArgument(6)`.
fn decorated_managers(container: &ContainerBuilder) -> Value {
    container
        .get_definition("doctrine")
        .unwrap()
        .argument(6)
        .unwrap()
}

fn is_public(container: &ContainerBuilder, id: &str) -> bool {
    container.get_definition(id).unwrap().is_public()
}

fn class(container: &ContainerBuilder, id: &str) -> Option<String> {
    container.get_definition(id).unwrap().class()
}

#[test]
fn testDecoratedEntityManagerIsMadePublicAndPassedToTheRegistry() {
    let mut container = create_container();
    decorate(
        &mut container,
        "app.decorator",
        "doctrine.orm.default_entity_manager",
        0,
    );

    process(&mut container);

    assert!(is_public(&container, "app.decorator.inner"));
    assert_eq!(
        decorated_managers(&container),
        Value::from(php_array! { "doctrine.orm.default_entity_manager" => "app.decorator.inner" })
    );
}

#[test]
fn testInnerIdIsReadFromTheDecoration() {
    let mut container = create_container();
    container
        .register("app.decorator", Some(TEST_ENTITY_MANAGER_DECORATOR))
        .unwrap()
        .set_decorated_service(
            Some("doctrine.orm.default_entity_manager"),
            Some("app.original_entity_manager"),
            0,
            InvalidBehavior::Exception,
        )
        .unwrap()
        .set_arguments(php_array![Reference::new(".inner")]);

    process(&mut container);

    assert!(is_public(&container, "app.original_entity_manager"));
    assert_eq!(
        decorated_managers(&container),
        Value::from(
            php_array! { "doctrine.orm.default_entity_manager" => "app.original_entity_manager" }
        )
    );
}

#[test]
fn testInnermostEntityManagerIsPassedWhenDecoratedTwice() {
    let mut container = create_container();
    decorate(
        &mut container,
        "app.inner_decorator",
        "doctrine.orm.default_entity_manager",
        10,
    );
    decorate(
        &mut container,
        "app.outer_decorator",
        "doctrine.orm.default_entity_manager",
        0,
    );

    process(&mut container);

    assert_eq!(
        class(&container, "app.inner_decorator.inner").as_deref(),
        Some(ENTITY_MANAGER)
    );
    assert!(is_public(&container, "app.inner_decorator.inner"));
    assert!(!is_public(&container, "app.inner_decorator"));
    assert_eq!(
        decorated_managers(&container),
        Value::from(
            php_array! { "doctrine.orm.default_entity_manager" => "app.inner_decorator.inner" }
        )
    );
}

#[test]
fn testInnermostEntityManagerIsPassedWhenItsDecoratorIsDecorated() {
    let mut container = create_container();
    decorate(
        &mut container,
        "app.decorator",
        "doctrine.orm.default_entity_manager",
        0,
    );
    decorate(
        &mut container,
        "app.decorator_decorator",
        "app.decorator",
        0,
    );

    process(&mut container);

    assert_eq!(
        class(&container, "app.decorator.inner").as_deref(),
        Some(ENTITY_MANAGER)
    );
    assert!(is_public(&container, "app.decorator.inner"));
    assert!(!is_public(&container, "app.decorator_decorator.inner"));
    assert_eq!(
        decorated_managers(&container),
        Value::from(php_array! { "doctrine.orm.default_entity_manager" => "app.decorator.inner" })
    );
}

#[test]
fn testInnermostEntityManagerIsPassedWhenItsInnerServiceIsDecorated() {
    let mut container = create_container();
    decorate(
        &mut container,
        "app.decorator",
        "doctrine.orm.default_entity_manager",
        0,
    );
    decorate(
        &mut container,
        "app.inner_decorator",
        "app.decorator.inner",
        0,
    );

    process(&mut container);

    assert_eq!(
        class(&container, "app.inner_decorator.inner").as_deref(),
        Some(ENTITY_MANAGER)
    );
    assert!(is_public(&container, "app.inner_decorator.inner"));
    assert!(!is_public(&container, "app.inner_decorator"));
    assert_eq!(
        decorated_managers(&container),
        Value::from(
            php_array! { "doctrine.orm.default_entity_manager" => "app.inner_decorator.inner" }
        )
    );
}

#[test]
fn testEntityManagerSetAsAnInstanceIsIgnored() {
    let mut container = create_container();
    container
        .set(
            "doctrine.orm.other_entity_manager",
            Some(StdClass::object(php_array![])),
        )
        .unwrap();
    decorate(
        &mut container,
        "app.decorator",
        "doctrine.orm.default_entity_manager",
        0,
    );

    process(&mut container);

    assert_eq!(
        decorated_managers(&container),
        Value::from(php_array! { "doctrine.orm.default_entity_manager" => "app.decorator.inner" })
    );
}

#[test]
fn testOtherDecoratedServicesAreIgnored() {
    let mut container = create_container();
    container
        .register("app.service", Some("stdClass"))
        .unwrap()
        .set_public(true);
    container
        .register("app.decorator", Some("stdClass"))
        .unwrap()
        .set_decorated_service(Some("app.service"), None, 0, InvalidBehavior::Exception)
        .unwrap()
        .set_arguments(php_array![Reference::new(".inner")]);

    process(&mut container);

    assert!(!is_public(&container, "app.decorator.inner"));
    assert_eq!(
        container
            .get_definition("doctrine")
            .unwrap()
            .arguments()
            .len(),
        6
    );
}

#[test]
fn testNothingIsDoneWithoutEntityManagers() {
    let mut container = create_container();
    container
        .get_parameter_bag_mut()
        .remove("doctrine.entity_managers")
        .unwrap();
    decorate(
        &mut container,
        "app.decorator",
        "doctrine.orm.default_entity_manager",
        0,
    );

    process(&mut container);

    assert!(!is_public(&container, "app.decorator.inner"));
    assert_eq!(
        container
            .get_definition("doctrine")
            .unwrap()
            .arguments()
            .len(),
        6
    );
}

#[test]
fn testNothingIsDoneWithoutRegistry() {
    let mut container = create_container();
    container.remove_definition("doctrine");
    decorate(
        &mut container,
        "app.decorator",
        "doctrine.orm.default_entity_manager",
        0,
    );

    process(&mut container);

    assert!(!is_public(&container, "app.decorator.inner"));
}

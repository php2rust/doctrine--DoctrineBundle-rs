//! `ContainerEntityListenerResolverTest`.
//!
//! Upstream: doctrine/doctrine-bundle tests/Mapping/ContainerEntityListenerResolverTest.php

#![expect(
    clippy::disallowed_types,
    reason = "the resolver and the test share the container (Arc)"
)]

use std::sync::Arc;

use php2rs_compatibility_tools::value::value::same_object;
use php2rs_compatibility_tools::value::{Object, Value};
use php2rs_doctrine_doctrinebundle::mapping::{
    ContainerEntityListenerResolver, EntityListenerServiceResolver,
};
use php2rs_doctrine_orm::mapping::entity_listener_resolver::EntityListenerResolver;
use php2rs_doctrine_orm::object::EntityObject;
use php2rs_doctrine_persistence::php_reflection::{ClassInfo, register_class};
use symfony_dependency_injection::Container;

/// `EntityListener1::class`.
const ENTITY_LISTENER_1: &str = "Doctrine\\Bundle\\DoctrineBundle\\Tests\\Mapping\\EntityListener1";

/// `EntityListener2::class`.
const ENTITY_LISTENER_2: &str = "Doctrine\\Bundle\\DoctrineBundle\\Tests\\Mapping\\EntityListener2";

/// `setUp()`: the container and the resolver over it, with the
/// listener classes declared.
fn set_up() -> (Arc<Container>, ContainerEntityListenerResolver) {
    register_class(ClassInfo::class(ENTITY_LISTENER_1));
    register_class(ClassInfo::class(ENTITY_LISTENER_2));
    let container = Container::new(None);
    let resolver = ContainerEntityListenerResolver::new(container.clone());
    (container, resolver)
}

/// `new $className()`.
fn new_object(class_name: &str) -> Object {
    EntityObject::object(class_name.trim_start_matches('\\')).unwrap()
}

/// `assertInstanceOf($className, $object)`.
fn assert_instance_of(class_name: &str, object: &Object) {
    assert_eq!(object.class(), class_name.trim_start_matches('\\'));
}

#[test]
fn testResolveClass() {
    let (_container, resolver) = set_up();
    let class_name = "\\Doctrine\\Bundle\\DoctrineBundle\\Tests\\Mapping\\EntityListener1";
    let object = resolver.resolve(class_name).unwrap();

    assert_instance_of(class_name, &object);
    assert!(same_object(&object, &resolver.resolve(class_name).unwrap()));
}

#[test]
fn testRegisterClassAndResolve() {
    let (_container, resolver) = set_up();
    let class_name = "\\Doctrine\\Bundle\\DoctrineBundle\\Tests\\Mapping\\EntityListener1";
    let object = new_object(class_name);

    resolver.register(object.clone());

    assert!(same_object(&object, &resolver.resolve(class_name).unwrap()));
}

#[test]
fn testRegisterServiceAndResolve() {
    let (container, resolver) = set_up();
    let class_name = "\\Doctrine\\Bundle\\DoctrineBundle\\Tests\\Mapping\\EntityListener1";
    let service_id = "app.entity_listener";
    let object = new_object(class_name);

    resolver.register_service(class_name, service_id);
    container
        .set(service_id, Some(Value::Object(object.clone())))
        .unwrap();

    assert_instance_of(class_name, &resolver.resolve(class_name).unwrap());
    assert!(same_object(&object, &resolver.resolve(class_name).unwrap()));
}

#[test]
fn testRegisterMissingServiceAndResolve() {
    let (_container, resolver) = set_up();
    let class_name = "\\Doctrine\\Bundle\\DoctrineBundle\\Tests\\Mapping\\EntityListener1";
    let service_id = "app.entity_listener";

    resolver.register_service(class_name, service_id);

    let e = resolver.resolve(class_name).unwrap_err();
    assert_eq!(e.class, "RuntimeException");
    assert!(
        e.message
            .to_string_lossy()
            .contains("There is no service named")
    );
}

#[test]
fn testClearOne() {
    let (_container, resolver) = set_up();
    let class_name1 = ENTITY_LISTENER_1;
    let class_name2 = ENTITY_LISTENER_2;

    let obj1 = resolver.resolve(class_name1).unwrap();
    let obj2 = resolver.resolve(class_name2).unwrap();

    assert_instance_of(class_name1, &obj1);
    assert_instance_of(class_name2, &obj2);

    assert!(same_object(&obj1, &resolver.resolve(class_name1).unwrap()));
    assert!(same_object(&obj2, &resolver.resolve(class_name2).unwrap()));

    resolver.clear(Some(class_name1));

    assert_instance_of(class_name1, &resolver.resolve(class_name1).unwrap());
    assert_instance_of(class_name2, &resolver.resolve(class_name2).unwrap());

    assert!(!same_object(&obj1, &resolver.resolve(class_name1).unwrap()));
    assert!(same_object(&obj2, &resolver.resolve(class_name2).unwrap()));
}

#[test]
fn testClearAll() {
    let (_container, resolver) = set_up();
    let class_name1 = "\\Doctrine\\Bundle\\DoctrineBundle\\Tests\\Mapping\\EntityListener1";
    let class_name2 = "\\Doctrine\\Bundle\\DoctrineBundle\\Tests\\Mapping\\EntityListener2";

    let obj1 = resolver.resolve(class_name1).unwrap();
    let obj2 = resolver.resolve(class_name2).unwrap();

    assert_instance_of(class_name1, &obj1);
    assert_instance_of(class_name2, &obj2);

    assert!(same_object(&obj1, &resolver.resolve(class_name1).unwrap()));
    assert!(same_object(&obj2, &resolver.resolve(class_name2).unwrap()));

    resolver.clear(None);

    assert_instance_of(class_name1, &resolver.resolve(class_name1).unwrap());
    assert_instance_of(class_name2, &resolver.resolve(class_name2).unwrap());

    assert!(!same_object(&obj1, &resolver.resolve(class_name1).unwrap()));
    assert!(!same_object(&obj2, &resolver.resolve(class_name2).unwrap()));
}

#[test]
fn testRegisterStringException() {
    let (_container, resolver) = set_up();

    let e = resolver
        .register_value(&Value::from("CompanyContractListener"))
        .unwrap_err();
    assert_eq!(e.class, "InvalidArgumentException");
    assert_eq!(
        e.message.to_string_lossy(),
        "An object was expected, but got \"string\"."
    );
}

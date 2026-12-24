//! What the bundle's attributes take and refuse, against
//! `(new ReflectionClass($class))->getAttributes()[0]->newInstance()` run
//! on PHP 8.4.27. PHP's messages also name the place of the attribute
//! (`, called in %s on line %d`).
//!
//! Upstream: none

use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use php2rs_doctrine_doctrinebundle::attribute::{
    AsDbalType, AsDoctrineListener, AsEntityListener, AsMiddleware,
};
use symfony_dependency_injection::Error;
use symfony_dependency_injection::class_metadata::AttributeMetadata;

fn attribute(class: &str, arguments: PhpArray) -> AttributeMetadata {
    AttributeMetadata {
        class: class.to_owned(),
        arguments,
    }
}

fn listener(arguments: PhpArray) -> Result<AsDoctrineListener, Error> {
    AsDoctrineListener::from_attribute(&attribute(AsDoctrineListener::CLASS, arguments))
}

fn entity_listener(arguments: PhpArray) -> Result<AsEntityListener, Error> {
    AsEntityListener::from_attribute(&attribute(AsEntityListener::CLASS, arguments))
}

#[test]
fn as_doctrine_listener_reads_positional_and_coerced_arguments() {
    assert_eq!(
        listener(php_array!["e", "5"]).unwrap(),
        AsDoctrineListener {
            event: "e".to_owned(),
            priority: Some(5),
            connection: None,
            before: Value::Null,
            after: Value::Null,
        }
    );
}

#[test]
fn as_doctrine_listener_refuses_what_php_refuses() {
    let class = AsDoctrineListener::CLASS;
    for (arguments, message) in [
        (
            PhpArray::new(),
            format!(
                "Too few arguments to function {class}::__construct(), 0 passed and at least 1 expected"
            ),
        ),
        (
            php_array![Value::Array(PhpArray::new())],
            format!(
                "{class}::__construct(): Argument #1 ($event) must be of type string, array given"
            ),
        ),
        (
            php_array![0_i64 => "e", "priority" => "x"],
            format!(
                "{class}::__construct(): Argument #2 ($priority) must be of type ?int, string given"
            ),
        ),
        (
            php_array![0_i64 => "e", "foo" => 1_i64],
            "Unknown named parameter $foo".to_owned(),
        ),
        (
            php_array![0_i64 => "e", "event" => "f"],
            "Named parameter $event overwrites previous argument".to_owned(),
        ),
        (
            php_array!["event" => Value::Null],
            format!(
                "{class}::__construct(): Argument #1 ($event) must be of type string, null given"
            ),
        ),
        (
            php_array!["priority" => 1_i64],
            format!("{class}::__construct(): Argument #1 ($event) not passed"),
        ),
    ] {
        assert_eq!(listener(arguments).unwrap_err().message(), message);
    }
}

#[test]
fn as_dbal_type_ignores_more_positional_arguments() {
    assert_eq!(
        AsDbalType::from_attribute(&attribute(AsDbalType::CLASS, php_array!["a", "b", "c"]))
            .unwrap(),
        AsDbalType {
            name: Some("a".to_owned()),
            connection: Some("b".to_owned()),
        }
    );
}

#[test]
fn as_middleware_takes_only_an_array_of_connections() {
    assert_eq!(
        AsMiddleware::from_attribute(&attribute(AsMiddleware::CLASS, php_array!["a"]))
            .unwrap_err()
            .message(),
        format!(
            "{}::__construct(): Argument #1 ($connections) must be of type array, string given",
            AsMiddleware::CLASS
        )
    );
}

#[test]
fn as_entity_listener_coerces_scalars() {
    let read = entity_listener(php_array!["lazy" => "x", "priority" => 1.5_f64]).unwrap();
    assert_eq!((read.lazy, read.priority), (Some(true), Some(1)));
    let read = entity_listener(php_array!["priority" => " 7 "]).unwrap();
    assert_eq!(read.priority, Some(7));
    assert_eq!(
        entity_listener(php_array!["lazy" => Value::Array(PhpArray::new())])
            .unwrap_err()
            .message(),
        format!(
            "{}::__construct(): Argument #3 ($lazy) must be of type ?bool, array given",
            AsEntityListener::CLASS
        )
    );
}

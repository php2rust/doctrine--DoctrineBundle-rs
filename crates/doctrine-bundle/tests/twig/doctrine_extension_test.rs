//! `DoctrineExtensionTest`: the query parameters the profiler's
//! templates replace and escape.
//!
//! Upstream: doctrine/doctrine-bundle tests/Twig/DoctrineExtensionTest.php

use php2rs_compatibility_tools::value::{PhpArray, PhpObject, PhpString, Value, php_array};
use php2rs_doctrine_doctrinebundle::twig::doctrine_extension::DoctrineExtension;
use twig::interpreter::functions::missing;

/// `class DummyClass` (a `\Stringable` holding its string).
#[derive(Debug)]
struct DummyClass {
    str: &'static str,
}

impl PhpObject for DummyClass {
    fn class(&self) -> &'static str {
        "Doctrine\\Bundle\\DoctrineBundle\\Tests\\Twig\\DummyClass"
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    fn to_php_string(&self) -> Option<PhpString> {
        Some(PhpString::from(self.str))
    }
}

/// `pack('H*', '9d40b8c1417f42d099af4782ec4b20b6')`.
fn binary_string() -> Value {
    Value::String(PhpString::from(
        [
            0x9d, 0x40, 0xb8, 0xc1, 0x41, 0x7f, 0x42, 0xd0, 0x99, 0xaf, 0x47, 0x82, 0xec, 0x4b,
            0x20, 0xb6,
        ]
        .to_vec(),
    ))
}

/// `$extension->replaceQueryParameters($query, $parameters)`.
fn replace(query: &str, parameters: &PhpArray) -> String {
    String::from_utf8(DoctrineExtension::replace_query_parameters(
        query.as_bytes(),
        parameters,
    ))
    .unwrap()
}

/// `(string) DoctrineExtension::escapeFunction($parameter)`.
fn escape(parameter: &Value) -> String {
    DoctrineExtension::escape_function(parameter)
        .to_php_string()
        .unwrap()
        .to_string_lossy()
        .into_owned()
}

#[test]
fn testReplaceQueryParametersWithPostgresCasting() {
    let result = replace("a=? OR (1)::string OR b=?", &php_array![1, 2]);
    assert_eq!(result, "a=1 OR (1)::string OR b=2");
}

#[test]
fn testReplaceQueryParametersWithNonSequentialNumericKeys() {
    let result = replace("a=? OR b=?", &php_array! { 2 => 1, 5 => 2 });
    assert_eq!(result, "a=1 OR b=2");
}

#[test]
fn testReplaceQueryParameters() {
    let result = replace("a=? OR b=?", &php_array![1, 2]);
    assert_eq!(result, "a=1 OR b=2");
}

#[test]
fn testReplaceQueryParametersWithNamedIndex() {
    let result = replace("a=:a OR b=:b", &php_array! { "a" => 1, "b" => 2 });
    assert_eq!(result, "a=1 OR b=2");
}

#[test]
fn testReplaceQueryParametersWithEmptyArray() {
    let result = replace("IN (?)", &php_array![php_array![]]);
    assert_eq!(result, "IN (NULL)");
}

#[test]
fn testReplaceQueryParametersWithEscapedParameterPlaceholder() {
    let result = replace("column->>field ?? ?", &php_array!["foo"]);
    assert_eq!(result, "column->>field ?? 'foo'");
}

#[test]
fn testEscapeBinaryParameter() {
    assert_eq!(
        escape(&binary_string()),
        "0x9D40B8C1417F42D099AF4782EC4B20B6"
    );
}

#[test]
fn testEscapeStringParameter() {
    assert_eq!(escape(&Value::from("test string")), "'test string'");
}

#[test]
fn testEscapeArrayParameter() {
    let parameter = php_array![
        1,
        Value::Null,
        "test",
        Value::new_object(DummyClass { str: "foo" }),
        php_array![]
    ];
    assert_eq!(
        escape(&Value::Array(parameter)),
        "1, NULL, 'test', foo, NULL"
    );
}

#[test]
fn testEscapeObjectParameter() {
    let object = Value::new_object(DummyClass { str: "bar" });
    assert_eq!(escape(&object), "bar");
}

#[test]
fn testEscapeNullParameter() {
    assert_eq!(escape(&Value::Null), "NULL");
}

#[test]
fn testEscapeBooleanParameter() {
    assert_eq!(escape(&Value::Bool(true)), "1");
}

#[test]
fn testNoEscapeFloatParameter() {
    assert_eq!(
        DoctrineExtension::escape_function(&Value::Float(1.1)),
        Value::Float(1.1)
    );
}

#[test]
fn testReplaceBinaryParameterAfterEscaping() {
    let result = replace("column = ?", &php_array![binary_string()]);
    assert_eq!(result, "column = 0x9D40B8C1417F42D099AF4782EC4B20B6");
}

/// A template that is read at run time can use each filter.
#[test]
fn each_filter_has_a_named_function() {
    assert_eq!(missing(&DoctrineExtension), Vec::<String>::new());
}

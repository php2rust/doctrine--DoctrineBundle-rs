//! The `doctrine` tree against PHP: the processed configuration (or the
//! exception) and the deprecations for each recorded case, and the
//! YAML, XML and JSON schema dumps (`scripts/record.sh configuration`,
//! `tests/data/configuration.json`).
//! Each case and each dump is built with the recorded `$debug`.
//!
//! Upstream: none

use std::sync::LazyLock;

use php2rs_compatibility_tools::value::json::{JSON_UNESCAPED_SLASHES, encode};
use php2rs_compatibility_tools::value::vectors::{Outcome, base64, decode, outcome};
use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_doctrine_doctrinebundle::dependency_injection::configuration::Configuration;
use rstest::rstest;
use serde_json::Value as Json;
use symfony_config::definition::dumper::{
    JsonSchemaDumper, XmlReferenceDumper, YamlReferenceDumper,
};
use symfony_config::{ConfigurationInterface as _, Processor};

static DATA: LazyLock<Json> = LazyLock::new(|| {
    serde_json::from_str(include_str!("data/configuration.json")).expect("configuration.json")
});

#[test]
fn processed_configurations() {
    let mut failures = Vec::new();
    let cases = DATA["cases"].as_array().expect("cases");
    for case in cases {
        let name = case[0].as_str().expect("name");
        let debug = case[1].as_bool().expect("debug");
        let Value::Array(configs) = decode(&case[2]).expect("configs") else {
            panic!("{name}: configs");
        };
        let expected = outcome(&case[3]).expect("outcome");
        let expected_deprecations: Vec<String> = case[4]
            .as_array()
            .expect("deprecations")
            .iter()
            .filter_map(|d| d.as_str())
            .filter(|d| d.starts_with("Since "))
            .map(str::to_owned)
            .collect();

        let (result, deprecations) = symfony_deprecation_contracts::collect(|| {
            Processor::new().process_configuration(&Configuration::new(debug), &configs)
        });
        let deprecations: Vec<String> = deprecations
            .iter()
            .map(|d| String::from_utf8_lossy(&d.message).into_owned())
            .collect();
        let actual = match result {
            Ok(config) => Outcome::Value(Value::Array(config)),
            Err(e) => Outcome::Throws {
                class: e.class().name().to_owned(),
                message: String::from_utf8_lossy(e.get_message()).into_owned(),
            },
        };
        let same = match (&expected, &actual) {
            (Outcome::Value(e), Outcome::Value(a)) => e.identical(a),
            (
                Outcome::Throws { class, message },
                Outcome::Throws {
                    class: actual_class,
                    message: actual_message,
                },
            ) => class == actual_class && message == actual_message,
            _ => false,
        };
        if !same {
            failures.push(format!("{name}:\n  php:  {expected:?}\n  rust: {actual:?}"));
        } else if deprecations != expected_deprecations {
            failures.push(format!(
                "{name}: deprecations\n  php:  {expected_deprecations:?}\n  rust: {deprecations:?}"
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} cases differ:\n{}",
        failures.len(),
        cases.len(),
        failures.join("\n")
    );
}

/// The recorded dump `key` ("yaml" or "xml") for each `$debug`.
fn dumps(key: &str) -> Vec<(bool, String)> {
    DATA["dumps"]
        .as_array()
        .expect("dumps")
        .iter()
        .map(|dump| {
            let text = base64(dump[key].as_str().expect(key)).expect("base64");
            (
                dump["debug"].as_bool().expect("debug"),
                String::from_utf8(text).expect("utf-8"),
            )
        })
        .collect()
}

#[rstest]
#[case::no_debug(0)]
#[case::debug(1)]
fn yaml_reference_dump(#[case] index: usize) {
    let (debug, expected) = dumps("yaml").swap_remove(index);
    let dump = YamlReferenceDumper::new()
        .dump(&Configuration::new(debug))
        .expect("dump");

    assert_eq!(expected, String::from_utf8_lossy(&dump));
}

#[rstest]
#[case::no_debug(0)]
#[case::debug(1)]
fn xml_reference_dump(#[case] index: usize) {
    let (debug, expected) = dumps("xml").swap_remove(index);
    let dump = XmlReferenceDumper::new()
        .dump(&Configuration::new(debug), None)
        .expect("dump");

    assert_eq!(expected, String::from_utf8_lossy(&dump));
}

/// The single connection and the single entity manager are accepted in the
/// parent nodes (`acceptElementsAtParentLevel()`).
#[rstest]
#[case::no_debug(0)]
#[case::debug(1)]
fn json_schema_dump(#[case] index: usize) {
    let dump = &DATA["dumps"][index];
    let debug = dump["debug"].as_bool().expect("debug");
    let tree = Configuration::new(debug)
        .get_config_tree_builder()
        .and_then(|builder| builder.build_tree())
        .expect("tree");
    let schema = JsonSchemaDumper::new(Vec::new(), None)
        .dump(&tree, &PhpArray::new())
        .expect("dump");
    let schema = encode(&Value::Array(schema), JSON_UNESCAPED_SLASHES, 512).expect("JSON");

    let expected = dump["json_schema"].as_str().expect("json_schema");
    assert_eq!(Some(expected), schema.json.as_deref());
}

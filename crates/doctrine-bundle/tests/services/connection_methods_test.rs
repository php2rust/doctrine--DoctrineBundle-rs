//! The methods of the connection service, called by name on an `SQLite`
//! database in memory, against what PHP recorded
//! (`data/connection_methods.json`, `scripts/record.sh connection-methods`).
//!
//! Upstream: none (the behaviour of doctrine/dbal src/Connection.php)

use php2rs_compatibility_tools::value::{PhpArray, PhpObject, Thrown, Value, php_array};
use php2rs_doctrine_dbal::{Connection, DriverManager};
use php2rs_doctrine_doctrinebundle::services::connection::call_connection;
use rstest::rstest;
use serde_json::{Value as Json, json};

/// A case of `ParameterType` or `ArrayParameterType`.
#[derive(Debug)]
struct Case {
    class: String,
    name: String,
}

impl PhpObject for Case {
    fn class(&self) -> &str {
        &self.class
    }

    fn properties(&self) -> PhpArray {
        php_array!["name" => self.name.as_str()]
    }
}

fn value(json: &Json) -> Value {
    match json {
        Json::String(text) => match text.split_once("ParameterType::") {
            Some((prefix, name)) => Value::new_object(Case {
                class: format!("Doctrine\\DBAL\\{prefix}ParameterType"),
                name: name.to_owned(),
            }),
            None => text.as_str().into(),
        },
        Json::Array(values) => PhpArray::list(values.iter().map(value)).into(),
        Json::Object(values) => values
            .iter()
            .map(|(key, one)| (key.as_str(), value(one)))
            .collect::<PhpArray>()
            .into(),
        Json::Number(number) => number.as_i64().unwrap().into(),
        Json::Bool(value) => (*value).into(),
        Json::Null => Value::Null,
    }
}

fn json_of(value: &Value) -> Json {
    match value {
        Value::Array(array) if array.is_list() => array.values().map(json_of).collect(),
        Value::Array(array) => {
            let pairs = array.iter();
            let pairs = pairs.map(|(key, one)| {
                (
                    String::from_utf8_lossy(&key.bytes()).into_owned(),
                    json_of(one),
                )
            });
            Json::Object(pairs.collect())
        }
        Value::String(text) => text.to_string_lossy().into(),
        Value::Int(number) => (*number).into(),
        Value::Bool(value) => (*value).into(),
        _ => Json::Null,
    }
}

/// The answer of `[$method, $arguments, $methodOfTheResult]`.
fn answer(connection: &Connection, call: &Json) -> Result<Value, Thrown> {
    let arguments: Vec<Value> = call[1].as_array().unwrap().iter().map(value).collect();
    let answer = call_connection(connection, call[0].as_str().unwrap(), &arguments).unwrap()?;
    match call[2].as_str() {
        Some(method) => answer
            .as_object()
            .unwrap()
            .call_method(method, &[])
            .unwrap(),
        None => Ok(answer),
    }
}

#[rstest]
#[case::the_first_row("the first row")]
#[case::no_row("no row")]
#[case::all_rows("all rows")]
#[case::types_that_are_cases_of_an_enum("types that are cases of an enum")]
#[case::the_result_of_a_query("the result of a query")]
#[case::changes("changes")]
#[case::transactions("transactions")]
#[case::no_transaction("no transaction")]
#[case::savepoints("savepoints")]
#[case::the_connection("the connection")]
#[case::texts_and_values("texts and values")]
#[case::a_wrong_query("a wrong query")]
fn the_methods_answer_as_in_php(#[case] name: &str) {
    let recorded: Json =
        serde_json::from_str(include_str!("../data/connection_methods.json")).unwrap();
    let cases = recorded["cases"].as_array().unwrap();
    let case = cases.iter().find(|case| case["name"] == name).unwrap();
    let parameters = php_array!["driver" => "pdo_sqlite", "memory" => true];
    let connection = DriverManager::get_connection(parameters, None).unwrap();
    for call in recorded["set_up"].as_array().unwrap() {
        answer(&connection, call).unwrap();
    }

    let calls = case["calls"].as_array().unwrap().iter();
    let answers: Vec<Json> = calls
        .map(|call| match answer(&connection, call) {
            Ok(answer) => json!({"answer": json_of(&answer)}),
            Err(thrown) => {
                let message = thrown.message.to_string_lossy().into_owned();
                json!({"thrown": [thrown.class, message]})
            }
        })
        .collect();

    assert_eq!(answers, *case["answers"].as_array().unwrap());
}

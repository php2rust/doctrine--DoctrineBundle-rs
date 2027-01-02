//! The methods of the connection service, called by name on an `SQLite`
//! database in memory, against what PHP recorded
//! (`data/connection_methods.json`, `scripts/record.sh connection-methods`).
//!
//! Upstream: none (the behaviour of doctrine/dbal src/Connection.php)

#![expect(
    clippy::disallowed_types,
    reason = "the object of a connection shares it (Arc), as PHP shares objects"
)]

use std::sync::Arc;

use php2rs_compatibility_tools::value::object::Closure;
use php2rs_compatibility_tools::value::{PhpArray, PhpObject, Thrown, Value, php_array};
use php2rs_doctrine_dbal::{Connection, DriverManager};
use php2rs_doctrine_doctrinebundle::services::connection::{CONNECTION_METHODS, call_connection};
use php2rs_doctrine_doctrinebundle::services::object::{ServiceObject, SharedMethods};
use php2rs_doctrine_doctrinebundle::services::query_builder::{
    SHARED_METHODS, SharedConnection, call_shared,
};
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

/// A connection as an object of PHP, with the rows of the recording.
fn object(recorded: &Json) -> Value {
    fn shared(connection: Arc<Connection>) -> Value {
        ServiceObject::with_shared_methods(
            "Doctrine\\DBAL\\Connection",
            &[],
            connection,
            CONNECTION_METHODS,
            SharedMethods {
                names: SHARED_METHODS,
                call: |connection, name, arguments| {
                    let this = shared(Arc::clone(connection));
                    let connection: SharedConnection = Arc::clone(connection) as _;
                    call_shared(&connection, &this, name, arguments)
                },
            },
        )
    }

    let parameters = php_array!["driver" => "pdo_sqlite", "memory" => true];
    let connection = shared(Arc::new(
        DriverManager::get_connection(parameters, None).unwrap(),
    ));
    for set_up in recorded["set_up"].as_array().unwrap() {
        call(&connection, &set_up[0], &set_up[1]).unwrap();
    }
    connection
}

fn call(object: &Value, method: &Json, arguments: &Json) -> Result<Value, Thrown> {
    let arguments: Vec<Value> = arguments.as_array().unwrap().iter().map(value).collect();
    let method = method.as_str().unwrap().trim_matches(['*', '!']);
    let object = object.as_object().unwrap();
    object.call_method(method, &arguments).unwrap()
}

/// The text of an object, and each other value as JSON.
fn shown(value: &Value) -> Json {
    let text = value.as_object().and_then(|object| object.to_php_string());
    text.map_or_else(|| json_of(value), |text| text.to_string_lossy().into())
}

#[rstest]
#[case::select("select")]
#[case::joins("joins")]
#[case::groups("groups")]
#[case::a_list_of_values("a list of values")]
#[case::insert("insert")]
#[case::update("update")]
#[case::delete("delete")]
#[case::named_parameters("named parameters")]
#[case::expressions("expressions")]
#[case::a_prepared_statement("a prepared statement")]
#[case::a_prepared_statement_with_names("a prepared statement with names")]
#[case::rows_one_by_one("rows one by one")]
#[case::a_wrong_query("a wrong query")]
#[case::no_table("no table")]
fn a_query_builder_answers_as_in_php(#[case] name: &str) {
    let recorded: Json =
        serde_json::from_str(include_str!("../data/connection_methods.json")).unwrap();
    let chains = recorded["chains"].as_array().unwrap();
    let chain = chains.iter().find(|chain| chain["name"] == name).unwrap();
    let mut current = object(&recorded);
    let mut answers = Vec::new();
    for step in chain["calls"].as_array().unwrap() {
        let method = step[0].as_str().unwrap();
        match call(&current, &step[0], &step[1]) {
            Ok(answer) if method.starts_with('*') => {
                answers.push(json!({"answer": shown(&answer)}));
            }
            Ok(answer) if !method.ends_with('!') => current = answer,
            Ok(_) => {}
            Err(thrown) => {
                let message = thrown.message.to_string_lossy().into_owned();
                answers.push(json!({"thrown": [thrown.class, message]}));
            }
        }
    }

    assert_eq!(answers, *chain["answers"].as_array().unwrap());
}

#[rstest]
#[case::commit("commit", false)]
#[case::roll_back("roll back", true)]
fn transactional_ends_as_in_php(#[case] name: &str, #[case] fails: bool) {
    let recorded: Json =
        serde_json::from_str(include_str!("../data/connection_methods.json")).unwrap();
    let connection = object(&recorded);
    let work = Closure::throwing_object(move |arguments| {
        call(
            &arguments[0],
            &json!("executeStatement"),
            &json!(["DELETE FROM item"]),
        )?;
        if fails {
            Err(Thrown::new("DomainException", "no", 0))
        } else {
            Ok("done".into())
        }
    });

    let result = connection
        .as_object()
        .unwrap()
        .call_method("transactional", &[work])
        .unwrap();

    let answer = result.map_or_else(
        |thrown| thrown.message.to_string_lossy().into_owned().into(),
        |answer| json_of(&answer),
    );
    let number = call(
        &connection,
        &json!("fetchOne"),
        &json!(["SELECT COUNT(*) FROM item"]),
    );
    let is_active = call(&connection, &json!("isTransactionActive"), &json!([]));
    let ended = json!([
        answer,
        json_of(&number.unwrap()),
        json_of(&is_active.unwrap())
    ]);
    assert_eq!(ended, recorded["transactions"][name]);
}

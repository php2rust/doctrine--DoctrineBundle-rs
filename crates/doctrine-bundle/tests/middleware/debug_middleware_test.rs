//! `DebugMiddlewareTest`.
//!
//! The frames of the backtrace name Rust functions: the DBAL connection's
//! `executeQuery()` is `execute_query()` of the type
//! `php2rs_doctrine_dbal::Connection` (`std::any::type_name()`).
//!
//! Upstream: doctrine/doctrine-bundle tests/Middleware/DebugMiddlewareTest.php

#![expect(
    clippy::disallowed_types,
    reason = "the middleware shares the data holder (Arc)"
)]

use std::any::type_name;
use std::sync::Arc;

use php2rs_compatibility_tools::value::ops::to_float;
use php2rs_compatibility_tools::value::{Key, PhpArray, Value};
use php2rs_doctrine_dbal::schema::DefaultSchemaManagerFactory;
use php2rs_doctrine_dbal::{Configuration, Connection, DriverManager, ParameterTypes};
use php2rs_doctrine_doctrinebundle::middleware::{BacktraceDebugDataHolder, DebugMiddleware};
use php2rs_doctrine_orm::run_now::run_now;

/// `$record[$key] ?? null`.
fn field(record: &Value, key: &str) -> Value {
    match record {
        Value::Array(record) => record.get(&Key::from(key)).cloned().unwrap_or(Value::Null),
        _ => Value::Null,
    }
}

fn string(value: &Value) -> String {
    value
        .to_php_string()
        .map_or_else(String::new, |s| s.to_string_lossy().into_owned())
}

/// `$data['default'] ?? []`.
fn default(data: &PhpArray) -> PhpArray {
    match data.get(&Key::from("default")) {
        Some(Value::Array(list)) => list.clone(),
        _ => PhpArray::new(),
    }
}

#[test]
fn testData() {
    let mut configuration = Configuration::new();
    configuration.set_schema_manager_factory(Arc::new(DefaultSchemaManagerFactory));
    let debug_data_holder = Arc::new(BacktraceDebugDataHolder::new(vec!["default".to_owned()]));
    configuration.set_middlewares(vec![Arc::new(DebugMiddleware::new(
        Arc::clone(&debug_data_holder),
        None,
    ))]);

    let mut params = PhpArray::new();
    params.insert("driver", Value::from("pdo_sqlite"));
    params.insert("memory", Value::Bool(true));
    let conn = DriverManager::get_connection(params, Some(configuration)).unwrap();

    run_now(async {
        Ok(conn
            .execute_query(
            "CREATE TABLE products (\n    id INTEGER PRIMARY KEY,\n    name TEXT NOT NULL,\n    price REAL NOT NULL,\n    stock INTEGER NOT NULL\n);",
            &PhpArray::new(),
            &ParameterTypes::new(),
        )
        .await
        .map(|_| ()))
    })
    .unwrap()
    .unwrap();

    let data = debug_data_holder.get_data();
    assert_eq!(default(&data).len(), 1);

    let current = default(&data).get(&Key::Int(0)).cloned().unwrap();

    assert_eq!(
        string(&field(&current, "sql")).find("CREATE TABLE products"),
        Some(0)
    );
    assert_eq!(field(&current, "params"), Value::Array(PhpArray::new()));
    assert_eq!(field(&current, "types"), Value::Array(PhpArray::new()));
    assert!(to_float(&field(&current, "executionMS")) > 0.0);
    let backtrace = field(&current, "backtrace");
    let first = match &backtrace {
        Value::Array(backtrace) => backtrace.get(&Key::Int(0)).cloned().unwrap_or(Value::Null),
        _ => Value::Null,
    };
    assert_eq!(string(&field(&first, "class")), type_name::<Connection>());
    assert_eq!(string(&field(&first, "function")), "execute_query");

    debug_data_holder.reset();
    let data = debug_data_holder.get_data();
    assert_eq!(default(&data).len(), 0);
}

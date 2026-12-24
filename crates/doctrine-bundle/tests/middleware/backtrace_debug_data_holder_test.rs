//! `BacktraceDebugDataHolderTest`.
//!
//! The test case's methods are those of a type, as in PHP, so that the
//! frames of its calls name it: `self::class` is its Rust type path
//! (`std::any::type_name()`), which is the class of those frames.
//!
//! Upstream: doctrine/doctrine-bundle tests/Middleware/BacktraceDebugDataHolderTest.php

use std::any::type_name;

use php2rs_compatibility_tools::value::{Key, PhpArray, Value};
use php2rs_doctrine_doctrinebundle::middleware::BacktraceDebugDataHolder;
use symfony_doctrine_bridge::middleware::debug::Query;

/// `$array[$key] ?? []` of an array.
fn list(array: &PhpArray, key: &str) -> PhpArray {
    match array.get(&Key::from(key)) {
        Some(Value::Array(list)) => list.clone(),
        _ => PhpArray::new(),
    }
}

/// `$record[$key] ?? null`.
fn field(record: &Value, key: &str) -> Value {
    match record {
        Value::Array(record) => record.get(&Key::from(key)).cloned().unwrap_or(Value::Null),
        _ => Value::Null,
    }
}

fn at(list: &PhpArray, index: i64) -> Value {
    list.get(&Key::Int(index)).cloned().unwrap_or(Value::Null)
}

fn string(value: &Value) -> String {
    value
        .to_php_string()
        .map_or_else(String::new, |s| s.to_string_lossy().into_owned())
}

/// `class BacktraceDebugDataHolderTest extends TestCase`.
struct BacktraceDebugDataHolderTest;

#[expect(
    clippy::unused_self,
    reason = "PHPUnit's test methods: the frames name their type"
)]
impl BacktraceDebugDataHolderTest {
    fn testAddAndRetrieveData(&self) {
        let sut = BacktraceDebugDataHolder::new(Vec::new());
        sut.add_query("myconn", &Query::new("SELECT * FROM product"));

        let data = sut.get_data();
        assert_eq!(list(&data, "myconn").len(), 1);
        let current = at(&list(&data, "myconn"), 0);

        assert_eq!(
            string(&field(&current, "sql")).find("SELECT * FROM product"),
            Some(0)
        );
        assert_eq!(field(&current, "params"), Value::Array(PhpArray::new()));
        assert_eq!(field(&current, "types"), Value::Array(PhpArray::new()));
    }

    fn testReset(&self) {
        let sut = BacktraceDebugDataHolder::new(Vec::new());
        sut.add_query("myconn", &Query::new("SELECT * FROM product"));

        assert_eq!(list(&sut.get_data(), "myconn").len(), 1);
        sut.reset();
        assert_eq!(list(&sut.get_data(), "myconn").len(), 0);
    }

    #[inline(never)]
    fn testBacktracesEnabled(&self) {
        let sut = BacktraceDebugDataHolder::new(vec!["myconn2".to_owned()]);
        self.funcForBacktraceGeneration(&sut);

        let data = sut.get_data();
        assert_eq!(list(&data, "myconn1").len(), 1);
        assert_eq!(list(&data, "myconn2").len(), 1);
        let current_conn1 = at(&list(&data, "myconn1"), 0);
        let current_conn2 = at(&list(&data, "myconn2"), 0);

        let count = |value: Value| match value {
            Value::Array(array) => array.len(),
            _ => 0,
        };
        assert_eq!(count(field(&current_conn1, "backtrace")), 0);
        assert!(count(field(&current_conn2, "backtrace")) > 0);

        let Value::Array(backtrace) = field(&current_conn2, "backtrace") else {
            panic!("a backtrace");
        };
        let last_call = at(&backtrace, 0);
        assert_eq!(
            string(&field(&last_call, "class")),
            type_name::<Self>(),
            "{backtrace:?}"
        );
        assert_eq!(
            string(&field(&last_call, "function")),
            "testBacktracesEnabled"
        );
    }

    #[inline(never)]
    fn funcForBacktraceGeneration(&self, sut: &BacktraceDebugDataHolder) {
        sut.add_query("myconn1", &Query::new("SELECT * FROM product"));
        sut.add_query("myconn2", &Query::new("SELECT * FROM car"));
    }
}

#[test]
fn testAddAndRetrieveData() {
    BacktraceDebugDataHolderTest.testAddAndRetrieveData();
}

#[test]
fn testReset() {
    BacktraceDebugDataHolderTest.testReset();
}

#[test]
fn testBacktracesEnabled() {
    BacktraceDebugDataHolderTest.testBacktracesEnabled();
}

//! `LockStoreSchemaListenerTest`: the lock stores the schema listener
//! gets, in a container that `FrameworkExtension` and `DoctrineExtension`
//! load ([`extensions_container`]).
//!
//! Upstream: doctrine/doctrine-bundle tests/LockStoreSchemaListenerTest.php

use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use rstest::rstest;
use symfony_dependency_injection::alias::Alias;
use symfony_dependency_injection::argument::IteratorArgument;

use crate::test_kernel::extensions_container;

#[rstest]
#[case(&[], 0)]
#[case(&[Value::from("flock")], 1)]
fn testLockStoreSchemaSubscriberWiring(#[case] lock: &[Value], #[case] expected_count: usize) {
    let mut container = extensions_container(
        PhpArray::new(),
        false,
        |_| {},
        &[],
        lock,
        php_array!["dbal" => PhpArray::new(), "orm" => PhpArray::new()],
    );

    container
        .set_alias(
            "test_subscriber_lock_alias",
            Alias::new("doctrine.orm.listeners.lock_store_schema_listener", true),
        )
        .unwrap();
    container.compile(false).unwrap();

    let argument = container
        .find_definition("test_subscriber_lock_alias")
        .unwrap()
        .argument(0)
        .unwrap();
    let values = IteratorArgument::from_value(&argument).unwrap().values();
    assert_eq!(values.len(), expected_count);
}

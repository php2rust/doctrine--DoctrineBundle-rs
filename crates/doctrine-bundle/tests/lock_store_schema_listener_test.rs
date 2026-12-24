//! `LockStoreSchemaListenerTest`: the lock stores the schema listener
//! gets, in a container that `FrameworkExtension` and `DoctrineExtension`
//! load ([`extensions_container`]).
//!
//! Upstream: doctrine/doctrine-bundle tests/LockStoreSchemaListenerTest.php

use php2rs_compatibility_tools::value::{PhpArray, php_array};
use rstest::rstest;
use symfony_dependency_injection::alias::Alias;
use symfony_dependency_injection::argument::IteratorArgument;

use crate::test_kernel::extensions_container;

#[rstest]
#[case(PhpArray::new(), 0)]
#[case(php_array!["lock" => "flock"], 1)]
fn testLockStoreSchemaSubscriberWiring(#[case] config: PhpArray, #[case] expected_count: usize) {
    // symfony/cache has no CacheBundle, symfony/lock no LockBundle.
    let mut framework = php_array![
        "http_method_override" => false,
        "php_errors" => php_array!["log" => true],
        "handle_all_throwables" => true,
    ];
    for (key, value) in config.iter() {
        if framework.get(key).is_none() {
            framework.insert(key.clone(), value.clone());
        }
    }

    let mut container = extensions_container(
        PhpArray::new(),
        false,
        |_| {},
        framework,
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

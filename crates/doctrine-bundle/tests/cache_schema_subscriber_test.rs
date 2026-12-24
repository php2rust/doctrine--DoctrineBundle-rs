//! `CacheSchemaSubscriberTest`: `CacheSchemaSubscriberPass` gives the
//! schema listener the `doctrine_dbal` cache pools of a container that
//! `FrameworkExtension` and `DoctrineExtension` load
//! ([`extensions_container`]). symfony/cache has no `CacheBundle` in the
//! recorded install: the pools are `FrameworkBundle`'s `cache` config.
//!
//! Upstream: doctrine/doctrine-bundle tests/CacheSchemaSubscriberTest.php

use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use php2rs_doctrine_doctrinebundle::dependency_injection::compiler::CacheSchemaSubscriberPass;
use symfony_dependency_injection::Reference;
use symfony_dependency_injection::alias::Alias;
use symfony_dependency_injection::compiler::{Pass, PassType};

use crate::test_kernel::extensions_container;

#[test]
fn testSchemaSubscriberWiring() {
    let mut framework_config = php_array![
        "http_method_override" => false,
        "handle_all_throwables" => true,
        "php_errors" => php_array!["log" => true],
    ];

    let cache_config = php_array![
        "pools" => php_array![
            "my_cache_adapter" => php_array!["adapter" => "cache.adapter.doctrine_dbal"],
        ],
    ];

    framework_config.insert("cache", Value::Array(cache_config));

    let mut container = extensions_container(
        PhpArray::new(),
        false,
        |_| {},
        framework_config,
        php_array![
            "dbal" => PhpArray::new(),
            "orm" => PhpArray::new(),
        ],
    );

    container
        .set_alias(
            "test_subscriber_alias",
            Alias::new(
                "doctrine.orm.listeners.doctrine_dbal_cache_adapter_schema_listener",
                true,
            ),
        )
        .unwrap();
    // prevent my_cache_adapter from inlining
    container
        .register("uses_my_cache_adapter", Some("stdClass"))
        .unwrap()
        .add_argument(Reference::new("my_cache_adapter"))
        .set_public(true);
    container
        .add_compiler_pass(
            Pass::new(CacheSchemaSubscriberPass),
            PassType::BeforeRemoving,
            -10,
        )
        .unwrap();
    container.compile(false).unwrap();

    // check that PdoAdapter service is injected as an argument
    let definition = container.find_definition("test_subscriber_alias").unwrap();
    // assertEquals(): the references compared by their contents.
    assert_eq!(
        format!("{:?}", definition.argument(0).unwrap()),
        format!(
            "{:?}",
            Value::Array(php_array![0 => Value::from(Reference::new("my_cache_adapter"))])
        )
    );
}

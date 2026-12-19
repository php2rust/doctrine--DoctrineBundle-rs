//! Symfony's `ArrayAdapter` is one class for the whole application: the
//! bundle registers symfony/cache's constructor, whose service the cache
//! component and the ORM both read.
//!
//! Upstream: none

use doctrine_bundle::services::orm::{cache_pool, pool_class};
use doctrine_bundle::services::run_time_classes;
use php_value::{PhpArray, Value};
use symfony_cache::array_adapter::{ArrayAdapter, ArrayAdapterObject};

const PHP_ARRAY_ADAPTER: &str = "Symfony\\Component\\Cache\\Adapter\\PhpArrayAdapter";

/// `new $class(...$arguments)`.
fn create(class: &str, arguments: &PhpArray) -> Value {
    let metadata = run_time_classes().class(class).unwrap();
    metadata
        .constructor
        .as_ref()
        .unwrap()
        .call(arguments)
        .unwrap()
}

#[test]
fn the_array_adapter_is_the_cache_components() {
    let service = create(ArrayAdapter::CLASS, &PhpArray::list([Value::Int(60)]));
    let adapter = ArrayAdapterObject::adapter(&service).unwrap();
    assert_eq!(adapter.default_lifetime(), 60);

    let pool = cache_pool(&service).unwrap();
    assert_eq!(pool_class(&pool).as_deref(), Some(ArrayAdapter::CLASS));
}

#[test]
fn a_php_array_adapter_falls_back_to_the_array_adapter() {
    let fallback = create(ArrayAdapter::CLASS, &PhpArray::new());
    let arguments = PhpArray::list([Value::from("metadata.php"), fallback]);
    let pool = cache_pool(&create(PHP_ARRAY_ADAPTER, &arguments)).unwrap();
    assert_eq!(pool_class(&pool).as_deref(), Some(PHP_ARRAY_ADAPTER));
}

//! The naming and quote strategies of `config/orm.php` in a booted kernel.
//!
//! Upstream: none

use php2rs_compatibility_tools::value::php_array;
use symfony_dependency_injection::kernel::KernelInterface as _;
use symfony_dependency_injection::service_object::initialize_lazy_object;
use symfony_doctrine_bridge::form::values::ObjectManagerObject;

use crate::test_kernel::{TestKernel, doctrine_orm, get};

/// `$em->getConfiguration()->getNamingStrategy()->classToTableName(...)`
/// for the kernel's `naming_strategy`.
fn table_name(strategy: &'static str) -> String {
    let kernel = TestKernel::functional_with(move |container| {
        doctrine_orm(
            container,
            php_array![
                "naming_strategy" => strategy,
                "quote_strategy" => "doctrine.orm.quote_strategy.ansi",
            ],
        )
    })
    .boot();
    let service = get(
        &kernel.get_container().unwrap(),
        "doctrine.orm.default_entity_manager",
    );
    let service = initialize_lazy_object(&service).unwrap();
    let em = ObjectManagerObject::entity_manager_of(&service).unwrap();
    let name = em
        .get_configuration()
        .get_naming_strategy()
        .class_to_table_name("App\\Entity\\BlogPost");
    kernel.shutdown().unwrap();
    name
}

#[test]
fn naming_strategies_of_the_configuration() {
    for (strategy, table) in [
        ("doctrine.orm.naming_strategy.default", "BlogPost"),
        ("doctrine.orm.naming_strategy.underscore", "blog_post"),
        (
            "doctrine.orm.naming_strategy.underscore_number_aware",
            "blog_post",
        ),
    ] {
        assert_eq!(table_name(strategy), table, "{strategy}");
    }
}

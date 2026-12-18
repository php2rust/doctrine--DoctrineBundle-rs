//! Tests of php2rust-doctrine-bundle: the upstream tests, ported. One
//! binary; each `tests/*.rs` file is a module.
//!
//! Upstream: none

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    non_snake_case,
    reason = "test code: PHPUnit's test names, and a panic is a test failure"
)]

mod abstract_doctrine_extension_test_case;
mod bundle_configuration_builder;
mod compiler {
    mod decorated_entity_managers_pass_test;
    mod doctrine_orm_mappings_pass_test;
    mod entity_auto_discovery_pass_test;
    mod entity_listener_pass_test;
    mod entity_value_resolver_expression_language_provider_pass_test;
    mod middleware_pass_test;
    mod register_dbal_type_pass_test;
    mod remove_logging_middleware_pass_test;
    mod support;
}
mod configuration_recorded;
mod connection_factory_test;
mod data_collector {
    mod doctrine_data_collector_test;
}
mod dbal {
    mod regex_schema_asset_filter_test;
    mod schema_assets_filter_manager_test;
}
mod di_support;
mod doctrine_extension_test;
mod dump;
mod extension_recorded;
mod mapping {
    mod container_entity_listener_resolver_test;
}
mod middleware {
    mod backtrace_debug_data_holder_test;
    mod debug_middleware_test;
    mod idle_connection_middleware_test;
}
mod registry_test;
mod twig {
    mod doctrine_extension_test;
}
mod yaml_doctrine_extension_test;

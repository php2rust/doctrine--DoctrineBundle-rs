//! Tests of php2rs-doctrine-doctrinebundle: the upstream tests, ported. One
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
mod application_classes_test;
mod argument_resolver {
    mod entity_value_resolver_functional_kernel;
    mod entity_value_resolver_functional_test;
}
mod attribute_recorded;
mod bundle_configuration_builder;
mod bundle_test;
mod cache_schema_subscriber_test;
mod cache_warmer {
    mod doctrine_metadata_cache_warmer_test;
}
mod command {
    mod create_database_doctrine_test;
    mod drop_database_doctrine_test;
    mod proxy {
        mod info_doctrine_command_test;
    }
    mod support;
}
mod compiler {
    mod decorated_entity_managers_pass_test;
    mod doctrine_orm_mappings_pass_test;
    mod entity_auto_discovery_pass_test;
    mod entity_listener_pass_test;
    mod entity_value_resolver_expression_language_provider_pass_test;
    mod id_generator_pass_test;
    mod middleware_pass_test;
    mod register_dbal_type_pass_test;
    mod remove_logging_middleware_pass_test;
    mod support;
}
mod configuration_recorded;
mod connection_factory_test;
mod container_test;
mod controller {
    mod profiler_controller_recorded;
}
mod data_collector {
    mod doctrine_data_collector_test;
}
mod dbal {
    mod manager_registry_aware_connection_provider_recorded;
    mod regex_schema_asset_filter_test;
    mod schema_assets_filter_manager_test;
}
mod di_support;
mod doctrine_extension_test;
mod dump;
mod event_manager_test;
mod extension_recorded;
mod lock_store_schema_listener_test;
mod mapping {
    mod container_entity_listener_resolver_test;
}
mod middleware {
    mod backtrace_debug_data_holder_test;
    mod debug_middleware_test;
    mod idle_connection_middleware_test;
}
mod orm_fixtures;
#[cfg(feature = "web-profiler")]
mod profiler_test;
mod property_info {
    mod doctrine_extractor_test;
}
mod registry_test;
mod service_repository_test;
mod repository {
    mod container_repository_factory_test;
    mod service_entity_repository_test;
}
mod services {
    mod application_test;
    mod cache_pool_test;
    mod configuration_test;
    mod connection_methods_test;
    mod constraints_test;
    mod expression_language_recorded;
    #[cfg(feature = "messenger")]
    mod messenger_test;
    mod schema_listeners_test;
    mod second_level_cache_test;
    #[cfg(feature = "security-bundle")]
    mod security_test;
    #[cfg(feature = "serializer")]
    mod serializer_test;
    mod strategies_test;
}
mod stub_entity_manager;
mod test_case;
mod test_case_all_public_compiler_pass;
mod test_kernel;
mod twig {
    mod doctrine_extension_test;
}
mod xml_schema_test;
mod yaml_doctrine_extension_test;

//! Port of Doctrine\Bundle\DoctrineBundle\DependencyInjection\Compiler:
//! the bundle's compiler passes.
//!
//! Upstream: none

pub mod cache_schema_subscriber_pass;
pub mod dbal_schema_filter_pass;
pub mod decorated_entity_managers_pass;
pub mod doctrine_orm_mappings_pass;
pub mod entity_auto_discovery_pass;
pub mod entity_listener_pass;
pub mod entity_value_resolver_expression_language_provider_pass;
pub mod id_generator_pass;
pub mod middlewares_pass;
pub mod register_dbal_type_pass;
pub mod remove_logging_middleware_pass;
pub mod remove_profiler_controller_pass;
pub mod service_repository_compiler_pass;

pub use cache_schema_subscriber_pass::CacheSchemaSubscriberPass;
pub use dbal_schema_filter_pass::DbalSchemaFilterPass;
pub use decorated_entity_managers_pass::DecoratedEntityManagersPass;
pub use doctrine_orm_mappings_pass::{DoctrineOrmMappingsPass, MappedClasses, MappedNamespace};
pub use entity_auto_discovery_pass::EntityAutoDiscoveryPass;
pub use entity_listener_pass::EntityListenerPass;
pub use entity_value_resolver_expression_language_provider_pass::EntityValueResolverExpressionLanguageProviderPass;
pub use id_generator_pass::IdGeneratorPass;
pub use middlewares_pass::MiddlewaresPass;
pub use register_dbal_type_pass::RegisterDbalTypePass;
pub use remove_logging_middleware_pass::RemoveLoggingMiddlewarePass;
pub use remove_profiler_controller_pass::RemoveProfilerControllerPass;
pub use service_repository_compiler_pass::ServiceRepositoryCompilerPass;

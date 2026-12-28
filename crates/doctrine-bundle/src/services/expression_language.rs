//! `ExpressionLanguage` as a service.
//!
//! It is the entity value resolver's (`doctrine.orm.entity_value_resolver.expression_language`), which gets
//! its providers from `registerProvider()` calls. The object is the one of
//! symfony-http-kernel, which `CompiledExpressionLanguage` decorates.
//!
//! A provider is a service that [`expression_function_provider`] made (an
//! application's class that implements
//! `ExpressionFunctionProviderInterface`, with its Rust functions).
//!
//! PHP saves the parsed expressions in the pool it is given
//! (`cache.system`'s, so that the next process does not parse them). A
//! parsed expression has no serialized form here: each process parses an
//! expression once and keeps it, and the pool is not written to.
//!
//! Upstream: none

#![expect(
    clippy::disallowed_types,
    reason = "a service is shared by the container and the services that get it (Arc), as PHP shares objects"
)]

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Thrown, Value};
use symfony_dependency_injection::class_metadata::ClassRegistry;
use symfony_doctrine_bridge::argument_resolver::entity_value_resolver::ExpressionEvaluator;
use symfony_expression_language::expression_function::ExpressionFunctionProvider;
use symfony_expression_language::expression_language::ExpressionLanguage;
pub use symfony_http_kernel::expression_services::EXPRESSION_LANGUAGE;
use symfony_http_kernel::expression_services::{self, FunctionProviderObject};

use super::repository::with_repository;

/// A provider a service can hold.
pub type SharedProvider = dyn ExpressionFunctionProvider + Send + Sync;

/// The service of class `class`, which implements
/// `ExpressionFunctionProviderInterface` with `provider`'s functions.
pub fn expression_function_provider(class: &'static str, provider: Arc<SharedProvider>) -> Value {
    FunctionProviderObject::value(class, provider)
}

/// `$language->evaluate(...)`, for the value resolvers.
#[must_use]
pub fn evaluator(language: Arc<ExpressionLanguage>) -> ExpressionEvaluator {
    Arc::new(move |expression, values| {
        language
            .evaluate(expression, &with_repository(values)?)
            .map_err(|e| Thrown::new(e.class().name(), e.message().clone(), 0))
    })
}

/// The constructors of `ExpressionLanguage` and its providers, which a
/// container without `FrameworkBundle` does not have.
pub(super) fn register(registry: &mut ClassRegistry) {
    expression_services::register_classes(registry);
}

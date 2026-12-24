//! `ExpressionLanguage` as a service: the entity value resolver's
//! (`doctrine.orm.entity_value_resolver.expression_language`), which gets
//! its providers from `registerProvider()` calls.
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

use std::fmt;
use std::sync::{Arc, PoisonError, RwLock};

use php2rs_compatibility_tools::value::constants::Registry;
use php2rs_compatibility_tools::value::{PhpArray, PhpObject, Thrown, Value};
use symfony_dependency_injection::class_metadata::ClassRegistry;
use symfony_doctrine_bridge::argument_resolver::entity_value_resolver::ExpressionEvaluator;
use symfony_expression_language::expression_function::ExpressionFunctionProvider;
use symfony_expression_language::expression_language::ExpressionLanguage;
use symfony_expression_language::syntax_error::Error;

use super::object::ServiceObject;
use super::repository::with_repository;
use super::{add, argument};

/// `ExpressionLanguage::class`.
pub const EXPRESSION_LANGUAGE: &str = "Symfony\\Component\\ExpressionLanguage\\ExpressionLanguage";

/// `ExpressionFunctionProviderInterface::class`.
const PROVIDER: &str =
    "Symfony\\Component\\ExpressionLanguage\\ExpressionFunctionProviderInterface";

/// A provider a service can hold.
pub type SharedProvider = dyn ExpressionFunctionProvider + Send + Sync;

/// The service of class `class`, which implements
/// `ExpressionFunctionProviderInterface` with `provider`'s functions.
pub fn expression_function_provider(
    class: impl Into<String>,
    provider: Arc<SharedProvider>,
) -> Value {
    ServiceObject::value(class, &[PROVIDER], provider)
}

/// An `ExpressionLanguage` service.
pub struct ExpressionLanguageService {
    /// `$cache`: the pool the constructor got; `null` for the component's
    /// `ArrayAdapter`.
    cache: Value,
    language: Arc<RwLock<ExpressionLanguage>>,
}

impl fmt::Debug for ExpressionLanguageService {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ExpressionLanguageService")
            .finish_non_exhaustive()
    }
}

/// The component's exception as PHP's object.
fn thrown(e: &Error) -> Thrown {
    Thrown::new(e.class().name(), e.message().clone(), 0)
}

impl ExpressionLanguageService {
    /// `new ExpressionLanguage($cache)`.
    #[must_use]
    pub fn new(cache: Value) -> Self {
        Self {
            cache,
            language: Arc::new(RwLock::new(ExpressionLanguage::with_constants(
                None,
                Registry::with_core(),
            ))),
        }
    }

    /// The service a value holds.
    #[must_use]
    pub fn of(value: &Value) -> Option<&Self> {
        value.as_object()?.downcast_ref::<Self>()
    }

    /// The pool given to the constructor.
    #[must_use]
    pub const fn cache(&self) -> &Value {
        &self.cache
    }

    /// `registerProvider($provider)`.
    ///
    /// # Errors
    ///
    /// PHP's `TypeError` when `$provider` is not a provider, and what the
    /// component throws once an expression was parsed.
    pub fn register_provider(&self, provider: &Value) -> Result<(), Thrown> {
        let Some(provider) = ServiceObject::<SharedProvider>::of(provider) else {
            return Err(Thrown::new(
                "TypeError",
                format!(
                    "{EXPRESSION_LANGUAGE}::registerProvider(): Argument #1 ($provider) must be of type {PROVIDER}, {} given",
                    provider.debug_type()
                ),
                0,
            ));
        };
        self.language
            .write()
            .unwrap_or_else(ignore_poison)
            .register_provider(&*provider)
            .map_err(|e| thrown(&e))
    }

    /// `evaluate(...)`, for the value resolvers.
    #[must_use]
    pub fn evaluator(&self) -> ExpressionEvaluator {
        let language = Arc::clone(&self.language);
        Arc::new(move |expression, values| {
            evaluate(&language, expression, &with_repository(values)?)
        })
    }
}

/// The guard of a poisoned lock: the data as the panic left it.
#[expect(
    clippy::disallowed_methods,
    reason = "a panic in another thread leaves the data usable, as PHP has no poisoning"
)]
fn ignore_poison<T>(error: PoisonError<T>) -> T {
    error.into_inner()
}

/// `$language->evaluate($expression, $values)`.
fn evaluate(
    language: &RwLock<ExpressionLanguage>,
    expression: &str,
    values: &PhpArray,
) -> Result<Value, Thrown> {
    language
        .read()
        .unwrap_or_else(ignore_poison)
        .evaluate(expression, values)
        .map_err(|e| thrown(&e))
}

impl PhpObject for ExpressionLanguageService {
    fn class(&self) -> &str {
        EXPRESSION_LANGUAGE
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    fn methods(&self) -> Vec<String> {
        vec!["registerProvider".to_owned(), "evaluate".to_owned()]
    }

    fn call_method(&self, name: &str, arguments: &[Value]) -> Option<Result<Value, Thrown>> {
        if name.eq_ignore_ascii_case("registerProvider") {
            let provider = arguments.first().unwrap_or(&Value::Null);
            return Some(self.register_provider(provider).map(|()| Value::Null));
        }
        if name.eq_ignore_ascii_case("evaluate") {
            let expression = arguments.first().and_then(Value::to_php_string);
            let values = arguments.get(1).and_then(Value::as_array).cloned();
            return Some(evaluate(
                &self.language,
                &expression.unwrap_or_default().to_string_lossy(),
                &values.unwrap_or_default(),
            ));
        }
        None
    }
}

/// `new ExpressionLanguage($cache)`.
pub(super) fn register(registry: &mut ClassRegistry) {
    add(registry, EXPRESSION_LANGUAGE, |arguments| {
        Ok(Value::new_object(ExpressionLanguageService::new(argument(
            arguments, 0, "cache",
        ))))
    });
}

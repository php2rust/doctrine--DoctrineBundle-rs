//! `ExpressionLanguage` as a service: `registerProvider()` and
//! `evaluate()` as method calls.
//!
//! Upstream: none

#![expect(
    clippy::disallowed_types,
    reason = "the service shares its provider (Arc)"
)]

use std::sync::Arc;

use php2rs_compatibility_tools::value::{PhpArray, PhpString, Thrown, Value, php_array};
use php2rs_doctrine_doctrinebundle::services::expression_language::{
    EXPRESSION_LANGUAGE, SharedProvider, evaluator, expression_function_provider,
};
use symfony_expression_language::expression_function::{
    ExpressionFunction, ExpressionFunctionProvider,
};
use symfony_expression_language::expression_language::ExpressionLanguage;
use symfony_expression_language::syntax_error::Error;
use symfony_http_kernel::expression_services::ExpressionLanguageObject;

struct AnswerProvider;

impl ExpressionFunctionProvider for AnswerProvider {
    fn functions(&self) -> Result<Vec<ExpressionFunction>, Error> {
        Ok(vec![ExpressionFunction::new(
            "answer",
            |_: &[PhpString]| Ok(PhpString::from("42")),
            |_: &PhpArray, _: &[Value]| Ok(Value::Int(42)),
        )])
    }
}

/// `new ExpressionLanguage()`.
fn expression_language() -> Value {
    ExpressionLanguageObject::value(EXPRESSION_LANGUAGE, Arc::new(ExpressionLanguage::new()))
}

/// `$service->$method(...$arguments)`.
fn call(service: &Value, method: &str, arguments: &[Value]) -> Result<Value, Thrown> {
    let object = service.as_object().unwrap();
    object.call_method(method, arguments).unwrap()
}

#[test]
fn a_registered_provider_s_functions_are_evaluated() {
    let service = expression_language();
    let provider: Arc<SharedProvider> = Arc::new(AnswerProvider);
    let provider = expression_function_provider("App\\AnswerProvider", provider);
    call(&service, "registerProvider", &[provider]).unwrap();

    let result = call(
        &service,
        "evaluate",
        &[
            Value::from("answer() + number"),
            Value::Array(php_array! { "number" => 1 }),
        ],
    )
    .unwrap();
    assert_eq!(Value::Int(43), result);

    let evaluator = evaluator(ExpressionLanguageObject::of(&service).unwrap());
    assert_eq!(
        Value::Int(42),
        evaluator("answer()", &PhpArray::new()).unwrap()
    );
}

#[test]
fn what_is_not_a_provider_is_a_type_error() {
    let service = expression_language();
    let e = call(&service, "registerProvider", &[Value::Int(1)]).unwrap_err();
    assert_eq!("TypeError", e.class);
    assert!(
        e.message.to_string_lossy().starts_with(&format!(
            "{EXPRESSION_LANGUAGE}::registerProvider(): Argument #1"
        )),
        "{e:?}"
    );
}

#[test]
fn a_syntax_error_is_the_component_s_exception() {
    let service = expression_language();
    let e = evaluator(ExpressionLanguageObject::of(&service).unwrap())("1 +", &PhpArray::new())
        .unwrap_err();
    assert_eq!(
        "Symfony\\Component\\ExpressionLanguage\\SyntaxError",
        e.class
    );
}

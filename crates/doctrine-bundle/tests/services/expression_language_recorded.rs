//! `ExpressionLanguage` as a service: `registerProvider()` and
//! `evaluate()` as method calls.
//!
//! Upstream: none

#![expect(
    clippy::disallowed_types,
    reason = "the service shares its provider (Arc)"
)]

use std::sync::Arc;

use php2rs_compatibility_tools::value::{PhpArray, PhpObject as _, PhpString, Value, php_array};
use php2rs_doctrine_doctrinebundle::services::expression_language::{
    EXPRESSION_LANGUAGE, ExpressionLanguageService, SharedProvider, expression_function_provider,
};
use symfony_expression_language::expression_function::{
    ExpressionFunction, ExpressionFunctionProvider,
};
use symfony_expression_language::syntax_error::Error;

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

#[test]
fn a_registered_provider_s_functions_are_evaluated() {
    let service = ExpressionLanguageService::new(Value::Null);
    let provider: Arc<SharedProvider> = Arc::new(AnswerProvider);
    let provider = expression_function_provider("App\\AnswerProvider", provider);
    service
        .call_method("registerProvider", &[provider])
        .unwrap()
        .unwrap();

    let result = service
        .call_method(
            "evaluate",
            &[
                Value::from("answer() + number"),
                Value::Array(php_array! { "number" => 1 }),
            ],
        )
        .unwrap()
        .unwrap();
    assert_eq!(Value::Int(43), result);

    let evaluator = service.evaluator();
    assert_eq!(
        Value::Int(42),
        evaluator("answer()", &PhpArray::new()).unwrap()
    );
}

#[test]
fn what_is_not_a_provider_is_a_type_error() {
    let service = ExpressionLanguageService::new(Value::Null);
    let e = service.register_provider(&Value::Int(1)).unwrap_err();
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
    let service = ExpressionLanguageService::new(Value::Null);
    let e = service.evaluator()("1 +", &PhpArray::new()).unwrap_err();
    assert_eq!(
        "Symfony\\Component\\ExpressionLanguage\\SyntaxError",
        e.class
    );
}

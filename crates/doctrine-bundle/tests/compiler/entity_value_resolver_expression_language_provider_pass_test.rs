//! `EntityValueResolverExpressionLanguageProviderPassTest`.
//!
//! Upstream: doctrine/doctrine-bundle tests/DependencyInjection/Compiler/EntityValueResolverExpressionLanguageProviderPassTest.php

use php2rs_doctrine_doctrinebundle::dependency_injection::compiler::EntityValueResolverExpressionLanguageProviderPass;
use php2rs_doctrine_doctrinebundle::dependency_injection::compiler::entity_value_resolver_expression_language_provider_pass::EXPRESSION_LANGUAGE_PROVIDER_TAG;
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_dependency_injection::compiler::CompilerPassInterface;
use symfony_dependency_injection::{ContainerBuilder, Reference};

/// `TestExpressionLanguageProvider::class`.
const TEST_EXPRESSION_LANGUAGE_PROVIDER: &str = "Doctrine\\Bundle\\DoctrineBundle\\Tests\\DependencyInjection\\Fixtures\\TestExpressionLanguageProvider";

/// The method calls as `[method, [referenced service ids]]`.
fn calls(container: &ContainerBuilder) -> Vec<(String, Vec<String>)> {
    let calls = container
        .get_definition("doctrine.orm.entity_value_resolver.expression_language")
        .unwrap()
        .method_calls();
    calls
        .values()
        .map(|call| {
            let call = call.as_array().unwrap();
            let method = call.values().next().unwrap().to_php_string().unwrap();
            let arguments: Vec<String> = call
                .values()
                .nth(1)
                .and_then(Value::as_array)
                .map(PhpArray::values)
                .into_iter()
                .flatten()
                .map(|argument| Reference::from_value(argument).unwrap().id().to_owned())
                .collect();
            (method.to_string_lossy().into_owned(), arguments)
        })
        .collect()
}

fn create_container() -> ContainerBuilder {
    let mut container = ContainerBuilder::new();
    container
        .register(
            "doctrine.orm.entity_value_resolver.expression_language",
            Some("Symfony\\Component\\ExpressionLanguage\\ExpressionLanguage"),
        )
        .unwrap();
    container
}

#[test]
fn testTaggedProvidersAreRegistered() {
    let mut container = create_container();
    container
        .register(
            "app.expression_language_provider",
            Some(TEST_EXPRESSION_LANGUAGE_PROVIDER),
        )
        .unwrap()
        .add_tag(EXPRESSION_LANGUAGE_PROVIDER_TAG, php_array![]);
    container
        .register(
            "app.other_expression_language_provider",
            Some(TEST_EXPRESSION_LANGUAGE_PROVIDER),
        )
        .unwrap()
        .add_tag(EXPRESSION_LANGUAGE_PROVIDER_TAG, php_array![]);

    EntityValueResolverExpressionLanguageProviderPass
        .process(&mut container)
        .unwrap();

    assert_eq!(
        calls(&container),
        [
            (
                "registerProvider".to_owned(),
                vec!["app.expression_language_provider".to_owned()]
            ),
            (
                "registerProvider".to_owned(),
                vec!["app.other_expression_language_provider".to_owned()]
            ),
        ]
    );
}

#[test]
fn testUntaggedProvidersAreNotRegistered() {
    let mut container = create_container();
    container
        .register(
            "app.expression_language_provider",
            Some(TEST_EXPRESSION_LANGUAGE_PROVIDER),
        )
        .unwrap();

    EntityValueResolverExpressionLanguageProviderPass
        .process(&mut container)
        .unwrap();

    assert_eq!(calls(&container), []);
}

#[test]
fn testTheSecurityProviderIsRegisteredWhenSecurityBundleIsInUse() {
    let mut container = create_container();
    container
        .register(
            "security.expression_language_provider",
            Some(TEST_EXPRESSION_LANGUAGE_PROVIDER),
        )
        .unwrap();
    container
        .register(
            "app.expression_language_provider",
            Some(TEST_EXPRESSION_LANGUAGE_PROVIDER),
        )
        .unwrap()
        .add_tag(EXPRESSION_LANGUAGE_PROVIDER_TAG, php_array![]);

    EntityValueResolverExpressionLanguageProviderPass
        .process(&mut container)
        .unwrap();

    assert_eq!(
        calls(&container),
        [
            (
                "registerProvider".to_owned(),
                vec!["security.expression_language_provider".to_owned()]
            ),
            (
                "registerProvider".to_owned(),
                vec!["app.expression_language_provider".to_owned()]
            ),
        ]
    );
}

#[test]
fn testNothingIsRegisteredWithoutSecurityBundle() {
    let mut container = create_container();

    EntityValueResolverExpressionLanguageProviderPass
        .process(&mut container)
        .unwrap();

    assert_eq!(calls(&container), []);
}

#[test]
fn testPassIsSkippedWithoutExpressionLanguage() {
    let mut container = ContainerBuilder::new();
    container
        .register(
            "app.expression_language_provider",
            Some(TEST_EXPRESSION_LANGUAGE_PROVIDER),
        )
        .unwrap()
        .add_tag(EXPRESSION_LANGUAGE_PROVIDER_TAG, php_array![]);

    EntityValueResolverExpressionLanguageProviderPass
        .process(&mut container)
        .unwrap();

    assert!(!container.has_definition("doctrine.orm.entity_value_resolver.expression_language"));
}

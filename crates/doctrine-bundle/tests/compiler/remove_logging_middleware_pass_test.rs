//! `RemoveLoggingMiddlewarePassTest`.
//!
//! Upstream: doctrine/doctrine-bundle tests/DependencyInjection/Compiler/RemoveLoggingMiddlewarePassTest.php

#![expect(
    clippy::disallowed_types,
    reason = "the loader's file locator is shared (Arc)"
)]

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Value, php_array};
use php2rs_doctrine_doctrinebundle::config::{CONFIG_DIR, php_files};
use php2rs_doctrine_doctrinebundle::dependency_injection::compiler::RemoveLoggingMiddlewarePass;
use symfony_config::FileLocator;
use symfony_config::loader::LoaderInterface;
use symfony_dependency_injection::compiler::{CompilerPassInterface, Pass, PassType};
use symfony_dependency_injection::extension::extension_trait::with_shared;
use symfony_dependency_injection::loader::{PhpFileLoader, from_config_error};
use symfony_dependency_injection::{ContainerBuilder, Definition, Result};

/// The anonymous pass of `createContainer()`: a public child of the
/// logging middleware, when it is still defined.
struct LoggingMiddlewareChildPass;

impl CompilerPassInterface for LoggingMiddlewareChildPass {
    fn class(&self) -> &'static str {
        "Symfony\\Component\\DependencyInjection\\Compiler\\CompilerPassInterface@anonymous"
    }

    fn process(&mut self, container: &mut ContainerBuilder) -> Result<()> {
        if !container.has_definition("doctrine.dbal.logging_middleware") {
            return Ok(());
        }

        let logging_middleware_child = Definition::child("doctrine.dbal.logging_middleware");
        logging_middleware_child.set_public(true);
        container.set_definition("logging_middleware_child", logging_middleware_child)?;
        Ok(())
    }
}

fn create_container() -> ContainerBuilder {
    let mut container = ContainerBuilder::new();

    // new PhpFileLoader($container, new FileLocator(__DIR__ . '/../../../config'))
    with_shared(&mut container, |shared| {
        let dir = format!("vendor://{CONFIG_DIR}");
        let loader = PhpFileLoader::new(
            shared.clone(),
            Arc::new(FileLocator::new([dir.as_bytes()])),
            None,
            false,
        );
        for (path, php) in php_files() {
            loader.register(&path, php);
        }
        loader
            .load(&Value::from("middlewares.php"), None)
            .map(|_| ())
            .map_err(|e| from_config_error(&e))
    })
    .unwrap();

    container
        .add_compiler_pass(
            Pass::new(RemoveLoggingMiddlewarePass),
            PassType::BeforeOptimization,
            0,
        )
        .unwrap();
    container
        .add_compiler_pass(
            Pass::new(LoggingMiddlewareChildPass),
            PassType::BeforeOptimization,
            0,
        )
        .unwrap();

    container
}

#[test]
fn testLoggingMiddlewareRemovedWhenLoggerMissing() {
    let mut container = create_container();
    container.compile(false).unwrap();

    assert!(!container.has_definition("logging_middleware_child"));
}

#[test]
fn testLoggingMiddlewareNotRemovedWhenLoggerPresent() {
    let mut container = create_container();

    let logger = Definition::new(None, php_array![]);
    logger.set_class(Some("Psr\\Log\\NullLogger"));
    container.set_definition("logger", logger).unwrap();

    container.compile(false).unwrap();

    assert!(container.has_definition("logging_middleware_child"));
}

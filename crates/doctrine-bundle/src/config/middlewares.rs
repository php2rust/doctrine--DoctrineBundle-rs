//! Port of doctrine/doctrine-bundle's config/middlewares.php: the DBAL
//! middleware definitions `DoctrineExtension` loads.
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project; distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle config/middlewares.php

use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_dependency_injection::Result;
use symfony_dependency_injection::loader::configurator::{ContainerConfigurator, service};

/// `return static function (ContainerConfigurator $container) { ... }`.
pub(super) fn configure(container: &ContainerConfigurator) -> Result<()> {
    let services = container.services()?;
    services.set(
        Some("doctrine.dbal.connection_expiries"),
        Some("ArrayObject"),
    )?;
    services
        .set(
            Some("doctrine.dbal.logging_middleware"),
            Some("Doctrine\\DBAL\\Logging\\Middleware"),
        )?
        .r#abstract(true)?
        .args(php_array![service("logger")])?
        .tag("monolog.logger", php_array!["channel" => "doctrine"])?;
    services
        .set(
            Some("doctrine.debug_data_holder"),
            Some("Doctrine\\Bundle\\DoctrineBundle\\Middleware\\BacktraceDebugDataHolder"),
        )?
        .args(php_array![PhpArray::new()])?
        .tag("kernel.reset", php_array!["method" => "reset"])?;
    services
        .set(
            Some("doctrine.dbal.debug_middleware"),
            Some("Doctrine\\Bundle\\DoctrineBundle\\Middleware\\DebugMiddleware"),
        )?
        .r#abstract(true)?
        .args(php_array![
            service("doctrine.debug_data_holder"),
            service("debug.stopwatch").null_on_invalid(),
            service("doctrine"),
        ])?;
    services
        .set(
            Some("doctrine.dbal.idle_connection_middleware"),
            Some("Doctrine\\Bundle\\DoctrineBundle\\Middleware\\IdleConnectionMiddleware"),
        )?
        .r#abstract(true)?
        .args(php_array![
            service("doctrine.dbal.connection_expiries"),
            Value::Null
        ])?;

    Ok(())
}

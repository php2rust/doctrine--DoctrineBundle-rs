//! Port of doctrine/doctrine-bundle's config/messenger.php: the messenger
//! middleware, worker subscriber, Doctrine transport and schema listener
//! definitions `DoctrineExtension` loads when symfony/messenger is
//! installed.
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project; distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle config/messenger.php

use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_dependency_injection::Result;
use symfony_dependency_injection::loader::configurator::{
    ContainerConfigurator, service, tagged_iterator,
};

/// `return static function (ContainerConfigurator $container) { ... }`.
#[expect(clippy::too_many_lines, reason = "upstream's service list")]
pub(super) fn configure(container: &ContainerConfigurator) -> Result<()> {
    let services = container.services()?;

    for (id, class) in [
        (
            "messenger.middleware.doctrine_transaction",
            "Symfony\\Bridge\\Doctrine\\Messenger\\DoctrineTransactionMiddleware",
        ),
        (
            "messenger.middleware.doctrine_dbal_transaction",
            "Symfony\\Bridge\\Doctrine\\Messenger\\DoctrineDbalTransactionMiddleware",
        ),
        (
            "messenger.middleware.doctrine_ping_connection",
            "Symfony\\Bridge\\Doctrine\\Messenger\\DoctrinePingConnectionMiddleware",
        ),
        (
            "messenger.middleware.doctrine_dbal_ping_connection",
            "Symfony\\Bridge\\Doctrine\\Messenger\\DoctrineDbalPingConnectionMiddleware",
        ),
        (
            "messenger.middleware.doctrine_close_connection",
            "Symfony\\Bridge\\Doctrine\\Messenger\\DoctrineCloseConnectionMiddleware",
        ),
        (
            "messenger.middleware.doctrine_dbal_close_connection",
            "Symfony\\Bridge\\Doctrine\\Messenger\\DoctrineDbalCloseConnectionMiddleware",
        ),
    ] {
        services
            .set(Some(id), Some(class))?
            .r#abstract(true)?
            .args(php_array![service("doctrine")])?;
    }

    services
        .set(
            Some("messenger.middleware.doctrine_open_transaction_logger"),
            Some("Symfony\\Bridge\\Doctrine\\Messenger\\DoctrineOpenTransactionLoggerMiddleware"),
        )?
        .r#abstract(true)?
        .args(php_array![
            service("doctrine"),
            Value::Null,
            service("logger")
        ])?;

    services
        .set(
            Some("messenger.middleware.doctrine_dbal_open_transaction_logger"),
            Some(
                "Symfony\\Bridge\\Doctrine\\Messenger\\DoctrineDbalOpenTransactionLoggerMiddleware",
            ),
        )?
        .r#abstract(true)?
        .args(php_array![service("doctrine"), service("logger")])?;

    services
        .set(
            Some("doctrine.orm.messenger.event_subscriber.doctrine_clear_entity_manager"),
            Some(
                "Symfony\\Bridge\\Doctrine\\Messenger\\DoctrineClearEntityManagerWorkerSubscriber",
            ),
        )?
        .tag("kernel.event_subscriber", PhpArray::new())?
        .args(php_array![service("doctrine")])?;

    services
        .set(
            Some("messenger.transport.doctrine.factory"),
            Some("Symfony\\Component\\Messenger\\Bridge\\Doctrine\\Transport\\DoctrineTransportFactory"),
        )?
        .tag("messenger.transport_factory", PhpArray::new())?
        .args(php_array![
            service("doctrine"),
            service("messenger.transport.doctrine.pg_notify_on_idle_listener").ignore_on_invalid(),
        ])?;

    services
        .set(
            Some("doctrine.orm.messenger.doctrine_schema_listener"),
            Some("Symfony\\Bridge\\Doctrine\\SchemaListener\\MessengerTransportDoctrineSchemaListener"),
        )?
        .args(php_array![tagged_iterator(
            "messenger.receiver",
            None,
            PhpArray::new(),
            true
        )])?
        .tag(
            "doctrine.event_listener",
            php_array!["event" => "postGenerateSchema"],
        )?
        .tag(
            "doctrine.event_listener",
            php_array!["event" => "onSchemaCreateTable"],
        )?;

    services
        .set(
            Some("messenger.transport.doctrine.pg_notify_on_idle_listener"),
            Some("Symfony\\Component\\Messenger\\Bridge\\Doctrine\\EventListener\\PostgreSqlNotifyOnIdleListener"),
        )?
        .args(php_array![
            service("logger"),
            service("clock").ignore_on_invalid()
        ])?
        .tag("kernel.event_subscriber", PhpArray::new())?;

    Ok(())
}

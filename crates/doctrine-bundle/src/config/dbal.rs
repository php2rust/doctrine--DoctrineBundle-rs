//! Port of doctrine/doctrine-bundle's config/dbal.php: the DBAL service
//! definitions `DoctrineExtension` loads.
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project; distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle config/dbal.php

use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use symfony_dependency_injection::Result;
use symfony_dependency_injection::loader::configurator::{ContainerConfigurator, service};

/// `return static function (ContainerConfigurator $container) { ... }`.
#[expect(clippy::too_many_lines, reason = "upstream's service list")]
pub(super) fn configure(container: &ContainerConfigurator) -> Result<()> {
    container
        .parameters()
        .set("doctrine.entity_managers", PhpArray::new())?
        .set("doctrine.default_entity_manager", "")?;

    let services = container.services()?;
    services.alias("Doctrine\\DBAL\\Connection", "database_connection")?;
    services.alias("Doctrine\\Persistence\\ManagerRegistry", "doctrine")?;
    services
        .set(
            Some("data_collector.doctrine"),
            Some("Doctrine\\Bundle\\DoctrineBundle\\DataCollector\\DoctrineDataCollector"),
        )?
        .args(php_array![
            service("doctrine"),
            true,
            service("doctrine.debug_data_holder").null_on_invalid(),
            PhpArray::new(),
        ])?
        .tag(
            "data_collector",
            php_array!["template" => "@Doctrine/Collector/db.html.twig", "id" => "db", "priority" => 250],
        )?;
    services
        .set(
            Some("doctrine.dbal.connection_factory"),
            Some("Doctrine\\Bundle\\DoctrineBundle\\ConnectionFactory"),
        )?
        .args(php_array![
            // Filled by RegisterDbalTypePass when types are declared, null otherwise.
            Value::Null,
            service("doctrine.dbal.connection_factory.dsn_parser"),
        ])?;
    services
        .set(
            Some("doctrine.dbal.connection_factory.dsn_parser"),
            Some("Doctrine\\DBAL\\Tools\\DsnParser"),
        )?
        .args(php_array![PhpArray::new()])?;
    services
        .set(
            Some("doctrine.dbal.connection"),
            Some("Doctrine\\DBAL\\Connection"),
        )?
        .r#abstract(true)?
        .factory(php_array![
            service("doctrine.dbal.connection_factory"),
            "createConnection"
        ])?;
    services
        .set(
            Some("doctrine.dbal.connection.event_manager"),
            Some("Symfony\\Bridge\\Doctrine\\ContainerAwareEventManager"),
        )?
        .r#abstract(true)?
        .args(php_array![service("service_container")])?;
    services
        .set(
            Some("doctrine.dbal.connection.configuration"),
            Some("Doctrine\\DBAL\\Configuration"),
        )?
        .r#abstract(true)?;
    services
        .set(
            Some("doctrine"),
            Some("Doctrine\\Bundle\\DoctrineBundle\\Registry"),
        )?
        .public()?
        .args(php_array![
            service("service_container"),
            "%doctrine.connections%",
            "%doctrine.entity_managers%",
            "%doctrine.default_connection%",
            "%doctrine.default_entity_manager%",
        ])?
        .tag("kernel.reset", php_array!["method" => "reset"])?;
    services
        .set(
            Some("doctrine.twig.doctrine_extension"),
            Some("Doctrine\\Bundle\\DoctrineBundle\\Twig\\DoctrineExtension"),
        )?
        .tag("twig.extension", PhpArray::new())?;
    services
        .set(
            Some("doctrine.dbal.schema_asset_filter_manager"),
            Some("Doctrine\\Bundle\\DoctrineBundle\\Dbal\\SchemaAssetsFilterManager"),
        )?
        .r#abstract(true)?;
    services
        .set(
            Some("doctrine.manager_registry_aware_connection_provider"),
            Some("Doctrine\\Bundle\\DoctrineBundle\\Dbal\\ManagerRegistryAwareConnectionProvider"),
        )?
        .args(php_array![service("doctrine")])?;
    services
        .set(
            Some("doctrine.database_create_command"),
            Some("Doctrine\\Bundle\\DoctrineBundle\\Command\\CreateDatabaseDoctrineCommand"),
        )?
        .args(php_array![service("doctrine")])?
        .tag(
            "console.command",
            php_array!["command" => "doctrine:database:create"],
        )?;
    services
        .set(
            Some("doctrine.database_drop_command"),
            Some("Doctrine\\Bundle\\DoctrineBundle\\Command\\DropDatabaseDoctrineCommand"),
        )?
        .args(php_array![service("doctrine")])?
        .tag(
            "console.command",
            php_array!["command" => "doctrine:database:drop"],
        )?;
    services
        .set(
            Some("doctrine.run_sql_command"),
            Some("Doctrine\\DBAL\\Tools\\Console\\Command\\RunSqlCommand"),
        )?
        .args(php_array![service(
            "doctrine.manager_registry_aware_connection_provider"
        )])?
        .tag("console.command", php_array!["command" => "dbal:run-sql"])?;
    services
        .set(
            Some("doctrine.profiler_controller"),
            Some("Doctrine\\Bundle\\DoctrineBundle\\Controller\\ProfilerController"),
        )?
        .args(php_array![
            service("twig"),
            service("doctrine"),
            service("profiler")
        ])?
        .tag("controller.service_arguments", PhpArray::new())?;
    services
        .set(
            Some("doctrine.dbal.idle_connection_listener"),
            Some("Symfony\\Bridge\\Doctrine\\Middleware\\IdleConnection\\Listener"),
        )?
        .args(php_array![
            service("doctrine.dbal.connection_expiries"),
            service("service_container"),
        ])?
        .tag("kernel.event_subscriber", PhpArray::new())?;
    services.set(
        Some("doctrine.dbal.default_schema_manager_factory"),
        Some("Doctrine\\DBAL\\Schema\\DefaultSchemaManagerFactory"),
    )?;

    Ok(())
}

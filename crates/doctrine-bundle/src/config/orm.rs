//! Port of doctrine/doctrine-bundle's config/orm.php: the ORM service
//! definitions `DoctrineExtension` loads.
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project; distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle config/orm.php

use php2rs_compatibility_tools::value::{PhpArray, php_array};
use symfony_dependency_injection::Result;
use symfony_dependency_injection::loader::configurator::{
    ContainerConfigurator, inline_service, service, tagged_iterator,
};

/// `return static function (ContainerConfigurator $container) { ... }`.
#[expect(clippy::too_many_lines, reason = "upstream's service list")]
pub(super) fn configure(container: &ContainerConfigurator) -> Result<()> {
    let services = container.services()?;
    services.alias(
        "Doctrine\\ORM\\EntityManagerInterface",
        "doctrine.orm.entity_manager",
    )?;
    services
        .set(
            Some("form.type_guesser.doctrine"),
            Some("Symfony\\Bridge\\Doctrine\\Form\\DoctrineOrmTypeGuesser"),
        )?
        .tag("form.type_guesser", PhpArray::new())?
        .args(php_array![service("doctrine")])?;
    services
        .set(
            Some("form.type.entity"),
            Some("Symfony\\Bridge\\Doctrine\\Form\\Type\\EntityType"),
        )?
        .tag("form.type", php_array!["alias" => "entity"])?
        .args(php_array![service("doctrine")])?;
    services
        .set(
            Some("doctrine.orm.configuration"),
            Some("Doctrine\\ORM\\Configuration"),
        )?
        .r#abstract(true)?;
    services
        .set(
            Some("doctrine.orm.entity_manager.abstract"),
            Some("Doctrine\\ORM\\EntityManager"),
        )?
        .r#abstract(true)?
        .lazy(true)?;
    services
        .set(
            Some("doctrine.orm.container_repository_factory"),
            Some("Doctrine\\Bundle\\DoctrineBundle\\Repository\\ContainerRepositoryFactory"),
        )?
        .args(php_array![
            inline_service(Some(
                "Symfony\\Component\\DependencyInjection\\ServiceLocator"
            ))
            .args(php_array![PhpArray::new()])?
        ])?;
    services
        .set(
            Some("doctrine.orm.manager_configurator.abstract"),
            Some("Doctrine\\Bundle\\DoctrineBundle\\ManagerConfigurator"),
        )?
        .r#abstract(true)?
        .args(php_array![PhpArray::new(), PhpArray::new()])?;
    services
        .set(
            Some("doctrine.orm.validator.unique"),
            Some("Symfony\\Bridge\\Doctrine\\Validator\\Constraints\\UniqueEntityValidator"),
        )?
        .tag(
            "validator.constraint_validator",
            php_array!["alias" => "doctrine.orm.validator.unique"],
        )?
        .args(php_array![service("doctrine")])?;
    services
        .set(
            Some("doctrine.orm.validator.entity_exists"),
            Some("Symfony\\Bridge\\Doctrine\\Validator\\Constraints\\EntityExistsValidator"),
        )?
        .tag("validator.constraint_validator", PhpArray::new())?
        .args(php_array![service("doctrine")])?;
    services
        .set(
            Some("doctrine.orm.validator_initializer"),
            Some("Symfony\\Bridge\\Doctrine\\Validator\\DoctrineInitializer"),
        )?
        .tag("validator.initializer", PhpArray::new())?
        .args(php_array![service("doctrine")])?;
    services
        .set(
            Some("doctrine.orm.security.user.provider"),
            Some("Symfony\\Bridge\\Doctrine\\Security\\User\\EntityUserProvider"),
        )?
        .r#abstract(true)?
        .args(php_array![service("doctrine")])?;
    services.set(
        Some("doctrine.orm.listeners.resolve_target_entity"),
        Some("Doctrine\\ORM\\Tools\\ResolveTargetEntityListener"),
    )?;
    services
        .set(
            Some("doctrine.orm.listeners.doctrine_dbal_cache_adapter_schema_listener"),
            Some(
                "Symfony\\Bridge\\Doctrine\\SchemaListener\\DoctrineDbalCacheAdapterSchemaListener",
            ),
        )?
        .args(php_array![PhpArray::new()])?
        .tag(
            "doctrine.event_listener",
            php_array!["event" => "postGenerateSchema"],
        )?;
    services
        .set(Some("doctrine.orm.listeners.doctrine_token_provider_schema_listener"), Some("Symfony\\Bridge\\Doctrine\\SchemaListener\\RememberMeTokenProviderDoctrineSchemaListener"))?
        .args(php_array![tagged_iterator("security.remember_me_handler", None, PhpArray::new(), true)])?
        .tag("doctrine.event_listener", php_array!["event" => "postGenerateSchema"])?;
    services
        .set(
            Some("doctrine.orm.listeners.pdo_session_handler_schema_listener"),
            Some("Symfony\\Bridge\\Doctrine\\SchemaListener\\PdoSessionHandlerSchemaListener"),
        )?
        .args(php_array![service("session.handler")])?
        .tag(
            "doctrine.event_listener",
            php_array!["event" => "postGenerateSchema"],
        )?;
    services
        .set(
            Some("doctrine.orm.listeners.lock_store_schema_listener"),
            Some("Symfony\\Bridge\\Doctrine\\SchemaListener\\LockStoreSchemaListener"),
        )?
        .args(php_array![tagged_iterator(
            "lock.store",
            None,
            PhpArray::new(),
            true
        )])?
        .tag(
            "doctrine.event_listener",
            php_array!["event" => "postGenerateSchema"],
        )?;
    services.set(
        Some("doctrine.orm.naming_strategy.default"),
        Some("Doctrine\\ORM\\Mapping\\DefaultNamingStrategy"),
    )?;
    services.set(
        Some("doctrine.orm.naming_strategy.underscore"),
        Some("Doctrine\\ORM\\Mapping\\UnderscoreNamingStrategy"),
    )?;
    services
        .set(
            Some("doctrine.orm.naming_strategy.underscore_number_aware"),
            Some("Doctrine\\ORM\\Mapping\\UnderscoreNamingStrategy"),
        )?
        // CASE_LOWER, true
        .args(php_array![0, true])?;
    services.set(
        Some("doctrine.orm.quote_strategy.default"),
        Some("Doctrine\\ORM\\Mapping\\DefaultQuoteStrategy"),
    )?;
    services.set(
        Some("doctrine.orm.quote_strategy.ansi"),
        Some("Doctrine\\ORM\\Mapping\\AnsiQuoteStrategy"),
    )?;
    services.set(
        Some("doctrine.orm.typed_field_mapper.default"),
        Some("Doctrine\\ORM\\Mapping\\DefaultTypedFieldMapper"),
    )?;
    services
        .set(
            Some("doctrine.ulid_generator"),
            Some("Symfony\\Bridge\\Doctrine\\IdGenerator\\UlidGenerator"),
        )?
        .args(php_array![service("ulid.factory").ignore_on_invalid()])?
        .tag("doctrine.id_generator", PhpArray::new())?;
    services
        .set(
            Some("doctrine.uuid_generator"),
            Some("Symfony\\Bridge\\Doctrine\\IdGenerator\\UuidGenerator"),
        )?
        .args(php_array![service("uuid.factory").ignore_on_invalid()])?
        .tag("doctrine.id_generator", PhpArray::new())?;
    services
        .set(
            Some("doctrine.orm.command.entity_manager_provider"),
            Some(
                "Doctrine\\Bundle\\DoctrineBundle\\Orm\\ManagerRegistryAwareEntityManagerProvider",
            ),
        )?
        .args(php_array![service("doctrine")])?;
    services
        .set(Some("doctrine.orm.entity_value_resolver"), Some("Symfony\\Bridge\\Doctrine\\ArgumentResolver\\EntityValueResolver"))?
        .args(php_array![service("doctrine"), service("doctrine.orm.entity_value_resolver.expression_language").ignore_on_invalid()])?
        .tag("controller.argument_value_resolver", php_array!["priority" => 110, "name" => "Symfony\\Bridge\\Doctrine\\ArgumentResolver\\EntityValueResolver"])?;
    services
        .set(Some("doctrine.orm.entity_value_resolver.console"), Some("Symfony\\Bridge\\Doctrine\\ArgumentResolver\\Console\\EntityValueResolver"))?
        .args(php_array![service("doctrine"), service("doctrine.orm.entity_value_resolver.expression_language").ignore_on_invalid()])?
        .tag("console.argument_value_resolver", php_array!["priority" => 110, "name" => "Symfony\\Bridge\\Doctrine\\ArgumentResolver\\Console\\EntityValueResolver"])?;
    services
        .set(
            Some("doctrine.orm.entity_value_resolver.expression_language"),
            Some("Symfony\\Component\\ExpressionLanguage\\ExpressionLanguage"),
        )?
        .args(php_array![
            service("cache.doctrine.orm.entity_value_resolver.expression_language")
                .null_on_invalid()
        ])?;
    services
        .set(
            Some("doctrine.cache_clear_metadata_command"),
            Some("Doctrine\\ORM\\Tools\\Console\\Command\\ClearCache\\MetadataCommand"),
        )?
        .args(php_array![service(
            "doctrine.orm.command.entity_manager_provider"
        )])?
        .tag(
            "console.command",
            php_array!["command" => "doctrine:cache:clear-metadata"],
        )?;
    services
        .set(
            Some("doctrine.cache_clear_query_cache_command"),
            Some("Doctrine\\ORM\\Tools\\Console\\Command\\ClearCache\\QueryCommand"),
        )?
        .args(php_array![service(
            "doctrine.orm.command.entity_manager_provider"
        )])?
        .tag(
            "console.command",
            php_array!["command" => "doctrine:cache:clear-query"],
        )?;
    services
        .set(
            Some("doctrine.cache_clear_result_command"),
            Some("Doctrine\\ORM\\Tools\\Console\\Command\\ClearCache\\ResultCommand"),
        )?
        .args(php_array![service(
            "doctrine.orm.command.entity_manager_provider"
        )])?
        .tag(
            "console.command",
            php_array!["command" => "doctrine:cache:clear-result"],
        )?;
    services
        .set(
            Some("doctrine.cache_collection_region_command"),
            Some("Doctrine\\ORM\\Tools\\Console\\Command\\ClearCache\\CollectionRegionCommand"),
        )?
        .args(php_array![service(
            "doctrine.orm.command.entity_manager_provider"
        )])?
        .tag(
            "console.command",
            php_array!["command" => "doctrine:cache:clear-collection-region"],
        )?;
    services
        .set(
            Some("doctrine.schema_create_command"),
            Some("Doctrine\\ORM\\Tools\\Console\\Command\\SchemaTool\\CreateCommand"),
        )?
        .args(php_array![service(
            "doctrine.orm.command.entity_manager_provider"
        )])?
        .tag(
            "console.command",
            php_array!["command" => "doctrine:schema:create"],
        )?;
    services
        .set(
            Some("doctrine.schema_drop_command"),
            Some("Doctrine\\ORM\\Tools\\Console\\Command\\SchemaTool\\DropCommand"),
        )?
        .args(php_array![service(
            "doctrine.orm.command.entity_manager_provider"
        )])?
        .tag(
            "console.command",
            php_array!["command" => "doctrine:schema:drop"],
        )?;
    services
        .set(
            Some("doctrine.clear_entity_region_command"),
            Some("Doctrine\\ORM\\Tools\\Console\\Command\\ClearCache\\EntityRegionCommand"),
        )?
        .args(php_array![service(
            "doctrine.orm.command.entity_manager_provider"
        )])?
        .tag(
            "console.command",
            php_array!["command" => "doctrine:cache:clear-entity-region"],
        )?;
    services
        .set(
            Some("doctrine.mapping_info_command"),
            Some("Doctrine\\ORM\\Tools\\Console\\Command\\InfoCommand"),
        )?
        .args(php_array![service(
            "doctrine.orm.command.entity_manager_provider"
        )])?
        .tag(
            "console.command",
            php_array!["command" => "doctrine:mapping:info"],
        )?;
    services
        .set(
            Some("doctrine.mapping_describe_command"),
            Some("Doctrine\\ORM\\Tools\\Console\\Command\\MappingDescribeCommand"),
        )?
        .args(php_array![service(
            "doctrine.orm.command.entity_manager_provider"
        )])?
        .tag(
            "console.command",
            php_array!["command" => "doctrine:mapping:describe"],
        )?;
    services
        .set(
            Some("doctrine.clear_query_region_command"),
            Some("Doctrine\\ORM\\Tools\\Console\\Command\\ClearCache\\QueryRegionCommand"),
        )?
        .args(php_array![service(
            "doctrine.orm.command.entity_manager_provider"
        )])?
        .tag(
            "console.command",
            php_array!["command" => "doctrine:cache:clear-query-region"],
        )?;
    services
        .set(
            Some("doctrine.query_dql_command"),
            Some("Doctrine\\ORM\\Tools\\Console\\Command\\RunDqlCommand"),
        )?
        .args(php_array![service(
            "doctrine.orm.command.entity_manager_provider"
        )])?
        .tag(
            "console.command",
            php_array!["command" => "doctrine:query:dql"],
        )?;
    services
        .set(
            Some("doctrine.schema_update_command"),
            Some("Doctrine\\ORM\\Tools\\Console\\Command\\SchemaTool\\UpdateCommand"),
        )?
        .args(php_array![service(
            "doctrine.orm.command.entity_manager_provider"
        )])?
        .tag(
            "console.command",
            php_array!["command" => "doctrine:schema:update"],
        )?;
    services
        .set(
            Some("doctrine.schema_validate_command"),
            Some("Doctrine\\ORM\\Tools\\Console\\Command\\ValidateSchemaCommand"),
        )?
        .args(php_array![service(
            "doctrine.orm.command.entity_manager_provider"
        )])?
        .tag(
            "console.command",
            php_array!["command" => "doctrine:schema:validate"],
        )?;
    services
        .set(
            Some("doctrine.event_manager_debug_command"),
            Some("Doctrine\\ORM\\Tools\\Console\\Command\\Debug\\DebugEventManagerDoctrineCommand"),
        )?
        .args(php_array![service("doctrine")])?
        .tag(
            "console.command",
            php_array!["command" => "doctrine:debug:event-manager"],
        )?;
    services
        .set(Some("doctrine.entity_listeners_debug_command"), Some("Doctrine\\ORM\\Tools\\Console\\Command\\Debug\\DebugEntityListenersDoctrineCommand"))?
        .args(php_array![service("doctrine")])?
        .tag("console.command", php_array!["command" => "doctrine:debug:entity-listeners"])?;

    Ok(())
}

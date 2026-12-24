//! `ContainerTest`: the services of `createXmlBundleTestContainer()`
//! ([`crate::test_case`]), got from the builder once it is shared, as a
//! kernel shares it (the lazy entity managers need it). `class_exists()`
//! looks in the recorded classes; `assertInstanceOf()` asks the service
//! object (`instanceof`).
//!
//! Upstream: doctrine/doctrine-bundle tests/ContainerTest.php

#![expect(
    clippy::disallowed_types,
    reason = "the builder is shared as a kernel shares it (Arc)"
)]

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Value, php_array};
use php2rs_doctrine_dbal::types::has_type;
use php2rs_doctrine_doctrinebundle::services::expression_language::ExpressionLanguageService;
use symfony_dependency_injection::InvalidBehavior;
use symfony_dependency_injection::kernel::KernelInterface as _;
use symfony_dependency_injection::loader::{self, SharedContainer};

use crate::di_support::classes;
use crate::test_case::create_xml_bundle_test_container;
use crate::test_kernel::{self, TestKernel};

const MANAGER_REGISTRY_AWARE_ENTITY_MANAGER_PROVIDER: &str =
    "Doctrine\\Bundle\\DoctrineBundle\\Orm\\ManagerRegistryAwareEntityManagerProvider";
const EVENT_MANAGER: &str = "Doctrine\\Common\\EventManager";
const DBAL_CONFIGURATION: &str = "Doctrine\\DBAL\\Configuration";
const CONNECTION: &str = "Doctrine\\DBAL\\Connection";
const CONFIGURATION: &str = "Doctrine\\ORM\\Configuration";
const ENTITY_MANAGER: &str = "Doctrine\\ORM\\EntityManager";
const INFO_COMMAND: &str = "Doctrine\\ORM\\Tools\\Console\\Command\\InfoCommand";
const MAPPING_DESCRIBE_COMMAND: &str =
    "Doctrine\\ORM\\Tools\\Console\\Command\\MappingDescribeCommand";
const UPDATE_COMMAND: &str = "Doctrine\\ORM\\Tools\\Console\\Command\\SchemaTool\\UpdateCommand";
const MANAGER_REGISTRY: &str = "Doctrine\\Persistence\\ManagerRegistry";
const MAPPING_DRIVER_CHAIN: &str = "Doctrine\\Persistence\\Mapping\\Driver\\MappingDriverChain";
const CONSOLE_ENTITY_VALUE_RESOLVER: &str =
    "Symfony\\Bridge\\Doctrine\\ArgumentResolver\\Console\\EntityValueResolver";
const ENTITY_VALUE_RESOLVER: &str =
    "Symfony\\Bridge\\Doctrine\\ArgumentResolver\\EntityValueResolver";
const DOCTRINE_DATA_COLLECTOR: &str =
    "Symfony\\Bridge\\Doctrine\\DataCollector\\DoctrineDataCollector";
const DOCTRINE_EXTRACTOR: &str = "Symfony\\Bridge\\Doctrine\\PropertyInfo\\DoctrineExtractor";
const ENTITY_EXISTS_VALIDATOR: &str =
    "Symfony\\Bridge\\Doctrine\\Validator\\Constraints\\EntityExistsValidator";
const UNIQUE_ENTITY_VALIDATOR: &str =
    "Symfony\\Bridge\\Doctrine\\Validator\\Constraints\\UniqueEntityValidator";
const DOCTRINE_LOADER: &str = "Symfony\\Bridge\\Doctrine\\Validator\\DoctrineLoader";
const ARRAY_ADAPTER: &str = "Symfony\\Component\\Cache\\Adapter\\ArrayAdapter";
const PHP_ARRAY_ADAPTER: &str = "Symfony\\Component\\Cache\\Adapter\\PhpArrayAdapter";

/// `class_exists($class)` on the recorded install.
fn class_exists(class: &str) -> bool {
    classes().class(class).is_some()
}

/// `$container->get($id)`.
fn get(container: &SharedContainer, id: &str) -> Value {
    loader::lock(container)
        .get(id, InvalidBehavior::Exception)
        .unwrap_or_else(|e| panic!("{id}: {}: {}", e.class(), e.message()))
        .unwrap_or_else(|| panic!("{id} is not set"))
}

/// `assertInstanceOf($class, $container->get($id))`.
fn assert_instance_of(class: &str, container: &SharedContainer, id: &str) {
    let service = get(container, id);
    assert!(
        service
            .as_object()
            .is_some_and(|object| object.instance_of(class)),
        "{id} is a {}, not a {class}",
        service.debug_type()
    );
}

#[test]
#[expect(clippy::too_many_lines, reason = "upstream's test is one method")]
fn testContainer() {
    let Some(container) = create_xml_bundle_test_container(None) else {
        return;
    };
    let container = loader::shared(container);
    loader::lock(&container).set_shared(Arc::downgrade(&container));

    if class_exists(ENTITY_VALUE_RESOLVER) {
        assert_instance_of(
            ENTITY_VALUE_RESOLVER,
            &container,
            "doctrine.orm.entity_value_resolver",
        );
    }

    if class_exists(CONSOLE_ENTITY_VALUE_RESOLVER) {
        assert_instance_of(
            CONSOLE_ENTITY_VALUE_RESOLVER,
            &container,
            "doctrine.orm.entity_value_resolver.console",
        );
    }

    assert_instance_of(
        DOCTRINE_DATA_COLLECTOR,
        &container,
        "data_collector.doctrine",
    );
    assert_instance_of(
        DBAL_CONFIGURATION,
        &container,
        "doctrine.dbal.default_connection.configuration",
    );
    assert_instance_of(
        EVENT_MANAGER,
        &container,
        "doctrine.dbal.default_connection.event_manager",
    );
    assert_instance_of(CONNECTION, &container, "doctrine.dbal.default_connection");
    assert_instance_of(
        CONFIGURATION,
        &container,
        "doctrine.orm.default_configuration",
    );
    assert_instance_of(
        MAPPING_DRIVER_CHAIN,
        &container,
        "doctrine.orm.default_metadata_driver",
    );
    assert_instance_of(
        PHP_ARRAY_ADAPTER,
        &container,
        "doctrine.orm.default_metadata_cache",
    );
    assert_instance_of(
        ARRAY_ADAPTER,
        &container,
        "doctrine.orm.default_query_cache",
    );
    assert_instance_of(
        ARRAY_ADAPTER,
        &container,
        "doctrine.orm.default_result_cache",
    );
    assert_instance_of(
        ENTITY_MANAGER,
        &container,
        "doctrine.orm.default_entity_manager",
    );
    assert_instance_of(CONNECTION, &container, "database_connection");
    assert_instance_of(ENTITY_MANAGER, &container, "doctrine.orm.entity_manager");
    assert_instance_of(
        EVENT_MANAGER,
        &container,
        "doctrine.orm.default_entity_manager.event_manager",
    );
    assert_instance_of(EVENT_MANAGER, &container, "doctrine.dbal.event_manager");
    assert_instance_of(MANAGER_REGISTRY, &container, "doctrine");
    assert_instance_of(
        UNIQUE_ENTITY_VALIDATOR,
        &container,
        "doctrine.orm.validator.unique",
    );

    // EntityExistsValidator exists since symfony/doctrine-bridge 8.2
    if class_exists(ENTITY_EXISTS_VALIDATOR) {
        assert_instance_of(
            ENTITY_EXISTS_VALIDATOR,
            &container,
            "doctrine.orm.validator.entity_exists",
        );
    } else {
        assert!(!loader::lock(&container).has("doctrine.orm.validator.entity_exists"));
    }

    assert_instance_of(INFO_COMMAND, &container, "doctrine.mapping_info_command");
    assert_instance_of(
        MAPPING_DESCRIBE_COMMAND,
        &container,
        "doctrine.mapping_describe_command",
    );
    assert_instance_of(UPDATE_COMMAND, &container, "doctrine.schema_update_command");
    assert!(has_type("test"));

    assert!(
        !loader::lock(&container).has("doctrine.dbal.default_connection.events.mysqlsessioninit")
    );

    assert_instance_of(
        DOCTRINE_EXTRACTOR,
        &container,
        "doctrine.orm.default_entity_manager.property_info_extractor",
    );

    assert_instance_of(
        DOCTRINE_LOADER,
        &container,
        "doctrine.orm.default_entity_manager.validator_loader",
    );
    assert_instance_of(
        MANAGER_REGISTRY_AWARE_ENTITY_MANAGER_PROVIDER,
        &container,
        "doctrine.orm.command.entity_manager_provider",
    );
}

#[test]
fn testEntityValueResolverExpressionLanguageUsesTheSystemCache() {
    let kernel = TestKernel::functional_with(|container| {
        // Enable framework.test so that test.service_container exposes private services.
        container.load_from_extension("framework", Some(php_array!["test" => true]))?;
        Ok(())
    })
    .boot();

    let container = kernel.get_container().unwrap();
    let test_container = test_kernel::get(&container, "test.service_container");
    let test_container = test_container
        .as_object()
        .expect("assertInstanceOf(ContainerInterface::class)");
    assert!(
        test_container.instance_of("Symfony\\Component\\DependencyInjection\\ContainerInterface")
    );

    let expression_language = test_container
        .call_method(
            "get",
            &[Value::from(
                "doctrine.orm.entity_value_resolver.expression_language",
            )],
        )
        .expect("get()")
        .unwrap();
    let expression_language = ExpressionLanguageService::of(&expression_language)
        .expect("assertInstanceOf(ExpressionLanguage::class)");

    // `null` is the component's own ArrayAdapter.
    let cache = expression_language.cache();
    assert!(!cache.is_null());
    assert!(
        !cache
            .as_object()
            .is_some_and(|cache| cache.instance_of(ARRAY_ADAPTER))
    );
}

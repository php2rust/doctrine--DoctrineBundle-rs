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

use std::sync::{Arc, Mutex};

use php2rs_compatibility_tools::value::{Value, php_array};
use php2rs_doctrine_dbal::types::has_type;
use rstest::rstest;
use symfony_dependency_injection::compiler::{CompilerPassInterface, Pass, PassType};
use symfony_dependency_injection::kernel::KernelInterface as _;
use symfony_dependency_injection::loader::{self, SharedContainer};
use symfony_dependency_injection::{ContainerBuilder, InvalidBehavior, Reference, Result};
use symfony_http_kernel::expression_services::{
    COMPILED_EXPRESSION_LANGUAGE, ExpressionLanguageObject,
};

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

/// Finds the class of the pool that the resolver's expression language gets.
#[derive(Debug, Clone)]
struct CachePass(Arc<Mutex<Option<String>>>);

impl CompilerPassInterface for CachePass {
    fn class(&self) -> &'static str {
        "CompilerPassInterface@anonymous"
    }

    fn process(&mut self, container: &mut ContainerBuilder) -> Result<()> {
        // `CompiledExpressionLanguage` decorates the service.
        let decorator =
            container.find_definition("doctrine.orm.entity_value_resolver.expression_language")?;
        assert_eq!(
            decorator.class().as_deref(),
            Some(COMPILED_EXPRESSION_LANGUAGE)
        );
        let referenced = |argument: Value| {
            let id = Reference::from_value(&argument).expect("a reference");
            container.find_definition(&id.to_string())
        };
        let language = referenced(decorator.argument(0)?)?;
        let pool = referenced(language.argument(0)?)?;
        *self.0.lock().unwrap() = pool.class();
        Ok(())
    }
}

#[test]
fn testEntityValueResolverExpressionLanguageUsesTheSystemCache() {
    let cache = Arc::new(Mutex::new(None));
    let pass = CachePass(Arc::clone(&cache));
    let kernel = TestKernel::functional_with(move |container| {
        // Enable framework.test so that test.service_container exposes private services.
        container.load_from_extension("framework", Some(php_array!["test" => true]))?;
        container.add_compiler_pass(Pass::new(pass.clone()), PassType::BeforeRemoving, 0)?;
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
    assert!(
        ExpressionLanguageObject::of(&expression_language).is_some(),
        "assertInstanceOf(ExpressionLanguage::class)"
    );

    // The language keeps no `$cache` here (docs/differences.md, 11), so this
    // is the pool that the container gives it; without one, the component
    // makes its own ArrayAdapter.
    let class = cache.lock().unwrap().clone();
    let class = class.expect("the service gets a cache pool");
    assert_ne!(class, ARRAY_ADAPTER);
}

/// The registry holds the container that holds it. PHP's cycle collector
/// frees the two; here the registry holds its container as a service does.
#[rstest]
#[case::registry("doctrine")]
#[case::entity_manager("doctrine.orm.entity_manager")]
#[case::connection("database_connection")]
fn a_kernel_that_is_shut_down_frees_its_services(#[case] id: &str) {
    let kernel = TestKernel::new().boot();
    let container = kernel.get_container().unwrap();
    let registry = test_kernel::get(&container, "doctrine");
    let service = test_kernel::get(&container, id);
    registry
        .as_object()
        .unwrap()
        .call_method("getManagerNames", &[])
        .unwrap()
        .unwrap();
    let freed = Arc::downgrade(service.as_object().unwrap());

    kernel.shutdown().unwrap();
    drop((registry, service, container, kernel));

    assert_eq!(freed.strong_count(), 0);
}

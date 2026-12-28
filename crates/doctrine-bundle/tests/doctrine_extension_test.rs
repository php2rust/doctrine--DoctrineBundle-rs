//! `DoctrineExtensionTest`: `DoctrineExtension::load()` on the
//! configurations `BundleConfigurationBuilder` builds, in the container
//! `getContainer()` builds (the fixture bundles under `upstream/`, the
//! classes of `di_support`).
//!
//! The fixture classes the attribute tests reflect (`DbalType`,
//! `DbalTypeNoName`, `Php8EntityListener`, `Php8EventListener`) are class
//! metadata with their attributes. testEntityValueResolverExpressionLanguageIsCompiled
//! runs, as in upstream's development install, with
//! symfony/expression-language's `ExpressionLanguage` installed. The
//! messenger tests run on the classes of an install with symfony/messenger
//! (`data/messenger.json`), with symfony/doctrine-messenger or without it.
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project; distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle tests/DependencyInjection/DoctrineExtensionTest.php

#![expect(
    clippy::disallowed_types,
    reason = "the class registry is shared as an Arc, as the container holds it"
)]

use std::env;
use std::sync::Arc;

use php2rs_compatibility_tools::value::version::version_compare;
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use php2rs_doctrine_doctrinebundle::dependency_injection::DoctrineExtension;
use php2rs_doctrine_doctrinebundle::dependency_injection::compiler::entity_auto_discovery_pass;
use rstest::rstest;
use symfony_config::composer::get_version;
use symfony_dependency_injection::class_metadata::{
    AttributeMetadata, ClassMetadata, ClassRegistry, Reflector,
};
use symfony_dependency_injection::compiler::{Pass, ResolveChildDefinitionsPass};
use symfony_dependency_injection::container_builder::AttributeConfigurator;
use symfony_dependency_injection::extension::ExtensionInterface;
use symfony_dependency_injection::{
    ContainerBuilder, Definition, InvalidBehavior, ParameterBag, Reference,
};

use crate::bundle_configuration_builder::BundleConfigurationBuilder;
use crate::di_support::{
    TESTS, arr, assert_dic_constructor_arguments, assert_dic_definition_method_call_at,
    assert_dic_definition_method_call_once, assert_equals, assert_same, assert_throws, at, bundles,
    classes, dir, equals, reference,
};
use crate::extension_recorded::with_messenger;

const CONNECTION: &str = "Doctrine\\DBAL\\Connection";
const ENTITY_MANAGER_INTERFACE: &str = "Doctrine\\ORM\\EntityManagerInterface";
const ENTITY_MANAGER: &str = "Doctrine\\ORM\\EntityManager";
const DEFAULT_CACHE_FACTORY: &str = "Doctrine\\ORM\\Cache\\DefaultCacheFactory";
const ATTRIBUTE_DRIVER: &str = "Doctrine\\ORM\\Mapping\\Driver\\AttributeDriver";
const EMBEDDABLE: &str = "Doctrine\\ORM\\Mapping\\Embeddable";
const ENTITY: &str = "Doctrine\\ORM\\Mapping\\Entity";
const MAPPED_SUPERCLASS: &str = "Doctrine\\ORM\\Mapping\\MappedSuperclass";
const AS_DBAL_TYPE: &str = "Doctrine\\Bundle\\DoctrineBundle\\Attribute\\AsDbalType";
const AS_DOCTRINE_LISTENER: &str =
    "Doctrine\\Bundle\\DoctrineBundle\\Attribute\\AsDoctrineListener";
const AS_ENTITY_LISTENER: &str = "Doctrine\\Bundle\\DoctrineBundle\\Attribute\\AsEntityListener";
const DOCTRINE_METADATA_CACHE_WARMER: &str =
    "Doctrine\\Bundle\\DoctrineBundle\\CacheWarmer\\DoctrineMetadataCacheWarmer";
const CONNECTION_FACTORY: &str = "Doctrine\\Bundle\\DoctrineBundle\\ConnectionFactory";
const MAP_ENTITY: &str = "Symfony\\Bridge\\Doctrine\\Attribute\\MapEntity";
const DEBUG_QUERY: &str = "Symfony\\Bridge\\Doctrine\\Middleware\\Debug\\Query";
const ARRAY_ADAPTER: &str = "Symfony\\Component\\Cache\\Adapter\\ArrayAdapter";
const PHP_ARRAY_ADAPTER: &str = "Symfony\\Component\\Cache\\Adapter\\PhpArrayAdapter";
const EXPRESSION_LANGUAGE: &str = "Symfony\\Component\\ExpressionLanguage\\ExpressionLanguage";
const COMPILED_EXPRESSION_LANGUAGE: &str =
    "Symfony\\Component\\ExpressionLanguage\\CompiledExpressionLanguage";
const DOCTRINE_TRANSPORT_FACTORY: &str =
    "Symfony\\Component\\Messenger\\Bridge\\Doctrine\\Transport\\DoctrineTransportFactory";
const INVALID_CONFIGURATION_EXCEPTION: &str =
    "Symfony\\Component\\Config\\Definition\\Exception\\InvalidConfigurationException";

/// `Events::postFlush`.
const POST_FLUSH: &str = "postFlush";

/// A class of the test fixtures.
fn fixture(name: &str) -> String {
    format!("{TESTS}\\Fixtures\\{name}")
}

/// `TestWrapperClass::class`.
fn test_wrapper_class() -> String {
    format!("{TESTS}\\TestWrapperClass")
}

/// The fixture classes of this test case, with their attributes.
fn registry() -> ClassRegistry {
    let mut registry = (*classes()).clone();
    let attribute = |class: &str, arguments: PhpArray| AttributeMetadata {
        class: class.to_owned(),
        arguments,
    };
    let with_attribute = |mut class: ClassMetadata, attribute: AttributeMetadata| {
        class.attributes.push(attribute);
        class
    };
    for (name, arguments) in [
        ("DbalType", php_array!["name" => "dbal_type"]),
        ("DbalTypeNoName", PhpArray::new()),
    ] {
        registry.add_class(with_attribute(
            ClassMetadata::class(&fixture(name)).with_parent("Doctrine\\DBAL\\Types\\Type"),
            attribute(AS_DBAL_TYPE, arguments),
        ));
    }
    registry.add_class(with_attribute(
        ClassMetadata::class(&fixture("Php8EntityListener")),
        attribute(AS_ENTITY_LISTENER, PhpArray::new()),
    ));
    registry.add_class(with_attribute(
        ClassMetadata::class(&fixture("Php8EventListener")),
        attribute(AS_DOCTRINE_LISTENER, php_array![POST_FLUSH]),
    ));
    // class TestWrapperClass extends Connection
    registry.add_class(ClassMetadata::class(&test_wrapper_class()).with_parent(CONNECTION));
    registry
}

/// `getContainer($bundles)`.
fn get_container(bundles: &[&str]) -> ContainerBuilder {
    get_container_with(bundles, Arc::new(registry()))
}

/// `getContainer($bundles)` on these classes.
fn get_container_with(bundles: &[&str], classes: Arc<ClassRegistry>) -> ContainerBuilder {
    let dir = dir().expect("upstream/");
    let (map, metadata_map) = self::bundles(bundles);
    let temp_dir = env::temp_dir()
        .to_string_lossy()
        .trim_end_matches(['/', '\\'])
        .to_owned();

    let mut container = ContainerBuilder::with_parameter_bag(
        ParameterBag::new(&php_array![
            "kernel.debug" => false,
            "kernel.bundles" => map,
            "kernel.bundles_metadata" => metadata_map,
            "kernel.cache_dir" => temp_dir.as_str(),
            "kernel.build_dir" => temp_dir.as_str(),
            "kernel.environment" => "test",
            "kernel.root_dir" => format!("{dir}/../../"), // src dir
        ])
        .expect("ParameterBag"),
    );
    container.set_class_registry(classes);

    // Register dummy cache services so we don't have to load the FrameworkExtension
    for id in [
        "cache.system",
        "cache.app",
        "my_pool",
        "service_target_metadata_psr6",
    ] {
        let definition = Definition::new(Some(ARRAY_ADAPTER), PhpArray::new());
        definition.set_public(true);
        container
            .set_definition(id, definition)
            .expect("setDefinition()");
    }

    container
}

/// Runs a test, or skips it when `upstream/` is not fetched.
fn run(test: impl FnOnce()) {
    if dir().is_some() {
        test();
    }
}

/// `$extension->load($configs, $container)`.
fn load(extension: &DoctrineExtension, configs: &[Value], container: &mut ContainerBuilder) {
    extension
        .load(configs, container)
        .unwrap_or_else(|e| panic!("{}: {}", e.class(), e.message()));
}

/// `compileContainer($container)`.
fn compile_container(container: &mut ContainerBuilder) {
    let config = container.get_compiler_pass_config();
    config.set_optimization_passes(vec![Pass::new(ResolveChildDefinitionsPass::new())]);
    config.set_removing_passes(Vec::new());
    container
        .compile(false)
        .unwrap_or_else(|e| panic!("{}: {}", e.class(), e.message()));
}

/// `$container->getDefinition($id)`.
fn definition(container: &ContainerBuilder, id: &str) -> Definition {
    container
        .get_definition(id)
        .unwrap_or_else(|e| panic!("{id}: {}", e.message()))
}

/// `$definition->getArgument($index)`.
fn argument(definition: &Definition, index: i64) -> Value {
    definition
        .argument(index)
        .unwrap_or_else(|e| panic!("argument {index}: {}", e.message()))
}

/// `$definition->getClass()`.
fn class(definition: &Definition) -> Value {
    definition.class().map_or(Value::Null, Value::from)
}

/// `$container->getParameter($name)`.
fn parameter(container: &ContainerBuilder, name: &str) -> Value {
    container
        .get_parameter(name)
        .unwrap_or_else(|e| panic!("{name}: {}", e.message()))
}

/// `(string) $container->getAlias($id)`.
fn alias(container: &ContainerBuilder, id: &str) -> String {
    container
        .get_alias(id)
        .unwrap_or_else(|e| panic!("{id}: {}", e.message()))
        .id()
}

/// `$container->get($id)`.
fn service(container: &mut ContainerBuilder, id: &str) -> Value {
    container
        .get(id, InvalidBehavior::Exception)
        .unwrap_or_else(|e| panic!("{id}: {}: {}", e.class(), e.message()))
        .unwrap_or_else(|| panic!("{id}: no service"))
}

/// The autowiring aliases' assertions of the alias tests.
#[track_caller]
fn assert_autowiring_aliases(container: &ContainerBuilder, expected_aliases: &[(String, &str)]) {
    for (id, target) in expected_aliases {
        assert!(
            container.has_alias(id),
            "The container should have a `{id}` alias for autowiring support."
        );

        let alias = container.get_alias(id).expect("alias");
        assert_equals(
            *target,
            alias.id(),
            &format!("The autowiring for `{id}` should use `{target}`."),
        );
        assert!(
            !alias.is_public(),
            "The autowiring alias for `{id}` should be private."
        );
    }
}

/// The method calls' names.
fn method_names(definition: &Definition) -> Vec<String> {
    definition
        .method_calls()
        .values()
        .map(|call| {
            at(&arr(call), 0)
                .to_php_string()
                .map_or_else(String::new, |s| s.to_string_lossy().into_owned())
        })
        .collect()
}

/// `self::assertContains($needle, $haystack)` for method calls: one call
/// equal to `[$method, $arguments]`.
fn contains_call(definition: &Definition, method: &str, arguments: PhpArray) -> bool {
    let expected = Value::from(php_array![method, arguments]);
    definition
        .method_calls()
        .values()
        .any(|call| call.identical(&expected) || equals(&expected, call))
}

/// The attribute configurators registered for `$class`
/// (`getAttributeAutoconfigurators()[$class][0]`).
fn attribute_configurator(container: &ContainerBuilder, class: &str) -> AttributeConfigurator {
    container
        .get_attribute_autoconfigurators()
        .get(class)
        .and_then(|configurators| configurators.first().cloned())
        .unwrap_or_else(|| panic!("no attribute autoconfigurator for {class}"))
}

/// `$reflector->getAttributes($attribute)[0]->newInstance()` and the
/// reflector.
fn class_attribute(
    container: &ContainerBuilder,
    class: &str,
    attribute: &str,
) -> (AttributeMetadata, Reflector) {
    let metadata = container
        .class_registry()
        .class(class)
        .unwrap_or_else(|| panic!("{class}"));
    let found = metadata
        .attributes
        .iter()
        .find(|a| a.class == attribute)
        .cloned()
        .unwrap_or_else(|| panic!("{class} has no #[{attribute}]"));
    (found, Reflector::Class(metadata))
}

/// The middleware tags of `$id` (`getTags()['doctrine.middleware']`).
fn middleware_tag_attributes(container: &ContainerBuilder, id: &str) -> Vec<Value> {
    let mut middleware_tag_attributes = Vec::new();
    for (tag, attributes) in definition(container, id).tags().iter() {
        if !tag
            .to_value()
            .identical(&Value::from("doctrine.middleware"))
        {
            continue;
        }

        middleware_tag_attributes = arr(attributes).values().cloned().collect();
    }
    middleware_tag_attributes
}

/// `in_array($needle, $haystack, true)`.
fn in_array(needle: &PhpArray, haystack: &[Value]) -> bool {
    let needle = Value::from(needle.clone());
    haystack.iter().any(|v| v.identical(&needle))
}

/// The extension can be loaded without building the bundle, for instance
/// in the tests of a package that depends on `DoctrineBundle`. The types
/// argument of the connection factory must not leave the container in a
/// state that fails when the factory is created.
#[test]
fn testConnectionFactoryWithoutTheDbalTypePass() {
    run(|| {
        let mut container = get_container(&["XmlBundle"]);
        let extension = DoctrineExtension::new();

        load(
            &extension,
            &[Value::from(
                BundleConfigurationBuilder::create_builder()
                    .add_base_connection()
                    .build(),
            )],
            &mut container,
        );

        definition(&container, "doctrine.dbal.connection_factory").set_public(true);
        compile_container(&mut container);

        let factory = service(&mut container, "doctrine.dbal.connection_factory");
        assert_eq!(
            CONNECTION_FACTORY,
            factory.as_object().expect("an object").class()
        );
    });
}

#[test]
fn testAutowiringAlias() {
    run(|| {
        let mut container = get_container(&["XmlBundle"]);
        let extension = DoctrineExtension::new();
        let config = BundleConfigurationBuilder::create_builder_with_base_values().build();

        load(&extension, &[Value::from(config)], &mut container);

        assert_autowiring_aliases(
            &container,
            &[
                (CONNECTION.to_owned(), "database_connection"),
                (
                    ENTITY_MANAGER_INTERFACE.to_owned(),
                    "doctrine.orm.entity_manager",
                ),
            ],
        );
    });
}

#[test]
fn testConnectionAutowiringAlias() {
    run(|| {
        let mut container = get_container(&["XmlBundle"]);
        let extension = DoctrineExtension::new();

        let config = BundleConfigurationBuilder::create_builder()
            .add_connection(php_array![
                "connections" => php_array![
                    "default" => php_array!["password" => "foo"],
                    "purchase_logs" => php_array!["password" => "foo"],
                ],
            ])
            .build();

        load(&extension, &[Value::from(config)], &mut container);

        assert_autowiring_aliases(
            &container,
            &[
                (
                    format!("{CONNECTION} $defaultConnection"),
                    "doctrine.dbal.default_connection",
                ),
                (
                    format!("{CONNECTION} $purchaseLogsConnection"),
                    "doctrine.dbal.purchase_logs_connection",
                ),
            ],
        );
    });
}

#[test]
fn testEntityManagerAutowiringAlias() {
    run(|| {
        let mut container = get_container(&["NewXmlBundle", "XmlBundle"]);
        let extension = DoctrineExtension::new();

        let config = BundleConfigurationBuilder::create_builder()
            .add_base_connection()
            .add_entity_manager(php_array![
                "entity_managers" => php_array![
                    "default" => php_array![
                        "mappings" => php_array!["XmlBundle" => php_array![]],
                    ],
                    "purchase_logs" => php_array![
                        "mappings" => php_array!["NewXmlBundle" => php_array![]],
                    ],
                ],
            ])
            .build();

        load(&extension, &[Value::from(config)], &mut container);

        assert_autowiring_aliases(
            &container,
            &[
                (
                    format!("{ENTITY_MANAGER_INTERFACE} $defaultEntityManager"),
                    "doctrine.orm.default_entity_manager",
                ),
                (
                    format!("{ENTITY_MANAGER_INTERFACE} $purchaseLogsEntityManager"),
                    "doctrine.orm.purchase_logs_entity_manager",
                ),
            ],
        );
    });
}

#[test]
fn testPublicServicesAndAliases() {
    run(|| {
        let mut container = get_container(&["XmlBundle"]);
        let extension = DoctrineExtension::new();
        let config = BundleConfigurationBuilder::create_builder_with_base_values().build();

        load(&extension, &[Value::from(config)], &mut container);

        assert!(definition(&container, "doctrine").is_public());
        assert!(
            container
                .get_alias("doctrine.orm.entity_manager")
                .expect("alias")
                .is_public()
        );
        assert!(
            container
                .get_alias("database_connection")
                .expect("alias")
                .is_public()
        );
    });
}

#[test]
fn testDbalGenerateDefaultConnectionConfiguration() {
    run(|| {
        let mut container = get_container(&["XmlBundle"]);
        let extension = Arc::new(DoctrineExtension::new());

        container.register_extension(extension.clone());

        load(
            &extension,
            &[Value::from(php_array!["dbal" => php_array![]])],
            &mut container,
        );

        // doctrine.dbal.default_connection
        assert_equals(
            "%doctrine.default_connection%",
            argument(&definition(&container, "doctrine"), 3),
            "",
        );
        assert_equals(
            "default",
            parameter(&container, "doctrine.default_connection"),
            "",
        );
        let config = arr(&argument(
            &definition(&container, "doctrine.dbal.default_connection"),
            0,
        ));
        assert_equals("root", at(&config, "user"), "");
        assert!(at(&config, "password").is_null());
        assert_equals("localhost", at(&config, "host"), "");
        assert!(at(&config, "port").is_null());
        assert_equals("pdo_mysql", at(&config, "driver"), "");
        assert_equals(PhpArray::new(), at(&config, "driverOptions"), "");
    });
}

#[test]
fn testDbalOverrideDefaultConnection() {
    run(|| {
        let mut container = get_container(&["XmlBundle"]);
        let extension = Arc::new(DoctrineExtension::new());

        container.register_extension(extension.clone());

        load(
            &extension,
            &[
                Value::from(php_array![]),
                Value::from(php_array!["dbal" => php_array!["default_connection" => "foo"]]),
                Value::from(php_array![]),
            ],
            &mut container,
        );

        // doctrine.dbal.default_connection
        assert_equals(
            "%doctrine.default_connection%",
            argument(&definition(&container, "doctrine"), 3),
            "->load() overrides existing configuration options",
        );
        assert_equals(
            "foo",
            parameter(&container, "doctrine.default_connection"),
            "->load() overrides existing configuration options",
        );
    });
}

#[test]
fn testDbalOverrideDefaultConnectionWithAdditionalConfiguration() {
    run(|| {
        let mut container = get_container(&["XmlBundle"]);
        let extension = Arc::new(DoctrineExtension::new());

        container.register_extension(extension.clone());

        load(
            &extension,
            &[
                Value::from(php_array!["dbal" => php_array!["default_connection" => "foo"]]),
                Value::from(php_array!["dbal" => php_array![
                    "types" => php_array!["foo" => "App\\Doctrine\\FooType"],
                ]]),
            ],
            &mut container,
        );

        // doctrine.dbal.default_connection
        assert_equals(
            "%doctrine.default_connection%",
            argument(&definition(&container, "doctrine"), 3),
            "->load() overrides existing configuration options",
        );
        assert_equals(
            "foo",
            parameter(&container, "doctrine.default_connection"),
            "->load() overrides existing configuration options",
        );
    });
}

#[test]
fn testDbalInvalidDriverScheme() {
    run(|| {
        let extension = DoctrineExtension::new();

        assert_throws(
            extension.load(
                &[Value::from(php_array!["dbal" => php_array![
                    "driver_schemes" => php_array![
                        "pdo-mysql" => "sqlite3",
                        "pgsql" => "pgsql",
                        "other" => "mysqli",
                    ],
                ]])],
                &mut get_container(&["XmlBundle"]),
            ),
            INVALID_CONFIGURATION_EXCEPTION,
            Some(
                "Invalid configuration for path \"doctrine.dbal.driver_schemes\": Registering a scheme with the name of one of the official drivers is forbidden, as those are defined in DBAL itself. The following schemes are forbidden: pdo-mysql, pgsql",
            ),
        );
    });
}

#[test]
fn testOrmRequiresDbal() {
    run(|| {
        let extension = DoctrineExtension::new();

        assert_throws(
            extension.load(
                &[Value::from(
                    php_array!["orm" => php_array!["auto_mapping" => true]],
                )],
                &mut get_container(&["XmlBundle"]),
            ),
            "LogicException",
            Some("Configuring the ORM layer requires to configure the DBAL layer as well."),
        );
    });
}

/// `supportsAutoDiscovery()`: the ported container has
/// `findTaggedResourceIds()`; `AttributeDriver::__construct()`'s `$paths`
/// type is the recorded one.
fn supports_auto_discovery() -> bool {
    classes()
        .class(ATTRIBUTE_DRIVER)
        .and_then(|class| {
            class
                .declared_method("__construct")
                .and_then(|method| method.parameters.iter().find(|p| p.name == "paths"))
                .and_then(|paths| paths.type_.clone())
        })
        .is_some_and(|type_| type_.contains('|'))
}

#[test]
fn testAutoDiscoverEntities() {
    run(|| {
        let extension = DoctrineExtension::new();
        let mut container = get_container(&["XmlBundle"]);
        let config = php_array![
            "dbal" => php_array![],
            "orm" => php_array!["auto_discover_entities" => true],
        ];

        if !supports_auto_discovery() {
            assert_throws(
                extension.load(&[Value::from(config)], &mut container),
                "LogicException",
                Some("The \"auto_discover_entities\" option requires"),
            );

            return;
        }

        load(&extension, &[Value::from(config)], &mut container);

        let locator_id = "doctrine.orm.default_auto_discover_class_locator";
        assert!(definition(&container, locator_id).has_tag(entity_auto_discovery_pass::TAG));

        let driver_def = definition(
            &container,
            "doctrine.orm.default_auto_discover_metadata_driver",
        );
        assert_same(ATTRIBUTE_DRIVER, class(&driver_def), "");
        assert_equals(
            php_array![reference(locator_id)],
            driver_def.arguments(),
            "",
        );

        assert!(contains_call(
            &definition(&container, "doctrine.orm.default_metadata_driver"),
            "setDefaultDriver",
            php_array![reference(
                "doctrine.orm.default_auto_discover_metadata_driver"
            )],
        ));
    });
}

#[test]
fn testAutoDiscoverEntitiesIsEnabledWhenNoMappingIsConfigured() {
    run(|| {
        let mut container = get_container(&["XmlBundle"]);
        load(
            &DoctrineExtension::new(),
            &[Value::from(
                php_array!["dbal" => php_array![], "orm" => php_array![]],
            )],
            &mut container,
        );

        assert_eq!(
            supports_auto_discovery(),
            container.has_definition("doctrine.orm.default_auto_discover_class_locator")
        );
    });
}

#[rstest]
#[case::auto_mapping(php_array!["auto_mapping" => true])]
#[case::mappings(php_array!["mappings" => php_array!["XmlBundle" => Value::Null]])]
#[case::auto_discover_entities(php_array!["auto_discover_entities" => false])]
fn testAutoDiscoverEntitiesStaysOff(#[case] orm_config: PhpArray) {
    run(|| {
        let mut container = get_container(&["XmlBundle"]);
        load(
            &DoctrineExtension::new(),
            &[Value::from(
                php_array!["dbal" => php_array![], "orm" => orm_config],
            )],
            &mut container,
        );

        assert!(!container.has_definition("doctrine.orm.default_auto_discover_class_locator"));
    });
}

/// `getAutomappingConfigurations()`.
#[rstest]
#[case::mappings(php_array![
    "em1" => php_array!["mappings" => php_array!["XmlBundle" => Value::Null]],
    "em2" => php_array!["mappings" => php_array!["NewXmlBundle" => Value::Null]],
])]
#[case::auto_mapping(php_array![
    "em1" => php_array!["auto_mapping" => true],
    "em2" => php_array!["mappings" => php_array!["NewXmlBundle" => Value::Null]],
])]
#[case::auto_mapping_and_mappings(php_array![
    "em1" => php_array![
        "auto_mapping" => true,
        "mappings" => php_array!["XmlBundle" => Value::Null],
    ],
    "em2" => php_array!["mappings" => php_array!["NewXmlBundle" => Value::Null]],
])]
fn testAutomapping(#[case] entity_managers: PhpArray) {
    run(|| {
        let extension = DoctrineExtension::new();

        let mut container = get_container(&["XmlBundle", "NewXmlBundle"]);

        load(
            &extension,
            &[Value::from(php_array![
                "dbal" => php_array![
                    "default_connection" => "cn1",
                    "connections" => php_array![
                        "cn1" => php_array![],
                        "cn2" => php_array![],
                    ],
                ],
                "orm" => php_array!["entity_managers" => entity_managers],
            ])],
            &mut container,
        );

        let config_em1 = definition(&container, "doctrine.orm.em1_configuration");
        let config_em2 = definition(&container, "doctrine.orm.em2_configuration");

        assert!(contains_call(
            &config_em1,
            "setEntityNamespaces",
            php_array![php_array!["XmlBundle" => "Fixtures\\Bundles\\XmlBundle\\Entity"]],
        ));

        assert!(contains_call(
            &config_em2,
            "setEntityNamespaces",
            php_array![php_array!["NewXmlBundle" => "Fixtures\\Bundles\\NewXmlBundle\\Entity"]],
        ));
    });
}

#[test]
fn testDbalLoad() {
    run(|| {
        let mut container = get_container(&["XmlBundle"]);
        let extension = DoctrineExtension::new();

        load(
            &extension,
            &[
                Value::from(php_array!["dbal" => php_array![
                    "connections" => php_array!["default" => php_array!["password" => "foo"]],
                ]]),
                Value::from(php_array![]),
                Value::from(php_array!["dbal" => php_array!["default_connection" => "foo"]]),
                Value::from(php_array![]),
            ],
            &mut container,
        );

        let config = arr(&argument(
            &definition(&container, "doctrine.dbal.default_connection"),
            0,
        ));

        assert_equals("foo", at(&config, "password"), "");
        assert_equals("root", at(&config, "user"), "");
    });
}

#[test]
fn testDbalWrapperClass() {
    run(|| {
        let mut container = get_container(&["XmlBundle"]);
        let extension = DoctrineExtension::new();

        load(
            &extension,
            &[
                Value::from(php_array!["dbal" => php_array![
                    "connections" => php_array![
                        "default" => php_array![
                            "password" => "foo",
                            "wrapper_class" => test_wrapper_class(),
                        ],
                        "second" => php_array!["password" => "boo"],
                    ],
                ]]),
                Value::from(php_array![]),
                Value::from(php_array!["dbal" => php_array!["default_connection" => "foo"]]),
                Value::from(php_array![]),
            ],
            &mut container,
        );

        assert_equals(
            test_wrapper_class(),
            class(&definition(&container, "doctrine.dbal.default_connection")),
            "",
        );
        assert!(class(&definition(&container, "doctrine.dbal.second_connection")).is_null());
    });
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "upstream's test, assertion by assertion"
)]
fn testDependencyInjectionConfigurationDefaults() {
    run(|| {
        let mut container = get_container(&["XmlBundle"]);
        let extension = DoctrineExtension::new();
        let config = BundleConfigurationBuilder::create_builder_with_base_values().build();

        load(&extension, &[Value::from(config)], &mut container);

        let config = BundleConfigurationBuilder::create_builder()
            .add_base_connection()
            .add_entity_manager(php_array![
                "default_entity_manager" => "default",
                "entity_managers" => php_array![
                    "default" => php_array![
                        "mappings" => php_array!["XmlBundle" => php_array![]],
                    ],
                ],
            ])
            .build();

        let mut container = get_container(&["XmlBundle"]);
        load(&extension, &[Value::from(config)], &mut container);
        compile_container(&mut container);

        let def = definition(&container, "doctrine.dbal.default_connection");

        let args = def.arguments();
        let args0 = arr(&at(&args, 0));
        assert_equals("pdo_mysql", at(&args0, "driver"), "");
        assert_equals("localhost", at(&args0, "host"), "");
        assert_equals("root", at(&args0, "user"), "");
        assert_equals(
            "doctrine.dbal.default_connection.configuration",
            at(&args, 1),
            "",
        );
        assert_eq!(0, def.method_calls().len());

        let def = definition(&container, "doctrine.orm.default_entity_manager");
        assert_equals(ENTITY_MANAGER, class(&def), "");

        assert!(def.factory().is_null());

        assert_equals(
            php_array!["default" => "doctrine.orm.default_entity_manager"],
            parameter(&container, "doctrine.entity_managers"),
            "Set of the existing EntityManagers names is incorrect.",
        );
        assert_equals(
            php_array!["default" => "default"],
            parameter(&container, "doctrine.entity_manager_connections"),
            "Set of the connections used by the EntityManagers is incorrect.",
        );
        assert_equals(
            "%doctrine.entity_managers%",
            argument(&definition(&container, "doctrine"), 2),
            "Set of the existing EntityManagers names is incorrect.",
        );

        let arguments = def.arguments();
        assert!(Reference::from_value(&at(&arguments, 0)).is_some());
        assert_equals("doctrine.dbal.default_connection", at(&arguments, 0), "");
        assert!(Reference::from_value(&at(&arguments, 1)).is_some());
        assert_equals("doctrine.orm.default_configuration", at(&arguments, 1), "");

        let def = definition(&container, "doctrine.orm.default_configuration");
        let calls: Vec<PhpArray> = def.method_calls().values().map(arr).collect();

        assert_equals(
            php_array!["XmlBundle" => "Fixtures\\Bundles\\XmlBundle\\Entity"],
            at(&arr(&at(&calls[0], 1)), 0),
            "",
        );
        let mut references = Vec::new();
        for call in &calls {
            let first = at(&arr(&at(call, 1)), 0);
            let Some(reference) = Reference::from_value(&first) else {
                continue;
            };

            references.push(reference.id().to_owned());
        }

        for id in [
            "doctrine.orm.default_metadata_cache",
            "doctrine.orm.default_query_cache",
            "doctrine.orm.default_result_cache",
            "doctrine.orm.naming_strategy.default",
            "doctrine.orm.quote_strategy.default",
            "doctrine.orm.typed_field_mapper.default",
            "doctrine.orm.default_entity_listener_resolver",
        ] {
            assert!(references.iter().any(|r| r == id), "{id}: {references:?}");
        }

        let def = definition(&container, "doctrine.orm.default_metadata_cache_warmer");
        assert_same(DOCTRINE_METADATA_CACHE_WARMER, class(&def), "");
        assert_equals(
            php_array![
                reference("doctrine.orm.default_entity_manager"),
                "%kernel.build_dir%/doctrine/orm/default_metadata.php",
            ],
            def.arguments(),
            "",
        );

        let def = definition(
            &container,
            &alias(&container, "doctrine.orm.default_metadata_cache"),
        );
        assert_equals(PHP_ARRAY_ADAPTER, class(&def), "");

        let arguments = def.arguments();
        assert_same(
            "%kernel.build_dir%/doctrine/orm/default_metadata.php",
            at(&arguments, 0),
            "",
        );
        let wrapped_definition = Definition::from_value(&at(&arguments, 1)).expect("a Definition");
        assert_same(ARRAY_ADAPTER, class(&wrapped_definition), "");

        let def = definition(
            &container,
            &alias(&container, "doctrine.orm.default_query_cache"),
        );
        assert_same(ARRAY_ADAPTER, class(&def), "");

        let def = definition(
            &container,
            &alias(&container, "doctrine.orm.default_result_cache"),
        );
        assert_same(ARRAY_ADAPTER, class(&def), "");
    });
}

#[test]
fn testSingleEntityManagerWithDefaultConfiguration() {
    run(|| {
        let mut container = get_container(&["XmlBundle"]);
        let extension = DoctrineExtension::new();

        let configuration_array =
            BundleConfigurationBuilder::create_builder_with_base_values().build();

        load(
            &extension,
            &[Value::from(configuration_array)],
            &mut container,
        );
        compile_container(&mut container);

        let def = definition(&container, "doctrine.orm.default_entity_manager");
        assert_equals(ENTITY_MANAGER, class(&def), "");

        assert_dic_constructor_arguments(
            &def,
            php_array![
                reference("doctrine.dbal.default_connection"),
                reference("doctrine.orm.default_configuration"),
                reference("doctrine.dbal.default_connection.event_manager"),
            ],
        );
    });
}

#[rstest]
#[case::empty_array(Value::from(PhpArray::new()))]
#[case::null(Value::Null)]
fn testSingleEntityManagerWithEmptyConfiguration(#[case] orm_configuration: Value) {
    run(|| {
        let mut container = get_container(&["XmlBundle"]);
        let extension = DoctrineExtension::new();

        load(
            &extension,
            &[Value::from(
                php_array!["dbal" => php_array![], "orm" => orm_configuration],
            )],
            &mut container,
        );

        assert_equals(
            "default",
            parameter(&container, "doctrine.default_entity_manager"),
            "",
        );
    });
}

#[test]
fn testSingleEntityManagerWithDefaultSecondLevelCacheConfiguration() {
    run(|| {
        let mut container = get_container(&["XmlBundle"]);
        let extension = DoctrineExtension::new();

        let configuration_array = BundleConfigurationBuilder::create_builder_with_base_values()
            .add_base_second_level_cache()
            .build();

        load(
            &extension,
            &[Value::from(configuration_array)],
            &mut container,
        );
        compile_container(&mut container);

        let def = definition(&container, "doctrine.orm.default_entity_manager");
        assert_equals(ENTITY_MANAGER, class(&def), "");

        assert_dic_constructor_arguments(
            &def,
            php_array![
                reference("doctrine.dbal.default_connection"),
                reference("doctrine.orm.default_configuration"),
                reference("doctrine.dbal.default_connection.event_manager"),
            ],
        );

        let slc_definition = definition(
            &container,
            "doctrine.orm.default_second_level_cache.default_cache_factory",
        );
        assert_equals(DEFAULT_CACHE_FACTORY, class(&slc_definition), "");
    });
}

#[test]
fn testSingleEntityManagerWithCustomSecondLevelCacheConfiguration() {
    run(|| {
        let mut container = get_container(&["XmlBundle"]);
        let extension = DoctrineExtension::new();

        let configuration_array = BundleConfigurationBuilder::create_builder_with_base_values()
            .add_second_level_cache(
                php_array![
                    "region_cache_driver" => php_array!["type" => "service", "id" => "my_cache"],
                    "regions" => php_array![
                        "hour_region" => php_array!["lifetime" => 3600],
                    ],
                    "factory" => "XmlBundle\\Cache\\MyCacheFactory",
                ],
                "default",
            )
            .build();

        load(
            &extension,
            &[Value::from(configuration_array)],
            &mut container,
        );
        compile_container(&mut container);

        let def = definition(&container, "doctrine.orm.default_entity_manager");
        assert_equals(ENTITY_MANAGER, class(&def), "");

        assert_dic_constructor_arguments(
            &def,
            php_array![
                reference("doctrine.dbal.default_connection"),
                reference("doctrine.orm.default_configuration"),
                reference("doctrine.dbal.default_connection.event_manager"),
            ],
        );

        let slc_definition = definition(
            &container,
            "doctrine.orm.default_second_level_cache.default_cache_factory",
        );
        assert_equals(
            "XmlBundle\\Cache\\MyCacheFactory",
            class(&slc_definition),
            "",
        );
    });
}

#[test]
fn testBundleEntityAliases() {
    run(|| {
        let mut container = get_container(&["XmlBundle"]);
        let extension = DoctrineExtension::new();

        let mut config = BundleConfigurationBuilder::create_builder()
            .add_base_connection()
            .build();
        config.insert(
            "orm",
            Value::from(php_array![
                "default_entity_manager" => "default",
                "entity_managers" => php_array![
                    "default" => php_array![
                        "mappings" => php_array!["XmlBundle" => php_array![]],
                    ],
                ],
            ]),
        );
        load(&extension, &[Value::from(config)], &mut container);

        let def = definition(&container, "doctrine.orm.default_configuration");
        assert_dic_definition_method_call_once(
            &def,
            "setEntityNamespaces",
            Some(php_array![php_array![
                "XmlBundle" => "Fixtures\\Bundles\\XmlBundle\\Entity"
            ]]),
        );
    });
}

#[test]
fn testOverwriteEntityAliases() {
    run(|| {
        let mut container = get_container(&["XmlBundle"]);
        let extension = DoctrineExtension::new();

        let mut config = BundleConfigurationBuilder::create_builder()
            .add_base_connection()
            .build();
        config.insert(
            "orm",
            Value::from(php_array![
                "default_entity_manager" => "default",
                "entity_managers" => php_array![
                    "default" => php_array![
                        "mappings" => php_array!["XmlBundle" => php_array!["alias" => "xml"]],
                    ],
                ],
            ]),
        );

        let ((), deprecations) = symfony_deprecation_contracts::collect(|| {
            load(&extension, &[Value::from(config)], &mut container);
        });
        let expected = "Since doctrine/doctrine-bundle 3.4: The \"doctrine.orm.entity_managers.default.mappings.XmlBundle.alias\" option is deprecated and will be removed in DoctrineBundle 4.0, as Doctrine ORM no longer supports entity namespace aliases.";
        let deprecations: Vec<String> = deprecations
            .iter()
            .map(|d| String::from_utf8_lossy(&d.message).into_owned())
            .collect();
        assert!(
            deprecations.iter().any(|d| d == expected),
            "Expected deprecation with message \"{expected}\" was not triggered: {deprecations:?}"
        );

        let def = definition(&container, "doctrine.orm.default_configuration");
        assert_dic_definition_method_call_once(
            &def,
            "setEntityNamespaces",
            Some(php_array![php_array![
                "xml" => "Fixtures\\Bundles\\XmlBundle\\Entity"
            ]]),
        );
    });
}

#[test]
fn testOverrideDefaultEntityManagerWithAdditionalConfiguration() {
    run(|| {
        let mut container = get_container(&["XmlBundle"]);
        let extension = DoctrineExtension::new();

        load(
            &extension,
            &[
                Value::from(php_array![
                    "dbal" => php_array![],
                    "orm" => php_array![
                        "default_entity_manager" => "app",
                        "entity_managers" => php_array![
                            "app" => php_array![
                                "mappings" => php_array!["XmlBundle" => php_array!["alias" => "xml"]],
                            ],
                        ],
                    ],
                ]),
                Value::from(php_array!["orm" => php_array![
                    "metadata_cache_driver" => php_array![
                        "type" => "pool",
                        "pool" => "doctrine.system_cache_pool",
                    ],
                ]]),
            ],
            &mut container,
        );

        assert_equals(
            "app",
            parameter(&container, "doctrine.default_entity_manager"),
            "",
        );
    });
}

#[test]
fn testXmlBundleMappingDetection() {
    run(|| {
        let mut container = get_container(&["XmlBundle"]);
        let extension = DoctrineExtension::new();

        let config = BundleConfigurationBuilder::create_builder()
            .add_base_connection()
            .add_entity_manager(php_array![
                "default_entity_manager" => "default",
                "entity_managers" => php_array![
                    "default" => php_array![
                        "mappings" => php_array!["XmlBundle" => php_array![]],
                    ],
                ],
            ])
            .build();
        load(&extension, &[Value::from(config)], &mut container);

        let def = definition(&container, "doctrine.orm.default_metadata_driver");
        assert_dic_definition_method_call_once(
            &def,
            "addDriver",
            Some(php_array![
                reference("doctrine.orm.default_xml_metadata_driver"),
                "Fixtures\\Bundles\\XmlBundle\\Entity",
            ]),
        );
    });
}

#[test]
fn testAttributesBundleMappingDetection() {
    run(|| {
        let mut container = get_container(&["AttributesBundle"]);
        let extension = DoctrineExtension::new();

        let config = BundleConfigurationBuilder::create_builder()
            .add_base_connection()
            .add_entity_manager(php_array![
                "default_entity_manager" => "default",
                "entity_managers" => php_array![
                    "default" => php_array![
                        "mappings" => php_array![
                            "AttributesBundle" => php_array!["type" => "attribute"],
                        ],
                    ],
                ],
            ])
            .build();
        load(&extension, &[Value::from(config)], &mut container);

        let def = definition(&container, "doctrine.orm.default_metadata_driver");
        assert_dic_definition_method_call_once(
            &def,
            "addDriver",
            Some(php_array![
                reference("doctrine.orm.default_attribute_metadata_driver"),
                "Fixtures\\Bundles\\AttributesBundle\\Entity",
            ]),
        );

        let attribute_driver = service(
            &mut container,
            "doctrine.orm.default_attribute_metadata_driver",
        );
        assert_eq!(
            ATTRIBUTE_DRIVER,
            attribute_driver.as_object().expect("an object").class()
        );
    });
}

#[test]
fn testOrmMergeConfigs() {
    run(|| {
        let mut container = get_container(&["XmlBundle", "AttributesBundle"]);
        let extension = DoctrineExtension::new();

        let config1 = BundleConfigurationBuilder::create_builder()
            .add_base_connection()
            .add_entity_manager(php_array![
                "default_entity_manager" => "default",
                "entity_managers" => php_array![
                    "default" => php_array![
                        "fetch_mode_subselect_batch_size" => 13,
                        "mappings" => php_array![
                            "AttributesBundle" => php_array!["type" => "attribute"],
                        ],
                    ],
                ],
            ])
            .build();
        let config2 = BundleConfigurationBuilder::create_builder()
            .add_base_connection()
            .add_entity_manager(php_array![
                "default_entity_manager" => "default",
                "entity_managers" => php_array![
                    "default" => php_array![
                        "fetch_mode_subselect_batch_size" => 42,
                        "mappings" => php_array!["XmlBundle" => php_array![]],
                    ],
                ],
            ])
            .build();
        load(
            &extension,
            &[Value::from(config1), Value::from(config2)],
            &mut container,
        );

        let def = definition(&container, "doctrine.orm.default_metadata_driver");
        assert_dic_definition_method_call_at(
            0,
            &def,
            "addDriver",
            Some(php_array![
                reference("doctrine.orm.default_attribute_metadata_driver"),
                "Fixtures\\Bundles\\AttributesBundle\\Entity",
            ]),
            false,
        );
        assert_dic_definition_method_call_at(
            1,
            &def,
            "addDriver",
            Some(php_array![
                reference("doctrine.orm.default_xml_metadata_driver"),
                "Fixtures\\Bundles\\XmlBundle\\Entity",
            ]),
            false,
        );
    });
}

#[test]
fn testUseSchemaEditorApiIsNotSetByDefault() {
    run(|| {
        let mut container = get_container(&["XmlBundle"]);
        let extension = DoctrineExtension::new();

        let config = BundleConfigurationBuilder::create_builder()
            .add_base_connection()
            .add_base_entity_manager()
            .build();
        load(&extension, &[Value::from(config)], &mut container);

        let def = definition(&container, "doctrine.orm.default_configuration");
        let method_calls = method_names(&def);

        assert!(!method_calls.iter().any(|m| m == "setUseSchemaEditorApi"));
    });
}

#[test]
fn testMessengerIntegration() {
    run(|| {
        let mut container =
            get_container_with(&["XmlBundle"], Arc::new(with_messenger(&registry(), true)));
        let extension = DoctrineExtension::new();

        let config = BundleConfigurationBuilder::create_builder()
            .add_base_connection()
            .build();
        load(&extension, &[Value::from(config)], &mut container);

        for id in [
            "messenger.middleware.doctrine_transaction",
            "messenger.middleware.doctrine_ping_connection",
            "messenger.middleware.doctrine_close_connection",
            "doctrine.orm.messenger.event_subscriber.doctrine_clear_entity_manager",
        ] {
            assert_eq!(definition(&container, id).arguments().len(), 1, "{id}");
        }

        let dbal_middlewares = [
            ("messenger.middleware.doctrine_dbal_transaction", 1),
            ("messenger.middleware.doctrine_dbal_ping_connection", 1),
            ("messenger.middleware.doctrine_dbal_close_connection", 1),
            (
                "messenger.middleware.doctrine_dbal_open_transaction_logger",
                2,
            ),
        ];

        let has_dbal_middlewares = get_version("symfony/doctrine-bridge")
            .ok()
            .flatten()
            .is_some_and(|version| version_compare(version.as_bytes(), b"8.2") >= 0);

        for (middleware_id, argument_count) in dbal_middlewares {
            if has_dbal_middlewares {
                assert_eq!(
                    definition(&container, middleware_id).arguments().len(),
                    argument_count
                );
            } else {
                assert!(!container.has_definition(middleware_id), "{middleware_id}");
            }
        }
    });
}

#[test]
fn testMessengerIntegrationWithDoctrineTransport() {
    run(|| {
        let mut container =
            get_container_with(&["XmlBundle"], Arc::new(with_messenger(&registry(), true)));
        let extension = DoctrineExtension::new();

        let config = BundleConfigurationBuilder::create_builder()
            .add_base_connection()
            .build();
        load(&extension, &[Value::from(config)], &mut container);

        assert!(container.has_definition("messenger.transport.doctrine.factory"));

        let messenger_transport_doctrine_factory =
            definition(&container, "messenger.transport.doctrine.factory");

        assert_eq!(messenger_transport_doctrine_factory.arguments().len(), 2);
        let reference_id = |index| {
            Reference::from_value(&argument(&messenger_transport_doctrine_factory, index))
                .map(ToString::to_string)
        };
        assert_eq!(reference_id(0).as_deref(), Some("doctrine"));
        assert_eq!(
            reference_id(1).as_deref(),
            Some("messenger.transport.doctrine.pg_notify_on_idle_listener")
        );

        assert_eq!(
            messenger_transport_doctrine_factory.class().as_deref(),
            Some(DOCTRINE_TRANSPORT_FACTORY)
        );

        assert!(messenger_transport_doctrine_factory.has_tag("messenger.transport_factory"));
        assert!(
            container
                .find_tags()
                .iter()
                .any(|tag| tag == "messenger.transport_factory")
        );
    });
}

#[test]
fn testMessengerIntegrationWithoutDoctrineTransport() {
    run(|| {
        let mut container =
            get_container_with(&["XmlBundle"], Arc::new(with_messenger(&registry(), false)));
        let extension = DoctrineExtension::new();

        let config = BundleConfigurationBuilder::create_builder()
            .add_base_connection()
            .build();
        load(&extension, &[Value::from(config)], &mut container);

        assert!(!container.has_definition("messenger.transport.doctrine.factory"));
        assert!(!container.has_definition("doctrine.orm.messenger.doctrine_schema_subscriber"));
        assert!(!container.has_definition("doctrine.orm.messenger.doctrine_schema_listener"));
        assert!(
            !container
                .find_tags()
                .iter()
                .any(|tag| tag == "messenger.transport_factory")
        );
    });
}

#[test]
fn testInvalidCacheConfiguration() {
    run(|| {
        let mut container = get_container(&["XmlBundle"]);
        let extension = DoctrineExtension::new();

        let config = BundleConfigurationBuilder::create_builder()
            .add_base_connection()
            .add_entity_manager(php_array!["metadata_cache_driver" => "redis"])
            .build();

        assert_throws(
            extension.load(&[Value::from(config)], &mut container),
            "InvalidArgumentException",
            Some(
                "Unknown cache of type \"redis\" configured for cache \"metadata_cache\" in entity manager \"default\"",
            ),
        );
    });
}

/// `cacheConfigurationProvider()`.
#[rstest]
#[case::query_cache_default(
    "doctrine.orm.default_query_cache",
    "cache.doctrine.orm.default.query",
    "query_cache_driver",
    php_array!["type" => Value::Null]
)]
#[case::result_cache_default(
    "doctrine.orm.default_result_cache",
    "cache.doctrine.orm.default.result",
    "result_cache_driver",
    php_array!["type" => Value::Null]
)]
#[case::query_cache_pool(
    "doctrine.orm.default_query_cache",
    "query_cache_pool",
    "query_cache_driver",
    php_array!["type" => "pool", "pool" => "query_cache_pool"]
)]
#[case::result_cache_pool(
    "doctrine.orm.default_result_cache",
    "result_cache_pool",
    "result_cache_driver",
    php_array!["type" => "pool", "pool" => "result_cache_pool"]
)]
#[case::query_cache_service(
    "doctrine.orm.default_query_cache",
    "service_target_query",
    "query_cache_driver",
    php_array!["type" => "service", "id" => "service_target_query"]
)]
#[case::result_cache_service(
    "doctrine.orm.default_result_cache",
    "service_target_result",
    "result_cache_driver",
    php_array!["type" => "service", "id" => "service_target_result"]
)]
#[case::metadata_cache_default(
    "doctrine.orm.default_metadata_cache",
    "cache.doctrine.orm.default.metadata",
    "metadata_cache_driver",
    php_array!["type" => Value::Null]
)]
#[case::metadata_cache_pool(
    "doctrine.orm.default_metadata_cache",
    "metadata_cache_pool",
    "metadata_cache_driver",
    php_array!["type" => "pool", "pool" => "metadata_cache_pool"]
)]
#[case::metadata_cache_service(
    "doctrine.orm.default_metadata_cache",
    "service_target_metadata",
    "metadata_cache_driver",
    php_array!["type" => "service", "id" => "service_target_metadata"]
)]
fn testCacheConfiguration(
    #[case] expected_alias_name: &str,
    #[case] expected_target: &str,
    #[case] cache_name: &str,
    #[case] cache_config: PhpArray,
) {
    run(|| {
        let mut container = get_container(&["XmlBundle"]);
        let extension = DoctrineExtension::new();

        let config = BundleConfigurationBuilder::create_builder()
            .add_base_connection()
            .add_entity_manager(php_array![cache_name => cache_config])
            .build();

        load(&extension, &[Value::from(config)], &mut container);

        assert!(container.has_alias(expected_alias_name));
        assert_equals(expected_target, alias(&container, expected_alias_name), "");
    });
}

/// `provideDbalTypeAttribute()`.
#[rstest]
#[case::with_type_name("DbalType", "dbal_type".to_owned())]
#[case::without_type_name("DbalTypeNoName", fixture("DbalTypeNoName"))]
fn testAsDbalTypeAttribute(#[case] type_classname: &str, #[case] expected_type_name: String) {
    run(|| {
        let mut container = get_container(&["XmlBundle"]);
        let extension = DoctrineExtension::new();

        let config = BundleConfigurationBuilder::create_builder()
            .add_base_connection()
            .build();

        load(&extension, &[Value::from(config)], &mut container);

        let configurator = attribute_configurator(&container, AS_DBAL_TYPE);

        let (attribute, reflector) =
            class_attribute(&container, &fixture(type_classname), AS_DBAL_TYPE);
        let def = Definition::child("");

        configurator(&def, &attribute, &reflector).expect("the configurator");

        let expected = php_array![
            "type_name" => expected_type_name.as_str(),
            "connection" => Value::Null,
        ];
        assert_same(php_array![expected], def.tag("doctrine.dbal.type"), "");
        assert_same(
            PhpArray::new(),
            def.tag("container.excluded"),
            "The type is a service, not excluded",
        );
    });
}

/// `provideAttributeExcludedFromContainer()`.
#[rstest]
#[case::Embeddable(EMBEDDABLE)]
#[case::Entity(ENTITY)]
#[case::MappedSuperclass(MAPPED_SUPERCLASS)]
fn testEntityAttributeExcludesFromContainer(#[case] class: &str) {
    run(|| {
        let mut container = get_container(&["XmlBundle"]);
        let extension = DoctrineExtension::new();

        let config = BundleConfigurationBuilder::create_builder()
            .add_base_connection()
            .add_base_entity_manager()
            .build();

        load(&extension, &[Value::from(config)], &mut container);

        let configurator = attribute_configurator(&container, class);

        let def = Definition::child("");
        // $attributes[$class]($definition): the other parameters are not read.
        let attribute = AttributeMetadata {
            class: class.to_owned(),
            arguments: PhpArray::new(),
        };
        let reflector = Reflector::Class(Arc::new(ClassMetadata::class("stdClass")));
        configurator(&def, &attribute, &reflector).expect("the configurator");

        assert_same(
            php_array![php_array!["source" => format!("with #[{class}] attribute")]],
            def.tag("container.excluded"),
            "",
        );
        assert!(def.is_abstract());
    });
}

#[test]
fn testAsEntityListenerAttribute() {
    run(|| {
        let mut container = get_container(&["XmlBundle"]);
        let extension = DoctrineExtension::new();

        let config = BundleConfigurationBuilder::create_builder()
            .add_base_connection()
            .add_base_entity_manager()
            .build();

        load(&extension, &[Value::from(config)], &mut container);

        let configurator = attribute_configurator(&container, AS_ENTITY_LISTENER);

        let (attribute, reflector) = class_attribute(
            &container,
            &fixture("Php8EntityListener"),
            AS_ENTITY_LISTENER,
        );
        let def = Definition::child("");

        configurator(&def, &attribute, &reflector).expect("the configurator");

        let expected = php_array![
            "event" => Value::Null,
            "method" => Value::Null,
            "lazy" => Value::Null,
            "entity_manager" => Value::Null,
            "entity" => Value::Null,
            "priority" => Value::Null,
        ];
        assert_same(
            php_array![expected],
            def.tag("doctrine.orm.entity_listener"),
            "",
        );
    });
}

#[test]
fn testAsDoctrineListenerAttribute() {
    run(|| {
        let mut container = get_container(&["XmlBundle"]);
        let extension = DoctrineExtension::new();

        let config = BundleConfigurationBuilder::create_builder()
            .add_base_connection()
            .add_base_entity_manager()
            .build();

        load(&extension, &[Value::from(config)], &mut container);

        let configurator = attribute_configurator(&container, AS_DOCTRINE_LISTENER);

        let (attribute, reflector) = class_attribute(
            &container,
            &fixture("Php8EventListener"),
            AS_DOCTRINE_LISTENER,
        );
        let def = Definition::child("");

        configurator(&def, &attribute, &reflector).expect("the configurator");

        let expected = php_array![
            "event" => POST_FLUSH,
            "priority" => Value::Null,
            "connection" => Value::Null,
            "before" => Value::Null,
            "after" => Value::Null,
        ];
        assert_same(php_array![expected], def.tag("doctrine.event_listener"), "");

        let def = Definition::child("");
        // new AsDoctrineListener(Events::postFlush, before: 'app.indexer', after: [...])
        let attribute = AttributeMetadata {
            class: AS_DOCTRINE_LISTENER.to_owned(),
            arguments: php_array![
                0 => POST_FLUSH,
                "before" => "app.indexer",
                "after" => php_array!["app.audit", "App\\Listener"],
            ],
        };

        // Query::ranOnPrimary() exists since symfony/doctrine-bridge 8.2, like the "before" and "after" options of the tag
        let ran_on_primary = container
            .class_registry()
            .class(DEBUG_QUERY)
            .is_some_and(|query| query.declared_method("ranOnPrimary").is_some());
        if !ran_on_primary {
            assert_throws(
                configurator(&def, &attribute, &reflector),
                "LogicException",
                Some(&format!(
                    "Using \"before\" or \"after\" in #[AsDoctrineListener] on \"{}\" requires symfony/doctrine-bridge 8.2 or higher.",
                    fixture("Php8EventListener")
                )),
            );
            return;
        }

        configurator(&def, &attribute, &reflector).expect("the configurator");

        let expected = php_array![
            "event" => POST_FLUSH,
            "priority" => Value::Null,
            "connection" => Value::Null,
            "before" => "app.indexer",
            "after" => php_array!["app.audit", "App\\Listener"],
        ];
        assert_same(php_array![expected], def.tag("doctrine.event_listener"), "");
    });
}

#[test]
fn testRegistrationsWithMiddlewaresAndSfDebugMiddleware() {
    run(|| {
        let mut container = get_container(&["XmlBundle"]);
        let extension = DoctrineExtension::new();

        let config = BundleConfigurationBuilder::create_builder()
            .add_connection(php_array![
                "connections" => php_array![
                    "conn1" => php_array![
                        "password" => "foo",
                        "logging" => true,
                        "profiling" => false,
                    ],
                    "conn2" => php_array![
                        "password" => "bar",
                        "logging" => false,
                        "profiling" => true,
                        "profiling_collect_backtrace" => false,
                    ],
                    "conn3" => php_array![
                        "password" => "bar",
                        "logging" => false,
                        "profiling" => true,
                        "profiling_collect_backtrace" => true,
                    ],
                ],
            ])
            .build();

        load(&extension, &[Value::from(config)], &mut container);

        assert!(container.has_definition("doctrine.dbal.logging_middleware"));

        let logging_middleware_tag_attributes =
            middleware_tag_attributes(&container, "doctrine.dbal.logging_middleware");

        let tag = |connection: &str| php_array!["connection" => connection, "priority" => 10];
        assert!(in_array(&tag("conn1"), &logging_middleware_tag_attributes));
        assert!(!in_array(&tag("conn2"), &logging_middleware_tag_attributes));
        assert!(!in_array(&tag("conn3"), &logging_middleware_tag_attributes));

        assert!(container.has_definition("doctrine.dbal.debug_middleware"));
        assert!(container.has_definition("doctrine.debug_data_holder"));

        let debug_middleware_tag_attributes =
            middleware_tag_attributes(&container, "doctrine.dbal.debug_middleware");

        assert!(!in_array(&tag("conn1"), &debug_middleware_tag_attributes));
        assert!(in_array(&tag("conn2"), &debug_middleware_tag_attributes));
        assert!(in_array(&tag("conn3"), &debug_middleware_tag_attributes));

        let arguments = definition(&container, "doctrine.debug_data_holder").arguments();
        assert_eq!(1, arguments.len());
        assert_same(php_array!["conn3"], at(&arguments, 0), "");
    });
}

#[test]
fn testDefinitionsToLogAndProfile() {
    run(|| {
        let mut container = get_container(&["XmlBundle"]);
        let extension = DoctrineExtension::new();

        let config = BundleConfigurationBuilder::create_builder()
            .add_connection(php_array![
                "connections" => php_array![
                    "conn1" => php_array![
                        "password" => "foo",
                        "logging" => true,
                        "profiling" => false,
                    ],
                    "conn2" => php_array![
                        "password" => "bar",
                        "logging" => false,
                        "profiling" => true,
                    ],
                ],
            ])
            .build();

        load(&extension, &[Value::from(config)], &mut container);

        assert!(container.has_definition("doctrine.dbal.logging_middleware"));

        let logging_middleware_tag_attributes =
            middleware_tag_attributes(&container, "doctrine.dbal.logging_middleware");

        assert!(
            in_array(
                &php_array!["connection" => "conn1", "priority" => 10],
                &logging_middleware_tag_attributes
            ),
            "Tag with connection conn1 not found for doctrine.dbal.logging_middleware"
        );
        assert!(
            !in_array(
                &php_array!["connection" => "conn2"],
                &logging_middleware_tag_attributes
            ),
            "Tag with connection conn2 found for doctrine.dbal.logging_middleware"
        );

        let debug_middleware_tag_attributes =
            middleware_tag_attributes(&container, "doctrine.dbal.debug_middleware");

        assert!(
            !in_array(
                &php_array!["connection" => "conn1", "priority" => 10],
                &debug_middleware_tag_attributes
            ),
            "Tag with connection conn1 found for doctrine.dbal.debug_middleware"
        );
        assert!(
            in_array(
                &php_array!["connection" => "conn2", "priority" => 10],
                &debug_middleware_tag_attributes
            ),
            "Tag with connection conn2 not found for doctrine.dbal.debug_middleware"
        );
    });
}

#[test]
fn testDefinitionsToLogQueriesLoggingFalse() {
    run(|| {
        let mut container = get_container(&["XmlBundle"]);
        let extension = DoctrineExtension::new();

        let config = BundleConfigurationBuilder::create_builder()
            .add_connection(php_array![
                "connections" => php_array![
                    "conn" => php_array![
                        "password" => "foo",
                        "logging" => false,
                    ],
                ],
            ])
            .build();

        load(&extension, &[Value::from(config)], &mut container);

        assert!(container.has_definition("doctrine.dbal.logging_middleware"));
        let abstract_middleware_def_tags =
            definition(&container, "doctrine.dbal.logging_middleware").tags();
        assert!(!abstract_middleware_def_tags.contains_key(&"doctrine.middleware".into()));
    });
}

#[test]
fn testDefinitionsIdleConnection() {
    run(|| {
        let mut container = get_container(&["XmlBundle"]);
        let extension = DoctrineExtension::new();

        let config = BundleConfigurationBuilder::create_builder()
            .add_connection(php_array![
                "connections" => php_array![
                    "conn1" => php_array![
                        "password" => "foo",
                        "logging" => false,
                        "profiling" => false,
                        "idle_connection_ttl" => 15,
                    ],
                    "conn2" => php_array![
                        "password" => "bar",
                        "logging" => false,
                        "profiling" => true,
                    ],
                ],
            ])
            .build();

        load(&extension, &[Value::from(config)], &mut container);

        assert!(container.has_definition("doctrine.dbal.idle_connection_middleware"));

        let abstract_middleware_def =
            definition(&container, "doctrine.dbal.idle_connection_middleware");
        let ttl_by_connection = arr(&argument(&abstract_middleware_def, 1));

        assert!(ttl_by_connection.contains_key(&"conn1".into()));
        assert_equals(15, at(&ttl_by_connection, "conn1"), "");
        assert!(ttl_by_connection.contains_key(&"conn2".into()));
        assert_equals(600, at(&ttl_by_connection, "conn2"), "");

        let idle_connection_middleware_tag_attributes =
            middleware_tag_attributes(&container, "doctrine.dbal.idle_connection_middleware");

        assert!(
            in_array(
                &php_array!["connection" => "conn1", "priority" => 10],
                &idle_connection_middleware_tag_attributes
            ),
            "Tag with connection conn1 not found for doctrine.dbal.idle_connection_middleware"
        );
        assert!(
            in_array(
                &php_array!["connection" => "conn2", "priority" => 10],
                &idle_connection_middleware_tag_attributes
            ),
            "Tag with connection conn2 found for doctrine.dbal.idle_connection_middleware"
        );
    });
}

#[test]
fn testEntityValueResolverExpressionLanguageIsCompiled() {
    run(|| {
        // symfony/expression-language, as in upstream's development install.
        let mut classes = registry();
        classes.add_class(ClassMetadata::class(EXPRESSION_LANGUAGE));
        let mut container = get_container_with(&["XmlBundle"], Arc::new(classes));
        load(
            &DoctrineExtension::new(),
            &[Value::from(
                BundleConfigurationBuilder::create_builder_with_base_values().build(),
            )],
            &mut container,
        );

        let expression_language = definition(
            &container,
            "doctrine.orm.entity_value_resolver.expression_language",
        );

        // CompiledExpressionLanguage exists since symfony/expression-language 8.2
        if container
            .class_registry()
            .class(COMPILED_EXPRESSION_LANGUAGE)
            .is_none()
        {
            assert!(!expression_language.has_tag("expression_language.compiled"));

            return;
        }

        assert_same(
            php_array![php_array![
                "string_expressions" => php_array![MAP_ENTITY => php_array!["expr"]],
            ]],
            expression_language.tag("expression_language.compiled"),
            "",
        );
    });
}

/// `testControllerResolver()` and `testConsoleCommandResolver()`: the
/// arguments of the resolver `$id`.
fn assert_entity_value_resolver(id: &str, simple_entity_manager_config: bool) {
    let mut container = get_container(&["XmlBundle"]);
    let extension = DoctrineExtension::new();
    let mut config = BundleConfigurationBuilder::create_builder_with_base_values().build();

    if simple_entity_manager_config {
        config.insert("orm", Value::from(PhpArray::new()));
    }

    let mut orm = arr(&at(&config, "orm"));
    orm.insert(
        "resolve_target_entities",
        Value::from(php_array!["Throwable" => "stdClass"]),
    );
    config.insert("orm", Value::from(orm.clone()));

    load(&extension, &[Value::from(config.clone())], &mut container);

    let controller_resolver = definition(&container, id);

    let map_entity = |evict_cache: Value, disabled: bool| {
        let definition = Definition::new(Some(MAP_ENTITY), PhpArray::new());
        definition.set_arguments(php_array![
            "$evictCache" => evict_cache,
            "$disabled" => disabled,
        ]);
        definition.to_value()
    };
    assert_equals(
        php_array![
            0 => reference("doctrine"),
            1 => Value::from(Reference::with_behavior(
                "doctrine.orm.entity_value_resolver.expression_language",
                InvalidBehavior::Ignore,
            )),
            2 => map_entity(Value::Null, false),
            3 => php_array!["Throwable" => "stdClass"],
        ],
        controller_resolver.arguments(),
        "",
    );

    let mut container = get_container(&["XmlBundle"]);

    orm.insert(
        "controller_resolver",
        Value::from(php_array![
            "enabled" => false,
            "evict_cache" => true,
        ]),
    );
    config.insert("orm", Value::from(orm));
    load(&extension, &[Value::from(config)], &mut container);

    assert_equals(
        map_entity(Value::Bool(true), true),
        argument(&definition(&container, id), 2),
        "",
    );
}

#[rstest]
#[case::simple_entity_manager_config(true)]
#[case::entity_managers(false)]
fn testControllerResolver(#[case] simple_entity_manager_config: bool) {
    run(|| {
        assert_entity_value_resolver(
            "doctrine.orm.entity_value_resolver",
            simple_entity_manager_config,
        );
    });
}

#[rstest]
#[case::simple_entity_manager_config(true)]
#[case::entity_managers(false)]
fn testConsoleCommandResolver(#[case] simple_entity_manager_config: bool) {
    run(|| {
        assert_entity_value_resolver(
            "doctrine.orm.entity_value_resolver.console",
            simple_entity_manager_config,
        );
    });
}

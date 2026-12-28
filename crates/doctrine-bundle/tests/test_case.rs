//! tests/TestCase.php: `createXmlBundleTestContainer()`, a compiled
//! container of `DoctrineExtension` on `pdo_sqlite` with the XML bundle's
//! mappings, whose Doctrine services are public. The classes are
//! `di_support`'s (the recorded ones, with the run-time constructors).
//!
//! Upstream: doctrine/doctrine-bundle tests/TestCase.php

#![expect(
    clippy::disallowed_types,
    reason = "the extension is shared as an Arc, as the container holds it"
)]

use std::env;
use std::sync::Arc;

use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use php2rs_doctrine_doctrinebundle::dependency_injection::DoctrineExtension;
use php2rs_doctrine_doctrinebundle::dependency_injection::compiler::RegisterDbalTypePass;
use symfony_dependency_injection::compiler::{Pass, PassType, ResolveChildDefinitionsPass};
use symfony_dependency_injection::extension::ExtensionInterface as _;
use symfony_dependency_injection::{ContainerBuilder, Definition, ParameterBag};

use crate::di_support::{TESTS, classes, dir};
use crate::test_case_all_public_compiler_pass::TestCaseAllPublicCompilerPass;

/// `ArrayAdapter::class`.
const ARRAY_ADAPTER: &str = "Symfony\\Component\\Cache\\Adapter\\ArrayAdapter";

/// `UserInterface::class`.
const USER_INTERFACE: &str = "Symfony\\Component\\Security\\Core\\User\\UserInterface";

/// `createXmlBundleTestContainer($func)`; `None` when `upstream/` is not
/// fetched.
pub fn create_xml_bundle_test_container(
    func: Option<&dyn Fn(&mut ContainerBuilder)>,
) -> Option<ContainerBuilder> {
    let dir = dir()?;
    let temp_dir = env::temp_dir()
        .to_string_lossy()
        .trim_end_matches(['/', '\\'])
        .to_owned();
    let mut container = ContainerBuilder::with_parameter_bag(
        ParameterBag::new(&php_array![
            "kernel.debug" => false,
            "kernel.bundles" => php_array!["XmlBundle" => "Fixtures\\Bundles\\XmlBundle\\XmlBundle"],
            "kernel.cache_dir" => temp_dir.as_str(),
            "kernel.build_dir" => temp_dir.as_str(),
            "kernel.environment" => "test",
            "kernel.root_dir" => format!("{dir}/../../../../../"), // src dir
            "kernel.project_dir" => format!("{dir}/../../../../../"), // src dir
            "kernel.bundles_metadata" => PhpArray::new(),
            "container.build_id" => "test",
        ])
        .expect("ParameterBag"),
    );
    container.set_class_registry(classes());

    let extension = Arc::new(DoctrineExtension::new());
    container.register_extension(extension.clone());
    extension
        .load(
            &[Value::from(php_array![
                "dbal" => php_array![
                    "connections" => php_array![
                        "default" => php_array![
                            "driver" => "pdo_sqlite",
                            "charset" => "UTF8",
                            "schema_manager_factory" => "doctrine.dbal.default_schema_manager_factory",
                        ],
                    ],
                    "default_connection" => "default",
                    "types" => php_array![
                        "test" => php_array![
                            "class" => format!("{TESTS}\\TestType"),
                        ],
                    ],
                ],
                "orm" => php_array![
                    "default_entity_manager" => "default",
                    "entity_managers" => php_array![
                        "default" => php_array![
                            "validate_xml_mapping" => true,
                            "mappings" => php_array![
                                "XmlBundle" => php_array![
                                    "type" => "xml",
                                    "dir" => format!("{dir}/Fixtures/Bundles/XmlBundle/Resources/config/doctrine"),
                                    "prefix" => "Fixtures\\Bundles\\XmlBundle\\Entity",
                                ],
                            ],
                        ],
                    ],
                    "resolve_target_entities" => php_array![USER_INTERFACE => "stdClass"],
                ],
            ])],
            &mut container,
        )
        .unwrap_or_else(|e| panic!("{}: {}", e.class(), e.message()));

    // Register dummy cache services so we don't have to load the FrameworkExtension
    for id in ["cache.system", "cache.app"] {
        let definition = Definition::new(Some(ARRAY_ADAPTER), PhpArray::new());
        definition.set_public(true);
        container
            .set_definition(id, definition)
            .expect("setDefinition()");
    }

    let compiler_pass_config = container.get_compiler_pass_config();

    compiler_pass_config
        .set_optimization_passes(vec![Pass::new(ResolveChildDefinitionsPass::new())]);
    compiler_pass_config.set_removing_passes(Vec::new());
    // make all Doctrine services public, so we can fetch them in the test
    compiler_pass_config.add_pass(
        Pass::new(TestCaseAllPublicCompilerPass),
        PassType::BeforeOptimization,
        0,
    );
    compiler_pass_config.add_pass(
        Pass::new(RegisterDbalTypePass),
        PassType::BeforeOptimization,
        0,
    );

    if let Some(func) = func {
        func(&mut container);
    }

    container
        .compile(false)
        .unwrap_or_else(|e| panic!("{}: {}", e.class(), e.message()));

    Some(container)
}

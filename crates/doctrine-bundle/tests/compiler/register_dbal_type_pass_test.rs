//! `RegisterDbalTypePassTest`: the tests of DBAL before 4.6 (no type
//! provider), which the recorded DBAL (4.5) runs too, and the order of
//! the bridge's `RegisterDatePointTypePass`. The tests that need the type
//! provider, the ORM's reading of it or a booted kernel are not ported
//! (see the parity table).
//!
//! Upstream: doctrine/doctrine-bundle tests/DependencyInjection/Compiler/RegisterDbalTypePassTest.php

use doctrine_bundle::DoctrineBundle;
use doctrine_bundle::dependency_injection::compiler::RegisterDbalTypePass;
use php_value::{Key, PhpArray, Value, php_array};
use symfony_dependency_injection::argument::ServiceClosureArgument;
use symfony_dependency_injection::class_metadata::ClassMetadata;
use symfony_dependency_injection::compiler::{CompilerPassInterface, Pass, PassType};
use symfony_dependency_injection::kernel::BundleInterface;
use symfony_dependency_injection::{ContainerBuilder, Definition, Reference};
use symfony_doctrine_bridge::dependency_injection::compiler_pass::RegisterDatePointTypePass;

use super::support::{container, kernel_debug_false, register_extension};

const NAMESPACE: &str = "Doctrine\\Bundle\\DoctrineBundle\\Tests\\DependencyInjection\\Compiler\\";

/// `Doctrine\DBAL\Types\Type`.
const TYPE: &str = "Doctrine\\DBAL\\Types\\Type";
/// `ConnectionFactory::class`.
const CONNECTION_FACTORY: &str = "Doctrine\\Bundle\\DoctrineBundle\\ConnectionFactory";

/// `"Doctrine\Bundle\DoctrineBundle\Tests\DependencyInjection\Compiler\\$name"`.
fn fixture(name: &str) -> String {
    format!("{NAMESPACE}{name}")
}

/// The fixture classes the test file declares.
fn fixtures() -> Vec<ClassMetadata> {
    let mut classes: Vec<ClassMetadata> = [
        "RegisterDbalTypePassMoneyType",
        "RegisterDbalTypePassUuidType",
        "RegisterDbalTypePassBarType",
    ]
    .into_iter()
    .map(|name| ClassMetadata::class(&fixture(name)).with_parent(TYPE))
    .collect();
    classes.push(ClassMetadata::class(&fixture(
        "RegisterDbalTypePassNotAType",
    )));
    classes
}

/// `createContainer($func)`, whose compilation may fail.
fn try_create_container(
    func: impl FnOnce(&mut ContainerBuilder),
) -> Result<ContainerBuilder, symfony_dependency_injection::Error> {
    let mut container = container(&kernel_debug_false(), fixtures());

    register_extension(&mut container);

    container
        .load_from_extension(
            "doctrine",
            Some(php_array! {
                "dbal" => php_array! {
                    "connections" => php_array! {
                        "conn1" => php_array! { "url" => "mysql://user:pass@server1.tld:3306/db1" },
                        "conn2" => php_array! { "url" => "mysql://user:pass@server2.tld:3306/db2" },
                    },
                    "types" => php_array![],
                },
            }),
        )
        .unwrap();

    container
        .add_compiler_pass(
            Pass::new(RegisterDbalTypePass),
            PassType::BeforeOptimization,
            0,
        )
        .unwrap();

    func(&mut container);

    container.compile(false)?;

    Ok(container)
}

/// `createContainer($func)`.
fn create_container(func: impl FnOnce(&mut ContainerBuilder)) -> ContainerBuilder {
    try_create_container(func).unwrap()
}

/// `getGlobalTypes($container)`: the types that the connection factory
/// registers in the global type registry, keyed by type name.
fn get_global_types(container: &ContainerBuilder) -> PhpArray {
    let arguments = container
        .get_definition("doctrine.dbal.connection_factory")
        .unwrap()
        .arguments();
    assert_eq!(arguments.len(), 2);

    let locator = arguments.get(&Key::Int(0)).unwrap();
    // The compiler inlines the locator in the factory when nothing else uses it.
    let locator = Reference::from_value(locator).map_or_else(
        || Definition::from_value(locator).expect("a Definition"),
        |reference| container.get_definition(reference.id()).unwrap(),
    );

    locator.argument(0).unwrap().as_array().unwrap().clone()
}

/// `expectException(InvalidArgumentException::class)` and
/// `expectExceptionMessage($message)`.
fn assert_invalid_argument(
    result: Result<ContainerBuilder, symfony_dependency_injection::Error>,
    message: &str,
) {
    let Err(error) = result else {
        panic!("InvalidArgumentException expected");
    };
    assert!(
        error.class().ends_with("InvalidArgumentException"),
        "{}",
        error.class()
    );
    assert!(error.message().contains(message), "{}", error.message());
}

#[test]
fn testOneServiceCannotProvideTwoTypeNamesWithoutTypeProvider() {
    let result = try_create_container(|container| {
        container
            .register("my_type", Some(&fixture("RegisterDbalTypePassMoneyType")))
            .unwrap()
            .add_tag("doctrine.dbal.type", php_array! { "type_name" => "money" })
            .add_tag(
                "doctrine.dbal.type",
                php_array! { "type_name" => "currency" },
            );
    });

    assert_invalid_argument(
        result,
        "The DBAL type service \"my_type\" is registered under both \"money\" and \"currency\".",
    );
}

#[test]
fn testTaggedTypeIsReferencedByTheConnectionFactory() {
    let mut container = container(&php_array![], fixtures());
    container
        .add_compiler_pass(
            Pass::new(RegisterDbalTypePass),
            PassType::BeforeOptimization,
            0,
        )
        .unwrap();

    container
        .set_parameter("doctrine.dbal.connection_factory.types", php_array![])
        .unwrap();
    let factory = Definition::new(
        Some(CONNECTION_FACTORY),
        php_array![Value::Null, Value::Null],
    );
    factory.set_public(true);
    container
        .set_definition("doctrine.dbal.connection_factory", factory)
        .unwrap();

    let definition = container
        .register("bar_type", Some(&fixture("RegisterDbalTypePassBarType")))
        .unwrap();
    definition.add_tag("doctrine.dbal.type", php_array! { "type_name" => "bar" });

    container.compile(false).unwrap();

    assert_eq!(definition.tag("container.excluded"), php_array![]);

    let types = get_global_types(&container);
    assert!(types.contains_key(&Key::from("bar")));

    let ty = types.get(&Key::from("bar")).unwrap();
    let ty = ServiceClosureArgument::from_value(ty).expect("a ServiceClosureArgument");

    let values = ty.values();
    let reference = Reference::from_value(values.values().next().unwrap()).expect("a Reference");
    assert_eq!(reference.id(), "bar_type");
}

#[test]
fn testTypeMustBeASubclassOfTheDbalBaseType() {
    let mut container = container(&php_array![], fixtures());
    container
        .add_compiler_pass(
            Pass::new(RegisterDbalTypePass),
            PassType::BeforeOptimization,
            0,
        )
        .unwrap();

    container
        .set_parameter("doctrine.dbal.connection_factory.types", php_array![])
        .unwrap();

    let not_a_type = fixture("RegisterDbalTypePassNotAType");
    container.register(&not_a_type, None).unwrap().add_tag(
        "doctrine.dbal.type",
        php_array! { "type_name" => "invalid_type" },
    );

    let result = container.compile(false).map(|()| container);

    assert_invalid_argument(
        result,
        &format!(
            "The class \"{not_a_type}\" of the service \"{not_a_type}\" must extend \"{TYPE}\"."
        ),
    );
}

#[test]
fn testBuiltinTypeClassesArePreloaded() {
    let container = create_container(|container| {
        container
            .set_alias("connection_factory", "doctrine.dbal.connection_factory")
            .unwrap()
            .set_public(true);
    });

    let preloaded = container
        .get_definition("connection_factory")
        .unwrap()
        .tag("container.preload");

    assert!(
        preloaded
            .values()
            .filter_map(|tag| tag.as_array()?.get(&Key::from("class")).cloned())
            .any(|class| class == Value::from("Doctrine\\DBAL\\Types\\BigIntType"))
    );
}

/// A pass added by another bundle (`new class () implements
/// CompilerPassInterface`).
struct OtherPass;

impl CompilerPassInterface for OtherPass {
    fn class(&self) -> &'static str {
        "CompilerPassInterface@anonymous"
    }

    fn process(
        &mut self,
        _container: &mut ContainerBuilder,
    ) -> symfony_dependency_injection::Result<()> {
        Ok(())
    }
}

#[test]
fn testTypesAddedByOtherPassesAreCollected() {
    // new ContainerBuilder(), on the installed classes (class_exists())
    let mut container = container(&PhpArray::new(), Vec::new());
    assert!(
        container
            .class_registry()
            .class(RegisterDatePointTypePass::CLASS)
            .is_some(),
        "This test requires the Doctrine bridge."
    );
    DoctrineBundle::new().build(&mut container).unwrap();

    // A pass added by another bundle with the default priority, after the bundle is built.
    let other_pass = Pass::new(OtherPass);
    container
        .add_compiler_pass(other_pass.clone(), PassType::BeforeOptimization, 0)
        .unwrap();

    let mut order = Vec::new();
    for pass in container
        .get_compiler_pass_config()
        .get_before_optimization_passes()
    {
        if pass.ptr_eq(&other_pass) {
            order.push("other pass".to_owned());
        } else if pass.class() == RegisterDatePointTypePass::CLASS
            || pass.class() == RegisterDbalTypePass::CLASS
        {
            order.push(pass.class());
        }
    }

    // The pass of the bridge adds date_point, day_point and time_point to the types of the
    // connection factory, so it must run before the types are collected for the connections.
    // The negative priority of the pass also keeps it after the passes that other bundles add.
    assert_eq!(
        order,
        [
            RegisterDatePointTypePass::CLASS,
            "other pass",
            RegisterDbalTypePass::CLASS
        ]
    );
}

//! What the `DependencyInjection` test cases share: the class registry
//! their containers see, the upstream test directory, and PHPUnit's
//! `assertEquals()` and the `assertDIC*()` helpers of
//! `AbstractDoctrineExtensionTestCase` and `DoctrineExtensionTest`.
//!
//! The classes are the recorded ones (`data/extension.json`), with the
//! Rust constructors of the run-time services (as `DoctrineBundle::build()`
//! adopts them, so that `$container->get()` builds them) and the test
//! fixtures' classes. The fixture files (`Fixtures/config`,
//! `Fixtures/Bundles`) are read from `upstream/`; the tests skip, with a
//! note on stderr, when it is not fetched.
//!
//! Upstream: none

#![expect(
    clippy::disallowed_types,
    reason = "the container's class registry is shared as an Arc"
)]

use std::path::Path;
use std::sync::{Arc, LazyLock};

use php2rs_compatibility_tools::value as php_value;
use php2rs_compatibility_tools::value::vectors::phpunit_equals;
use php2rs_compatibility_tools::value::{Key, PhpArray, PhpString, Thrown, Value};
use php2rs_doctrine_dbal::Exception;
use php2rs_doctrine_dbal::platforms::AbstractPlatform;
use php2rs_doctrine_dbal::schema::TypeObject;
use php2rs_doctrine_dbal::types::Type;
use php2rs_doctrine_doctrinebundle::services;
use php2rs_doctrine_doctrinebundle::services::object::ServiceObject;
use php2rs_doctrine_orm::mapping::ClassMetadataInfo;
use php2rs_doctrine_orm::query::{FilterConstraint, SqlFilter, register_filter_class};
use symfony_dependency_injection::class_metadata::{ClassMetadata, ClassRegistry, MethodMetadata};
use symfony_dependency_injection::service_locator::register_classes;
use symfony_dependency_injection::{Definition, Reference};
use symfony_finder::fs::realpath;

use crate::extension_recorded;

/// The test namespace of the fixtures.
pub const TESTS: &str = "Doctrine\\Bundle\\DoctrineBundle\\Tests\\DependencyInjection";

/// `tests/DependencyInjection` of the upstream checkout, as an absolute
/// path with forward slashes; `None` when it is not fetched.
static DIR: LazyLock<Option<String>> = LazyLock::new(|| {
    let dir = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../upstream/doctrine/doctrine-bundle/tests/DependencyInjection"
    );
    if !Path::new(dir).is_dir() {
        eprintln!("skipped: {dir} is not fetched (run scripts/fetch-upstream.sh)");
        return None;
    }
    let real = realpath(dir.as_bytes()).expect("realpath");
    Some(String::from_utf8(real).expect("UTF-8 path"))
});

/// `__DIR__` of the test cases (`tests/DependencyInjection`), if
/// `upstream/` is fetched.
pub fn dir() -> Option<&'static str> {
    DIR.as_deref()
}

/// A class of the test fixtures.
fn fixture(name: &str) -> String {
    format!("{TESTS}\\{name}")
}

/// The recorded classes, the run-time constructors and the fixtures'
/// classes.
static CLASSES: LazyLock<Arc<ClassRegistry>> = LazyLock::new(|| {
    let mut registry = (**extension_recorded::classes()).clone();
    registry.adopt_implementations(&services::run_time_classes());
    // `$container->get()` of compiled containers with service locators.
    register_classes(&mut registry);
    add_fixtures(&mut registry);
    Arc::new(registry)
});

/// The registry the tests' containers get.
pub fn classes() -> Arc<ClassRegistry> {
    extension_recorded::installed();
    CLASSES.clone()
}

/// `class TestFilter extends SQLFilter`.
struct TestFilter;

impl FilterConstraint for TestFilter {
    fn add_filter_constraint(
        &self,
        _filter: &SqlFilter,
        _target_entity: &ClassMetadataInfo,
        _target_table_alias: &str,
    ) -> Result<String, Thrown> {
        Ok(String::new())
    }
}

/// `class TestType extends Type`: `getName()` is `test`, the SQL
/// declaration is empty.
#[derive(Debug)]
struct TestType;

impl Type for TestType {
    fn class(&self) -> &str {
        TEST_TYPE
    }

    fn get_sql_declaration(
        &self,
        _column: &PhpArray,
        _platform: &dyn AbstractPlatform,
    ) -> Result<PhpString, Exception> {
        Ok(PhpString::default())
    }
}

/// `TestType::class`.
const TEST_TYPE: &str = "Doctrine\\Bundle\\DoctrineBundle\\Tests\\DependencyInjection\\TestType";

/// The fixture classes the extension and the compiler passes reflect.
fn add_fixtures(registry: &mut ClassRegistry) {
    registry.add_class(
        ClassMetadata::class(&fixture("TestType"))
            .with_parent("Doctrine\\DBAL\\Types\\Type")
            .with_constructor(|_| Ok(TypeObject::value(Arc::new(TestType)))),
    );
    for name in [
        "TestStringFunction",
        "TestNumericFunction",
        "TestDatetimeFunction",
    ] {
        registry.add_class(
            ClassMetadata::class(&fixture(name))
                .with_parent("Doctrine\\ORM\\Query\\AST\\Functions\\FunctionNode"),
        );
    }
    registry.add_class(
        ClassMetadata::class(&fixture("TestFilter"))
            .with_parent("Doctrine\\ORM\\Query\\Filter\\SQLFilter"),
    );
    register_filter_class(
        &fixture("TestFilter"),
        Arc::new(|em| SqlFilter::new(em, &fixture("TestFilter"), Box::new(TestFilter))),
    );
    let mut invokable = ClassMetadata::class(&fixture("Fixtures\\InvokableEntityListener"))
        .with_method(MethodMetadata::public("__invoke").with_return_type("void"))
        .with_method(MethodMetadata::public("postPersist").with_return_type("void"));
    invokable.is_final = true;
    registry.add_class(invokable);
    registry.add_class(
        ClassMetadata::class(&fixture("Fixtures\\CustomEntityListenerServiceResolver"))
            .with_interfaces(&[
                "Doctrine\\Bundle\\DoctrineBundle\\Mapping\\EntityListenerServiceResolver",
                "Doctrine\\ORM\\Mapping\\EntityListenerResolver",
            ]),
    );
    registry.add_class(
        ClassMetadata::class(&fixture("DummySchemaAssetsFilter")).with_constructor(|arguments| {
            let table_to_ignore = arguments.get(&Key::from(0)).cloned().unwrap_or_default();
            Ok(ServiceObject::with_methods(
                fixture("DummySchemaAssetsFilter"),
                &[],
                Arc::new(table_to_ignore),
                &[("__invoke", |table_to_ignore: &Value, args| {
                    let asset_name = args.first().cloned().unwrap_or_default();
                    Ok(Value::Bool(
                        asset_name.to_php_string() != table_to_ignore.to_php_string(),
                    ))
                })],
            ))
        }),
    );
    if let Some(dir) = dir() {
        let bundles = format!("{dir}/Fixtures/Bundles");
        for (bundle, file) in [
            ("AttributesBundle", "AttributesBundle/AttributesBundle.php"),
            ("NewXmlBundle", "NewXmlBundle/src/NewXmlBundle.php"),
            ("XmlBundle", "XmlBundle/XmlBundle.php"),
        ] {
            registry.add_class(
                ClassMetadata::class(&format!("Fixtures\\Bundles\\{bundle}\\{bundle}"))
                    .with_parent("Symfony\\Component\\HttpKernel\\Bundle\\Bundle")
                    .with_file(&format!("{bundles}/{file}")),
            );
        }
    }
}

/// `getContainer($bundles)`'s `kernel.bundles` and
/// `kernel.bundles_metadata` (`Fixtures/Bundles/$bundle`, namespace
/// `Fixtures\Bundles\$bundle`).
pub fn bundles(bundles: &[&str]) -> (PhpArray, PhpArray) {
    let dir = dir().expect("upstream/");
    let mut map = PhpArray::new();
    let mut metadata_map = PhpArray::new();
    for bundle in bundles {
        let bundle_dir = format!("{dir}/Fixtures/Bundles/{bundle}");
        let bundle_namespace = format!("Fixtures\\Bundles\\{bundle}");
        map.insert(
            *bundle,
            Value::from(format!("{bundle_namespace}\\{bundle}")),
        );
        metadata_map.insert(
            *bundle,
            Value::from(php_value::php_array![
                "path" => bundle_dir,
                "namespace" => bundle_namespace,
            ]),
        );
    }
    (map, metadata_map)
}

/// `$exception instanceof $class` for the exception classes the tests
/// expect: Symfony's `InvalidArgumentException` and `LogicException`
/// extend PHP's.
pub fn instance_of(exception: &str, class: &str) -> bool {
    exception == class
        || [
            "Symfony\\Component\\DependencyInjection\\Exception\\",
            "Symfony\\Component\\Config\\Definition\\Exception\\",
        ]
        .iter()
        .any(|namespace| exception.strip_prefix(namespace) == Some(class))
}

/// `$this->expectException($class)` and `expectExceptionMessage($message)`
/// (the message contains `$message`).
#[track_caller]
pub fn assert_throws<T>(
    result: symfony_dependency_injection::Result<T>,
    class: &str,
    message: Option<&str>,
) {
    match result {
        Ok(_) => panic!("Failed asserting that exception of type \"{class}\" is thrown."),
        Err(e) => {
            assert!(
                instance_of(&e.class(), class),
                "Failed asserting that exception of type \"{}\" matches expected exception \"{class}\". Message was: \"{}\"",
                e.class(),
                e.message()
            );
            if let Some(message) = message {
                assert!(
                    e.message().contains(message),
                    "Failed asserting that exception message '{}' contains '{message}'.",
                    e.message()
                );
            }
        }
    }
}

/// `$array[$key]` (`null` when it is not set).
pub fn at(array: &PhpArray, key: impl Into<Key>) -> Value {
    array.get(&key.into()).cloned().unwrap_or(Value::Null)
}

/// A value as an array.
pub fn arr(value: &Value) -> PhpArray {
    value
        .as_array()
        .cloned()
        .unwrap_or_else(|| panic!("an array, not {value:?}"))
}

/// `new Reference($id)`.
pub fn reference(id: &str) -> Value {
    Value::from(Reference::new(id))
}

/// PHPUnit's `assertEquals($expected, $actual)`, with references and
/// definitions compared by what they hold.
pub fn equals(expected: &Value, actual: &Value) -> bool {
    match (
        Reference::from_value(expected),
        Reference::from_value(actual),
    ) {
        (Some(e), Some(a)) => return e == a,
        // A string and an object with __toString() compare as strings.
        (Some(r), None) if matches!(actual, Value::String(_)) => {
            return phpunit_equals(&Value::from(r.id()), actual);
        }
        (None, Some(r)) if matches!(expected, Value::String(_)) => {
            return phpunit_equals(expected, &Value::from(r.id()));
        }
        _ => {}
    }
    if let (Some(e), Some(a)) = (
        Definition::from_value(expected),
        Definition::from_value(actual),
    ) {
        return e.class() == a.class()
            && e.is_public() == a.is_public()
            && e.is_abstract() == a.is_abstract()
            && equals(&Value::from(e.arguments()), &Value::from(a.arguments()))
            && equals(
                &Value::from(e.method_calls()),
                &Value::from(a.method_calls()),
            )
            && equals(&Value::from(e.tags()), &Value::from(a.tags()));
    }
    match (expected, actual) {
        (Value::Array(e), Value::Array(a)) => {
            e.len() == a.len()
                && e.iter()
                    .all(|(k, v)| a.get(k).is_some_and(|w| equals(v, w)))
        }
        _ => phpunit_equals(expected, actual),
    }
}

/// `assertEquals($expected, $actual, $message)`.
#[track_caller]
pub fn assert_equals(expected: impl Into<Value>, actual: impl Into<Value>, message: &str) {
    let (expected, actual) = (expected.into(), actual.into());
    assert!(
        equals(&expected, &actual),
        "{message}\nexpected: {expected:?}\nactual:   {actual:?}"
    );
}

/// `assertSame($expected, $actual, $message)`.
#[track_caller]
pub fn assert_same(expected: impl Into<Value>, actual: impl Into<Value>, message: &str) {
    let (expected, actual) = (expected.into(), actual.into());
    assert!(
        expected.identical(&actual),
        "{message}\nexpected: {expected:?}\nactual:   {actual:?}"
    );
}

/// `assertDICDefinitionClass($definition, $expectedClass)`.
#[track_caller]
pub fn assert_dic_definition_class(definition: &Definition, expected_class: &str) {
    assert_equals(
        expected_class,
        definition.class().map_or(Value::Null, Value::from),
        "Expected Class of the DIC Container Service Definition is wrong.",
    );
}

/// `assertDICConstructorArguments($definition, $args)`.
#[track_caller]
pub fn assert_dic_constructor_arguments(definition: &Definition, args: PhpArray) {
    assert_equals(
        args,
        definition.arguments(),
        &format!(
            "Expected and actual DIC Service constructor arguments of definition '{}' don't match.",
            definition.class().unwrap_or_default()
        ),
    );
}

/// The method calls of a definition, as `[$method, $arguments]` pairs.
pub fn method_calls(definition: &Definition) -> Vec<PhpArray> {
    definition.method_calls().values().map(arr).collect()
}

/// `assertDICDefinitionMethodCallAt($pos, $definition, $methodName,
/// $params)`; `fail_when_missing` is `AbstractDoctrineExtensionTestCase`'s
/// (`DoctrineExtensionTest`'s returns when there is no call at `$pos`).
#[track_caller]
pub fn assert_dic_definition_method_call_at(
    pos: usize,
    definition: &Definition,
    method_name: &str,
    params: Option<PhpArray>,
    fail_when_missing: bool,
) {
    let calls = method_calls(definition);
    let Some(call) = calls.get(pos) else {
        assert!(
            !fail_when_missing,
            "Method call at position {pos} not found!"
        );
        return;
    };

    assert_equals(
        method_name,
        at(call, 0),
        &format!("Method '{method_name}' is expected to be called at position {pos}."),
    );

    let Some(params) = params else {
        return;
    };

    assert_equals(
        params,
        at(call, 1),
        &format!(
            "Expected parameters to methods '{method_name}' do not match the actual parameters."
        ),
    );
}

/// `assertDICDefinitionMethodCallOnce($definition, $methodName, $params)`.
#[track_caller]
#[expect(
    clippy::needless_pass_by_value,
    reason = "the expected parameters, as upstream's assertion takes them"
)]
pub fn assert_dic_definition_method_call_once(
    definition: &Definition,
    method_name: &str,
    params: Option<PhpArray>,
) {
    let mut called = false;
    for call in method_calls(definition) {
        if !at(&call, 0).identical(&Value::from(method_name)) {
            continue;
        }

        assert!(
            !called,
            "Method '{method_name}' is expected to be called only once, a second call was registered though."
        );
        called = true;
        if let Some(params) = &params {
            assert_equals(
                params.clone(),
                at(&call, 1),
                &format!(
                    "Expected parameters to methods '{method_name}' do not match the actual parameters."
                ),
            );
        }
    }

    assert!(
        called,
        "Method '{method_name}' is expected to be called once, definition does not contain a call though."
    );
}

/// `assertDICDefinitionMethodCallCount($definition, $methodName, $params,
/// $nbCalls)`.
#[track_caller]
pub fn assert_dic_definition_method_call_count(
    definition: &Definition,
    method_name: &str,
    params: &[PhpArray],
    nb_calls: usize,
) {
    let mut called = 0;
    for call in method_calls(definition) {
        if !at(&call, 0).identical(&Value::from(method_name)) {
            continue;
        }

        if called > nb_calls {
            break;
        }

        if let Some(params) = params.get(called) {
            assert_equals(
                params.clone(),
                at(&call, 1),
                &format!(
                    "Expected parameters to methods '{method_name}' do not match the actual parameters."
                ),
            );
        }

        called += 1;
    }

    assert_eq!(
        nb_calls, called,
        "The method \"{method_name}\" should be called {nb_calls} times"
    );
}

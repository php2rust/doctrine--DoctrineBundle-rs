//! `RegisterDbalTypePassTest`: the types of the connections and of the
//! global type registry.
//!
//! Upstream skips a test for the versions of DBAL and of the ORM that are
//! installed. The pass reads them from the class registry, so here a test
//! chooses its [`Install`], and each one runs.
//!
//! Upstream: doctrine/doctrine-bundle tests/DependencyInjection/Compiler/RegisterDbalTypePassTest.php

#![expect(
    clippy::disallowed_types,
    reason = "the kernel and the types are shared (Arc)"
)]

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use php2rs_compatibility_tools::value::vectors::phpunit_equals;
use php2rs_compatibility_tools::value::{Key, PhpArray, PhpString, Thrown, Value, php_array};
use php2rs_doctrine_dbal::platforms::AbstractPlatform;
use php2rs_doctrine_dbal::schema::TypeObject;
use php2rs_doctrine_dbal::types::{Type, TypeArgument, TypeProvider};
use php2rs_doctrine_dbal::{Configuration, Connection, Exception, deprecations};
use php2rs_doctrine_deprecations::Deprecation;
use php2rs_doctrine_doctrinebundle::DoctrineBundle;
use php2rs_doctrine_doctrinebundle::attribute::AsDbalType;
use php2rs_doctrine_doctrinebundle::dbal::TypeProviderGlobalFallback;
use php2rs_doctrine_doctrinebundle::dependency_injection::compiler::RegisterDbalTypePass;
use php2rs_doctrine_doctrinebundle::services::ServiceObject;
use php2rs_doctrine_orm::entity_manager_interface::{EntityManagerInterface, entity_manager_of};
use php2rs_doctrine_orm::object::{EntityObject, construct};
use php2rs_doctrine_orm::run_now::run_now;
use php2rs_doctrine_orm::tools::SchemaTool;
use serde_json::Value as Json;
use symfony_clock::DatePoint;
use symfony_clock::php::DateTimeZone;
use symfony_dependency_injection::argument::ServiceClosureArgument;
use symfony_dependency_injection::class_metadata::{ClassMetadata, ClassRegistry};
use symfony_dependency_injection::compiler::{CompilerPassInterface, Pass, PassType};
use symfony_dependency_injection::container_interface::InvalidBehavior;
use symfony_dependency_injection::kernel::{BundleInterface, KernelInterface as _};
use symfony_dependency_injection::loader::{self, SharedContainer, lock};
use symfony_dependency_injection::service_object::initialize_lazy_object;
use symfony_dependency_injection::{ContainerBuilder, Definition, Reference};
use symfony_doctrine_bridge::dependency_injection::compiler_pass::RegisterDatePointTypePass;
use symfony_doctrine_bridge::form::values::ObjectManagerObject;
use symfony_doctrine_bridge::types::date_point_type::{
    DATE_POINT_TYPE_CLASS, DAY_POINT_TYPE_CLASS, TIME_POINT_TYPE_CLASS,
};
use symfony_http_kernel::kernel::AppKernel;

use super::support::{
    container, install, kernel_debug_false, method_calls, register_extension, with_attribute,
};
use crate::orm_fixtures;
use crate::test_case_all_public_compiler_pass::TestCaseAllPublicCompilerPass;
use crate::test_kernel::{FUNCTIONAL, TestKernel, get};

const NAMESPACE: &str = "Doctrine\\Bundle\\DoctrineBundle\\Tests\\DependencyInjection\\Compiler\\";

/// `Doctrine\DBAL\Types\Type`.
const TYPE: &str = "Doctrine\\DBAL\\Types\\Type";
/// `ConnectionFactory::class`.
/// Doctrine ORM 3.8 and later has it.
const TYPE_PROVIDER_LOCATOR: &str = "Doctrine\\ORM\\Internal\\TypeProviderLocator";
const CONNECTION_FACTORY: &str = "Doctrine\\Bundle\\DoctrineBundle\\ConnectionFactory";

/// `"Doctrine\Bundle\DoctrineBundle\Tests\DependencyInjection\Compiler\\$name"`.
fn fixture(name: &str) -> String {
    format!("{NAMESPACE}{name}")
}

/// What Composer installed, as `requiresTypeProvider()` and the like ask.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Install {
    /// DBAL before 4.6: `Configuration` has no `setTypeProvider()`.
    DbalBefore46,
    /// DBAL 4.6 and an ORM before 3.8, which has no `TypeProviderLocator` and
    /// reads the global type registry.
    OrmBefore38,
    /// DBAL 4.6 without the ORM.
    WithoutOrm,
    /// The recorded install: DBAL 4.6 and an ORM that has
    /// `TypeProviderLocator`.
    Orm38,
}

impl Install {
    /// The classes of this install, with the fixture classes.
    fn classes(self) -> Arc<ClassRegistry> {
        install(
            |class| {
                if self == Self::DbalBefore46 && class["name"] == "Doctrine\\DBAL\\Configuration" {
                    class["methods"]
                        .as_array_mut()
                        .expect("methods")
                        .retain(|method| method["name"] != "setTypeProvider");
                }
                let name = class["name"].as_str().unwrap_or_default();
                match self {
                    Self::WithoutOrm => !name.starts_with("Doctrine\\ORM\\"),
                    Self::OrmBefore38 => name != TYPE_PROVIDER_LOCATOR,
                    Self::DbalBefore46 | Self::Orm38 => true,
                }
            },
            fixtures(),
        )
    }
}

/// `new $class()` of a fixture type.
fn fixture_type(name: &str, sql_declaration: &'static str) -> ClassMetadata {
    let class = fixture(name);
    ClassMetadata::class(&class)
        .with_parent(TYPE)
        .with_constructor(move |_| {
            Ok(TypeObject::value(Arc::new(FixtureType {
                class: class.clone(),
                sql_declaration,
                dependency: None,
            })))
        })
}

/// `#[AsDbalType(name: $name, connection: $connection)]`.
fn as_dbal_type(class: ClassMetadata, arguments: PhpArray) -> ClassMetadata {
    with_attribute(class, AsDbalType::CLASS, arguments)
}

/// The fixture classes the test file declares.
fn fixtures() -> Vec<ClassMetadata> {
    let with_required_arg = fixture("RegisterDbalTypePassTypeWithRequiredArg");
    vec![
        fixture_type("RegisterDbalTypePassMoneyType", "NUMERIC(10,2)"),
        fixture_type("RegisterDbalTypePassUuidType", "CHAR(36)"),
        fixture_type("RegisterDbalTypePassBarType", "bar"),
        as_dbal_type(
            fixture_type("RegisterDbalTypePassMoneyTypeForConn1", "NUMERIC(10,2)"),
            php_array! { "name" => "money", "connection" => "conn1" },
        ),
        as_dbal_type(
            as_dbal_type(
                fixture_type("RegisterDbalTypePassMultiConnectionType", "VARCHAR(255)"),
                php_array! { "name" => "multi", "connection" => "conn1" },
            ),
            php_array! { "name" => "multi_alias", "connection" => "conn2" },
        ),
        as_dbal_type(
            fixture_type("RegisterDbalTypePassAnonymousType", "VARCHAR(255)"),
            php_array![],
        ),
        ClassMetadata::class(&with_required_arg)
            .with_parent(TYPE)
            .with_constructor(move |arguments| {
                Ok(TypeObject::value(Arc::new(FixtureType {
                    class: with_required_arg.clone(),
                    sql_declaration: "VARCHAR(255)",
                    dependency: arguments.values().next().cloned(),
                })))
            }),
        ClassMetadata::class(&fixture("RegisterDbalTypePassNotAType")),
    ]
}

/// `createContainer($func, $configTypes)` on an install, whose compilation
/// may fail.
fn try_create_container(
    install: Install,
    config_types: PhpArray,
    func: impl FnOnce(&mut ContainerBuilder),
) -> Result<SharedContainer, symfony_dependency_injection::Error> {
    let mut container = container(&kernel_debug_false(), Vec::new());
    container.set_class_registry(install.classes());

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
                    "types" => config_types,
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

    // The service locators resolve through the builder later.
    let shared = loader::shared(container);
    lock(&shared).set_shared(Arc::downgrade(&shared));
    Ok(shared)
}

/// `createContainer($func)`.
fn create_container(install: Install, func: impl FnOnce(&mut ContainerBuilder)) -> SharedContainer {
    try_create_container(install, php_array![], func).unwrap()
}

/// `$container->setAlias($alias, $id)->setPublic(true)`.
fn public_alias(container: &mut ContainerBuilder, alias: &str, id: &str) {
    container.set_alias(alias, id).unwrap().set_public(true);
}

/// The aliases `provider_$connection` and `conf_$connection` of the tests.
fn connection_aliases(container: &mut ContainerBuilder, connections: &[&str]) {
    for name in connections {
        public_alias(
            container,
            &format!("conf_{name}"),
            &format!("doctrine.dbal.{name}_connection.configuration"),
        );
        public_alias(
            container,
            &format!("provider_{name}"),
            &format!("doctrine.dbal.{name}_connection.type_provider"),
        );
    }
}

/// `$container->register($id, $class)->addTag('doctrine.dbal.type', $tag)`.
fn register_tagged(container: &mut ContainerBuilder, id: &str, class: &str, tag: PhpArray) {
    container
        .register(id, Some(class))
        .unwrap()
        .add_tag("doctrine.dbal.type", tag);
}

/// `$container->register('my_type', RegisterDbalTypePassMoneyType::class)`
/// `->addTag('doctrine.dbal.type', ['type_name' => 'money'])`.
fn register_money(container: &mut ContainerBuilder) {
    register_tagged(
        container,
        "my_type",
        &fixture("RegisterDbalTypePassMoneyType"),
        php_array! { "type_name" => "money" },
    );
}

/// `getTypeProvider($container, $connName)`.
fn get_type_provider(container: &SharedContainer, connection: &str) -> Arc<dyn TypeProvider> {
    let provider = lock(container)
        .get(
            &format!("provider_{connection}"),
            InvalidBehavior::Exception,
        )
        .unwrap()
        .unwrap();
    assert_eq!(
        TypeProviderGlobalFallback::CLASS,
        provider.as_object().unwrap().class()
    );
    ServiceObject::<dyn TypeProvider>::of(&provider).unwrap()
}

/// `assertTypeRegistered($container, $connName, $typeName, $typeClass)`.
fn assert_type_registered(
    container: &SharedContainer,
    connection: &str,
    type_name: &str,
    type_class: &str,
) {
    let provider = get_type_provider(container, connection);

    assert!(
        provider.has(type_name),
        "Type \"{type_name}\" not found in the type provider of connection \"{connection}\"."
    );
    assert_eq!(type_class, provider.get(type_name).unwrap().class());
}

/// `assertTypeNotRegistered($container, $connName, $typeName)`.
fn assert_type_not_registered(container: &SharedContainer, connection: &str, type_name: &str) {
    if !lock(container).has_definition(&format!(
        "doctrine.dbal.{connection}_connection.type_provider"
    )) {
        return;
    }

    assert!(
        !get_type_provider(container, connection).has(type_name),
        "Type \"{type_name}\" should not be registered in the type provider of connection \"{connection}\"."
    );
}

/// `(new DbalConfiguration())->getTypeProvider()`: the global type registry.
fn global_provider() -> Arc<dyn TypeProvider> {
    let provider = Configuration::new().get_type_provider();
    assert!(provider.as_type_registry().is_some());
    provider
}

/// The override of `bigint` in the global registry, until it is dropped
/// (upstream's `finally`). The tests of a process run at the same time, so
/// one at a time overrides it.
struct OverriddenBigInt {
    original: Arc<dyn Type>,
    _one_at_a_time: MutexGuard<'static, ()>,
}

impl OverriddenBigInt {
    fn new() -> Self {
        static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
        #[expect(
            clippy::disallowed_methods,
            reason = "a failed test restores the type when it drops its guard"
        )]
        let one_at_a_time = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
        let original = global_provider().get("bigint").unwrap();
        Self::register(Arc::new(FixtureType {
            class: fixture("RegisterDbalTypePassOverriddenBigIntType"),
            sql_declaration: "BIGINT",
            dependency: None,
        }));
        Self {
            original,
            _one_at_a_time: one_at_a_time,
        }
    }

    fn register(bigint: Arc<dyn Type>) {
        global_provider()
            .as_type_registry()
            .unwrap()
            .override_type("bigint", TypeArgument::Instance(bigint))
            .unwrap();
    }
}

impl Drop for OverriddenBigInt {
    fn drop(&mut self) {
        Self::register(Arc::clone(&self.original));
    }
}

/// `iterator_to_array($provider)[$name]`'s class.
fn iterated_class(provider: &dyn TypeProvider, name: &str) -> String {
    provider
        .types()
        .map(Result::unwrap)
        .filter(|(type_name, _)| type_name == name)
        .map(|(_, dbal_type)| dbal_type.class().to_owned())
        .last()
        .unwrap()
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
fn assert_invalid_argument<T>(
    result: Result<T, symfony_dependency_injection::Error>,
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
    let result = try_create_container(Install::DbalBefore46, php_array![], |container| {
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
    let mut container = container(&php_array![], Vec::new());
    container.set_class_registry(Install::DbalBefore46.classes());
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
    let mut container = container(&php_array![], Vec::new());
    container.set_class_registry(Install::DbalBefore46.classes());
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
    let container = create_container(Install::OrmBefore38, |container| {
        container
            .set_alias("connection_factory", "doctrine.dbal.connection_factory")
            .unwrap()
            .set_public(true);
    });

    let preloaded = lock(&container)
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

/// `MoneyEntity::class` (tests/DependencyInjection/Fixtures/MoneyEntity.php).
const MONEY_ENTITY: &str =
    "Doctrine\\Bundle\\DoctrineBundle\\Tests\\DependencyInjection\\Fixtures\\MoneyEntity";
/// `MoneyTypeFixture::class` (tests/DependencyInjection/Fixtures/MoneyType.php).
const MONEY_TYPE_FIXTURE: &str =
    "Doctrine\\Bundle\\DoctrineBundle\\Tests\\DependencyInjection\\Fixtures\\MoneyType";

/// A fixture type: its class and its SQL declaration.
#[derive(Debug)]
struct FixtureType {
    class: String,
    sql_declaration: &'static str,
    /// `RegisterDbalTypePassTypeWithRequiredArg::$dependency`.
    #[expect(dead_code, reason = "a test reads it through Debug")]
    dependency: Option<Value>,
}

impl Type for FixtureType {
    fn class(&self) -> &str {
        &self.class
    }

    fn get_sql_declaration(
        &self,
        _column: &PhpArray,
        _platform: &dyn AbstractPlatform,
    ) -> Result<PhpString, Exception> {
        Ok(PhpString::from(self.sql_declaration))
    }
}

/// `new RegisterDbalTypePassTestKernel()`, booted.
fn boot_test_kernel() -> Arc<AppKernel<TestKernel>> {
    boot_test_kernel_on(&FUNCTIONAL)
}

/// The kernel on the install `data`.
fn boot_test_kernel_on(data: &Json) -> Arc<AppKernel<TestKernel>> {
    TestKernel::own_kernel(
        data,
        |registry| {
            for (class, sql_declaration) in [
                (MONEY_TYPE_FIXTURE.to_owned(), "NUMERIC(10,2)"),
                (fixture("RegisterDbalTypePassUuidType"), "CHAR(36)"),
            ] {
                registry.add_implementation(ClassMetadata::class(&class).with_constructor(
                    move |_| {
                        Ok(TypeObject::value(Arc::new(FixtureType {
                            class: class.clone(),
                            sql_declaration,
                            dependency: None,
                        })))
                    },
                ));
            }
            // symfony/clock is installed.
            registry.add_class(ClassMetadata::class("Symfony\\Component\\Clock\\DatePoint"));
            for (class, parent) in [
                (DATE_POINT_TYPE_CLASS, "DateTimeImmutableType"),
                (DAY_POINT_TYPE_CLASS, "DateImmutableType"),
                (TIME_POINT_TYPE_CLASS, "TimeImmutableType"),
            ] {
                registry.add_class(
                    ClassMetadata::class(class)
                        .with_parent(&format!("Doctrine\\DBAL\\Types\\{parent}")),
                );
            }
        },
        |container| {
            container.load_from_extension(
                "framework",
                Some(php_array![
                    "secret" => "F00",
                    "http_method_override" => false,
                    "php_errors" => php_array!["log" => true],
                    "handle_all_throwables" => true,
                ]),
            )?;
            container.load_from_extension(
                "doctrine",
                Some(php_array![
                    "dbal" => php_array![
                        "driver" => "pdo_sqlite",
                        "types" => php_array![
                            "kernel_type" => php_array!["class" => fixture("RegisterDbalTypePassUuidType")],
                        ],
                    ],
                    "orm" => php_array![
                        "mappings" => php_array![
                            "Fixtures" => php_array![
                                "type" => "attribute",
                                "dir" => orm_fixtures::path("tests/DependencyInjection/Fixtures"),
                                "prefix" => "Doctrine\\Bundle\\DoctrineBundle\\Tests\\DependencyInjection\\Fixtures",
                                "is_bundle" => false,
                            ],
                        ],
                    ],
                ]),
            )?;
            container
                .register(MONEY_TYPE_FIXTURE, Some(MONEY_TYPE_FIXTURE))?
                .set_autoconfigured(true);
            container.register("logger", Some("Psr\\Log\\NullLogger"))?;
            container.get_compiler_pass_config().add_pass(
                Pass::new(TestCaseAllPublicCompilerPass),
                PassType::BeforeOptimization,
                0,
            );
            Ok(())
        },
    )
    .boot()
}

/// `$kernel->getContainer()->get('doctrine.orm.default_entity_manager')`.
fn entity_manager(kernel: &AppKernel<TestKernel>) -> Arc<dyn EntityManagerInterface> {
    let service = get(
        &kernel.get_container().unwrap(),
        "doctrine.orm.default_entity_manager",
    );
    let service = initialize_lazy_object(&service).unwrap();
    entity_manager_of(ObjectManagerObject::manager_of(&service).unwrap()).unwrap()
}

#[test]
fn testCustomTypeIsAvailableForOrmEntityMapping() {
    let kernel = boot_test_kernel();

    let em = entity_manager(&kernel);
    let metadata = em.get_class_metadata(MONEY_ENTITY).unwrap();
    assert_eq!(
        "money",
        metadata.read().get_field_mapping("amount").unwrap().r#type
    );

    let type_registry = em.get_connection().get_configuration().get_type_provider();
    assert_eq!(
        MONEY_TYPE_FIXTURE,
        type_registry.get("money").unwrap().class()
    );
    kernel.shutdown().unwrap();
}

#[test]
fn testCustomTypeIsUsableForOrmPersistence() {
    let kernel = boot_test_kernel();
    let em = entity_manager(&kernel);

    run_now(SchemaTool::new(&em).create_schema(&[em.get_class_metadata(MONEY_ENTITY).unwrap()]))
        .unwrap();

    let entity = construct(MONEY_ENTITY, &[]).unwrap();
    entity
        .downcast_ref::<EntityObject>()
        .unwrap()
        .assign("amount", Value::from("12.34"))
        .unwrap();
    em.persist(&entity).unwrap();
    run_now(em.flush()).unwrap();
    em.clear().unwrap();

    // The ORM resolves the type of the column through the provider of the connection,
    // when it writes the entity and when it reads it back.
    let found = run_now(em.find(MONEY_ENTITY, Value::Int(1)))
        .unwrap()
        .unwrap();
    assert_eq!(MONEY_ENTITY, found.class());
    // assertEquals(): SQLite gives the NUMERIC column as a float.
    let amount = found.properties().get(&"amount".into()).cloned().unwrap();
    assert!(phpunit_equals(&Value::from("12.34"), &amount), "{amount:?}");
    kernel.shutdown().unwrap();
}

#[test]
fn testNoTaggedTypesSkipsTypeProviderSetup() {
    for install in [Install::OrmBefore38, Install::WithoutOrm, Install::Orm38] {
        let container = create_container(install, |container| {
            public_alias(
                container,
                "conf_conn1",
                "doctrine.dbal.conn1_connection.configuration",
            );
        });

        let calls = method_calls(&lock(&container).get_definition("conf_conn1").unwrap());
        for (method, _) in calls {
            assert_ne!("setTypeProvider", method);
        }
    }
}

#[test]
fn testGlobalTypeIsRegisteredOnAllConnections() {
    let container = create_container(Install::WithoutOrm, |container| {
        register_money(container);
        connection_aliases(container, &["conn1", "conn2"]);
    });

    let money = fixture("RegisterDbalTypePassMoneyType");
    assert_type_registered(&container, "conn1", "money", &money);
    assert_type_registered(&container, "conn2", "money", &money);
}

#[test]
fn testTypeServiceReceivesInjectedDependencies() {
    let container = create_container(Install::WithoutOrm, |container| {
        container
            .register(
                "my_type",
                Some(&fixture("RegisterDbalTypePassTypeWithRequiredArg")),
            )
            .unwrap()
            .add_argument("injected value")
            .add_tag(
                "doctrine.dbal.type",
                php_array! { "type_name" => "with_dependency" },
            );
        connection_aliases(container, &["conn1"]);
    });

    let dbal_type = get_type_provider(&container, "conn1")
        .get("with_dependency")
        .unwrap();

    // assertInstanceOf(), and `$type->dependency`, which the type's Debug shows.
    let expected = FixtureType {
        class: fixture("RegisterDbalTypePassTypeWithRequiredArg"),
        sql_declaration: "VARCHAR(255)",
        dependency: Some(Value::from("injected value")),
    };
    assert_eq!(expected.class, dbal_type.class());
    assert_eq!(format!("{expected:?}"), format!("{dbal_type:?}"));
}

#[test]
fn testTypeRestrictedToOneConnection() {
    let container = create_container(Install::WithoutOrm, |container| {
        register_tagged(
            container,
            "my_type",
            &fixture("RegisterDbalTypePassMoneyType"),
            php_array! { "type_name" => "money", "connection" => "conn1" },
        );
        connection_aliases(container, &["conn1", "conn2"]);
    });

    let money = fixture("RegisterDbalTypePassMoneyType");
    assert_type_registered(&container, "conn1", "money", &money);
    assert_type_not_registered(&container, "conn2", "money");
}

#[test]
fn testAutoconfiguredTypeRestrictedToConnectionViaAttribute() {
    let container = create_container(Install::WithoutOrm, |container| {
        container
            .register(
                "my_type",
                Some(&fixture("RegisterDbalTypePassMoneyTypeForConn1")),
            )
            .unwrap()
            .set_autoconfigured(true);
        connection_aliases(container, &["conn1", "conn2"]);
    });

    let money = fixture("RegisterDbalTypePassMoneyTypeForConn1");
    assert_type_registered(&container, "conn1", "money", &money);
    assert_type_not_registered(&container, "conn2", "money");
}

#[test]
fn testTypeRegisteredOnMultipleConnectionsViaRepeatedAttribute() {
    let container = create_container(Install::WithoutOrm, |container| {
        container
            .register(
                "my_type",
                Some(&fixture("RegisterDbalTypePassMultiConnectionType")),
            )
            .unwrap()
            .set_autoconfigured(true);
        connection_aliases(container, &["conn1", "conn2"]);
    });

    let multi = fixture("RegisterDbalTypePassMultiConnectionType");
    assert_type_registered(&container, "conn1", "multi", &multi);
    assert_type_not_registered(&container, "conn1", "multi_alias");
    assert_type_not_registered(&container, "conn2", "multi");
    assert_type_registered(&container, "conn2", "multi_alias", &multi);
}

#[test]
fn testTypeWithNoNameDefaultsToServiceId() {
    let anonymous = fixture("RegisterDbalTypePassAnonymousType");
    let container = create_container(Install::WithoutOrm, |container| {
        container
            .register(&anonymous, Some(&anonymous))
            .unwrap()
            .set_autoconfigured(true);
        connection_aliases(container, &["conn1", "conn2"]);
    });

    assert_type_registered(&container, "conn1", &anonymous, &anonymous);
    assert_type_registered(&container, "conn2", &anonymous, &anonymous);
}

#[test]
fn testTaggedTypeWithNoTypeAttributeDefaultsToServiceId() {
    let container = create_container(Install::WithoutOrm, |container| {
        register_tagged(
            container,
            "my_type",
            &fixture("RegisterDbalTypePassMoneyType"),
            php_array![],
        );
        connection_aliases(container, &["conn1"]);
    });

    let money = fixture("RegisterDbalTypePassMoneyType");
    assert_type_registered(&container, "conn1", "my_type", &money);
}

/// `['uuid' => ['class' => $class]]`.
fn uuid_config(class: &str) -> PhpArray {
    php_array! { "uuid" => php_array! { "class" => class } }
}

#[test]
fn testConfigTypesAreIncludedInRegistry() {
    let uuid = fixture("RegisterDbalTypePassUuidType");
    let container = try_create_container(Install::WithoutOrm, uuid_config(&uuid), |container| {
        register_money(container);
        connection_aliases(container, &["conn1"]);
    })
    .unwrap();

    let money = fixture("RegisterDbalTypePassMoneyType");
    assert_type_registered(&container, "conn1", "money", &money);
    assert_type_registered(&container, "conn1", "uuid", &uuid);
}

#[test]
fn testTypeProviderIsSetOnConfiguration() {
    let container = create_container(Install::WithoutOrm, |container| {
        register_money(container);
        connection_aliases(container, &["conn1"]);
    });

    let calls: Vec<PhpArray> =
        method_calls(&lock(&container).get_definition("conf_conn1").unwrap())
            .into_iter()
            .filter(|(method, _)| method == "setTypeProvider")
            .map(|(_, arguments)| arguments)
            .collect();

    assert_eq!(1, calls.len());
    let provider = calls[0].get(&Key::Int(0)).unwrap();
    let provider = Reference::from_value(provider).map_or_else(
        || Definition::from_value(provider).expect("a Definition"),
        |reference| lock(&container).get_definition(reference.id()).unwrap(),
    );

    assert_eq!(
        Some(TypeProviderGlobalFallback::CLASS),
        provider.class().as_deref()
    );
}

#[test]
fn testGloballyRegisteredTypesStayAvailable() {
    // A default Configuration returns the global type registry, which is the registry that the
    // connection provider falls back to.
    let bar = fixture("RegisterDbalTypePassBarType");
    global_provider()
        .as_type_registry()
        .unwrap()
        .register(
            "global_fallback_type",
            TypeArgument::Instance(Arc::new(FixtureType {
                class: bar.clone(),
                sql_declaration: "bar",
                dependency: None,
            })),
        )
        .unwrap();

    let container = create_container(Install::WithoutOrm, |container| {
        register_money(container);
        connection_aliases(container, &["conn1"]);
    });

    let provider = get_type_provider(&container, "conn1");

    // Types registered with Type::addType() by other code are still resolved.
    assert!(provider.has("global_fallback_type"));
    assert_eq!(bar, provider.get("global_fallback_type").unwrap().class());

    // Built-in types are provided too.
    assert!(provider.has("integer"));

    // The types of the connection take precedence.
    assert_eq!(
        fixture("RegisterDbalTypePassMoneyType"),
        provider.get("money").unwrap().class()
    );
}

#[test]
fn testGlobalOverridesOfBuiltinTypesStayAvailable() {
    // Overrides a built-in type in the global registry, like Type::overrideType() does.
    let _overridden = OverriddenBigInt::new();

    let container = create_container(Install::WithoutOrm, |container| {
        register_money(container);
        connection_aliases(container, &["conn1"]);
    });

    let provider = get_type_provider(&container, "conn1");

    // The registry of the connection knows the built-in types: it must not hide the
    // override of the global registry.
    let overridden = fixture("RegisterDbalTypePassOverriddenBigIntType");
    assert!(provider.has("bigint"));
    assert_eq!(overridden, provider.get("bigint").unwrap().class());
    assert_eq!(overridden, iterated_class(&*provider, "bigint"));
}

#[test]
fn testConnectionTypeTakesPrecedenceOverGlobalOverrideOfBuiltinType() {
    let _overridden = OverriddenBigInt::new();

    let uuid = fixture("RegisterDbalTypePassUuidType");
    let container = try_create_container(
        Install::WithoutOrm,
        php_array! { "bigint" => php_array! { "class" => uuid.as_str() } },
        |container| connection_aliases(container, &["conn1"]),
    )
    .unwrap();

    let provider = get_type_provider(&container, "conn1");

    // A type declared for the connection still wins over the global registry.
    assert_eq!(uuid, provider.get("bigint").unwrap().class());
    assert_eq!(uuid, iterated_class(&*provider, "bigint"));
}

#[test]
fn testTaggedServiceClassCanBeAParameter() {
    let money = fixture("RegisterDbalTypePassMoneyType");
    let container = create_container(Install::WithoutOrm, |container| {
        container
            .set_parameter("app.type_class", money.as_str())
            .unwrap();
        register_tagged(
            container,
            "my_type",
            "%app.type_class%",
            php_array! { "type_name" => "money" },
        );
        connection_aliases(container, &["conn1"]);
    });

    assert_type_registered(&container, "conn1", "money", &money);
}

#[test]
fn testConfigTypeClassCanBeAParameter() {
    let uuid = fixture("RegisterDbalTypePassUuidType");
    let container = try_create_container(
        Install::WithoutOrm,
        uuid_config("%app.type_class%"),
        |container| {
            container
                .set_parameter("app.type_class", uuid.as_str())
                .unwrap();
            connection_aliases(container, &["conn1"]);
        },
    )
    .unwrap();

    assert_type_registered(&container, "conn1", "uuid", &uuid);
}

#[test]
fn testTaggedServiceMustExtendType() {
    let not_a_type = fixture("RegisterDbalTypePassNotAType");
    for install in [Install::WithoutOrm, Install::Orm38, Install::OrmBefore38] {
        let result = try_create_container(install, php_array![], |container| {
            register_tagged(
                container,
                "my_type",
                &not_a_type,
                php_array! { "type_name" => "not_a_type" },
            );
        });

        assert_invalid_argument(
            result,
            &format!(
                "The class \"{not_a_type}\" of the service \"my_type\" must extend \"{TYPE}\"."
            ),
        );
    }
}

#[test]
fn testAbstractTaggedServiceIsSkipped() {
    let uuid = fixture("RegisterDbalTypePassUuidType");
    let container = create_container(Install::WithoutOrm, |container| {
        container
            .register(
                "abstract_type",
                Some(&fixture("RegisterDbalTypePassMoneyType")),
            )
            .unwrap()
            .set_abstract(true)
            .add_tag(
                "doctrine.dbal.type",
                php_array! { "type_name" => "abstract_money" },
            );
        register_tagged(
            container,
            "uuid_type",
            &uuid,
            php_array! { "type_name" => "uuid" },
        );
        connection_aliases(container, &["conn1"]);
    });

    // An abstract definition cannot be referenced by the service locator of the connection.
    assert_type_not_registered(&container, "conn1", "abstract_money");
    assert_type_registered(&container, "conn1", "uuid", &uuid);
}

#[test]
fn testHasDoesNotTriggerDeprecationForUnknownType() {
    let container = create_container(Install::WithoutOrm, |container| {
        register_money(container);
        connection_aliases(container, &["conn1"]);
    });

    let provider = get_type_provider(&container, "conn1");

    // The counter of doctrine/deprecations is read instead of relying on failOnDeprecation,
    // which ignores the deprecations that the dependencies trigger.
    deprecations::enable_tracking_deprecations();
    let triggered = Deprecation::get_triggered_deprecations();

    // The lookup falls back to the global registry, which must not trigger the deprecation of
    // Type::getTypeRegistry().
    let has = provider.has("unknown_type");
    let after = Deprecation::get_triggered_deprecations();
    deprecations::disable();

    assert!(!has);
    assert_eq!(
        triggered, after,
        "Looking up an unknown type must not trigger a deprecation."
    );
}

#[test]
fn testTaggedTypesAreRegisteredGloballyForOrmBefore38() {
    let container = create_container(Install::OrmBefore38, register_money);

    // The connection factory receives a locator of the types to register in the global registry.
    assert!(get_global_types(&lock(&container)).contains_key(&Key::from("money")));
}

#[test]
fn testTaggedTypesAreNotRegisteredGloballyForOrm38() {
    let container = create_container(Install::Orm38, register_money);

    let arguments = lock(&container)
        .get_definition("doctrine.dbal.connection_factory")
        .unwrap()
        .arguments();

    // ORM 3.8 reads the type provider of the connection, the global registry stays untouched.
    assert_eq!(2, arguments.len());
    assert_eq!(Some(&Value::Null), arguments.get(&Key::Int(0)));
}

#[test]
fn testConfigTypesAreRegisteredGlobally() {
    // The types of the doctrine.dbal.types option go to the global registry too, on every
    // supported ORM version.
    for install in [Install::OrmBefore38, Install::WithoutOrm, Install::Orm38] {
        let uuid = uuid_config(&fixture("RegisterDbalTypePassUuidType"));
        let container = try_create_container(install, uuid, |_| {}).unwrap();

        assert!(get_global_types(&lock(&container)).contains_key(&Key::from("uuid")));
    }
}

#[test]
fn testTwoServicesWithTheSameTypeNameFailForOrmBefore38() {
    let result = try_create_container(Install::OrmBefore38, php_array![], |container| {
        for id in ["my_type_a", "my_type_b"] {
            register_tagged(
                container,
                id,
                &fixture("RegisterDbalTypePassMoneyType"),
                php_array! { "type_name" => "money" },
            );
        }
    });

    assert_invalid_argument(result, "The DBAL type \"money\" is registered by both");
}

#[test]
fn testOneServiceCannotProvideTwoTypeNamesForOrmBefore38() {
    let result = try_create_container(Install::OrmBefore38, php_array![], |container| {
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

/// `$kernel->getContainer()->get('doctrine.dbal.default_connection')`.
fn default_connection(kernel: &AppKernel<TestKernel>) -> Arc<Connection> {
    let service = get(
        &kernel.get_container().unwrap(),
        "doctrine.dbal.default_connection",
    );
    ServiceObject::<Connection>::of(&service).unwrap()
}

#[test]
fn testConfigTypeIsRegisteredInTheGlobalRegistry() {
    let kernel = boot_test_kernel();

    // Creating the connection registers the types of the doctrine.dbal.types option in the
    // global registry.
    default_connection(&kernel);

    let registry = global_provider();
    assert!(registry.has("kernel_type"));
    assert_eq!(
        fixture("RegisterDbalTypePassUuidType"),
        registry.get("kernel_type").unwrap().class()
    );
    kernel.shutdown().unwrap();
}

#[test]
fn testTaggedTypeIsRegisteredInTheGlobalRegistryForOrmBefore38() {
    let mut data = FUNCTIONAL.clone();
    data["classes"]
        .as_array_mut()
        .unwrap()
        .retain(|class| class["name"] != TYPE_PROVIDER_LOCATOR);
    let kernel = boot_test_kernel_on(&data);

    // Creating the connection registers the tagged types in the global registry, which is
    // where ORM before 3.8 resolves types from.
    default_connection(&kernel);

    let registry = global_provider();
    assert!(registry.has("money"));
    assert_eq!(MONEY_TYPE_FIXTURE, registry.get("money").unwrap().class());
    kernel.shutdown().unwrap();
}

/// What a DBAL call gives, without an executor.
fn dbal_now(call: impl Future<Output = Result<Value, Exception>>) -> Value {
    run_now(async { Ok::<_, Thrown>(call.await) })
        .unwrap()
        .unwrap()
}

#[test]
fn testDatePointTypeIsAvailableOnTheConnection() {
    let kernel = boot_test_kernel();
    let connection = default_connection(&kernel);

    // The bridge adds date_point to the types of the connection factory, and the pass
    // collects those types for the provider of each connection.
    assert!(
        connection
            .get_configuration()
            .get_type_provider()
            .has("date_point")
    );

    // The connection resolves the type through its provider.
    let date = DatePoint::new(
        "2026-10-14 12:34:56",
        Some(&DateTimeZone::new("UTC").unwrap()),
        None,
    )
    .unwrap();
    let database_value =
        dbal_now(connection.convert_to_database_value(&Value::new_object(date), "date_point"));
    assert_eq!(Value::from("2026-10-14 12:34:56"), database_value);

    let php_value = dbal_now(
        connection.convert_to_php_value(&Value::from("2026-10-14 12:34:56"), "date_point"),
    );
    let php_value = php_value
        .as_object()
        .unwrap()
        .downcast_ref::<DatePoint>()
        .unwrap();
    assert_eq!("2026-10-14 12:34:56", php_value.format("Y-m-d H:i:s"));
    kernel.shutdown().unwrap();
}

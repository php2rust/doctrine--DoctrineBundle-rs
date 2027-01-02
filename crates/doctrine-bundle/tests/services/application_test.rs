//! What an application needs from the services of the bundle: a kernel
//! without debug warms the metadata cache, the container makes the
//! database commands, and PHP code calls the `doctrine` service.
//!
//! Upstream: none

#![expect(
    clippy::disallowed_types,
    reason = "the application shares its kernel (Arc)"
)]

use std::sync::Arc;
use std::{fs, slice};

use php2rs_compatibility_tools::value::ops::to_string;
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_doctrinebundle::services::dbal::ConnectionService;
use php2rs_doctrine_doctrinebundle::services::object::ServiceObject;
use php2rs_doctrine_orm::entity_manager_interface::entity_manager_of;
use php2rs_doctrine_orm::object::{method, register_method};
use rstest::rstest;
use symfony_console::tester::command_tester::{CommandTester, ExecuteOptions};
use symfony_dependency_injection::kernel::KernelInterface as _;
use symfony_doctrine_bridge::form::values::{EntityRepositoryObject, ObjectManagerObject};
use symfony_framework_bundle::console::Application;

use crate::test_kernel::{TestKernel, get};

const TEST_CUSTOM_CLASS_REPO_ENTITY: &str =
    "Fixtures\\Bundles\\RepositoryServiceBundle\\Entity\\TestCustomClassRepoEntity";

#[test]
fn a_kernel_without_debug_has_a_metadata_cache() {
    let kernel = TestKernel::functional_with(|_| Ok(())).boot_with_debug(false);
    let file = format!(
        "{}/doctrine/orm/default_metadata.php",
        kernel.get_build_dir()
    );
    assert!(!fs::exists(&file).unwrap(), "{file}");

    // the warmer is optional: only the command runs it
    let mut application = Application::new(Arc::clone(&kernel) as _).unwrap();
    let mut tester = CommandTester::new(application.find("cache:warmup").unwrap());
    let status = tester
        .execute(PhpArray::new(), ExecuteOptions::default())
        .unwrap();
    assert_eq!(0, status);
    assert!(fs::exists(&file).unwrap(), "{file}");

    let registry = get(&kernel.get_container().unwrap(), "doctrine");
    let manager = call(&registry, "getManager", &[]).unwrap();
    let metadata = ObjectManagerObject::manager_of(&manager)
        .unwrap()
        .get_class_metadata(TEST_CUSTOM_CLASS_REPO_ENTITY)
        .unwrap();
    assert_eq!(TEST_CUSTOM_CLASS_REPO_ENTITY, metadata.get_name());
}

#[rstest]
#[case("doctrine:database:create")]
#[case("doctrine:database:drop")]
fn the_container_makes_the_command(#[case] name: &str) {
    let mut application = Application::new(TestKernel::new().boot()).unwrap();

    let command = application.find(name).unwrap();

    assert_eq!(Some(name), command.lock().get_name());
}

fn call(object: &Value, method: &str, arguments: &[Value]) -> Result<Value, Thrown> {
    let object = object.as_object().unwrap();
    assert!(object.methods().iter().any(|known| known == method));
    object.call_method(method, arguments).unwrap()
}

#[test]
fn the_registry_has_the_methods_of_php() {
    let kernel = TestKernel::new().boot();
    let registry = get(&kernel.get_container().unwrap(), "doctrine");
    let call = |method: &str, arguments: &[Value]| call(&registry, method, arguments);

    for method in ["getDefaultManagerName", "getDefaultConnectionName"] {
        assert_eq!(Value::from("default"), call(method, &[]).unwrap());
    }
    assert_eq!(
        Value::from(php_array!["default" => "doctrine.orm.default_entity_manager"]),
        call("getManagerNames", &[]).unwrap()
    );
    assert_eq!(
        Value::from(php_array!["default" => "doctrine.dbal.default_connection"]),
        call("getConnectionNames", &[]).unwrap()
    );

    let manager = call("getManager", &[]).unwrap();
    assert!(ObjectManagerObject::manager_of(&manager).is_some());
    let named = php_array!["default" => manager.clone()];
    assert_eq!(Value::from(named), call("getManagers", &[]).unwrap());
    assert_eq!(manager, call("getManager", &["default".into()]).unwrap());
    let class = Value::from(TEST_CUSTOM_CLASS_REPO_ENTITY);
    assert_eq!(
        manager,
        call("getManagerForClass", slice::from_ref(&class)).unwrap()
    );
    assert_eq!(manager, call("resetManager", &[]).unwrap());

    let connection = call("getConnection", &[Value::Null]).unwrap();
    assert!(ServiceObject::<ConnectionService>::of(&connection).is_some());
    let named = php_array!["default" => connection];
    assert_eq!(Value::from(named), call("getConnections", &[]).unwrap());

    let repository = call("getRepository", slice::from_ref(&class)).unwrap();
    let repository = repository.as_object().unwrap();
    let name = repository.call_method("getClassName", &[]).unwrap();
    assert_eq!(class, name.unwrap());
}

#[rstest]
#[case("getManager", "Doctrine ORM Manager named \"other\" does not exist.")]
#[case(
    "getConnection",
    "Doctrine ORM Connection named \"other\" does not exist."
)]
fn the_registry_refuses_an_unknown_name(#[case] method: &str, #[case] message: &str) {
    let kernel = TestKernel::new().boot();
    let registry = get(&kernel.get_container().unwrap(), "doctrine");

    let error = call(&registry, method, &["other".into()]).unwrap_err();

    assert_eq!("InvalidArgumentException", error.class);
    assert_eq!(message, error.message.to_string_lossy());
}

/// An application that has its repositories as PHP objects registers
/// `getRepository()` of the entity manager, and the registry uses it.
#[test]
fn the_registry_calls_the_get_repository_of_the_application() {
    const OWN: &str = "App\\Entity\\WithOwnRepository";
    // All tests share the method, so the other classes keep their repository.
    register_method(
        "Doctrine\\ORM\\EntityManager",
        "getRepository",
        method(|this, call| {
            let class = &call.arguments[0];
            if *class == Value::from(OWN) {
                return Ok("the repository of the application".into());
            }
            let manager = ObjectManagerObject::manager_of(&Value::Object(Arc::clone(this)));
            let manager = entity_manager_of(manager.unwrap()).unwrap();
            let class = to_string(class).unwrap();
            let class = str::from_utf8(class.as_bytes()).unwrap();
            Ok(EntityRepositoryObject::value(manager, class))
        }),
    );
    let kernel = TestKernel::new().boot();
    let registry = get(&kernel.get_container().unwrap(), "doctrine");

    let repository = call(&registry, "getRepository", &[OWN.into()]).unwrap();

    assert_eq!(Value::from("the repository of the application"), repository);
}

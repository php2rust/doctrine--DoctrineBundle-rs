//! `BundleTest`: the compiler passes `DoctrineBundle::build()` adds, and
//! the connections when the kernel resets and shuts down ([`TestKernel`],
//! and `DbalTestKernel`: [`TestKernel::dbal()`]).
//!
//! Upstream: doctrine/doctrine-bundle tests/BundleTest.php

#![expect(
    clippy::disallowed_types,
    reason = "the kernel's container shares the connections (Arc)"
)]

use std::sync::Arc;

use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_dbal::{Connection, Exception, ParameterTypes};
use php2rs_doctrine_doctrinebundle::DoctrineBundle;
use php2rs_doctrine_doctrinebundle::dependency_injection::compiler::{
    DbalSchemaFilterPass, RegisterDbalTypePass,
};
use php2rs_doctrine_doctrinebundle::services::dbal::ConnectionService;
use php2rs_doctrine_doctrinebundle::services::object::ServiceObject;
use php2rs_doctrine_doctrinebundle::services::registry::registry_of;
use php2rs_doctrine_event_manager::{EventArgs, EventListener, ListenerError};
use php2rs_doctrine_orm::entity_manager_interface::entity_manager_of;
use php2rs_doctrine_orm::events::ON_CLEAR;
use php2rs_doctrine_orm::run_now::run_now;
use symfony_dependency_injection::container_builder::ContainerBuilder;
use symfony_dependency_injection::container_interface::ContainerInterface;
use symfony_dependency_injection::kernel::{BundleInterface as _, KernelInterface as _};
use symfony_doctrine_bridge::dependency_injection::compiler_pass::{
    DoctrineValidationPass, RegisterEventListenersAndSubscribersPass,
};

use crate::test_kernel::{TestKernel, get};

#[test]
fn testBuildCompilerPasses() {
    let mut container = ContainerBuilder::new();
    let bundle = DoctrineBundle::new();
    bundle.build(&mut container).unwrap();

    let config = container.get_compiler_pass_config();
    let passes = config.get_before_optimization_passes();

    let mut found_event_listener = false;
    let mut found_validation = false;
    let mut found_schema_filter = false;
    let mut found_register_dbal_type = false;

    for pass in passes {
        let class = pass.class();
        if class == RegisterEventListenersAndSubscribersPass::CLASS {
            found_event_listener = true;
        } else if class == DoctrineValidationPass::CLASS {
            found_validation = true;
        } else if class == DbalSchemaFilterPass::CLASS {
            found_schema_filter = true;
        } else if class == RegisterDbalTypePass::CLASS {
            found_register_dbal_type = true;
        }
    }

    assert!(
        found_event_listener,
        "RegisterEventListenersAndSubscribersPass was not found"
    );
    assert!(found_validation, "DoctrineValidationPass was not found");
    assert!(found_schema_filter, "DbalSchemaFilterPass was not found");
    assert!(
        found_register_dbal_type,
        "RegisterDbalTypePass was not found"
    );
}

/// `new class ($connection) { public function onClear(): void {
/// $this->connection->executeQuery('SELECT 1'); } }`.
struct OnClear(Arc<Connection>);

impl EventListener for OnClear {
    fn call(&self, _: &str, _: &dyn EventArgs) -> Result<(), ListenerError> {
        select_1(&self.0);
        Ok(())
    }

    fn class(&self) -> &'static str {
        "class@anonymous"
    }
}

/// `$container->get('doctrine.dbal.default_connection')`.
fn connection(container: &Arc<dyn ContainerInterface>, id: &str) -> Arc<Connection> {
    ServiceObject::<ConnectionService>::of(&get(container, id)).expect("a Connection")
}

/// Runs a DBAL call now (`pdo_sqlite` does not wait).
fn now<T>(future: impl Future<Output = Result<T, Exception>>) -> T {
    run_now(async {
        future
            .await
            .map_err(|e| Thrown::new("Doctrine\\DBAL\\Exception", format!("{e:?}"), 0))
    })
    .unwrap()
}

/// `$connection->executeQuery('SELECT 1')`.
fn select_1(connection: &Connection) {
    now(async {
        connection
            .execute_query("SELECT 1", &PhpArray::new(), &ParameterTypes::new())
            .await
            .map(drop)
    });
}

#[test]
fn testConnectionsAreClosedAfterEntityManagersAreCleared() {
    let kernel = TestKernel::new().boot();

    let registry = registry_of(&get(&kernel.get_container().unwrap(), "doctrine")).unwrap();
    let manager = entity_manager_of(registry.get_manager(None).unwrap()).unwrap();
    let connection = Arc::clone(manager.get_connection());
    let listener: Arc<dyn EventListener> = Arc::new(OnClear(Arc::clone(&connection)));
    manager
        .get_event_manager()
        .add_event_listener(&[ON_CLEAR], listener);

    kernel.shutdown().unwrap();

    assert!(!connection.is_connected());
}

#[test]
fn testResetKeepsConnectionsUsable() {
    let kernel = TestKernel::dbal(php_array!["driver" => "pdo_sqlite"]).boot();

    let container = kernel.get_container().unwrap();
    let connection = connection(&container, "doctrine.dbal.default_connection");
    select_1(&connection);

    get(&container, "services_resetter")
        .as_object()
        .unwrap()
        .call_method("reset", &[])
        .unwrap()
        .unwrap();

    assert!(connection.is_connected());
    assert_eq!(
        now(connection.fetch_one("SELECT 1", &PhpArray::new(), &ParameterTypes::new())),
        Some(Value::Int(1))
    );

    kernel.shutdown().unwrap();
}

#[test]
fn testShutdownClosesConnectionsWithoutInitializingUnusedConnections() {
    let kernel = TestKernel::dbal(php_array![
        "connections" => php_array![
            "default" => php_array!["driver" => "pdo_sqlite"],
            "unused" => php_array!["driver" => "pdo_sqlite"],
        ],
    ])
    .boot();

    let container = kernel.get_container().unwrap();
    let connection = connection(&container, "doctrine.dbal.default_connection");
    select_1(&connection);

    kernel.shutdown().unwrap();

    assert!(!connection.is_connected());
    assert!(!container.initialized("doctrine.dbal.unused_connection"));
}

#[test]
fn testBundleShutdownDefersClosingConnectionsToTheContainer() {
    let kernel = TestKernel::dbal(php_array!["driver" => "pdo_sqlite"]).boot();

    let container = kernel.get_container().unwrap();
    let connection = connection(&container, "doctrine.dbal.default_connection");
    select_1(&connection);

    kernel
        .get_bundle("DoctrineBundle")
        .unwrap()
        .shutdown()
        .unwrap();

    assert!(connection.is_connected());

    kernel.shutdown().unwrap();

    assert!(!connection.is_connected());
}

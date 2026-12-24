//! `ManagerRegistryAwareConnectionProvider`, and `dbal:run-sql` on it as
//! the container builds it. Upstream has no test of it.
//!
//! Upstream: none

#![expect(
    clippy::disallowed_types,
    reason = "the registry shares its connections (Arc)"
)]

use std::sync::Arc;

use php2rs_compatibility_tools::value::php_array;
use php2rs_doctrine_dbal::DriverManager;
use php2rs_doctrine_dbal::tools::console::ConnectionProvider;
use php2rs_doctrine_doctrinebundle::dbal::ManagerRegistryAwareConnectionProvider;
use symfony_console::tester::command_tester::{CommandTester, ExecuteOptions};
use symfony_framework_bundle::console::Application;

use crate::stub_entity_manager::StubManagerRegistry;
use crate::test_kernel::TestKernel;

#[test]
fn the_connections_are_the_registry_s() {
    let params = php_array! { "driver" => "pdo_sqlite", "memory" => true };
    let connection = Arc::new(DriverManager::get_connection(params, None).unwrap());
    let provider = ManagerRegistryAwareConnectionProvider::new(
        StubManagerRegistry::with_connection("default", Arc::clone(&connection)),
    );

    let default = provider.get_default_connection().unwrap();
    assert!(Arc::ptr_eq(&connection, &default));
    let named = provider.get_connection("default").unwrap();
    assert!(Arc::ptr_eq(&connection, &named));

    let e = provider.get_connection("other").unwrap_err();
    assert_eq!("InvalidArgumentException", e.class);
}

#[test]
fn run_sql_command_runs_on_the_default_connection() {
    let kernel = TestKernel::new().boot();
    let mut application = Application::new(kernel).unwrap();
    let command = application.find("dbal:run-sql").unwrap();

    let mut command_tester = CommandTester::new(command);
    command_tester
        .execute(
            php_array!["sql" => "SELECT 41 + 1 AS answer"],
            ExecuteOptions::default(),
        )
        .unwrap();

    let display = command_tester.get_display(false).unwrap();
    assert!(display.contains("answer"), "{display}");
    assert!(display.contains("42"), "{display}");
}

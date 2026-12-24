//! `InfoDoctrineCommandTest`: the ORM's `orm:info` command, as the
//! `doctrine:mapping:info` service of a [`TestKernel`], on
//! `FrameworkBundle`'s console application.
//!
//! Upstream: doctrine/doctrine-bundle tests/Command/Proxy/InfoDoctrineCommandTest.php

use php2rs_compatibility_tools::value::php_array;
use symfony_console::tester::command_tester::{CommandTester, ExecuteOptions};
use symfony_framework_bundle::console::Application;

use crate::test_kernel::TestKernel;

#[test]
fn testExecute() {
    let kernel = TestKernel::new().boot();

    let mut application = Application::new(kernel).unwrap();
    let command = application.find("doctrine:mapping:info").unwrap();
    let name = command.name().unwrap_or_default();

    let mut command_tester = CommandTester::new(command);
    command_tester
        .execute(php_array!["command" => name], ExecuteOptions::default())
        .unwrap();

    assert!(
        command_tester
            .get_display(false)
            .unwrap()
            .contains("Found 3 mapped entities")
    );
}

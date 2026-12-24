//! `CreateDatabaseDoctrineTest`: `doctrine:database:create` on the
//! connection of a stub registry, whose schema manager factory is a stub.
//!
//! Upstream: doctrine/doctrine-bundle tests/Command/CreateDatabaseDoctrineTest.php

#![expect(
    clippy::disallowed_types,
    reason = "the stub schema manager factory is shared (Arc)"
)]

use std::sync::Arc;

use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_doctrine_dbal::Configuration;
use php2rs_doctrine_doctrinebundle::command::CreateDatabaseDoctrineCommand;
use symfony_console::tester::command_tester::{CommandTester, ExecuteOptions};

use super::support::{StubSchemaManagerFactory, doctrine, find, input, temp_dir};

#[test]
fn testExecute() {
    let connection_name = "default";
    let db_name = "test";
    let temp_dir = temp_dir();
    let mut params = PhpArray::new();
    params.insert("path", Value::from(format!("{temp_dir}/{db_name}")));
    params.insert("driver", Value::from("pdo_sqlite"));

    let mut config = Configuration::new();
    config.set_schema_manager_factory(Arc::new(StubSchemaManagerFactory));
    let doctrine = doctrine(connection_name, params, config);

    let command = find(
        CreateDatabaseDoctrineCommand::command(doctrine).unwrap(),
        "doctrine:database:create",
    );

    let mut command_tester = CommandTester::new(command.clone());
    command_tester
        .execute(input(&command, &[]), ExecuteOptions::default())
        .unwrap();

    assert!(
        command_tester
            .get_display(false)
            .unwrap()
            .contains(&format!(
                "Created database {temp_dir}/{db_name} for connection named {connection_name}"
            ))
    );
}

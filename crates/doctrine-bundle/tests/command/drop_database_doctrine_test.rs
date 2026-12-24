//! `DropDatabaseDoctrineTest`: `doctrine:database:drop` on the `SQLite`
//! connection of a stub registry.
//!
//! Upstream: doctrine/doctrine-bundle tests/Command/DropDatabaseDoctrineTest.php

#![expect(
    clippy::disallowed_types,
    reason = "the default schema manager factory is shared (Arc)"
)]

use std::sync::Arc;

use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_doctrine_dbal::schema::DefaultSchemaManagerFactory;
use php2rs_doctrine_dbal::{Configuration, exception};
use php2rs_doctrine_doctrinebundle::command::DropDatabaseDoctrineCommand;
use rstest::rstest;
use symfony_console::exception::ConsoleError;
use symfony_console::tester::command_tester::{CommandTester, ExecuteOptions};

use super::support::{doctrine, find, input, temp_dir};

/// `Doctrine\DBAL\Exception`.
const DBAL_EXCEPTION: &str = "Doctrine\\DBAL\\Exception";

/// `getMockContainer($connectionName, $params)->get('doctrine')`, with
/// `DefaultSchemaManagerFactory`, and the command found in a `SymfonyApp`.
fn command(connection_name: &str, params: PhpArray) -> CommandTester {
    let mut config = Configuration::new();
    config.set_schema_manager_factory(Arc::new(DefaultSchemaManagerFactory));
    let doctrine = doctrine(connection_name, params, config);

    let command = find(
        DropDatabaseDoctrineCommand::command(doctrine).unwrap(),
        "doctrine:database:drop",
    );
    CommandTester::new(command)
}

/// `testExecute($options)`: the display, or what the command threw.
fn execute(temp_dir: &str, options: &[(&str, bool)]) -> Result<String, ConsoleError> {
    let connection_name = "default";
    let db_name = "test";
    let mut params = PhpArray::new();
    params.insert("url", Value::from(format!("sqlite:///{temp_dir}/test.db")));
    params.insert("path", Value::from(format!("{temp_dir}/{db_name}")));
    params.insert("driver", Value::from("pdo_sqlite"));

    let mut command_tester = command(connection_name, params);
    let input = input(command_tester.command(), options);
    command_tester.execute(input, ExecuteOptions::default())?;

    let display = command_tester.get_display(false).unwrap();
    assert!(display.contains(&format!(
        "Dropped database {temp_dir}/{db_name} for connection named {connection_name}"
    )));
    Ok(display)
}

/// `provideForceOption()`.
#[rstest]
#[case::full_name(&[("--force", true)])]
#[case::short_name(&[("-f", true)])]
fn testExecute(#[case] options: &[(&str, bool)]) {
    execute(&temp_dir(), options).unwrap();
}

/// `provideIncompatibleDriverOptions()`.
#[rstest]
#[case::full_name(&[("--force", true), ("--if-exists", true)])]
#[case::short_name(&[("-f", true), ("--if-exists", true)])]
fn testItThrowsWhenUsingIfExistsWithAnIncompatibleDriver(#[case] options: &[(&str, bool)]) {
    let Err(ConsoleError::Thrown(e)) = execute(&temp_dir(), options) else {
        panic!("expected a DBAL exception");
    };

    assert!(
        e.class == DBAL_EXCEPTION || exception::ancestors(&e.class).contains(&DBAL_EXCEPTION),
        "{} is not a {DBAL_EXCEPTION}",
        e.class
    );
}

#[test]
fn testExecuteWithoutOptionForceWillFailWithAttentionMessage() {
    let connection_name = "default";
    let db_name = "test";
    let temp_dir = temp_dir();
    let mut params = PhpArray::new();
    params.insert("path", Value::from(format!("{temp_dir}/{db_name}")));
    params.insert("driver", Value::from("pdo_sqlite"));

    let mut command_tester = command(connection_name, params);
    let input = input(command_tester.command(), &[]);
    command_tester
        .execute(input, ExecuteOptions::default())
        .unwrap();

    let display = command_tester.get_display(false).unwrap();
    assert!(display.contains(&format!(
        "Would drop the database {temp_dir}/{db_name} for connection named {connection_name}."
    )));
    assert!(display.contains("Please run the operation with --force to execute"));
}

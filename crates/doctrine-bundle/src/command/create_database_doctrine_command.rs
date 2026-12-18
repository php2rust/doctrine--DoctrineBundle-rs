//! Port of Doctrine\Bundle\DoctrineBundle\Command\CreateDatabaseDoctrineCommand:
//! `doctrine:database:create` creates the configured database of a
//! connection.
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project;
//! distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle src/Command/CreateDatabaseDoctrineCommand.php

#![expect(
    clippy::disallowed_types,
    reason = "the registry is a shared object (Arc), as in PHP"
)]

use std::sync::Arc;

use php_value::{Key, Thrown, Value};
use php2rust_doctrine_dbal::DriverManager;
use php2rust_doctrine_dbal::schema::AbstractSchemaManager as _;
use php2rust_doctrine_persistence::ManagerRegistry;
use symfony_console::command::command::{Command, CommandHandler};
use symfony_console::exception::{ConsoleError, Result};
use symfony_console::input::SuggestedValues;
use symfony_console::input::input::Input;
use symfony_console::input::input_option::{self, Shortcut};
use symfony_console::output::output::OutputInterface;

use super::{DoctrineCommand, block_on, configuration_of, connection_name, is_postgresql, is_set, string_of, thrown};

/// `CreateDatabaseDoctrineCommand::class`.
pub const CLASS: &str = "Doctrine\\Bundle\\DoctrineBundle\\Command\\CreateDatabaseDoctrineCommand";

const HELP: &str = "The <info>%command.name%</info> command creates the default connections database:

    <info>php %command.full_name%</info>

You can also optionally specify the name of a connection to create the database for:

    <info>php %command.full_name% --connection=default</info>";

/// `class CreateDatabaseDoctrineCommand extends DoctrineCommand`.
#[derive(Debug)]
pub struct CreateDatabaseDoctrineCommand {
    base: DoctrineCommand,
}

impl CreateDatabaseDoctrineCommand {
    /// `new CreateDatabaseDoctrineCommand($doctrine)`: the command with
    /// this handler.
    pub fn command(doctrine: Arc<dyn ManagerRegistry>) -> Result<Command> {
        Command::with_handler(
            Self {
                base: DoctrineCommand::new(doctrine),
            },
            None,
        )
    }
}

impl CommandHandler for CreateDatabaseDoctrineCommand {
    fn class(&self) -> &str {
        CLASS
    }

    fn configure(&mut self, command: &mut Command) -> Result<()> {
        command
            .set_name("doctrine:database:create")?
            .set_description("Creates the configured database")
            .add_option(
                "connection",
                Shortcut::One("c"),
                Some(input_option::VALUE_REQUIRED),
                "The connection to use for this command",
                Value::Null,
                SuggestedValues::None,
            )?
            .add_option(
                "if-not-exists",
                Shortcut::None,
                Some(input_option::VALUE_NONE),
                "Don't trigger an error, when the database already exists",
                Value::Null,
                SuggestedValues::None,
            )?
            .set_help(HELP);
        Ok(())
    }

    fn overrides_execute(&self) -> bool {
        true
    }

    fn execute(
        &mut self,
        _command: &mut Command,
        input: &mut Input,
        output: &mut dyn OutputInterface,
    ) -> Result<i64> {
        let connection_name = connection_name(&self.base, input)?;

        let connection = self.base.get_doctrine_connection(&connection_name)?;

        let if_not_exists = input.get_option("if-not-exists")?.is_truthy();

        let mut params = connection.get_params().clone();

        if let Some(Value::Array(primary)) = params.get(&Key::from("primary")) {
            params = primary.clone();
        }

        let has_path = is_set(&params, "path");
        let name = if has_path {
            params.get(&Key::from("path")).cloned()
        } else {
            params.get(&Key::from("dbname")).cloned()
        }
        .unwrap_or(Value::Bool(false));
        if !name.is_truthy() {
            return Err(ConsoleError::Thrown(Thrown::new(
                "InvalidArgumentException",
                "Connection does not contain a 'path' or 'dbname' parameter and cannot be created.",
                0,
            )));
        }
        let mut name = string_of(&name);

        // Need to get rid of _every_ occurrence of dbname from connection configuration as we have already extracted all relevant info from url
        for key in ["dbname", "path", "url"] {
            params.remove(&Key::from(key));
        }

        if is_postgresql(&connection)? {
            let dbname = params
                .get(&Key::from("default_dbname"))
                .filter(|value| !value.is_null())
                .cloned()
                .unwrap_or_else(|| Value::from("postgres"));
            params.insert("dbname", dbname);
        }

        let tmp_connection = DriverManager::get_connection(
            params,
            Some(configuration_of(connection.get_configuration())),
        )
        .map_err(|e| thrown(&e))?;
        let schema_manager =
            block_on(tmp_connection.create_schema_manager()).map_err(|e| thrown(&e))?;
        let should_not_create_database = if_not_exists
            && block_on(schema_manager.list_databases())
                .map_err(|e| thrown(&e))?
                .contains(&name);

        // Only quote if we don't have a path
        if !has_path {
            name = block_on(tmp_connection.get_database_platform())
                .map_err(|e| thrown(&e))?
                .quote_single_identifier(&name);
        }

        let mut error = false;
        let created = if should_not_create_database {
            output.writeln(&format!("<info>Database <comment>{name}</comment> for connection named <comment>{connection_name}</comment> already exists. Skipped.</info>"))
        } else {
            block_on(schema_manager.create_database(&name))
                .map_err(|e| thrown(&e))
                .and_then(|()| output.writeln(&format!("<info>Created database <comment>{name}</comment> for connection named <comment>{connection_name}</comment></info>")))
        };
        if let Err(e) = created {
            output.writeln(&format!("<error>Could not create database <comment>{name}</comment> for connection named <comment>{connection_name}</comment></error>"))?;
            output.writeln(&format!("<error>{}</error>", e.message()))?;
            error = true;
        }

        drop(schema_manager);
        tmp_connection.close();

        Ok(i64::from(error))
    }
}

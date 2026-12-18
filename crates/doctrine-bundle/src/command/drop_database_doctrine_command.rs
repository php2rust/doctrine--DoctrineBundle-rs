//! Port of Doctrine\Bundle\DoctrineBundle\Command\DropDatabaseDoctrineCommand:
//! `doctrine:database:drop` drops the configured database of a
//! connection (with `--force`).
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project;
//! distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle src/Command/DropDatabaseDoctrineCommand.php

#![expect(
    clippy::disallowed_types,
    reason = "the registry is a shared object (Arc), as in PHP"
)]

use std::fs;
use std::path::Path;
use std::sync::Arc;

use php_value::{Key, Thrown, Value};
use php2rust_doctrine_dbal::{Connection, DriverManager};
use php2rust_doctrine_dbal::schema::{AbstractSchemaManager as _, SchemaManager};
use php2rust_doctrine_persistence::ManagerRegistry;
use symfony_console::command::command::{Command, CommandHandler};
use symfony_console::exception::{ConsoleError, Result};
use symfony_console::input::SuggestedValues;
use symfony_console::input::input::Input;
use symfony_console::input::input_option::{self, Shortcut};
use symfony_console::output::output::OutputInterface;

use super::{
    DoctrineCommand, block_on, configuration_of, connection_name, is_postgresql, is_set,
    string_of, thrown,
};

/// `DropDatabaseDoctrineCommand::class`.
pub const CLASS: &str = "Doctrine\\Bundle\\DoctrineBundle\\Command\\DropDatabaseDoctrineCommand";

const HELP: &str = "The <info>%command.name%</info> command drops the default connections database:

    <info>php %command.full_name%</info>

The <info>--force</info> parameter has to be used to actually drop the database.

You can also optionally specify the name of a connection to drop the database for:

    <info>php %command.full_name% --connection=default</info>

<error>Be careful: All data in a given database will be lost when executing this command.</error>";

/// `class DropDatabaseDoctrineCommand extends DoctrineCommand`.
#[derive(Debug)]
pub struct DropDatabaseDoctrineCommand {
    base: DoctrineCommand,
}

impl DropDatabaseDoctrineCommand {
    /// `RETURN_CODE_NOT_DROP`.
    pub const RETURN_CODE_NOT_DROP: i64 = 1;

    /// `RETURN_CODE_NO_FORCE`.
    pub const RETURN_CODE_NO_FORCE: i64 = 2;

    /// `new DropDatabaseDoctrineCommand($doctrine)`: the command with this
    /// handler.
    pub fn command(doctrine: Arc<dyn ManagerRegistry>) -> Result<Command> {
        Command::with_handler(
            Self {
                base: DoctrineCommand::new(doctrine),
            },
            None,
        )
    }
}

impl CommandHandler for DropDatabaseDoctrineCommand {
    fn class(&self) -> &str {
        CLASS
    }

    fn configure(&mut self, command: &mut Command) -> Result<()> {
        command
            .set_name("doctrine:database:drop")?
            .set_description("Drops the configured database")
            .add_option(
                "connection",
                Shortcut::One("c"),
                Some(input_option::VALUE_REQUIRED),
                "The connection to use for this command",
                Value::Null,
                SuggestedValues::None,
            )?
            .add_option(
                "if-exists",
                Shortcut::None,
                Some(input_option::VALUE_NONE),
                "Don't trigger an error, when the database doesn't exist",
                Value::Null,
                SuggestedValues::None,
            )?
            .add_option(
                "force",
                Shortcut::One("f"),
                Some(input_option::VALUE_NONE),
                "Set this parameter to execute this action",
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

        let if_exists = input.get_option("if-exists")?.is_truthy();

        let mut params = connection.get_params().clone();

        if let Some(Value::Array(primary)) = params.get(&Key::from("primary")) {
            params = primary.clone();
        }

        let name = ["path", "dbname"]
            .into_iter()
            .find(|key| is_set(&params, key))
            .and_then(|key| params.get(&Key::from(key)).cloned())
            .unwrap_or(Value::Bool(false));
        if !name.is_truthy() {
            return Err(ConsoleError::Thrown(Thrown::new(
                "InvalidArgumentException",
                "Connection does not contain a 'path' or 'dbname' parameter and cannot be dropped.",
                0,
            )));
        }
        let mut name = string_of(&name);

        for key in ["dbname", "url"] {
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

        if !input.get_option("force")?.is_truthy() {
            output.writeln("<error>ATTENTION:</error> This operation should not be executed in a production environment.")?;
            output.writeln("")?;
            output.writeln(&format!("<info>Would drop the database <comment>{name}</comment> for connection named <comment>{connection_name}</comment>.</info>"))?;
            output.writeln("Please run the operation with --force to execute")?;
            output.writeln("<error>All data will be lost!</error>")?;

            return Ok(DropDatabaseDoctrineCommand::RETURN_CODE_NO_FORCE);
        }

        // Reopen connection without database name set
        // as some vendors do not allow dropping the database connected to.
        connection.close();
        let has_path = is_set(&params, "path");
        let connection = DriverManager::get_connection(
            params,
            Some(configuration_of(connection.get_configuration())),
        )
        .map_err(|e| thrown(&e))?;
        let schema_manager =
            block_on(connection.create_schema_manager()).map_err(|e| thrown(&e))?;
        let should_drop_database = !if_exists
            || block_on(schema_manager.list_databases())
                .map_err(|e| thrown(&e))?
                .contains(&name);

        // Only quote if we don't have a path
        if !has_path {
            name = block_on(connection.get_database_platform())
                .map_err(|e| thrown(&e))?
                .quote_single_identifier(&name);
        }

        let dropped = if should_drop_database {
            drop_database(&connection, &schema_manager, &name).and_then(|()| {
                output.writeln(&format!("<info>Dropped database <comment>{name}</comment> for connection named <comment>{connection_name}</comment></info>"))
            })
        } else {
            output.writeln(&format!("<info>Database <comment>{name}</comment> for connection named <comment>{connection_name}</comment> doesn't exist. Skipped.</info>"))
        };
        match dropped {
            Ok(()) => Ok(0),
            Err(e) => {
                output.writeln(&format!("<error>Could not drop database <comment>{name}</comment> for connection named <comment>{connection_name}</comment></error>"))?;
                output.writeln(&format!("<error>{}</error>", e.message()))?;

                Ok(DropDatabaseDoctrineCommand::RETURN_CODE_NOT_DROP)
            }
        }
    }
}

/// The database dropped: `SQLite`'s file deleted (`dropDatabase()` is
/// deprecated for `SQLite`), another platform's `dropDatabase($name)`.
fn drop_database(
    connection: &Connection,
    schema_manager: &SchemaManager<'_>,
    name: &str,
) -> Result<()> {
    if let SchemaManager::SQLite(_) = schema_manager {
        connection.close();
        let path = Path::new(name);
        if path.exists() {
            fs::remove_file(path).map_err(|e| {
                ConsoleError::Thrown(Thrown::new(
                    "ErrorException",
                    format!("unlink({name}): {e}"),
                    0,
                ))
            })?;
        }
        return Ok(());
    }
    block_on(schema_manager.drop_database(name)).map_err(|e| thrown(&e))
}

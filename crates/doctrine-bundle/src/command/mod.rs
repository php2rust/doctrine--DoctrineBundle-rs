//! Port of Doctrine\Bundle\DoctrineBundle\Command: the bundle's console
//! commands, on symfony-console.
//!
//! The DBAL's calls are async; a command waits on each one on its own
//! thread ([`block_on`]), as PHP's synchronous calls do.
//!
//! Upstream: none

#![expect(
    clippy::disallowed_types,
    reason = "std's Waker is built from an Arc; the DBAL configuration shares its parts (Arc)"
)]

pub mod create_database_doctrine_command;
pub mod doctrine_command;
pub mod drop_database_doctrine_command;

use std::pin::pin;
use std::sync::Arc;
use std::task::{Context, Poll, Wake, Waker};
use std::thread::{self, Thread};

use php_value::{Key, PhpArray, Thrown, Value};
use php2rust_doctrine_dbal::platforms::{PostgreSQL120Platform, PostgreSQLPlatform};
use php2rust_doctrine_dbal::{Configuration, Connection, Exception};
use php2rust_doctrine_persistence::ConnectionRegistry as _;
use symfony_console::exception::{ConsoleError, Result};
use symfony_console::input::input::Input;

pub use create_database_doctrine_command::CreateDatabaseDoctrineCommand;
pub use doctrine_command::DoctrineCommand;
pub use drop_database_doctrine_command::DropDatabaseDoctrineCommand;

/// Wakes the thread that waits on a future.
struct ThreadWaker(Thread);

impl Wake for ThreadWaker {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

/// Runs `future` to its end on this thread: a synchronous call.
fn block_on<F: Future>(future: F) -> F::Output {
    let mut future = pin!(future);
    let waker = Waker::from(Arc::new(ThreadWaker(thread::current())));
    let mut context = Context::from_waker(&waker);
    loop {
        if let Poll::Ready(output) = future.as_mut().poll(&mut context) {
            return output;
        }
        thread::park();
    }
}

/// A DBAL exception leaving a command: PHP's exception object.
fn thrown(e: &Exception) -> ConsoleError {
    ConsoleError::Thrown(Thrown::new(e.class(), e.message().clone(), 0))
}

/// `$connection->getConfiguration()`, which PHP passes on as the same
/// object: a configuration with the same settings.
fn configuration_of(config: &Configuration) -> Configuration {
    let mut copy = Configuration::new();
    copy.set_auto_commit(config.get_auto_commit());
    copy.set_middlewares(config.get_middlewares().to_vec());
    if let Some(cache) = config.get_result_cache() {
        copy.set_result_cache(Arc::clone(cache));
    }
    if let Some(factory) = config.get_schema_manager_factory() {
        copy.set_schema_manager_factory(Arc::clone(factory));
    }
    copy.set_schema_assets_filter(config.get_schema_assets_filter());
    copy
}

/// `$input->getOption('connection')`, or the default connection's name
/// when it is `empty()`.
fn connection_name(base: &DoctrineCommand, input: &Input) -> Result<String> {
    let connection_name = input.get_option("connection")?;
    if connection_name.is_truthy() {
        return Ok(string_of(&connection_name));
    }
    Ok(base.get_doctrine().get_default_connection_name())
}

/// `isset($params[$key])`.
fn is_set(params: &PhpArray, key: &str) -> bool {
    params.get(&Key::from(key)).is_some_and(|value| !value.is_null())
}

/// `(string) $value`.
fn string_of(value: &Value) -> String {
    value
        .to_php_string()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// `$connection->getDatabasePlatform() instanceof PostgreSQLPlatform`.
fn is_postgresql(connection: &Connection) -> Result<bool> {
    let platform = block_on(connection.get_database_platform()).map_err(|e| thrown(&e))?;
    Ok([PostgreSQLPlatform::CLASS, PostgreSQL120Platform::CLASS].contains(&platform.class()))
}

//! What the command tests share: `getMockContainer()`'s doubles (the
//! `ManagerRegistry` stub whose `getConnection()` gives the connection
//! and `getDefaultConnectionName()` its name; `createStub(SchemaManagerFactory::class)`)
//! and tests/Polyfill/SymfonyApp.php.
//!
//! The connection stub is a DBAL connection with the test's parameters
//! and configuration (the DBAL port's `Connection` is a concrete type).
//! `SQLite`'s platform does not connect to tell its version, so neither
//! stub connects to the database.
//!
//! Upstream: none

#![expect(
    clippy::disallowed_types,
    reason = "the registry, its connection and the DBAL driver are shared (Arc)"
)]

use std::any::Any;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock};
use std::{env, fs, process};

use php2rs_compatibility_tools::value::{PhpArray, PhpString, Thrown, Value};
use php2rs_doctrine_dbal::driver::api::ExceptionConverter;
use php2rs_doctrine_dbal::driver::{
    BoxFuture, Connection as DriverConnection, Driver, NativeConnection, PlatformBox,
    Result as DriverResult, Statement,
};
use php2rs_doctrine_dbal::platforms::DB2Platform;
use php2rs_doctrine_dbal::schema::{DB2SchemaManager, SchemaManager, SchemaManagerFactory};
use php2rs_doctrine_dbal::{
    Configuration, Connection, DriverManager, Exception, Query, ServerVersionProvider,
};
use php2rs_doctrine_persistence::{
    Connection as PersistenceConnection, ConnectionRegistry, ManagerRegistry, Managers,
    ObjectManager, ObjectRepository,
};
use symfony_console::application::{Application, SharedCommand};
use symfony_console::command::command::Command;

/// `sys_get_temp_dir()`: a directory of this test's own, so that the
/// tests that run at the same time do not share a database file.
pub fn temp_dir() -> String {
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    let dir = env::temp_dir().join(format!(
        "doctrine-bundle-command-{}-{}",
        process::id(),
        COUNT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&dir).unwrap();
    dir.to_string_lossy().into_owned()
}

/// `$mockDoctrine`: `getDefaultConnectionName()` gives the name,
/// `getConnection()` the connection.
pub struct StubManagerRegistry {
    connection_name: String,
    connection: Arc<Connection>,
}

/// `getMockContainer($connectionName, $params)->get('doctrine')`: the
/// connection with `params` and `config`.
pub fn doctrine(
    connection_name: &str,
    params: PhpArray,
    config: Configuration,
) -> Arc<dyn ManagerRegistry> {
    let connection = DriverManager::get_connection(params, Some(config)).unwrap();
    Arc::new(StubManagerRegistry {
        connection_name: connection_name.to_owned(),
        connection: Arc::new(connection),
    })
}

impl ConnectionRegistry for StubManagerRegistry {
    fn get_default_connection_name(&self) -> String {
        self.connection_name.clone()
    }

    fn get_connection(&self, _: Option<&str>) -> Result<PersistenceConnection, Thrown> {
        let connection: Arc<dyn Any + Send + Sync> = Arc::clone(&self.connection) as _;
        Ok(connection)
    }

    fn get_connections(&self) -> Result<Vec<(String, PersistenceConnection)>, Thrown> {
        Ok(Vec::new())
    }

    fn get_connection_names(&self) -> Vec<(String, String)> {
        Vec::new()
    }
}

impl ManagerRegistry for StubManagerRegistry {
    fn get_default_manager_name(&self) -> String {
        String::new()
    }

    fn get_manager(&self, _: Option<&str>) -> Result<Arc<dyn ObjectManager>, Thrown> {
        panic!("ManagerRegistry::getManager() is not configured on the stub")
    }

    fn get_managers(&self) -> Result<Managers, Thrown> {
        Ok(Managers::default())
    }

    fn reset_manager(&self, _: Option<&str>) -> Result<Arc<dyn ObjectManager>, Thrown> {
        panic!("ManagerRegistry::resetManager() is not configured on the stub")
    }

    fn get_manager_names(&self) -> Vec<(String, String)> {
        Vec::new()
    }

    fn get_repository(
        &self,
        _: &str,
        _: Option<&str>,
    ) -> Result<Arc<dyn ObjectRepository>, Thrown> {
        panic!("ManagerRegistry::getRepository() is not configured on the stub")
    }

    fn get_manager_for_class(&self, _: &str) -> Result<Option<Arc<dyn ObjectManager>>, Thrown> {
        Ok(None)
    }
}

/// `new SymfonyApp()`, `addCommand($command)` and `find($name)`.
pub fn find(command: Command, name: &str) -> SharedCommand {
    let mut application = Application::default();
    application.add_command(command).unwrap();
    application.find(name).unwrap()
}

/// `['command' => $command->getName(), ...$options]`.
pub fn input(command: &SharedCommand, options: &[(&str, bool)]) -> PhpArray {
    let mut input = PhpArray::new();
    let name = command.lock().get_name().unwrap().to_owned();
    input.insert("command", Value::from(name));
    for (option, value) in options {
        input.insert(*option, Value::Bool(*value));
    }
    input
}

/// `createStub(SchemaManagerFactory::class)`: its schema manager is a
/// stub too, whose methods do nothing. The DBAL port's schema managers are
/// the variants of `SchemaManager`: the stub is one on a connection whose
/// driver runs no statement.
#[derive(Debug)]
pub struct StubSchemaManagerFactory;

/// The platform of the stub schema manager.
static STUB_PLATFORM: LazyLock<DB2Platform> = LazyLock::new(DB2Platform::new);

/// The connection of the stub schema manager.
static STUB_CONNECTION: LazyLock<Connection> =
    LazyLock::new(|| Connection::new(PhpArray::new(), Arc::new(StubDriver), None));

impl SchemaManagerFactory for StubSchemaManagerFactory {
    fn create_schema_manager<'c>(
        &'c self,
        _connection: &'c Connection,
    ) -> BoxFuture<'c, Result<SchemaManager<'c>, Exception>> {
        Box::pin(async {
            Ok(SchemaManager::DB2(DB2SchemaManager::new(
                &STUB_CONNECTION,
                &STUB_PLATFORM,
            )))
        })
    }
}

/// A driver whose connection runs no statement.
struct StubDriver;

impl Driver for StubDriver {
    fn class(&self) -> &'static str {
        "StubDriver"
    }

    fn connect<'a>(
        &'a self,
        _params: &'a PhpArray,
    ) -> BoxFuture<'a, Result<Arc<dyn DriverConnection>, Exception>> {
        Box::pin(async { Ok(Arc::new(StubDriverConnection) as Arc<dyn DriverConnection>) })
    }

    fn get_database_platform<'a>(
        &'a self,
        _version_provider: &'a dyn ServerVersionProvider,
    ) -> BoxFuture<'a, Result<PlatformBox, Exception>> {
        Box::pin(async { Ok(Box::new(DB2Platform::new()) as PlatformBox) })
    }

    fn get_exception_converter(&self) -> Arc<dyn ExceptionConverter> {
        Arc::new(StubExceptionConverter)
    }
}

/// Converts nothing.
struct StubExceptionConverter;

impl ExceptionConverter for StubExceptionConverter {
    fn convert(&self, exception: Exception, _query: Option<Query>) -> Exception {
        exception
    }
}

/// A driver connection whose statements do nothing.
struct StubDriverConnection;

/// A call the stub does not answer.
fn not_configured(method: &str) -> Exception {
    Exception::new(
        "LogicException",
        format!("Connection::{method}() is not configured on the stub"),
    )
}

impl DriverConnection for StubDriverConnection {
    fn prepare<'a>(
        &'a self,
        _sql: &'a str,
    ) -> BoxFuture<'a, Result<Box<dyn Statement>, Exception>> {
        Box::pin(async { Err(not_configured("prepare")) })
    }

    fn query<'a>(
        &'a self,
        _sql: &'a str,
    ) -> BoxFuture<'a, Result<Box<dyn DriverResult>, Exception>> {
        Box::pin(async { Err(not_configured("query")) })
    }

    fn quote(&self, value: &[u8]) -> Result<PhpString, Exception> {
        Ok(PhpString::from(value.to_vec()))
    }

    fn exec<'a>(&'a self, _sql: &'a str) -> BoxFuture<'a, Result<i64, Exception>> {
        Box::pin(async { Ok(0) })
    }

    fn last_insert_id(&self) -> BoxFuture<'_, Result<Value, Exception>> {
        Box::pin(async { Err(not_configured("lastInsertId")) })
    }

    fn begin_transaction(&self) -> BoxFuture<'_, Result<(), Exception>> {
        Box::pin(async { Ok(()) })
    }

    fn commit(&self) -> BoxFuture<'_, Result<(), Exception>> {
        Box::pin(async { Ok(()) })
    }

    fn roll_back(&self) -> BoxFuture<'_, Result<(), Exception>> {
        Box::pin(async { Ok(()) })
    }

    fn get_server_version(&self) -> BoxFuture<'_, Result<String, Exception>> {
        Box::pin(async { Ok(String::new()) })
    }

    fn get_native_connection(&self) -> NativeConnection {
        Arc::new(())
    }
}

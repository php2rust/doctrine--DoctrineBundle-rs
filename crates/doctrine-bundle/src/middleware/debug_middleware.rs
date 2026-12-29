//! Port of `Middleware\DebugMiddleware`: the bridge's debug driver
//! (`Symfony\Bridge\Doctrine\Middleware\Debug\Driver`) over the
//! connection the middleware is named for.
//!
//! The bridge's driver records into the `DebugDataHolder` that
//! [`BacktraceDebugDataHolder`] extends ([`BacktraceDebugDataHolder::parent`]).
//! For a connection the holder takes backtraces of, the driver is wrapped
//! once more: each call that makes the bridge's connection or statement
//! add a query (`query()`, `exec()`, the transaction commands and a
//! statement's `execute()`) takes the backtrace first, at the place of
//! the bridge's call, so that it is the backtrace of that query. The
//! bridge's driver takes no `ConnectionRegistry` (its third argument here
//! is not used).
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project;
//! distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle src/Middleware/DebugMiddleware.php

#![expect(
    clippy::disallowed_types,
    reason = "the holder and the stopwatch are shared with the bridge's middleware (Arc), as PHP shares the objects"
)]

use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use php2rs_compatibility_tools::value::{Key, PhpArray, PhpString, Value};
use php2rs_doctrine_dbal::driver::api::ExceptionConverter;
use php2rs_doctrine_dbal::driver::middleware::{
    AbstractConnectionMiddleware, AbstractDriverMiddleware, AbstractStatementMiddleware, Middleware,
};
use php2rs_doctrine_dbal::driver::{
    BoxFuture, Connection as DriverConnection, Driver, NativeConnection, PlatformBox,
    Result as DriverResult, Statement as DriverStatement,
};
use php2rs_doctrine_dbal::{Exception, ParameterType, ServerVersionProvider};
use symfony_doctrine_bridge::middleware::debug::Middleware as DebugDriverMiddleware;
use symfony_stopwatch::Stopwatch;

use super::{BacktraceDebugDataHolder, ConnectionNameAwareInterface};

/// `class DebugMiddleware implements Middleware, ConnectionNameAwareInterface`.
pub struct DebugMiddleware {
    debug_data_holder: Arc<BacktraceDebugDataHolder>,
    stopwatch: Option<Arc<Stopwatch>>,
    connection_name: Mutex<String>,
}

#[expect(
    clippy::disallowed_methods,
    reason = "a panic in another thread leaves the data usable, as PHP has no poisoning"
)]
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl fmt::Debug for DebugMiddleware {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DebugMiddleware")
            .field("connection_name", &self.connection_name())
            .finish_non_exhaustive()
    }
}

impl DebugMiddleware {
    /// `DebugMiddleware::class`.
    pub const CLASS: &'static str = "Doctrine\\Bundle\\DoctrineBundle\\Middleware\\DebugMiddleware";

    /// `new DebugMiddleware($debugDataHolder, $stopwatch)`.
    #[must_use]
    pub fn new(
        debug_data_holder: Arc<BacktraceDebugDataHolder>,
        stopwatch: Option<Arc<Stopwatch>>,
    ) -> Self {
        Self {
            debug_data_holder,
            stopwatch,
            connection_name: Mutex::new("default".to_owned()),
        }
    }

    fn connection_name(&self) -> String {
        lock(&self.connection_name).clone()
    }
}

impl ConnectionNameAwareInterface for DebugMiddleware {
    /// `setConnectionName($name)`.
    fn set_connection_name(&self, name: &str) {
        name.clone_into(&mut lock(&self.connection_name));
    }
}

impl Middleware for DebugMiddleware {
    /// `wrap($driver)`.
    fn wrap(&self, driver: Arc<dyn Driver>) -> Arc<dyn Driver> {
        let connection_name = self.connection_name();
        let driver = DebugDriverMiddleware::new(
            Arc::clone(self.debug_data_holder.parent()),
            self.stopwatch.clone(),
            &connection_name,
        )
        .wrap(driver);
        if !self.debug_data_holder.collects_backtraces(&connection_name) {
            return driver;
        }

        Arc::new(BacktraceDriver {
            parent: AbstractDriverMiddleware::new(driver),
            holder: Arc::clone(&self.debug_data_holder),
            connection_name,
        })
    }
}

/// The bridge's debug driver, whose queries get their backtrace.
struct BacktraceDriver {
    parent: AbstractDriverMiddleware,
    holder: Arc<BacktraceDebugDataHolder>,
    connection_name: String,
}

impl Driver for BacktraceDriver {
    fn class(&self) -> &str {
        self.parent.class()
    }

    fn connect<'a>(
        &'a self,
        params: &'a PhpArray,
    ) -> BoxFuture<'a, Result<Arc<dyn DriverConnection>, Exception>> {
        Box::pin(async move {
            let connection = self.parent.connect(params).await?;

            Ok(Arc::new(BacktraceConnection {
                parent: AbstractConnectionMiddleware::new(connection),
                holder: Arc::clone(&self.holder),
                connection_name: self.connection_name.clone(),
            }) as Arc<dyn DriverConnection>)
        })
    }

    fn get_database_platform<'a>(
        &'a self,
        version_provider: &'a dyn ServerVersionProvider,
    ) -> BoxFuture<'a, Result<PlatformBox, Exception>> {
        self.parent.get_database_platform(version_provider)
    }

    fn get_exception_converter(&self) -> Arc<dyn ExceptionConverter> {
        self.parent.get_exception_converter()
    }
}

/// The bridge's debug connection, whose queries get their backtrace.
struct BacktraceConnection {
    parent: AbstractConnectionMiddleware,
    holder: Arc<BacktraceDebugDataHolder>,
    connection_name: String,
}

impl DriverConnection for BacktraceConnection {
    fn prepare<'a>(
        &'a self,
        sql: &'a str,
    ) -> BoxFuture<'a, Result<Box<dyn DriverStatement>, Exception>> {
        Box::pin(async move {
            Ok(Box::new(BacktraceStatement {
                parent: AbstractStatementMiddleware::new(self.parent.prepare(sql).await?),
                holder: Arc::clone(&self.holder),
                connection_name: self.connection_name.clone(),
            }) as Box<dyn DriverStatement>)
        })
    }

    #[inline(never)]
    fn query<'a>(
        &'a self,
        sql: &'a str,
    ) -> BoxFuture<'a, Result<Box<dyn DriverResult>, Exception>> {
        self.holder.add_query_backtrace(&self.connection_name);
        self.parent.query(sql)
    }

    fn quote(&self, value: &[u8]) -> Result<PhpString, Exception> {
        self.parent.quote(value)
    }

    #[inline(never)]
    fn exec<'a>(&'a self, sql: &'a str) -> BoxFuture<'a, Result<i64, Exception>> {
        self.holder.add_query_backtrace(&self.connection_name);
        self.parent.exec(sql)
    }

    fn last_insert_id(&self) -> BoxFuture<'_, Result<Value, Exception>> {
        self.parent.last_insert_id()
    }

    #[inline(never)]
    fn begin_transaction(&self) -> BoxFuture<'_, Result<(), Exception>> {
        self.holder.add_query_backtrace(&self.connection_name);
        self.parent.begin_transaction()
    }

    #[inline(never)]
    fn commit(&self) -> BoxFuture<'_, Result<(), Exception>> {
        self.holder.add_query_backtrace(&self.connection_name);
        self.parent.commit()
    }

    #[inline(never)]
    fn roll_back(&self) -> BoxFuture<'_, Result<(), Exception>> {
        self.holder.add_query_backtrace(&self.connection_name);
        self.parent.roll_back()
    }

    fn get_server_version(&self) -> BoxFuture<'_, Result<String, Exception>> {
        self.parent.get_server_version()
    }

    fn get_native_connection(&self) -> NativeConnection {
        self.parent.get_native_connection()
    }
}

/// The bridge's debug statement, whose executions get their backtrace.
struct BacktraceStatement {
    parent: AbstractStatementMiddleware,
    holder: Arc<BacktraceDebugDataHolder>,
    connection_name: String,
}

impl DriverStatement for BacktraceStatement {
    fn bind_value(
        &mut self,
        param: &Key,
        value: Value,
        r#type: ParameterType,
    ) -> Result<(), Exception> {
        self.parent.bind_value(param, value, r#type)
    }

    #[inline(never)]
    fn execute(&mut self) -> BoxFuture<'_, Result<Box<dyn DriverResult>, Exception>> {
        self.holder.add_query_backtrace(&self.connection_name);
        self.parent.execute()
    }
}

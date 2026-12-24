//! Port of `Doctrine\Bundle\DoctrineBundle\Controller\ProfilerController`:
//! the query plan (`EXPLAIN`) of a query of the profiler's Doctrine panel.
//!
//! What the controller asks of the `Profiler` is the trait
//! [`ProfilerService`], and of Twig the bridge's `TemplateRenderer`, so
//! that tests can give stubs.
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project;
//! distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle src/Controller/ProfilerController.php

#![expect(
    clippy::disallowed_types,
    reason = "the services are shared by the container (Arc), as PHP shares objects"
)]

use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};

use php2rs_compatibility_tools::value::{Key, PhpArray, PhpString, Thrown, Value};
use php2rs_doctrine_dbal::logging::parameter_type_value;
use php2rs_doctrine_dbal::platforms::{OraclePlatform, SQLServerPlatform, SQLitePlatform};
use php2rs_doctrine_dbal::{
    Connection, Exception, ParameterType, ParameterTypes, WrapperParameterType,
};
use php2rs_doctrine_persistence::ManagerRegistry;
use symfony_http_foundation::header_bag::ResponseHeaderBag;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::exception::Throwable;
use symfony_http_kernel::profiler::{ProfileRef, Profiler};
use symfony_twig_bridge::event_listener::TemplateRenderer;
use symfony_twig_bridge::service;
use symfony_var_dumper::cloner::data::Data;

use crate::command::block_on;
use crate::data_collector::DoctrineDataCollector;

/// What the controller asks of the `Profiler`.
pub trait ProfilerService: Send + Sync {
    /// `disable()`.
    fn disable(&self);

    /// `loadProfile($token)`.
    ///
    /// # Errors
    ///
    /// What the storage throws.
    fn load_profile(&self, token: &str) -> Result<Option<ProfileRef>, Throwable>;
}

/// The guard of a poisoned lock: the data as the panic left it.
#[expect(
    clippy::disallowed_methods,
    reason = "a panic in another thread leaves the data usable, as PHP has no poisoning"
)]
fn ignore_poison<T>(error: PoisonError<T>) -> T {
    error.into_inner()
}

impl ProfilerService for Mutex<Profiler> {
    fn disable(&self) {
        self.lock().unwrap_or_else(ignore_poison).disable();
    }

    fn load_profile(&self, token: &str) -> Result<Option<ProfileRef>, Throwable> {
        self.lock()
            .unwrap_or_else(ignore_poison)
            .load_profile(token)
    }
}

/// `class ProfilerController`.
pub struct ProfilerController {
    twig: Arc<dyn TemplateRenderer>,
    registry: Arc<dyn ManagerRegistry>,
    profiler: Arc<dyn ProfilerService>,
}

impl fmt::Debug for ProfilerController {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ProfilerController").finish_non_exhaustive()
    }
}

/// `new Response($content, $status)`.
fn response(content: impl Into<PhpString>, status: i64) -> Result<Response, Throwable> {
    let headers = ResponseHeaderBag::new([] as [(&str, PhpString); 0])
        .map_err(|e| -> Throwable { Arc::new(e) })?;
    Response::new(Some(content.into()), status, headers).map_err(|e| -> Throwable { Arc::new(e) })
}

/// A failed `assert()`.
fn assertion(expression: &str) -> Throwable {
    Arc::new(Thrown::new("AssertionError", expression, 1))
}

impl ProfilerController {
    /// `ProfilerController::class`.
    pub const CLASS: &'static str =
        "Doctrine\\Bundle\\DoctrineBundle\\Controller\\ProfilerController";

    /// `new ProfilerController($twig, $registry, $profiler)`.
    #[must_use]
    pub fn new(
        twig: Arc<dyn TemplateRenderer>,
        registry: Arc<dyn ManagerRegistry>,
        profiler: Arc<dyn ProfilerService>,
    ) -> Self {
        Self {
            twig,
            registry,
            profiler,
        }
    }

    /// `explainAction($token, $connectionName, $query)`: renders the
    /// profiler panel for the given token.
    ///
    /// # Errors
    ///
    /// What the profiler's storage, the registry and the template throw;
    /// what the connection throws gives a response that says so.
    pub fn explain_action(
        &self,
        token: &str,
        connection_name: &str,
        query: i64,
    ) -> Result<Response, Throwable> {
        self.profiler.disable();

        let Some(profile) = self.profiler.load_profile(token)? else {
            return response("Profile not found.", 404);
        };

        let collector = profile.get_collector("db")?;
        let queries = collector
            .lock()
            .unwrap_or_else(ignore_poison)
            .as_any()
            .downcast_ref::<DoctrineDataCollector>()
            .ok_or_else(|| assertion("assert($collector instanceof DoctrineDataCollector)"))?
            .parent()
            .get_queries();

        let Some(Value::Array(query)) = queries
            .get(&Key::from(connection_name))
            .and_then(Value::as_array)
            .and_then(|queries| queries.get(&Key::Int(query)))
        else {
            return response("This query does not exist.", 200);
        };

        if !query
            .get(&Key::from("explainable"))
            .is_some_and(Value::is_truthy)
        {
            return response("This query cannot be explained.", 200);
        }

        let connection = self
            .registry
            .get_connection(Some(connection_name))
            .map_err(|e| -> Throwable { Arc::new(e) })?
            .downcast::<Connection>()
            .map_err(|_| assertion("assert($connection instanceof Connection)"))?;
        let Ok(results) = explain(&connection, query) else {
            return response("This query cannot be explained.", 200);
        };

        let mut context = PhpArray::new();
        context.insert("data", Value::Array(results));
        context.insert("query", Value::Array(query.clone()));
        let rendered = self
            .twig
            .render("@Doctrine/Collector/explain.html.twig", context)
            .map_err(|e| -> Throwable { Arc::new(service::thrown(&e)) })?;
        response(rendered, 200)
    }
}

/// A DBAL exception as PHP's object.
fn thrown(e: &Exception) -> Thrown {
    Thrown::new(e.class(), e.message().clone(), 0)
}

/// The body of `explainAction()`'s `try`: the rows of the plan.
fn explain(connection: &Connection, query: &PhpArray) -> Result<PhpArray, Thrown> {
    let platform = block_on(connection.get_database_platform())
        .map_err(|e| thrown(&e))?
        .class()
        .to_owned();
    let sql = query
        .get(&Key::from("sql"))
        .and_then(Value::to_php_string)
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    if platform == SQLitePlatform::CLASS {
        explain_with("EXPLAIN QUERY PLAN ", connection, &sql, query)
    } else if platform == SQLServerPlatform::CLASS {
        Err(Thrown::new(
            "Exception",
            "Explain for SQLServerPlatform is currently not supported. Contributions are welcome.",
            0,
        ))
    } else if platform == OraclePlatform::CLASS {
        explain_oracle_platform(connection, &sql)
    } else {
        explain_with("EXPLAIN ", connection, &sql, query)
    }
}

/// `explainSQLitePlatform($connection, $query)` and
/// `explainOtherPlatform($connection, $query)`, which differ in the
/// statement.
fn explain_with(
    statement: &str,
    connection: &Connection,
    sql: &str,
    query: &PhpArray,
) -> Result<PhpArray, Thrown> {
    let params = query.get(&Key::from("params"));
    let params = params
        .and_then(Data::from_value)
        .map(|data| data.get_value(true))
        .or_else(|| params.cloned());
    let Some(Value::Array(params)) = params else {
        return Err(Thrown::new(
            "TypeError",
            "Doctrine\\DBAL\\Connection::executeQuery(): Argument #2 ($params) must be of type array",
            0,
        ));
    };
    let types = types(query.get(&Key::from("types")))?;
    fetch(connection, &format!("{statement}{sql}"), &params, &types)
}

/// `explainOraclePlatform($connection, $query)`.
fn explain_oracle_platform(connection: &Connection, sql: &str) -> Result<PhpArray, Thrown> {
    let (params, types) = (PhpArray::new(), ParameterTypes::new());
    block_on(connection.execute_query(&format!("EXPLAIN PLAN FOR {sql}"), &params, &types))
        .map_err(|e| thrown(&e))?;
    fetch(
        connection,
        "SELECT * FROM TABLE(DBMS_XPLAN.DISPLAY())",
        &params,
        &types,
    )
}

/// `$connection->executeQuery($sql, $params, $types)->fetchAllAssociative()`.
fn fetch(
    connection: &Connection,
    sql: &str,
    params: &PhpArray,
    types: &ParameterTypes,
) -> Result<PhpArray, Thrown> {
    let rows =
        block_on(connection.fetch_all_associative(sql, params, types)).map_err(|e| thrown(&e))?;
    Ok(PhpArray::list(rows.into_iter().map(Value::Array)))
}

/// `$query['types']`: the `ParameterType` cases the collector keeps, or
/// names of types.
fn types(types: Option<&Value>) -> Result<ParameterTypes, Thrown> {
    const CASES: [ParameterType; 7] = [
        ParameterType::Null,
        ParameterType::Integer,
        ParameterType::String,
        ParameterType::LargeObject,
        ParameterType::Boolean,
        ParameterType::Binary,
        ParameterType::Ascii,
    ];
    let Some(Value::Array(types)) = types else {
        return Ok(ParameterTypes::new());
    };
    types
        .iter()
        .map(|(key, value)| {
            let r#type = match value {
                Value::String(name) => WrapperParameterType::Name(name.clone()),
                other => CASES
                    .into_iter()
                    .find(|case| parameter_type_value(*case).identical(other))
                    .map(WrapperParameterType::Parameter)
                    .ok_or_else(|| {
                        Thrown::new(
                            "TypeError",
                            format!("{} is not a parameter type", other.debug_type()),
                            0,
                        )
                    })?,
            };
            Ok((key.clone(), r#type))
        })
        .collect()
}

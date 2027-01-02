//! The methods of the connection service that PHP code calls by name.
//!
//! Not there: the methods that give a schema manager or a platform. The
//! result of `executeQuery()` holds all its rows, and the `iterate...()`
//! methods give them as an array. A query builder, a prepared statement and
//! `transactional()` are in the module `query_builder`.
//!
//! The methods are those of `src/Connection.php` and `src/Result.php` of
//! `doctrine/dbal`, whose port has the logic.
//!
//! Upstream: none

use std::sync::{Mutex, PoisonError};
use std::{fmt, iter, slice, vec};

use php2rs_compatibility_tools::value::{Key, PhpArray, PhpObject, PhpString, Thrown, Value, ops};
use php2rs_doctrine_dbal::{
    ArrayParameterType, Connection, Exception, ParameterType, ParameterTypes, WrapperParameterType,
};
use php2rs_doctrine_orm::exception::from_dbal;
use php2rs_doctrine_orm::run_now::run_now;

use super::object::Method;

pub(super) type Answer = Result<Value, Thrown>;

const RESULT: &str = "Doctrine\\DBAL\\Result";

/// The methods, for the service object.
pub const CONNECTION_METHODS: &[Method<Connection>] = &[
    // The container calls it when it shuts down (the tag `kernel.reset`).
    ("close", |connection, _| {
        connection.close();
        Ok(Value::Null)
    }),
    ("getDatabase", |connection, _| {
        now(connection.get_database()).map(Option::unwrap_or_default)
    }),
    ("getServerVersion", |connection, _| {
        now(connection.get_server_version()).map(Value::from)
    }),
    ("isConnected", |connection, _| {
        Ok(connection.is_connected().into())
    }),
    ("isAutoCommit", |connection, _| {
        Ok(connection.is_auto_commit().into())
    }),
    ("setAutoCommit", |connection, arguments| {
        let auto_commit = argument(arguments, 0).is_truthy();
        now(connection.set_auto_commit(auto_commit)).map(null)
    }),
    ("isTransactionActive", |connection, _| {
        Ok(connection.is_transaction_active().into())
    }),
    ("getTransactionNestingLevel", |connection, _| {
        Ok(connection.get_transaction_nesting_level().into())
    }),
    ("beginTransaction", |connection, _| {
        now(connection.begin_transaction()).map(null)
    }),
    ("commit", |connection, _| now(connection.commit()).map(null)),
    ("rollBack", |connection, _| {
        now(connection.roll_back()).map(null)
    }),
    ("createSavepoint", |connection, arguments| {
        now(connection.create_savepoint(&text(arguments, 0)?)).map(null)
    }),
    ("releaseSavepoint", |connection, arguments| {
        now(connection.release_savepoint(&text(arguments, 0)?)).map(null)
    }),
    ("rollbackSavepoint", |connection, arguments| {
        now(connection.rollback_savepoint(&text(arguments, 0)?)).map(null)
    }),
    ("setRollbackOnly", |connection, _| {
        thrown(connection.set_rollback_only()).map(null)
    }),
    ("isRollbackOnly", |connection, _| {
        thrown(connection.is_rollback_only()).map(Value::from)
    }),
    ("lastInsertId", |connection, _| {
        now(connection.last_insert_id())
    }),
    ("quote", |connection, arguments| {
        let quoted = now(connection.quote(&bytes(arguments, 0)?))?;
        Ok(Value::String(quoted))
    }),
    ("quoteSingleIdentifier", |connection, arguments| {
        now(connection.quote_single_identifier(&text(arguments, 0)?)).map(Value::from)
    }),
    ("convertToDatabaseValue", |connection, arguments| {
        let (value, kind) = (argument(arguments, 0), text(arguments, 1)?);
        now(connection.convert_to_database_value(&value, &kind))
    }),
    ("convertToPHPValue", |connection, arguments| {
        let (value, kind) = (argument(arguments, 0), text(arguments, 1)?);
        now(connection.convert_to_php_value(&value, &kind))
    }),
    ("executeStatement", |connection, arguments| {
        let query = Query::of(arguments, 1)?;
        let sql = text(arguments, 0)?;
        now(connection.execute_statement(&sql, &query.parameters, &query.types)).map(Value::from)
    }),
    ("insert", |connection, arguments| {
        let query = Query::of(arguments, 1)?;
        let table = text(arguments, 0)?;
        now(connection.insert(&table, &query.parameters, &query.types)).map(Value::from)
    }),
    ("delete", |connection, arguments| {
        let query = Query::of(arguments, 1)?;
        let table = text(arguments, 0)?;
        now(connection.delete(&table, &query.parameters, &query.types)).map(Value::from)
    }),
    ("update", |connection, arguments| {
        let query = Query::of(arguments, 2)?;
        let (table, data) = (text(arguments, 0)?, array(arguments, 1));
        let changed = connection.update(&table, &data, &query.parameters, &query.types);
        now(changed).map(Value::from)
    }),
    ("executeQuery", |connection, arguments| {
        ResultObject::of_query(connection, arguments).map(Value::new_object)
    }),
    ("fetchAssociative", |connection, arguments| {
        fetch(connection, arguments, "fetchAssociative")
    }),
    ("fetchNumeric", |connection, arguments| {
        fetch(connection, arguments, "fetchNumeric")
    }),
    ("fetchOne", |connection, arguments| {
        fetch(connection, arguments, "fetchOne")
    }),
    ("fetchAllNumeric", |connection, arguments| {
        fetch(connection, arguments, "fetchAllNumeric")
    }),
    ("fetchAllAssociative", |connection, arguments| {
        fetch(connection, arguments, "fetchAllAssociative")
    }),
    ("fetchAllKeyValue", |connection, arguments| {
        let query = Query::of(arguments, 1)?;
        let sql = text(arguments, 0)?;
        let rows = connection.fetch_all_key_value(&sql, &query.parameters, &query.types);
        now(rows).map(Value::from)
    }),
    ("fetchAllAssociativeIndexed", |connection, arguments| {
        let query = Query::of(arguments, 1)?;
        let sql = text(arguments, 0)?;
        let rows = connection.fetch_all_associative_indexed(&sql, &query.parameters, &query.types);
        now(rows).map(Value::from)
    }),
    ("fetchFirstColumn", |connection, arguments| {
        fetch(connection, arguments, "fetchFirstColumn")
    }),
];

/// `$connection->$name(...$arguments)`; `None` for a method that is not
/// there.
pub fn call_connection(connection: &Connection, name: &str, arguments: &[Value]) -> Option<Answer> {
    let mut methods = CONNECTION_METHODS.iter();
    let (_, method) = methods.find(|(method, _)| method.eq_ignore_ascii_case(name))?;
    Some(method(connection, arguments))
}

/// The answer of the database now.
pub(super) fn now<T>(query: impl Future<Output = Result<T, Exception>>) -> Result<T, Thrown> {
    run_now(async { thrown(query.await) })
}

pub(super) fn thrown<T>(result: Result<T, Exception>) -> Result<T, Thrown> {
    result.map_err(|error| from_dbal(&error))
}

/// What a method without a result gives.
const fn null((): ()) -> Value {
    Value::Null
}

pub(super) fn argument(arguments: &[Value], index: usize) -> Value {
    arguments.get(index).cloned().unwrap_or_default()
}

fn bytes(arguments: &[Value], index: usize) -> Result<Vec<u8>, Thrown> {
    let text = ops::to_string(&argument(arguments, index))?;
    Ok(text.as_bytes().to_vec())
}

pub(super) fn text(arguments: &[Value], index: usize) -> Result<String, Thrown> {
    Ok(String::from_utf8_lossy(&bytes(arguments, index)?).into_owned())
}

pub(super) fn array(arguments: &[Value], index: usize) -> PhpArray {
    match arguments.get(index) {
        Some(Value::Array(array)) => array.clone(),
        _ => PhpArray::new(),
    }
}

/// `$params` and `$types` of a query.
pub(super) struct Query {
    pub(super) parameters: PhpArray,
    pub(super) types: ParameterTypes,
}

impl Query {
    /// The parameters at `index` and the types after them.
    pub(super) fn of(arguments: &[Value], index: usize) -> Result<Self, Thrown> {
        let mut types = ParameterTypes::new();
        for (key, kind) in array(arguments, index + 1).iter() {
            if let Some(kind) = parameter_type(kind)? {
                types.insert(key.clone(), kind);
            }
        }
        Ok(Self {
            parameters: array(arguments, index),
            types,
        })
    }
}

/// The name of a type, a type, or a case of `ParameterType` or
/// `ArrayParameterType`.
pub(super) fn parameter_type(value: &Value) -> Result<Option<WrapperParameterType>, Thrown> {
    let Some(case) = value.as_object() else {
        let name = text(slice::from_ref(value), 0)?;
        return Ok((!value.is_null()).then(|| name.as_str().into()));
    };
    let name = case.property(b"name").unwrap_or_default();
    let name = text(&[name], 0)?;
    Ok(if case.class().ends_with("ArrayParameterType") {
        ArrayParameterType::from_name(&name).map(WrapperParameterType::from)
    } else {
        ParameterType::from_name(&name).map(WrapperParameterType::from)
    })
}

/// `$connection->executeQuery(...$arguments)->$method()`.
fn fetch(connection: &Connection, arguments: &[Value], method: &str) -> Answer {
    let result = ResultObject::of_query(connection, arguments)?;
    result.call_method(method, &[]).unwrap_or(Ok(Value::Null))
}

/// The result of a query, as a value.
pub(super) fn query(connection: &Connection, sql: &str, query: &Query) -> Answer {
    ResultObject::of(connection, sql, query).map(Value::new_object)
}

/// `Doctrine\DBAL\Result`, with its rows.
struct ResultObject {
    columns: Vec<PhpString>,
    row_count: i64,
    /// The rows that no method gave until now.
    rows: Mutex<vec::IntoIter<PhpArray>>,
}

impl fmt::Debug for ResultObject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(RESULT)
    }
}

impl ResultObject {
    /// `$connection->executeQuery($sql, $params, $types)`.
    fn of_query(connection: &Connection, arguments: &[Value]) -> Result<Self, Thrown> {
        Self::of(connection, &text(arguments, 0)?, &Query::of(arguments, 1)?)
    }

    fn of(connection: &Connection, sql: &str, query: &Query) -> Result<Self, Thrown> {
        now(async {
            let result = connection.execute_query(sql, &query.parameters, &query.types);
            let mut result = result.await?;
            let mut columns = Vec::new();
            for index in 0..result.column_count()? {
                let index = i64::try_from(index).unwrap_or(i64::MAX);
                columns.push(result.get_column_name(index)?);
            }
            Ok(Self {
                columns,
                row_count: result.row_count()?,
                rows: Mutex::new(result.fetch_all_numeric()?.into_iter()),
            })
        })
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "the rows stay usable after a panic in another thread, as PHP has no such poisoning"
    )]
    fn next(&self) -> Option<PhpArray> {
        self.rows
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .next()
    }

    /// The rows that are left.
    fn rest(&self) -> Vec<PhpArray> {
        iter::from_fn(|| self.next()).collect()
    }

    /// A row with the names of the columns.
    fn named(&self, row: &PhpArray) -> Value {
        let mut named = PhpArray::new();
        for (name, value) in self.columns.iter().zip(row.values()) {
            named.insert(Key::from(name.clone()), value.clone());
        }
        named.into()
    }

    fn first(row: &PhpArray) -> Value {
        row.values().next().cloned().unwrap_or_default()
    }
}

fn list(values: impl Iterator<Item = Value>) -> Value {
    PhpArray::list(values).into()
}

impl PhpObject for ResultObject {
    fn class(&self) -> &str {
        RESULT
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    fn methods(&self) -> Vec<String> {
        let names = [
            "fetchNumeric",
            "fetchAssociative",
            "fetchOne",
            "fetchAllNumeric",
            "fetchAllAssociative",
            "fetchFirstColumn",
            "fetchAllKeyValue",
            "fetchAllAssociativeIndexed",
            "iterateNumeric",
            "iterateAssociative",
            "iterateColumn",
            "iterateKeyValue",
            "iterateAssociativeIndexed",
            "rowCount",
            "columnCount",
            "free",
        ];
        names.map(str::to_owned).to_vec()
    }

    fn call_method(&self, name: &str, _arguments: &[Value]) -> Option<Answer> {
        let or_false = |value: Option<Value>| value.unwrap_or(Value::Bool(false));
        let rest = || self.rest().into_iter();
        Some(Ok(match name.to_ascii_lowercase().as_str() {
            "fetchnumeric" => or_false(self.next().map(Value::from)),
            "fetchassociative" => or_false(self.next().map(|row| self.named(&row))),
            "fetchone" => or_false(self.next().map(|row| Self::first(&row))),
            "fetchallnumeric" | "iteratenumeric" => list(rest().map(Value::from)),
            "fetchallassociative" | "iterateassociative" => {
                list(rest().map(|row| self.named(&row)))
            }
            "fetchallkeyvalue" | "iteratekeyvalue" => {
                let mut pairs = PhpArray::new();
                for row in rest() {
                    let mut values = row.values().cloned();
                    let key = Key::from_value(&values.next().unwrap_or_default());
                    pairs.insert(
                        key.unwrap_or(Key::Int(0)),
                        values.next().unwrap_or_default(),
                    );
                }
                pairs.into()
            }
            "fetchallassociativeindexed" | "iterateassociativeindexed" => {
                let mut rows = PhpArray::new();
                for row in rest() {
                    let key = Key::from_value(&Self::first(&row)).unwrap_or(Key::Int(0));
                    let mut named = PhpArray::new();
                    for (name, value) in self.columns.iter().zip(row.values()).skip(1) {
                        named.insert(Key::from(name.clone()), value.clone());
                    }
                    rows.insert(key, Value::from(named));
                }
                rows.into()
            }
            "fetchfirstcolumn" | "iteratecolumn" => list(rest().map(|row| Self::first(&row))),
            "rowcount" => self.row_count.into(),
            "columncount" => i64::try_from(self.columns.len()).unwrap_or(i64::MAX).into(),
            "free" => {
                self.rest();
                Value::Null
            }
            _ => return None,
        }))
    }
}

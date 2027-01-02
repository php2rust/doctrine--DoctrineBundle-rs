//! What a connection makes for PHP code: a query builder, its expressions and
//! a prepared statement, and `transactional()`.
//!
//! A query builder of `doctrine/dbal` borrows its connection, which an object
//! of PHP cannot do. So the object keeps its calls, and makes them on a new
//! query builder each time that it needs the SQL.
//!
//! Not there: `union()`, `addUnion()`, `with()`, `sub()`, the result cache,
//! and a cursor: `iterate...()` gives all rows as an array.
//!
//! The methods are those of `src/Query/QueryBuilder.php`,
//! `src/Query/Expression/ExpressionBuilder.php` and `src/Statement.php` of
//! `doctrine/dbal`, whose port has the logic.
//!
//! Upstream: none

#![expect(
    clippy::disallowed_types,
    reason = "a query builder and the connection that made it live as long as PHP code uses them (Arc), as PHP shares objects"
)]

use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::{fmt, slice};

use php2rs_compatibility_tools::value::{
    Key, PhpArray, PhpObject, PhpString, Thrown, Value, ops, php_array,
};
use php2rs_doctrine_dbal::query::expression::{CompositeExpression, ExpressionPart};
use php2rs_doctrine_dbal::query::{ConflictResolutionMode, QueryBuilder};
use php2rs_doctrine_dbal::{Connection, ConnectionStandIn, ParameterType, WrapperParameterType};

use super::connection::{
    Answer, Query, argument, array, call_connection, now, parameter_type, text, thrown,
};

const QUERY_BUILDER: &str = "Doctrine\\DBAL\\Query\\QueryBuilder";
const EXPRESSION_BUILDER: &str = "Doctrine\\DBAL\\Query\\Expression\\ExpressionBuilder";
const COMPOSITE: &str = "Doctrine\\DBAL\\Query\\Expression\\CompositeExpression";
const STATEMENT: &str = "Doctrine\\DBAL\\Statement";

/// What keeps a connection for PHP code.
pub trait ConnectionHolder: Send + Sync + 'static {
    /// The connection.
    fn connection(&self) -> &Connection;
}

impl ConnectionHolder for Connection {
    fn connection(&self) -> &Connection {
        self
    }
}

/// A connection that the objects of PHP share.
pub type SharedConnection = Arc<dyn ConnectionHolder>;

/// The names of the methods that [`call_shared`] adds.
pub const SHARED_METHODS: &[&str] = &[
    "createQueryBuilder",
    "createExpressionBuilder",
    "prepare",
    "transactional",
];

/// `$connection->$name(...$arguments)`, where `this` is the object of the
/// connection; `None` for a method that is not there.
pub fn call_shared(
    connection: &SharedConnection,
    this: &Value,
    name: &str,
    arguments: &[Value],
) -> Option<Answer> {
    match name.to_ascii_lowercase().as_str() {
        "createquerybuilder" => Some(Ok(QueryBuilderObject::value(Arc::clone(connection)))),
        "createexpressionbuilder" => Some(Ok(Value::new_object(ExpressionBuilderObject(
            Arc::clone(connection),
        )))),
        "prepare" => Some(text(arguments, 0).map(|sql| {
            Value::new_object(StatementObject {
                connection: Arc::clone(connection),
                sql,
                bound: Mutex::default(),
            })
        })),
        "transactional" => Some(transactional(connection.connection(), this, arguments)),
        _ => call_connection(connection.connection(), name, arguments),
    }
}

/// `transactional()`.
fn transactional(connection: &Connection, this: &Value, arguments: &[Value]) -> Answer {
    now(connection.begin_transaction())?;
    match call(&argument(arguments, 0), this) {
        Ok(result) => now(connection.commit()).map(|()| result),
        Err(error) => {
            now(connection.roll_back())?;
            Err(error)
        }
    }
}

/// `$callable($argument)`: a closure, an invokable object or an object with
/// the name of a method.
fn call(callable: &Value, argument: &Value) -> Answer {
    let (object, method) = match callable {
        Value::Array(pair) => (
            pair.get(&Key::Int(0)).cloned().unwrap_or_default(),
            text(&[pair.get(&Key::Int(1)).cloned().unwrap_or_default()], 0)?,
        ),
        object => (object.clone(), "__invoke".to_owned()),
    };
    let object = object.as_object();
    object
        .and_then(|object| object.call_method(&method, slice::from_ref(argument)))
        .unwrap_or_else(|| {
            let message = "Doctrine\\DBAL\\Connection::transactional(): Argument #1 ($func) must be \
                           of type Closure";
            Err(Thrown::new("TypeError", message, 0))
        })
}

#[expect(
    clippy::disallowed_methods,
    reason = "the state stays usable after a panic in another thread, as PHP has no such poisoning"
)]
fn lock<T>(state: &Mutex<T>) -> MutexGuard<'_, T> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The texts of a variadic parameter that starts at `index`.
fn texts(arguments: &[Value], index: usize) -> Result<Vec<String>, Thrown> {
    (index..arguments.len())
        .map(|index| text(arguments, index))
        .collect()
}

fn borrowed(texts: &[String]) -> Vec<&str> {
    texts.iter().map(String::as_str).collect()
}

/// A text, and `None` for null.
fn optional(arguments: &[Value], index: usize) -> Result<Option<String>, Thrown> {
    if argument(arguments, index).is_null() {
        return Ok(None);
    }
    text(arguments, index).map(Some)
}

fn integer(arguments: &[Value], index: usize) -> i64 {
    ops::to_int(&argument(arguments, index))
}

/// The key of a parameter: its name or its position.
fn key(arguments: &[Value]) -> Key {
    Key::from_value(&argument(arguments, 0)).unwrap_or(Key::Int(0))
}

/// The type of a parameter, which is a text without one.
fn kind(arguments: &[Value], index: usize) -> Result<WrapperParameterType, Thrown> {
    Ok(
        parameter_type(&argument(arguments, index))?
            .unwrap_or_else(|| ParameterType::String.into()),
    )
}

/// The conditions of `where()` and the related methods: texts or composite
/// expressions.
fn conditions(arguments: &[Value]) -> Result<(ExpressionPart, Vec<ExpressionPart>), Thrown> {
    let mut parts = Vec::new();
    for (index, value) in arguments.iter().enumerate() {
        let composite = value
            .as_object()
            .and_then(|object| object.downcast_ref::<CompositeObject>());
        parts.push(match composite {
            Some(composite) => ExpressionPart::from(composite.0.clone()),
            None => ExpressionPart::from(text(arguments, index)?),
        });
    }
    if parts.is_empty() {
        return Err(Thrown::new("ArgumentCountError", "Too few arguments", 0));
    }
    let first = parts.remove(0);
    Ok((first, parts))
}

type Builder<'c> = QueryBuilder<'c, Connection>;

/// Makes a call that changes the query builder. `Some` has what it gives in
/// the place of the query builder, and `Ok(None)` is for an unknown method.
fn change(
    builder: &mut Builder<'_>,
    name: &str,
    arguments: &[Value],
) -> Result<Option<Value>, Thrown> {
    let word = |index| text(arguments, index);
    match name.to_ascii_lowercase().as_str() {
        "select" => drop(builder.select(&borrowed(&texts(arguments, 0)?))),
        "addselect" => drop(builder.add_select(&word(0)?, &borrowed(&texts(arguments, 1)?))),
        "distinct" => {
            let is_distinct = arguments.first().is_none_or(Value::is_truthy);
            builder.distinct(is_distinct);
        }
        "delete" => drop(builder.delete(&word(0)?)),
        "update" => drop(builder.update(&word(0)?)),
        "insert" => drop(builder.insert(&word(0)?)),
        "from" => drop(builder.from(&word(0)?, optional(arguments, 1)?.as_deref())),
        "set" => drop(builder.set(&word(0)?, &word(1)?)),
        "setvalue" => drop(builder.set_value(&word(0)?, &word(1)?)),
        "values" => {
            let mut values = Vec::new();
            for (column, value) in array(arguments, 0).iter() {
                let column = String::from_utf8_lossy(&column.bytes()).into_owned();
                values.push((column, text(slice::from_ref(value), 0)?));
            }
            let values: Vec<(&str, &str)> = values
                .iter()
                .map(|(column, value)| (column.as_str(), value.as_str()))
                .collect();
            builder.values(&values);
        }
        "orderby" => drop(builder.order_by(&word(0)?, optional(arguments, 1)?.as_deref())),
        "addorderby" => drop(builder.add_order_by(&word(0)?, optional(arguments, 1)?.as_deref())),
        "groupby" => drop(builder.group_by(&word(0)?, &borrowed(&texts(arguments, 1)?))),
        "addgroupby" => drop(builder.add_group_by(&word(0)?, &borrowed(&texts(arguments, 1)?))),
        "setfirstresult" => drop(builder.set_first_result(integer(arguments, 0))),
        "setmaxresults" => {
            let is_null = argument(arguments, 0).is_null();
            let number = (!is_null).then(|| integer(arguments, 0));
            builder.set_max_results(number);
        }
        "forupdate" => {
            let mode = argument(arguments, 0);
            let mode = mode.as_object().and_then(|mode| mode.property(b"name"));
            let mode = mode.map(|name| text(&[name], 0)).transpose()?;
            builder.for_update(match mode.as_deref() {
                Some("SKIP_LOCKED") => ConflictResolutionMode::SkipLocked,
                _ => ConflictResolutionMode::Ordinary,
            });
        }
        "addcomment" => drop(builder.add_comment(&word(0)?)),
        "resetwhere" => drop(builder.reset_where()),
        "resetgroupby" => drop(builder.reset_group_by()),
        "resethaving" => drop(builder.reset_having()),
        "resetorderby" => drop(builder.reset_order_by()),
        "setparameter" => {
            builder.set_parameter(key(arguments), argument(arguments, 1), kind(arguments, 2)?);
        }
        "setparameters" => {
            let query = Query::of(arguments, 0)?;
            builder.set_parameters(query.parameters, query.types);
        }
        "createnamedparameter" => {
            let holder = optional(arguments, 2)?;
            let kind = kind(arguments, 1)?;
            let name =
                builder.create_named_parameter(argument(arguments, 0), kind, holder.as_deref());
            return Ok(Some(name.into()));
        }
        "createpositionalparameter" => {
            let kind = kind(arguments, 1)?;
            let name = builder.create_positional_parameter(argument(arguments, 0), kind);
            return Ok(Some(name.into()));
        }
        name => {
            if !join(builder, name, arguments)? && !condition(builder, name, arguments)? {
                return Ok(None);
            }
        }
    }
    Ok(Some(Value::Null))
}

fn join(builder: &mut Builder<'_>, name: &str, arguments: &[Value]) -> Result<bool, Thrown> {
    let method = match name {
        "join" | "innerjoin" => Builder::inner_join,
        "leftjoin" => Builder::left_join,
        "rightjoin" => Builder::right_join,
        "fulljoin" => Builder::full_join,
        _ => return Ok(false),
    };
    let condition = optional(arguments, 3)?;
    method(
        builder,
        &text(arguments, 0)?,
        &text(arguments, 1)?,
        &text(arguments, 2)?,
        condition.as_deref(),
    );
    Ok(true)
}

fn condition(builder: &mut Builder<'_>, name: &str, arguments: &[Value]) -> Result<bool, Thrown> {
    let method = match name {
        "where" => Builder::r#where,
        "andwhere" => Builder::and_where,
        "orwhere" => Builder::or_where,
        "having" => Builder::having,
        "andhaving" => Builder::and_having,
        "orhaving" => Builder::or_having,
        _ => return Ok(false),
    };
    let (first, others) = conditions(arguments)?;
    method(builder, first, others);
    Ok(true)
}

/// `Doctrine\DBAL\Query\QueryBuilder`: its connection and its calls.
struct QueryBuilderObject {
    connection: SharedConnection,
    calls: Mutex<Vec<(String, Vec<Value>)>>,
    this: Weak<Self>,
}

impl fmt::Debug for QueryBuilderObject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(QUERY_BUILDER)
    }
}

impl QueryBuilderObject {
    fn value(connection: SharedConnection) -> Value {
        Value::Object(Arc::new_cyclic(|this| Self {
            connection,
            calls: Mutex::default(),
            this: Weak::clone(this),
        }))
    }

    /// `$this`.
    fn this(&self) -> Value {
        self.this
            .upgrade()
            .map_or(Value::Null, |this| Value::Object(this))
    }

    /// The query builder after all calls.
    fn builder(&self) -> Result<Builder<'_>, Thrown> {
        let mut builder = QueryBuilder::new(self.connection.connection());
        for (name, arguments) in &*lock(&self.calls) {
            change(&mut builder, name, arguments)?;
        }
        Ok(builder)
    }

    fn call(&self, name: &str, arguments: &[Value]) -> Result<Option<Value>, Thrown> {
        let mut builder = self.builder()?;
        if let Some(answer) = change(&mut builder, name, arguments)? {
            lock(&self.calls).push((name.to_owned(), arguments.to_vec()));
            return Ok(Some(if answer.is_null() {
                self.this()
            } else {
                answer
            }));
        }
        Ok(Some(match name.to_ascii_lowercase().as_str() {
            "getsql" | "__tostring" => thrown(builder.get_sql())?.into(),
            "getparameters" => builder.get_parameters().clone().into(),
            "getparameter" => builder.get_parameter(key(arguments)),
            "getfirstresult" => builder.get_first_result().into(),
            "getmaxresults" => builder.get_max_results().map_or(Value::Null, Value::from),
            "expr" => Value::new_object(ExpressionBuilderObject(Arc::clone(&self.connection))),
            "executestatement" => now(builder.execute_statement())?.into(),
            "executequery" => {
                // Connects first: the SQL can depend on the version of the
                // server.
                now(self.connection.connection().get_database_platform())?;
                let types = builder.get_parameter_types().iter().cloned().collect();
                super::connection::query(
                    self.connection.connection(),
                    &thrown(builder.get_sql())?,
                    &Query {
                        parameters: builder.get_parameters().clone(),
                        types,
                    },
                )?
            }
            "fetchassociative"
            | "fetchnumeric"
            | "fetchone"
            | "fetchallnumeric"
            | "fetchallassociative"
            | "fetchallkeyvalue"
            | "fetchallassociativeindexed"
            | "fetchfirstcolumn" => {
                let result = self.call("executeQuery", &[])?.unwrap_or_default();
                let result = result.as_object().cloned();
                let answer = result.and_then(|result| result.call_method(name, &[]));
                answer.transpose()?.unwrap_or_default()
            }
            _ => return Ok(None),
        }))
    }
}

impl PhpObject for QueryBuilderObject {
    fn class(&self) -> &str {
        QUERY_BUILDER
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    fn call_method(&self, name: &str, arguments: &[Value]) -> Option<Answer> {
        self.call(name, arguments).transpose()
    }
}

/// `Doctrine\DBAL\Query\Expression\ExpressionBuilder`.
struct ExpressionBuilderObject(SharedConnection);

impl fmt::Debug for ExpressionBuilderObject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(EXPRESSION_BUILDER)
    }
}

impl ExpressionBuilderObject {
    fn call(&self, name: &str, arguments: &[Value]) -> Result<Option<Value>, Thrown> {
        let builder = self.0.connection().create_expression_builder();
        let word = |index| text(arguments, index);
        Ok(Some(
            match name.to_ascii_lowercase().as_str() {
                "and" => {
                    let (first, others) = conditions(arguments)?;
                    return Ok(Some(CompositeObject::value(builder.and(first, others))));
                }
                "or" => {
                    let (first, others) = conditions(arguments)?;
                    return Ok(Some(CompositeObject::value(builder.or(first, others))));
                }
                "comparison" => builder.comparison(&word(0)?, &word(1)?, &word(2)?),
                "eq" => builder.eq(&word(0)?, &word(1)?),
                "neq" => builder.neq(&word(0)?, &word(1)?),
                "lt" => builder.lt(&word(0)?, &word(1)?),
                "lte" => builder.lte(&word(0)?, &word(1)?),
                "gt" => builder.gt(&word(0)?, &word(1)?),
                "gte" => builder.gte(&word(0)?, &word(1)?),
                "isnull" => builder.is_null(&word(0)?),
                "isnotnull" => builder.is_not_null(&word(0)?),
                "like" => builder.like(&word(0)?, &word(1)?, optional(arguments, 2)?.as_deref()),
                "notlike" => {
                    builder.not_like(&word(0)?, &word(1)?, optional(arguments, 2)?.as_deref())
                }
                "in" => builder.r#in(&word(0)?, &list(arguments)?),
                "notin" => builder.not_in(&word(0)?, &list(arguments)?),
                "literal" => thrown(builder.literal(&word(0)?))?,
                _ => return Ok(None),
            }
            .into(),
        ))
    }
}

/// The second argument of `in()`: one text or a list.
fn list(arguments: &[Value]) -> Result<Vec<String>, Thrown> {
    match argument(arguments, 1) {
        Value::Array(values) => texts(&values.values().cloned().collect::<Vec<_>>(), 0),
        value => texts(&[value], 0),
    }
}

impl PhpObject for ExpressionBuilderObject {
    fn class(&self) -> &str {
        EXPRESSION_BUILDER
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    fn call_method(&self, name: &str, arguments: &[Value]) -> Option<Answer> {
        self.call(name, arguments).transpose()
    }
}

/// `Doctrine\DBAL\Query\Expression\CompositeExpression`.
struct CompositeObject(CompositeExpression);

impl fmt::Debug for CompositeObject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(COMPOSITE)
    }
}

impl CompositeObject {
    fn value(expression: CompositeExpression) -> Value {
        Value::new_object(Self(expression))
    }
}

impl PhpObject for CompositeObject {
    fn class(&self) -> &str {
        COMPOSITE
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    fn to_php_string(&self) -> Option<PhpString> {
        Some(self.0.to_string().as_str().into())
    }
}

/// `Doctrine\DBAL\Statement`: its SQL and the bound values.
struct StatementObject {
    connection: SharedConnection,
    sql: String,
    bound: Mutex<(PhpArray, PhpArray)>,
}

impl fmt::Debug for StatementObject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(STATEMENT)
    }
}

impl PhpObject for StatementObject {
    fn class(&self) -> &str {
        STATEMENT
    }

    fn properties(&self) -> PhpArray {
        php_array!["sql" => self.sql.as_str()]
    }

    fn call_method(&self, name: &str, arguments: &[Value]) -> Option<Answer> {
        let query = || {
            let (values, types) = lock(&self.bound).clone();
            [
                self.sql.as_str().into(),
                by_position(&values),
                by_position(&types),
            ]
        };
        let connection = self.connection.connection();
        match name.to_ascii_lowercase().as_str() {
            "bindvalue" => {
                let kind = argument(arguments, 2);
                let mut bound = lock(&self.bound);
                bound.0.insert(key(arguments), argument(arguments, 1));
                if !kind.is_null() {
                    bound.1.insert(key(arguments), kind);
                }
                drop(bound);
                Some(Ok(Value::Null))
            }
            "executequery" => call_connection(connection, "executeQuery", &query()),
            "executestatement" => call_connection(connection, "executeStatement", &query()),
            _ => None,
        }
    }
}

/// The values of a statement: their positions start at 1, and those of a
/// query at 0.
fn by_position(values: &PhpArray) -> Value {
    let mut moved = PhpArray::new();
    for (key, value) in values.iter() {
        let key = match key {
            Key::Int(position) => Key::Int(position - 1),
            Key::Str(_) => key.clone(),
        };
        moved.insert(key, value.clone());
    }
    moved.into()
}

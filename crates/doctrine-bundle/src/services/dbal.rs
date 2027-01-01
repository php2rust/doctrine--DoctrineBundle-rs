//! Port of `Doctrine\Bundle\DoctrineBundle\ConnectionFactory`.
//!
//! With the constructors of the DBAL services `config/dbal.php` and
//! `DoctrineExtension` define: the connection factory and its DSN parser,
//! the connection (`createConnection()`), its `Configuration` (schema
//! manager factory, middlewares), the logging, debug and idle connection
//! middlewares, the idle connection listener and the connection expiries
//! (`ArrayObject`). The idle connection driver and listener are those of
//! symfony/doctrine-bridge (`Middleware/IdleConnection/Driver.php` and
//! `Listener.php`).
//!
//! The debug middleware is [`crate::middleware::DebugMiddleware`]. Mapping
//! types are refused. The types the container gives
//! (`$types`) go to the DBAL type registry, but the bridge's date point
//! types, which symfony-rs does not port.
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project;
//! symfony/doctrine-bridge source copyright (c) Fabien Potencier;
//! distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle src/ConnectionFactory.php
//! Upstream: doctrine/doctrine-bundle src/Middleware/IdleConnectionMiddleware.php

#![expect(
    clippy::disallowed_types,
    reason = "services are shared by the container and the services that get them (Arc), as PHP shares objects"
)]

use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use php2rs_compatibility_tools::value::{Key, PhpArray, PhpString, Thrown, Value};
use php2rs_doctrine_dbal::driver::api::ExceptionConverter;
use php2rs_doctrine_dbal::driver::middleware::{AbstractDriverMiddleware, Middleware};
use php2rs_doctrine_dbal::driver::{
    BoxFuture, Connection as DriverConnection, Driver, PlatformBox,
};
use php2rs_doctrine_dbal::exception::Exception;
use php2rs_doctrine_dbal::platforms::AbstractPlatform;
use php2rs_doctrine_dbal::schema::{DefaultSchemaManagerFactory, SchemaManagerFactory, TypeObject};
use php2rs_doctrine_dbal::tools::DsnParser;
use php2rs_doctrine_dbal::types::{
    ConversionError, PhpMappingType, Type, TypeArgument, TypeProvider, TypesException,
};
use php2rs_doctrine_dbal::{
    Configuration, Connection, DriverManager, ParameterType, SchemaAssetsFilter,
    StaticServerVersionProvider, is_connection_class, new_connection,
};
use php2rs_doctrine_orm::run_now::run_now;
use symfony_dependency_injection::container_interface::{ContainerProtected, InvalidBehavior};
use symfony_dependency_injection::service_locator::ServiceLocator;
use symfony_event_dispatcher::{
    Callable, EventDispatcherInterface, EventObject, EventSubscriber, Subscription, UndefinedMethod,
};
use symfony_http_kernel::event::RequestEvent;

use super::object::{Method, ServiceObject};
use crate::dbal::SchemaAssetsFilterManager;
use crate::dbal::schema_assets_filter_manager::SchemaAssetFilter;
use crate::middleware::{ConnectionNameAwareInterface as _, DebugMiddleware};

/// The connection service: `Doctrine\DBAL\Connection`.
pub type ConnectionService = Connection;

/// `Doctrine\DBAL\Connection`.
pub const CONNECTION: &str = "Doctrine\\DBAL\\Connection";

/// `Connection::close()`, which the container calls when it shuts down
/// (the `kernel.reset` tag).
pub const CONNECTION_METHODS: &[Method<ConnectionService>] = &[("close", |connection, _| {
    connection.close();
    Ok(Value::Null)
})];

/// `ConnectionFactory::DEFAULT_SCHEME_MAP`.
pub const DEFAULT_SCHEME_MAP: [(&str, &str); 9] = [
    ("db2", "ibm_db2"),
    ("mssql", "pdo_sqlsrv"),
    ("mysql", "pdo_mysql"),
    // Amazon RDS, for some weird reason
    ("mysql2", "pdo_mysql"),
    ("postgres", "pdo_pgsql"),
    ("postgresql", "pdo_pgsql"),
    ("pgsql", "pdo_pgsql"),
    ("sqlite", "pdo_sqlite"),
    ("sqlite3", "pdo_sqlite"),
];

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    #[expect(
        clippy::disallowed_methods,
        reason = "the state stays usable after a panic in another thread, as PHP has no such poisoning"
    )]
    let guard = mutex.lock().unwrap_or_else(PoisonError::into_inner);
    guard
}

fn dbal_error(e: &Exception) -> Thrown {
    Thrown::new(e.class(), e.message().clone(), e.code())
}

fn get<'a>(array: &'a PhpArray, key: &str) -> Option<&'a Value> {
    array.get(&Key::from(key)).filter(|v| !v.is_null())
}

/// `getDatabasePlatform($connection)`: tries to get the database platform.
///
/// This could fail if types should be registered to a predefined or unused
/// connection and the platform version is unknown.
///
/// @link <https://github.com/doctrine/DoctrineBundle/issues/673>
fn database_platform(
    connection: &Connection,
) -> Result<&(dyn AbstractPlatform + Send + Sync + 'static), Thrown> {
    run_now(async {
        connection.get_database_platform().await.map_err(|e| {
            let is_driver_exception = e.is_instance_of(Exception::DRIVER_EXCEPTION);
            let e = dbal_error(&e);
            if !is_driver_exception {
                return e;
            }
            Thrown::new(
                "Doctrine\\DBAL\\ConnectionException",
                "An exception occurred while establishing a connection to figure out your platform version.\n\
                 You can circumvent this by setting a 'server_version' configuration value\n\n\
                 For further information have a look at:\n\
                 https://github.com/doctrine/DoctrineBundle/issues/673",
                0,
            )
            .append_previous(e)
        })
    })
}

/// `$types->get($typeName)`, as a DBAL type.
fn locator_type(locator: &ServiceLocator, type_name: &str) -> Result<Arc<dyn Type>, Thrown> {
    let service = locator
        .get(type_name)
        .map_err(|e| Thrown::new(e.class(), e.message(), e.code()))?;
    TypeObject::of(&service).cloned().ok_or_else(|| {
        Thrown::new(
            "TypeError",
            format!(
                "Doctrine\\DBAL\\Types\\TypeRegistry::register(): Argument #2 ($type) must be of type Doctrine\\DBAL\\Types\\Type, {} given",
                service.debug_type()
            ),
            0,
        )
    })
}

/// The type to register under `type_name`: the container's instance, or,
/// when the container is creating a service (the connection, whose
/// factory registers the types) and cannot give it yet, a
/// [`DeferredType`] that gets it at its first use.
fn registered_type(
    locator: &Arc<ServiceLocator>,
    type_name: &str,
    class: &str,
) -> Result<Arc<dyn Type>, Thrown> {
    match locator_type(locator, type_name) {
        Ok(dbal_type) => Ok(dbal_type),
        Err(e) if e.class.ends_with("LogicException") => Ok(Arc::new(DeferredType {
            class: class.to_owned(),
            types: Arc::clone(locator),
            type_name: type_name.to_owned(),
            type_: OnceLock::new(),
        })),
        Err(e) => Err(e),
    }
}

/// A type of the container that the builder could not create while it
/// was busy (this port's container builder creates one service at a
/// time): the service is got at the first call, then each call goes to
/// it. PHP registers the instance itself.
struct DeferredType {
    class: String,
    types: Arc<ServiceLocator>,
    type_name: String,
    type_: OnceLock<Arc<dyn Type>>,
}

impl fmt::Debug for DeferredType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DeferredType")
            .field("class", &self.class)
            .finish_non_exhaustive()
    }
}

impl DeferredType {
    /// The container's instance.
    fn get(&self) -> Result<&Arc<dyn Type>, Thrown> {
        if let Some(type_) = self.type_.get() {
            return Ok(type_);
        }
        let type_ = locator_type(&self.types, &self.type_name)?;
        Ok(self.type_.get_or_init(|| type_))
    }

    /// The container's instance for a method that cannot fail; `None`
    /// (the `Type` defaults) when the container cannot give it.
    fn try_get(&self) -> Option<&Arc<dyn Type>> {
        self.get().ok()
    }
}

impl Type for DeferredType {
    fn class(&self) -> &str {
        &self.class
    }

    fn convert_to_database_value(
        &self,
        value: &Value,
        platform: &dyn AbstractPlatform,
    ) -> Result<Value, ConversionError> {
        self.get()?.convert_to_database_value(value, platform)
    }

    fn convert_to_php_value(
        &self,
        value: &Value,
        platform: &dyn AbstractPlatform,
    ) -> Result<Value, ConversionError> {
        self.get()?.convert_to_php_value(value, platform)
    }

    fn get_sql_declaration(
        &self,
        column: &PhpArray,
        platform: &dyn AbstractPlatform,
    ) -> Result<PhpString, Exception> {
        self.get()
            .map_err(|e| Exception::new(UNRESOLVED_TYPE, e.message))?
            .get_sql_declaration(column, platform)
    }

    fn get_binding_type(&self) -> ParameterType {
        self.try_get()
            .map_or(ParameterType::String, |type_| type_.get_binding_type())
    }

    fn convert_to_database_value_sql(
        &self,
        sql_expr: &[u8],
        platform: &dyn AbstractPlatform,
    ) -> PhpString {
        self.try_get().map_or_else(
            || PhpString::from(sql_expr),
            |type_| type_.convert_to_database_value_sql(sql_expr, platform),
        )
    }

    fn convert_to_php_value_sql(
        &self,
        sql_expr: &[u8],
        platform: &dyn AbstractPlatform,
    ) -> PhpString {
        self.try_get().map_or_else(
            || PhpString::from(sql_expr),
            |type_| type_.convert_to_php_value_sql(sql_expr, platform),
        )
    }

    fn get_mapped_database_types(&self, platform: &dyn AbstractPlatform) -> Vec<PhpString> {
        self.try_get()
            .map_or_else(Vec::new, |type_| type_.get_mapped_database_types(platform))
    }

    fn php_mapping_type(&self) -> Option<PhpMappingType> {
        self.try_get().and_then(|type_| type_.php_mapping_type())
    }
}

/// The class of the exception `getSQLDeclaration()` throws for a
/// [`DeferredType`] the container cannot give.
const UNRESOLVED_TYPE: &str = "Symfony\\Component\\DependencyInjection\\Exception\\LogicException";

/// `final class ConnectionFactory`.
pub struct ConnectionFactory {
    /// `$types`, until `initializeTypes()` registered them.
    types: Mutex<Option<Arc<ServiceLocator>>>,
    dsn_parser: DsnParser,
}

impl fmt::Debug for ConnectionFactory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ConnectionFactory").finish_non_exhaustive()
    }
}

impl ConnectionFactory {
    /// `new ConnectionFactory($types, $dsnParser)`.
    #[must_use]
    pub fn new(types: Option<Arc<ServiceLocator>>, dsn_parser: Option<DsnParser>) -> Self {
        Self {
            types: Mutex::new(types),
            dsn_parser: dsn_parser.unwrap_or_else(|| DsnParser::new(DEFAULT_SCHEME_MAP.to_vec())),
        }
    }

    /// `initializeTypes()`: registers the types built by the container in
    /// the global type registry.
    ///
    /// The types are registered as instances, so they keep the
    /// dependencies injected by the container. They are registered
    /// globally too, because Doctrine ORM before 3.8 resolves them through
    /// the global registry instead of the type provider of the connection.
    fn initialize_types(&self) -> Result<(), Thrown> {
        let Some(locator) = lock(&self.types).take() else {
            return Ok(());
        };

        // A default Configuration exposes the global type registry as its type provider.
        // Reading it that way does not trigger the deprecation of Type::getTypeRegistry().
        let provider = Configuration::new().get_type_provider();
        let Some(registry) = provider.as_type_registry() else {
            return Err(Thrown::new(
                "AssertionError",
                "assert($registry instanceof TypeRegistry)",
                1,
            ));
        };

        for (type_name, definition) in locator.get_provided_services() {
            let class = definition.trim_start_matches('?');
            let dbal_type = TypeArgument::Instance(registered_type(&locator, &type_name, class)?);

            let registered = if registry.has(&type_name) {
                registry.override_type(&type_name, dbal_type)
            } else {
                match registry.register(&type_name, dbal_type.clone()) {
                    // Another thread registered the name after has().
                    Err(TypesException::TypesAlreadyExists(_)) => {
                        registry.override_type(&type_name, dbal_type)
                    }
                    registered => registered,
                }
            };
            registered.map_err(|e| Thrown::new(e.class(), e.message(), 0))?;
        }
        Ok(())
    }

    /// `createConnection($params, $config, $mappingTypes)`.
    pub fn create_connection(
        &self,
        params: PhpArray,
        config: Option<Configuration>,
        mapping_types: &PhpArray,
    ) -> Result<Connection, Thrown> {
        self.initialize_types()?;

        let mut params = self.parse_database_url(params)?;

        // URL support for PrimaryReplicaConnection
        if let Some(Value::Array(primary)) = get(&params, "primary") {
            let primary = self.parse_database_url(primary.clone())?;
            params.insert("primary", Value::Array(primary));
        }
        if let Some(Value::Array(replicas)) = get(&params, "replica") {
            let mut parsed = PhpArray::new();
            for (key, replica) in replicas.iter() {
                let replica = match replica {
                    Value::Array(replica) => {
                        Value::Array(self.parse_database_url(replica.clone())?)
                    }
                    other => other.clone(),
                };
                parsed.insert(key.clone(), replica);
            }
            params.insert("replica", Value::Array(parsed));
        }

        let connection = if get(&params, "pdo").is_none()
            && (get(&params, "charset").is_none() || get(&params, "dbname_suffix").is_some())
        {
            let mut wrapper_class = None;
            if let Some(class) = get(&params, "wrapperClass") {
                let class = class.to_php_string().unwrap_or_default();
                if !is_subclass_of_connection(class.as_bytes()) {
                    return Err(Thrown::new(
                        "Doctrine\\DBAL\\Exception\\InvalidWrapperClass",
                        format!(
                            "The given wrapper class {} has to be a subtype of \\Doctrine\\DBAL\\Connection.",
                            class.to_string_lossy()
                        ),
                        0,
                    ));
                }
                wrapper_class = Some(class);
                // `$params['wrapperClass'] = null`: DBAL's `isset()` sees no
                // wrapper class (the DBAL port reads a null one as a class).
                params.remove(&Key::from("wrapperClass"));
            }

            let connection = DriverManager::get_connection(params, config.clone())
                .map_err(|e| dbal_error(&e))?;
            let mut params = add_database_suffix(connection.get_params().clone());
            let driver = Arc::clone(connection.get_driver());

            if get(&params, "charset").is_none() {
                let version = server_version(&params);
                let provider = StaticServerVersionProvider::new(version);
                let platform = run_now(async {
                    driver
                        .get_database_platform(&provider)
                        .await
                        .map_err(|e| dbal_error(&e))
                })?;
                if is_mysql(platform.class()) {
                    params.insert("charset", Value::from("utf8mb4"));
                    let mut options = match get(&params, "defaultTableOptions") {
                        Some(Value::Array(options)) => options.clone(),
                        _ => PhpArray::new(),
                    };
                    if options.get(&Key::from("collation")).is_none() {
                        options.insert("collation", Value::from("utf8mb4_unicode_ci"));
                    }
                    params.insert("defaultTableOptions", Value::Array(options));
                } else {
                    params.insert("charset", Value::from("utf8"));
                }
            }

            let wrapper_class = wrapper_class.map_or_else(
                || PhpString::from(CONNECTION),
                |class| {
                    params.insert("wrapperClass", Value::String(class.clone()));
                    class
                },
            );

            new_connection(wrapper_class.as_bytes(), params, driver, config)
                .map_err(|e| dbal_error(&e))?
        } else {
            DriverManager::get_connection(params, config).map_err(|e| dbal_error(&e))?
        };

        if !mapping_types.is_empty() {
            let platform = database_platform(&connection)?;
            for (db_type, doctrine_type) in mapping_types.iter() {
                let db_type = String::from_utf8_lossy(&db_type.bytes()).into_owned();
                let doctrine_type = doctrine_type.to_php_string().unwrap_or_default();
                platform
                    .register_doctrine_type_mapping_dyn(&db_type, &doctrine_type.to_string_lossy())
                    .map_err(|e| dbal_error(&e))?;
            }
        }

        Ok(connection)
    }

    fn parse_database_url(&self, mut params: PhpArray) -> Result<PhpArray, Thrown> {
        let Some(url) = get(&params, "url").cloned() else {
            return Ok(params);
        };
        let url = url.to_php_string().unwrap_or_default();

        let parsed = self.dsn_parser.parse(url.as_bytes()).map_err(|e| {
            if e.class().ends_with("MalformedDsnException") {
                Thrown::new(e.class(), "Malformed parameter \"url\".", 0)
            } else {
                dbal_error(&e)
            }
        })?;

        if get(&parsed, "driver").is_some() {
            // The requested driver from the URL scheme takes precedence
            // over the default custom driver from the connection parameters
            // (if any).
            params.remove(&Key::from("driverClass"));
        }

        // array_merge($params, $parsedParams)
        for (key, value) in parsed.iter() {
            match key {
                Key::Int(_) => {
                    // DsnParser gives string keys only: no next index
                    // runs out here.
                    let _ = params.push(value.clone());
                }
                Key::Str(_) => {
                    params.insert(key.clone(), value.clone());
                }
            }
        }

        // If a schemeless connection URL is given, we require a default
        // driver or default custom driver as connection parameter.
        if get(&params, "driverClass").is_none() && get(&params, "driver").is_none() {
            return Err(Thrown::new(
                "Doctrine\\DBAL\\Exception\\DriverRequired",
                format!(
                    "The options 'driver' or 'driverClass' are mandatory if a connection URL without scheme is given to DriverManager::getConnection(). Given URL \"{}\".",
                    url.to_string_lossy()
                ),
                0,
            ));
        }

        params.remove(&Key::from("url"));
        Ok(params)
    }
}

/// `$params['serverVersion'] ?? $params['primary']['serverVersion'] ?? ''`.
/// `is_subclass_of($class, Connection::class)`: a class that extends
/// `Connection` (`PrimaryReadReplicaConnection` or a registered wrapper
/// class), not `Connection` itself.
fn is_subclass_of_connection(class: &[u8]) -> bool {
    let class = class.strip_prefix(b"\\").unwrap_or(class);
    is_connection_class(class) && !class.eq_ignore_ascii_case(CONNECTION.as_bytes())
}

fn server_version(params: &PhpArray) -> String {
    let version = get(params, "serverVersion")
        .cloned()
        .or_else(|| match get(params, "primary") {
            Some(Value::Array(primary)) => get(primary, "serverVersion").cloned(),
            _ => None,
        });
    version
        .and_then(|v| v.to_php_string())
        .map_or_default(|s| s.to_string_lossy().into_owned())
}

/// `$platform instanceof AbstractMySQLPlatform`.
fn is_mysql(class: &str) -> bool {
    let name = class.rsplit('\\').next().unwrap_or(class);
    name.starts_with("MySQL") || name.starts_with("MariaDB") || name == "AbstractMySQLPlatform"
}

/// `addDatabaseSuffix()`.
fn add_database_suffix(mut params: PhpArray) -> PhpArray {
    fn suffixed(params: &mut PhpArray) {
        let (Some(dbname), Some(suffix)) = (get(params, "dbname"), get(params, "dbname_suffix"))
        else {
            return;
        };
        let mut name = dbname
            .to_php_string()
            .unwrap_or_default()
            .as_bytes()
            .to_vec();
        name.extend_from_slice(suffix.to_php_string().unwrap_or_default().as_bytes());
        params.insert("dbname", Value::String(PhpString::from(name)));
    }

    suffixed(&mut params);
    if let Some(Value::Array(replicas)) = params.get(&Key::from("replica")).cloned() {
        let mut out = PhpArray::new();
        for (key, replica) in replicas.iter() {
            let replica = match replica {
                Value::Array(replica) => {
                    let mut replica = replica.clone();
                    suffixed(&mut replica);
                    Value::Array(replica)
                }
                other => other.clone(),
            };
            out.insert(key.clone(), replica);
        }
        params.insert("replica", Value::Array(out));
    }
    if let Some(Value::Array(primary)) = params.get(&Key::from("primary")).cloned() {
        let mut primary = primary;
        suffixed(&mut primary);
        params.insert("primary", Value::Array(primary));
    }
    params
}

/// A DBAL `Configuration` service: PHP's object, whose setters the
/// container calls before a connection is made with it.
pub type ConfigurationService = Mutex<Configuration>;

/// The `Doctrine\DBAL\Configuration` methods the container calls.
pub const CONFIGURATION_METHODS: &[Method<ConfigurationService>] = &[
    ("setAutoCommit", |config, args| {
        let auto_commit = args.first().is_some_and(Value::is_truthy);
        lock(config).set_auto_commit(auto_commit);
        Ok(Value::Null)
    }),
    ("setSchemaManagerFactory", |config, args| {
        let factory = args
            .first()
            .and_then(ServiceObject::<dyn SchemaManagerFactory>::of)
            .ok_or_else(|| {
                Thrown::new(
                    "TypeError",
                    "Doctrine\\DBAL\\Configuration::setSchemaManagerFactory(): Argument #1 ($schemaManagerFactory) must be of type Doctrine\\DBAL\\Schema\\SchemaManagerFactory",
                    0,
                )
            })?;
        lock(config).set_schema_manager_factory(factory);
        Ok(Value::Null)
    }),
    ("setSchemaAssetsFilter", |config, args| {
        let filter = args.first().cloned().unwrap_or_default();
        let filter: SchemaAssetsFilter = ServiceObject::<SchemaAssetsFilterManager>::of(&filter)
            .map_or_else(
                || -> SchemaAssetsFilter { Arc::from(schema_asset_filter(filter)) },
                |manager| Arc::new(move |asset_name: &str| manager.invoke(asset_name)),
            );
        lock(config).set_schema_assets_filter(filter);
        Ok(Value::Null)
    }),
    ("setTypeProvider", |config, args| {
        let provider = args
            .first()
            .and_then(ServiceObject::<dyn TypeProvider>::of)
            .ok_or_else(|| {
                Thrown::new(
                    "TypeError",
                    "Doctrine\\DBAL\\Configuration::setTypeProvider(): Argument #1 ($typeProvider) must be of type Doctrine\\DBAL\\Types\\TypeProvider",
                    0,
                )
            })?;
        lock(config).set_type_provider(provider);
        Ok(Value::Null)
    }),
    ("setMiddlewares", |config, args| {
        let Some(Value::Array(middlewares)) = args.first() else {
            return Err(Thrown::new(
                "TypeError",
                "Doctrine\\DBAL\\Configuration::setMiddlewares(): Argument #1 ($middlewares) must be of type array",
                0,
            ));
        };
        let mut list = Vec::new();
        for middleware in middlewares.values() {
            let middleware =
                ServiceObject::<MiddlewareService>::of(middleware).ok_or_else(|| {
                    Thrown::new(
                        "TypeError",
                        format!(
                            "A middleware must be a Doctrine\\DBAL\\Driver\\Middleware, {} given",
                            middleware.debug_type()
                        ),
                        0,
                    )
                })?;
            let middleware: Arc<dyn Middleware> = middleware;
            list.push(middleware);
        }
        lock(config).set_middlewares(list);
        Ok(Value::Null)
    }),
];

/// A schema asset filter callable (`callable(string): bool`).
///
/// An object's `__invoke($assetName)`, whose result `=== false` drops the
/// asset. Rust: a filter that throws, or that is not callable, drops it
/// too (the DBAL port's filters cannot throw).
pub fn schema_asset_filter(callable: Value) -> SchemaAssetFilter {
    Box::new(move |asset_name| {
        let result = callable
            .as_object()
            .and_then(|object| object.call_method("__invoke", &[Value::from(asset_name)]));
        matches!(result, Some(Ok(value)) if !matches!(value, Value::Bool(false)))
    })
}

/// `new DefaultSchemaManagerFactory()`.
pub fn default_schema_manager_factory() -> Arc<dyn SchemaManagerFactory> {
    Arc::new(DefaultSchemaManagerFactory)
}

/// The connection expiries (`ArrayObject`): connection name =>
/// timestamp.
pub type ConnectionExpiries = Mutex<Vec<(String, i64)>>;

fn time() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_secs()).ok())
        .unwrap_or_default()
}

/// `IdleConnectionMiddleware` (with its connection name set).
pub struct IdleConnectionMiddleware {
    connection_expiries: Arc<ConnectionExpiries>,
    ttl_by_connection: Vec<(String, i64)>,
    connection_name: Mutex<Option<String>>,
}

impl IdleConnectionMiddleware {
    /// `new IdleConnectionMiddleware($connectionExpiries, $ttlByConnection)`.
    #[must_use]
    pub const fn new(
        connection_expiries: Arc<ConnectionExpiries>,
        ttl_by_connection: Vec<(String, i64)>,
    ) -> Self {
        Self {
            connection_expiries,
            ttl_by_connection,
            connection_name: Mutex::new(None),
        }
    }

    /// `setConnectionName($name)`.
    pub fn set_connection_name(&self, name: &str) {
        *lock(&self.connection_name) = Some(name.to_owned());
    }
}

impl Middleware for IdleConnectionMiddleware {
    fn wrap(&self, driver: Arc<dyn Driver>) -> Arc<dyn Driver> {
        let name = lock(&self.connection_name).clone().unwrap_or_default();
        let ttl = self
            .ttl_by_connection
            .iter()
            .find(|(n, _)| *n == name)
            .map_or(0, |(_, ttl)| *ttl);
        Arc::new(IdleConnectionDriver {
            parent: AbstractDriverMiddleware::new(driver),
            connection_expiries: Arc::clone(&self.connection_expiries),
            ttl,
            connection_name: name,
        })
    }
}

/// `Symfony\Bridge\Doctrine\Middleware\IdleConnection\Driver`.
struct IdleConnectionDriver {
    parent: AbstractDriverMiddleware,
    connection_expiries: Arc<ConnectionExpiries>,
    ttl: i64,
    connection_name: String,
}

impl Driver for IdleConnectionDriver {
    fn class(&self) -> &'static str {
        "Symfony\\Bridge\\Doctrine\\Middleware\\IdleConnection\\Driver"
    }

    fn connect<'a>(
        &'a self,
        params: &'a PhpArray,
    ) -> BoxFuture<'a, Result<Arc<dyn DriverConnection>, Exception>> {
        Box::pin(async move {
            let timestamp = time();
            let connection = self.parent.connect(params).await?;
            let mut expiries = lock(&self.connection_expiries);
            let expiry = timestamp + self.ttl;
            if let Some(entry) = expiries
                .iter_mut()
                .find(|(n, _)| *n == self.connection_name)
            {
                entry.1 = expiry;
            } else {
                expiries.push((self.connection_name.clone(), expiry));
            }
            drop(expiries);
            Ok(connection)
        })
    }

    fn get_database_platform<'a>(
        &'a self,
        version_provider: &'a dyn php2rs_doctrine_dbal::ServerVersionProvider,
    ) -> BoxFuture<'a, Result<PlatformBox, Exception>> {
        self.parent.get_database_platform(version_provider)
    }

    fn get_exception_converter(&self) -> Arc<dyn ExceptionConverter> {
        self.parent.get_exception_converter()
    }
}

/// `Symfony\Bridge\Doctrine\Middleware\IdleConnection\Listener`.
pub struct IdleConnectionListener {
    connection_expiries: Arc<ConnectionExpiries>,
    container: Arc<dyn ContainerProtected>,
}

impl fmt::Debug for IdleConnectionListener {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IdleConnectionListener")
            .finish_non_exhaustive()
    }
}

/// `Symfony\Bridge\Doctrine\Middleware\IdleConnection\Listener`.
pub const IDLE_CONNECTION_LISTENER: &str =
    "Symfony\\Bridge\\Doctrine\\Middleware\\IdleConnection\\Listener";

impl IdleConnectionListener {
    /// `new Listener($connectionExpiries, $container)`.
    pub fn new(
        connection_expiries: Arc<ConnectionExpiries>,
        container: Arc<dyn ContainerProtected>,
    ) -> Self {
        Self {
            connection_expiries,
            container,
        }
    }

    /// `onKernelRequest($event)`.
    pub fn on_kernel_request(&self, event: &RequestEvent) {
        if !event.is_main_request() {
            return;
        }
        let timestamp = time();

        // iterate over a copy: removing the current key would make the
        // iterator skip the next one
        let copy = lock(&self.connection_expiries).clone();
        for (name, expiry) in copy {
            if timestamp >= expiry {
                // unset before so that we won't retry in case of any failure
                lock(&self.connection_expiries).retain(|(n, _)| *n != name);

                // ignore exceptions to remain fail-safe
                if let Ok(Some(connection)) = self.container.get(
                    &format!("doctrine.dbal.{name}_connection"),
                    InvalidBehavior::Exception,
                ) && let Some(connection) = ServiceObject::<ConnectionService>::of(&connection)
                {
                    connection.close();
                }
            }
        }
    }
}

impl Callable for IdleConnectionListener {
    fn class(&self) -> &'static str {
        IDLE_CONNECTION_LISTENER
    }

    fn call(
        &self,
        method: &str,
        event: &mut dyn EventObject,
        _event_name: &str,
        _dispatcher: &dyn EventDispatcherInterface,
    ) -> Result<(), symfony_event_dispatcher::Throwable> {
        match method {
            "onKernelRequest" => {
                if let Some(event) = event.downcast_ref::<RequestEvent>() {
                    self.on_kernel_request(event);
                }
                Ok(())
            }
            other => Err(UndefinedMethod::error(IDLE_CONNECTION_LISTENER, other)),
        }
    }
}

impl EventSubscriber for IdleConnectionListener {
    fn subscribed_events(&self) -> Vec<(&'static str, Subscription)> {
        // before session listeners since they could use the DB
        vec![(
            "kernel.request",
            Subscription::Prioritized("onKernelRequest", 192),
        )]
    }
}

/// A middleware service: the container calls `setConnectionName()` on
/// the bundle's middlewares.
pub enum MiddlewareService {
    /// `Doctrine\\DBAL\\Logging\\Middleware`, or another middleware.
    Other(Arc<dyn Middleware>),
    /// `Doctrine\\Bundle\\DoctrineBundle\\Middleware\\DebugMiddleware`.
    Debug(DebugMiddleware),
    /// `Doctrine\\Bundle\\DoctrineBundle\\Middleware\\IdleConnectionMiddleware`.
    Idle(IdleConnectionMiddleware),
}

impl fmt::Debug for MiddlewareService {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Other(_) => "Other",
            Self::Debug(_) => "Debug",
            Self::Idle(_) => "Idle",
        })
    }
}

impl Middleware for MiddlewareService {
    fn wrap(&self, driver: Arc<dyn Driver>) -> Arc<dyn Driver> {
        match self {
            Self::Other(middleware) => middleware.wrap(driver),
            Self::Debug(middleware) => middleware.wrap(driver),
            Self::Idle(middleware) => middleware.wrap(driver),
        }
    }
}

/// The interfaces of a middleware service.
pub const MIDDLEWARE_INTERFACES: &[&str] = &["Doctrine\\DBAL\\Driver\\Middleware"];

/// The `setConnectionName()` method of the bundle's middlewares.
pub const MIDDLEWARE_METHODS: &[Method<MiddlewareService>] = &[(
    "setConnectionName",
    |middleware, args| {
        let name = args
            .first()
            .and_then(Value::to_php_string)
            .map_or_default(|name| name.to_string_lossy().into_owned());
        match middleware {
            MiddlewareService::Debug(m) => m.set_connection_name(&name),
            MiddlewareService::Idle(m) => m.set_connection_name(&name),
            MiddlewareService::Other(_) => {
                return Err(Thrown::new(
                    "Error",
                    "Call to undefined method Doctrine\\DBAL\\Logging\\Middleware::setConnectionName()",
                    0,
                ));
            }
        }
        Ok(Value::Null)
    },
)];

//! Constructors of `config/messenger.php`'s services (feature
//! `messenger`).
//!
//! They are the bridge's middleware and worker subscriber, the Doctrine
//! transport's factory and its PostgreSQL listener, the Doctrine inbox,
//! and the schema listeners that add the tables of the transports and the
//! inboxes.
//!
//! Upstream: none

#![expect(
    clippy::disallowed_types,
    reason = "services are shared by the container and the services that get them (Arc), as PHP shares objects"
)]

use std::any::Any;
use std::sync::Arc;

use php2rs_compatibility_tools::value::ops::to_float;
use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_dbal::Connection;
use php2rs_doctrine_dbal::schema::Schema;
use php2rs_doctrine_persistence::ManagerRegistry;
use symfony_clock::object::clock_of;
use symfony_dependency_injection::class_metadata::{ClassMetadata, ClassRegistry, MethodMetadata};
use symfony_dependency_injection::logger_object::logger_of;
use symfony_doctrine_bridge::messenger::{
    DoctrineClearEntityManagerWorkerSubscriber, DoctrineCloseConnectionMiddleware,
    DoctrineOpenTransactionLoggerMiddleware, DoctrinePingConnectionMiddleware,
    DoctrineTransactionMiddleware, EntityManagers, OrmEntityManagers,
};
use symfony_doctrine_bridge::schema_listener::{
    IsSameDatabaseChecker, MessengerInboxDoctrineSchemaListener,
    MessengerTransportDoctrineSchemaListener, SchemaConfigurable, SchemaConfigurator,
};
use symfony_doctrine_messenger::event_listener::PostgreSqlNotifyOnIdleListener;
use symfony_doctrine_messenger::inbox::DoctrineInbox;
use symfony_doctrine_messenger::transport::connection::ExecuteStatement;
use symfony_doctrine_messenger::transport::doctrine_transport_factory::NotifyOnIdleListener;
use symfony_doctrine_messenger::transport::{
    ConnectionRegistry, DbalConnection, DoctrineTransport, DoctrineTransportFactory,
};
use symfony_event_dispatcher::EventSubscriber;
use symfony_event_dispatcher::dependency_injection::{CallableObject, callable_of};
use symfony_messenger::dependency_injection::services::{
    MiddlewareObject, TransportFactoryObject, TransportObject, inbox_of, inbox_value,
};
use symfony_messenger::event::{
    WorkerMessageFailedEvent, WorkerMessageHandledEvent, WorkerRunningEvent, WorkerStartedEvent,
};
use symfony_messenger::exception;
use symfony_messenger::inbox::InboxInterface;
use symfony_messenger::middleware::MiddlewareInterface;

use super::object::ServiceObject;
use super::registry::registry_of;
use super::{
    EVENT_SUBSCRIBER_INTERFACE, Result, StdResult, add, argument, dbal, int, required,
    schema_listeners, string, type_error,
};

/// The `$managerRegistry` argument.
fn manager_registry(arguments: &PhpArray, class: &str) -> Result<Arc<dyn ManagerRegistry>> {
    required(
        arguments,
        class,
        0,
        "managerRegistry",
        "Doctrine\\Persistence\\ManagerRegistry",
        registry_of,
    )
}

/// The `$managerRegistry` and `?string $entityManagerName` arguments of a
/// middleware.
fn middleware_arguments(
    arguments: &PhpArray,
    class: &str,
) -> Result<(Arc<dyn EntityManagers>, Option<String>)> {
    let managers = Arc::new(OrmEntityManagers(manager_registry(arguments, class)?));
    let name = argument(arguments, 1, "entityManagerName");
    Ok((managers, (!name.is_null()).then(|| string(&name))))
}

/// An argument that may be `null`.
fn optional<T: ?Sized>(
    arguments: &PhpArray,
    class: &str,
    position: i64,
    name: &str,
    type_name: &str,
    of: impl Fn(&Value) -> Option<Arc<T>>,
) -> Result<Option<Arc<T>>> {
    let value = argument(arguments, position, name);
    if value.is_null() {
        return Ok(None);
    }
    of(&value)
        .map(Some)
        .ok_or_else(|| type_error(class, position, name, &format!("?{type_name}"), &value))
}

/// `new $class($managerRegistry, $entityManagerName)`.
type NewMiddleware = fn(Arc<dyn EntityManagers>, Option<&str>) -> Arc<dyn MiddlewareInterface>;

fn register_middleware(registry: &mut ClassRegistry) {
    let middleware: [(&'static str, NewMiddleware); 3] = [
        (DoctrineTransactionMiddleware::CLASS, |managers, name| {
            Arc::new(DoctrineTransactionMiddleware::new(managers, name))
        }),
        (DoctrinePingConnectionMiddleware::CLASS, |managers, name| {
            Arc::new(DoctrinePingConnectionMiddleware::new(managers, name))
        }),
        (
            DoctrineCloseConnectionMiddleware::CLASS,
            |managers, name| Arc::new(DoctrineCloseConnectionMiddleware::new(managers, name)),
        ),
    ];
    for (class, new) in middleware {
        add(registry, class, move |arguments| {
            let (managers, name) = middleware_arguments(arguments, class)?;
            Ok(MiddlewareObject::value(
                class,
                new(managers, name.as_deref()),
            ))
        });
    }
    add(
        registry,
        DoctrineOpenTransactionLoggerMiddleware::CLASS,
        |arguments| {
            let class = DoctrineOpenTransactionLoggerMiddleware::CLASS;
            let (managers, name) = middleware_arguments(arguments, class)?;
            let logger = optional(
                arguments,
                class,
                2,
                "logger",
                "Psr\\Log\\LoggerInterface",
                logger_of,
            )?;
            Ok(MiddlewareObject::value(
                class,
                Arc::new(DoctrineOpenTransactionLoggerMiddleware::new(
                    managers,
                    name.as_deref(),
                    logger,
                )),
            ))
        },
    );
}

/// The registry's DBAL connections, as the transport factory asks for them.
struct Connections(Arc<dyn ManagerRegistry>);

impl ConnectionRegistry for Connections {
    fn get_connection(&self, name: &str) -> exception::Result<Arc<dyn DbalConnection>> {
        let connection = self
            .0
            .get_connection(Some(name))
            .map_err(|e| Arc::new(e) as exception::Throwable)?;
        connection
            .downcast::<dbal::ConnectionService>()
            .map(|connection| connection as Arc<dyn DbalConnection>)
            .map_err(|_| {
                Arc::new(Thrown::new(
                    "TypeError",
                    format!("The connection \"{name}\" is not a {}", dbal::CONNECTION),
                    0,
                )) as exception::Throwable
            })
    }
}

/// The listener a `PostgreSqlNotifyOnIdleListener` service holds.
fn notify_on_idle_listener_of(value: &Value) -> Option<Arc<dyn NotifyOnIdleListener>> {
    let object: Arc<dyn Any + Send + Sync> = callable_of(value)?;
    let listener = object.downcast::<PostgreSqlNotifyOnIdleListener>().ok()?;
    Some(listener)
}

fn subscriber(subscriber: Arc<dyn EventSubscriber>) -> Value {
    CallableObject::subscriber(subscriber)
        .with_interfaces(&[EVENT_SUBSCRIBER_INTERFACE])
        .into_value()
}

/// A `DoctrineTransport` as the bridge's schema listener takes it.
struct TransportTable(Arc<DoctrineTransport>);

/// Runs `configure`, a `configureSchema()` of symfony/doctrine-messenger,
/// with the `$isSameDatabase` of `checker`.
fn with_checker(
    checker: &IsSameDatabaseChecker,
    configure: impl FnOnce(&mut dyn FnMut(&ExecuteStatement<'_>) -> bool) -> exception::Result<Schema>,
) -> StdResult<Schema, Thrown> {
    // What the checker throws leaves configureSchema(), as in PHP.
    let mut failure = None;
    let schema = configure(&mut |exec| {
        checker.check(exec).unwrap_or_else(|thrown| {
            failure.get_or_insert(thrown);
            false
        })
    })
    .map_err(|e| exception::to_thrown(&e));
    failure.map_or(schema, Err)
}

impl SchemaConfigurator for TransportTable {
    fn configure_schema(
        &self,
        schema: Schema,
        connection: &Arc<Connection>,
        is_same_database: &IsSameDatabaseChecker,
    ) -> StdResult<Schema, Thrown> {
        with_checker(is_same_database, |check| {
            self.0.configure_schema(schema, &**connection, check)
        })
    }
}

impl SchemaConfigurable for TransportTable {
    fn schema_configurator(&self) -> Option<&dyn SchemaConfigurator> {
        Some(self)
    }
}

/// The table of a transport service that is a `DoctrineTransport`.
fn transport_table(value: &Value) -> StdResult<Option<Arc<dyn SchemaConfigurable>>, Thrown> {
    let Some(transport) = value
        .as_object()
        .and_then(|object| object.downcast_ref::<TransportObject>())
    else {
        return Ok(None);
    };
    let transport: Arc<dyn Any + Send + Sync> = transport.transport()?;
    Ok(transport
        .downcast::<DoctrineTransport>()
        .ok()
        .map(|transport| Arc::new(TransportTable(transport)) as Arc<dyn SchemaConfigurable>))
}

/// An inbox as the bridge's schema listener takes it.
struct InboxTable(Arc<dyn InboxInterface>);

impl InboxTable {
    /// `$inbox instanceof DoctrineInbox`.
    fn doctrine_inbox(&self) -> Option<&DoctrineInbox> {
        self.0.as_any()?.downcast_ref()
    }
}

impl SchemaConfigurator for InboxTable {
    fn configure_schema(
        &self,
        schema: Schema,
        connection: &Arc<Connection>,
        is_same_database: &IsSameDatabaseChecker,
    ) -> StdResult<Schema, Thrown> {
        let Some(inbox) = self.doctrine_inbox() else {
            return Ok(schema);
        };
        with_checker(is_same_database, |check| {
            inbox.configure_schema(schema, &**connection, check)
        })
    }
}

impl SchemaConfigurable for InboxTable {
    fn schema_configurator(&self) -> Option<&dyn SchemaConfigurator> {
        self.doctrine_inbox().map(|_| self as _)
    }
}

/// The table of an inbox service that is a `DoctrineInbox`.
#[expect(clippy::unnecessary_wraps, reason = "the shape every listener shares")]
fn inbox_table(value: &Value) -> StdResult<Option<Arc<dyn SchemaConfigurable>>, Thrown> {
    Ok(inbox_of(value).map(|inbox| Arc::new(InboxTable(inbox)) as Arc<dyn SchemaConfigurable>))
}

/// Declares the inbox of `framework.messenger`'s `inbox` option and the
/// schema listener that adds its table.
fn register_inbox(registry: &mut ClassRegistry) {
    add(registry, DoctrineInbox::CLASS, |arguments| {
        let class = DoctrineInbox::CLASS;
        let connection = required(
            arguments,
            class,
            0,
            "connection",
            dbal::CONNECTION,
            ServiceObject::<dbal::ConnectionService>::of,
        )?;
        let table_name = match argument(arguments, 1, "tableName") {
            Value::Null => DoctrineInbox::TABLE_NAME.to_owned(),
            name => string(&name),
        };
        let gc_probability = match argument(arguments, 3, "gcProbability") {
            Value::Null => DoctrineInbox::GC_PROBABILITY,
            probability => to_float(&probability),
        };
        Ok(inbox_value(
            class,
            Arc::new(DoctrineInbox::new(
                connection,
                table_name,
                int(arguments, 2, "retention", DoctrineInbox::RETENTION),
                gc_probability,
            )),
        ))
    });
    schema_listeners::register(
        registry,
        MessengerInboxDoctrineSchemaListener::CLASS,
        "inboxes",
        inbox_table,
        |inboxes, event| {
            MessengerInboxDoctrineSchemaListener::new(inboxes).post_generate_schema(event)
        },
    );
}

/// Gives `class` its static `getSubscribedEvents()`, which
/// `RegisterListenersPass` calls while it builds the container.
fn add_subscribed_events(registry: &mut ClassRegistry, class: &str, events: PhpArray) {
    let metadata = registry
        .class(class)
        .map_or_else(|| ClassMetadata::class(class), |c| (*c).clone())
        .with_method(
            MethodMetadata::public("getSubscribedEvents")
                .with_static(true)
                .with_returns(Value::Array(events)),
        );
    registry.add_class(metadata);
}

/// Adds the constructors of the messenger services to `registry`.
pub fn register_classes(registry: &mut ClassRegistry) {
    register_middleware(registry);
    register_inbox(registry);
    add_subscribed_events(
        registry,
        DoctrineClearEntityManagerWorkerSubscriber::CLASS,
        php_array![
            WorkerMessageHandledEvent::CLASS => "onWorkerMessageHandled",
            WorkerMessageFailedEvent::CLASS => "onWorkerMessageFailed",
        ],
    );
    add_subscribed_events(
        registry,
        PostgreSqlNotifyOnIdleListener::CLASS,
        php_array![
            WorkerStartedEvent::CLASS => "onWorkerStarted",
            WorkerRunningEvent::CLASS => "onWorkerRunning",
        ],
    );
    add(
        registry,
        DoctrineClearEntityManagerWorkerSubscriber::CLASS,
        |arguments| {
            let class = DoctrineClearEntityManagerWorkerSubscriber::CLASS;
            Ok(subscriber(Arc::new(
                DoctrineClearEntityManagerWorkerSubscriber::new(manager_registry(
                    arguments, class,
                )?),
            )))
        },
    );
    add(
        registry,
        PostgreSqlNotifyOnIdleListener::CLASS,
        |arguments| {
            let class = PostgreSqlNotifyOnIdleListener::CLASS;
            let logger = optional(
                arguments,
                class,
                0,
                "logger",
                "Psr\\Log\\LoggerInterface",
                logger_of,
            )?;
            let clock = optional(
                arguments,
                class,
                1,
                "clock",
                "Psr\\Clock\\ClockInterface",
                clock_of,
            )?;
            Ok(subscriber(Arc::new(PostgreSqlNotifyOnIdleListener::new(
                logger,
                clock.map(|clock| clock as _),
            ))))
        },
    );
    add(registry, DoctrineTransportFactory::CLASS, |arguments| {
        let class = DoctrineTransportFactory::CLASS;
        let connections = required(
            arguments,
            class,
            0,
            "registry",
            "Doctrine\\Persistence\\ConnectionRegistry",
            registry_of,
        )?;
        let listener = optional(
            arguments,
            class,
            1,
            "notifyOnIdleListener",
            PostgreSqlNotifyOnIdleListener::CLASS,
            notify_on_idle_listener_of,
        )?;
        Ok(TransportFactoryObject::value(
            class,
            Arc::new(DoctrineTransportFactory::new(
                Arc::new(Connections(connections)),
                listener,
            )),
        ))
    });
    schema_listeners::register(
        registry,
        MessengerTransportDoctrineSchemaListener::CLASS,
        "transports",
        transport_table,
        |transports, event| {
            MessengerTransportDoctrineSchemaListener::new(transports).post_generate_schema(event)
        },
    );
}

//! Constructors of `config/messenger.php`'s services (feature
//! `messenger`).
//!
//! They are the bridge's middleware and worker subscriber, the Doctrine
//! transport's factory and its PostgreSQL listener, and the schema
//! listener that adds the transports' tables.
//!
//! Upstream: none

#![expect(
    clippy::disallowed_types,
    reason = "services are shared by the container and the services that get them (Arc), as PHP shares objects"
)]

use std::any::Any;
use std::sync::Arc;

use php_value::{PhpArray, Thrown, Value, php_array};
use php2rust_doctrine_dbal::Connection;
use php2rust_doctrine_dbal::schema::Schema;
use php2rust_doctrine_event_manager::{EventArgs, EventListener, ListenerError, undefined_method};
use php2rust_doctrine_orm::tools::event::GenerateSchemaEventArgs;
use php2rust_doctrine_persistence::ManagerRegistry;
use symfony_clock::object::clock_of;
use symfony_dependency_injection::argument::rewindable_generator::RewindableGenerator;
use symfony_dependency_injection::class_metadata::{ClassMetadata, ClassRegistry, MethodMetadata};
use symfony_dependency_injection::logger_object::logger_of;
use symfony_doctrine_bridge::messenger::{
    DoctrineClearEntityManagerWorkerSubscriber, DoctrineCloseConnectionMiddleware,
    DoctrineOpenTransactionLoggerMiddleware, DoctrinePingConnectionMiddleware,
    DoctrineTransactionMiddleware, EntityManagers, OrmEntityManagers,
};
use symfony_doctrine_bridge::schema_listener::{
    IsSameDatabaseChecker, MessengerTransportDoctrineSchemaListener, SchemaConfigurable,
    SchemaConfigurator,
};
use symfony_doctrine_messenger::event_listener::PostgreSqlNotifyOnIdleListener;
use symfony_doctrine_messenger::transport::doctrine_transport_factory::NotifyOnIdleListener;
use symfony_doctrine_messenger::transport::{
    ConnectionRegistry, DbalConnection, DoctrineTransport, DoctrineTransportFactory,
};
use symfony_event_dispatcher::EventSubscriber;
use symfony_event_dispatcher::dependency_injection::{CallableObject, callable_of};
use symfony_http_kernel::services::arc_of;
use symfony_messenger::dependency_injection::services::{
    MiddlewareObject, TransportFactoryObject, TransportObject,
};
use symfony_messenger::event::{
    WorkerMessageFailedEvent, WorkerMessageHandledEvent, WorkerRunningEvent, WorkerStartedEvent,
};
use symfony_messenger::exception;
use symfony_messenger::middleware::MiddlewareInterface;

use super::orm::ListenerObject;
use super::registry::registry_of;
use super::{
    EVENT_SUBSCRIBER_INTERFACE, Result, StdResult, add, argument, dbal, required, string,
    type_error,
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

impl SchemaConfigurator for TransportTable {
    fn configure_schema(
        &self,
        schema: Schema,
        connection: &Arc<Connection>,
        is_same_database: &IsSameDatabaseChecker,
    ) -> StdResult<Schema, Thrown> {
        // What the checker throws leaves configureSchema(), as in PHP.
        let mut failure = None;
        let schema = self
            .0
            .configure_schema(schema, &**connection, &mut |exec| {
                is_same_database.check(exec).unwrap_or_else(|thrown| {
                    failure.get_or_insert(thrown);
                    false
                })
            })
            .map_err(|e| exception::to_thrown(&e));
        failure.map_or(schema, Err)
    }
}

impl SchemaConfigurable for TransportTable {
    fn schema_configurator(&self) -> Option<&dyn SchemaConfigurator> {
        Some(self)
    }
}

/// `MessengerTransportDoctrineSchemaListener` over the container's
/// `iterable $transports`, whose transports are made when the event asks
/// for them.
struct TransportSchemaListener(Value);

impl TransportSchemaListener {
    const CLASS: &'static str = MessengerTransportDoctrineSchemaListener::CLASS;

    /// The transports that are a `DoctrineTransport`.
    fn transports(&self) -> StdResult<Vec<Arc<dyn SchemaConfigurable>>, Thrown> {
        let values = match &self.0 {
            Value::Array(transports) => transports.values().cloned().collect(),
            transports => arc_of::<RewindableGenerator>(transports)
                .map_or_else(
                    || Ok(Vec::new()),
                    |transports| {
                        transports
                            .get_iterator()
                            .map(|transport| transport.map(|(_, value)| value))
                            .collect::<Result<Vec<_>>>()
                    },
                )
                .map_err(|e| Thrown::new(e.class(), e.message(), e.code()))?,
        };
        let mut transports: Vec<Arc<dyn SchemaConfigurable>> = Vec::new();
        for value in &values {
            let Some(transport) = value
                .as_object()
                .and_then(|object| object.downcast_ref::<TransportObject>())
            else {
                continue;
            };
            let transport: Arc<dyn Any + Send + Sync> = transport.transport()?;
            if let Ok(transport) = transport.downcast::<DoctrineTransport>() {
                transports.push(Arc::new(TransportTable(transport)));
            }
        }
        Ok(transports)
    }
}

impl EventListener for TransportSchemaListener {
    fn call(&self, event_name: &str, args: &dyn EventArgs) -> StdResult<(), ListenerError> {
        if event_name != "postGenerateSchema" {
            return Err(undefined_method(Self::CLASS, event_name));
        }
        let Some(args) = (args as &dyn Any).downcast_ref::<GenerateSchemaEventArgs>() else {
            return Ok(());
        };
        self.transports()
            .and_then(|transports| {
                MessengerTransportDoctrineSchemaListener::new(transports).post_generate_schema(args)
            })
            .map_err(|e| Box::new(e) as ListenerError)
    }

    fn class(&self) -> &'static str {
        Self::CLASS
    }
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
    add(registry, TransportSchemaListener::CLASS, |arguments| {
        let transports = argument(arguments, 0, "transports");
        if transports.as_array().is_none() && arc_of::<RewindableGenerator>(&transports).is_none() {
            return Err(type_error(
                TransportSchemaListener::CLASS,
                0,
                "transports",
                "iterable",
                &transports,
            ));
        }
        let listener: Arc<dyn EventListener> = Arc::new(TransportSchemaListener(transports));
        Ok(ListenerObject::value(
            TransportSchemaListener::CLASS,
            &[],
            listener,
        ))
    });
}

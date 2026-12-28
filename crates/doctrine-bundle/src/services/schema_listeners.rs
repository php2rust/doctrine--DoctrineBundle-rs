//! The bridge's schema listeners as container services: each one takes its
//! objects from the container when the ORM makes its schema.
//!
//! - `DoctrineDbalCacheAdapterSchemaListener`: the pools that
//!   `CacheSchemaSubscriberPass` gives it;
//! - `LockStoreSchemaListener`: the `lock.store` services (feature `lock`);
//! - `PdoSessionHandlerSchemaListener`: `session.handler` (feature
//!   `session`);
//! - `RememberMeTokenProviderDoctrineSchemaListener`: the
//!   `security.remember_me_handler` services (feature `security-bundle`).
//!
//! Without its feature, a listener adds no table: the application has none
//! of its objects. The transports' listener is in `messenger.rs`.
//!
//! Upstream: none

#![expect(
    clippy::disallowed_types,
    reason = "services are shared by the container and the services that get them (Arc), as PHP shares objects"
)]

use std::any::Any;
use std::sync::Arc;

use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value};
use php2rs_doctrine_event_manager::{EventArgs, EventListener, ListenerError, undefined_method};
use php2rs_doctrine_orm::tools::event::GenerateSchemaEventArgs;
use symfony_cache::dependency_injection::doctrine_dbal_services;
use symfony_cache::doctrine_dbal_adapter::{self, DoctrineDbalAdapterObject};
use symfony_dependency_injection::argument::rewindable_generator::RewindableGenerator;
use symfony_dependency_injection::class_metadata::ClassRegistry;
use symfony_doctrine_bridge::schema_listener::{
    DoctrineDbalCacheAdapterSchemaListener, LockStoreSchemaListener,
    PdoSessionHandlerSchemaListener, RememberMeTokenProviderDoctrineSchemaListener,
    SchemaConfigurable, SchemaConfigurator,
};
#[cfg(feature = "session")]
use symfony_http_foundation::session::storage::handler::{
    SessionHandlerInterface, pdo_session_handler::PdoSessionHandler,
};
use symfony_http_foundation::session_object::{SESSION_HANDLER_INTERFACE, SessionHandlerObject};
use symfony_http_kernel::services::arc_of;
#[cfg(feature = "lock")]
use symfony_lock::{dependency_injection::store_of, lock::Store, store::DoctrineDbalStore};
#[cfg(feature = "security-bundle")]
use symfony_security_bundle::remember_me::firewall_aware_remember_me_handler::remember_me_handler_of;
#[cfg(feature = "security-bundle")]
use symfony_security_http::remember_me::{PersistentRememberMeHandler, RememberMeHandlerInterface};

use super::object::ServiceObject;
use super::orm::ListenerObject;
use super::{Result, StdResult, add, argument, dbal, type_error};

/// The object of a service that a listener takes, or `None` when the
/// listener skips the service.
type Item<T> = fn(&Value) -> StdResult<Option<Arc<T>>, Thrown>;

/// `(new Listener($items))->postGenerateSchema($event)`.
type PostGenerateSchema<T> = fn(Vec<Arc<T>>, &GenerateSchemaEventArgs) -> StdResult<(), Thrown>;

/// A schema listener over the container's `iterable $items`, whose
/// services are made when the event asks for them.
struct SchemaListener<T: ?Sized> {
    class: &'static str,
    items: Value,
    item: Item<T>,
    post_generate_schema: PostGenerateSchema<T>,
}

impl<T: ?Sized> SchemaListener<T> {
    fn items(&self) -> StdResult<Vec<Arc<T>>, Thrown> {
        let values: Vec<Value> = if let Some(items) = arc_of::<RewindableGenerator>(&self.items) {
            items
                .get_iterator()
                .map(|item| item.map(|(_, value)| value))
                .collect::<Result<_>>()
                .map_err(|e| Thrown::new(e.class(), e.message(), e.code()))?
        } else {
            self.items
                .as_array()
                .map_or_else(Vec::new, |items| items.values().cloned().collect())
        };
        values
            .iter()
            .filter_map(|value| (self.item)(value).transpose())
            .collect()
    }
}

impl<T: ?Sized + Send + Sync + 'static> EventListener for SchemaListener<T> {
    fn call(&self, event_name: &str, args: &dyn EventArgs) -> StdResult<(), ListenerError> {
        if event_name != "postGenerateSchema" {
            return Err(undefined_method(self.class, event_name));
        }
        let Some(args) = (args as &dyn Any).downcast_ref::<GenerateSchemaEventArgs>() else {
            return Ok(());
        };
        self.items()
            .and_then(|items| (self.post_generate_schema)(items, args))
            .map_err(|e| Box::new(e) as ListenerError)
    }

    fn class(&self) -> &str {
        self.class
    }
}

/// Declares the listener `class`, whose argument `name` is the iterable of
/// its services.
pub(super) fn register<T: ?Sized + Send + Sync + 'static>(
    registry: &mut ClassRegistry,
    class: &'static str,
    name: &'static str,
    item: Item<T>,
    post_generate_schema: PostGenerateSchema<T>,
) {
    add(registry, class, move |arguments| {
        let items = argument(arguments, 0, name);
        if items.as_array().is_none() && arc_of::<RewindableGenerator>(&items).is_none() {
            return Err(type_error(class, 0, name, "iterable", &items));
        }
        Ok(listener(SchemaListener {
            class,
            items,
            item,
            post_generate_schema,
        }))
    });
}

fn listener<T: ?Sized + Send + Sync + 'static>(listener: SchemaListener<T>) -> Value {
    let class = listener.class;
    ListenerObject::value(class, &[], Arc::new(listener))
}

/// `$dbalAdapter->configureSchema(...)`: PHP calls it on every object it
/// gets.
fn cache_adapter(value: &Value) -> StdResult<Option<Arc<dyn SchemaConfigurator>>, Thrown> {
    value
        .as_object()
        .and_then(|object| object.downcast_ref::<DoctrineDbalAdapterObject>())
        .map(|adapter| Some(Arc::clone(&adapter.0) as Arc<dyn SchemaConfigurator>))
        .ok_or_else(|| {
            Thrown::new(
                "Error",
                format!(
                    "Call to undefined method {}::configureSchema()",
                    value.debug_type()
                ),
                0,
            )
        })
}

/// A lock store: `$store instanceof DoctrineDbalStore`.
#[cfg(feature = "lock")]
struct LockStore(Store);

#[cfg(feature = "lock")]
impl SchemaConfigurable for LockStore {
    fn schema_configurator(&self) -> Option<&dyn SchemaConfigurator> {
        self.0
            .as_any()?
            .downcast_ref::<DoctrineDbalStore>()?
            .schema_configurator()
    }
}

#[cfg(feature = "lock")]
#[expect(clippy::unnecessary_wraps, reason = "the shape every listener shares")]
fn lock_store(value: &Value) -> StdResult<Option<Arc<dyn SchemaConfigurable>>, Thrown> {
    Ok(store_of(value).map(|store| Arc::new(LockStore(store)) as Arc<dyn SchemaConfigurable>))
}

/// A session handler: `$sessionHandler instanceof PdoSessionHandler`.
#[cfg(feature = "session")]
struct SessionHandler(Arc<dyn SessionHandlerInterface>);

#[cfg(feature = "session")]
impl SchemaConfigurable for SessionHandler {
    fn schema_configurator(&self) -> Option<&dyn SchemaConfigurator> {
        self.0
            .as_any()?
            .downcast_ref::<PdoSessionHandler>()?
            .schema_configurator()
    }
}

#[cfg(feature = "session")]
#[expect(clippy::unnecessary_wraps, reason = "the shape every listener shares")]
fn session_handler(value: &Value) -> StdResult<Option<Arc<dyn SchemaConfigurable>>, Thrown> {
    Ok(SessionHandlerObject::handler(value)
        .map(|handler| Arc::new(SessionHandler(handler)) as Arc<dyn SchemaConfigurable>))
}

/// A remember-me handler: `$handler instanceof PersistentRememberMeHandler`
/// with a `DoctrineTokenProvider`.
#[cfg(feature = "security-bundle")]
struct RememberMeHandler(Arc<dyn RememberMeHandlerInterface>);

#[cfg(feature = "security-bundle")]
impl SchemaConfigurable for RememberMeHandler {
    fn schema_configurator(&self) -> Option<&dyn SchemaConfigurator> {
        self.0
            .as_any()?
            .downcast_ref::<PersistentRememberMeHandler>()?
            .schema_configurator()
    }
}

#[cfg(feature = "security-bundle")]
#[expect(clippy::unnecessary_wraps, reason = "the shape every listener shares")]
fn remember_me_handler(value: &Value) -> StdResult<Option<Arc<dyn SchemaConfigurable>>, Thrown> {
    Ok(remember_me_handler_of(value)
        .map(|handler| Arc::new(RememberMeHandler(handler)) as Arc<dyn SchemaConfigurable>))
}

/// The service of a listener whose feature is off.
#[cfg(not(all(feature = "lock", feature = "session", feature = "security-bundle")))]
#[expect(clippy::unnecessary_wraps, reason = "the shape every listener shares")]
fn skipped(_: &Value) -> StdResult<Option<Arc<dyn SchemaConfigurable>>, Thrown> {
    Ok(None)
}

#[cfg(not(feature = "lock"))]
use skipped as lock_store;
#[cfg(not(feature = "security-bundle"))]
use skipped as remember_me_handler;
#[cfg(not(feature = "session"))]
use skipped as session_handler;

/// Adds the constructors of the schema listeners to `registry`.
pub fn register_classes(registry: &mut ClassRegistry) {
    register(
        registry,
        DoctrineDbalCacheAdapterSchemaListener::CLASS,
        "dbalAdapters",
        cache_adapter,
        |adapters, event| {
            DoctrineDbalCacheAdapterSchemaListener::new(adapters).post_generate_schema(event)
        },
    );
    register(
        registry,
        LockStoreSchemaListener::CLASS,
        "stores",
        lock_store,
        |stores, event| LockStoreSchemaListener::new(stores).post_generate_schema(event),
    );
    register(
        registry,
        RememberMeTokenProviderDoctrineSchemaListener::CLASS,
        "rememberMeHandlers",
        remember_me_handler,
        |handlers, event| {
            RememberMeTokenProviderDoctrineSchemaListener::new(handlers).post_generate_schema(event)
        },
    );
    add(
        registry,
        PdoSessionHandlerSchemaListener::CLASS,
        |arguments| {
            let handler = argument(arguments, 0, "sessionHandler");
            if SessionHandlerObject::handler(&handler).is_none() {
                return Err(type_error(
                    PdoSessionHandlerSchemaListener::CLASS,
                    0,
                    "sessionHandler",
                    SESSION_HANDLER_INTERFACE,
                    &handler,
                ));
            }
            Ok(listener(SchemaListener::<dyn SchemaConfigurable> {
                class: PdoSessionHandlerSchemaListener::CLASS,
                items: Value::Array(PhpArray::list([handler])),
                item: session_handler,
                post_generate_schema: |handlers, event| {
                    handlers.into_iter().try_for_each(|handler| {
                        PdoSessionHandlerSchemaListener::new(handler).post_generate_schema(event)
                    })
                },
            }))
        },
    );
}

/// Lets the classes of symfony/cache and symfony/lock that take a
/// `Doctrine\DBAL\Connection` read the bundle's connection services.
///
/// `FrameworkBundle` gives these classes constructors that know no
/// connection object, so this replaces them.
pub fn replace_connection_classes(registry: &mut ClassRegistry) {
    if registry.class(doctrine_dbal_adapter::CLASS).is_some() {
        doctrine_dbal_services::register_classes(
            registry,
            ServiceObject::<dbal::ConnectionService>::of,
        );
    }
    #[cfg(feature = "lock")]
    {
        use symfony_lock::dependency_injection::{STORE_FACTORY, create_store, with_create_store};
        use symfony_lock::store::store_factory::{Connection, StoreFactory};

        if registry.class(STORE_FACTORY).is_some() {
            with_create_store(registry, |arguments| {
                create_store(arguments, |connection, advisory| {
                    ServiceObject::<dbal::ConnectionService>::of(connection).map(|connection| {
                        let connection = Connection::Dbal(connection);
                        if advisory {
                            StoreFactory::create_advisory_store_for(connection)
                        } else {
                            StoreFactory::create_store_for(connection)
                        }
                    })
                })
            });
        }
    }
}

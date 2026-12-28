//! The container's `ContainerAwareEventManager` as the event manager of an
//! entity manager: each listener service is listed, made and removed on its
//! own, for all who share the event manager. The bridge's uid generators are the ORM's
//! custom id generators once the bundle's services are registered.
//!
//! Upstream: none (the behaviour of symfony/doctrine-bridge
//! ContainerAwareEventManager.php and doctrine/orm
//! src/Mapping/ClassMetadataFactory.php)

#![expect(
    clippy::disallowed_types,
    reason = "the event manager and its listeners are shared (Arc)"
)]

use std::mem;
use std::sync::{Arc, Mutex};

use php2rs_doctrine_doctrinebundle::services::register_classes;
use php2rs_doctrine_event_manager::{
    EventArgs, EventListener, EventManagerInterface, ListenerError,
};
use php2rs_doctrine_orm::id::new_custom_generator;
use symfony_dependency_injection::class_metadata::ClassRegistry;
use symfony_doctrine_bridge::container_aware_event_manager::{
    ContainerAwareEventManager, InitialListener, ListenerLocator, ListenerRef,
};

/// What happened, in order.
type Log = Arc<Mutex<Vec<String>>>;

struct Listener {
    class: String,
    log: Log,
}

impl EventListener for Listener {
    fn call(&self, event_name: &str, _: &dyn EventArgs) -> Result<(), ListenerError> {
        let call = format!("{}::{event_name}", self.class);
        self.log.lock().unwrap().push(call);
        Ok(())
    }

    fn class(&self) -> &str {
        &self.class
    }
}

/// A container whose service `x` is a shared `App\\x`.
fn container(log: &Log) -> ListenerLocator {
    let made: Mutex<Vec<Arc<Listener>>> = Mutex::default();
    let log = Arc::clone(log);
    Arc::new(move |id: &str| {
        let mut made = made.lock().unwrap();
        let class = format!("App\\{id}");
        if let Some(listener) = made.iter().find(|l| l.class == class) {
            return Ok(Arc::clone(listener) as Arc<dyn EventListener>);
        }
        log.lock().unwrap().push(format!("new {id}"));
        let listener = Arc::new(Listener {
            class,
            log: Arc::clone(&log),
        });
        made.push(Arc::clone(&listener));
        drop(made);
        Ok(listener)
    })
}

fn listener(events: &[&str], id: &str) -> InitialListener {
    InitialListener::Listener(
        events.iter().map(|&event| event.to_owned()).collect(),
        ListenerRef::Service(id.to_owned()),
    )
}

/// `A` listens to both events, after `B` for `onFlush`.
fn event_manager(log: &Log) -> Arc<dyn EventManagerInterface> {
    event_manager_on(container(log))
}

fn event_manager_on(container: ListenerLocator) -> Arc<dyn EventManagerInterface> {
    Arc::new(ContainerAwareEventManager::new(
        container,
        vec![
            listener(&["prePersist"], "A"),
            listener(&["prePersist", "onFlush"], "B"),
            listener(&["onFlush"], "A"),
        ],
    ))
}

fn taken(log: &Log) -> Vec<String> {
    mem::take(&mut log.lock().unwrap())
}

#[test]
fn listener_services_are_made_by_the_first_event() {
    let log = Log::default();
    let manager = event_manager(&log);
    assert!(manager.has_listeners("onFlush"));
    assert_eq!(taken(&log), [] as [&str; 0]);

    manager.dispatch_event("onFlush", None).unwrap();
    let mut calls = taken(&log);
    // both are made before the first is called
    calls[..2].sort();
    assert_eq!(
        calls,
        ["new A", "new B", "App\\B::onFlush", "App\\A::onFlush"]
    );

    manager.dispatch_event("prePersist", None).unwrap();
    assert_eq!(taken(&log), ["App\\A::prePersist", "App\\B::prePersist"]);
}

#[test]
fn all_listeners_lists_each_listener_service() {
    let manager = event_manager(&Log::default());
    let listeners: Vec<(String, Vec<String>)> = manager
        .get_all_listeners()
        .into_iter()
        .map(|(event, listeners)| {
            let classes = listeners.iter().map(|(_, l)| l.class().to_owned());
            (event, classes.collect())
        })
        .collect();
    let expected = [
        ("prePersist", ["App\\A", "App\\B"]),
        ("onFlush", ["App\\B", "App\\A"]),
    ]
    .map(|(event, classes)| (event.to_owned(), classes.map(str::to_owned).to_vec()));
    assert_eq!(listeners, expected);
}

#[test]
fn one_listener_is_removed_by_its_class() {
    let log = Log::default();
    let manager = event_manager(&log);
    for (event, listeners) in manager.get_all_listeners() {
        for (_, listener) in listeners {
            if listener.class() == "App\\A" {
                manager.remove_event_listener(&[&event], &listener);
            }
        }
    }
    taken(&log);

    manager.dispatch_event("prePersist", None).unwrap();
    manager.dispatch_event("onFlush", None).unwrap();
    assert_eq!(taken(&log), ["App\\B::prePersist", "App\\B::onFlush"]);
}

/// `removeEventListener()` before any event: the removal waits until the
/// event makes the services (Symfony 8.2).
#[test]
fn a_listener_is_removed_by_its_service() {
    let log = Log::default();
    let container = container(&log);
    let manager = event_manager_on(Arc::clone(&container));
    let shared = Arc::clone(&manager);
    let service = container("A").unwrap();
    manager.remove_event_listener(&["prePersist", "onFlush"], &service);
    taken(&log);

    shared.dispatch_event("prePersist", None).unwrap();
    shared.dispatch_event("onFlush", None).unwrap();
    assert_eq!(
        taken(&log),
        ["new B", "App\\B::prePersist", "App\\B::onFlush"]
    );
}

#[test]
fn the_uid_generators_are_custom_id_generators() {
    register_classes(&mut ClassRegistry::new());
    for class in [
        "Symfony\\Bridge\\Doctrine\\IdGenerator\\UlidGenerator",
        "Symfony\\Bridge\\Doctrine\\IdGenerator\\UuidGenerator",
    ] {
        assert!(new_custom_generator(class).is_some(), "{class}");
    }
}

//! The application classes a container knows, in the ORM's class table:
//! `AttachEntityListenersListener::addEntityListener()` as a method call
//! of the container, with a listener class only the container reflects;
//! `ContainerRepositoryFactory` with such a repository class.
//!
//! Upstream: none (the behaviour of doctrine/orm
//! src/Tools/AttachEntityListenersListener.php and doctrine/doctrine-bundle
//! src/Repository/ContainerRepositoryFactory.php)

#![expect(
    clippy::disallowed_types,
    reason = "the ORM and the container share their objects (Arc)"
)]

use std::any::Any;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use php2rs_compatibility_tools::value::{PhpArray, Value};
use php2rs_doctrine_doctrinebundle::repository::{
    ContainerRepositoryFactory, SERVICE_ENTITY_REPOSITORY_INTERFACE,
};
use php2rs_doctrine_doctrinebundle::services::classes::declare_class;
use php2rs_doctrine_doctrinebundle::services::orm::{
    AttachEntityListeners, ListenerObject, listener_of, listener_of_service,
};
use php2rs_doctrine_doctrinebundle::services::register_classes;
use php2rs_doctrine_event_manager::{EmptyEventArgs, EventArgs, EventListener, ListenerError};
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rs_doctrine_orm::mapping::ClassMetadata;
use php2rs_doctrine_orm::object::{construct, method, register_method};
use php2rs_doctrine_orm::repository::RepositoryFactory;
use php2rs_doctrine_persistence::php_reflection::{self, ReflectionClass};
use symfony_dependency_injection::class_metadata::{
    ClassMetadata as ClassReflection, ClassRegistry, MethodMetadata, ParameterMetadata,
    PropertyMetadata, Visibility, with_class_registry,
};
use symfony_dependency_injection::{Container, ContainerBuilder, InvalidBehavior};

use crate::stub_entity_manager::StubEntityManager;

const ATTACH_ENTITY_LISTENERS: &str = "Doctrine\\ORM\\Tools\\AttachEntityListenersListener";

/// `new ClassMetadata($entity)` after the `loadClassMetadata` event of
/// the service `listener`.
fn loaded(listener: &Value, entity: &str) -> Arc<ClassMetadata> {
    let listener = ListenerObject::of(listener).unwrap();
    let listener = (&*listener as &dyn Any)
        .downcast_ref::<AttachEntityListeners>()
        .unwrap();
    let metadata = Arc::new(ClassMetadata::new(entity, None, None));
    listener.listener.hook()(&metadata).unwrap();
    metadata
}

#[test]
fn the_container_adds_entity_listeners_of_its_classes() {
    const ENTITY: &str = "App\\Attach\\Entity\\Post";
    const LISTENER: &str = "App\\Attach\\PostListener";

    let mut registry = ClassRegistry::new();
    register_classes(&mut registry);
    registry.add_class(
        ClassReflection::class(LISTENER)
            .with_parent("App\\Attach\\AbstractListener")
            .with_method(MethodMetadata::public("prePersist")),
    );
    registry.add_class(
        ClassReflection::class("App\\Attach\\AbstractListener")
            .with_abstract(true)
            .with_method(MethodMetadata::public("onUpdate")),
    );
    let mut container = ContainerBuilder::new();
    container.set_class_registry(Arc::new(registry));
    let definition = container
        .register("listener", Some(ATTACH_ENTITY_LISTENERS))
        .unwrap();
    for arguments in [
        // `DoctrineExtension`: type and method, or no method.
        vec![
            Value::from(ENTITY),
            Value::from(LISTENER),
            Value::from("preUpdate"),
            Value::from("onUpdate"),
        ],
        vec![
            Value::from(ENTITY),
            Value::from(LISTENER),
            Value::from("prePersist"),
            Value::Null,
        ],
    ] {
        definition
            .add_method_call("addEntityListener", PhpArray::list(arguments), false)
            .unwrap();
    }

    let listener = container
        .get("listener", InvalidBehavior::Exception)
        .unwrap()
        .unwrap();
    let metadata = loaded(&listener, ENTITY);
    for (event, method) in [("preUpdate", "onUpdate"), ("prePersist", "prePersist")] {
        let listeners = metadata
            .read()
            .entity_listeners
            .get(event)
            .cloned()
            .unwrap();
        assert_eq!(listeners.len(), 1);
        assert_eq!(listeners[0].class, LISTENER);
        assert_eq!(listeners[0].method, method);
    }
}

#[test]
fn add_entity_listener_checks_its_arguments() {
    let mut registry = ClassRegistry::new();
    register_classes(&mut registry);
    let service = registry
        .class(ATTACH_ENTITY_LISTENERS)
        .unwrap()
        .constructor
        .as_ref()
        .unwrap()
        .call(&PhpArray::new())
        .unwrap();
    let error = service
        .as_object()
        .unwrap()
        .call_method(
            "addEntityListener",
            &[
                Value::from("Entity"),
                Value::from("Listener"),
                Value::Int(1),
            ],
        )
        .unwrap()
        .unwrap_err();
    assert_eq!(error.class, "TypeError");
    assert_eq!(
        error.message.to_string_lossy(),
        "Doctrine\\ORM\\Tools\\AttachEntityListenersListener::addEntityListener(): Argument #3 ($eventName) must be of type ?string, int given"
    );
}

#[test]
fn a_repository_class_of_the_container_is_created() {
    const ENTITY: &str = "App\\Repo\\Entity\\Post";
    const REPOSITORY: &str = "App\\Repo\\PostRepository";
    const SERVICE_REPOSITORY: &str = "App\\Repo\\PostServiceRepository";

    let mut registry = ClassRegistry::new();
    registry.add_class(
        ClassReflection::class(REPOSITORY).with_parent("Doctrine\\ORM\\EntityRepository"),
    );
    registry.add_class(
        ClassReflection::class(SERVICE_REPOSITORY)
            .with_parent("Doctrine\\ORM\\EntityRepository")
            .with_interfaces(&[SERVICE_ENTITY_REPOSITORY_INTERFACE]),
    );
    let factory = with_class_registry(&Arc::new(registry), || {
        ContainerRepositoryFactory::new(Container::new(None))
    });
    let em = |repository: &'static str| -> Arc<dyn EntityManagerInterface> {
        StubEntityManager::new(move |class| {
            let metadata = ClassMetadata::new(class, None, None);
            metadata.write().custom_repository_class_name = Some(repository.to_owned());
            Ok(Arc::new(metadata))
        })
    };

    let repository = factory.get_repository(&em(REPOSITORY), ENTITY).unwrap();
    assert_eq!(repository.get_repository_class(), REPOSITORY);

    let error = factory
        .get_repository(&em(SERVICE_REPOSITORY), ENTITY)
        .unwrap_err();
    assert_eq!(
        error.message.to_string_lossy(),
        "The \"App\\Repo\\PostServiceRepository\" entity repository implements \"Doctrine\\Bundle\\DoctrineBundle\\Repository\\ServiceEntityRepositoryInterface\", but its service could not be found. Make sure the service exists and is tagged with \"doctrine.repository_service\"."
    );
}

#[test]
fn a_declared_class_reflects_as_the_container_class() {
    const CLASS: &str = "App\\Declared\\Child";

    let mut registry = ClassRegistry::new();
    registry.add_class(ClassReflection::interface("App\\Declared\\Contract"));
    registry.add_class(
        ClassReflection::class("App\\Declared\\Base").with_interfaces(&["App\\Declared\\Contract"]),
    );
    registry.add_class(
        ClassReflection::class(CLASS)
            .with_parent("App\\Declared\\Base")
            .with_method(
                MethodMetadata::public("run")
                    .with_visibility(Visibility::Protected)
                    .with_parameters(vec![
                        ParameterMetadata::new("a", None),
                        ParameterMetadata::new("b", None).with_default(Value::Null),
                    ]),
            )
            .with_property(PropertyMetadata {
                name: "title".to_owned(),
                visibility: Visibility::Private,
                type_: Some("?string".to_owned()),
                ..PropertyMetadata::default()
            }),
    );

    assert!(!php_reflection::class_exists(CLASS));
    assert!(declare_class(&registry, "\\App\\Declared\\Child"));
    assert!(!declare_class(&registry, "App\\Declared\\Missing"));

    assert!(php_reflection::is_a(CLASS, "App\\Declared\\Contract"));
    assert!(php_reflection::interface_exists("App\\Declared\\Contract"));
    let class = ReflectionClass::new(CLASS).unwrap();
    let method = class.get_method("run").unwrap();
    assert!(!method.is_public());
    assert_eq!(method.get_number_of_required_parameters(), 1);
    assert!(class.get_property("title").unwrap().is_private());

    // A class that is declared stays as it is.
    registry.add_class(ClassReflection::class(CLASS));
    assert!(declare_class(&registry, CLASS));
    assert!(php_reflection::method_exists(CLASS, "run"));
}

/// A listener service of the application: an object of its own class, not
/// one of this crate. Doctrine calls the method with the name of the event.
#[test]
fn an_object_of_the_application_is_an_event_listener() {
    const LISTENER: &str = "App\\Listener\\ClearListener";
    let mut registry = ClassRegistry::new();
    registry
        .add_class(ClassReflection::class(LISTENER).with_method(MethodMetadata::public("onClear")));
    assert!(declare_class(&registry, LISTENER));
    let calls = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&calls);
    register_method(
        LISTENER,
        "onClear",
        method(move |_, _| {
            counted.fetch_add(1, Ordering::SeqCst);
            Ok(Value::Null)
        }),
    );

    let service = Value::Object(construct(LISTENER, &[]).unwrap());
    let listener = listener_of(&service).unwrap();
    listener.call("onClear", &EmptyEventArgs).unwrap();

    assert_eq!(
        (listener.class(), calls.load(Ordering::SeqCst)),
        (LISTENER, 1)
    );
}

/// A listener service of class `class` whose `onClear()` counts.
fn counting_service(class: &'static str, calls: &Arc<AtomicUsize>) -> Value {
    let mut registry = ClassRegistry::new();
    registry
        .add_class(ClassReflection::class(class).with_method(MethodMetadata::public("onClear")));
    declare_class(&registry, class);
    let counted = Arc::clone(calls);
    register_method(
        class,
        "onClear",
        method(move |_, _| {
            counted.fetch_add(1, Ordering::SeqCst);
            Ok(Value::Null)
        }),
    );
    Value::Object(construct(class, &[]).unwrap())
}

/// A listener often holds a repository, which holds the entity manager,
/// which holds the event manager: the container keeps the listener.
#[test]
fn a_listener_service_belongs_to_its_container() {
    let calls = Arc::new(AtomicUsize::new(0));
    let service = counting_service("App\\Listener\\KeptListener", &calls);
    let container = Arc::new(Mutex::new(service.clone()));
    let services = Arc::clone(&container);
    let listener = listener_of_service(move || Ok(services.lock().unwrap().clone()))
        .unwrap()
        .0
        .unwrap();
    let kept = Arc::downgrade(service.as_object().unwrap());
    drop(service);
    assert_eq!(kept.strong_count(), 1);

    // The container makes it again: the listener asks for it.
    *container.lock().unwrap() = Value::Object(construct(listener.class(), &[]).unwrap());
    assert_eq!(kept.strong_count(), 0);
    listener.call("onClear", &EmptyEventArgs).unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[test]
fn a_service_that_no_container_keeps_belongs_to_its_listener() {
    let calls = Arc::new(AtomicUsize::new(0));
    let service = counting_service("App\\Listener\\OwnListener", &calls);
    let made = Mutex::new(Some(service));
    let listener = listener_of_service(move || Ok(made.lock().unwrap().take().unwrap()))
        .unwrap()
        .0
        .unwrap();
    listener.call("onClear", &EmptyEventArgs).unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

/// The tree extension looks for its listener in the event manager.
#[test]
fn the_listener_behind_a_service_has_its_own_type() {
    struct TreeListener;

    impl EventListener for TreeListener {
        fn call(&self, _: &str, _: &dyn EventArgs) -> Result<(), ListenerError> {
            Ok(())
        }
    }

    let service = ListenerObject::value("App\\TreeListener", &[], Arc::new(TreeListener));
    let listener = listener_of_service(move || Ok(service.clone())).unwrap();
    let listener = listener.0.unwrap().target().unwrap();

    let listener: &dyn Any = listener.as_ref();
    assert!(listener.is::<TreeListener>());
}

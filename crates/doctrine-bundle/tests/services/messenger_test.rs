//! The services of `config/messenger.php` in a booted kernel: a Doctrine
//! transport on SQLite, its table in the ORM's schema, the middleware and
//! the worker subscriber.
//!
//! Upstream: none

#![expect(
    clippy::disallowed_types,
    reason = "the kernel and its services are shared (Arc)"
)]

use std::sync::Arc;

use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use php2rs_doctrine_orm::entity_manager_interface::{EntityManagerInterface, entity_manager_of};
use php2rs_doctrine_orm::object::construct;
use php2rs_doctrine_orm::tools::SchemaTool;
use symfony_dependency_injection::alias::Alias;
use symfony_dependency_injection::class_metadata::ClassMetadata;
use symfony_dependency_injection::kernel::KernelInterface as _;
use symfony_dependency_injection::service_object::initialize_lazy_object;
use symfony_dependency_injection::{Definition, Reference};
use symfony_doctrine_bridge::form::values::ObjectManagerObject;
use symfony_event_dispatcher::dependency_injection::subscriber_of;
use symfony_event_dispatcher::{
    ContractsEventDispatcherInterface, EventDispatcher, EventDispatcherInterface as _,
};
use symfony_http_kernel::kernel::AppKernel;
use symfony_messenger::dependency_injection::services::{self, middleware_of, transport_of};
use symfony_messenger::event::WorkerMessageHandledEvent;
use symfony_messenger::transport::serialization::PhpSerializer;
use symfony_messenger::{Envelope, MessageBus, MessageBusInterface as _};

use crate::extension_recorded::with_messenger;
use crate::orm_fixtures::{self, POST};
use crate::test_kernel::{TestKernel, get};

const MIDDLEWARE: [&str; 4] = [
    "doctrine_transaction",
    "doctrine_ping_connection",
    "doctrine_close_connection",
    "doctrine_open_transaction_logger",
];

/// A kernel with symfony/messenger's classes, whose container has a
/// transport `messenger.transport.async` and a child of each middleware.
fn kernel() -> Arc<AppKernel<TestKernel>> {
    TestKernel::functional_kernel(
        |classes| {
            *classes = with_messenger(classes, true);
            services::register_classes(classes);
            if classes.class("Symfony\\Component\\Messenger\\Transport\\TransportInterface").is_none()
            {
                classes.add_class(ClassMetadata::interface(
                    "Symfony\\Component\\Messenger\\Transport\\TransportInterface",
                ));
            }
        },
        |container| {
            container.load_from_extension(
                "framework",
                Some(php_array![
                    "secret" => "F00",
                    "http_method_override" => false,
                    "handle_all_throwables" => true,
                    "messenger" => php_array!["enabled" => false],
                ]),
            )?;
            container.load_from_extension(
                "doctrine",
                Some(php_array![
                    "dbal" => php_array![
                        "driver" => "pdo_sqlite",
                        "memory" => true,
                        "schema_manager_factory" => "doctrine.dbal.default_schema_manager_factory",
                    ],
                    "orm" => php_array![
                        "mappings" => php_array![
                            "PostFixtures" => php_array![
                                "type" => "attribute",
                                "dir" => orm_fixtures::path("tests/ArgumentResolver/Fixtures"),
                                "prefix" => "Doctrine\\Bundle\\DoctrineBundle\\Tests\\ArgumentResolver\\Fixtures",
                            ],
                        ],
                    ],
                ]),
            )?;
            container.register("logger", Some("Psr\\Log\\NullLogger"))?;
            container.register("test.serializer", Some(PhpSerializer::CLASS))?;
            container
                .register(
                    "messenger.transport.async",
                    Some("Symfony\\Component\\Messenger\\Transport\\TransportInterface"),
                )?
                .set_factory(php_array![
                    Reference::new("messenger.transport.doctrine.factory"),
                    "createTransport"
                ])
                .set_arguments(php_array![
                    "doctrine://default",
                    PhpArray::new(),
                    Reference::new("test.serializer")
                ])
                .add_tag("messenger.receiver", PhpArray::new())
                .set_public(true);
            for name in MIDDLEWARE {
                container
                    .set_definition(
                        &format!("test.{name}"),
                        Definition::child(&format!("messenger.middleware.{name}")),
                    )?
                    .set_public(true);
            }
            container.set_alias(
                "test.subscriber",
                Alias::new(
                    "doctrine.orm.messenger.event_subscriber.doctrine_clear_entity_manager",
                    true,
                ),
            )?;
            Ok(())
        },
    )
    .boot()
}

fn service(kernel: &Arc<AppKernel<TestKernel>>, id: &str) -> Value {
    get(&kernel.get_container().unwrap(), id)
}

fn entity_manager(kernel: &Arc<AppKernel<TestKernel>>) -> Arc<dyn EntityManagerInterface> {
    let service = service(kernel, "doctrine.orm.default_entity_manager");
    let service = initialize_lazy_object(&service).unwrap();
    entity_manager_of(ObjectManagerObject::manager_of(&service).unwrap()).unwrap()
}

#[test]
fn doctrine_transport_sends_and_receives() {
    let kernel = kernel();
    let transport = transport_of(&service(&kernel, "messenger.transport.async")).unwrap();
    assert_eq!(
        transport.class(),
        "Symfony\\Component\\Messenger\\Bridge\\Doctrine\\Transport\\DoctrineTransport"
    );
    let message = StdClass::from_array(php_array!["title" => "Hello world"]);
    transport
        .send(Envelope::new(Arc::new(message), Vec::new()))
        .unwrap();

    let received = transport.get(None).unwrap();
    assert_eq!(received.len(), 1);
    assert_eq!(
        received[0].get_message().properties(),
        php_array!["title" => "Hello world"]
    );
    transport.ack(&received[0]).unwrap();
    assert!(transport.get(None).unwrap().is_empty());
    kernel.shutdown().unwrap();
}

#[test]
fn schema_has_the_table_of_the_transport() {
    let kernel = kernel();
    let em = entity_manager(&kernel);
    let schema = SchemaTool::new(&em).get_schema_from_metadata(&[]).unwrap();
    assert!(schema.has_table("messenger_messages"));
    kernel.shutdown().unwrap();
}

#[test]
fn middleware_handles_a_message() {
    let kernel = kernel();
    let middleware = MIDDLEWARE
        .iter()
        .map(|name| middleware_of(&service(&kernel, &format!("test.{name}"))).unwrap())
        .collect();
    MessageBus::new(middleware)
        .dispatch(Arc::new(StdClass::from_array(PhpArray::new())), Vec::new())
        .unwrap();
    assert!(
        !entity_manager(&kernel)
            .get_connection()
            .is_transaction_active()
    );
    kernel.shutdown().unwrap();
}

#[test]
fn worker_subscriber_clears_the_entity_managers() {
    let kernel = kernel();
    let em = entity_manager(&kernel);
    let post = construct(POST, &[Value::from("Hello world")]).unwrap();
    em.persist(&post).unwrap();
    assert!(em.contains(&post).unwrap());

    let dispatcher = EventDispatcher::new();
    dispatcher
        .add_subscriber(subscriber_of(&service(&kernel, "test.subscriber")).unwrap())
        .unwrap();
    let message = Arc::new(StdClass::from_array(PhpArray::new()));
    let mut event = WorkerMessageHandledEvent::new(Envelope::new(message, Vec::new()), "async");
    ContractsEventDispatcherInterface::dispatch(&dispatcher, &mut event, None).unwrap();

    assert!(!em.contains(&post).unwrap());
    kernel.shutdown().unwrap();
}

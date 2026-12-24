//! `EntityValueResolverFunctionalTest`.
//!
//! Upstream: doctrine/doctrine-bundle tests/ArgumentResolver/EntityValueResolverFunctionalTest.php

#![expect(
    clippy::disallowed_types,
    reason = "the kernel and its services are shared (Arc)"
)]

use std::sync::Arc;

use php2rs_compatibility_tools::value::json::decode_assoc;
use php2rs_compatibility_tools::value::{Handle, Object, PhpArray, Value, php_array};
use php2rs_doctrine_dbal::ParameterTypes;
use php2rs_doctrine_orm::entity_manager_interface::{EntityManagerInterface, entity_manager_of};
use php2rs_doctrine_orm::exception::from_dbal;
use php2rs_doctrine_orm::object::construct;
use php2rs_doctrine_orm::run_now::run_now;
use symfony_dependency_injection::kernel::KernelInterface as _;
use symfony_dependency_injection::service_object::{
    initialize_lazy_object, is_uninitialized_lazy_object,
};
use symfony_doctrine_bridge::form::values::ObjectManagerObject;
use symfony_framework_bundle::kernel::MicroAppKernel;
use symfony_http_foundation::request::Request;
use symfony_http_foundation::request_stack::RequestHandle;
use symfony_http_kernel::http_kernel::HttpKernelInterface;

use super::entity_value_resolver_functional_kernel::EntityValueResolverFunctionalKernel;
use crate::orm_fixtures::POST;
use crate::test_kernel::get;

const CREATE_TABLE: &str =
    "CREATE TABLE posts (id INTEGER NOT NULL, title VARCHAR(255) NOT NULL, PRIMARY KEY(id))";

type TestedKernel = Arc<MicroAppKernel<EntityValueResolverFunctionalKernel>>;

/// `$kernel->getContainer()->get('doctrine.orm.default_entity_manager')`.
fn entity_manager_service(kernel: &TestedKernel) -> Value {
    get(
        &kernel.get_container().unwrap(),
        "doctrine.orm.default_entity_manager",
    )
}

/// The entity manager, as the first call on it gives it.
fn entity_manager(kernel: &TestedKernel) -> Arc<dyn EntityManagerInterface> {
    let service = initialize_lazy_object(&entity_manager_service(kernel)).unwrap();
    entity_manager_of(ObjectManagerObject::manager_of(&service).unwrap()).unwrap()
}

/// `$em->getConnection()->executeStatement('CREATE TABLE posts ...')`.
fn create_table(em: &Arc<dyn EntityManagerInterface>) {
    let connection = em.get_connection();
    run_now(async {
        connection
            .execute_statement(CREATE_TABLE, &PhpArray::new(), &ParameterTypes::new())
            .await
            .map_err(|e| from_dbal(&e))
    })
    .unwrap();
}

/// `$kernel->handle(Request::create($path, 'GET'))`: the status and the
/// content.
fn handle(kernel: &TestedKernel, path: &str) -> (i64, String) {
    let request: RequestHandle = Handle::new(Request::create(path).unwrap());
    let response = kernel
        .handle(&request, <dyn HttpKernelInterface>::MAIN_REQUEST, true)
        .unwrap();
    response.with(|r| {
        (
            r.get_status_code(),
            r.get_content()
                .map_or_default(|content| content.to_string_lossy().into_owned()),
        )
    })
}

/// `new Post($title)`, persisted.
fn persist(em: &Arc<dyn EntityManagerInterface>, title: &str) -> Object {
    let post = construct(POST, &[Value::from(title)]).unwrap();
    em.persist(&post).unwrap();
    post
}

/// `['id' => $post->id, 'title' => 'Hello world']`.
fn expected(post: &Object) -> PhpArray {
    let id = post.properties().get(&"id".into()).cloned().unwrap();
    assert!(matches!(id, Value::Int(_)), "the post has an id");
    php_array!["id" => id, "title" => "Hello world"]
}

/// `json_decode($content, true)`.
fn json_decode(content: &str) -> Value {
    decode_assoc(content.as_bytes(), 512, false).unwrap()
}

#[test]
fn testEntityArgumentResolvedFromRoutePlaceholder() {
    let kernel = EntityValueResolverFunctionalKernel::create();
    kernel.boot().unwrap();

    let em = entity_manager(&kernel);
    create_table(&em);

    let post = persist(&em, "Hello world");
    run_now(em.flush()).unwrap();
    em.clear().unwrap();

    let id = post.properties().get(&"id".into()).cloned().unwrap();
    let id = id.to_php_string().unwrap().to_string_lossy().into_owned();
    let (status, content) = handle(&kernel, &format!("/posts/{id}"));

    assert_eq!(200, status, "{content}");
    assert_eq!(Value::Array(expected(&post)), json_decode(&content));
    kernel.shutdown().unwrap();
}

#[test]
fn testServiceArgumentDoesNotInitializeTheEntityManager() {
    let kernel = EntityValueResolverFunctionalKernel::create();
    kernel.boot().unwrap();

    let (status, content) = handle(&kernel, "/service-argument");

    assert_eq!(200, status, "{content}");
    assert_eq!("/service-argument", content);

    let em = entity_manager_service(&kernel);
    assert!(
        is_uninitialized_lazy_object(&em)
            || ObjectManagerObject::entity_manager_of(&em)
                .is_some_and(|manager| manager.is_uninitialized_lazy_object())
    );
    kernel.shutdown().unwrap();
}

#[test]
fn testEntityArgumentResolvedFromTaggedExpressionLanguageProvider() {
    let kernel = EntityValueResolverFunctionalKernel::create();
    kernel.boot().unwrap();

    let em = entity_manager(&kernel);
    create_table(&em);

    persist(&em, "Another post");
    let post = persist(&em, "Hello world");
    run_now(em.flush()).unwrap();
    em.clear().unwrap();

    let (status, content) = handle(&kernel, "/posts/tagged");

    assert_eq!(200, status, "{content}");
    assert_eq!(Value::Array(expected(&post)), json_decode(&content));
    kernel.shutdown().unwrap();
}

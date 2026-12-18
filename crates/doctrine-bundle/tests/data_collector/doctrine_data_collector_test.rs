//! `DoctrineDataCollectorTest`.
//!
//! The ORM's entity manager returns its concrete metadata factory, unit of
//! work and configuration, which cannot be stubbed: a test that stubs them
//! runs on an `EntityManager` over an in-memory SQLite connection whose
//! loaded metadata is set (`setMetadataFor()`). The stubbed
//! `DebugDataHolder::getData()` is a `DebugDataHolder` that recorded the
//! queries under a mocked clock: its `executionMS` is the duration of the
//! query, in seconds, as the bridge's collector gives it, so the test's
//! milliseconds are slept as microseconds (the same proportions).
//!
//! Upstream: doctrine/doctrine-bundle tests/DataCollector/DoctrineDataCollectorTest.php

#![expect(
    clippy::disallowed_types,
    reason = "the registry shares its managers (Arc)"
)]

use std::any::Any;
use std::sync::Arc;

use doctrine_bundle::data_collector::DoctrineDataCollector;
use php_value::{Key, PhpArray, Thrown, Value, php_array};
use php2rust_doctrine_dbal::DriverManager;
use php2rust_doctrine_event_manager::EventManager;
use php2rust_doctrine_orm::configuration::Configuration;
use php2rust_doctrine_orm::entity_manager::EntityManager;
use php2rust_doctrine_orm::mapping::ClassMetadata;
use php2rust_doctrine_orm::mapping::driver::AttributeDriver;
use php2rust_doctrine_persistence::mapping::AbstractClassMetadataFactory as _;
use php2rust_doctrine_persistence::{
    ConnectionRegistry, ManagerRegistry, ObjectManager, ObjectRepository,
};
use symfony_doctrine_bridge::middleware::debug::{DebugDataHolder, Query};
use symfony_http_foundation::request::Request;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::data_collector::{DataCollectorInterface, LateDataCollectorInterface};

const FIRST_ENTITY: &str = "TestBundle\\Test\\Entity\\Test1";

/// `createStub(ManagerRegistry::class)`.
struct StubRegistry {
    managers: Vec<(String, Arc<dyn ObjectManager>)>,
}

impl ConnectionRegistry for StubRegistry {
    fn get_default_connection_name(&self) -> String {
        "default".to_owned()
    }

    fn get_connection(&self, _name: Option<&str>) -> Result<Arc<dyn Any + Send + Sync>, Thrown> {
        Err(Thrown::new("LogicException", "no connection", 0))
    }

    fn get_connections(&self) -> Result<Vec<(String, Arc<dyn Any + Send + Sync>)>, Thrown> {
        Ok(Vec::new())
    }

    fn get_connection_names(&self) -> Vec<(String, String)> {
        vec![(
            "default".to_owned(),
            "doctrine.dbal.default_connection".to_owned(),
        )]
    }
}

impl ManagerRegistry for StubRegistry {
    fn get_default_manager_name(&self) -> String {
        "default".to_owned()
    }

    fn get_manager(&self, _name: Option<&str>) -> Result<Arc<dyn ObjectManager>, Thrown> {
        Err(Thrown::new("LogicException", "no manager", 0))
    }

    fn get_managers(&self) -> Result<Vec<(String, Arc<dyn ObjectManager>)>, Thrown> {
        Ok(self.managers.clone())
    }

    fn reset_manager(&self, name: Option<&str>) -> Result<Arc<dyn ObjectManager>, Thrown> {
        self.get_manager(name)
    }

    fn get_manager_names(&self) -> Vec<(String, String)> {
        vec![(
            "default".to_owned(),
            "doctrine.orm.default_entity_manager".to_owned(),
        )]
    }

    fn get_repository(
        &self,
        _persistent_object: &str,
        _persistent_manager_name: Option<&str>,
    ) -> Result<Arc<dyn ObjectRepository>, Thrown> {
        Err(Thrown::new("LogicException", "no repository", 0))
    }

    fn get_manager_for_class(
        &self,
        _class: &str,
    ) -> Result<Option<Arc<dyn ObjectManager>>, Thrown> {
        Ok(None)
    }
}

/// An entity manager on an in-memory SQLite connection, without entities.
fn entity_manager() -> Arc<EntityManager> {
    let config = Configuration::new();
    config.set_metadata_driver_impl(Arc::new(
        AttributeDriver::new(Vec::<String>::new(), true).unwrap(),
    ));
    let params = php_array! { "driver" => "pdo_sqlite", "memory" => true };
    let connection = Arc::new(DriverManager::get_connection(params, None).unwrap());
    EntityManager::create(connection, config, Some(EventManager::new())).unwrap()
}

/// `createCollector($managers, $shouldValidateSchema, $debugDataHolder)`.
fn create_collector(
    managers: Vec<(String, Arc<dyn ObjectManager>)>,
    should_validate_schema: bool,
    debug_data_holder: Option<Arc<DebugDataHolder>>,
) -> DoctrineDataCollector {
    DoctrineDataCollector::new(
        Arc::new(StubRegistry { managers }),
        should_validate_schema,
        debug_data_holder,
        &[],
    )
}

/// `createEntityMetadata($entityFQCN)`.
fn create_entity_metadata(entity_fqcn: &str) -> ClassMetadata {
    ClassMetadata::new(entity_fqcn, None, None)
}

/// `$debugDataHolder->addQuery('default', ...)` of a query that ran for
/// `execution_ms`.
fn add_query(debug_data_holder: &DebugDataHolder, sql: &str, params: &PhpArray, execution_ms: i64) {
    let mut query = Query::new(sql);
    query.set_values(params);
    query.start();
    debug_data_holder.add_query("default", &query);
    php_value::clock::usleep(execution_ms * 1_000);
    query.stop();
}

fn collect(collector: &mut DoctrineDataCollector) {
    collector.collect(&Request::default(), &Response::default(), None);
}

fn field(query: &Value, key: &str) -> Value {
    match query {
        Value::Array(query) => query.get(&Key::from(key)).cloned().unwrap_or(Value::Null),
        _ => Value::Null,
    }
}

fn list(array: &PhpArray, key: &str) -> Vec<Value> {
    match array.get(&Key::from(key)) {
        Some(Value::Array(list)) => list.values().cloned().collect(),
        _ => Vec::new(),
    }
}

#[test]
fn testDoesNotCollectEntities() {
    let manager: Arc<dyn ObjectManager> = entity_manager();
    let mut collector = create_collector(
        vec![("default".to_owned(), manager)],
        false,
        Some(Arc::new(DebugDataHolder::new())),
    );

    collect(&mut collector);

    assert!(collector.get_mapping_errors().is_empty());
    assert!(collector.get_entities().is_empty());
}

#[test]
fn testLateCollectValidatesMapping() {
    let manager = entity_manager();
    let mut collector = create_collector(
        vec![(
            "default".to_owned(),
            Arc::clone(&manager) as Arc<dyn ObjectManager>,
        )],
        true,
        None,
    );

    let metadata = create_entity_metadata(FIRST_ENTITY);
    metadata
        .write()
        .map_many_to_one(php_array! {
            "fieldName" => "missing",
            "targetEntity" => "TestBundle\\Test\\Entity\\Missing",
        })
        .unwrap();

    manager
        .get_metadata_factory()
        .set_metadata_for(FIRST_ENTITY, Arc::new(metadata));

    collect(&mut collector);
    collector.late_collect();

    let entities = collector.get_entities();
    let Some(Value::Array(default)) = entities.get(&Key::from("default")) else {
        panic!("the entities of default");
    };
    assert_eq!(
        default.keys().map(|key| key.to_value()).collect::<Vec<_>>(),
        [Value::from(FIRST_ENTITY)]
    );
    assert_eq!(collector.get_invalid_entity_count(), 1);
    assert_eq!(
        collector.get_mapping_errors(),
        php_array! {
            "default" => php_array! {
                FIRST_ENTITY => PhpArray::list([Value::from(
                    "The target entity 'TestBundle\\Test\\Entity\\Missing' specified on TestBundle\\Test\\Entity\\Test1#missing is unknown or not an entity."
                )]),
            },
        }
    );
}

#[test]
fn testGetGroupedQueries() {
    let _clock = php_value::clock::mock_at(1_500_000_000.0);
    let debug_data_holder = Arc::new(DebugDataHolder::new());

    let sql = "SELECT * FROM foo WHERE bar = :bar";
    add_query(&debug_data_holder, sql, &php_array! { ":bar" => 1 }, 32);
    add_query(&debug_data_holder, sql, &php_array! { ":bar" => 2 }, 25);

    let mut collector = create_collector(Vec::new(), true, Some(Arc::clone(&debug_data_holder)));
    collect(&mut collector);
    let grouped_queries = collector.get_grouped_queries();
    let default = list(&grouped_queries, "default");
    assert_eq!(default.len(), 1);
    assert_eq!(field(&default[0], "sql"), Value::from(sql));
    assert_eq!(field(&default[0], "count"), Value::Int(2));

    add_query(
        &debug_data_holder,
        "SELECT * FROM bar",
        &PhpArray::new(),
        25,
    );

    collect(&mut collector);
    let grouped_queries = collector.get_grouped_queries();
    let default = list(&grouped_queries, "default");
    assert_eq!(default.len(), 2);
    assert_eq!(field(&default[1], "sql"), Value::from("SELECT * FROM bar"));
    assert_eq!(field(&default[1], "count"), Value::Int(1));
}

#[test]
fn testGetGroupedQueriesExecutionPercent() {
    let _clock = php_value::clock::mock_at(1_500_000_000.0);
    let debug_data_holder = Arc::new(DebugDataHolder::new());

    add_query(
        &debug_data_holder,
        "SELECT * FROM foo",
        &PhpArray::new(),
        100,
    );
    add_query(
        &debug_data_holder,
        "SELECT * FROM bar",
        &PhpArray::new(),
        200,
    );

    let mut collector = create_collector(Vec::new(), true, Some(debug_data_holder));
    collect(&mut collector);

    let grouped_queries = collector.get_grouped_queries();
    let default = list(&grouped_queries, "default");

    assert_eq!(default.len(), 2);

    let percent = |query: &Value| match field(query, "executionPercent") {
        Value::Float(percent) => percent,
        other => panic!("executionPercent: {other:?}"),
    };
    let first_item = &default[0];
    assert!((percent(first_item) - 66.667).abs() <= 0.001);
    assert_eq!(field(first_item, "sql"), Value::from("SELECT * FROM bar"));
    let second_item = &default[1];
    assert!((percent(second_item) - 33.333).abs() <= 0.001);
    assert_eq!(field(second_item, "sql"), Value::from("SELECT * FROM foo"));
}

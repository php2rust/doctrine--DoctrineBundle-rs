//! `DoctrineDataCollectorTest`.
//!
//! The ORM's entity manager returns its concrete metadata factory, unit of
//! work and configuration, which cannot be stubbed: a test that stubs them
//! runs on an `EntityManager` over an in-memory SQLite connection whose
//! loaded metadata is set (`setMetadataFor()`), or on a decorator of one
//! ([`StubbedEntityManager`]) whose metadata factory is a subclass of the
//! ORM's (`ClassMetadataFactory::new_subclass()`) and whose unit of work
//! answers `getIdentityMap()` through its overrides. `newLazyGhost()` of
//! `EntityManager` is `EntityManager::new_lazy_ghost()`. The stubbed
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
use std::sync::atomic::{AtomicUsize, Ordering};

use php2rs_compatibility_tools::value::clock::{mock_at, usleep};
use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::{Key, Object, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_dbal::DriverManager;
use php2rs_doctrine_doctrinebundle::data_collector::DoctrineDataCollector;
use php2rs_doctrine_event_manager::EventManager;
use php2rs_doctrine_orm::configuration::Configuration;
use php2rs_doctrine_orm::decorator::{Decorated, EntityManagerDecorator};
use php2rs_doctrine_orm::entity_manager::EntityManager;
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rs_doctrine_orm::mapping::ClassMetadata;
use php2rs_doctrine_orm::mapping::class_metadata_factory::{
    ClassMetadataFactory as OrmClassMetadataFactory, ClassMetadataFactorySubclass,
};
use php2rs_doctrine_orm::mapping::driver::AttributeDriver;
use php2rs_doctrine_orm::unit_of_work::{UnitOfWork, UnitOfWorkOverrides};
use php2rs_doctrine_persistence::mapping::AbstractClassMetadataFactory as _;
use php2rs_doctrine_persistence::{
    ConnectionRegistry, ManagerRegistry, ObjectManager, ObjectRepository,
};
use symfony_dependency_injection::InvalidBehavior;
use symfony_dependency_injection::loader::{self, SharedContainer};
use symfony_doctrine_bridge::form::values::ObjectManagerObject;
use symfony_doctrine_bridge::middleware::debug::{DebugDataHolder, Query};
use symfony_http_foundation::request::Request;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::data_collector::{DataCollectorInterface, LateDataCollectorInterface};
use symfony_http_kernel::profiler::services::collector_of;

use crate::test_case::create_xml_bundle_test_container;

const FIRST_ENTITY: &str = "TestBundle\\Test\\Entity\\Test1";
const SECOND_ENTITY: &str = "TestBundle\\Test\\Entity\\Test2";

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
    EntityManager::create(connection, config, Some(Arc::new(EventManager::new()))).unwrap()
}

/// `createCollector($managers, $shouldValidateSchema, $debugDataHolder)`.
fn create_collector(
    managers: Vec<(String, Arc<dyn ObjectManager>)>,
    should_validate_schema: bool,
    debug_data_holder: Option<Arc<DebugDataHolder>>,
) -> DoctrineDataCollector {
    create_collector_with(managers, should_validate_schema, debug_data_holder, &[])
}

/// `createCollector($managers, $shouldValidateSchema, $debugDataHolder,
/// $secondLevelCacheManagers)`.
fn create_collector_with(
    managers: Vec<(String, Arc<dyn ObjectManager>)>,
    should_validate_schema: bool,
    debug_data_holder: Option<Arc<DebugDataHolder>>,
    second_level_cache_managers: &[String],
) -> DoctrineDataCollector {
    DoctrineDataCollector::new(
        Arc::new(StubRegistry { managers }),
        should_validate_schema,
        debug_data_holder,
        second_level_cache_managers,
    )
}

/// `createStub(ClassMetadataFactory::class)`: `getLoadedMetadata()` and
/// `getMetadataFor()` as the test configures them; `isTransient()` is
/// `false`.
struct StubClassMetadataFactory {
    loaded_metadata: Vec<Arc<ClassMetadata>>,
    metadata_for: Option<String>,
    /// The calls of `getLoadedMetadata()`.
    calls: Arc<AtomicUsize>,
}

impl ClassMetadataFactorySubclass for StubClassMetadataFactory {
    fn get_metadata_for(
        &self,
        this: &OrmClassMetadataFactory,
        class_name: &str,
    ) -> Result<Arc<ClassMetadata>, Thrown> {
        self.metadata_for.as_ref().map_or_else(
            || this.parent_get_metadata_for(class_name),
            |message| {
                Err(Thrown::new(
                    "Doctrine\\Persistence\\Mapping\\MappingException",
                    message.as_str(),
                    0,
                ))
            },
        )
    }

    fn is_transient(
        &self,
        _this: &OrmClassMetadataFactory,
        _class_name: &str,
    ) -> Result<bool, Thrown> {
        Ok(false)
    }

    fn get_loaded_metadata(
        &self,
        _this: &OrmClassMetadataFactory,
    ) -> Vec<(String, Arc<ClassMetadata>)> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.loaded_metadata
            .iter()
            .enumerate()
            .map(|(i, metadata)| (i.to_string(), Arc::clone(metadata)))
            .collect()
    }
}

/// The unit of work's `getIdentityMap()`, stubbed.
struct StubIdentityMap(Vec<(String, Vec<(String, Object)>)>);

impl UnitOfWorkOverrides for StubIdentityMap {
    fn get_identity_map(
        &self,
        _unit_of_work: &UnitOfWork,
    ) -> Option<Vec<(String, Vec<(String, Object)>)>> {
        Some(self.0.clone())
    }
}

/// `createStub(EntityManagerInterface::class)` with `getMetadataFactory()`,
/// `getConfiguration()` and `getUnitOfWork()` configured: a decorator of
/// an [`entity_manager()`] whose factory is `factory` (`getClassMetadata()`
/// and `isTransient()` ask it, as `SchemaValidator` asks the manager's
/// factory) and whose unit of work gives `identity_map`.
struct StubbedEntityManager {
    wrapped: Arc<dyn EntityManagerInterface>,
    factory: Arc<OrmClassMetadataFactory>,
}

impl StubbedEntityManager {
    /// The stub, as the registry's manager.
    fn stub(
        factory: StubClassMetadataFactory,
        identity_map: Vec<(String, Vec<(String, Object)>)>,
    ) -> Arc<dyn ObjectManager> {
        let wrapped: Arc<dyn EntityManagerInterface> = entity_manager();
        wrapped
            .get_unit_of_work()
            .set_overrides(Some(Arc::new(StubIdentityMap(identity_map))));
        Arc::new(Decorated(Self {
            wrapped,
            factory: Arc::new(OrmClassMetadataFactory::new_subclass(
                "Doctrine\\ORM\\Mapping\\ClassMetadataFactory",
                Arc::new(factory),
            )),
        }))
    }
}

impl EntityManagerDecorator for StubbedEntityManager {
    fn wrapped(&self) -> &Arc<dyn EntityManagerInterface> {
        &self.wrapped
    }

    fn get_metadata_factory(&self) -> &Arc<OrmClassMetadataFactory> {
        &self.factory
    }

    fn get_class_metadata(&self, class_name: &str) -> Result<Arc<ClassMetadata>, Thrown> {
        self.factory.get_metadata_for(class_name)
    }

    fn is_transient(&self, class_name: &str) -> Result<bool, Thrown> {
        self.factory.is_transient(class_name)
    }
}

/// An entity manager whose `getMetadataFactory()` must not be called.
struct NoMetadataFactory(Arc<dyn EntityManagerInterface>);

impl EntityManagerDecorator for NoMetadataFactory {
    fn wrapped(&self) -> &Arc<dyn EntityManagerInterface> {
        &self.0
    }

    fn get_metadata_factory(&self) -> &Arc<OrmClassMetadataFactory> {
        panic!("getMetadataFactory() was not expected to be called.")
    }
}

/// `new stdClass()`.
fn std_class() -> Object {
    match StdClass::object(PhpArray::new()) {
        Value::Object(object) => object,
        _ => unreachable!("an object"),
    }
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
    usleep(execution_ms * 1_000);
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
    // $manager->expects($this->never())->method('getMetadataFactory')
    let manager: Arc<dyn ObjectManager> = Arc::new(Decorated(NoMetadataFactory(entity_manager())));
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
        default.keys().map(Key::to_value).collect::<Vec<_>>(),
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
    let _clock = mock_at(1_500_000_000.0);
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
    let _clock = mock_at(1_500_000_000.0);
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

#[test]
fn testCollectEntities() {
    let calls = Arc::new(AtomicUsize::new(0));
    let manager = StubbedEntityManager::stub(
        StubClassMetadataFactory {
            loaded_metadata: vec![
                Arc::new(create_entity_metadata(FIRST_ENTITY)),
                Arc::new(create_entity_metadata(SECOND_ENTITY)),
                Arc::new(create_entity_metadata(FIRST_ENTITY)),
            ],
            metadata_for: None,
            calls: Arc::clone(&calls),
        },
        vec![
            (FIRST_ENTITY.to_owned(), vec![("0".to_owned(), std_class())]),
            (
                SECOND_ENTITY.to_owned(),
                vec![("0".to_owned(), std_class()), ("1".to_owned(), std_class())],
            ),
        ],
    );
    let mut collector = create_collector(
        vec![("default".to_owned(), manager)],
        true,
        Some(Arc::new(DebugDataHolder::new())),
    );

    collect(&mut collector);

    // $factory->expects($this->once())->method('getLoadedMetadata')
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    let entities = collector.get_entities();
    let Some(Value::Array(default)) = entities.get(&Key::from("default")) else {
        panic!("assertArrayHasKey('default', $entities)");
    };
    assert_eq!(default.len(), 2);
    assert_eq!(collector.get_managed_entity_count(), 3);
}

/// `$container->get($id)` of a container shared as a kernel holds it:
/// the builder makes the lazy entity managers only once it is shared.
fn get_shared(container: &SharedContainer, id: &str) -> Value {
    loader::lock(container)
        .get(id, InvalidBehavior::Exception)
        .unwrap_or_else(|e| panic!("{id}: {}: {}", e.class(), e.message()))
        .unwrap_or_else(|| panic!("{id} is not set"))
}

/// `self::isUninitializedLazyObject($em)`: the ORM's lazy ghost of an
/// entity manager, not initialized yet.
fn is_uninitialized_lazy_object(em: &Value) -> bool {
    ObjectManagerObject::entity_manager_of(em).is_some_and(|em| em.is_uninitialized_lazy_object())
}

#[test]
fn testCollectDoesNotInitializeUnusedLazyManagers() {
    let Some(container) = create_xml_bundle_test_container(None) else {
        return;
    };
    let container = loader::shared(container);
    loader::lock(&container).set_shared(Arc::downgrade(&container));
    let em = get_shared(&container, "doctrine.orm.default_entity_manager");
    let collector =
        collector_of(&get_shared(&container, "data_collector.doctrine")).expect("a data collector");
    let mut guard = collector.lock().unwrap();
    let collector = guard
        .as_any_mut()
        .downcast_mut::<DoctrineDataCollector>()
        .expect("DoctrineDataCollector");
    assert!(is_uninitialized_lazy_object(&em));

    collector.collect(&Request::default(), &Response::default(), None);
    assert!(is_uninitialized_lazy_object(&em));

    LateDataCollectorInterface::late_collect(collector);
    assert!(is_uninitialized_lazy_object(&em));

    assert_eq!(
        php_array!["default" => PhpArray::new()],
        collector.get_entities()
    );
    assert_eq!(PhpArray::new(), collector.get_mapping_errors());
    assert_eq!(
        php_array!["default" => PhpArray::new()],
        collector.get_managed_entity_count_by_class()
    );
    assert!(!collector.get_cache_enabled());
    drop(guard);
}

#[test]
fn testCollectReportsSecondLevelCacheOfUnusedLazyManagers() {
    let config = Configuration::new();
    config.set_metadata_driver_impl(Arc::new(
        AttributeDriver::new(Vec::<String>::new(), true).unwrap(),
    ));
    let params = php_array! { "driver" => "pdo_sqlite", "memory" => true };
    let connection = Arc::new(DriverManager::get_connection(params, None).unwrap());
    let manager: Arc<dyn ObjectManager> = EntityManager::new_lazy_ghost(
        connection,
        config,
        None,
        Arc::new(|_| panic!("The entity manager should not be initialized.")),
    )
    .unwrap();
    let mut collector = create_collector_with(
        vec![("default".to_owned(), manager)],
        true,
        None,
        &["default".to_owned()],
    );

    collect(&mut collector);

    assert!(collector.get_cache_enabled());
    assert_eq!(
        collector.get_cache_counts(),
        php_array! { "puts" => 0, "hits" => 0, "misses" => 0 }
    );
}

#[test]
fn testLateCollectReportsMappingExceptions() {
    let metadata = create_entity_metadata(FIRST_ENTITY);
    metadata
        .write()
        .map_many_to_one(php_array! {
            "fieldName" => "broken",
            "targetEntity" => "stdClass",
        })
        .unwrap();
    let manager = StubbedEntityManager::stub(
        StubClassMetadataFactory {
            loaded_metadata: vec![Arc::new(metadata)],
            metadata_for: Some("Broken mapping.".to_owned()),
            calls: Arc::default(),
        },
        Vec::new(),
    );
    let mut collector = create_collector(vec![("default".to_owned(), manager)], true, None);

    collect(&mut collector);
    collector.late_collect();

    assert_eq!(
        collector.get_mapping_errors(),
        php_array! {
            "default" => php_array! {
                FIRST_ENTITY => PhpArray::list([Value::from("Broken mapping.")]),
            },
        }
    );
}

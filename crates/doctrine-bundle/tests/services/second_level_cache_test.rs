//! The second level cache of an entity manager of a booted kernel, with
//! regions of every kind and loggers, against what PHP recorded
//! (`data/second_level_cache.json`, `scripts/record.sh second-level-cache`).
//!
//! Upstream: none
#![allow(
    clippy::disallowed_types,
    reason = "the container and the ORM share their objects as Arcs"
)]

use std::any::Any;
use std::sync::Arc;

use php2rs_compatibility_tools::value as php_value;
use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, php_array};
use php2rs_doctrine_doctrinebundle::data_collector::DoctrineDataCollector;
use php2rs_doctrine_doctrinebundle::services::run_time_classes;
use php2rs_doctrine_orm::abstract_query::HYDRATE_OBJECT;
use php2rs_doctrine_orm::cache::logging::{CacheLogger, CacheLoggerChain, StatisticsCacheLogger};
use php2rs_doctrine_orm::cache::{DefaultRegion, FileLockRegion, Region};
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rs_doctrine_orm::mapping::class_metadata::{CACHE_USAGE_READ_ONLY, CACHE_USAGE_READ_WRITE};
use php2rs_doctrine_orm::object::construct;
use php2rs_doctrine_orm::run_now::run_now;
use php2rs_doctrine_orm::tools::SchemaTool;
use serde_json::{Value as Json, json};
use symfony_dependency_injection::compiler::{Pass, PassType};
use symfony_dependency_injection::container_builder::ContainerBuilder;
use symfony_dependency_injection::exception::Result;
use symfony_dependency_injection::kernel::KernelInterface as _;
use symfony_dependency_injection::service_object::initialize_lazy_object;
use symfony_dependency_injection::{Reference, recorded_classes};
use symfony_doctrine_bridge::form::values::ObjectManagerObject;
use symfony_http_foundation::request::Request;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::data_collector::DataCollectorInterface as _;
use symfony_http_kernel::profiler::services::collector_of;

use crate::test_case_all_public_compiler_pass::TestCaseAllPublicCompilerPass;
use crate::test_kernel::{TestKernel, doctrine_orm, get};

const DEFAULT_ENTITY: &str =
    "Fixtures\\Bundles\\RepositoryServiceBundle\\Entity\\TestDefaultRepoEntity";
const CUSTOM_ENTITY: &str =
    "Fixtures\\Bundles\\RepositoryServiceBundle\\Entity\\TestCustomClassRepoEntity";

/// Declares the recorded classes that a kernel without a second level
/// cache or a profiler does not load (`data/kernel.json` has only those it
/// loads): PHP's autoloader finds them when a container uses them.
fn declare_more_classes(container: &mut ContainerBuilder) {
    let recorded: Json = serde_json::from_str(include_str!("../data/extension.json")).unwrap();
    let mut classes = (*container.class_registry()).clone();
    for class in recorded["classes"].as_array().unwrap() {
        if classes.class(class["name"].as_str().unwrap()).is_none() {
            classes.add_class(recorded_classes::class(class, "vendor:/").unwrap());
        }
    }
    classes.adopt_implementations(&run_time_classes());
    container.set_class_registry(Arc::new(classes));
}

/// The configuration of the recorder.
fn configure(container: &mut ContainerBuilder) -> Result<()> {
    declare_more_classes(container);
    // The recorder gets the collector from the profiler; here it is a
    // public service.
    container.get_compiler_pass_config().add_pass(
        Pass::new(TestCaseAllPublicCompilerPass),
        PassType::BeforeOptimization,
        0,
    );
    let pool = || php_array!["type" => "pool", "pool" => "app.pool"];
    container.register(
        "app.pool",
        Some("Symfony\\Component\\Cache\\Adapter\\ArrayAdapter"),
    )?;
    container
        .register(
            "app.region",
            Some("Doctrine\\ORM\\Cache\\Region\\DefaultRegion"),
        )?
        .set_arguments(PhpArray::list([
            "service_region".into(),
            Reference::new("app.pool").into(),
            5.into(),
        ]));
    container
        .register(
            "app.cache_logger",
            Some("Doctrine\\ORM\\Cache\\Logging\\StatisticsCacheLogger"),
        )?
        .set_public(true);
    doctrine_orm(
        container,
        php_array!["second_level_cache" => php_array![
            "enabled" => true,
            "log_enabled" => true,
            "region_lifetime" => 100,
            "region_lock_lifetime" => 10,
            "region_cache_driver" => pool(),
            "regions" => php_array![
                "my_region" => php_array!["lifetime" => 7, "cache_driver" => pool()],
                "my_lock" => php_array!["type" => "filelock", "lock_lifetime" => 50, "cache_driver" => pool()],
                "service_region" => php_array!["type" => "service", "service" => "app.region"],
            ],
            "loggers" => php_array!["app" => php_array!["service" => "app.cache_logger"]],
        ]],
    )
}

fn statistics(logger: &Arc<dyn CacheLogger>) -> &StatisticsCacheLogger {
    (logger.as_ref() as &dyn Any)
        .downcast_ref()
        .expect("StatisticsCacheLogger")
}

fn region_class(region: &Arc<dyn Region>) -> &'static str {
    let region: &dyn Any = region.as_ref();
    if region.is::<DefaultRegion>() {
        "Doctrine\\ORM\\Cache\\Region\\DefaultRegion"
    } else if region.is::<FileLockRegion>() {
        "Doctrine\\ORM\\Cache\\Region\\FileLockRegion"
    } else {
        "another region"
    }
}

/// `json_encode($array)`, whose arrays with keys are objects.
fn json_map(array: &PhpArray) -> Json {
    array
        .iter()
        .map(|(key, value)| {
            let value = match value {
                php_value::Value::Array(array) => json_map(array),
                other => json!(to_int(other)),
            };
            (
                key.to_value()
                    .to_php_string()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned(),
                value,
            )
        })
        .collect::<serde_json::Map<_, _>>()
        .into()
}

fn find(em: &dyn EntityManagerInterface, class: &str, id: i64) -> Option<Object> {
    run_now(em.find(class, id.into())).unwrap()
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "the steps of the recorder, in its order"
)]
fn regions_loggers_and_counts_are_those_of_php() {
    let recorded: Json =
        serde_json::from_str(include_str!("../data/second_level_cache.json")).unwrap();
    let kernel = TestKernel::with(configure).boot();
    let container = kernel.get_container().unwrap();
    let service =
        initialize_lazy_object(&get(&container, "doctrine.orm.default_entity_manager")).unwrap();
    let em = ObjectManagerObject::entity_manager_of(&service).unwrap();

    for (class, usage, region) in [
        (DEFAULT_ENTITY, CACHE_USAGE_READ_ONLY, "my_region"),
        (CUSTOM_ENTITY, CACHE_USAGE_READ_WRITE, "my_lock"),
    ] {
        em.get_class_metadata(class)
            .unwrap()
            .write()
            .enable_cache(php_array!["usage" => usage, "region" => region]);
    }
    let classes = [DEFAULT_ENTITY, CUSTOM_ENTITY].map(|c| em.get_class_metadata(c).unwrap());
    run_now(SchemaTool::new(&em).create_schema(&classes)).unwrap();

    let cache = em
        .get_configuration()
        .get_second_level_cache_configuration()
        .unwrap();
    let chain = cache.get_cache_logger().unwrap();
    let chain = (chain.as_ref() as &dyn Any)
        .downcast_ref::<CacheLoggerChain>()
        .unwrap();
    let app = chain.get_logger("app").unwrap();

    let collector = collector_of(&get(&container, "data_collector.doctrine")).unwrap();
    let mut steps = Vec::new();
    let mut step = |name: &str| {
        em.clear().unwrap();
        let mut guard = collector.lock().unwrap();
        let collector = guard
            .as_any_mut()
            .downcast_mut::<DoctrineDataCollector>()
            .unwrap();
        collector.collect(&Request::default(), &Response::default(), None);
        let app = statistics(&app);
        steps.push(json!([
            name,
            collector.get_cache_enabled(),
            json_map(&collector.get_cache_counts()),
            json_map(&collector.get_cache_regions()),
            [
                app.get_put_count(),
                app.get_hit_count(),
                app.get_miss_count()
            ],
        ]));
        drop(guard);
    };
    step("start");

    for class in [DEFAULT_ENTITY, DEFAULT_ENTITY, CUSTOM_ENTITY] {
        em.persist(&construct(class, &[]).unwrap()).unwrap();
    }
    run_now(em.flush()).unwrap();
    step("flush");

    assert!(find(em.as_ref(), DEFAULT_ENTITY, 1).is_some());
    assert!(find(em.as_ref(), DEFAULT_ENTITY, 99).is_none());
    assert!(find(em.as_ref(), CUSTOM_ENTITY, 1).is_some());
    step("find");

    let query = || {
        let query = em.create_query(&format!("SELECT e FROM {DEFAULT_ENTITY} e"));
        query.set_cacheable(true);
        query
    };
    run_now(query().get_result(HYDRATE_OBJECT)).unwrap();
    step("query");
    run_now(query().get_result(HYDRATE_OBJECT)).unwrap();
    step("query again");
    let in_region = query();
    in_region.set_cache_region("service_region");
    run_now(in_region.get_result(HYDRATE_OBJECT)).unwrap();
    step("query in another region");

    let entity = find(em.as_ref(), CUSTOM_ENTITY, 1).unwrap();
    run_now(em.remove(&entity)).unwrap();
    run_now(em.flush()).unwrap();
    step("remove");

    assert!(find(em.as_ref(), CUSTOM_ENTITY, 1).is_none());
    step("find removed");

    let recorded_steps = recorded["steps"].as_array().unwrap();
    assert_eq!(recorded_steps.len(), steps.len());
    for (recorded, step) in recorded_steps.iter().zip(&steps) {
        assert_eq!(recorded, step);
    }

    let orm_cache = em.get_cache().unwrap();
    for (class, region) in recorded["regions"].as_object().unwrap() {
        let actual = orm_cache.get_entity_cache_region(class).unwrap().unwrap();
        assert_eq!(*region, json!([region_class(&actual), actual.get_name()]));
    }

    let regions = cache.get_regions_configuration();
    for (name, lifetimes) in recorded["lifetimes"].as_object().unwrap() {
        assert_eq!(
            *lifetimes,
            json!([regions.get_lifetime(name), regions.get_lock_lifetime(name)]),
            "{name}"
        );
    }

    let loggers = chain.get_loggers();
    let names: Vec<_> = loggers.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(["statistics", "app"], names[..]);
    for (_, logger) in &loggers {
        statistics(logger);
    }
    kernel.shutdown().unwrap();
}

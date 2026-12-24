//! Port of `DataCollector\DoctrineDataCollector`: the bridge's collector
//! (the queries, connections and managers), with the entities of each
//! manager, their mapping errors, the managed entity counts and the
//! second level cache.
//!
//! The bridge's collector is held, not extended: `collect()` runs it
//! first, and its data (`getQueries()`) is read through it. A manager
//! that is an uninitialized lazy ghost (the ORM's
//! `EntityManager::is_uninitialized_lazy_object()`) is not inspected.
//! A class has no source file, so `file` and `line` of an
//! entity are `false`, as for a PHP internal class.
//!
//! Upstream: doctrine/doctrine-bundle src/DataCollector/DoctrineDataCollector.php

#![expect(
    clippy::disallowed_types,
    reason = "the registry, its managers and the debug data holder are shared (Arc), as PHP shares the objects"
)]

use std::any::Any;
use std::cmp::Ordering;
use std::sync::Arc;
use std::{fmt, mem};

use php2rs_compatibility_tools::value::ops::to_float;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value};
use php2rs_doctrine_orm::cache::logging::{CacheLogger, CacheLoggerChain, StatisticsCacheLogger};
use php2rs_doctrine_orm::entity_manager_interface::{EntityManagerInterface, entity_manager_of};
use php2rs_doctrine_orm::mapping::ClassMetadata;
use php2rs_doctrine_orm::tools::schema_validator::SchemaValidator;
use php2rs_doctrine_persistence::ManagerRegistry;
use symfony_doctrine_bridge::data_collector::DoctrineDataCollector as BaseCollector;
use symfony_doctrine_bridge::middleware::debug::DebugDataHolder;
use symfony_http_foundation::request::Request;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::data_collector::DataCollectorInterface;
use symfony_http_kernel::data_collector::late_data_collector_interface::LateDataCollectorInterface;
use symfony_http_kernel::exception::Throwable;
use symfony_http_kernel::profiler::ProfiledCollector;

/// The classes to validate of a manager.
type ClassesToValidate = (Arc<dyn EntityManagerInterface>, Vec<Arc<ClassMetadata>>);

/// `DoctrineDataCollector`.
#[derive(Clone)]
pub struct DoctrineDataCollector {
    parent: BaseCollector,
    registry: Arc<dyn ManagerRegistry>,
    should_validate_schema: bool,
    /// `$secondLevelCacheManagers`.
    second_level_cache_managers: Vec<String>,
    /// `$this->data` beyond the bridge's: `entities`, `errors`, `caches`
    /// and `entityCounts`.
    data: PhpArray,
    invalid_entity_count: Option<i64>,
    managed_entity_count: Option<i64>,
    grouped_queries: Option<PhpArray>,
    classes_to_validate: Vec<(String, ClassesToValidate)>,
}

impl fmt::Debug for DoctrineDataCollector {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DoctrineDataCollector")
            .field("parent", &self.parent)
            .field("data", &self.data)
            .finish_non_exhaustive()
    }
}

/// `['puts' => 0, 'hits' => 0, 'misses' => 0]`.
fn counts() -> PhpArray {
    let mut counts = PhpArray::new();
    for key in ["puts", "hits", "misses"] {
        counts.insert(key, Value::Int(0));
    }
    counts
}

/// `['puts' => [], 'hits' => [], 'misses' => []]`.
fn regions() -> PhpArray {
    let mut regions = PhpArray::new();
    for key in ["puts", "hits", "misses"] {
        regions.insert(key, Value::Array(PhpArray::new()));
    }
    regions
}

/// `$counts[$key] += $count` (`0` when it is not set).
fn add_count(counts: &mut PhpArray, key: &str, count: i64) {
    let sum = int(counts.get(&Key::from(key))) + count;
    counts.insert(key, Value::Int(sum));
}

/// The logger `statistics` of the manager's cache logger chain.
fn statistics_logger(em: &Arc<dyn EntityManagerInterface>) -> Option<Arc<dyn CacheLogger>> {
    let logger = em
        .get_configuration()
        .get_second_level_cache_configuration()?
        .get_cache_logger()?;
    (logger.as_ref() as &dyn Any)
        .downcast_ref::<CacheLoggerChain>()?
        .get_logger("statistics")
}

fn array(value: Option<&Value>) -> PhpArray {
    match value {
        Some(Value::Array(array)) => array.clone(),
        _ => PhpArray::new(),
    }
}

fn float(value: Option<&Value>) -> f64 {
    match value {
        Some(Value::Float(float)) => *float,
        Some(value) => to_float(value),
        None => 0.0,
    }
}

const fn int(value: Option<&Value>) -> i64 {
    match value {
        Some(Value::Int(int)) => *int,
        _ => 0,
    }
}

fn len(array: &PhpArray) -> i64 {
    i64::try_from(array.len()).unwrap_or(i64::MAX)
}

/// `executionTimePercentage()`.
fn execution_time_percentage(execution_time_ms: f64, total_execution_time_ms: f64) -> f64 {
    if total_execution_time_ms == 0.0 {
        return 0.0;
    }

    execution_time_ms / total_execution_time_ms * 100.0
}

impl DoctrineDataCollector {
    /// `Doctrine\Bundle\DoctrineBundle\DataCollector\DoctrineDataCollector`.
    pub const CLASS: &'static str =
        "Doctrine\\Bundle\\DoctrineBundle\\DataCollector\\DoctrineDataCollector";

    /// `new DoctrineDataCollector($registry, $shouldValidateSchema,
    /// $debugDataHolder, $secondLevelCacheManagers)`.
    ///
    /// `$secondLevelCacheManagers` names the managers whose second level
    /// cache is reported while they are uninitialized lazy objects.
    #[must_use]
    pub fn new(
        registry: Arc<dyn ManagerRegistry>,
        should_validate_schema: bool,
        debug_data_holder: Option<Arc<DebugDataHolder>>,
        second_level_cache_managers: &[String],
    ) -> Self {
        let debug_data_holder =
            debug_data_holder.unwrap_or_else(|| Arc::new(DebugDataHolder::new()));

        Self {
            parent: BaseCollector::new(Arc::clone(&registry), debug_data_holder),
            registry,
            should_validate_schema,
            second_level_cache_managers: second_level_cache_managers.to_vec(),
            data: PhpArray::new(),
            invalid_entity_count: None,
            managed_entity_count: None,
            grouped_queries: None,
            classes_to_validate: Vec::new(),
        }
    }

    /// The bridge's collector.
    #[must_use]
    pub const fn parent(&self) -> &BaseCollector {
        &self.parent
    }

    fn data(&self, key: &str) -> PhpArray {
        array(self.data.get(&Key::from(key)))
    }

    /// `getEntities()`.
    #[must_use]
    pub fn get_entities(&self) -> PhpArray {
        self.data("entities")
    }

    /// `getMappingErrors()`.
    #[must_use]
    pub fn get_mapping_errors(&self) -> PhpArray {
        self.data("errors")
    }

    fn cache_count(&self, key: &str) -> i64 {
        int(self.get_cache_counts().get(&Key::from(key)))
    }

    /// `getCacheHitsCount()`.
    #[must_use]
    pub fn get_cache_hits_count(&self) -> i64 {
        self.cache_count("hits")
    }

    /// `getCachePutsCount()`.
    #[must_use]
    pub fn get_cache_puts_count(&self) -> i64 {
        self.cache_count("puts")
    }

    /// `getCacheMissesCount()`.
    #[must_use]
    pub fn get_cache_misses_count(&self) -> i64 {
        self.cache_count("misses")
    }

    /// `getCacheEnabled()`.
    #[must_use]
    pub fn get_cache_enabled(&self) -> bool {
        matches!(
            self.data("caches").get(&Key::from("enabled")),
            Some(Value::Bool(true))
        )
    }

    /// `getCacheRegions()`.
    #[must_use]
    pub fn get_cache_regions(&self) -> PhpArray {
        array(self.data("caches").get(&Key::from("regions")))
    }

    /// `getCacheCounts()`.
    #[must_use]
    pub fn get_cache_counts(&self) -> PhpArray {
        array(self.data("caches").get(&Key::from("counts")))
    }

    /// `getInvalidEntityCount()`.
    pub fn get_invalid_entity_count(&mut self) -> i64 {
        let errors = self.data("errors");
        *self
            .invalid_entity_count
            .get_or_insert_with(|| errors.values().map(|e| len(&array(Some(e)))).sum())
    }

    /// `getManagedEntityCount()`.
    pub fn get_managed_entity_count(&mut self) -> i64 {
        let entity_counts = self.data("entityCounts");
        *self.managed_entity_count.get_or_insert_with(|| {
            entity_counts
                .values()
                .map(|entities| {
                    array(Some(entities))
                        .values()
                        .map(|n| int(Some(n)))
                        .sum::<i64>()
                })
                .sum()
        })
    }

    /// `getManagedEntityCountByClass()`.
    #[must_use]
    pub fn get_managed_entity_count_by_class(&self) -> PhpArray {
        self.data("entityCounts")
    }

    /// `getGroupedQueries()`.
    pub fn get_grouped_queries(&mut self) -> PhpArray {
        if let Some(grouped_queries) = &self.grouped_queries {
            return grouped_queries.clone();
        }

        let mut grouped_queries: Vec<(Key, Vec<PhpArray>)> = Vec::new();
        let mut total_execution_ms = 0.0;
        for (connection, queries) in self.parent.get_queries().iter() {
            let mut connection_grouped_queries: Vec<(Value, PhpArray)> = Vec::new();
            for (i, query) in array(Some(queries)).iter() {
                let query = array(Some(query));
                let key = query.get(&Key::from("sql")).cloned().unwrap_or(Value::Null);
                let found = connection_grouped_queries
                    .iter()
                    .position(|(sql, _)| *sql == key);
                let position = found.unwrap_or_else(|| {
                    let mut grouped = query.clone();
                    grouped.insert("executionMS", Value::Int(0));
                    grouped.insert("count", Value::Int(0));
                    // "Explain query" relies on query index in 'queries'.
                    grouped.insert("index", i.to_value());
                    connection_grouped_queries.push((key, grouped));
                    connection_grouped_queries.len() - 1
                });

                let execution_ms = float(query.get(&Key::from("executionMS")));
                if let Some((_, grouped)) = connection_grouped_queries.get_mut(position) {
                    let sum = float(grouped.get(&Key::from("executionMS"))) + execution_ms;
                    grouped.insert("executionMS", Value::Float(sum));
                    let count = int(grouped.get(&Key::from("count"))) + 1;
                    grouped.insert("count", Value::Int(count));
                }
                total_execution_ms += execution_ms;
            }

            let mut connection_grouped_queries: Vec<PhpArray> = connection_grouped_queries
                .into_iter()
                .map(|(_, query)| query)
                .collect();
            connection_grouped_queries.sort_by(|a, b| {
                let (a, b) = (
                    float(a.get(&Key::from("executionMS"))),
                    float(b.get(&Key::from("executionMS"))),
                );
                b.partial_cmp(&a).unwrap_or(Ordering::Equal)
            });
            grouped_queries.push((connection.clone(), connection_grouped_queries));
        }

        let mut result = PhpArray::new();
        for (connection, queries) in grouped_queries {
            let list = queries.into_iter().map(|mut query| {
                let execution_ms = float(query.get(&Key::from("executionMS")));
                query.insert(
                    "executionPercent",
                    Value::Float(execution_time_percentage(execution_ms, total_execution_ms)),
                );
                Value::Array(query)
            });
            result.insert(connection, Value::Array(PhpArray::list(list)));
        }

        self.grouped_queries = Some(result.clone());
        result
    }

    /// `getGroupedQueryCount()`.
    pub fn get_grouped_query_count(&mut self) -> i64 {
        self.get_grouped_queries()
            .values()
            .map(|queries| len(&array(Some(queries))))
            .sum()
    }
}

/// Adds what a logger counted, in total and by region.
fn add_statistics(
    statistics: &StatisticsCacheLogger,
    cache_counts: &mut PhpArray,
    cache_regions: &mut PhpArray,
) {
    for (key, count, by_region) in [
        (
            "puts",
            statistics.get_put_count(),
            statistics.get_regions_put(),
        ),
        (
            "hits",
            statistics.get_hit_count(),
            statistics.get_regions_hit(),
        ),
        (
            "misses",
            statistics.get_miss_count(),
            statistics.get_regions_miss(),
        ),
    ] {
        add_count(cache_counts, key, count);
        let mut counts = array(cache_regions.get(&Key::from(key)));
        for (region, count) in by_region {
            add_count(&mut counts, &region, count);
        }
        cache_regions.insert(key, Value::Array(counts));
    }
}

impl DataCollectorInterface for DoctrineDataCollector {
    fn collect(&mut self, request: &Request, response: &Response, exception: Option<&Throwable>) {
        self.parent.collect(request, response, exception);

        let mut entities = PhpArray::new();
        let mut entity_counts = PhpArray::new();
        self.classes_to_validate = Vec::new();
        let mut caches = PhpArray::new();
        caches.insert("enabled", Value::Bool(false));
        caches.insert("log_enabled", Value::Bool(false));
        let mut cache_counts = counts();
        let mut cache_regions = regions();

        // A registry that cannot give its managers has none to report.
        let managers = self.registry.get_managers().unwrap_or_default();
        for (name, em) in managers {
            let Some(em) = entity_manager_of(em) else {
                continue;
            };
            let key = Key::from(name.as_str());
            if self.should_validate_schema {
                entities.insert(key.clone(), Value::Array(PhpArray::new()));
            }

            entity_counts.insert(key.clone(), Value::Array(PhpArray::new()));

            // A manager that was not used during the request has nothing to report
            if em.is_uninitialized_lazy_object() {
                if self.second_level_cache_managers.contains(&name) {
                    caches.insert("enabled", Value::Bool(true));
                }

                continue;
            }

            if self.should_validate_schema {
                let factory = em.get_metadata_factory();
                let mut classes = Vec::new();
                let mut manager_entities = PhpArray::new();

                for (_, class) in factory.get_loaded_metadata() {
                    let class_name = class.read().name.clone();
                    let class_key = Key::from(class_name.as_str());
                    if manager_entities.get(&class_key).is_some() {
                        continue;
                    }

                    classes.push(class);
                    let mut entity = PhpArray::new();
                    entity.insert("class", Value::from(class_name.as_str()));
                    entity.insert("file", Value::Bool(false));
                    entity.insert("line", Value::Bool(false));
                    manager_entities.insert(class_key, Value::Array(entity));
                }

                entities.insert(key.clone(), Value::Array(manager_entities));
                self.classes_to_validate
                    .push((name, (Arc::clone(&em), classes)));
            }

            let mut counts: Vec<(String, i64)> = em
                .get_unit_of_work()
                .get_identity_map()
                .into_iter()
                .map(|(class_name, entity_list)| (class_name, len_of(&entity_list)))
                .collect();

            // Sort entities by count (in descending order)
            counts.sort_by(|(_, a), (_, b)| b.cmp(a));
            let mut manager_counts = PhpArray::new();
            for (class_name, count) in counts {
                manager_counts.insert(class_name.as_str(), Value::Int(count));
            }
            entity_counts.insert(key, Value::Array(manager_counts));

            if !em.get_configuration().is_second_level_cache_enabled() {
                continue;
            }

            caches.insert("enabled", Value::Bool(true));

            let Some(logger) = statistics_logger(&em) else {
                continue;
            };
            let Some(statistics) =
                (logger.as_ref() as &dyn Any).downcast_ref::<StatisticsCacheLogger>()
            else {
                continue;
            };
            caches.insert("log_enabled", Value::Bool(true));

            add_statistics(statistics, &mut cache_counts, &mut cache_regions);
        }
        caches.insert("counts", Value::Array(cache_counts));
        caches.insert("regions", Value::Array(cache_regions));

        self.data = PhpArray::new();
        self.data.insert("entities", Value::Array(entities));
        self.data.insert("errors", Value::Array(PhpArray::new()));
        self.data.insert("caches", Value::Array(caches));
        self.data
            .insert("entityCounts", Value::Array(entity_counts));
        self.grouped_queries = None;
    }

    fn get_name(&self) -> String {
        self.parent.get_name()
    }

    fn reset(&mut self) {
        self.parent.reset();

        self.classes_to_validate = Vec::new();
    }
}

fn len_of<T>(list: &[T]) -> i64 {
    i64::try_from(list.len()).unwrap_or(i64::MAX)
}

impl LateDataCollectorInterface for DoctrineDataCollector {
    fn late_collect(&mut self) {
        let mut errors = PhpArray::new();

        for (name, (em, classes)) in mem::take(&mut self.classes_to_validate) {
            let validator = SchemaValidator::new(&em, true);
            let mut manager_errors = PhpArray::new();

            for class in classes {
                // Profiles are saved on kernel.terminate: report the error instead of losing the profile
                let class_errors = validator
                    .validate_class(&class)
                    .unwrap_or_else(|e| vec![e.message.to_string_lossy().into_owned()]);

                if class_errors.is_empty() {
                    continue;
                }

                let class_name = class.read().name.clone();
                manager_errors.insert(
                    class_name.as_str(),
                    Value::Array(PhpArray::list(class_errors.into_iter().map(Value::from))),
                );
            }

            if !manager_errors.is_empty() {
                errors.insert(name.as_str(), Value::Array(manager_errors));
            }
        }

        self.data.insert("errors", Value::Array(errors));
        self.invalid_entity_count = None;
    }
}

impl ProfiledCollector for DoctrineDataCollector {
    fn class(&self) -> &str {
        Self::CLASS
    }

    /// `__serialize()`: `$this->data` holds the bridge's data and this
    /// class's.
    fn serialize(&self) -> PhpArray {
        let mut serialized = ProfiledCollector::serialize(&self.parent);
        let mut data = array(serialized.get(&Key::from("data")));
        for (key, value) in self.data.iter() {
            data.insert(key.clone(), value.clone());
        }
        serialized.insert("data", Value::Array(data));
        serialized
    }

    fn clone_collector(&self) -> Box<dyn ProfiledCollector> {
        Box::new(self.clone())
    }

    fn late_collect(&mut self) -> bool {
        LateDataCollectorInterface::late_collect(self);
        true
    }

    fn template_methods(&self) -> Vec<&'static str> {
        vec![
            "getManagers",
            "getConnections",
            "getQueryCount",
            "getQueries",
            "getTime",
            "getEntities",
            "getMappingErrors",
            "getCacheHitsCount",
            "getCachePutsCount",
            "getCacheMissesCount",
            "getCacheEnabled",
            "getCacheRegions",
            "getCacheCounts",
            "getInvalidEntityCount",
            "getManagedEntityCount",
            "getManagedEntityCountByClass",
            "getGroupedQueries",
            "getGroupedQueryCount",
        ]
    }

    /// The getters that keep their result compute it again here: the
    /// templates only read the collector.
    fn call_template_method(&self, name: &str, _: &[Value]) -> Option<Result<Value, Thrown>> {
        Some(Ok(match name.to_ascii_lowercase().as_str() {
            "getmanagers" => Value::Array(self.parent.get_managers()),
            "getconnections" => Value::Array(self.parent.get_connections()),
            "getquerycount" => Value::Int(self.parent.get_query_count()),
            "getqueries" => Value::Array(self.parent.get_queries()),
            "gettime" => Value::Float(self.parent.get_time()),
            "getentities" => Value::Array(self.get_entities()),
            "getmappingerrors" => Value::Array(self.get_mapping_errors()),
            "getcachehitscount" => Value::Int(self.get_cache_hits_count()),
            "getcacheputscount" => Value::Int(self.get_cache_puts_count()),
            "getcachemissescount" => Value::Int(self.get_cache_misses_count()),
            "getcacheenabled" => Value::Bool(self.get_cache_enabled()),
            "getcacheregions" => Value::Array(self.get_cache_regions()),
            "getcachecounts" => Value::Array(self.get_cache_counts()),
            "getinvalidentitycount" => Value::Int(self.clone().get_invalid_entity_count()),
            "getmanagedentitycount" => Value::Int(self.clone().get_managed_entity_count()),
            "getmanagedentitycountbyclass" => {
                Value::Array(self.get_managed_entity_count_by_class())
            }
            "getgroupedqueries" => Value::Array(self.clone().get_grouped_queries()),
            "getgroupedquerycount" => Value::Int(self.clone().get_grouped_query_count()),
            _ => return None,
        }))
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

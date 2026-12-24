//! `ProfilerController::explainAction()`: its responses for a missing
//! profile, a missing query, a query that is not explainable and one that
//! fails, and the plan of an SQLite query given to the template. Upstream
//! has no test of it.
//!
//! Upstream: none

#![expect(
    clippy::disallowed_types,
    reason = "the controller shares its services (Arc)"
)]

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use php2rs_compatibility_tools::value::object::StdClass;
use php2rs_compatibility_tools::value::{Key, PhpArray, Thrown, Value, php_array};
use php2rs_doctrine_dbal::logging::parameter_type_value;
use php2rs_doctrine_dbal::{Connection, DriverManager, ParameterType, ParameterTypes};
use php2rs_doctrine_doctrinebundle::controller::{ProfilerController, ProfilerService};
use php2rs_doctrine_doctrinebundle::data_collector::DoctrineDataCollector;
use php2rs_doctrine_orm::run_now::run_now;
use symfony_doctrine_bridge::middleware::debug::{DebugDataHolder, Query};
use symfony_http_foundation::request::Request;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::data_collector::{DataCollectorInterface, LateDataCollectorInterface};
use symfony_http_kernel::exception::Throwable;
use symfony_http_kernel::profiler::collector::collector;
use symfony_http_kernel::profiler::{Profile, ProfileRef};
use symfony_twig_bridge::event_listener::TemplateRenderer;

use crate::stub_entity_manager::StubManagerRegistry;

/// A `Profiler` with one profile, `token`.
struct StubProfiler {
    profile: ProfileRef,
    disabled: AtomicUsize,
}

impl ProfilerService for StubProfiler {
    fn disable(&self) {
        self.disabled.fetch_add(1, Ordering::Relaxed);
    }

    fn load_profile(&self, token: &str) -> Result<Option<ProfileRef>, Throwable> {
        Ok((token == "token").then(|| Arc::clone(&self.profile)))
    }
}

/// A `Twig\Environment` that keeps what it is given.
#[derive(Default)]
struct RecordingTwig(Mutex<Vec<(String, PhpArray)>>);

impl TemplateRenderer for RecordingTwig {
    fn render(&self, name: &str, context: PhpArray) -> Result<Vec<u8>, twig::Error> {
        self.0.lock().unwrap().push((name.to_owned(), context));
        Ok(b"the plan".to_vec())
    }

    fn render_block(&self, _: &str, _: &str, _: PhpArray) -> Result<Vec<u8>, twig::Error> {
        panic!("explainAction() renders no block")
    }
}

fn connection() -> Arc<Connection> {
    let params = php_array! { "driver" => "pdo_sqlite", "memory" => true };
    let connection = DriverManager::get_connection(params, None).unwrap();
    run_now(async {
        connection
            .execute_statement(
                "CREATE TABLE foo (bar INTEGER)",
                &PhpArray::new(),
                &ParameterTypes::new(),
            )
            .await
            .map_err(|e| Thrown::new(e.class(), e.message().clone(), 0))
    })
    .unwrap();
    Arc::new(connection)
}

struct Fixture {
    controller: ProfilerController,
    twig: Arc<RecordingTwig>,
    profiler: Arc<StubProfiler>,
}

/// The controller, and a profile whose collector has the queries:
/// 0 explainable, 1 with a parameter that cannot be explained, 2 on a
/// table that does not exist.
fn fixture() -> Fixture {
    let debug_data_holder = Arc::new(DebugDataHolder::new());

    let mut query = Query::new("SELECT * FROM foo WHERE bar = ?");
    query.set_value(
        &Key::Int(1),
        Value::Int(1),
        parameter_type_value(ParameterType::Integer),
    );
    debug_data_holder.add_query("default", &query);

    let mut query = Query::new("SELECT * FROM foo WHERE bar = ?");
    query.set_values(&php_array![Value::Object(Arc::new(StdClass::from_array(
        PhpArray::new()
    )))]);
    debug_data_holder.add_query("default", &query);

    debug_data_holder.add_query("default", &Query::new("SELECT * FROM missing"));

    let registry = StubManagerRegistry::with_connection("default", connection());
    let mut data_collector =
        DoctrineDataCollector::new(Arc::clone(&registry), false, Some(debug_data_holder), &[]);
    data_collector.collect(&Request::default(), &Response::default(), None);
    data_collector.late_collect();

    let profile = Profile::new("token");
    profile.add_collector(collector(Box::new(data_collector)));

    let twig = Arc::new(RecordingTwig::default());
    let profiler = Arc::new(StubProfiler {
        profile,
        disabled: AtomicUsize::new(0),
    });
    let renderer: Arc<dyn TemplateRenderer> = twig.clone();
    let service: Arc<dyn ProfilerService> = profiler.clone();
    Fixture {
        controller: ProfilerController::new(renderer, registry, service),
        twig,
        profiler,
    }
}

fn content(response: &Response) -> String {
    response
        .get_content()
        .unwrap()
        .to_string_lossy()
        .into_owned()
}

#[test]
fn an_unknown_profile_is_not_found() {
    let fixture = fixture();
    let response = fixture
        .controller
        .explain_action("other", "default", 0)
        .unwrap();

    assert_eq!(404, response.get_status_code());
    assert_eq!("Profile not found.", content(&response));
    assert_eq!(1, fixture.profiler.disabled.load(Ordering::Relaxed));
}

#[test]
fn what_cannot_be_explained_says_so() {
    let fixture = fixture();
    for (connection_name, query, message) in [
        ("other", 0, "This query does not exist."),
        ("default", 9, "This query does not exist."),
        ("default", 1, "This query cannot be explained."),
        ("default", 2, "This query cannot be explained."),
    ] {
        let response = fixture
            .controller
            .explain_action("token", connection_name, query)
            .unwrap();
        assert_eq!(200, response.get_status_code());
        assert_eq!(message, content(&response), "{connection_name} {query}");
    }
    assert!(fixture.twig.0.lock().unwrap().is_empty());
}

#[test]
fn the_plan_of_an_sqlite_query_is_rendered() {
    let fixture = fixture();
    let response = fixture
        .controller
        .explain_action("token", "default", 0)
        .unwrap();

    assert_eq!("the plan", content(&response));

    let rendered = fixture.twig.0.lock().unwrap().clone();
    let [(name, context)] = rendered.as_slice() else {
        panic!("one template is rendered");
    };
    assert_eq!("@Doctrine/Collector/explain.html.twig", name);

    let Some(Value::Array(rows)) = context.get(&Key::from("data")) else {
        panic!("data is the rows of the plan");
    };
    let Some(Value::Array(row)) = rows.get(&Key::Int(0)) else {
        panic!("the plan has a row");
    };
    let detail = row.get(&Key::from("detail")).unwrap();
    assert!(
        detail
            .to_php_string()
            .unwrap()
            .to_string_lossy()
            .contains("foo"),
        "{detail:?}"
    );

    let Some(Value::Array(query)) = context.get(&Key::from("query")) else {
        panic!("query is the collected query");
    };
    assert_eq!(
        Some(&Value::from("SELECT * FROM foo WHERE bar = ?")),
        query.get(&Key::from("sql"))
    );
}

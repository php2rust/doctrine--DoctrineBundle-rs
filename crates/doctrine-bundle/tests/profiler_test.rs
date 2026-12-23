//! `ProfilerTest`: the profiler's panel, `Collector/db.html.twig`.
//!
//! The panel is the compiled `@Doctrine/Collector/db.html.twig`, with the
//! compiled views of the web profiler port.
//!
//! Upstream: doctrine/doctrine-bundle tests/ProfilerTest.php

#![expect(
    clippy::disallowed_types,
    reason = "Twig environments and extensions are Rc, and the services Arc"
)]

use std::rc::Rc;
use std::sync::Arc;

use doctrine_bundle::data_collector::DoctrineDataCollector;
use doctrine_bundle::twig::doctrine_extension::DoctrineExtension;
use doctrine_bundle::views;
use php_value::html::html_entity_decode;
use php_value::{Handle, Object, PhpArray, PhpObject, PhpString, Thrown, Value, php_array};
use php2rust_doctrine_dbal::{Connection, DriverManager};
use symfony_doctrine_bridge::middleware::debug::{DebugDataHolder, Query};
use symfony_http_foundation::request::{Parameters, Request};
use symfony_http_foundation::request_object::RequestObject;
use symfony_http_foundation::request_stack::{RequestHandle, RequestStack};
use symfony_http_foundation::response::Response;
use symfony_http_kernel::data_collector::{
    DataCollectorInterface, LateDataCollectorInterface, RequestDataCollector,
};
use symfony_http_kernel::fragment::FragmentHandler;
use symfony_http_kernel::profiler::collector::collector;
use symfony_http_kernel::profiler::services::PROFILE;
use symfony_http_kernel::profiler::{Profile, ProfileRef};
use symfony_routing::exception::Error as RoutingError;
use symfony_routing::request_context::RequestContext;
use symfony_routing::url_generator::{ReferenceType, UrlGeneratorInterface};
use symfony_twig_bridge::extension::{HttpKernelExtension, HttpKernelRuntime, RoutingExtension};
use symfony_web_profiler_bundle::controller::profiler_controller::collector_value;
use symfony_web_profiler_bundle::profiler::code_extension::{CodeExtension, FileLinkFormat};
use symfony_web_profiler_bundle::twig::web_profiler_extension::WebProfilerExtension;
use symfony_web_profiler_bundle::views::ViewsLoader;
use twig::loader::TemplateLoader;
use twig::runtime_loader::{FactoryRuntimeLoader, Runtime};
use twig::template::CompiledTemplate;
use twig::{Environment, EnvironmentOptions, Error, Source};

use crate::stub_entity_manager::StubManagerRegistry;

/// `$urlGenerator->method('generate')->willReturn('')`.
#[derive(Default)]
struct StubUrlGenerator(RequestContext);

impl UrlGeneratorInterface for StubUrlGenerator {
    fn generate(&self, _: &[u8], _: PhpArray, _: ReferenceType) -> Result<PhpString, RoutingError> {
        Ok(PhpString::from(""))
    }

    fn set_context(&mut self, context: RequestContext) {
        self.0 = context;
    }

    fn context(&self) -> &RequestContext {
        &self.0
    }
}

/// The loader's two paths: the bundle's templates and `@WebProfiler`.
struct Loader;

impl TemplateLoader for Loader {
    fn compiled(
        &self,
        name: &[u8],
        index: Option<i64>,
    ) -> Result<&'static dyn CompiledTemplate, Error> {
        if name.starts_with(b"@WebProfiler/") {
            ViewsLoader.compiled(name, index)
        } else {
            views::loader().compiled(name, index)
        }
    }

    fn exists(&self, name: &[u8]) -> bool {
        ViewsLoader.exists(name) || views::loader().exists(name)
    }

    fn source_context(&self, name: &[u8]) -> Result<Source, Error> {
        if name.starts_with(b"@WebProfiler/") {
            ViewsLoader.source_context(name)
        } else {
            views::loader().source_context(name)
        }
    }
}

/// `$this->twig` of `setUp()`.
fn twig() -> Environment {
    let twig = Environment::with_options(
        vec![
            Rc::new(CodeExtension::new(FileLinkFormat::None, b"", "")),
            Rc::new(RoutingExtension::new(Box::new(StubUrlGenerator::default()))),
            Rc::new(HttpKernelExtension),
            Rc::new(WebProfilerExtension::new(None)),
            Rc::new(DoctrineExtension),
        ],
        EnvironmentOptions {
            debug: true,
            strict_variables: true,
            ..EnvironmentOptions::default()
        },
    )
    .unwrap();
    twig.set_loader(Rc::new(Loader));

    // The stub FragmentHandler's render() returns ''; the panel's page is
    // not `explain`, so nothing is rendered.
    let runtimes = FactoryRuntimeLoader::default().with(HttpKernelRuntime::CLASS, || {
        let handler = FragmentHandler::new(RequestStack::default(), Vec::new(), false);
        let runtime: Runtime = Rc::new(HttpKernelRuntime::new(Arc::new(handler), None));
        Ok(runtime)
    });
    twig.add_runtime_loader(Rc::new(runtimes));
    twig
}

/// `preg_match('/SELECT.*\*.*FROM.*.../', $output)`: the words in this
/// order on one line.
fn is_on_one_line(output: &str, words: &[&str]) -> bool {
    output.lines().any(|line| {
        let mut rest = Some(line);
        for word in words {
            rest = rest
                .and_then(|rest| rest.split_once(word))
                .map(|(_, rest)| rest);
        }
        rest.is_some()
    })
}

/// The request with a `query` that has `getBoolean()`: http-foundation's
/// `RequestObject` gives a template the bags without it.
#[derive(Debug)]
struct TemplateRequest(RequestHandle);

impl TemplateRequest {
    fn object(&self) -> Object {
        RequestObject::value(self.0.clone())
            .as_object()
            .cloned()
            .unwrap()
    }
}

impl PhpObject for TemplateRequest {
    fn class(&self) -> &'static str {
        "Symfony\\Component\\HttpFoundation\\Request"
    }

    fn properties(&self) -> PhpArray {
        let mut properties = self.object().properties();
        let query = properties.get(&"query".into()).cloned().unwrap();
        properties.insert(
            "query",
            Value::new_object(TemplateQuery(self.0.clone(), query)),
        );
        properties
    }

    fn methods(&self) -> Vec<String> {
        self.object().methods()
    }

    fn call_method(&self, name: &str, arguments: &[Value]) -> Option<Result<Value, Thrown>> {
        self.object().call_method(name, arguments)
    }
}

/// `$request->query`, with `getBoolean()`.
#[derive(Debug)]
struct TemplateQuery(RequestHandle, Value);

impl PhpObject for TemplateQuery {
    fn class(&self) -> &'static str {
        "Symfony\\Component\\HttpFoundation\\InputBag"
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    fn methods(&self) -> Vec<String> {
        let mut methods = self.1.as_object().unwrap().methods();
        methods.push("getBoolean".to_owned());
        methods
    }

    fn call_method(&self, name: &str, arguments: &[Value]) -> Option<Result<Value, Thrown>> {
        if name != "getBoolean" {
            return self.1.as_object()?.call_method(name, arguments);
        }
        let key = arguments.first()?.to_php_string()?;
        let default = arguments.get(1).is_some_and(Value::is_truthy);
        let value = self
            .0
            .with(|request| request.query().get_boolean(&key.to_string_lossy(), default));
        Some(Ok(Value::Bool(value.unwrap())))
    }
}

/// The `Profile` with the getters that the layout and the request's summary
/// read. http-kernel's `ProfileObject` gives a template no methods.
#[derive(Debug)]
struct TemplateProfile(ProfileRef);

impl PhpObject for TemplateProfile {
    fn class(&self) -> &str {
        PROFILE
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    fn methods(&self) -> Vec<String> {
        [
            "getToken",
            "getMethod",
            "getUrl",
            "getIp",
            "getTime",
            "getStatusCode",
            "getCollectors",
            "getCollector",
        ]
        .map(str::to_owned)
        .into()
    }

    fn call_method(&self, name: &str, arguments: &[Value]) -> Option<Result<Value, Thrown>> {
        let string = |value: Option<PhpString>| value.map_or(Value::Null, Value::String);
        Some(Ok(match name {
            "getToken" => Value::string(self.0.get_token().as_str()),
            "getMethod" => string(self.0.get_method()),
            "getUrl" => string(self.0.get_url()),
            "getIp" => string(self.0.get_ip()),
            "getTime" => Value::Int(self.0.get_time()),
            "getStatusCode" => self.0.get_status_code().map_or(Value::Null, Value::Int),
            "getCollectors" => {
                let mut collectors = PhpArray::new();
                for (name, collector) in self.0.get_collectors() {
                    collectors.insert(name.as_str(), collector_value(collector));
                }
                Value::Array(collectors)
            }
            "getCollector" => {
                let name = arguments.first()?.to_php_string()?;
                collector_value(self.0.get_collector(&name.to_string_lossy()).ok()?)
            }
            _ => return None,
        }))
    }
}

/// What the stub registry's `getConnection('foo')` returns. The query has no
/// parameter types, so the collector asks nothing of it.
fn stub_connection() -> Arc<Connection> {
    Arc::new(
        DriverManager::get_connection(
            php_array! { "driver" => "pdo_sqlite", "memory" => true },
            None,
        )
        .unwrap(),
    )
}

#[test]
fn testRender() {
    let debug_data_holder = Arc::new(DebugDataHolder::new());
    let mut data_collector = DoctrineDataCollector::new(
        StubManagerRegistry::with_connection("foo", stub_connection()),
        true,
        Some(Arc::clone(&debug_data_holder)),
        &[],
    );

    debug_data_holder.add_query(
        "foo",
        &Query::new(r#"SELECT * FROM foo WHERE bar IN (?, ?) AND "" >= """#),
    );

    let request = Request::new(Parameters {
        query: php_array! { "group" => "0" },
        ..Parameters::default()
    })
    .unwrap();
    data_collector.collect(&request, &Response::default(), None);

    let profile = Profile::new("foo");
    profile.set_method("GET");
    let request = Handle::new(request);
    let request_stack = RequestStack::default();
    request_stack.push(request.clone());

    let mut request_data_collector = RequestDataCollector::new(Some(request_stack));
    // The request is on the collector's stack: collect() on a locked
    // request would wait for itself.
    request_data_collector.collect_handle(&request, &mut Response::default(), None);
    LateDataCollectorInterface::late_collect(&mut request_data_collector);

    profile.add_collector(collector(Box::new(request_data_collector)));

    let output = twig()
        .render(
            b"@Doctrine/Collector/db.html.twig",
            php_array! {
                "request" => Value::new_object(TemplateRequest(request)),
                "token" => "foo",
                "page" => "foo",
                "profile" => Value::new_object(TemplateProfile(profile)),
                "collector" => collector_value(collector(Box::new(data_collector))),
                "queries" => debug_data_holder.get_data(),
                "profiler_markup_version" => 3,
                "profile_type" => "request",
            },
        )
        .unwrap();
    let output = String::from_utf8(output).unwrap();

    let expected_escaped_sql = "SELECT&#x0A;&#x20;&#x20;&#x2A;&#x0A;FROM&#x0A;&#x20;&#x20;foo&#x0A;WHERE&#x0A;&#x20;&#x20;bar&#x20;IN&#x20;&#x28;&#x3F;,&#x20;&#x3F;&#x29;&#x0A;&#x20;&#x20;AND&#x20;&quot;&quot;&#x20;&gt;&#x3D;&#x20;&quot;&quot;";
    assert_eq!(
        "SELECT\n  *\nFROM\n  foo\nWHERE\n  bar IN (?, ?)\n  AND \"\" >= \"\"".as_bytes(),
        html_entity_decode(expected_escaped_sql.as_bytes())
    );

    assert!(output.contains(expected_escaped_sql), "{output}");

    let words = "SELECT * FROM foo WHERE bar IN ( ? , ? )";
    let words: Vec<&str> = words.split(' ').collect();
    assert!(is_on_one_line(&output, &words), "{output}");

    assert!(output.contains("Managed entities"));
    assert!(output.contains("No managed entities."));
}

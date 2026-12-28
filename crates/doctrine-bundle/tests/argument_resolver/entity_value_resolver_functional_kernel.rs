//! `EntityValueResolverFunctionalKernel` and the classes of its directory:
//! the controllers as the program a kernel's controller resolver finds
//! (`symfony_http_kernel::program`) and `TitleExpressionLanguageProvider`.
//! `Post` is declared from `data/orm_fixtures.json`.
//!
//! The kernel runs on the classes PHP declared when it booted and answered
//! the three routes (`data/functional.json`).
//!
//! Upstream: doctrine/doctrine-bundle tests/ArgumentResolver/Fixtures/EntityValueResolverFunctionalKernel.php

#![expect(
    clippy::disallowed_types,
    reason = "the kernel API shares bundles, containers and the class registry (Arc)"
)]

use std::result::Result as StdResult;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use php2rs_compatibility_tools::value::constants::Registry;
use php2rs_compatibility_tools::value::{Handle, PhpArray, PhpString, Value, php_array};
use php2rs_doctrine_doctrinebundle::DoctrineBundle;
use php2rs_doctrine_doctrinebundle::services::expression_language::{
    SharedProvider, expression_function_provider,
};
use symfony_config::Error as ConfigError;
use symfony_config::loader::LoaderInterface;
use symfony_dependency_injection::class_metadata::{ClassMetadata, ClassRegistry};
use symfony_dependency_injection::exception::Result;
use symfony_dependency_injection::kernel::{BundleClasses, BundleInterface};
use symfony_dependency_injection::loader::configurator::ContainerConfigurator;
use symfony_dependency_injection::loader::{self, SharedContainer};
use symfony_dependency_injection::service_object::ServiceObject;
use symfony_doctrine_bridge::attribute::map_entity::{MapEntity, MapEntityExpr};
use symfony_expression_language::expression_function::{
    ExpressionFunction, ExpressionFunctionProvider,
};
use symfony_expression_language::syntax_error::{Class as ErrorClass, Error};
use symfony_framework_bundle::FrameworkBundle;
use symfony_framework_bundle::dependency_injection::configuration::Platform;
use symfony_framework_bundle::kernel::{MicroAppKernel, MicroKernel, MicroKernelSubclass};
use symfony_http_foundation::header_bag::ResponseHeaderBag;
use symfony_http_foundation::json_response::JsonResponse;
use symfony_http_foundation::request::Request;
use symfony_http_foundation::request_stack_object::RequestStackObject;
use symfony_http_foundation::response::Response;
use symfony_http_kernel::controller::{Controller, ControllerResult, Parameter};
use symfony_http_kernel::controller_resolver::{Class, ClassRegistry as HttpClassRegistry, Method};
use symfony_http_kernel::exception::{PhpClass, PhpException, Throwable};
use symfony_http_kernel::kernel::Kernel;
use symfony_http_kernel::program::{self, Program};
use symfony_routing::loader::configurator::RoutingConfigurator;
use symfony_routing::loader::configurator::traits::{AddTrait as _, RouteTrait as _};

use crate::orm_fixtures::{self, POST};
use crate::test_kernel::{self, FUNCTIONAL, ROOT};

const NAMESPACE: &str = "Doctrine\\Bundle\\DoctrineBundle\\Tests\\ArgumentResolver\\Fixtures";

/// `$name::class` of a class of the directory.
fn class(name: &str) -> String {
    format!("{NAMESPACE}\\{name}")
}

/// `new JsonResponse(['id' => $post->id, 'title' => $post->title])`.
fn post_response(arguments: &[Value]) -> StdResult<ControllerResult, Throwable> {
    let properties = arguments
        .first()
        .and_then(Value::as_object)
        .map_or_default(|post| post.properties());
    let property = |name: &str| properties.get(&name.into()).cloned().unwrap_or(Value::Null);
    let data = Value::Array(php_array![
        "id" => property("id"),
        "title" => property("title"),
    ]);
    let response = JsonResponse::new(data, 200, [] as [(&str, &str); 0], false)
        .map_err(|e| Arc::new(e) as Throwable)?;
    Ok(ControllerResult::Response(Handle::new(Response::from(
        response,
    ))))
}

/// `new Response((string) $requestStack->getCurrentRequest()?->getPathInfo())`.
fn path_info_response(arguments: &[Value]) -> StdResult<ControllerResult, Throwable> {
    let path_info = arguments
        .first()
        .and_then(RequestStackObject::stack)
        .and_then(|stack| stack.get_current_request())
        .map(|request| request.with_mut(Request::get_path_info))
        .transpose()
        .map_err(|e| Arc::new(e) as Throwable)?
        .unwrap_or_default();
    let response = Response::new(Some(path_info), 200, ResponseHeaderBag::empty())
        .map_err(|e| Arc::new(e) as Throwable)?;
    Ok(ControllerResult::Response(Handle::new(response)))
}

/// Declares the invokable controller class `name` with the parameter of
/// its `__invoke()`.
fn controller(
    classes: &mut HttpClassRegistry,
    name: &str,
    parameter: Parameter,
    invoke: fn(&[Value]) -> StdResult<ControllerResult, Throwable>,
) {
    let class = class(name);
    let method = format!("{class}::__invoke");
    let message = format!("Non-static method {method}() cannot be called statically");
    let unbound = Controller::new(move |_| {
        Err(PhpException::new(PhpClass::Error, message.clone()).throwable())
    })
    .with_name(&method)
    .with_parameters([parameter]);
    classes
        .declare_class(Class::new(&class).with_method(
            Method::new("__invoke", unbound).with_this(move |_, arguments| invoke(arguments)),
        ))
        .expect("the controller's class");
}

/// The program the controllers are.
fn program() -> Program {
    let mut classes = HttpClassRegistry::new();
    controller(
        &mut classes,
        "PostController",
        Parameter::new("post").typed(POST),
        post_response,
    );
    let map_entity = MapEntity {
        expr: Some(MapEntityExpr::Expression(
            "repository.findOneBy({\"title\": current_title()})".to_owned(),
        )),
        ..MapEntity::default()
    };
    controller(
        &mut classes,
        "TaggedProviderPostController",
        Parameter::new("post")
            .typed(POST)
            .with_attributes([map_entity.object()]),
        post_response,
    );
    controller(
        &mut classes,
        "ServiceArgumentController",
        Parameter::new("requestStack").typed("Symfony\\Component\\HttpFoundation\\RequestStack"),
        path_info_response,
    );
    Program::new(classes, Registry::default())
}

/// `class TitleExpressionLanguageProvider implements
/// ExpressionFunctionProviderInterface`.
struct TitleExpressionLanguageProvider;

/// `TitleExpressionLanguageProvider::class`.
const TITLE_PROVIDER: &str = "Doctrine\\Bundle\\DoctrineBundle\\Tests\\ArgumentResolver\\Fixtures\\TitleExpressionLanguageProvider";

impl ExpressionFunctionProvider for TitleExpressionLanguageProvider {
    fn functions(&self) -> StdResult<Vec<ExpressionFunction>, Error> {
        Ok(vec![ExpressionFunction::new(
            "current_title",
            |_: &[PhpString]| {
                Err(Error::new(
                    ErrorClass::LogicException,
                    "The \"current_title\" function cannot be compiled.",
                ))
            },
            |_: &PhpArray, _: &[Value]| Ok(Value::from("Hello world")),
        )])
    }
}

/// The recorded classes, with the constructors of the directory's.
fn classes() -> ClassRegistry {
    let mut registry = test_kernel::classes(&FUNCTIONAL);
    for name in [
        "PostController",
        "TaggedProviderPostController",
        "ServiceArgumentController",
    ] {
        let class = class(name);
        registry.add_implementation(
            ClassMetadata::class(&class)
                .with_constructor(move |_| Ok(ServiceObject::new(&class).into_value())),
        );
    }
    registry.add_implementation(ClassMetadata::class(TITLE_PROVIDER).with_constructor(|_| {
        let provider: Arc<SharedProvider> = Arc::new(TitleExpressionLanguageProvider);
        Ok(expression_function_provider(TITLE_PROVIDER, provider))
    }));
    registry
}

/// `class EntityValueResolverFunctionalKernel extends Kernel { use
/// MicroKernelTrait; }`.
pub struct EntityValueResolverFunctionalKernel {
    project_dir: String,
    classes: Arc<ClassRegistry>,
}

impl EntityValueResolverFunctionalKernel {
    /// `new EntityValueResolverFunctionalKernel()`:
    /// `parent::__construct('test', true)`.
    pub fn create() -> Arc<MicroAppKernel<Self>> {
        static KERNELS: AtomicUsize = AtomicUsize::new(0);
        test_kernel::install();
        orm_fixtures::declare();
        test_kernel::validator_files();
        program::declare(program());
        let subclass = Self {
            project_dir: format!(
                "{}/sf_evr_kernel_{}",
                *ROOT,
                KERNELS.fetch_add(1, Ordering::SeqCst)
            ),
            classes: Arc::new(classes()),
        };
        Kernel::create("test", true, MicroKernel::new(subclass)).expect("the kernel")
    }
}

impl MicroKernelSubclass for EntityValueResolverFunctionalKernel {
    fn class(&self) -> &'static str {
        "Doctrine\\Bundle\\DoctrineBundle\\Tests\\ArgumentResolver\\Fixtures\\EntityValueResolverFunctionalKernel"
    }

    fn platform(&self) -> Platform {
        test_kernel::platform()
    }

    fn register_bundles(
        &self,
        _kernel: &MicroAppKernel<Self>,
    ) -> Result<Vec<Arc<dyn BundleInterface>>> {
        Ok(vec![
            Arc::new(FrameworkBundle::new(test_kernel::platform())),
            Arc::new(DoctrineBundle::new()),
        ])
    }

    fn bundle_classes(&self) -> BundleClasses {
        test_kernel::bundle_classes(&self.classes)
    }

    fn class_registry(&self) -> Option<Arc<ClassRegistry>> {
        Some(Arc::clone(&self.classes))
    }

    fn get_project_dir(&self, _kernel: &MicroAppKernel<Self>) -> Result<String> {
        Ok(self.project_dir.clone())
    }

    /// The configurator's calls, on the builder.
    fn configure_container(
        &self,
        _kernel: &MicroAppKernel<Self>,
        _container: &ContainerConfigurator,
        _loader: &Arc<dyn LoaderInterface>,
        builder: &SharedContainer,
    ) -> Result<()> {
        let mut container = loader::lock(builder);
        container.load_from_extension(
            "framework",
            Some(php_array![
                "secret" => "F00",
                "http_method_override" => false,
                "php_errors" => php_array!["log" => true],
                "handle_all_throwables" => true,
                "router" => php_array!["utf8" => true],
                "test" => true,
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
                    "controller_resolver" => php_array!["auto_mapping" => false],
                    "enable_native_lazy_objects" => true,
                    "mappings" => php_array![
                        "PostFixtures" => php_array![
                            "type" => "attribute",
                            "dir" => orm_fixtures::path("tests/ArgumentResolver/Fixtures"),
                            "prefix" => NAMESPACE,
                        ],
                    ],
                ],
            ]),
        )?;

        container.register("logger", Some("Psr\\Log\\NullLogger"))?;
        for name in [
            "PostController",
            "ServiceArgumentController",
            "TaggedProviderPostController",
        ] {
            let class = class(name);
            container
                .register(&class, Some(&class))?
                .set_autowired(true)
                .set_autoconfigured(true)
                .set_public(true)
                .add_tag("controller.service_arguments", PhpArray::new());
        }
        let provider = TITLE_PROVIDER;
        container.register(provider, Some(provider))?.add_tag(
            "doctrine.orm.entity_value_resolver.expression_language_provider",
            PhpArray::new(),
        );
        drop(container);
        Ok(())
    }

    fn configure_routes(
        &self,
        _kernel: &MicroAppKernel<Self>,
        routes: &RoutingConfigurator,
    ) -> StdResult<(), ConfigError> {
        routes
            .add("post_tagged", "/posts/tagged")?
            .controller(class("TaggedProviderPostController"))?;
        routes
            .add("post_show", "/posts/{post}")?
            .controller(class("PostController"))?;
        routes
            .add("service_argument", "/service-argument")?
            .controller(class("ServiceArgumentController"))?;
        Ok(())
    }
}

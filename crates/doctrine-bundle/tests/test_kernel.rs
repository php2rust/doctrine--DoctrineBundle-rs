//! tests/DependencyInjection/Fixtures/TestKernel.php (`FrameworkBundle`
//! and `DoctrineBundle`), on the classes PHP declared when
//! `data/kernel.json` was recorded (`scripts/record.sh kernel`, whose
//! `oracle/recorders/kernel.php` boots the same kernels), with the Rust
//! constructors of the services the kernel's boot creates. The fixture
//! classes the ORM maps are declared from `data/orm_fixtures.json`
//! ([`orm_fixtures::declare()`]); their files are upstream's.
//!
//! The kernel builds its container at each boot (PHP dumps it under the
//! project directory, a new one for each kernel:
//! `sys_get_temp_dir().'/sf_kernel_'.md5(mt_rand())`).
//!
//! Upstream: doctrine/doctrine-bundle tests/DependencyInjection/Fixtures/TestKernel.php

#![expect(
    clippy::disallowed_types,
    reason = "the kernel API shares bundles, containers and the class registry (Arc)"
)]

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Once, PoisonError};
use std::{env, fs, process};

use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use php2rs_doctrine_doctrinebundle::dependency_injection::DoctrineExtension;
use php2rs_doctrine_doctrinebundle::{DoctrineBundle, services};
use serde_json::Value as Json;
use symfony_cache::bundle::CacheBundle;
use symfony_config::composer;
use symfony_config::loader::LoaderInterface;
use symfony_dependency_injection::class_metadata::ClassRegistry;
use symfony_dependency_injection::compiler::{Pass, PassType};
use symfony_dependency_injection::container_builder::ContainerBuilder;
use symfony_dependency_injection::container_interface::{ContainerInterface, InvalidBehavior};
use symfony_dependency_injection::exception::Result;
use symfony_dependency_injection::extension::ExtensionInterface as _;
use symfony_dependency_injection::kernel::{
    BundleClasses, BundleInterface, KernelInterface as _, SERVICES_BUNDLE, ServicesBundle,
};
use symfony_dependency_injection::loader::SharedContainer;
use symfony_dependency_injection::{env_var_classes, recorded_classes, service_locator};
use symfony_finder::fs::realpath;
use symfony_framework_bundle::FrameworkBundle;
use symfony_framework_bundle::dependency_injection::FrameworkExtension;
use symfony_framework_bundle::dependency_injection::configuration::Platform;
use symfony_http_kernel::kernel::{AppKernel, Kernel, KernelSubclass};
use symfony_lock::bundle::LockBundle;

use crate::orm_fixtures;
use crate::test_case_all_public_compiler_pass::TestCaseAllPublicCompilerPass;

/// `data/kernel.json`.
pub static DATA: LazyLock<Json> = LazyLock::new(|| {
    let text = fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/data/kernel.json"
    ))
    .expect("tests/data/kernel.json");
    serde_json::from_str(&text).expect("JSON")
});

/// `data/functional.json` (`scripts/record.sh functional`): the install
/// with symfony/expression-language.
pub static FUNCTIONAL: LazyLock<Json> = LazyLock::new(|| {
    let text = fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/data/functional.json"
    ))
    .expect("tests/data/functional.json");
    serde_json::from_str(&text).expect("JSON")
});

/// Where `ROOT` is here: a directory under the system's temporary one.
pub static ROOT: LazyLock<String> = LazyLock::new(|| {
    let dir = env::temp_dir().join(format!("doctrine-bundle-kernel-{}", process::id()));
    fs::create_dir_all(&dir).expect("root");
    let real = realpath(dir.to_string_lossy().as_bytes()).expect("realpath");
    String::from_utf8_lossy(&real).replace('\\', "/")
});

/// The classes PHP declared (upstream's files where they are here), with
/// the Rust constructors of the classes the kernel's boot creates.
pub fn classes(data: &Json) -> ClassRegistry {
    let classes: Json = serde_json::from_str(
        &data["classes"]
            .to_string()
            .replace("ROOT/project", &orm_fixtures::upstream()),
    )
    .expect("classes");
    let mut registry = recorded_classes::registry(&classes, &ROOT);
    env_var_classes::register_classes(&mut registry);
    service_locator::register_classes(&mut registry);
    registry.adopt_implementations(&symfony_framework_bundle::run_time_classes());
    registry
}

/// `vendor/composer/installed.php` of the recorded install, with
/// symfony/expression-language's version for the kernels of the functional
/// one: the versions are the process's, and `willBeAvailable()` first asks
/// for a class of the package, which only that install has.
pub fn install() {
    let versions = recorded_classes::installed_versions(&DATA["versions"]);
    composer::set_installed_versions(
        versions
            .iter()
            .map(|(n, v)| (n.as_str(), v.as_deref()))
            .chain([("symfony/expression-language", Some("8.2.2.0"))]),
    );
    let dev = DATA["dev"].as_array().expect("dev");
    composer::set_dev_requirements(dev.iter().filter_map(Json::as_str));
}

/// The PHP extensions of the recording.
pub fn platform() -> Platform {
    Platform {
        extensions: DATA["platform"]["extensions"]
            .as_array()
            .expect("extensions")
            .iter()
            .filter_map(|e| e.as_str().map(str::to_owned))
            .collect(),
    }
}

/// The files of symfony/validator's constraint validators, empty:
/// `FrameworkBundle`'s `validator.php` loads `{validators_dir}/*Validator.php`
/// as services, which globs the directory.
pub fn validator_files() {
    static FILES: Once = Once::new();
    FILES.call_once(write_validator_files);
}

/// See [`validator_files`].
fn write_validator_files() {
    const DIR: &str = "ROOT/vendor/symfony/validator/Constraints/";
    fs::create_dir_all(DIR.replace("ROOT", &ROOT)).expect("validator dir");
    for file in DATA["classes"]
        .as_array()
        .expect("classes")
        .iter()
        .filter_map(|class| class["file"].as_str())
    {
        if let Some(name) = file.strip_prefix(DIR)
            && !name.contains('/')
        {
            fs::write(file.replace("ROOT", &ROOT), b"").expect("validator file");
        }
    }
}

/// The bundles `required_bundles()` names: `FrameworkBundle`'s components
/// that are installed (`classes`).
pub fn bundle_classes(classes: &ClassRegistry) -> BundleClasses {
    let bundles = BundleClasses::new()
        .with(SERVICES_BUNDLE, Vec::new(), || {
            Arc::new(ServicesBundle::bundle())
        })
        .with(
            symfony_console_dependency_injection::CONSOLE_BUNDLE,
            symfony_console_dependency_injection::ConsoleBundle::required_bundles(),
            || Arc::new(symfony_console_dependency_injection::ConsoleBundle::bundle()),
        )
        .with(
            FrameworkBundle::CLASS,
            FrameworkBundle::required_bundles(),
            || Arc::new(FrameworkBundle::new(platform())),
        );
    FrameworkBundle::installed_component_bundles(bundles, classes)
}

/// What a test's subclass adds to `registerContainerConfiguration()`.
type Configure = Box<dyn Fn(&mut ContainerBuilder) -> Result<()> + Send + Sync>;

/// `class TestKernel extends Kernel`, the anonymous subclasses the tests
/// make of it (`configure`), and `DbalTestKernel` (`dbal`).
pub struct TestKernel {
    classes: Arc<ClassRegistry>,
    bundle_classes: BundleClasses,
    project_dir: String,
    configure: Option<Configure>,
    /// Whether `configure` is the whole configuration.
    own_configuration: bool,
    /// `DbalTestKernel`'s `$dbalConfig`.
    dbal: Option<PhpArray>,
}

impl TestKernel {
    /// `new TestKernel()`.
    pub fn new() -> Self {
        Self::on(&DATA)
    }

    /// `new TestKernel()` on the classes of `data`.
    fn on(data: &Json) -> Self {
        static KERNELS: AtomicUsize = AtomicUsize::new(0);
        install();
        orm_fixtures::declare();
        validator_files();
        let classes = Arc::new(classes(data));
        Self {
            bundle_classes: bundle_classes(&classes),
            classes,
            project_dir: format!(
                "{}/sf_kernel_{}",
                *ROOT,
                KERNELS.fetch_add(1, Ordering::SeqCst)
            ),
            configure: None,
            own_configuration: false,
            dbal: None,
        }
    }

    /// `new DbalTestKernel($dbalConfig)`
    /// (tests/DependencyInjection/Fixtures/DbalTestKernel.php).
    pub fn dbal(dbal_config: PhpArray) -> Self {
        Self {
            dbal: Some(dbal_config),
            ..Self::new()
        }
    }

    /// An anonymous subclass whose `registerContainerConfiguration()`
    /// calls the parent's, then loads `configure`.
    pub fn with(
        configure: impl Fn(&mut ContainerBuilder) -> Result<()> + Send + Sync + 'static,
    ) -> Self {
        Self {
            configure: Some(Box::new(configure)),
            ..Self::new()
        }
    }

    /// [`TestKernel::with`] on the install that has
    /// symfony/expression-language.
    pub fn functional_with(
        configure: impl Fn(&mut ContainerBuilder) -> Result<()> + Send + Sync + 'static,
    ) -> Self {
        Self {
            configure: Some(Box::new(configure)),
            ..Self::on(&FUNCTIONAL)
        }
    }

    /// [`TestKernel::own_kernel`] on the functional install.
    pub fn functional_kernel(
        classes: impl FnOnce(&mut ClassRegistry),
        configure: impl Fn(&mut ContainerBuilder) -> Result<()> + Send + Sync + 'static,
    ) -> Self {
        Self::own_kernel(&FUNCTIONAL, classes, configure)
    }

    /// Another kernel with the same bundles, on the install `data`:
    /// `classes` adds the constructors of its classes, and its
    /// `registerContainerConfiguration()` loads only `configure`.
    pub fn own_kernel(
        data: &Json,
        classes: impl FnOnce(&mut ClassRegistry),
        configure: impl Fn(&mut ContainerBuilder) -> Result<()> + Send + Sync + 'static,
    ) -> Self {
        let mut kernel = Self::on(data);
        let mut registry = (*kernel.classes).clone();
        classes(&mut registry);
        kernel.classes = Arc::new(registry);
        kernel.configure = Some(Box::new(configure));
        kernel.own_configuration = true;
        kernel
    }

    /// The closure `registerContainerConfiguration()` loads.
    fn load(&self, container: &mut ContainerBuilder) -> Result<()> {
        if let Some(dbal_config) = &self.dbal {
            // DbalTestKernel::registerContainerConfiguration()
            container.load_from_extension(
                "framework",
                Some(php_array![
                    "secret" => "F00",
                    "http_method_override" => false,
                ]),
            )?;

            container.load_from_extension(
                "doctrine",
                Some(php_array!["dbal" => Value::Array(dbal_config.clone())]),
            )?;

            // Register a NullLogger to avoid getting the stderr default logger of FrameworkBundle
            container.register("logger", Some("Psr\\Log\\NullLogger"))?;

            // make all Doctrine services public, so we can fetch them in the test
            container.get_compiler_pass_config().add_pass(
                Pass::new(TestCaseAllPublicCompilerPass),
                PassType::BeforeOptimization,
                0,
            );
            return Ok(());
        }
        if self.own_configuration
            && let Some(configure) = &self.configure
        {
            return configure(container);
        }
        container.load_from_extension(
            "framework",
            Some(php_array![
                "secret" => "F00",
                "http_method_override" => false,
                "php_errors" => php_array!["log" => true],
                "handle_all_throwables" => true,
            ]),
        )?;
        container.load_from_extension(
            "doctrine",
            Some(php_array![
                "dbal" => php_array![
                    "driver" => "pdo_sqlite",
                    "schema_manager_factory" => "doctrine.dbal.default_schema_manager_factory",
                ],
                "orm" => php_array![
                    "mappings" => php_array![
                        "RepositoryServiceBundle" => php_array![
                            "type" => "attribute",
                            "dir" => orm_fixtures::path("tests/DependencyInjection/Fixtures/Bundles/RepositoryServiceBundle/Entity"),
                            "prefix" => "Fixtures\\Bundles\\RepositoryServiceBundle\\Entity",
                        ],
                    ],
                ],
            ]),
        )?;

        // Register a NullLogger to avoid getting the stderr default logger of FrameworkBundle
        container.register("logger", Some("Psr\\Log\\NullLogger"))?;

        if let Some(configure) = &self.configure {
            configure(container)?;
        }
        Ok(())
    }

    /// `$kernel->boot()`: the kernel, booted.
    pub fn boot(self) -> Arc<AppKernel<Self>> {
        self.boot_with_debug(true)
    }

    /// The kernel with the debug mode `debug`, booted.
    pub fn boot_with_debug(self, debug: bool) -> Arc<AppKernel<Self>> {
        let kernel = Kernel::create("test", debug, self).expect("new TestKernel()");
        kernel.boot().expect("boot()");
        kernel
    }
}

impl KernelSubclass for TestKernel {
    fn class(&self) -> &'static str {
        "Doctrine\\Bundle\\DoctrineBundle\\Tests\\DependencyInjection\\Fixtures\\TestKernel"
    }

    fn register_bundles(&self, _kernel: &AppKernel<Self>) -> Result<Vec<Arc<dyn BundleInterface>>> {
        Ok(vec![
            Arc::new(FrameworkBundle::new(platform())),
            Arc::new(DoctrineBundle::new()),
        ])
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "a failed test leaves nothing to undo"
    )]
    fn register_container_configuration(
        &self,
        _kernel: &AppKernel<Self>,
        container: &SharedContainer,
        _loader: &Arc<dyn LoaderInterface>,
    ) -> Result<()> {
        self.load(&mut container.lock().unwrap_or_else(PoisonError::into_inner))
    }

    fn get_project_dir(&self, _kernel: &AppKernel<Self>) -> Result<String> {
        Ok(self.project_dir.clone())
    }

    fn bundle_classes(&self) -> &BundleClasses {
        &self.bundle_classes
    }

    fn class_registry(&self) -> Option<Arc<ClassRegistry>> {
        Some(Arc::clone(&self.classes))
    }
}

/// `$container->get($id)`.
pub fn get(container: &Arc<dyn ContainerInterface>, id: &str) -> Value {
    container
        .get(id, InvalidBehavior::Exception)
        .unwrap_or_else(|e| panic!("get({id}): {e}"))
        .unwrap_or_else(|| panic!("get({id}): null"))
}

/// `$container->loadFromExtension('doctrine', ['orm' => $orm])`.
pub fn doctrine_orm(container: &mut ContainerBuilder, orm: PhpArray) -> Result<()> {
    container.load_from_extension("doctrine", Some(php_array!["orm" => Value::Array(orm)]))?;
    Ok(())
}

/// The container that `ServiceRepositoryTest`, `CacheSchemaSubscriberTest`
/// and `LockStoreSchemaListenerTest` build: `new ContainerBuilder(new
/// ParameterBag([...]))` (`container.build_id` when `build_id`) on the
/// recorded classes and `fixtures`, with the extension of `CacheBundle`
/// loaded with `cache`, the one of `LockBundle` with `lock` (if it is not
/// empty), `FrameworkExtension` with the tests' configuration (after the
/// services of `ServicesBundle`) and `DoctrineExtension` with `doctrine`.
pub fn extensions_container(
    bundles: PhpArray,
    build_id: bool,
    fixtures: impl FnOnce(&mut ClassRegistry),
    cache: &[Value],
    lock: &[Value],
    doctrine: PhpArray,
) -> ContainerBuilder {
    install();
    orm_fixtures::declare();
    let temp = env::temp_dir().to_string_lossy().replace('\\', "/");
    let src = format!("{}/tests/../../../../", orm_fixtures::upstream());
    let mut parameters = php_array![
        "kernel.debug" => false,
        "kernel.bundles" => Value::Array(bundles),
        "kernel.cache_dir" => temp.as_str(),
        "kernel.build_dir" => temp.as_str(),
        "kernel.environment" => "test",
        "kernel.runtime_environment" => "%%env(default:kernel.environment:APP_RUNTIME_ENV)%%",
        "kernel.runtime_mode.web" => false,
        "kernel.root_dir" => src.as_str(), // src dir
        "kernel.project_dir" => src.as_str(), // src dir
        "kernel.share_dir" => temp.as_str(),
        "kernel.bundles_metadata" => PhpArray::new(),
        "kernel.charset" => "UTF-8",
        "kernel.container_class" => "Symfony\\Component\\DependencyInjection\\ContainerBuilder",
        "kernel.secret" => "test",
    ];
    if build_id {
        parameters.insert(
            "container.build_id",
            Value::from(format!("{:x}", process::id())),
        );
    }
    for (name, value) in [
        (
            "env(base64:default::SYMFONY_DECRYPTION_SECRET)",
            Value::from("foo"),
        ),
        (
            "env(bool:default::SYMFONY_TRUST_X_SENDFILE_TYPE_HEADER)",
            Value::from(""),
        ),
        ("env(default::SYMFONY_TRUSTED_HOSTS)", Value::from("")),
        ("env(default::SYMFONY_TRUSTED_PROXIES)", Value::from("")),
        ("env(default::SYMFONY_TRUSTED_HEADERS)", Value::from("")),
        ("debug.file_link_format", Value::Null),
    ] {
        parameters.insert(name, value);
    }

    let mut container = ContainerBuilder::new();
    let mut registry = classes(&DATA);
    // PHP autoloads the bundle's service classes; DoctrineBundle::build()
    // adds their Rust constructors, and no bundle is built here.
    services::register_classes(&mut registry);
    fixtures(&mut registry);
    container.set_class_registry(Arc::new(registry));
    for (name, value) in parameters.iter() {
        let name = name.to_value().to_php_string().expect("name");
        container
            .set_parameter(&name.to_string_lossy(), value.clone())
            .expect("parameter");
    }

    ServicesBundle::bundle()
        .get_container_extension()
        .expect("ServicesBundle")
        .expect("its extension")
        .load(&[], &mut container)
        .expect("ServicesBundle's services");
    CacheBundle::bundle()
        .get_container_extension()
        .expect("CacheBundle")
        .expect("its extension")
        .load(cache, &mut container)
        .expect("CacheBundle's services");
    if !lock.is_empty() {
        LockBundle::bundle()
            .get_container_extension()
            .expect("LockBundle")
            .expect("its extension")
            .load(lock, &mut container)
            .expect("LockBundle's services");
    }

    let framework = php_array![
        "http_method_override" => false,
        "php_errors" => php_array!["log" => true],
        "handle_all_throwables" => true,
    ];

    let extension = Arc::new(FrameworkExtension::new(platform()));
    container.register_extension(extension.clone());
    extension
        .load(&[Value::from(framework)], &mut container)
        .expect("FrameworkExtension::load()");

    let extension = Arc::new(DoctrineExtension::new());
    container.register_extension(extension.clone());
    extension
        .load(&[Value::from(doctrine)], &mut container)
        .expect("DoctrineExtension::load()");

    container
}

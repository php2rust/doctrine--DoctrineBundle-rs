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

use doctrine_bundle::DoctrineBundle;
use php_value::{PhpArray, Value, php_array};
use serde_json::Value as Json;
use symfony_config::composer;
use symfony_config::loader::LoaderInterface;
use symfony_dependency_injection::class_metadata::ClassRegistry;
use symfony_dependency_injection::container_builder::ContainerBuilder;
use symfony_dependency_injection::container_interface::{ContainerInterface, InvalidBehavior};
use symfony_dependency_injection::exception::Result;
use symfony_dependency_injection::kernel::{
    BundleClasses, BundleInterface, KernelInterface as _, SERVICES_BUNDLE, ServicesBundle,
};
use symfony_dependency_injection::loader::SharedContainer;
use symfony_dependency_injection::{env_var_classes, recorded_classes, service_locator};
use symfony_finder::fs::realpath;
use symfony_framework_bundle::FrameworkBundle;
use symfony_framework_bundle::dependency_injection::configuration::Platform;
use symfony_http_kernel::kernel::{AppKernel, Kernel, KernelSubclass};

use crate::orm_fixtures;

/// `data/kernel.json`.
pub static DATA: LazyLock<Json> = LazyLock::new(|| {
    let text = fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/data/kernel.json"
    ))
    .expect("tests/data/kernel.json");
    serde_json::from_str(&text).expect("JSON")
});

/// Where `ROOT` is here: a directory under the system's temporary one.
static ROOT: LazyLock<String> = LazyLock::new(|| {
    let dir = env::temp_dir().join(format!("doctrine-bundle-kernel-{}", process::id()));
    fs::create_dir_all(&dir).expect("root");
    let real = realpath(dir.to_string_lossy().as_bytes()).expect("realpath");
    String::from_utf8_lossy(&real).replace('\\', "/")
});

/// The classes PHP declared (upstream's files where they are here), with
/// the Rust constructors of the classes the kernel's boot creates.
fn classes() -> ClassRegistry {
    let classes: Json = serde_json::from_str(
        &DATA["classes"]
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

/// `vendor/composer/installed.php` of the recorded install.
fn install() {
    let versions = recorded_classes::installed_versions(&DATA["versions"]);
    composer::set_installed_versions(versions.iter().map(|(n, v)| (n.as_str(), v.as_deref())));
    let dev = DATA["dev"].as_array().expect("dev");
    composer::set_dev_requirements(dev.iter().filter_map(Json::as_str));
}

/// The PHP extensions and `OPENSSL_CIPHER_*` constants of the recording.
fn platform() -> Platform {
    Platform {
        extensions: DATA["platform"]["extensions"]
            .as_array()
            .expect("extensions")
            .iter()
            .filter_map(|e| e.as_str().map(str::to_owned))
            .collect(),
        openssl_ciphers: DATA["platform"]["openssl_ciphers"]
            .as_object()
            .expect("openssl_ciphers")
            .iter()
            .map(|(name, value)| (name.clone(), value.as_i64().expect("cipher")))
            .collect(),
        ..Platform::default()
    }
}

/// The files of symfony/validator's constraint validators, empty:
/// FrameworkBundle's `validator.php` loads `{validators_dir}/*Validator.php`
/// as services, which globs the directory.
fn validator_files() {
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

/// What a test's subclass adds to `registerContainerConfiguration()`.
type Configure = Box<dyn Fn(&mut ContainerBuilder) -> Result<()> + Send + Sync>;

/// `class TestKernel extends Kernel`, and the anonymous subclasses the
/// tests make of it (`configure`).
pub struct TestKernel {
    classes: Arc<ClassRegistry>,
    bundle_classes: BundleClasses,
    project_dir: String,
    configure: Option<Configure>,
}

impl TestKernel {
    /// `new TestKernel()`.
    pub fn new() -> Self {
        static KERNELS: AtomicUsize = AtomicUsize::new(0);
        static FILES: Once = Once::new();
        install();
        orm_fixtures::declare();
        FILES.call_once(validator_files);
        Self {
            classes: Arc::new(classes()),
            // symfony/console is installed.
            bundle_classes: BundleClasses::new()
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
                ),
            project_dir: format!(
                "{}/sf_kernel_{}",
                *ROOT,
                KERNELS.fetch_add(1, Ordering::SeqCst)
            ),
            configure: None,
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

    /// `$kernel->boot()`: the kernel, booted.
    pub fn boot(self) -> Arc<AppKernel<Self>> {
        let kernel = Kernel::create("test", true, self).expect("new TestKernel()");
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

    fn register_container_configuration(
        &self,
        _kernel: &AppKernel<Self>,
        container: &SharedContainer,
        _loader: &Arc<dyn LoaderInterface>,
    ) -> Result<()> {
        #[expect(
            clippy::disallowed_methods,
            reason = "a failed test leaves nothing to undo"
        )]
        let mut container = container.lock().unwrap_or_else(PoisonError::into_inner);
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
            configure(&mut container)?;
        }
        Ok(())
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

#[test]
fn debug_kernel_container() {
    use symfony_http_kernel::kernel::KernelMethods as _;
    let kernel = Kernel::create("test", true, TestKernel::new()).unwrap();
    kernel.parent_initialize_bundles().unwrap();
    let container = kernel.build_container().unwrap();
    let mut container = container.lock().unwrap();
    for id in ["event_dispatcher", "debug.event_dispatcher", "http_kernel"] {
        eprintln!("DEF {id}: {:?}", container.has_definition(id));
        if let Ok(d) = container.get_definition(id) {
            eprintln!("  class {:?} decorated {:?} abstract {:?}", d.class(), d.decorated_service(), d.is_abstract());
        }
        eprintln!("ALIAS {id}: {:?}", container.has_alias(id));
    }
    let r = container.compile(false);
    eprintln!("COMPILE {:?}", r.err());
}

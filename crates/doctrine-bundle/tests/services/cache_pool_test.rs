//! The caches of an entity manager in pools of symfony/cache that keep
//! their items on the disk, as the pool `cache.system` of an application:
//! a second kernel finds what the first one stored.
//!
//! Upstream: none

use std::{env, fs, process};

use php2rs_compatibility_tools::value::{Value, php_array};
use php2rs_doctrine_orm::abstract_query::HYDRATE_ARRAY;
use php2rs_doctrine_orm::cache::pool::CacheItemPool;
use php2rs_doctrine_orm::run_now::run_now;
use php2rs_doctrine_orm::tools::SchemaTool;
use symfony_dependency_injection::ContainerBuilder;
use symfony_dependency_injection::exception::Result;
use symfony_dependency_injection::kernel::KernelInterface as _;
use symfony_dependency_injection::service_object::initialize_lazy_object;
use symfony_doctrine_bridge::form::values::ObjectManagerObject;

use crate::test_kernel::{TestKernel, doctrine_orm, get};

const ENTITY: &str = "Fixtures\\Bundles\\RepositoryServiceBundle\\Entity\\TestDefaultRepoEntity";

/// The caches of the entity manager in a pool of `class` in `directory`.
fn configure(container: &mut ContainerBuilder, class: &str, directory: &str) -> Result<()> {
    container
        .register("app.pool", Some(class))?
        .set_arguments(php_array!["", 0, directory]);
    let pool = || php_array!["type" => "pool", "pool" => "app.pool"];
    doctrine_orm(
        container,
        php_array![
            "metadata_cache_driver" => pool(),
            "query_cache_driver" => pool(),
            "result_cache_driver" => pool(),
        ],
    )
}

/// What a kernel finds in the caches before its first query, and the rows
/// of the query.
fn run(class: &'static str, directory: &str) -> (bool, bool, Value) {
    let directory = directory.to_owned();
    let kernel = TestKernel::with(move |container| configure(container, class, &directory)).boot();
    let container = kernel.get_container().unwrap();
    let service =
        initialize_lazy_object(&get(&container, "doctrine.orm.default_entity_manager")).unwrap();
    let em = ObjectManagerObject::entity_manager_of(&service).unwrap();
    let configuration = em.get_configuration();
    let has = |pool: &dyn CacheItemPool, key: &str| pool.has_item(key).unwrap();

    let has_metadata = has(
        configuration.get_metadata_cache().unwrap().as_ref(),
        &format!("{}__CLASSMETADATA__", ENTITY.replace('\\', "__")),
    );
    let has_result = has(
        configuration.get_result_cache().unwrap().as_ref(),
        "the_result",
    );

    let metadata = em.get_class_metadata(ENTITY).unwrap();
    run_now(SchemaTool::new(&em).create_schema(&[metadata])).unwrap();
    let query = em.create_query(&format!("SELECT COUNT(e.id) AS number FROM {ENTITY} e"));
    query.enable_result_cache(Some(100), Some("the_result"));
    let rows = run_now(query.get_result(HYDRATE_ARRAY)).unwrap();
    kernel.shutdown().unwrap();
    (has_metadata, has_result, rows)
}

#[rstest::rstest]
#[case::php_files("Symfony\\Component\\Cache\\Adapter\\PhpFilesAdapter")]
#[case::files("Symfony\\Component\\Cache\\Adapter\\FilesystemAdapter")]
fn a_second_kernel_uses_the_caches_of_the_first(#[case] class: &'static str) {
    let name = class.rsplit('\\').next().unwrap();
    let directory = env::temp_dir().join(format!("doctrine-pools-{}-{name}", process::id()));
    let path = directory.to_string_lossy();

    let first = run(class, &path);
    let second = run(class, &path);
    fs::remove_dir_all(&directory).unwrap();

    let rows = Value::from(php_array![php_array!["number" => 0]]);
    assert_eq!(
        [(false, false, rows.clone()), (true, true, rows)],
        [first, second]
    );
}

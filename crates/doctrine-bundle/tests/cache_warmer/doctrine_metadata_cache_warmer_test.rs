//! `DoctrineMetadataCacheWarmerTest`: the warmer on an entity manager
//! without entities. The ORM port's metadata factory is a concrete type:
//! the entity manager is a real one on an in-memory `SQLite` connection,
//! whose factory has no metadata loaded (`getLoadedMetadata()` is `[]`)
//! and maps no class of its empty directory (`getAllMetadata()` is `[]`),
//! as the mock says.
//!
//! Upstream: doctrine/doctrine-bundle tests/CacheWarmer/DoctrineMetadataCacheWarmerTest.php

#![expect(
    clippy::disallowed_types,
    reason = "the entity manager and its driver are shared (Arc)"
)]

use std::path::Path;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use std::{env, fs};

use php2rs_compatibility_tools::value::php_array;
use php2rs_doctrine_dbal::DriverManager;
use php2rs_doctrine_doctrinebundle::cache_warmer::DoctrineMetadataCacheWarmer;
use php2rs_doctrine_orm::configuration::Configuration;
use php2rs_doctrine_orm::entity_manager::EntityManager;
use php2rs_doctrine_orm::mapping::driver::AttributeDriver;

#[test]
fn testWarmUpDumpsMetadataToThePhpArrayFile() {
    let uniqid = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let build_dir = format!(
        "{}/doctrine_metadata_warmer{uniqid:x}",
        env::temp_dir()
            .to_string_lossy()
            .trim_end_matches(['/', '\\'])
    );
    let php_array_file = format!("{build_dir}/metadata.php");

    // An empty directory of entities: no class is mapped.
    let entities = format!("{build_dir}/entities");
    fs::create_dir_all(&entities).unwrap();

    let config = Configuration::new();
    config.set_metadata_driver_impl(Arc::new(
        AttributeDriver::new(vec![entities], true).unwrap(),
    ));
    let params = php_array! { "driver" => "pdo_sqlite", "memory" => true };
    let connection = Arc::new(DriverManager::get_connection(params, None).unwrap());
    let entity_manager = EntityManager::create(connection, config, None).unwrap();

    let warmer = DoctrineMetadataCacheWarmer::new(entity_manager, php_array_file.clone());

    assert!(warmer.is_optional());
    assert_eq!(
        Vec::<String>::new(),
        warmer.warm_up(&build_dir, Some(&build_dir)).unwrap()
    );
    assert!(Path::new(&php_array_file).exists());

    fs::remove_dir_all(&build_dir).unwrap();
}

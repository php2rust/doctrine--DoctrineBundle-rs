//! Port of Doctrine\Bundle\DoctrineBundle\CacheWarmer\DoctrineMetadataCacheWarmer:
//! warms up the ORM metadata of an entity manager into the PHP file of
//! its `PhpArrayAdapter` metadata cache.
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project;
//! distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle src/CacheWarmer/DoctrineMetadataCacheWarmer.php

#![expect(
    clippy::disallowed_types,
    reason = "the entity manager and the cache pool are shared objects (Arc), as in PHP"
)]

use std::fmt;
use std::path::Path;
use std::sync::Arc;

use php2rs_compatibility_tools::value::Thrown;
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rs_doctrine_persistence::cache::{ArrayCachePool, CacheItemPool};
use php2rs_doctrine_persistence::mapping::AbstractClassMetadataFactory as _;

use super::base_cache_warmer;

/// `final class DoctrineMetadataCacheWarmer extends BaseCacheWarmer`.
pub struct DoctrineMetadataCacheWarmer {
    entity_manager: Arc<dyn EntityManagerInterface>,
    php_array_file: String,
}

impl fmt::Debug for DoctrineMetadataCacheWarmer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DoctrineMetadataCacheWarmer")
            .field("php_array_file", &self.php_array_file)
            .finish_non_exhaustive()
    }
}

impl DoctrineMetadataCacheWarmer {
    /// `DoctrineMetadataCacheWarmer::class`.
    pub const CLASS: &'static str =
        "Doctrine\\Bundle\\DoctrineBundle\\CacheWarmer\\DoctrineMetadataCacheWarmer";

    /// `new DoctrineMetadataCacheWarmer($entityManager, $phpArrayFile)`.
    #[must_use]
    pub fn new(entity_manager: Arc<dyn EntityManagerInterface>, php_array_file: String) -> Self {
        Self {
            entity_manager,
            php_array_file,
        }
    }

    /// `isOptional()`.
    #[must_use]
    #[expect(clippy::unused_self, reason = "an instance method in PHP")]
    pub const fn is_optional(&self) -> bool {
        true
    }

    /// `warmUp($cacheDir, $buildDir)`.
    ///
    /// # Errors
    ///
    /// A `LogicException` when the metadata factory has loaded metadata,
    /// the metadata factory's errors, and the PHP file's.
    pub fn warm_up(&self, cache_dir: &str, build_dir: Option<&str>) -> Result<Vec<String>, Thrown> {
        base_cache_warmer::warm_up(&self.php_array_file, |array_adapter| {
            self.do_warm_up(cache_dir, array_adapter, build_dir)
        })
    }

    /// `doWarmUp($cacheDir, $arrayAdapter, $buildDir)`.
    fn do_warm_up(
        &self,
        _cache_dir: &str,
        array_adapter: &Arc<ArrayCachePool>,
        _build_dir: Option<&str>,
    ) -> Result<bool, Thrown> {
        // cache already warmed up, no needs to do it again
        if Path::new(&self.php_array_file).is_file() {
            return Ok(false);
        }

        let metadata_factory = self.entity_manager.get_metadata_factory();
        if !metadata_factory.get_loaded_metadata().is_empty() {
            return Err(Thrown::new(
                "LogicException",
                "DoctrineMetadataCacheWarmer must load metadata first, check priority of your warmers.",
                0,
            ));
        }

        metadata_factory.set_cache(Arc::clone(array_adapter) as Arc<dyn CacheItemPool>);
        metadata_factory.get_all_metadata()?;

        Ok(true)
    }
}

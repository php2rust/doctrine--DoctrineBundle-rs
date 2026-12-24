//! Port of Doctrine\Bundle\DoctrineBundle\CacheWarmer\BaseCacheWarmer:
//! Symfony's `AbstractPhpFileCacheWarmer`.
//!
//! It is the Cache component's class since Symfony 8.2, `FrameworkBundle`'s
//! before.
//!
//! `warmUp()` lets the subclass's `doWarmUp()` fill an `ArrayAdapter`,
//! then writes its values to the `PhpArrayAdapter` file. Rust: the warmer
//! fills persistence's in-memory pool (as the metadata factories cache
//! Rust objects, which a Symfony `ArrayAdapter` cannot hold); the PHP file
//! gets the values that are PHP values, and none of the Rust objects.
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project;
//! distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle src/CacheWarmer/BaseCacheWarmer.php

#![expect(
    clippy::disallowed_types,
    reason = "the pool is shared with the metadata factory (Arc), as PHP shares objects"
)]

use std::sync::Arc;

use php2rs_compatibility_tools::value::{PhpArray, Thrown};
use php2rs_doctrine_persistence::cache::ArrayCachePool;
use symfony_cache::{Exception, NullAdapter, PhpArrayAdapter};

/// `AbstractPhpFileCacheWarmer::warmUp($cacheDir, $buildDir)`.
///
/// `do_warm_up` is the subclass's `doWarmUp()` over the array adapter
/// (`false` when there is nothing to warm up). Returns the classes to
/// preload (none).
///
/// # Errors
///
/// What `doWarmUp()` throws, and the adapter's errors (a file that cannot
/// be written).
pub fn warm_up(
    php_array_file: &str,
    do_warm_up: impl FnOnce(&Arc<ArrayCachePool>) -> Result<bool, Thrown>,
) -> Result<Vec<String>, Thrown> {
    let array_adapter = Arc::new(ArrayCachePool::new());

    if !do_warm_up(&array_adapter)? {
        return Ok(Vec::new());
    }

    // The cached values are Rust objects, which the PHP file cannot hold.
    PhpArrayAdapter::new(php_array_file.as_bytes().to_vec(), NullAdapter)
        .warm_up(&PhpArray::new())
        .map_err(|e| {
            Exception::of(e.as_ref()).map_or_else(
                || Thrown::new("Exception", e.to_string(), 0),
                |exception| Thrown::new(exception.class(), exception.message.clone(), 0),
            )
        })
}

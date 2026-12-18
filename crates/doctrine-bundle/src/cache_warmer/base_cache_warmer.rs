//! Port of Doctrine\Bundle\DoctrineBundle\CacheWarmer\BaseCacheWarmer: the
//! base of the bundle's PHP file cache warmers, Symfony's
//! `AbstractPhpFileCacheWarmer` (of the Cache component since Symfony 8.2,
//! of FrameworkBundle before).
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

use php_value::{PhpArray, Thrown};
use php2rust_doctrine_persistence::cache::ArrayCachePool;
use symfony_cache::{Exception, NullAdapter, PhpArrayAdapter};

/// `AbstractPhpFileCacheWarmer::warmUp($cacheDir, $buildDir)`:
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
        .map_err(|e| match Exception::of(e.as_ref()) {
            Some(exception) => Thrown::new(exception.class(), exception.message.clone(), 0),
            None => Thrown::new("Exception", e.to_string(), 0),
        })
}

//! Port of Doctrine\Bundle\DoctrineBundle\CacheWarmer: the metadata cache
//! warmer of an entity manager.
//!
//! Upstream: none

pub mod base_cache_warmer;
pub mod doctrine_metadata_cache_warmer;

pub use doctrine_metadata_cache_warmer::DoctrineMetadataCacheWarmer;

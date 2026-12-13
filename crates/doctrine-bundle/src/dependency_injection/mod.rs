//! Port of Doctrine\Bundle\DoctrineBundle\DependencyInjection: the
//! extension, its configuration and the compiler passes.
//!
//! Upstream: none

pub mod compiler;
pub mod configuration;
pub mod doctrine_extension;

pub use doctrine_extension::DoctrineExtension;

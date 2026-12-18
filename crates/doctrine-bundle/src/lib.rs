//! Port of doctrine/doctrine-bundle 3.4.2: the parts the
//! symfony/ux-live-component test kernel uses (see README.md).
//!
//! Upstream: none

pub mod cache_warmer;
pub mod command;
pub mod config;
pub mod container;
pub mod data_collector;
pub mod dbal;
pub mod dependency_injection;
pub mod deprecations;
pub mod doctrine_bundle;
pub mod mapping;
pub mod middleware;
pub mod orm;
pub mod repository;
pub mod services;
pub mod twig;

pub use doctrine_bundle::DoctrineBundle;

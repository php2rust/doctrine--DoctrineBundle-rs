//! Port of `doctrine/doctrine-bundle`: the whole package, in steps. What is
//! ported so far is listed in README.md.
//!
//! Upstream: none

pub mod attribute;
pub mod cache_warmer;
pub mod command;
pub mod config;
pub mod container;
pub mod controller;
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
pub mod views;

pub use doctrine_bundle::DoctrineBundle;

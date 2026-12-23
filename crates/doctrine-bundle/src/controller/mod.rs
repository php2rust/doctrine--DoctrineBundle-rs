//! Port of `Doctrine\Bundle\DoctrineBundle\Controller`: the profiler
//! controller.
//!
//! Upstream: none

mod classes;
pub mod profiler_controller;

pub use classes::declare_classes;
pub use profiler_controller::{ProfilerController, ProfilerService};

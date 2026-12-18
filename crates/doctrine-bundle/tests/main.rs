//! Tests of php2rust-doctrine-bundle: the upstream tests, ported. One
//! binary; each `tests/*.rs` file is a module.
//!
//! Upstream: none

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    non_snake_case,
    reason = "test code: PHPUnit's test names, and a panic is a test failure"
)]

mod abstract_doctrine_extension_test_case;
mod configuration_recorded;
mod connection_factory_test;
mod di_support;
mod dump;
mod extension_recorded;
mod yaml_doctrine_extension_test;

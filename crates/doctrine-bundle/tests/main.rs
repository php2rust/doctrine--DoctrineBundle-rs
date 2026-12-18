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

mod configuration_recorded;
mod connection_factory_test;
mod dbal {
    mod regex_schema_asset_filter_test;
    mod schema_assets_filter_manager_test;
}
mod dump;
mod extension_recorded;
mod twig {
    mod doctrine_extension_test;
}

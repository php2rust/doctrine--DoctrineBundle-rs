//! The part of doctrine/deprecations' `Deprecation` class the bundle's
//! deprecations go through and its tests observe (`VerifyDeprecations`).
//!
//! `Deprecation::trigger()` counts each triggered deprecation by its link
//! while tracking is enabled, and otherwise does nothing (the library's
//! default: no logging, no exception). doctrine/deprecations has no Rust
//! port: this follows the ORM's and DBAL's ports of the same part. The
//! counts are per thread (PHP has one process-wide state; Rust tests run
//! in parallel threads), and messages are not kept.
//!
//! Upstream: none

use std::cell::RefCell;
use std::collections::BTreeMap;

thread_local! {
    static TRACKED: RefCell<Option<BTreeMap<String, u64>>> = const { RefCell::new(None) };
}

/// `Deprecation::enableTrackingDeprecations()`.
pub fn enable_tracking_deprecations() {
    TRACKED.with(|tracked| {
        tracked.borrow_mut().get_or_insert_with(BTreeMap::new);
    });
}

/// `Deprecation::disable()`: stops tracking and forgets the counts.
pub fn disable() {
    TRACKED.with(|tracked| *tracked.borrow_mut() = None);
}

/// `Deprecation::getTriggeredDeprecations()`: the count of each link.
#[must_use]
pub fn get_triggered_deprecations() -> BTreeMap<String, u64> {
    TRACKED.with(|tracked| tracked.borrow().clone().unwrap_or_default())
}

/// How many times the deprecation `link` was triggered on this thread
/// while tracking.
#[must_use]
pub fn count(link: &str) -> u64 {
    TRACKED.with(|tracked| {
        tracked
            .borrow()
            .as_ref()
            .and_then(|counts| counts.get(link).copied())
            .unwrap_or(0)
    })
}

/// `Deprecation::trigger('doctrine/doctrine-bundle', $link, $message, ...)`.
/// The message is built only while tracking (and then not kept).
pub fn trigger(link: &str, message: impl FnOnce() -> String) {
    TRACKED.with(|tracked| {
        if let Some(counts) = tracked.borrow_mut().as_mut() {
            let _ = message();
            *counts.entry(link.to_owned()).or_insert(0) += 1;
        }
    });
}

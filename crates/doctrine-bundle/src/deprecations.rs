//! What the port reports to doctrine/deprecations
//! ([`Deprecation`]), as the package `doctrine/doctrine-bundle`.
//!
//! A deprecation is triggered from functions that give no `Thrown` of an
//! error handler: what a handler throws for a deprecation is dropped here,
//! where PHP lets it leave the function. The place the deprecated function
//! was called from is not known (`native code:0` in the message).
//!
//! Upstream: none

use std::fmt::{self, Display};

pub use php2rust_doctrine_deprecations::Deprecation;

/// The message, built only when a backend uses it.
struct Message<F>(F);

impl<F: Fn() -> String> Display for Message<F> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&(self.0)())
    }
}

/// `Deprecation::enableTrackingDeprecations()`.
pub fn enable_tracking_deprecations() {
    Deprecation::enable_tracking_deprecations();
}

/// `Deprecation::disable()`.
pub fn disable() {
    Deprecation::disable();
}

/// How many times the deprecation `link` was triggered on this thread
/// while it was not disabled.
#[must_use]
pub fn count(link: &str) -> i64 {
    Deprecation::count(link)
}

/// `Deprecation::trigger('doctrine/doctrine-bundle', $link, $message, ...)`.
#[track_caller]
pub fn trigger(link: &str, message: impl Fn() -> String) {
    let _ = Deprecation::trigger("doctrine/doctrine-bundle", link, Message(message));
}

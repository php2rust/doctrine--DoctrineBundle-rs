//! The `Doctrine\Bundle\DoctrineBundle\Middleware` namespace: the DBAL
//! middlewares the bundle registers.
//!
//! `IdleConnectionMiddleware` is in [`crate::services::dbal`].
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project;
//! distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle src/Middleware/ConnectionNameAwareInterface.php

mod backtrace_debug_data_holder;
mod debug_middleware;

pub use backtrace_debug_data_holder::BacktraceDebugDataHolder;
pub use debug_middleware::DebugMiddleware;

/// `interface ConnectionNameAwareInterface`.
pub trait ConnectionNameAwareInterface {
    /// `setConnectionName($name)`.
    fn set_connection_name(&self, name: &str);
}

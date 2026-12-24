//! `IdleConnectionMiddlewareTest`.
//!
//! `createStub(Driver::class)` is the `pdo_sqlite` driver.
//!
//! Upstream: doctrine/doctrine-bundle tests/Middleware/IdleConnectionMiddlewareTest.php

#![expect(
    clippy::disallowed_types,
    reason = "the middleware shares the expiries and the driver (Arc)"
)]

use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use php2rs_doctrine_dbal::driver::middleware::Middleware;
use php2rs_doctrine_dbal::driver::{Driver, pdo_sqlite};
use php2rs_doctrine_doctrinebundle::services::dbal::IdleConnectionMiddleware;

/// `IdleConnectionDriver::class`.
const IDLE_CONNECTION_DRIVER: &str =
    "Symfony\\Bridge\\Doctrine\\Middleware\\IdleConnection\\Driver";

fn time() -> i64 {
    i64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs(),
    )
    .unwrap()
}

#[test]
fn testWrap() {
    let connection_expiries = Arc::new(Mutex::new(vec![
        ("connectionone".to_owned(), time() - 30),
        ("connectiontwo".to_owned(), time() + 40),
    ]));
    let ttl_by_connection = vec![
        ("connectionone".to_owned(), 25),
        ("connectiontwo".to_owned(), 60),
    ];

    let middleware = IdleConnectionMiddleware::new(connection_expiries, ttl_by_connection);
    middleware.set_connection_name("connectionone");

    let driver_mock: Arc<dyn Driver> = Arc::new(pdo_sqlite::Driver::new());
    let wrapped_driver = middleware.wrap(driver_mock);

    assert_eq!(wrapped_driver.class(), IDLE_CONNECTION_DRIVER);
}

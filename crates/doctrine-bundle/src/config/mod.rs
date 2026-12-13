//! `DoctrineBundle`'s service files (`config/*.php`): each file is embedded
//! under [`CONFIG_DIR`] (see [`symfony_finder::embedded`]) and its Rust
//! port is what the `PhpFileLoader` that loads it runs.
//!
//! `messenger.php` is not ported: `DoctrineExtension` loads it only when
//! symfony/messenger is installed.
//!
//! Upstream: none

mod dbal;
mod middlewares;
mod orm;

use symfony_dependency_injection::Result;
use symfony_dependency_injection::loader::configurator::ContainerConfigurator;
use symfony_dependency_injection::loader::{ConfigCallable, PhpFile};
use symfony_finder::embedded;

/// `vendor/doctrine/doctrine-bundle/config`, relative to the embedded
/// vendor directory.
pub const CONFIG_DIR: &str = "doctrine/doctrine-bundle/config";

type Configure = fn(&ContainerConfigurator) -> Result<()>;

/// The service files and their ports.
const FILES: &[(&str, Configure)] = &[
    ("dbal.php", dbal::configure),
    ("middlewares.php", middlewares::configure),
    ("orm.php", orm::configure),
];

/// The service files, embedded, with their Rust ports: each file's URL
/// (`vendor://doctrine/doctrine-bundle/config/<name>.php`) and the port,
/// for `PhpFileLoader::register()`.
pub fn php_files() -> Vec<(String, PhpFile)> {
    FILES
        .iter()
        .map(|&(name, configure)| {
            (
                embedded::embed(&format!("{CONFIG_DIR}/{name}"), b""),
                PhpFile::callable(ConfigCallable::new(move |arguments| {
                    configure(&arguments.configurator)
                })),
            )
        })
        .collect()
}

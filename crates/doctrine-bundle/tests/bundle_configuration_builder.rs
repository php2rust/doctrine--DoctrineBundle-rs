//! `BundleConfigurationBuilder`: the `doctrine` configurations
//! `DoctrineExtensionTest` loads.
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project; distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle tests/Builder/BundleConfigurationBuilder.php

use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};

/// `class BundleConfigurationBuilder`.
#[derive(Debug, Default, Clone)]
pub struct BundleConfigurationBuilder {
    configuration: PhpArray,
}

/// `$array[$key]` as an array (`[]` when it is not one).
fn array_at(array: &PhpArray, key: &str) -> PhpArray {
    array
        .get(&Key::from(key))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

impl BundleConfigurationBuilder {
    /// `createBuilder()`.
    pub fn create_builder() -> Self {
        Self::default()
    }

    /// `createBuilderWithBaseValues()`.
    pub fn create_builder_with_base_values() -> Self {
        Self::default()
            .add_base_connection()
            .add_base_entity_manager()
    }

    /// `addBaseConnection()`.
    pub fn add_base_connection(self) -> Self {
        self.add_connection(php_array![
            "connections" => php_array![
                "default" => php_array!["password" => "foo"],
            ],
        ])
    }

    /// `addBaseEntityManager()`.
    pub fn add_base_entity_manager(self) -> Self {
        self.add_entity_manager(php_array![
            "default_entity_manager" => "default",
            "entity_managers" => php_array![
                "default" => php_array![
                    "mappings" => php_array![
                        "XmlBundle" => php_array![],
                    ],
                ],
            ],
        ])
    }

    /// `addBaseSecondLevelCache()`.
    pub fn add_base_second_level_cache(self) -> Self {
        self.add_second_level_cache(
            php_array![
                "region_cache_driver" => php_array!["type" => "pool", "pool" => "my_pool"],
                "regions" => php_array![
                    "hour_region" => php_array!["lifetime" => 3600],
                ],
            ],
            "default",
        )
    }

    /// `addConnection($config)`.
    pub fn add_connection(mut self, config: PhpArray) -> Self {
        self.configuration.insert("dbal", Value::from(config));
        self
    }

    /// `addEntityManager($config)`.
    pub fn add_entity_manager(mut self, config: PhpArray) -> Self {
        self.configuration.insert("orm", Value::from(config));
        self
    }

    /// `addSecondLevelCache($config, $manager)`.
    pub fn add_second_level_cache(mut self, config: PhpArray, manager: &str) -> Self {
        // $this->configuration['orm']['entity_managers'][$manager]['second_level_cache'] = $config;
        let mut orm = array_at(&self.configuration, "orm");
        let mut managers = array_at(&orm, "entity_managers");
        let mut entity_manager = array_at(&managers, manager);
        entity_manager.insert("second_level_cache", Value::from(config));
        managers.insert(manager, Value::from(entity_manager));
        orm.insert("entity_managers", Value::from(managers));
        self.configuration.insert("orm", Value::from(orm));
        self
    }

    /// `build()`.
    pub fn build(self) -> PhpArray {
        self.configuration
    }
}

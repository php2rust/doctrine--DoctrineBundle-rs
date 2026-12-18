//! Port of Doctrine\Bundle\DoctrineBundle\Dbal\SchemaAssetsFilterManager:
//! the schema assets filter of a connection, which keeps the assets all
//! its filters keep.
//!
//! As [`RegexSchemaAssetFilter`](super::RegexSchemaAssetFilter), it
//! takes the asset's name.
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project;
//! distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle src/Dbal/SchemaAssetsFilterManager.php

use std::fmt;

/// A schema asset filter: a callable on the asset's name.
pub type SchemaAssetFilter = Box<dyn Fn(&str) -> bool + Send + Sync>;

/// `class SchemaAssetsFilterManager`: manages schema filters passed to
/// `Connection::setSchemaAssetsFilter()`.
pub struct SchemaAssetsFilterManager {
    schema_asset_filters: Vec<SchemaAssetFilter>,
}

impl fmt::Debug for SchemaAssetsFilterManager {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SchemaAssetsFilterManager")
            .field("schema_asset_filters", &self.schema_asset_filters.len())
            .finish()
    }
}

impl SchemaAssetsFilterManager {
    /// `SchemaAssetsFilterManager::class`.
    pub const CLASS: &'static str =
        "Doctrine\\Bundle\\DoctrineBundle\\Dbal\\SchemaAssetsFilterManager";

    /// `new SchemaAssetsFilterManager($schemaAssetFilters)`.
    #[must_use]
    pub fn new(schema_asset_filters: Vec<SchemaAssetFilter>) -> Self {
        Self {
            schema_asset_filters,
        }
    }

    /// `__invoke($assetName)`: whether every filter keeps the asset.
    pub fn invoke(&self, asset_name: &str) -> bool {
        self.schema_asset_filters
            .iter()
            .all(|schema_asset_filter| schema_asset_filter(asset_name))
    }
}

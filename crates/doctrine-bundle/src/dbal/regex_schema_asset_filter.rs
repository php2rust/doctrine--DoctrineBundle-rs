//! Port of Doctrine\Bundle\DoctrineBundle\Dbal\RegexSchemaAssetFilter: a
//! schema asset filter that keeps the names a PCRE pattern matches.
//!
//! The DBAL port's schema assets filter gets the asset's name, so
//! `__invoke()` takes the name (`$assetName->getName()` of an
//! `AbstractAsset`). The pattern is PHP's (`preg_match()`, through
//! `php2rs_compatibility_tools::regex`); an invalid pattern matches nothing, as
//! `(bool) preg_match()` is `false` when the pattern does not compile.
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project;
//! distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle src/Dbal/RegexSchemaAssetFilter.php

use php2rs_compatibility_tools::regex::Pcre;

/// `class RegexSchemaAssetFilter`.
#[derive(Debug)]
pub struct RegexSchemaAssetFilter {
    filter_expression: Option<Pcre>,
}

impl RegexSchemaAssetFilter {
    /// `RegexSchemaAssetFilter::class`.
    pub const CLASS: &'static str =
        "Doctrine\\Bundle\\DoctrineBundle\\Dbal\\RegexSchemaAssetFilter";

    /// `new RegexSchemaAssetFilter($filterExpression)`.
    #[must_use]
    pub fn new(filter_expression: &str) -> Self {
        Self {
            filter_expression: Pcre::new(filter_expression.as_bytes()).ok(),
        }
    }

    /// `__invoke($assetName)`: `(bool) preg_match($this->filterExpression,
    /// $assetName)`.
    pub fn invoke(&self, asset_name: &str) -> bool {
        self.filter_expression
            .as_ref()
            .is_some_and(|pattern| pattern.is_match(asset_name.as_bytes()).unwrap_or(false))
    }
}

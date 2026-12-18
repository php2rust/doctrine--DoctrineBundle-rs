//! `RegexSchemaAssetFilterTest`.
//!
//! Upstream: doctrine/doctrine-bundle tests/Dbal/RegexSchemaAssetFilterTest.php

use doctrine_bundle::dbal::RegexSchemaAssetFilter;

#[test]
fn testShouldIncludeAsset() {
    let filter = RegexSchemaAssetFilter::new("~^(?!t_)~");

    assert!(filter.invoke("do_not_t_ignore_me"));
    assert!(!filter.invoke("t_ignore_me"));
}

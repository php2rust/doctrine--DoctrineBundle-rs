//! `SchemaAssetsFilterManagerTest`.
//!
//! Upstream: doctrine/doctrine-bundle tests/Dbal/SchemaAssetsFilterManagerTest.php

use php2rs_doctrine_doctrinebundle::dbal::{RegexSchemaAssetFilter, SchemaAssetsFilterManager};

#[test]
fn testInvoke() {
    let filter_a = RegexSchemaAssetFilter::new("~^(?!t_)~");
    let filter_b = RegexSchemaAssetFilter::new("~^(?!s_)~");

    let manager = SchemaAssetsFilterManager::new(vec![
        Box::new(move |name| filter_a.invoke(name)),
        Box::new(move |name| filter_b.invoke(name)),
    ]);
    let tables = ["do_not_filter", "t_filter_me", "s_filter_me_too"];
    assert_eq!(
        tables
            .into_iter()
            .filter(|table| manager.invoke(table))
            .collect::<Vec<_>>(),
        ["do_not_filter"]
    );
}

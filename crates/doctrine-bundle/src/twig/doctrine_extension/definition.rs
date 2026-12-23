//! What the compiler sees of the Twig `DoctrineExtension`: its class and
//! its filters. `build.rs` compiles the profiler's panel with it.
//!
//! Upstream: doctrine/doctrine-bundle src/Twig/DoctrineExtension.php

use twig::TwigCallable;
use twig::util::callable_arguments::Parameter;

/// `Doctrine\Bundle\DoctrineBundle\Twig\DoctrineExtension`.
pub const CLASS: &str = "Doctrine\\Bundle\\DoctrineBundle\\Twig\\DoctrineExtension";

fn filter(name: &str, method: &str) -> TwigCallable {
    TwigCallable::filter(name, Some(&format!("{CLASS}::{method}")))
}

/// `getFilters()`.
#[must_use]
pub fn filters() -> Vec<TwigCallable> {
    let path = "crate::twig::doctrine_extension::";
    vec![
        filter("doctrine_prettify_sql", "prettifySql")
            .safe(&["html"])
            .rust(
                &format!("{path}prettify_sql"),
                vec![Parameter::required("sql")],
            ),
        filter("doctrine_format_sql", "formatSql")
            .safe(&["html"])
            .rust(
                &format!("{path}format_sql"),
                vec![Parameter::required("sql"), Parameter::required("highlight")],
            ),
        filter(
            "doctrine_replace_query_parameters",
            "replaceQueryParameters",
        )
        .rust(
            &format!("{path}replace_query_parameters"),
            vec![
                Parameter::required("query"),
                Parameter::required("parameters"),
            ],
        ),
    ]
}

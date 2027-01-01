//! The constraints of the Doctrine bridge, which a mapping file names.
//!
//! Upstream: none

use php2rs_doctrine_doctrinebundle::services::run_time_classes;
use rstest::rstest;
use symfony_validator::constraints::arguments::is_constraint_class;

/// As PHP's autoloader finds the class.
#[rstest]
#[case::entity_exists(r"Symfony\Bridge\Doctrine\Validator\Constraints\EntityExists")]
#[case::unique_entity(r"Symfony\Bridge\Doctrine\Validator\Constraints\UniqueEntity")]
fn the_constraint_is_known(#[case] class: &str) {
    drop(run_time_classes());
    assert!(is_constraint_class(class));
}

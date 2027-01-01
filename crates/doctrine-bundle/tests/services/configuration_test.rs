//! The settings of `doctrine.yaml` that the container gives to the
//! `Configuration` of the ORM and DBAL by method calls, in a booted
//! kernel.
//!
//! Upstream: none

use php2rs_compatibility_tools::value::php_array;
use symfony_dependency_injection::kernel::KernelInterface as _;
use symfony_dependency_injection::service_object::initialize_lazy_object;
use symfony_doctrine_bridge::form::values::ObjectManagerObject;

use crate::test_kernel::{TestKernel, doctrine_orm, get};

#[test]
fn the_orm_gets_its_functions_hydrators_and_settings() {
    let kernel = TestKernel::functional_with(|container| {
        container.load_from_extension(
            "doctrine",
            Some(php_array!["dbal" => php_array!["auto_commit" => false]]),
        )?;
        doctrine_orm(
            container,
            php_array![
                "fetch_mode_subselect_batch_size" => 7,
                "use_schema_editor_api" => true,
                "hydrators" => php_array!["own" => "App\\OwnHydrator"],
                "dql" => php_array![
                    "string_functions" => php_array!["SOUNDEX" => "App\\Soundex"],
                    "numeric_functions" => php_array!["FLOOR" => "App\\Floor"],
                    "datetime_functions" => php_array!["WEEK" => "App\\Week"],
                ],
            ],
        )
    })
    .boot();
    let container = kernel.get_container().unwrap();
    let service = get(&container, "doctrine.orm.default_entity_manager");
    let em =
        ObjectManagerObject::entity_manager_of(&initialize_lazy_object(&service).unwrap()).unwrap();
    let configuration = em.get_configuration();

    let classes = [
        configuration.get_custom_string_function("soundex"),
        configuration.get_custom_numeric_function("floor"),
        configuration.get_custom_datetime_function("week"),
        configuration.get_custom_hydration_mode("own"),
    ];

    assert_eq!(
        [
            "App\\Soundex",
            "App\\Floor",
            "App\\Week",
            "App\\OwnHydrator"
        ]
        .map(|class| Some(class.to_owned())),
        classes
    );
    assert_eq!(7, configuration.get_eager_fetch_batch_size());
    assert!(configuration.get_use_schema_editor_api());
    assert!(!em.get_connection().is_auto_commit());
    kernel.shutdown().unwrap();
}

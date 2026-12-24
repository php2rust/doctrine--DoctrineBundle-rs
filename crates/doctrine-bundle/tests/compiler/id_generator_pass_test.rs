//! `IdGeneratorPassTest`: `IdGeneratorPass` gives the bundle's mapping
//! driver the `doctrine.id_generator` services, and the bundle's metadata
//! factory gives the entity the generator of the custom generator
//! service, in a container that `FrameworkExtension` and
//! `DoctrineExtension` load ([`extensions_container`]).
//!
//! The ORM's `ClassMetadata::$idGenerator` is `IdGenerator::Custom` of the
//! service: `assertInstanceOf(CustomIdGenerator::class,
//! $metadata->idGenerator)` compares its class, and the test also checks
//! that the service's object generates. `CustomIdGenerator` is declared
//! with its Rust constructor, as PHP autoloads it.
//!
//! Upstream: doctrine/doctrine-bundle tests/DependencyInjection/Compiler/IdGeneratorPassTest.php

#![expect(
    clippy::disallowed_types,
    reason = "the builder is shared (Arc), as a lazy proxy needs it"
)]

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Object, Thrown, Value, php_array};
use php2rs_doctrine_doctrinebundle::dependency_injection::compiler::{
    IdGeneratorPass, RegisterDbalTypePass,
};
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rs_doctrine_orm::id::{AbstractIdGenerator, IdGeneratorObject};
use symfony_dependency_injection::compiler::{Pass, PassType};
use symfony_dependency_injection::service_object::initialize_lazy_object;
use symfony_dependency_injection::{ClassMetadata, InvalidBehavior, loader};
use symfony_doctrine_bridge::form::values::ObjectManagerObject;

use crate::orm_fixtures;
use crate::test_kernel::extensions_container;

/// `CustomIdGenerator::class`.
const CUSTOM_ID_GENERATOR: &str =
    "Doctrine\\Bundle\\DoctrineBundle\\Tests\\DependencyInjection\\Fixtures\\CustomIdGenerator";

/// `class CustomIdGenerator extends AbstractIdGenerator`: `generateId()`
/// gives 42.
struct CustomIdGenerator;

impl AbstractIdGenerator for CustomIdGenerator {
    fn generate_id(
        &self,
        _em: &dyn EntityManagerInterface,
        _entity: Option<&Object>,
    ) -> Result<Value, Thrown> {
        Ok(Value::Int(42))
    }
}

/// `AbstractIdGenerator::class`.
const ABSTRACT_ID_GENERATOR: &str = "Doctrine\\ORM\\Id\\AbstractIdGenerator";

/// `AttributeCustomIdGeneratorEntity::class`.
const ATTRIBUTE_CUSTOM_ID_GENERATOR_ENTITY: &str =
    "Fixtures\\Bundles\\AttributesBundle\\Entity\\TestCustomIdGeneratorEntity";

#[test]
fn testRepositoryServiceWiring() {
    let bundles =
        php_array!["AttributesBundle" => "Fixtures\\Bundles\\AttributesBundle\\AttributesBundle"];
    let entity = ATTRIBUTE_CUSTOM_ID_GENERATOR_ENTITY;
    let mappings = php_array![
        "AttributesBundle" => php_array![
            "type" => "attribute",
            "dir" => orm_fixtures::path("tests/DependencyInjection/Fixtures/Bundles/AttributesBundle/Entity"),
            "prefix" => "Fixtures\\Bundles\\AttributesBundle\\Entity",
        ],
    ];

    let mut container = extensions_container(
        bundles,
        true,
        |registry| {
            registry.add_class(
                ClassMetadata::class(CUSTOM_ID_GENERATOR)
                    .with_parent(ABSTRACT_ID_GENERATOR)
                    .with_constructor(|_| {
                        Ok(IdGeneratorObject::value(
                            CUSTOM_ID_GENERATOR,
                            Arc::new(CustomIdGenerator),
                        ))
                    }),
            );
        },
        php_array![
            "http_method_override" => false,
            "php_errors" => php_array!["log" => true],
            "handle_all_throwables" => true,
        ],
        php_array![
            "dbal" => php_array![
                "driver" => "pdo_sqlite",
                "charset" => "UTF8",
                "schema_manager_factory" => "doctrine.dbal.default_schema_manager_factory",
            ],
            "orm" => php_array!["mappings" => Value::Array(mappings)],
        ],
    );

    let def = container
        .register("my_id_generator", Some(CUSTOM_ID_GENERATOR))
        .unwrap();

    def.set_autoconfigured(true);

    container
        .add_compiler_pass(Pass::new(IdGeneratorPass), PassType::BeforeOptimization, 0)
        .unwrap();
    container
        .add_compiler_pass(
            Pass::new(RegisterDbalTypePass),
            PassType::BeforeOptimization,
            -10,
        )
        .unwrap();
    container.compile(false).unwrap();

    let shared = loader::shared(container);
    let entity_manager = {
        let mut builder = loader::lock(&shared);
        builder.set_shared(Arc::downgrade(&shared));
        builder
            .get(
                "doctrine.orm.default_entity_manager",
                InvalidBehavior::Exception,
            )
            .unwrap()
            .unwrap()
    };
    let entity_manager =
        ObjectManagerObject::entity_manager_of(&initialize_lazy_object(&entity_manager).unwrap())
            .unwrap();
    let metadata = entity_manager.get_class_metadata(entity).unwrap();
    let id_generator = metadata.read().id_generator.clone().unwrap();
    assert_eq!(id_generator.class_name(), CUSTOM_ID_GENERATOR);
    let generator = id_generator.custom_instance().unwrap();
    assert_eq!(
        generator.generate_id(&*entity_manager, None).unwrap(),
        Value::Int(42)
    );
}

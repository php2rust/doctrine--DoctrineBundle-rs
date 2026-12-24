//! Port of Doctrine\Bundle\DoctrineBundle\Mapping\ClassMetadataFactory.
//!
//! It is the ORM's metadata factory, which gives a class the id generator
//! service the bundle's `MappingDriver` put in its custom generator
//! definition (`instance`).
//!
//! The service is an `IdGeneratorObject` of the ORM, which the class gets
//! as its generator. A service of another Rust type gives the generator
//! the ORM has registered for its class; `assert($instance instanceof
//! AbstractIdGenerator)` is not checked (an assertion).
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project;
//! distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle src/Mapping/ClassMetadataFactory.php

#![expect(
    clippy::disallowed_types,
    reason = "the ORM shares the factory's subclass and the class metadata (Arc)"
)]

use std::sync::{Arc, Once};

use php2rs_compatibility_tools::value::{Key, Thrown, Value};
use php2rs_doctrine_orm::id::IdGenerator;
use php2rs_doctrine_orm::mapping::ClassMetadata;
use php2rs_doctrine_orm::mapping::class_metadata::GENERATOR_TYPE_CUSTOM;
use php2rs_doctrine_orm::mapping::class_metadata_factory::{
    ClassMetadataFactory as BaseClassMetadataFactory, ClassMetadataFactorySubclass,
    register_class_metadata_factory_class,
};

/// `ClassMetadataFactory::class`.
pub const CLASS: &str = "Doctrine\\Bundle\\DoctrineBundle\\Mapping\\ClassMetadataFactory";

/// `class ClassMetadataFactory extends BaseClassMetadataFactory`.
#[derive(Debug, Default, Clone, Copy)]
pub struct ClassMetadataFactory;

impl ClassMetadataFactory {
    /// Declares the class to the ORM, so that
    /// `Configuration::setClassMetadataFactoryName()` can name it (PHP's
    /// autoloader finds it).
    pub fn register() {
        static REGISTER: Once = Once::new();
        REGISTER.call_once(|| {
            register_class_metadata_factory_class(CLASS, Arc::new(|| Arc::new(Self)));
        });
    }
}

impl ClassMetadataFactorySubclass for ClassMetadataFactory {
    fn do_load_metadata(
        &self,
        this: &BaseClassMetadataFactory,
        class: &Arc<ClassMetadata>,
        parent: Option<&Arc<ClassMetadata>>,
        root_entity_found: bool,
        non_superclass_parents: &[String],
    ) -> Result<(), Thrown> {
        this.parent_do_load_metadata(class, parent, root_entity_found, non_superclass_parents)?;

        let Some(mut custom_generator_definition) =
            class.read().custom_generator_definition.clone()
        else {
            return Ok(());
        };

        let instance = Key::from("instance");
        let Some(service @ Value::Object(generator)) = custom_generator_definition.get(&instance)
        else {
            return Ok(());
        };

        let id_generator = IdGenerator::from_service(service)
            .unwrap_or_else(|| IdGenerator::new_custom(generator.class()));

        let mut info = class.write();
        info.set_id_generator_type(GENERATOR_TYPE_CUSTOM);
        info.set_id_generator(id_generator);
        custom_generator_definition.remove(&instance);
        info.set_custom_generator_definition(custom_generator_definition);
        drop(info);
        Ok(())
    }
}

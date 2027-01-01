//! Constructors of the bridge's services in `DoctrineBundle`'s configuration.
//!
//! They are the validator's object initializer and
//! auto-mapping loader, the form's `EntityType` and type guesser, and the
//! others below.
//!
//! Upstream: none

#![expect(
    clippy::disallowed_types,
    reason = "services are shared by the container and the services that get them (Arc), as PHP shares objects"
)]

use std::rc::Rc;
use std::sync::{Arc, OnceLock};

use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value};
use php2rs_doctrine_dbal::schema::TypeObject;
use php2rs_doctrine_persistence::ManagerRegistry;
use php2rs_doctrine_persistence::event::EventManagerObject;
use symfony_console_dependency_injection::services::ValueResolverObject as ConsoleValueResolverObject;
use symfony_dependency_injection::class_metadata::{
    ClassMetadata as DiClassMetadata, ClassRegistry,
};
use symfony_dependency_injection::service_object::initialize_lazy_object;
use symfony_doctrine_bridge::argument_resolver::console::entity_value_resolver::{
    CONSOLE_ENTITY_VALUE_RESOLVER, EntityValueResolver as ConsoleEntityValueResolver,
};
use symfony_doctrine_bridge::argument_resolver::entity_value_resolver::{
    ENTITY_VALUE_RESOLVER, EntityValueResolver, ExpressionEvaluator,
};
use symfony_doctrine_bridge::attribute::map_entity::{MAP_ENTITY, MapEntity};
use symfony_doctrine_bridge::container_aware_event_manager::ContainerAwareEventManager;
use symfony_doctrine_bridge::form::doctrine_orm_type_guesser::DoctrineOrmTypeGuesser;
use symfony_doctrine_bridge::form::types::entity_type::{self, EntityType};
use symfony_doctrine_bridge::form::values::ObjectManagerObject;
use symfony_doctrine_bridge::types::date_point_type::{self, DatePointDbalType};
use symfony_doctrine_bridge::validator::constraints::{
    EntityExists, EntityExistsValidator, UniqueEntity, UniqueEntityValidator,
};
use symfony_doctrine_bridge::validator::{DoctrineInitializer, DoctrineLoader};
use symfony_form::dependency_injection::services::{
    Method as FormMethod, form_type_guesser_value, form_type_value_with_methods,
};
use symfony_form::form_type_interface::FormTypeInterface;
use symfony_http_kernel::expression_services::ExpressionLanguageObject;
use symfony_http_kernel::services::ValueResolverObject;
use symfony_property_info::dependency_injection::extractor_service::ExtractorService;
use symfony_twig_bridge::service::ExtensionObject;
use symfony_validator::Error;
use symfony_validator::dependency_injection::ConstraintValidatorObject;
use symfony_validator::dependency_injection::validator_services::LoaderObject;
use symfony_validator::mapping::class_metadata::ClassMetadata;
use symfony_validator::mapping::loader::LoaderInterface;
use symfony_validator::object_initializer_interface::ObjectInitializerInterface;
use twig::extension::Extension;

use super::expression_language::{EXPRESSION_LANGUAGE, evaluator};
use super::object::{Method, ServiceObject};
use super::orm::DriverObject;
use super::registry::registry_of;
use super::{add, argument, property_info, required, string};
use crate::twig::DoctrineExtension;

/// `DoctrineInitializer::initialize($object)`.
const INITIALIZER_METHODS: &[Method<DoctrineInitializer>] = &[(
    "initialize",
    |initializer, args| {
        let Some(Value::Object(object)) = args.first() else {
            return Err(Thrown::new(
                "TypeError",
                "Symfony\\Bridge\\Doctrine\\Validator\\DoctrineInitializer::initialize(): Argument #1 ($object) must be of type object",
                0,
            ));
        };
        initializer
            .initialize(object)
            .map(|()| Value::Null)
            .map_err(|e| e.to_thrown())
    },
)];

/// Adds the constructors of the form's services to `registry`:
/// `doctrine.orm.form.type.entity` and `form.type_guesser.doctrine`.
fn register_form_classes(registry: &mut ClassRegistry) {
    add(registry, entity_type::CLASS, |arguments| {
        let registry = required(
            arguments,
            entity_type::CLASS,
            0,
            "registry",
            "Doctrine\\Persistence\\ManagerRegistry",
            registry_of,
        )?;
        Ok(form_type_value_with_methods(
            Arc::new(EntityType::new(registry)),
            ENTITY_TYPE_INTERFACES,
            ENTITY_TYPE_METHODS,
        ))
    });
    add(registry, DOCTRINE_ORM_TYPE_GUESSER, |arguments| {
        let registry = required(
            arguments,
            DOCTRINE_ORM_TYPE_GUESSER,
            0,
            "registry",
            "Doctrine\\Persistence\\ManagerRegistry",
            registry_of,
        )?;
        Ok(form_type_guesser_value(
            DOCTRINE_ORM_TYPE_GUESSER,
            Arc::new(DoctrineOrmTypeGuesser::new(registry)),
        ))
    });
}

/// The interfaces of `EntityType` (through `DoctrineType`).
const ENTITY_TYPE_INTERFACES: &[&str] = &[
    "Symfony\\Component\\Form\\FormTypeInterface",
    "Symfony\\Contracts\\Service\\ResetInterface",
];

/// `DoctrineType::reset()` (the `kernel.reset` tag).
const ENTITY_TYPE_METHODS: &[FormMethod<dyn FormTypeInterface>] = &[("reset", |type_, _| {
    if let Some(entity_type) = type_.as_any().downcast_ref::<EntityType>() {
        entity_type.reset();
    }
    Ok(Value::Null)
})];

/// `DoctrineOrmTypeGuesser::class`.
const DOCTRINE_ORM_TYPE_GUESSER: &str = "Symfony\\Bridge\\Doctrine\\Form\\DoctrineOrmTypeGuesser";

/// `new DatePointType()`, `new DayPointType()` and `new TimePointType()`,
/// whose services the bridge's `RegisterDatePointTypePass` defines.
///
/// The compiler pass for the DBAL types asks whether each class is a type,
/// so the classes also have their parents.
fn register_date_point_types(registry: &mut ClassRegistry) {
    for (class, parent, construct) in [
        (
            date_point_type::DATE_POINT_TYPE_CLASS,
            "Doctrine\\DBAL\\Types\\DateTimeImmutableType",
            date_point_type::date_point_type as fn() -> DatePointDbalType,
        ),
        (
            date_point_type::DAY_POINT_TYPE_CLASS,
            "Doctrine\\DBAL\\Types\\DateImmutableType",
            date_point_type::day_point_type,
        ),
        (
            date_point_type::TIME_POINT_TYPE_CLASS,
            "Doctrine\\DBAL\\Types\\TimeImmutableType",
            date_point_type::time_point_type,
        ),
    ] {
        for (class, parent) in [(parent, "Doctrine\\DBAL\\Types\\Type"), (class, parent)] {
            if registry.class(class).is_none() {
                registry.add_class(DiClassMetadata::class(class).with_parent(parent));
            }
        }
        add(registry, class, move |_| {
            Ok(TypeObject::value(Arc::new(construct())))
        });
    }
}

/// Adds the constructors of the bridge's services to `registry`.
#[expect(clippy::too_many_lines, reason = "one constructor per service class")]
pub fn register_classes(registry: &mut ClassRegistry) {
    register_date_point_types(registry);
    add(registry, DoctrineExtension::CLASS, |_| {
        Ok(ExtensionObject::value(DoctrineExtension::CLASS, || {
            let extension: Rc<dyn Extension> = Rc::new(DoctrineExtension);
            Ok(extension)
        }))
    });
    register_form_classes(registry);
    add(registry, DoctrineInitializer::CLASS, |arguments| {
        let registry = required(
            arguments,
            DoctrineInitializer::CLASS,
            0,
            "registry",
            "Doctrine\\Persistence\\ManagerRegistry",
            registry_of,
        )?;
        Ok(ServiceObject::with_methods(
            DoctrineInitializer::CLASS,
            &["Symfony\\Component\\Validator\\ObjectInitializerInterface"],
            Arc::new(DoctrineInitializer::new(registry)),
            INITIALIZER_METHODS,
        ))
    });
    add(registry, property_info::CLASS, |arguments| {
        // The entity manager service is lazy: the extractor reads unmapped
        // classes without initializing it.
        let manager = argument(arguments, 0, "entityManager");
        if manager.as_object().is_none() {
            return Err(super::type_error(
                property_info::CLASS,
                0,
                "entityManager",
                "Doctrine\\ORM\\EntityManagerInterface",
                &manager,
            ));
        }
        let event_manager = required(
            arguments,
            property_info::CLASS,
            1,
            "eventManager",
            "Doctrine\\Common\\EventManager",
            EventManagerObject::downcast::<ContainerAwareEventManager>,
        )?;
        let driver = argument(arguments, 2, "metadataDriver");
        let driver = if driver.is_null() {
            None
        } else {
            Some(DriverObject::of(&driver).ok_or_else(|| {
                super::type_error(
                    property_info::CLASS,
                    2,
                    "metadataDriver",
                    "?Doctrine\\Persistence\\Mapping\\Driver\\MappingDriver",
                    &driver,
                )
            })?)
        };
        let extractor = Arc::new(property_info::DoctrineExtractor::new(
            manager,
            event_manager,
            driver,
        ));
        Ok(ExtractorService {
            class: property_info::CLASS.to_owned(),
            parents: vec![BRIDGE_DOCTRINE_EXTRACTOR.to_owned()],
            list: Some(Arc::clone(&extractor) as _),
            types: Some(Arc::clone(&extractor) as _),
            access: Some(extractor as _),
            initializable: None,
            names: None,
        }
        .into_value())
    });
    add(registry, MAP_ENTITY, |arguments| {
        MapEntity::from_arguments(arguments)
            .map(MapEntity::object)
            .map_err(|e| super::error(&e))
    });
    add(registry, ENTITY_VALUE_RESOLVER, |arguments| {
        let (registry, evaluator, defaults, type_aliases) =
            entity_value_resolver_arguments(ENTITY_VALUE_RESOLVER, arguments)?;
        Ok(ValueResolverObject::value(EntityValueResolver::new(
            registry,
            evaluator,
            defaults,
            type_aliases,
        )))
    });
    add(registry, CONSOLE_ENTITY_VALUE_RESOLVER, |arguments| {
        let (registry, evaluator, defaults, type_aliases) =
            entity_value_resolver_arguments(CONSOLE_ENTITY_VALUE_RESOLVER, arguments)?;
        Ok(ConsoleValueResolverObject::value(
            ConsoleEntityValueResolver::new(registry, evaluator, defaults, type_aliases),
        ))
    });
    EntityExists::register();
    UniqueEntity::register();
    add(registry, EntityExistsValidator::CLASS, |arguments| {
        let registry = required(
            arguments,
            EntityExistsValidator::CLASS,
            0,
            "registry",
            "Doctrine\\Persistence\\ManagerRegistry",
            registry_of,
        )?;
        Ok(ConstraintValidatorObject::value(
            EntityExistsValidator::CLASS,
            Arc::new(EntityExistsValidator::new(registry)),
        ))
    });
    add(registry, UniqueEntityValidator::CLASS, |arguments| {
        let registry = required(
            arguments,
            UniqueEntityValidator::CLASS,
            0,
            "registry",
            "Doctrine\\Persistence\\ManagerRegistry",
            registry_of,
        )?;
        Ok(ConstraintValidatorObject::value(
            UniqueEntityValidator::CLASS,
            Arc::new(UniqueEntityValidator::new(registry)),
        ))
    });
    add(registry, DoctrineLoader::CLASS, |arguments| {
        // The entity manager service is lazy (the ORM's lazy ghost, or a
        // proxy): it is initialized when the loader first needs it (not
        // while the container builds the loader).
        let manager = argument(arguments, 0, "entityManager");
        if manager.as_object().is_none() {
            return Err(super::type_error(
                DoctrineLoader::CLASS,
                0,
                "entityManager",
                "Doctrine\\ORM\\EntityManagerInterface",
                &manager,
            ));
        }
        let regexp = argument(arguments, 1, "classValidatorRegexp");
        let regexp = (!regexp.is_null()).then(|| string(&regexp));
        Ok(LoaderObject::value(
            DoctrineLoader::CLASS,
            Arc::new(LazyDoctrineLoader {
                manager,
                regexp,
                loader: OnceLock::new(),
            }),
        ))
    });
}

/// A `DoctrineLoader` over a lazy entity manager service: the loader is
/// made with the real manager on first use.
struct LazyDoctrineLoader {
    manager: Value,
    regexp: Option<String>,
    loader: OnceLock<DoctrineLoader>,
}

impl LoaderInterface for LazyDoctrineLoader {
    fn load_class_metadata(&self, metadata: &mut ClassMetadata) -> Result<bool, Error> {
        if self.loader.get().is_none() {
            let manager = initialize_lazy_object(&self.manager)
                .map_err(|e| Error::php(Thrown::new(e.class(), e.message(), e.code())))?;
            let entity_manager = ObjectManagerObject::entity_manager_of(&manager).ok_or_else(|| {
                Error::php(Thrown::new(
                    "TypeError",
                    format!(
                        "{}::__construct(): Argument #1 ($entityManager) must be of type Doctrine\\ORM\\EntityManagerInterface, {} given",
                        DoctrineLoader::CLASS,
                        manager.debug_type()
                    ),
                    0,
                ))
            })?;
            let _ = self
                .loader
                .set(DoctrineLoader::new(entity_manager, self.regexp.clone()));
        }
        self.loader
            .get()
            .map_or(Ok(false), |loader| loader.load_class_metadata(metadata))
    }
}

/// The bridge's `DoctrineExtractor`, which the bundle's extends.
const BRIDGE_DOCTRINE_EXTRACTOR: &str =
    "Symfony\\Bridge\\Doctrine\\PropertyInfo\\DoctrineExtractor";

/// The registry, `ExpressionLanguage::evaluate()`, default `MapEntity` and
/// type aliases of an `EntityValueResolver`.
type EntityValueResolverArguments = (
    Arc<dyn ManagerRegistry>,
    Option<ExpressionEvaluator>,
    MapEntity,
    Vec<(String, String)>,
);

/// The arguments of `new EntityValueResolver($registry,
/// $expressionLanguage, $defaults, $typeAliases)`, of the controller's or
/// the console's resolver (`class`): the registry, the
/// `ExpressionLanguage`'s `evaluate()`, the default `MapEntity` and the
/// type aliases.
fn entity_value_resolver_arguments(
    class: &str,
    arguments: &PhpArray,
) -> super::Result<EntityValueResolverArguments> {
    let registry = required(
        arguments,
        class,
        0,
        "registry",
        "Doctrine\\Persistence\\ManagerRegistry",
        registry_of,
    )?;
    let expression_language = argument(arguments, 1, "expressionLanguage");
    let expression_evaluator = if expression_language.is_null() {
        None
    } else {
        let language =
            ExpressionLanguageObject::created(&expression_language)?.ok_or_else(|| {
                super::type_error(
                    class,
                    1,
                    "expressionLanguage",
                    &format!("?{EXPRESSION_LANGUAGE}"),
                    &expression_language,
                )
            })?;
        Some(evaluator(language))
    };
    let defaults = argument(arguments, 2, "defaults");
    let defaults = if defaults.is_null() {
        MapEntity::default()
    } else {
        MapEntity::of(&defaults)
            .cloned()
            .ok_or_else(|| super::type_error(class, 2, "defaults", MAP_ENTITY, &defaults))?
    };
    let type_aliases = super::string_map(&super::array(arguments, class, 3, "typeAliases")?);
    Ok((registry, expression_evaluator, defaults, type_aliases))
}

//! `DoctrineMetadataCacheWarmer` as a service.
//!
//! Upstream: none

use std::sync::Arc;

use php2rs_compatibility_tools::value::{PhpArray, Thrown, Value};
use symfony_dependency_injection::class_metadata::ClassRegistry;
use symfony_dependency_injection::service_object::initialize_lazy_object;
use symfony_doctrine_bridge::form::values::ObjectManagerObject;

use super::object::Method;
use super::{ServiceObject, add, argument, string};
use crate::cache_warmer::DoctrineMetadataCacheWarmer;

/// A warmer over the entity manager service, which can be lazy: the
/// service stays as it is until `warmUp()`.
struct LazyWarmer {
    entity_manager: Value,
    php_array_file: String,
}

impl LazyWarmer {
    fn warmer(&self) -> Result<DoctrineMetadataCacheWarmer, Thrown> {
        let manager = initialize_lazy_object(&self.entity_manager)
            .map_err(|e| Thrown::new(e.class(), e.message(), e.code()))?;
        let entity_manager = ObjectManagerObject::entity_manager_of(&manager).ok_or_else(|| {
            Thrown::new(
                "TypeError",
                format!(
                    "{}::__construct(): Argument #1 ($entityManager) must be of type Doctrine\\ORM\\EntityManagerInterface, {} given",
                    DoctrineMetadataCacheWarmer::CLASS,
                    manager.debug_type()
                ),
                0,
            )
        })?;
        Ok(DoctrineMetadataCacheWarmer::new(
            entity_manager,
            self.php_array_file.clone(),
        ))
    }
}

const METHODS: &[Method<LazyWarmer>] = &[
    // optional, whatever the entity manager is
    ("isOptional", |_, _| Ok(Value::Bool(true))),
    ("warmUp", |warmer, arguments| {
        let cache_dir = arguments.first().map_or_default(string);
        let build_dir = arguments.get(1).filter(|dir| !dir.is_null()).map(string);
        let classes = warmer.warmer()?.warm_up(&cache_dir, build_dir.as_deref())?;
        Ok(Value::Array(PhpArray::list(
            classes.into_iter().map(Value::from),
        )))
    }),
];

/// Adds the constructor of the warmer to `registry`.
pub fn register_classes(registry: &mut ClassRegistry) {
    add(registry, DoctrineMetadataCacheWarmer::CLASS, |arguments| {
        Ok(ServiceObject::with_methods(
            DoctrineMetadataCacheWarmer::CLASS,
            &["Symfony\\Component\\HttpKernel\\CacheWarmer\\CacheWarmerInterface"],
            Arc::new(LazyWarmer {
                entity_manager: argument(arguments, 0, "entityManager"),
                php_array_file: string(&argument(arguments, 1, "phpArrayFile")),
            }),
            METHODS,
        ))
    });
}

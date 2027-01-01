//! Port of `Doctrine\Bundle\DoctrineBundle\Repository\ContainerRepositoryFactory`.
//!
//! Fetches repositories from the container or falls back to normal
//! creation.
//!
//! `new $repositoryClassName($entityManager, $metadata)` is the ORM's
//! `EntityRepository` of that class (a class persistence's class registry
//! declares, which extends `EntityRepository`), as the ORM's
//! `DefaultRepositoryFactory` makes it.
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project;
//! distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle src/Repository/ContainerRepositoryFactory.php

#![expect(
    clippy::disallowed_types,
    reason = "the factory shares the container and the repositories it made (Arc), as PHP shares objects"
)]

use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use php2rs_compatibility_tools::value::Thrown;
use php2rs_doctrine_orm::entity_manager_interface::EntityManagerInterface;
use php2rs_doctrine_orm::entity_repository::EntityRepository;
use php2rs_doctrine_orm::mapping::ClassMetadata;
use php2rs_doctrine_orm::repository::RepositoryFactory;
use php2rs_doctrine_persistence::php_reflection;
use psr_container::ContainerInterface;
use symfony_dependency_injection::class_metadata::{ClassRegistry, current_class_registry};

use super::repository_of;
use super::service_entity_repository::{
    ENTITY_REPOSITORY, SERVICE_ENTITY_REPOSITORY_INTERFACE, register_classes,
};
use crate::container::thrown;
use crate::dependency_injection::compiler::service_repository_compiler_pass::REPOSITORY_SERVICE_TAG;
use crate::services::classes::declare_class;

/// The guard of a lock; a poisoned one as the panic left it.
#[expect(
    clippy::disallowed_methods,
    reason = "a panic in another thread leaves the data usable, as PHP has no poisoning"
)]
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn runtime_exception(message: String) -> Thrown {
    Thrown::new("RuntimeException", message, 0)
}

/// `final class ContainerRepositoryFactory implements RepositoryFactory`
/// (`@internal`).
pub struct ContainerRepositoryFactory {
    container: Arc<dyn ContainerInterface>,
    /// The classes of the container that makes the factory: a repository
    /// class of them is declared for the ORM ([`declare_class`]).
    classes: Option<Arc<ClassRegistry>>,
    managed_repositories: Mutex<HashMap<String, Arc<EntityRepository>>>,
}

impl fmt::Debug for ContainerRepositoryFactory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ContainerRepositoryFactory")
            .finish_non_exhaustive()
    }
}

impl ContainerRepositoryFactory {
    /// `ContainerRepositoryFactory::class`.
    pub const CLASS: &'static str =
        "Doctrine\\Bundle\\DoctrineBundle\\Repository\\ContainerRepositoryFactory";

    /// `new ContainerRepositoryFactory($container)`: `$container` is a
    /// service locator containing the repositories.
    pub fn new(container: Arc<dyn ContainerInterface>) -> Self {
        register_classes();
        Self {
            container,
            classes: current_class_registry(),
            managed_repositories: Mutex::new(HashMap::new()),
        }
    }

    /// Loads the class, as `class_exists()` does: the container's class
    /// of that name is declared for the ORM.
    fn autoload(&self, class: &str) {
        if let Some(classes) = &self.classes {
            declare_class(classes, class);
        }
    }

    /// `getOrCreateRepository($entityManager, $metadata)`.
    fn get_or_create_repository(
        &self,
        entity_manager: &Arc<dyn EntityManagerInterface>,
        metadata: Arc<ClassMetadata>,
    ) -> Result<Arc<EntityRepository>, Thrown> {
        let (name, custom) = {
            let info = metadata.read();
            (
                info.get_name().to_owned(),
                info.custom_repository_class_name.clone(),
            )
        };
        // `spl_object_id($entityManager)`
        let repository_hash = format!("{name}#{}", Arc::as_ptr(entity_manager).cast::<()>().addr());
        if let Some(repository) = lock(&self.managed_repositories).get(&repository_hash)
            // a repository of a manager that is gone had another object id
            && repository.get_entity_manager().is_ok()
        {
            return Ok(Arc::clone(repository));
        }

        let repository_class_name = custom.filter(|class| !class.is_empty()).unwrap_or_else(|| {
            entity_manager
                .get_configuration()
                .get_default_repository_class_name()
        });

        // `new $repositoryClassName(...)`, returned as an `EntityRepository`
        if !repository_class_name.eq_ignore_ascii_case(ENTITY_REPOSITORY) {
            self.autoload(&repository_class_name);
            if !php_reflection::class_exists(&repository_class_name) {
                return Err(Thrown::new(
                    "Error",
                    format!("Class \"{repository_class_name}\" not found"),
                    0,
                ));
            }
            if !php_reflection::is_a(&repository_class_name, ENTITY_REPOSITORY) {
                return Err(Thrown::new(
                    "TypeError",
                    format!(
                        "{}::getOrCreateRepository(): Return value must be of type {ENTITY_REPOSITORY}, {repository_class_name} returned",
                        Self::CLASS
                    ),
                    0,
                ));
            }
        }

        let repository = Arc::new(EntityRepository::with_class(
            entity_manager,
            metadata,
            repository_class_name,
        ));
        lock(&self.managed_repositories).insert(repository_hash, Arc::clone(&repository));
        Ok(repository)
    }
}

impl RepositoryFactory for ContainerRepositoryFactory {
    /// Gets the repository for an entity class.
    fn get_repository(
        &self,
        entity_manager: &Arc<dyn EntityManagerInterface>,
        entity_name: &str,
    ) -> Result<Arc<EntityRepository>, Thrown> {
        let metadata = entity_manager.get_class_metadata(entity_name)?;
        let (metadata_name, custom_repository_name) = {
            let info = metadata.read();
            (info.name.clone(), info.custom_repository_class_name.clone())
        };
        let repository_service_id = custom_repository_name.clone().unwrap_or_default();

        if let Some(custom_repository_name) = custom_repository_name {
            // fetch from the container
            if self.container.has(custom_repository_name.as_bytes()) {
                let repository = self
                    .container
                    .get(custom_repository_name.as_bytes())
                    .map_err(|e| thrown(&*e))?;

                if let Some(repository) = repository_of(&repository) {
                    return repository;
                }
                // An object of the application's own class.
                let is_repository = repository
                    .as_object()
                    .is_some_and(|object| object.instance_of(ENTITY_REPOSITORY));
                return if is_repository {
                    Ok(Arc::new(EntityRepository::with_object(
                        entity_manager,
                        metadata,
                        repository,
                    )))
                } else {
                    Err(runtime_exception(format!(
                        "The service \"{repository_service_id}\" must extend EntityRepository (e.g. by extending ServiceEntityRepository), \"{}\" given.",
                        repository.debug_type()
                    )))
                };
            }

            self.autoload(&custom_repository_name);
            // if not in the container but the class/id implements the interface, throw an error
            if php_reflection::is_a(&custom_repository_name, SERVICE_ENTITY_REPOSITORY_INTERFACE) {
                return Err(runtime_exception(format!(
                    "The \"{custom_repository_name}\" entity repository implements \"{SERVICE_ENTITY_REPOSITORY_INTERFACE}\", but its service could not be found. Make sure the service exists and is tagged with \"{REPOSITORY_SERVICE_TAG}\"."
                )));
            }

            if !php_reflection::class_exists(&custom_repository_name)
                && !custom_repository_name.eq_ignore_ascii_case(ENTITY_REPOSITORY)
            {
                return Err(runtime_exception(format!(
                    "The \"{metadata_name}\" entity has a repositoryClass set to \"{custom_repository_name}\", but this is not a valid class. Check your class naming. If this is meant to be a service id, make sure this service exists and is tagged with \"{REPOSITORY_SERVICE_TAG}\"."
                )));
            }

            // allow the repository to be created below
        }

        self.get_or_create_repository(entity_manager, metadata)
    }
}

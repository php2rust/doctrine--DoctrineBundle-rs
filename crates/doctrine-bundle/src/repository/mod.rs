//! Port of `Doctrine\Bundle\DoctrineBundle\Repository`: the repository
//! factory that fetches repositories from the container, and the base
//! class of repository services.
//!
//! A repository service is a PHP object in the container: a
//! [`ServiceEntityRepository`], or an ORM `EntityRepository` (of
//! `EntityRepository` or of a class that extends it) as a
//! [`RepositoryObject`].
//!
//! Upstream: none

#![expect(
    clippy::disallowed_types,
    reason = "a repository is shared by the container, the factory and the entity manager (Arc), as PHP shares objects"
)]

pub mod container_repository_factory;
pub mod service_entity_repository;

use std::sync::Arc;

use php2rs_compatibility_tools::value::{PhpArray, PhpObject, Thrown, Value};
use php2rs_doctrine_orm::entity_repository::EntityRepository;

pub use self::container_repository_factory::ContainerRepositoryFactory;
pub use self::service_entity_repository::{
    SERVICE_ENTITY_REPOSITORY_INTERFACE, ServiceEntityRepository,
};

/// An ORM `EntityRepository` as a PHP object of its class.
#[derive(Debug)]
pub struct RepositoryObject(Arc<EntityRepository>);

impl RepositoryObject {
    /// The repository as a value.
    #[must_use]
    pub fn value(repository: Arc<EntityRepository>) -> Value {
        Value::new_object(Self(repository))
    }
}

impl PhpObject for RepositoryObject {
    fn class(&self) -> &str {
        self.0.get_repository_class()
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    fn instance_of(&self, class: &str) -> bool {
        self.0.instance_of(class)
    }
}

/// `$value instanceof EntityRepository`: the repository the value is
/// (a service repository resolves its own, which can fail), or `None`.
#[must_use]
pub fn repository_of(value: &Value) -> Option<Result<Arc<EntityRepository>, Thrown>> {
    let object = value.as_object()?;
    if let Some(repository) = object.downcast_ref::<RepositoryObject>() {
        return Some(Ok(Arc::clone(&repository.0)));
    }
    object
        .downcast_ref::<ServiceEntityRepository>()
        .map(ServiceEntityRepository::entity_repository)
}

//! Port of `Doctrine\Bundle\DoctrineBundle\Repository\ServiceEntityRepository`
//! and its `ServiceEntityRepositoryInterface`.
//!
//! An optional `EntityRepository` base class with a simplified constructor
//! (for autowiring): it gets the `doctrine` registry and the entity class,
//! and finds the entity manager of the class the first time a method needs
//! it. To use it in your class, inject the "registry" service and call the
//! parent constructor ([`ServiceEntityRepository::with_class`] names the
//! subclass).
//!
//! Rust differences: the ORM's `EntityRepository` is a struct, not a class
//! to extend. The repository it resolves is an `EntityRepository` of the
//! repository's own class (upstream's `new EntityRepository($manager,
//! $classMetadata)` is of `EntityRepository`; PHP code only sees the
//! subclass object that forwards to it), which is what
//! `ContainerRepositoryFactory` gives for the service. `find()`'s optional
//! `$lockMode` is [`ServiceEntityRepository::find_with_lock`]: calling it
//! is passing the argument (`func_num_args() >= 2`).
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project;
//! distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle src/Repository/ServiceEntityRepository.php
//! Upstream: doctrine/doctrine-bundle src/Repository/ServiceEntityRepositoryInterface.php

#![expect(
    clippy::disallowed_types,
    reason = "the repository shares the registry and the resolved repository (Arc), as PHP shares objects"
)]

use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, Once, PoisonError};

use php_value::{Object, PhpArray, PhpObject, Thrown, Value};
use php2rust_doctrine_collections::Criteria;
use php2rust_doctrine_dbal::LockMode;
use php2rust_doctrine_orm::entity_manager_interface::{EntityManagerInterface, entity_manager_of};
use php2rust_doctrine_orm::entity_repository::EntityRepository;
use php2rust_doctrine_orm::lazy_criteria_collection::LazyCriteriaCollection;
use php2rust_doctrine_orm::mapping::ClassMetadata;
use php2rust_doctrine_orm::query::{Expr, ResultSetMappingBuilder};
use php2rust_doctrine_orm::query_builder::QueryBuilder;
use php2rust_doctrine_persistence::ManagerRegistry;
use php2rust_doctrine_persistence::php_reflection::{self, ClassInfo, register_class};

use crate::deprecations;

/// `Doctrine\Bundle\DoctrineBundle\Repository\ServiceEntityRepositoryInterface`:
/// signals that a repository should be loaded from the container.
pub const SERVICE_ENTITY_REPOSITORY_INTERFACE: &str =
    "Doctrine\\Bundle\\DoctrineBundle\\Repository\\ServiceEntityRepositoryInterface";

/// `Doctrine\ORM\EntityRepository`.
pub(crate) const ENTITY_REPOSITORY: &str = "Doctrine\\ORM\\EntityRepository";

/// The interfaces `EntityRepository` implements.
const ENTITY_REPOSITORY_INTERFACES: [&str; 2] = [
    "Doctrine\\Persistence\\ObjectRepository",
    "Doctrine\\Common\\Collections\\Selectable",
];

/// The link of the deprecation of `find($id, null)`.
const NULL_LOCK_MODE_DEPRECATION: &str = "https://github.com/doctrine/DoctrineBundle/pull/2284";

/// The guard of a lock; a poisoned one as the panic left it.
#[expect(
    clippy::disallowed_methods,
    reason = "a panic in another thread leaves the data usable, as PHP has no poisoning"
)]
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Declares the interface and the class in persistence's class registry
/// (`class_exists()`, `is_a()`), once. The ORM declares no
/// `EntityRepository` there: `is_a()` follows the parent's name.
pub fn register_classes() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        register_class(ClassInfo::interface(SERVICE_ENTITY_REPOSITORY_INTERFACE));
        register_class(
            ClassInfo::class(ServiceEntityRepository::CLASS)
                .extends(ENTITY_REPOSITORY)
                .implements(SERVICE_ENTITY_REPOSITORY_INTERFACE),
        );
    });
}

/// `class ServiceEntityRepository extends EntityRepository implements
/// ServiceEntityRepositoryInterface`.
pub struct ServiceEntityRepository {
    registry: Arc<dyn ManagerRegistry>,
    entity_class: String,
    /// The class of the repository object: `ServiceEntityRepository` or
    /// the subclass.
    class: String,
    repository: Mutex<Option<Arc<EntityRepository>>>,
}

impl fmt::Debug for ServiceEntityRepository {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ServiceEntityRepository")
            .field("class", &self.class)
            .field("entity_class", &self.entity_class)
            .finish_non_exhaustive()
    }
}

impl ServiceEntityRepository {
    /// `ServiceEntityRepository::class`.
    pub const CLASS: &'static str =
        "Doctrine\\Bundle\\DoctrineBundle\\Repository\\ServiceEntityRepository";

    /// `new ServiceEntityRepository($registry, $entityClass)`:
    /// `$entityClass` is the class name of the entity this repository
    /// manages.
    pub fn new(registry: Arc<dyn ManagerRegistry>, entity_class: impl Into<String>) -> Self {
        Self::with_class(registry, entity_class, Self::CLASS)
    }

    /// `parent::__construct($registry, $entityClass)` in the subclass
    /// `class`.
    pub fn with_class(
        registry: Arc<dyn ManagerRegistry>,
        entity_class: impl Into<String>,
        class: impl Into<String>,
    ) -> Self {
        register_classes();
        Self {
            registry,
            entity_class: entity_class.into(),
            class: class.into(),
            repository: Mutex::new(None),
        }
    }

    /// The class of the repository (`get_class($repository)`).
    #[must_use]
    pub fn get_repository_class(&self) -> &str {
        &self.class
    }

    /// `$this->repository ??= $this->resolveRepository()`: the repository
    /// the methods forward to.
    pub fn entity_repository(&self) -> Result<Arc<EntityRepository>, Thrown> {
        let mut repository = lock(&self.repository);
        if let Some(repository) = repository.as_ref() {
            return Ok(Arc::clone(repository));
        }
        let resolved = Arc::new(self.resolve_repository()?);
        *repository = Some(Arc::clone(&resolved));
        Ok(resolved)
    }

    /// `createQueryBuilder($alias, $indexBy)`.
    pub fn create_query_builder(
        &self,
        alias: &str,
        index_by: Option<&str>,
    ) -> Result<QueryBuilder, Thrown> {
        self.entity_repository()?
            .create_query_builder(alias, index_by)
    }

    /// `createResultSetMappingBuilder($alias)`.
    pub fn create_result_set_mapping_builder(
        &self,
        alias: &str,
    ) -> Result<ResultSetMappingBuilder, Thrown> {
        self.entity_repository()?
            .create_result_set_mapping_builder(alias)
    }

    /// `find($id)`: the ORM applies its own default lock mode.
    pub async fn find(&self, id: Value) -> Result<Option<Object>, Thrown> {
        self.entity_repository()?.find(id).await
    }

    /// `find($id, $lockMode, $lockVersion)`. `None` is PHP's `null`, which
    /// is deprecated; the ORM then applies its own default.
    pub async fn find_with_lock(
        &self,
        id: Value,
        lock_mode: Option<LockMode>,
        lock_version: Option<Value>,
    ) -> Result<Option<Object>, Thrown> {
        if lock_mode.is_none() {
            deprecations::trigger(NULL_LOCK_MODE_DEPRECATION, || {
                format!(
                    "Passing null as $lockMode to {}::find() is deprecated and will not be possible in DoctrineBundle 4.0, pass LockMode::NONE instead.",
                    Self::CLASS
                )
            });
        }

        let repository = self.entity_repository()?;

        // Let the ORM apply its own default: before ORM 3.7, LockMode::NONE refreshes an entity
        // that is already managed, and since ORM 3.7, passing null is deprecated.
        match (lock_mode, lock_version) {
            (None, None) => repository.find(id).await,
            (None, Some(lock_version)) => {
                repository
                    .find_with_lock(id, LockMode::None, Some(lock_version))
                    .await
            }
            (Some(lock_mode), lock_version) => {
                repository.find_with_lock(id, lock_mode, lock_version).await
            }
        }
    }

    /// `findBy($criteria, $orderBy, $limit, $offset)`.
    pub async fn find_by(
        &self,
        criteria: &PhpArray,
        order_by: Option<&PhpArray>,
        limit: Option<i64>,
        offset: Option<i64>,
    ) -> Result<Vec<Object>, Thrown> {
        self.entity_repository()?
            .find_by(criteria, order_by, limit, offset)
            .await
    }

    /// `findOneBy($criteria, $orderBy)`.
    pub async fn find_one_by(
        &self,
        criteria: &PhpArray,
        order_by: Option<&PhpArray>,
    ) -> Result<Option<Object>, Thrown> {
        self.entity_repository()?
            .find_one_by(criteria, order_by)
            .await
    }

    /// `count($criteria)`.
    pub async fn count(&self, criteria: &PhpArray) -> Result<i64, Thrown> {
        self.entity_repository()?.count(criteria).await
    }

    /// `__call($method, $arguments)`.
    pub async fn call(&self, method: &str, arguments: Vec<Value>) -> Result<Value, Thrown> {
        self.entity_repository()?.call(method, arguments).await
    }

    /// `getClassName()` (`EntityRepository`'s, over `getEntityName()`).
    pub fn get_class_name(&self) -> Result<String, Thrown> {
        self.get_entity_name()
    }

    /// `getEntityName()`.
    pub fn get_entity_name(&self) -> Result<String, Thrown> {
        Ok(self.entity_repository()?.get_class_name().to_owned())
    }

    /// `getEntityManager()`.
    pub fn get_entity_manager(&self) -> Result<Arc<dyn EntityManagerInterface>, Thrown> {
        self.entity_repository()?.get_entity_manager()
    }

    /// `expr()`.
    pub fn expr(&self) -> Result<Expr, Thrown> {
        self.entity_repository()?.expr()
    }

    /// `getClassMetadata()`.
    pub fn get_class_metadata(&self) -> Result<Arc<ClassMetadata>, Thrown> {
        Ok(Arc::clone(
            self.entity_repository()?.get_class_metadata(),
        ))
    }

    /// `matching($criteria)`.
    pub fn matching(&self, criteria: &Criteria) -> Result<Arc<LazyCriteriaCollection>, Thrown> {
        self.entity_repository()?.matching(criteria)
    }

    /// `resolveRepository()`.
    fn resolve_repository(&self) -> Result<EntityRepository, Thrown> {
        let manager = self
            .registry
            .get_manager_for_class(&self.entity_class)?
            .and_then(entity_manager_of);

        let Some(manager) = manager else {
            return Err(Thrown::new(
                "LogicException",
                format!(
                    "Could not find the entity manager for class \"{}\". Check your Doctrine configuration to make sure it is configured to load this entity’s metadata.",
                    self.entity_class
                ),
                0,
            ));
        };

        let class_metadata = manager.get_class_metadata(&self.entity_class)?;

        Ok(EntityRepository::with_class(
            &manager,
            class_metadata,
            self.class.clone(),
        ))
    }
}

impl PhpObject for ServiceEntityRepository {
    fn class(&self) -> &str {
        &self.class
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    fn instance_of(&self, class: &str) -> bool {
        let class = class.trim_start_matches('\\');
        [
            Self::CLASS,
            SERVICE_ENTITY_REPOSITORY_INTERFACE,
            ENTITY_REPOSITORY,
        ]
        .into_iter()
        .chain(ENTITY_REPOSITORY_INTERFACES)
        .any(|known| known.eq_ignore_ascii_case(class))
            || php_reflection::is_a(&self.class, class)
    }
}

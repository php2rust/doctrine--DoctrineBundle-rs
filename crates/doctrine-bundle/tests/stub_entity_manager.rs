//! `createStub(EntityManagerInterface::class)`,
//! `createMock(EntityManagerInterface::class)` and
//! `createStub(ManagerRegistry::class)`: test doubles whose configured
//! methods (`$stub->method(...)->willReturn...`) answer as the test says,
//! and whose other methods return their type's default (`null`, `false`,
//! nothing). A method whose result is an object PHPUnit would stub too
//! (a connection, the unit of work) is not called by the tests, and
//! panics.
//!
//! Upstream: none

#![expect(
    clippy::disallowed_types,
    reason = "the doubles are shared as the entity manager and registry objects (Arc)"
)]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use php2rs_compatibility_tools::value::{Object, PhpArray, Thrown, Value};
use php2rs_doctrine_dbal::platforms::AbstractPlatform;
use php2rs_doctrine_dbal::{Connection, LockMode};
use php2rs_doctrine_event_manager::EventManagerInterface;
use php2rs_doctrine_orm::cache::Cache;
use php2rs_doctrine_orm::configuration::Configuration;
use php2rs_doctrine_orm::entity_manager_interface::{
    BoxFuture, EntityManagerInterface, TransactionFunc, TransactionValue,
};
use php2rs_doctrine_orm::entity_repository::EntityRepository;
use php2rs_doctrine_orm::internal::hydration::AbstractHydrator;
use php2rs_doctrine_orm::mapping::class_metadata_factory::LazyPlatform;
use php2rs_doctrine_orm::mapping::{ClassMetadata, ClassMetadataFactory};
use php2rs_doctrine_orm::native_query::NativeQuery;
use php2rs_doctrine_orm::proxy::ProxyFactory;
use php2rs_doctrine_orm::query::context::QueryContext;
use php2rs_doctrine_orm::query::{Expr, FilterCollection, Query, ResultSetMapping};
use php2rs_doctrine_orm::query_builder::QueryBuilder;
use php2rs_doctrine_orm::unit_of_work::UnitOfWork;
use php2rs_doctrine_persistence::{
    Connection as PersistenceConnection, ConnectionRegistry, ManagerRegistry, Managers,
    ObjectManager, ObjectRepository,
};

/// What `getClassMetadata()` answers.
type ClassMetadataCallback = Box<dyn Fn(&str) -> Result<Arc<ClassMetadata>, Thrown> + Send + Sync>;

/// `createStub(EntityManagerInterface::class)`, with `getClassMetadata()`,
/// `getConfiguration()` and `isOpen()` configured; it counts the calls of
/// `clear()` (`expects($this->once())->method('clear')`).
pub struct StubEntityManager {
    class_metadata: ClassMetadataCallback,
    configuration: Configuration,
    open: bool,
    clears: AtomicUsize,
}

/// A method the tests do not configure, whose result PHPUnit would stub.
fn not_configured(method: &str) -> ! {
    panic!("EntityManagerInterface::{method}() is not configured on the stub")
}

impl StubEntityManager {
    /// The stub: `getClassMetadata()` answers `class_metadata($class)`,
    /// `getConfiguration()` gives `new Configuration()`.
    pub fn new(
        class_metadata: impl Fn(&str) -> Result<Arc<ClassMetadata>, Thrown> + Send + Sync + 'static,
    ) -> Arc<Self> {
        Arc::new(Self {
            class_metadata: Box::new(class_metadata),
            configuration: Configuration::new(),
            open: false,
            clears: AtomicUsize::new(0),
        })
    }

    /// `createMock(EntityManagerInterface::class)` whose `isOpen()`
    /// returns `open`.
    pub fn mock(open: bool) -> Arc<Self> {
        Arc::new(Self {
            class_metadata: Box::new(|_| not_configured("getClassMetadata")),
            configuration: Configuration::new(),
            open,
            clears: AtomicUsize::new(0),
        })
    }

    /// How many times `clear()` was called.
    pub fn clears(&self) -> usize {
        self.clears.load(Ordering::SeqCst)
    }
}

php2rs_doctrine_orm::object_manager_through_interface!([] StubEntityManager);

impl EntityManagerInterface for StubEntityManager {
    fn as_object_manager(&self) -> &dyn ObjectManager {
        self
    }

    fn as_query_context(self: Arc<Self>) -> Arc<dyn QueryContext> {
        not_configured("asQueryContext")
    }

    fn query_context(&self) -> &dyn QueryContext {
        not_configured("queryContext")
    }

    fn get_repository(&self, _: &str) -> Result<Arc<EntityRepository>, Thrown> {
        not_configured("getRepository")
    }

    fn get_cache(&self) -> Option<Arc<dyn Cache>> {
        None
    }

    fn get_connection(&self) -> &Arc<Connection> {
        not_configured("getConnection")
    }

    fn get_metadata_factory(&self) -> &Arc<ClassMetadataFactory> {
        not_configured("getMetadataFactory")
    }

    fn get_expression_builder(&self) -> Expr {
        not_configured("getExpressionBuilder")
    }

    fn begin_transaction(&self) -> BoxFuture<'_, Result<(), Thrown>> {
        Box::pin(async { Ok(()) })
    }

    fn wrap_in_transaction_boxed<'a>(
        &'a self,
        _: TransactionFunc<'a>,
    ) -> BoxFuture<'a, Result<TransactionValue, Thrown>> {
        not_configured("wrapInTransaction")
    }

    fn commit(&self) -> BoxFuture<'_, Result<(), Thrown>> {
        Box::pin(async { Ok(()) })
    }

    fn rollback(&self) -> BoxFuture<'_, Result<(), Thrown>> {
        Box::pin(async { Ok(()) })
    }

    fn create_query(&self, _: &str) -> Query {
        not_configured("createQuery")
    }

    fn create_native_query(&self, _: &str, _: ResultSetMapping) -> Result<NativeQuery, Thrown> {
        not_configured("createNativeQuery")
    }

    fn create_query_builder(&self) -> QueryBuilder {
        not_configured("createQueryBuilder")
    }

    fn find_with_lock<'a>(
        &'a self,
        _: &'a str,
        _: Value,
        _: Option<LockMode>,
        _: Option<Value>,
    ) -> BoxFuture<'a, Result<Option<Object>, Thrown>> {
        Box::pin(async { Ok(None) })
    }

    fn refresh_with_lock<'a>(
        &'a self,
        _: &'a Object,
        _: Option<LockMode>,
    ) -> BoxFuture<'a, Result<(), Thrown>> {
        Box::pin(async { Ok(()) })
    }

    fn get_reference<'a>(
        &'a self,
        _: &'a str,
        _: Value,
    ) -> BoxFuture<'a, Result<Option<Object>, Thrown>> {
        Box::pin(async { Ok(None) })
    }

    fn close(&self) {}

    fn lock<'a>(
        &'a self,
        _: &'a Object,
        _: LockMode,
        _: Option<&'a Value>,
    ) -> BoxFuture<'a, Result<(), Thrown>> {
        Box::pin(async { Ok(()) })
    }

    fn get_event_manager(&self) -> Arc<dyn EventManagerInterface> {
        not_configured("getEventManager")
    }

    fn get_configuration(&self) -> &Configuration {
        &self.configuration
    }

    fn is_open(&self) -> bool {
        self.open
    }

    fn get_unit_of_work(&self) -> &UnitOfWork {
        not_configured("getUnitOfWork")
    }

    fn new_hydrator(&self, _: &str) -> Result<Box<dyn AbstractHydrator>, Thrown> {
        not_configured("newHydrator")
    }

    fn get_proxy_factory(&self) -> ProxyFactory {
        not_configured("getProxyFactory")
    }

    fn set_proxy_factory(&self, _: ProxyFactory) {}

    fn get_filters(&self) -> &FilterCollection {
        not_configured("getFilters")
    }

    fn is_filters_state_clean(&self) -> bool {
        false
    }

    fn has_filters(&self) -> bool {
        false
    }

    fn get_class_metadata(&self, class_name: &str) -> Result<Arc<ClassMetadata>, Thrown> {
        (self.class_metadata)(class_name)
    }

    fn persist(&self, _: &Object) -> Result<(), Thrown> {
        Ok(())
    }

    fn persist_async<'a>(&'a self, _: &'a Object) -> BoxFuture<'a, Result<(), Thrown>> {
        Box::pin(async { Ok(()) })
    }

    fn remove<'a>(&'a self, _: &'a Object) -> BoxFuture<'a, Result<(), Thrown>> {
        Box::pin(async { Ok(()) })
    }

    fn clear(&self) -> Result<(), Thrown> {
        self.clears.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    fn detach(&self, _: &Object) -> Result<(), Thrown> {
        Ok(())
    }

    fn flush(&self) -> BoxFuture<'_, Result<(), Thrown>> {
        Box::pin(async { Ok(()) })
    }

    fn initialize_object<'a>(&'a self, _: &'a Object) -> BoxFuture<'a, Result<(), Thrown>> {
        Box::pin(async { Ok(()) })
    }

    fn is_uninitialized_object(&self, _: &Value) -> bool {
        false
    }

    fn contains(&self, _: &Object) -> Result<bool, Thrown> {
        Ok(false)
    }

    fn get_platform(&self) -> &(dyn AbstractPlatform + Send + Sync) {
        not_configured("getPlatform")
    }

    fn shared_platform(&self) -> LazyPlatform {
        not_configured("sharedPlatform")
    }

    fn is_transient(&self, _: &str) -> Result<bool, Thrown> {
        Ok(false)
    }

    fn get_proxy(&self, _: &str, _: &PhpArray) -> Result<Object, Thrown> {
        not_configured("getProxy")
    }
}

/// `createStub(ManagerRegistry::class)`, with `getManagerForClass()`
/// configured to give `manager` (`null` when it is `None`).
pub struct StubManagerRegistry {
    manager: Option<Arc<dyn ObjectManager>>,
    /// The one connection of `getConnection()`, with its name.
    connection: Option<(String, Arc<Connection>)>,
}

impl StubManagerRegistry {
    /// The stub whose `getManagerForClass()` gives `manager`, or `null`.
    pub fn registry(manager: Option<Arc<dyn ObjectManager>>) -> Arc<dyn ManagerRegistry> {
        Arc::new(Self {
            manager,
            connection: None,
        })
    }

    /// The stub whose default and only connection is `connection`.
    pub fn with_connection(name: &str, connection: Arc<Connection>) -> Arc<dyn ManagerRegistry> {
        Arc::new(Self {
            manager: None,
            connection: Some((name.to_owned(), connection)),
        })
    }
}

impl ConnectionRegistry for StubManagerRegistry {
    fn get_default_connection_name(&self) -> String {
        String::new()
    }

    fn get_connection(&self, name: Option<&str>) -> Result<PersistenceConnection, Thrown> {
        let Some((only, connection)) = &self.connection else {
            panic!("ManagerRegistry::getConnection() is not configured on the stub")
        };
        match name {
            Some(name) if name != only => Err(Thrown::new(
                "InvalidArgumentException",
                format!("Doctrine ORM Connection named \"{name}\" does not exist."),
                0,
            )),
            _ => {
                let connection: PersistenceConnection = connection.clone();
                Ok(connection)
            }
        }
    }

    fn get_connections(&self) -> Result<Vec<(String, PersistenceConnection)>, Thrown> {
        Ok(Vec::new())
    }

    fn get_connection_names(&self) -> Vec<(String, String)> {
        Vec::new()
    }
}

impl ManagerRegistry for StubManagerRegistry {
    fn get_default_manager_name(&self) -> String {
        String::new()
    }

    fn get_manager(&self, _: Option<&str>) -> Result<Arc<dyn ObjectManager>, Thrown> {
        panic!("ManagerRegistry::getManager() is not configured on the stub")
    }

    fn get_managers(&self) -> Result<Managers, Thrown> {
        Ok(Managers::default())
    }

    fn reset_manager(&self, _: Option<&str>) -> Result<Arc<dyn ObjectManager>, Thrown> {
        panic!("ManagerRegistry::resetManager() is not configured on the stub")
    }

    fn get_manager_names(&self) -> Vec<(String, String)> {
        Vec::new()
    }

    fn get_repository(
        &self,
        _: &str,
        _: Option<&str>,
    ) -> Result<Arc<dyn ObjectRepository>, Thrown> {
        panic!("ManagerRegistry::getRepository() is not configured on the stub")
    }

    fn get_manager_for_class(&self, _: &str) -> Result<Option<Arc<dyn ObjectManager>>, Thrown> {
        Ok(self.manager.clone())
    }
}

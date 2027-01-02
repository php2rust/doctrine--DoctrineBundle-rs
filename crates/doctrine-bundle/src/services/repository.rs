//! The `repository` variable of a `#[MapEntity(expr: ...)]` expression,
//! with the methods an expression calls.
//!
//! The bridge passes an object of its own that has the methods of
//! `ObjectRepository` for an object manager that is not the ORM's, and
//! only `createQueryBuilder()` for the ORM's. The expression language asks
//! an object for its method names before it calls one. [`RepositoryObject`]
//! takes the place of both: it names its methods and has those of
//! `EntityRepository`, with the `findBy*()`, `findOneBy*()` and `countBy*()`
//! of `EntityRepository::__call()`.
//!
//! An `EntityManagerDecorator` does not give the manager behind a query
//! builder (`QueryContext::as_entity_manager()`): with one, the bridge's
//! object stays. A custom repository's own methods run when
//! `register_repository_method()` registered them and the expression
//! language is told their names, which the ORM port does not list.
//!
//! Upstream: none

#![expect(
    clippy::disallowed_types,
    reason = "a repository is shared by its manager and the expression's values (Arc), as PHP shares objects"
)]

use std::fmt;
use std::sync::Arc;

use php2rs_compatibility_tools::value::ops::to_int;
use php2rs_compatibility_tools::value::{Object, PhpArray, PhpObject, Thrown, Value};
use php2rs_doctrine_orm::entity_manager_interface::entity_manager_of;
use php2rs_doctrine_orm::entity_repository::EntityRepository;
use php2rs_doctrine_orm::object::{Call, find_method};
use php2rs_doctrine_orm::run_now::run_now;
use php2rs_doctrine_persistence::{ObjectManager, ObjectRepository};
use symfony_doctrine_bridge::form::values::{
    EntityRepositoryObject, ObjectManagerObject, ObjectRepositoryObject,
};

/// The methods of `ObjectRepository`.
const FINDERS: [&str; 5] = ["find", "findAll", "findBy", "findOneBy", "getClassName"];

enum Repository {
    /// The ORM's, and the bridge's object for `createQueryBuilder()`.
    Orm(Arc<EntityRepository>, Value),
    Other(Arc<dyn ObjectRepository>),
}

/// A repository as the PHP object an expression calls.
struct RepositoryObject {
    repository: Repository,
    class: String,
}

impl fmt::Debug for RepositoryObject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RepositoryObject")
            .field("class", &self.class)
            .finish_non_exhaustive()
    }
}

/// `$values` with its repository, if the bridge put one there, as a
/// [`RepositoryObject`].
pub(super) fn with_repository(values: &PhpArray) -> Result<PhpArray, Thrown> {
    let mut values = values.clone();
    if let Some(bridged) = values.get(&"repository".into())
        && let Some(repository) = repository_object(bridged)?
    {
        values.insert("repository", repository);
    }
    Ok(values)
}

/// `$manager->getRepository($class)` as the PHP object that code calls.
///
/// An application with repositories as PHP objects registers its own
/// `getRepository()` for the class of the entity manager.
pub(super) fn repository_value(
    manager: &Arc<dyn ObjectManager>,
    class: &str,
) -> Result<Value, Thrown> {
    let object = ObjectManagerObject::value(manager);
    if let Some(object) = object.as_object()
        && let Some(body) = find_method(object.class(), "getRepository")
    {
        return body(object, Call::with(&[class.into()]));
    }
    let bridged = match entity_manager_of(Arc::clone(manager)) {
        Some(entity_manager) => EntityRepositoryObject::value(entity_manager, class),
        None => ObjectRepositoryObject::value(manager.get_repository(class)?),
    };
    Ok(repository_object(&bridged)?.unwrap_or(bridged))
}

/// The [`RepositoryObject`] for the bridge's object; none for another
/// value.
fn repository_object(bridged: &Value) -> Result<Option<Value>, Thrown> {
    let Some(object) = bridged.as_object() else {
        return Ok(None);
    };
    if let Some(repository) = ObjectRepositoryObject::repository(bridged) {
        return Ok(Some(Value::new_object(RepositoryObject {
            repository: Repository::Other(repository),
            class: object.class().to_owned(),
        })));
    }
    let Some(orm) = object.downcast_ref::<EntityRepositoryObject>() else {
        return Ok(None);
    };
    // The bridge's object keeps its manager and entity to itself: the
    // query builder it makes has both.
    let builder = orm.create_query_builder("e")()?;
    let Some(manager) = Arc::clone(builder.get_entity_manager()).as_entity_manager() else {
        return Ok(None);
    };
    let Some(entity) = builder.get_root_entities()?.into_iter().next() else {
        return Ok(None);
    };
    let repository = manager.get_repository(&entity)?;
    if let Some(object) = repository.get_object() {
        return Ok(Some(object.clone()));
    }
    Ok(Some(Value::new_object(RepositoryObject {
        class: repository.get_repository_class().to_owned(),
        repository: Repository::Orm(repository, bridged.clone()),
    })))
}

fn array(arguments: &[Value], index: usize) -> PhpArray {
    arguments
        .get(index)
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

/// An optional array argument: `null` when absent.
fn optional_array(arguments: &[Value], index: usize) -> Option<PhpArray> {
    arguments.get(index).and_then(Value::as_array).cloned()
}

fn optional_int(arguments: &[Value], index: usize) -> Option<i64> {
    arguments
        .get(index)
        .filter(|value| !value.is_null())
        .map(to_int)
}

fn list(objects: Vec<Object>) -> Value {
    Value::Array(PhpArray::list(objects.into_iter().map(Value::Object)))
}

fn object_or_null(object: Option<Object>) -> Value {
    object.map_or(Value::Null, Value::Object)
}

/// A method of `ObjectRepository`; none for another one.
fn call_finder(
    repository: &dyn ObjectRepository,
    name: &str,
    arguments: &[Value],
) -> Option<Result<Value, Thrown>> {
    Some(match name.to_ascii_lowercase().as_str() {
        "find" => repository
            .find(arguments.first().unwrap_or(&Value::Null))
            .map(object_or_null),
        "findall" => repository.find_all().map(list),
        "findby" => repository
            .find_by(
                &array(arguments, 0),
                optional_array(arguments, 1).as_ref(),
                optional_int(arguments, 2),
                optional_int(arguments, 3),
            )
            .map(list),
        "findoneby" => repository
            .find_one_by(&array(arguments, 0))
            .map(object_or_null),
        "getclassname" => Ok(Value::string(repository.get_class_name().as_str())),
        _ => return None,
    })
}

/// `EntityRepository`'s methods, `__call()` last.
fn call_orm(
    repository: &EntityRepository,
    bridged: &Value,
    name: &str,
    arguments: &[Value],
) -> Result<Value, Thrown> {
    if name.eq_ignore_ascii_case("createQueryBuilder")
        && let Some(result) = bridged
            .as_object()
            .and_then(|object| object.call_method(name, arguments))
    {
        return result;
    }
    // ObjectRepository's findOneBy() has no $orderBy.
    if name.eq_ignore_ascii_case("findOneBy") {
        let criteria = array(arguments, 0);
        let order_by = optional_array(arguments, 1);
        return run_now(repository.find_one_by(&criteria, order_by.as_ref())).map(object_or_null);
    }
    if name.eq_ignore_ascii_case("count") {
        return repository.count_now(&array(arguments, 0)).map(Value::Int);
    }
    call_finder(repository, name, arguments)
        .unwrap_or_else(|| run_now(repository.call(name, arguments.to_vec())))
}

impl PhpObject for RepositoryObject {
    fn class(&self) -> &str {
        &self.class
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    fn instance_of(&self, class: &str) -> bool {
        match &self.repository {
            Repository::Orm(repository, _) => repository.instance_of(class),
            Repository::Other(_) => self.class.eq_ignore_ascii_case(class),
        }
    }

    fn methods(&self) -> Vec<String> {
        let mut methods: Vec<String> = FINDERS.map(str::to_owned).into();
        if let Repository::Orm(repository, _) = &self.repository {
            methods.extend(["count".to_owned(), "createQueryBuilder".to_owned()]);
            let metadata = repository.get_class_metadata();
            let fields = metadata.read();
            for field in fields
                .get_field_names()
                .into_iter()
                .chain(fields.get_association_names())
            {
                let mut chars = field.chars();
                let Some(first) = chars.next() else { continue };
                let field = format!("{}{}", first.to_ascii_uppercase(), chars.as_str());
                for prefix in ["findBy", "findOneBy", "countBy"] {
                    methods.push(format!("{prefix}{field}"));
                }
            }
        }
        methods
    }

    fn call_method(&self, name: &str, arguments: &[Value]) -> Option<Result<Value, Thrown>> {
        match &self.repository {
            Repository::Orm(repository, bridged) => {
                Some(call_orm(repository, bridged, name, arguments))
            }
            Repository::Other(repository) => call_finder(&**repository, name, arguments),
        }
    }
}

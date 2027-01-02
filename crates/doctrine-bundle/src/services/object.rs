//! [`ServiceObject`]: a Doctrine service as a PHP object of its class.
//!
//! The object holds the Rust object its constructor made, with the methods PHP
//! code (the container's method calls, factories and configurators)
//! calls on it.
//!
//! Upstream: none

#![expect(
    clippy::disallowed_types,
    reason = "a service is shared by the container and the services that get it (Arc), as PHP shares objects"
)]

use std::fmt;
use std::sync::Arc;

use php2rs_compatibility_tools::value::{PhpArray, PhpObject, Thrown, Value};

/// A method of a service object: its name and what it does.
pub type Method<T> = (&'static str, fn(&T, &[Value]) -> Result<Value, Thrown>);

/// `$object->$name(...$arguments)` with the shared object; `None` for a name
/// that it does not have.
type SharedCall<T> = fn(&Arc<T>, &str, &[Value]) -> Option<Result<Value, Thrown>>;

/// The methods whose results keep the Rust object.
pub struct SharedMethods<T: ?Sized> {
    /// The names of the methods.
    pub names: &'static [&'static str],
    /// `$object->$name(...$arguments)`; `None` for another name.
    pub call: SharedCall<T>,
}

/// A Doctrine service: the Rust object, as a PHP object of its class.
pub struct ServiceObject<T: ?Sized + Send + Sync + 'static> {
    class: String,
    interfaces: &'static [&'static str],
    inner: Arc<T>,
    methods: &'static [Method<T>],
    shared: Option<SharedMethods<T>>,
}

impl<T: ?Sized + Send + Sync + 'static> fmt::Debug for ServiceObject<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ServiceObject")
            .field("class", &self.class)
            .finish_non_exhaustive()
    }
}

impl<T: ?Sized + Send + Sync + 'static> ServiceObject<T> {
    /// The service of class `class` (which implements `interfaces`) over
    /// `inner`, as a value.
    pub fn value(
        class: impl Into<String>,
        interfaces: &'static [&'static str],
        inner: Arc<T>,
    ) -> Value {
        Self::with_methods(class, interfaces, inner, &[])
    }

    /// The service, which PHP code can also call `methods` of.
    pub fn with_methods(
        class: impl Into<String>,
        interfaces: &'static [&'static str],
        inner: Arc<T>,
        methods: &'static [Method<T>],
    ) -> Value {
        Value::new_object(Self {
            class: class.into(),
            interfaces,
            inner,
            methods,
            shared: None,
        })
    }

    /// The service with `methods`, and with methods whose results keep the
    /// service.
    pub fn with_shared_methods(
        class: impl Into<String>,
        interfaces: &'static [&'static str],
        inner: Arc<T>,
        methods: &'static [Method<T>],
        shared: SharedMethods<T>,
    ) -> Value {
        Value::new_object(Self {
            class: class.into(),
            interfaces,
            inner,
            methods,
            shared: Some(shared),
        })
    }

    /// The Rust object a value of this kind holds.
    #[must_use]
    pub fn of(value: &Value) -> Option<Arc<T>> {
        let object = value.as_object()?.downcast_ref::<Self>()?;
        Some(Arc::clone(&object.inner))
    }
}

impl<T: ?Sized + Send + Sync + 'static> PhpObject for ServiceObject<T> {
    fn class(&self) -> &str {
        &self.class
    }

    fn properties(&self) -> PhpArray {
        PhpArray::new()
    }

    /// `instanceof`: its class, or one of its parents and interfaces.
    fn instance_of(&self, class: &str) -> bool {
        let class = class.trim_start_matches('\\');
        self.class.eq_ignore_ascii_case(class)
            || self
                .interfaces
                .iter()
                .any(|i| i.eq_ignore_ascii_case(class))
    }

    fn methods(&self) -> Vec<String> {
        self.methods
            .iter()
            .map(|(name, _)| *name)
            .chain(
                self.shared
                    .iter()
                    .flat_map(|shared| shared.names.iter().copied()),
            )
            .map(str::to_owned)
            .collect()
    }

    fn call_method(&self, name: &str, arguments: &[Value]) -> Option<Result<Value, Thrown>> {
        let mut methods = self.methods.iter();
        match methods.find(|(method, _)| method.eq_ignore_ascii_case(name)) {
            Some((_, method)) => Some(method(&self.inner, arguments)),
            None => (self.shared.as_ref()?.call)(&self.inner, name, arguments),
        }
    }
}

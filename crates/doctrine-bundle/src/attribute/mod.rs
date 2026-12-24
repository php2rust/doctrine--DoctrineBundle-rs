//! Port of the attributes of `Doctrine\Bundle\DoctrineBundle\Attribute`.
//!
//! PHP instantiates an attribute from its arguments
//! (`\ReflectionAttribute::newInstance()`); here `from_attribute()` of
//! each attribute reads them from the class metadata (positional ones
//! under integer keys, named ones under their names), with PHP's argument
//! checks in coercive mode.
//!
//! Upstream: none

mod as_dbal_type;
mod as_doctrine_listener;
mod as_entity_listener;
mod as_middleware;

pub use as_dbal_type::AsDbalType;
pub use as_doctrine_listener::AsDoctrineListener;
pub use as_entity_listener::AsEntityListener;
pub use as_middleware::AsMiddleware;
use php2rs_compatibility_tools::value::{Key, PhpArray, Value};
use symfony_dependency_injection::class_metadata::AttributeMetadata;
use symfony_dependency_injection::{Error, ErrorKind, Result};

/// PHP's error of `class` with `message`.
fn error(class: &str, message: String) -> Error {
    Error::new(ErrorKind::Other(class.to_owned()), message)
}

/// The arguments of an attribute, bound to the parameters of its
/// constructor.
struct Arguments<'a, const N: usize> {
    class: &'static str,
    parameters: [&'static str; N],
    values: [Option<&'a Value>; N],
}

impl<'a, const N: usize> Arguments<'a, N> {
    /// Binds the arguments of `attribute` as PHP binds those of
    /// `new $class(...$arguments)`.
    fn bind(
        class: &'static str,
        parameters: [&'static str; N],
        attribute: &'a AttributeMetadata,
    ) -> Result<Self> {
        let mut values = [None; N];
        let mut named = false;
        for (key, value) in attribute.arguments.iter() {
            let position = match key {
                Key::Int(_) if named => {
                    return Err(error(
                        "Error",
                        "Cannot use positional argument after named argument".to_owned(),
                    ));
                }
                // PHP lets a userland constructor get more arguments than
                // it has parameters.
                Key::Int(i) => match usize::try_from(*i).ok().filter(|i| *i < N) {
                    Some(i) => i,
                    None => continue,
                },
                Key::Str(name) => {
                    named = true;
                    let name = name.to_string_lossy();
                    let Some(i) = parameters.iter().position(|p| *p == name) else {
                        return Err(error("Error", format!("Unknown named parameter ${name}")));
                    };
                    if values[i].is_some() {
                        return Err(error(
                            "Error",
                            format!("Named parameter ${name} overwrites previous argument"),
                        ));
                    }
                    i
                }
            };
            values[position] = Some(value);
        }
        Ok(Self {
            class,
            parameters,
            values,
        })
    }

    fn type_error(&self, index: usize, expected: &str, given: &Value) -> Error {
        error(
            "TypeError",
            format!(
                "{}::__construct(): Argument #{} (${}) must be of type {expected}, {} given",
                self.class,
                index + 1,
                self.parameters[index],
                given.debug_type()
            ),
        )
    }

    /// A required `string` parameter.
    fn string(&self, index: usize) -> Result<String> {
        match self.values[index] {
            None if self.values.iter().all(Option::is_none) => Err(error(
                "ArgumentCountError",
                format!(
                    "Too few arguments to function {}::__construct(), 0 passed and at least 1 expected",
                    self.class
                ),
            )),
            None => Err(error(
                "ArgumentCountError",
                format!(
                    "{}::__construct(): Argument #{} (${}) not passed",
                    self.class,
                    index + 1,
                    self.parameters[index]
                ),
            )),
            Some(value) => {
                scalar_string(value).ok_or_else(|| self.type_error(index, "string", value))
            }
        }
    }

    /// A `?string` parameter.
    fn nullable_string(&self, index: usize) -> Result<Option<String>> {
        match self.values[index] {
            None | Some(Value::Null) => Ok(None),
            Some(value) => scalar_string(value)
                .map(Some)
                .ok_or_else(|| self.type_error(index, "?string", value)),
        }
    }

    /// A `string|array|null` parameter.
    fn string_or_array(&self, index: usize) -> Result<Value> {
        match self.values[index] {
            None | Some(Value::Null) => Ok(Value::Null),
            Some(array @ Value::Array(_)) => Ok(array.clone()),
            Some(value) => scalar_string(value)
                .map(Value::from)
                .ok_or_else(|| self.type_error(index, "array|string|null", value)),
        }
    }

    /// An `array` parameter with the default `[]`.
    fn array(&self, index: usize) -> Result<PhpArray> {
        match self.values[index] {
            None => Ok(PhpArray::new()),
            Some(Value::Array(array)) => Ok(array.clone()),
            Some(value) => Err(self.type_error(index, "array", value)),
        }
    }

    /// A `?bool` parameter.
    fn nullable_bool(&self, index: usize) -> Result<Option<bool>> {
        match self.values[index] {
            None | Some(Value::Null) => Ok(None),
            Some(value @ (Value::Bool(_) | Value::Int(_) | Value::Float(_) | Value::String(_))) => {
                Ok(Some(value.is_truthy()))
            }
            Some(value) => Err(self.type_error(index, "?bool", value)),
        }
    }

    /// A `?int` parameter: floats are truncated and integer strings
    /// read. PHP also reports a deprecation for a float with a fraction.
    fn nullable_int(&self, index: usize) -> Result<Option<i64>> {
        match self.values[index] {
            None | Some(Value::Null) => Ok(None),
            Some(Value::Int(i)) => Ok(Some(*i)),
            Some(Value::Bool(b)) => Ok(Some(i64::from(*b))),
            #[expect(
                clippy::cast_possible_truncation,
                reason = "PHP truncates the float, which is in range"
            )]
            Some(Value::Float(f)) if f.abs() < 9.2e18 => Ok(Some(*f as i64)),
            Some(value @ Value::String(s)) => s
                .to_string_lossy()
                .trim()
                .parse()
                .map(Some)
                .map_err(|_| self.type_error(index, "?int", value)),
            Some(value) => Err(self.type_error(index, "?int", value)),
        }
    }
}

/// A nullable property's value.
pub(crate) fn nullable<T>(property: Option<T>) -> Value
where
    Value: From<T>,
{
    property.map_or(Value::Null, Value::from)
}

/// A scalar as a `string` parameter takes it in coercive mode.
fn scalar_string(value: &Value) -> Option<String> {
    match value {
        Value::Bool(_) | Value::Int(_) | Value::Float(_) | Value::String(_) => value
            .to_php_string()
            .map(|s| s.to_string_lossy().into_owned()),
        _ => None,
    }
}

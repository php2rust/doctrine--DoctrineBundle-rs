//! `ProfilerController` as the controller resolver calls it
//! (`doctrine.profiler_controller::explainAction`): its action with its
//! parameters, for the argument resolver, run on the service object the
//! container made ([`ServiceObject`]).
//!
//! Upstream: none

#![expect(
    clippy::disallowed_types,
    reason = "what is thrown is shared (Arc), as PHP shares objects"
)]

use std::sync::Arc;

use php2rs_compatibility_tools::value::{Handle, Thrown, Value, ops};
use symfony_http_kernel::controller::{Controller, ControllerResult, Parameter};
use symfony_http_kernel::controller_resolver::{Class, ClassRegistry, DeclarationError, Method};
use symfony_http_kernel::exception::{PhpClass, PhpException, Throwable};

use super::ProfilerController;
use crate::services::ServiceObject;

const ACTION: &str = "explainAction";

/// The `TypeError` for argument `position` (from 0).
fn type_error(position: usize, name: &str, type_name: &str, given: &Value) -> Throwable {
    PhpException::new(
        PhpClass::TypeError,
        format!(
            "{}::{ACTION}(): Argument #{} (${name}) must be of type {type_name}, {} given",
            ProfilerController::CLASS,
            position + 1,
            given.debug_type()
        ),
    )
    .throwable()
}

fn string(arguments: &[Value], position: usize, name: &str) -> Result<String, Throwable> {
    let given = arguments.get(position).cloned().unwrap_or_default();
    match &given {
        Value::Null | Value::Array(_) => Err(type_error(position, name, "string", &given)),
        value => value
            .to_php_string_or_stringable()
            .map(|s| s.to_string_lossy().into_owned())
            .ok_or_else(|| type_error(position, name, "string", &given)),
    }
}

/// `int $query`: a route placeholder is a string of digits.
fn int(arguments: &[Value], position: usize, name: &str) -> Result<i64, Throwable> {
    let given = arguments.get(position).cloned().unwrap_or_default();
    match &given {
        Value::Int(int) => Ok(*int),
        Value::Bool(_) => Ok(ops::to_int(&given)),
        Value::String(s) => s
            .to_string_lossy()
            .trim()
            .parse()
            .map_err(|_| type_error(position, name, "int", &given)),
        _ => Err(type_error(position, name, "int", &given)),
    }
}

/// Declares the class of `ProfilerController` in `classes`.
///
/// # Errors
///
/// A class of the same name is declared already.
pub fn declare_classes(classes: &mut ClassRegistry) -> Result<(), DeclarationError> {
    let name = format!("{}::{ACTION}", ProfilerController::CLASS);
    let message = format!("Non-static method {name}() cannot be called statically");
    let unbound = Controller::new(move |_| {
        Err(PhpException::new(PhpClass::Error, message.clone()).throwable())
    })
    .with_name(&name)
    .with_parameters([
        Parameter::new("token").typed("string"),
        Parameter::new("connectionName").typed("string"),
        Parameter::new("query").typed("int"),
    ]);
    let method = Method::new(ACTION, unbound).with_this(|this, arguments| {
        let controller = ServiceObject::<ProfilerController>::of(this).ok_or_else(|| {
            let thrown: Throwable = Arc::new(Thrown::new(
                "Error",
                format!("Call to undefined method {}::{ACTION}()", this.debug_type()),
                0,
            ));
            thrown
        })?;
        let response = controller.explain_action(
            &string(arguments, 0, "token")?,
            &string(arguments, 1, "connectionName")?,
            int(arguments, 2, "query")?,
        )?;
        Ok(ControllerResult::Response(Handle::new(response)))
    });
    classes.declare_class(Class::new(ProfilerController::CLASS).with_method(method))
}

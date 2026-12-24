//! The recorders' dump of a container's values and definitions
//! (`oracle/recorders/lib/dump.php`, from symfony--symfony-rs's
//! framework-bundle tests), made the same way from the port's, and the
//! first place two dumps differ.
//!
//! Upstream: none

use php2rs_compatibility_tools::value::array::Key;
use php2rs_compatibility_tools::value::{PhpArray, Value};
use serde_json::{Value as Json, json};
use symfony_dependency_injection::argument::{
    AbstractArgument, BoundArgument, IteratorArgument, ServiceClosureArgument,
    ServiceLocatorArgument,
};
use symfony_dependency_injection::reference::{Parameter, Reference};
use symfony_dependency_injection::{ContainerBuilder, Definition, Deprecation};

pub fn key(k: &Key) -> Json {
    match k {
        Key::Int(i) => json!(i),
        Key::Str(s) => json!(s.to_string_lossy()),
    }
}

/// The recorder's `$value`.
pub fn value(v: &Value) -> Json {
    if let Some(reference) = Reference::from_value(v) {
        return json!(["ref", reference.id(), reference.invalid_behavior().as_int()]);
    }
    if let Some(definition) = Definition::from_value(v) {
        return json!(["def", dump_definition(&definition, None)]);
    }
    if let Some(parameter) = Parameter::from_value(v) {
        return json!(["param", parameter.to_string()]);
    }
    if let Some(bound) = BoundArgument::from_value(v) {
        // [$value, $identifier, $used, $type, $file]: the identifier left out.
        let values: Vec<Value> = bound.values().values().cloned().collect();
        let at = |i: usize| values.get(i).map_or(Json::Null, value);
        return json!(["bound", at(0), at(2), at(3), at(4)]);
    }
    if let Some(argument) = AbstractArgument::from_value(v) {
        return json!(["abstract", argument.text()]);
    }
    if let Some(closure) = ServiceClosureArgument::from_value(v) {
        return json!(["closure", array(&closure.values())]);
    }
    if let Some(iterator) = IteratorArgument::from_value(v) {
        return iterator_value(&iterator);
    }
    if let Some(locator) = ServiceLocatorArgument::from_value(v) {
        return locator.tagged_iterator_argument().map_or_else(
            || json!(["locator", array(&locator.values())]),
            |tagged| json!(["locator", iterator_value(&tagged)]),
        );
    }
    match v {
        Value::Null => Json::Null,
        Value::Bool(b) => json!(b),
        Value::Int(i) => json!(i),
        // json_encode() writes 1.0 as 1, as Rust's Display does.
        Value::Float(f) => serde_json::from_str(&f.to_string()).unwrap_or_else(|_| json!(f)),
        Value::String(s) => json!(s.to_string_lossy()),
        Value::Array(a) => array(a),
        Value::Object(o) => json!(["object", o.class()]),
        Value::Resource(_) => panic!("unexpected value: {v:?}"),
    }
}

pub fn iterator_value(iterator: &IteratorArgument) -> Json {
    if iterator.is_tagged() {
        json!([
            "tagged",
            iterator.tag(),
            iterator.index_attribute(),
            iterator.default_index_method(false),
            iterator.needs_indexes(),
            iterator.default_priority_method(false),
            iterator.exclude(),
            iterator.exclude_self(),
        ])
    } else {
        json!(["iterator", array(&iterator.values())])
    }
}

pub fn array(a: &PhpArray) -> Json {
    let pairs: Vec<Json> = a.iter().map(|(k, v)| json!([key(k), value(v)])).collect();
    json!(["array", pairs])
}

pub fn deprecation(d: Option<Deprecation>) -> Json {
    d.map_or(Json::Null, |d| json!([d.package, d.version, d.message]))
}

pub fn dump_definition(d: &Definition, id: Option<&str>) -> Json {
    let changes: PhpArray = d
        .changes()
        .iter()
        .map(|name| (Key::from(name.as_str()), Value::Bool(true)))
        .collect();
    json!({
        "class": d.class(),
        "parent": d.parent(),
        "public": d.is_public(),
        "shared": d.is_shared(),
        "synthetic": d.is_synthetic(),
        "abstract": d.is_abstract(),
        "lazy": d.is_lazy(),
        "autowired": d.is_autowired(),
        "autoconfigured": d.is_autoconfigured(),
        "deprecation": if d.is_deprecated() {
            deprecation(d.deprecation(id.unwrap_or("inline")))
        } else {
            Json::Null
        },
        "factory": value(&d.factory()),
        "configurator": value(&d.configurator()),
        "file": d.file(),
        "arguments": array(&d.arguments()),
        "calls": array(&d.method_calls()),
        "properties": array(&d.properties()),
        "tags": array(&d.tags()),
        "decorated": d.decorated_service().map(|s| {
            s.to_array().values().map(|v| match v {
                Value::Null => Json::Null,
                Value::Int(i) => json!(i),
                other => json!(other.to_php_string().map(|s| s.to_string_lossy().into_owned())),
            }).collect::<Vec<_>>()
        }),
        "errors": d.errors(),
        "changes": array(&changes),
        "bindings": array(&d.bindings()),
    })
}

/// The first place two JSON values differ.
pub fn difference(path: &str, php: &Json, rust: &Json) -> Option<String> {
    match (php, rust) {
        (Json::Object(a), Json::Object(b)) => {
            for (k, v) in a {
                let other = b.get(k).unwrap_or(&Json::Null);
                if let Some(d) = difference(&format!("{path}.{k}"), v, other) {
                    return Some(d);
                }
            }
            b.keys()
                .find(|k| !a.contains_key(*k))
                .map(|k| format!("{path}.{k}: only in rust"))
        }
        (Json::Array(a), Json::Array(b)) => {
            for (i, (x, y)) in a.iter().zip(b).enumerate() {
                let label = x
                    .get("id")
                    .and_then(Json::as_str)
                    .map_or_else(|| i.to_string(), str::to_owned);
                if let Some(d) = difference(&format!("{path}[{label}]"), x, y) {
                    return Some(d);
                }
            }
            (a.len() != b.len())
                .then(|| format!("{path}: {} items in php, {} in rust", a.len(), b.len()))
        }
        _ => (php != rust).then(|| {
            format!(
                "{path}:\n  php:  {}\n  rust: {}",
                shortened(php),
                shortened(rust)
            )
        }),
    }
}

/// The definitions (but `service_container`), aliases (but the
/// container interfaces) and parameters of a container, as the
/// recorders dump them.
pub fn dump_container(c: &ContainerBuilder) -> Json {
    let definitions: Vec<Json> = c
        .get_definitions()
        .iter()
        .filter(|(id, _)| *id != "service_container")
        .map(|(id, d)| {
            let mut entry = json!({"id": id});
            if let (Json::Object(entry), Json::Object(fields)) =
                (&mut entry, dump_definition(d, Some(id)))
            {
                entry.extend(fields);
            }
            entry
        })
        .collect();
    let aliases: Vec<Json> = c
        .get_aliases()
        .iter()
        .filter(|(id, _)| {
            *id != "Psr\\Container\\ContainerInterface"
                && *id != "Symfony\\Component\\DependencyInjection\\ContainerInterface"
        })
        .map(|(id, a)| {
            json!([
                id,
                a.id(),
                a.is_public(),
                if a.is_deprecated() {
                    deprecation(a.deprecation(id))
                } else {
                    Json::Null
                }
            ])
        })
        .collect();
    let parameters: Vec<Json> = c
        .get_parameter_bag()
        .all()
        .iter()
        .map(|(k, v)| json!([key(k), value(v)]))
        .collect();
    json!({
        "definitions": definitions,
        "aliases": aliases,
        "parameters": parameters,
    })
}

/// A value's JSON, cut after 400 characters.
fn shortened(value: &Json) -> String {
    let text = value.to_string();
    match text.char_indices().nth(400) {
        Some((i, _)) => format!("{}...", &text[..i]),
        None => text,
    }
}

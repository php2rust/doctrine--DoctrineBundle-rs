//! The container's classes in persistence's class table.
//!
//! PHP has one class table: the class of an entity listener or of a
//! repository that the container knows is the class the ORM reflects.
//! Here the container reflects a [`ClassRegistry`] (the application's
//! recorded classes) and the ORM persistence's [`php_reflection`]. A
//! class the container names to the ORM is declared there from its
//! metadata, with its parents and interfaces, as PHP's autoloader loads
//! them.
//!
//! The bundle does this where the container's services name a class to
//! the ORM (`AttachEntityListenersListener::addEntityListener()`,
//! `ContainerRepositoryFactory`). [`declare_class`] is the same for an
//! application's other classes.
//!
//! Upstream: none

use php2rust_doctrine_persistence::php_reflection::{
    self, ClassInfo, MethodInfo, PropertyInfo, Visibility as InfoVisibility,
};
use symfony_dependency_injection::class_metadata::{
    ClassKind, ClassMetadata, ClassRegistry, MethodMetadata, PropertyMetadata, Visibility,
};

/// Declares the class `name` of `classes` in persistence's class table,
/// with its parents and interfaces. A class that is declared already stays
/// as it is (PHP cannot redeclare one).
///
/// Whether the class is declared afterwards: `false` when `classes` does
/// not know it, or when it is an enum, whose cases `classes` does not
/// record.
pub fn declare_class(classes: &ClassRegistry, name: &str) -> bool {
    let mut pending = vec![name.trim_start_matches('\\').to_owned()];
    while let Some(name) = pending.pop() {
        if php_reflection::class_info(&name).is_some() {
            continue;
        }
        let Some(class) = classes.class(&name) else {
            continue;
        };
        pending.extend(class.parent.iter().chain(&class.interfaces).cloned());
        if let Some(info) = class_info(&class) {
            php_reflection::register_class(info);
        }
    }
    php_reflection::class_info(name.trim_start_matches('\\')).is_some()
}

/// A class of the container as persistence declares it.
fn class_info(class: &ClassMetadata) -> Option<ClassInfo> {
    let mut info = match class.kind {
        ClassKind::Class => ClassInfo::class(&class.name),
        ClassKind::Interface => ClassInfo::interface(&class.name),
        ClassKind::Trait => ClassInfo::trait_(&class.name),
        ClassKind::Enum => return None,
    };
    if let Some(parent) = &class.parent {
        info = info.extends(parent);
    }
    for interface in &class.interfaces {
        info = info.implements(interface);
    }
    if let Some(file) = &class.file {
        info = info.file(file);
    }
    if class.is_abstract {
        info = info.abstract_class();
    }
    if class.is_final {
        info = info.final_class();
    }
    if class.is_internal {
        info = info.internal();
    }
    for method in &class.methods {
        info = info.method(method_info(method));
    }
    for property in &class.properties {
        info = info.property(property_info(property));
    }
    Some(info)
}

const fn visibility(visibility: Visibility) -> InfoVisibility {
    match visibility {
        Visibility::Public => InfoVisibility::Public,
        Visibility::Protected => InfoVisibility::Protected,
        Visibility::Private => InfoVisibility::Private,
    }
}

fn method_info(method: &MethodMetadata) -> MethodInfo {
    let required = method
        .parameters
        .iter()
        .filter(|parameter| !parameter.is_optional && !parameter.is_variadic)
        .count();
    let info = MethodInfo::new(&method.name)
        .required_parameters(required)
        .visibility(visibility(method.visibility));
    if method.is_static {
        info.static_method()
    } else {
        info
    }
}

fn property_info(property: &PropertyMetadata) -> PropertyInfo {
    let mut info = property
        .type_
        .as_ref()
        .map_or_else(
            || PropertyInfo::new(&property.name),
            |type_| {
                // `?Type`, or a union or `mixed` that allows null.
                let name = type_.strip_prefix('?');
                let allows_null = name.is_some()
                    || type_
                        .split('|')
                        .any(|t| t.eq_ignore_ascii_case("null") || t.eq_ignore_ascii_case("mixed"));
                PropertyInfo::typed(&property.name, name.unwrap_or(type_), allows_null)
            },
        )
        .visibility(visibility(property.visibility));
    if let Some(default) = &property.default {
        info = info.default_value(default.clone());
    }
    if property.is_static {
        info = info.static_property();
    }
    if property.is_readonly {
        info = info.readonly();
    }
    for attribute in &property.attributes {
        info = info.attribute(&attribute.class);
    }
    info
}

//! What the compiler pass tests share: the classes PHP declared when
//! `data/extension.json` was recorded (`scripts/record.sh extension`),
//! to which a test adds its fixture classes, and containers with
//! `DoctrineExtension` registered.
//!
//! Upstream: none

#![expect(
    clippy::disallowed_types,
    reason = "the container's class registry is shared as an Arc"
)]

use std::sync::{Arc, LazyLock};

use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use php2rs_doctrine_doctrinebundle::dependency_injection::DoctrineExtension;
use php2rs_doctrine_doctrinebundle::services;
use serde_json::Value as Json;
use symfony_config::composer::set_installed_versions;
use symfony_dependency_injection::class_metadata::{
    AttributeMetadata, ClassMetadata, ClassRegistry,
};
use symfony_dependency_injection::recorded_classes::registry;
use symfony_dependency_injection::{ContainerBuilder, Definition, service_locator};

static DATA: LazyLock<Json> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../data/extension.json")).expect("extension.json")
});

/// The recorded classes.
static CLASSES: LazyLock<ClassRegistry> = LazyLock::new(|| registry(&DATA["classes"], "vendor:/"));

/// The installed versions the configuration tree asks Composer about.
fn installed() {
    let versions = DATA["versions"].as_object().expect("versions");
    for (package, version) in versions {
        set_installed_versions([(package.as_str(), version.as_str())]);
    }
}

/// The recorded classes with `fixtures` declared too.
pub fn classes(fixtures: Vec<ClassMetadata>) -> Arc<ClassRegistry> {
    let mut classes = CLASSES.clone();
    for fixture in fixtures {
        classes.add_class(fixture);
    }
    Arc::new(classes)
}

/// `new ContainerBuilder(new ParameterBag($parameters))`, on the recorded
/// classes and `fixtures`.
pub fn container(parameters: &PhpArray, fixtures: Vec<ClassMetadata>) -> ContainerBuilder {
    installed();
    let mut container = ContainerBuilder::new();
    container.set_class_registry(classes(fixtures));
    for (name, value) in parameters.iter() {
        let name = name.to_value().to_php_string().unwrap();
        container
            .set_parameter(&name.to_string_lossy(), value.clone())
            .unwrap();
    }
    container
}

/// The recorded classes that `keep` keeps (each as recorded, in JSON),
/// with the constructors of the bundle's services and `fixtures`: another
/// install than the recorded one.
pub fn install(
    keep: impl Fn(&mut Json) -> bool,
    fixtures: Vec<ClassMetadata>,
) -> Arc<ClassRegistry> {
    let mut recorded = DATA["classes"].clone();
    recorded.as_array_mut().expect("classes").retain_mut(keep);
    let mut classes = registry(&recorded, "vendor:/");
    service_locator::register_classes(&mut classes);
    services::register_classes(&mut classes);
    for fixture in fixtures {
        classes.add_class(fixture);
    }
    Arc::new(classes)
}

/// `$container->registerExtension(new DoctrineExtension())`.
pub fn register_extension(container: &mut ContainerBuilder) {
    container.register_extension(Arc::new(DoctrineExtension::new()));
}

/// A class with an attribute of class `attribute` and these arguments.
pub fn with_attribute(class: ClassMetadata, attribute: &str, arguments: PhpArray) -> ClassMetadata {
    let mut class = class;
    class.attributes.push(AttributeMetadata {
        class: attribute.to_owned(),
        arguments,
    });
    class
}

/// `$definition->getMethodCalls()` as `(method, arguments)` pairs.
pub fn method_calls(definition: &Definition) -> Vec<(String, PhpArray)> {
    definition
        .method_calls()
        .values()
        .map(|call| {
            let call = call.as_array().unwrap();
            let mut values = call.values();
            let method = values.next().unwrap().to_php_string().unwrap();
            let arguments = values
                .next()
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            (method.to_string_lossy().into_owned(), arguments)
        })
        .collect()
}

/// `['kernel.debug' => false]`.
pub fn kernel_debug_false() -> PhpArray {
    php_array! { "kernel.debug" => false }
}

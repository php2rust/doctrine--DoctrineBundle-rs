//! Port of Doctrine\Bundle\DoctrineBundle\DependencyInjection\Compiler\DoctrineOrmMappingsPass.
//!
//! The bridge's `RegisterMappingsPass` for the ORM's metadata drivers,
//! with which a bundle registers its mappings.
//!
//! `createXmlMappingDriver()` takes `$enableXsdValidation` as a bool: the
//! deprecated `$aliasMap` array form (which had no effect) is not ported,
//! as the bridge does not port the alias map.
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project; distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle src/DependencyInjection/Compiler/DoctrineOrmMappingsPass.php

use php_value::{PhpArray, Value};
use php2rust_doctrine_orm::mapping::driver::xml_driver::DEFAULT_FILE_EXTENSION;
use symfony_dependency_injection::compiler::CompilerPassInterface;
use symfony_dependency_injection::{ContainerBuilder, Definition, Result};
use symfony_doctrine_bridge::dependency_injection::compiler_pass::RegisterMappingsPass;

/// `Doctrine\ORM\Mapping\Driver\AttributeDriver`.
const ATTRIBUTE_DRIVER: &str = "Doctrine\\ORM\\Mapping\\Driver\\AttributeDriver";
/// `Doctrine\ORM\Mapping\Driver\XmlDriver`.
const XML_DRIVER: &str = "Doctrine\\ORM\\Mapping\\Driver\\XmlDriver";
/// `Doctrine\Persistence\Mapping\Driver\PHPDriver`.
const PHP_DRIVER: &str = "Doctrine\\Persistence\\Mapping\\Driver\\PHPDriver";
/// `Doctrine\Persistence\Mapping\Driver\StaticPHPDriver`.
const STATIC_PHP_DRIVER: &str = "Doctrine\\Persistence\\Mapping\\Driver\\StaticPHPDriver";
/// `Doctrine\Persistence\Mapping\Driver\SymfonyFileLocator`.
const SYMFONY_FILE_LOCATOR: &str = "Doctrine\\Persistence\\Mapping\\Driver\\SymfonyFileLocator";

/// `final class DoctrineOrmMappingsPass extends RegisterMappingsPass`.
#[derive(Debug, Clone)]
pub struct DoctrineOrmMappingsPass(RegisterMappingsPass);

/// An entry of `$namespaces`, an array of directory path => namespace.
///
/// Both are strings, and PHP runs with them the wrong way round: then no
/// mapping loads. So the fields have names, and a pair of strings does not
/// convert to it:
///
/// ```compile_fail
/// use doctrine_bundle::dependency_injection::compiler::MappedNamespace;
///
/// let namespace: MappedNamespace = ("/path".to_owned(), "App".to_owned()).into();
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MappedNamespace {
    /// The directory with the mapping files (the array's key: of two
    /// entries with the same one, the last counts).
    pub directory: String,
    /// The namespace of the classes they map.
    pub namespace: String,
}

/// `$namespaces` and `$directories` of the factories whose drivers read
/// the classes themselves.
///
/// They are two lists of strings, which do not pair up. The fields have
/// names so that they cannot be given the wrong way round.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MappedClasses {
    /// The namespaces of the mapped classes.
    pub namespaces: Vec<String>,
    /// The directories with the mapped classes.
    pub directories: Vec<String>,
}

/// `$namespaces` (directory path => namespace) as an array, and the
/// namespaces the pass registers the driver for: the array's values.
fn namespace_map(namespaces: &[MappedNamespace]) -> (PhpArray, Vec<String>) {
    let map: PhpArray = namespaces
        .iter()
        .map(|mapped| {
            (
                mapped.directory.as_str(),
                Value::from(mapped.namespace.as_str()),
            )
        })
        .collect();
    let values = map
        .values()
        .filter_map(Value::to_php_string)
        .map(|namespace| namespace.to_string_lossy().into_owned())
        .collect();
    (map, values)
}

/// A list of strings as an array.
fn list(values: &[String]) -> PhpArray {
    PhpArray::list(values.iter().map(|v| Value::from(v.as_str())))
}

impl DoctrineOrmMappingsPass {
    /// The class name.
    pub const CLASS: &'static str =
        "Doctrine\\Bundle\\DoctrineBundle\\DependencyInjection\\Compiler\\DoctrineOrmMappingsPass";

    /// `new DoctrineOrmMappingsPass($driver, $namespaces,
    /// $managerParameters, $enabledParameter)`: `driver` a `Definition`
    /// or `Reference` value, `enabled_parameter` `None` for `false`.
    pub fn new(
        driver: Value,
        namespaces: Vec<String>,
        manager_parameters: Vec<String>,
        enabled_parameter: Option<&str>,
    ) -> Self {
        let mut manager_parameters = manager_parameters;
        manager_parameters.push("doctrine.default_entity_manager".to_owned());

        Self(RegisterMappingsPass::new(
            Self::CLASS,
            driver,
            namespaces,
            manager_parameters,
            "doctrine.orm.%s_metadata_driver",
            enabled_parameter,
        ))
    }

    /// `createXmlMappingDriver($namespaces, $managerParameters,
    /// $enabledParameter, $enableXsdValidation)`: `namespaces` maps
    /// mapping directories to namespaces, as upstream's docblock says
    /// (its test has them the other way round, with which no mapping
    /// loads).
    pub fn create_xml_mapping_driver(
        namespaces: &[MappedNamespace],
        manager_parameters: Vec<String>,
        enabled_parameter: Option<&str>,
        enable_xsd_validation: bool,
    ) -> Self {
        let (map, namespaces) = namespace_map(namespaces);
        let locator = Definition::new(
            Some(SYMFONY_FILE_LOCATOR),
            PhpArray::list([Value::from(map), Value::from(".orm.xml")]),
        );
        let driver = Definition::new(
            Some(XML_DRIVER),
            PhpArray::list([
                Value::from(locator),
                Value::from(DEFAULT_FILE_EXTENSION),
                Value::from(enable_xsd_validation),
            ]),
        );

        Self::new(
            Value::from(driver),
            namespaces,
            manager_parameters,
            enabled_parameter,
        )
    }

    /// `createPhpMappingDriver($namespaces, $managerParameters,
    /// $enabledParameter)`: `namespaces` maps mapping directories to
    /// namespaces, as [`Self::create_xml_mapping_driver`]'s.
    pub fn create_php_mapping_driver(
        namespaces: &[MappedNamespace],
        manager_parameters: Vec<String>,
        enabled_parameter: Option<&str>,
    ) -> Self {
        let (map, namespaces) = namespace_map(namespaces);
        let locator = Definition::new(
            Some(SYMFONY_FILE_LOCATOR),
            PhpArray::list([Value::from(map), Value::from(".php")]),
        );
        let driver = Definition::new(Some(PHP_DRIVER), PhpArray::list([Value::from(locator)]));

        Self::new(
            Value::from(driver),
            namespaces,
            manager_parameters,
            enabled_parameter,
        )
    }

    /// `createAttributeMappingDriver($namespaces, $directories,
    /// $managerParameters, $enabledParameter)`.
    pub fn create_attribute_mapping_driver(
        classes: MappedClasses,
        manager_parameters: Vec<String>,
        enabled_parameter: Option<&str>,
    ) -> Self {
        let driver = Definition::new(
            Some(ATTRIBUTE_DRIVER),
            PhpArray::list([Value::from(list(&classes.directories))]),
        );

        Self::new(
            Value::from(driver),
            classes.namespaces,
            manager_parameters,
            enabled_parameter,
        )
    }

    /// `createStaticPhpMappingDriver($namespaces, $directories,
    /// $managerParameters, $enabledParameter)`.
    pub fn create_static_php_mapping_driver(
        classes: MappedClasses,
        manager_parameters: Vec<String>,
        enabled_parameter: Option<&str>,
    ) -> Self {
        let driver = Definition::new(
            Some(STATIC_PHP_DRIVER),
            PhpArray::list([Value::from(list(&classes.directories))]),
        );

        Self::new(
            Value::from(driver),
            classes.namespaces,
            manager_parameters,
            enabled_parameter,
        )
    }
}

impl CompilerPassInterface for DoctrineOrmMappingsPass {
    fn class(&self) -> &str {
        self.0.class()
    }

    fn process(&mut self, container: &mut ContainerBuilder) -> Result<()> {
        self.0.process(container)
    }
}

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

/// `$namespaces` (namespace => directory) as an array.
fn namespace_map(namespaces: &[(String, String)]) -> PhpArray {
    namespaces
        .iter()
        .map(|(namespace, directory)| (namespace.as_str(), Value::from(directory.as_str())))
        .collect()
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
    /// namespaces to mapping directories.
    pub fn create_xml_mapping_driver(
        namespaces: &[(String, String)],
        manager_parameters: Vec<String>,
        enabled_parameter: Option<&str>,
        enable_xsd_validation: bool,
    ) -> Self {
        let locator = Definition::new(
            Some(SYMFONY_FILE_LOCATOR),
            PhpArray::list([
                Value::from(namespace_map(namespaces)),
                Value::from(".orm.xml"),
            ]),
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
            namespaces.iter().map(|(n, _)| n.clone()).collect(),
            manager_parameters,
            enabled_parameter,
        )
    }

    /// `createPhpMappingDriver($namespaces, $managerParameters,
    /// $enabledParameter)`: `namespaces` maps namespaces to mapping
    /// directories.
    pub fn create_php_mapping_driver(
        namespaces: &[(String, String)],
        manager_parameters: Vec<String>,
        enabled_parameter: Option<&str>,
    ) -> Self {
        let locator = Definition::new(
            Some(SYMFONY_FILE_LOCATOR),
            PhpArray::list([Value::from(namespace_map(namespaces)), Value::from(".php")]),
        );
        let driver = Definition::new(Some(PHP_DRIVER), PhpArray::list([Value::from(locator)]));

        Self::new(
            Value::from(driver),
            namespaces.iter().map(|(n, _)| n.clone()).collect(),
            manager_parameters,
            enabled_parameter,
        )
    }

    /// `createAttributeMappingDriver($namespaces, $directories,
    /// $managerParameters, $enabledParameter)`.
    pub fn create_attribute_mapping_driver(
        namespaces: Vec<String>,
        directories: &[String],
        manager_parameters: Vec<String>,
        enabled_parameter: Option<&str>,
    ) -> Self {
        let driver = Definition::new(
            Some(ATTRIBUTE_DRIVER),
            PhpArray::list([Value::from(list(directories))]),
        );

        Self::new(
            Value::from(driver),
            namespaces,
            manager_parameters,
            enabled_parameter,
        )
    }

    /// `createStaticPhpMappingDriver($namespaces, $directories,
    /// $managerParameters, $enabledParameter)`.
    pub fn create_static_php_mapping_driver(
        namespaces: Vec<String>,
        directories: &[String],
        manager_parameters: Vec<String>,
        enabled_parameter: Option<&str>,
    ) -> Self {
        let driver = Definition::new(
            Some(STATIC_PHP_DRIVER),
            PhpArray::list([Value::from(list(directories))]),
        );

        Self::new(
            Value::from(driver),
            namespaces,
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

//! `TestCaseAllPublicCompilerPass`: makes the Doctrine services and
//! aliases public, so that the tests fetch them.
//!
//! Upstream: doctrine/doctrine-bundle tests/TestCaseAllPublicCompilerPass.php

use symfony_dependency_injection::compiler::CompilerPassInterface;
use symfony_dependency_injection::container_builder::ContainerBuilder;
use symfony_dependency_injection::exception::Result;

/// `class TestCaseAllPublicCompilerPass implements CompilerPassInterface`.
pub struct TestCaseAllPublicCompilerPass;

impl CompilerPassInterface for TestCaseAllPublicCompilerPass {
    fn class(&self) -> &'static str {
        "Doctrine\\Bundle\\DoctrineBundle\\Tests\\TestCaseAllPublicCompilerPass"
    }

    fn process(&mut self, container: &mut ContainerBuilder) -> Result<()> {
        for (id, definition) in container.get_definitions().iter() {
            if !id.to_string().contains("doctrine") {
                continue;
            }

            definition.set_public(true);
        }

        for (id, alias) in container.get_aliases().iter() {
            if !id.to_string().contains("doctrine") {
                continue;
            }

            alias.set_public(true);
        }
        Ok(())
    }
}

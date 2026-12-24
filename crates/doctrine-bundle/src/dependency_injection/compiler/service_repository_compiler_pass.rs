//! Port of Doctrine\Bundle\DoctrineBundle\DependencyInjection\Compiler\ServiceRepositoryCompilerPass:
//! the service locator of the repository services.
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project; distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle src/DependencyInjection/Compiler/ServiceRepositoryCompilerPass.php

use php2rs_compatibility_tools::value::{PhpArray, Value};
use symfony_dependency_injection::compiler::{CompilerPassInterface, ServiceLocatorTagPass};
use symfony_dependency_injection::{ContainerBuilder, Reference, Result};

/// `REPOSITORY_SERVICE_TAG`.
pub const REPOSITORY_SERVICE_TAG: &str = "doctrine.repository_service";

/// `final class ServiceRepositoryCompilerPass implements CompilerPassInterface`.
#[derive(Debug, Clone, Copy, Default)]
pub struct ServiceRepositoryCompilerPass;

impl ServiceRepositoryCompilerPass {
    /// The class name.
    pub const CLASS: &'static str = "Doctrine\\Bundle\\DoctrineBundle\\DependencyInjection\\Compiler\\ServiceRepositoryCompilerPass";
}

impl CompilerPassInterface for ServiceRepositoryCompilerPass {
    fn class(&self) -> &str {
        Self::CLASS
    }

    fn process(&mut self, container: &mut ContainerBuilder) -> Result<()> {
        // when ORM is not enabled
        if !container.has_definition("doctrine.orm.container_repository_factory") {
            return Ok(());
        }

        let locator_def = container.get_definition("doctrine.orm.container_repository_factory")?;

        let mut repo_references = PhpArray::new();
        for (id, _) in container
            .find_tagged_service_ids(REPOSITORY_SERVICE_TAG, false)?
            .iter()
        {
            repo_references.insert(id, Value::from(Reference::new(id)));
        }

        let reference = ServiceLocatorTagPass::register(container, &repo_references, None)?;
        locator_def.replace_argument(0, reference)?;
        Ok(())
    }
}

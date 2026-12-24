//! Port of Doctrine\Bundle\DoctrineBundle\DoctrineBundle: the bundle,
//! which registers the compiler passes and closes the managers and
//! connections on shutdown.
//!
//! `shutdown()` takes the path of Symfony before 8.2: symfony-rs's
//! `ServicesResetterInterface` is not a `ShutdownInterface`, so the bundle
//! clears the initialized entity managers and closes the initialized
//! connections itself.
//!
//! The security `entity` user provider (`EntityFactory`) is added with the
//! feature `security-bundle`. Without it, as without `SecurityBundle` in
//! PHP, the security configuration has no `entity` provider.
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project; distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle src/DoctrineBundle.php

#![expect(
    clippy::disallowed_types,
    reason = "a bundle's extension and passes are shared as an Arc, as http-kernel's Bundle and the container hold them"
)]

use std::sync::Arc;

use php2rs_compatibility_tools::value as php_value;
use php2rs_compatibility_tools::value::{Thrown, Value};
use symfony_dependency_injection::compiler::{CompilerPassInterface, Pass, PassType};
use symfony_dependency_injection::container_interface::{ContainerInterface, InvalidBehavior};
use symfony_dependency_injection::exception::{Error, ErrorKind};
use symfony_dependency_injection::extension::ExtensionInterface;
use symfony_dependency_injection::service_object::initialize_lazy_object;
use symfony_dependency_injection::{ContainerBuilder, Definition, Result};
use symfony_doctrine_bridge::dependency_injection::compiler_pass::{
    DoctrineValidationPass, RegisterDatePointTypePass, RegisterEventListenersAndSubscribersPass,
    RegisterUidTypePass,
};
#[cfg(feature = "security-bundle")]
use symfony_doctrine_bridge::dependency_injection::security::user_provider::EntityFactory;
use symfony_doctrine_bridge::entity_property_writer;
use symfony_doctrine_bridge::form::values::ObjectManagerObject;
use symfony_http_kernel::bundle::{Bundle, BundleSubclass};
#[cfg(feature = "security-bundle")]
use symfony_security_bundle::dependency_injection::SecurityExtension;

use crate::dependency_injection::DoctrineExtension;
use crate::dependency_injection::compiler::{
    CacheSchemaSubscriberPass, DbalSchemaFilterPass, DecoratedEntityManagersPass,
    EntityAutoDiscoveryPass, EntityListenerPass, EntityValueResolverExpressionLanguageProviderPass,
    IdGeneratorPass, MiddlewaresPass, RegisterDbalTypePass, RemoveLoggingMiddlewarePass,
    RemoveProfilerControllerPass, ServiceRepositoryCompilerPass,
};
use crate::services::dbal::ConnectionService;
use crate::services::object::ServiceObject;
use crate::{services, views};

/// `Symfony\Bridge\Doctrine\DependencyInjection\CompilerPass\RegisterDatePointTypePass::class`.
const REGISTER_DATE_POINT_TYPE_PASS: &str =
    "Symfony\\Bridge\\Doctrine\\DependencyInjection\\CompilerPass\\RegisterDatePointTypePass";

/// `class DoctrineBundle extends Bundle`.
#[derive(Debug, Default, Clone, Copy)]
pub struct DoctrineBundle;

impl DoctrineBundle {
    /// `DoctrineBundle::class`.
    pub const CLASS: &'static str = "Doctrine\\Bundle\\DoctrineBundle\\DoctrineBundle";

    /// `new DoctrineBundle()`; `getPath()` is the package's directory
    /// under `vendor://`. The bundle's `templates` directory exists there,
    /// as in PHP's install: `TwigBundle` adds it to the Twig loader as the
    /// `Doctrine` namespace ([`views`]).
    pub fn new() -> Bundle<Self> {
        views::install();
        Bundle::new(Self::CLASS, Self).with_path("vendor://doctrine/doctrine-bundle")
    }
}

/// The first anonymous pass of `build()`: no PDO session handler schema
/// listener without a session handler.
#[derive(Debug, Clone, Copy)]
struct RemovePdoSessionHandlerSchemaListenerPass;

impl CompilerPassInterface for RemovePdoSessionHandlerSchemaListenerPass {
    fn class(&self) -> &'static str {
        "Symfony\\Component\\DependencyInjection\\Compiler\\CompilerPassInterface@anonymous"
    }

    fn process(&mut self, container: &mut ContainerBuilder) -> Result<()> {
        if container.has("session.handler") {
            return Ok(());
        }

        container.remove_definition("doctrine.orm.listeners.pdo_session_handler_schema_listener");
        Ok(())
    }
}

/// The second anonymous pass of `build()`: the cache pool of the entity
/// value resolver's expression language. It runs before
/// `CachePoolPass`, so that the pool gets its own namespace.
#[derive(Debug, Clone, Copy)]
struct ExpressionLanguageCachePoolPass;

impl CompilerPassInterface for ExpressionLanguageCachePoolPass {
    fn class(&self) -> &'static str {
        "Symfony\\Component\\DependencyInjection\\Compiler\\CompilerPassInterface@anonymous"
    }

    fn process(&mut self, container: &mut ContainerBuilder) -> Result<()> {
        if !container.has("cache.system")
            || !container.has_definition("doctrine.orm.entity_value_resolver.expression_language")
        {
            return Ok(());
        }

        container
            .set_definition(
                "cache.doctrine.orm.entity_value_resolver.expression_language",
                Definition::child("cache.system"),
            )?
            .add_tag("cache.pool", php_value::PhpArray::new());
        Ok(())
    }
}

impl BundleSubclass for DoctrineBundle {
    fn file_name(&self) -> String {
        "vendor://doctrine/doctrine-bundle/src/DoctrineBundle.php".to_owned()
    }

    #[expect(clippy::too_many_lines, reason = "upstream's method, pass by pass")]
    fn build(_bundle: &Bundle<Self>, container: &mut ContainerBuilder) -> Result<()> {
        // parent::build($container) does nothing.

        // Rust only: the bundle's run-time classes get their Rust
        // constructors, as PHP's autoloader finds them once the bundle is
        // installed.
        let mut classes = (*container.class_registry()).clone();
        classes.adopt_implementations(&services::run_time_classes());
        services::schema_listeners::replace_connection_classes(&mut classes);
        container.set_class_registry(Arc::new(classes));
        // Rust only: the property accessor writes an entity's public
        // properties through the entity, which keeps them itself.
        entity_property_writer::register();

        let add = |container: &mut ContainerBuilder, pass: Pass, type_: PassType, priority: i64| {
            container
                .add_compiler_pass(pass, type_, priority)
                .map(|_| ())
        };

        add(
            container,
            Pass::new(RemovePdoSessionHandlerSchemaListenerPass),
            PassType::BeforeOptimization,
            0,
        )?;

        add(
            container,
            Pass::new(ExpressionLanguageCachePoolPass),
            PassType::BeforeOptimization,
            33,
        )?;

        add(
            container,
            Pass::new(RegisterEventListenersAndSubscribersPass::new(
                "doctrine.connections",
                "doctrine.dbal.%s_connection.event_manager",
                "doctrine",
            )),
            PassType::BeforeOptimization,
            0,
        )?;
        add(
            container,
            Pass::new(EntityAutoDiscoveryPass),
            PassType::BeforeRemoving,
            0,
        )?;

        #[cfg(feature = "security-bundle")]
        if container.has_extension("security") {
            let security = container.get_extension("security")?;
            if let Some(security) = SecurityExtension::of(&*security) {
                security.add_user_provider_factory(Arc::new(EntityFactory::new(
                    "entity",
                    "doctrine.orm.security.user.provider",
                )));
            }
        }

        add(
            container,
            Pass::new(DoctrineValidationPass::new("orm")),
            PassType::BeforeOptimization,
            0,
        )?;
        add(
            container,
            Pass::new(EntityListenerPass),
            PassType::BeforeOptimization,
            0,
        )?;
        add(
            container,
            Pass::new(EntityValueResolverExpressionLanguageProviderPass),
            PassType::BeforeOptimization,
            0,
        )?;
        add(
            container,
            Pass::new(ServiceRepositoryCompilerPass),
            PassType::BeforeOptimization,
            0,
        )?;
        add(
            container,
            Pass::new(IdGeneratorPass),
            PassType::BeforeOptimization,
            0,
        )?;
        add(
            container,
            Pass::new(DbalSchemaFilterPass),
            PassType::BeforeOptimization,
            0,
        )?;
        add(
            container,
            Pass::new(CacheSchemaSubscriberPass),
            PassType::BeforeRemoving,
            -10,
        )?;
        add(
            container,
            Pass::new(DecoratedEntityManagersPass),
            PassType::BeforeRemoving,
            0,
        )?;
        add(
            container,
            Pass::new(RemoveProfilerControllerPass),
            PassType::BeforeOptimization,
            0,
        )?;
        add(
            container,
            Pass::new(RemoveLoggingMiddlewarePass),
            PassType::Optimize,
            0,
        )?;
        add(
            container,
            Pass::new(MiddlewaresPass),
            PassType::BeforeOptimization,
            0,
        )?;
        add(
            container,
            Pass::new(RegisterUidTypePass::new()),
            PassType::BeforeOptimization,
            0,
        )?;

        if container
            .class_registry()
            .class(REGISTER_DATE_POINT_TYPE_PASS)
            .is_some()
        {
            add(
                container,
                Pass::new(RegisterDatePointTypePass::new()),
                PassType::BeforeOptimization,
                0,
            )?;
        }

        // Runs after the passes that add types to the connection factory, so that the types they
        // declare, such as date_point, are part of the type provider of each connection. The
        // negative priority also places it after the passes that other bundles add with the default
        // priority, because those passes can declare types too.
        add(
            container,
            Pass::new(RegisterDbalTypePass),
            PassType::BeforeOptimization,
            -10,
        )
    }

    fn create_container_extension(
        _bundle: &Bundle<Self>,
    ) -> Result<Option<Arc<dyn ExtensionInterface>>> {
        Ok(Some(Arc::new(DoctrineExtension::new())))
    }

    fn shutdown(bundle: &Bundle<Self>) -> Result<()> {
        // Container shutdown callbacks are available since Symfony 8.2.
        // symfony-rs's `ServicesResetterInterface` is 8.1's: it is not a
        // `ShutdownInterface`, so the bundle closes them itself.

        let Some(container) = bundle.container() else {
            return Ok(());
        };

        // Clear all entity managers to clear references to entities for GC
        if container.has_parameter("doctrine.entity_managers") {
            for id in service_ids(&container.get_parameter("doctrine.entity_managers")?) {
                if !container.initialized(&id) {
                    continue;
                }

                let entity_manager = initialized_service(container.as_ref(), &id)?;
                let Some(entity_manager) = ObjectManagerObject::entity_manager_of(&entity_manager)
                else {
                    return Err(assertion(
                        "assert($entityManager instanceof EntityManagerInterface)",
                    ));
                };
                entity_manager.clear().map_err(|e| thrown_error(&e))?;
            }
        }

        // Close all connections to avoid reaching too many connections in the process when booting again later (tests)
        if !container.has_parameter("doctrine.connections") {
            return Ok(());
        }

        for id in service_ids(&container.get_parameter("doctrine.connections")?) {
            if !container.initialized(&id) {
                continue;
            }

            let connection = initialized_service(container.as_ref(), &id)?;
            let Some(connection) = ServiceObject::<ConnectionService>::of(&connection) else {
                return Err(assertion("assert($connection instanceof Connection)"));
            };
            connection.close();
        }

        Ok(())
    }
}

/// The service ids of a `doctrine.entity_managers` or
/// `doctrine.connections` parameter (name => id).
fn service_ids(parameter: &Value) -> Vec<String> {
    let Value::Array(ids) = parameter else {
        return Vec::new();
    };
    ids.values()
        .filter_map(Value::to_php_string)
        .map(|id| id.to_string_lossy().into_owned())
        .collect()
}

/// `$this->container->get($id)`: a lazy service is the object it proxies.
fn initialized_service(container: &dyn ContainerInterface, id: &str) -> Result<Value> {
    let service = container
        .get(id, InvalidBehavior::Exception)?
        .unwrap_or_default();
    initialize_lazy_object(&service)
}

/// A thrown PHP error as the container's error.
fn thrown_error(e: &Thrown) -> Error {
    Error::new(
        ErrorKind::Other(e.class.clone()),
        e.message.to_string_lossy().into_owned(),
    )
}

/// A failed `assert()`.
fn assertion(message: &str) -> Error {
    thrown_error(&Thrown::new("AssertionError", message, 1))
}

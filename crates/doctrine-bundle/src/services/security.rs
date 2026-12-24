//! Constructors of the bridge's security services (feature
//! `security-bundle`).
//!
//! They are the `entity` user provider (`EntityUserProvider`) and the
//! remember-me token provider that `SecurityBundle` defines for
//! `token_provider: { doctrine: true }` (`DoctrineTokenProvider`), as the
//! service objects `SecurityBundle` takes.
//!
//! Upstream: none

#![expect(
    clippy::disallowed_types,
    reason = "services are shared by the container and the services that get them (Arc), as PHP shares objects"
)]

use std::sync::Arc;

use symfony_dependency_injection::class_metadata::ClassRegistry;
use symfony_doctrine_bridge::security::remember_me::DoctrineTokenProvider;
use symfony_doctrine_bridge::security::user::entity_user_provider::{
    ENTITY_USER_PROVIDER, EntityUserProvider,
};
use symfony_security_bundle::services::ServiceObject as SecurityObject;
use symfony_security_core::authentication::remember_me::TokenProviderInterface;
use symfony_security_core::user::user_provider_interface::UserProviderInterface;

use super::registry::registry_of;
use super::{ServiceObject, add, argument, dbal, required, string};

/// `DoctrineTokenProvider::class`.
const DOCTRINE_TOKEN_PROVIDER: &str =
    "Symfony\\Bridge\\Doctrine\\Security\\RememberMe\\DoctrineTokenProvider";

/// Adds the constructors of the security services to `registry`.
pub fn register_classes(registry: &mut ClassRegistry) {
    add(registry, ENTITY_USER_PROVIDER, |arguments| {
        let class = ENTITY_USER_PROVIDER;
        let registry = required(
            arguments,
            class,
            0,
            "registry",
            "Doctrine\\Persistence\\ManagerRegistry",
            registry_of,
        )?;
        let optional = |position, name| {
            let value = argument(arguments, position, name);
            (!value.is_null()).then(|| string(&value))
        };
        let provider: Arc<dyn UserProviderInterface> = Arc::new(EntityUserProvider::new(
            registry,
            &string(&argument(arguments, 1, "classOrAlias")),
            optional(2, "property").as_deref(),
            optional(3, "managerName").as_deref(),
        ));
        Ok(SecurityObject::value(
            class,
            &[
                "Symfony\\Component\\Security\\Core\\User\\AttributesBasedUserProviderInterface",
                "Symfony\\Component\\Security\\Core\\User\\UserProviderInterface",
                "Symfony\\Component\\Security\\Core\\User\\PasswordUpgraderInterface",
            ],
            provider,
        ))
    });
    add(registry, DOCTRINE_TOKEN_PROVIDER, |arguments| {
        let class = DOCTRINE_TOKEN_PROVIDER;
        let connection = required(
            arguments,
            class,
            0,
            "conn",
            dbal::CONNECTION,
            ServiceObject::<dbal::ConnectionService>::of,
        )?;
        let provider: Arc<dyn TokenProviderInterface> =
            Arc::new(DoctrineTokenProvider::new(connection));
        Ok(SecurityObject::value(
            class,
            &[
                "Symfony\\Component\\Security\\Core\\Authentication\\RememberMe\\TokenProviderInterface",
                "Symfony\\Component\\Security\\Core\\Authentication\\RememberMe\\TokenVerifierInterface",
            ],
            provider,
        ))
    });
}

//! `MiddlewarePassTest`: the middlewares `MiddlewaresPass` gives each
//! connection's configuration, on a container that compiles the
//! extension's configuration.
//!
//! Upstream: doctrine/doctrine-bundle tests/DependencyInjection/Compiler/MiddlewarePassTest.php

use php2rs_compatibility_tools::value::{PhpArray, Value, php_array};
use php2rs_doctrine_doctrinebundle::dependency_injection::compiler::MiddlewaresPass;
use rstest::rstest;
use symfony_dependency_injection::class_metadata::ClassMetadata;
use symfony_dependency_injection::compiler::{Pass, PassType};
use symfony_dependency_injection::{ContainerBuilder, Definition, Reference};

use super::support::{
    container, kernel_debug_false, method_calls, register_extension, with_attribute,
};

const NAMESPACE: &str = "Doctrine\\Bundle\\DoctrineBundle\\Tests\\DependencyInjection\\Compiler\\";

/// `PHP7Middleware::class`.
const PHP7_MIDDLEWARE: &str =
    "Doctrine\\Bundle\\DoctrineBundle\\Tests\\DependencyInjection\\Compiler\\PHP7Middleware";
/// `ConnectionAwarePHP7Middleware::class`.
const CONNECTION_AWARE_PHP7_MIDDLEWARE: &str = "Doctrine\\Bundle\\DoctrineBundle\\Tests\\DependencyInjection\\Compiler\\ConnectionAwarePHP7Middleware";
/// `AutoconfiguredPHP7Middleware::class`.
const AUTOCONFIGURED_PHP7_MIDDLEWARE: &str = "Doctrine\\Bundle\\DoctrineBundle\\Tests\\DependencyInjection\\Compiler\\AutoconfiguredPHP7Middleware";
/// `AutoconfiguredMiddleware::class`.
const AUTOCONFIGURED_MIDDLEWARE: &str = "Doctrine\\Bundle\\DoctrineBundle\\Tests\\DependencyInjection\\Compiler\\AutoconfiguredMiddleware";
/// `AutoconfiguredMiddlewareWithConnection::class`.
const AUTOCONFIGURED_MIDDLEWARE_WITH_CONNECTION: &str = "Doctrine\\Bundle\\DoctrineBundle\\Tests\\DependencyInjection\\Compiler\\AutoconfiguredMiddlewareWithConnection";
/// `AutoconfiguredMiddlewareWithPriority::class`.
const AUTOCONFIGURED_MIDDLEWARE_WITH_PRIORITY: &str = "Doctrine\\Bundle\\DoctrineBundle\\Tests\\DependencyInjection\\Compiler\\AutoconfiguredMiddlewareWithPriority";

/// `IdleConnectionMiddleware::class`.
const IDLE_CONNECTION_MIDDLEWARE: &str =
    "Doctrine\\Bundle\\DoctrineBundle\\Middleware\\IdleConnectionMiddleware";
/// `Symfony\Bridge\Doctrine\Middleware\IdleConnection\Listener::class`.
const LISTENER: &str = "Symfony\\Bridge\\Doctrine\\Middleware\\IdleConnection\\Listener";
/// `AsMiddleware::class`.
const AS_MIDDLEWARE: &str = "Doctrine\\Bundle\\DoctrineBundle\\Attribute\\AsMiddleware";

/// The fixture classes the test file declares.
fn fixtures() -> Vec<ClassMetadata> {
    debug_assert!(PHP7_MIDDLEWARE.starts_with(NAMESPACE));
    vec![
        ClassMetadata::class(PHP7_MIDDLEWARE),
        ClassMetadata::class(CONNECTION_AWARE_PHP7_MIDDLEWARE).with_interfaces(&[
            "Doctrine\\Bundle\\DoctrineBundle\\Middleware\\ConnectionNameAwareInterface",
        ]),
        ClassMetadata::class(AUTOCONFIGURED_PHP7_MIDDLEWARE)
            .with_interfaces(&["Doctrine\\DBAL\\Driver\\Middleware"]),
        with_attribute(
            ClassMetadata::class(AUTOCONFIGURED_MIDDLEWARE),
            AS_MIDDLEWARE,
            php_array![],
        ),
        with_attribute(
            ClassMetadata::class(AUTOCONFIGURED_MIDDLEWARE_WITH_CONNECTION),
            AS_MIDDLEWARE,
            php_array! { "connections" => php_array!["conn2"] },
        ),
        with_attribute(
            ClassMetadata::class(AUTOCONFIGURED_MIDDLEWARE_WITH_PRIORITY),
            AS_MIDDLEWARE,
            php_array! { "priority" => 2 },
        ),
    ]
}

fn create_container(
    func: impl FnOnce(&mut ContainerBuilder),
    add_connections: bool,
) -> ContainerBuilder {
    let mut container = container(&kernel_debug_false(), fixtures());

    let logger_def = Definition::new(None, php_array![]);
    logger_def.set_class(Some("Psr\\Log\\NullLogger"));
    container.set_definition("logger", logger_def).unwrap();

    register_extension(&mut container);

    if add_connections {
        container
            .load_from_extension(
                "doctrine",
                Some(php_array! {
                    "dbal" => php_array! {
                        "connections" => php_array! {
                            "conn1" => php_array! { "url" => "mysql://user:pass@server1.tld:3306/db1" },
                            "conn2" => php_array! { "url" => "mysql://user:pass@server2.tld:3306/db2" },
                        },
                    },
                }),
            )
            .unwrap();
    }

    container
        .add_compiler_pass(Pass::new(MiddlewaresPass), PassType::BeforeOptimization, 0)
        .unwrap();

    func(&mut container);

    container.compile(false).unwrap();

    container
}

/// `->register($id, $class)->setAbstract(true)->addTag('doctrine.middleware', $attributes)`.
fn register_abstract(container: &mut ContainerBuilder, id: &str, class: &str, tags: &[PhpArray]) {
    let definition = container.register(id, Some(class)).unwrap();
    definition.set_abstract(true);
    for attributes in tags {
        definition.add_tag("doctrine.middleware", attributes.clone());
    }
}

/// `->register($id, $class)->setAutoconfigured(true)`.
fn register_autoconfigured(container: &mut ContainerBuilder, id: &str, class: &str) {
    container
        .register(id, Some(class))
        .unwrap()
        .set_autoconfigured(true);
}

/// `->setAlias("conf_$conn", "doctrine.dbal.{$conn}_connection.configuration")->setPublic(true)`:
/// avoids removal and inlining.
fn alias_configuration(container: &mut ContainerBuilder, alias: &str, conn: &str) {
    container
        .set_alias(
            alias,
            format!("doctrine.dbal.{conn}_connection.configuration"),
        )
        .unwrap()
        .set_public(true);
}

/// `class_exists(Listener::class)`.
fn listener_exists(container: &ContainerBuilder) -> bool {
    container.class_registry().class(LISTENER).is_some()
}

/// The expected middlewares, after `IdleConnectionMiddleware` when the
/// bridge's `Listener` exists.
fn expected(container: &ContainerBuilder, middlewares: &[&str]) -> Vec<String> {
    let idle = listener_exists(container).then_some(IDLE_CONNECTION_MIDDLEWARE);
    idle.into_iter()
        .chain(middlewares.iter().copied())
        .map(str::to_owned)
        .collect()
}

fn assert_middleware_injected(
    container: &ContainerBuilder,
    conn_name: &str,
    middleware_class: &str,
    connection_name_aware: bool,
) {
    let middleware_found = get_middlewares_for_conn(container, conn_name, Some(middleware_class));

    assert_eq!(
        middleware_found.len(),
        1,
        "Middleware {middleware_class} not injected in doctrine.dbal.{conn_name}_connection.configuration"
    );

    let calls_found: Vec<(String, PhpArray)> = method_calls(&middleware_found[0])
        .into_iter()
        .filter(|(method, _)| method == "setConnectionName")
        .collect();

    if connection_name_aware {
        assert_eq!(calls_found.len(), 1);
        assert_eq!(
            calls_found[0].1.values().next().cloned(),
            Some(Value::from(conn_name))
        );
    } else {
        assert_eq!(calls_found.len(), 0);
    }
}

fn assert_middleware_not_injected(
    container: &ContainerBuilder,
    conn_name: &str,
    middleware_class: &str,
) {
    let middleware_found = get_middlewares_for_conn(container, conn_name, Some(middleware_class));

    assert_eq!(
        middleware_found.len(),
        0,
        "Middleware {middleware_class} injected in doctrine.dbal.{conn_name}_connection.configuration"
    );
}

fn assert_middleware_ordering(
    container: &ContainerBuilder,
    conn_name: &str,
    expected_order: &[String],
) {
    let middleware_found = get_middlewares_for_conn(container, conn_name, None);
    let classes: Vec<String> = middleware_found
        .iter()
        .map(|def| def.class().unwrap_or_default())
        .collect();

    assert_eq!(
        classes,
        expected_order,
        "Middlewares ordered as {} in doctrine.dbal.{conn_name}_connection.configuration",
        classes.join(", ")
    );
}

fn get_middlewares_for_conn(
    container: &ContainerBuilder,
    conn_name: &str,
    middleware_class: Option<&str>,
) -> Vec<Definition> {
    let calls = method_calls(
        &container
            .get_definition(&format!("conf_{conn_name}"))
            .unwrap(),
    );
    let mut middlewares_found = Vec::new();
    for (method, arguments) in calls {
        let Some(Value::Array(middlewares)) = arguments.values().next() else {
            continue;
        };
        if method != "setMiddlewares" {
            continue;
        }

        for middleware_def in middlewares.values() {
            let middleware_def = Reference::from_value(middleware_def).map_or_else(
                || Definition::from_value(middleware_def).unwrap(),
                |reference| container.get_definition(reference.id()).unwrap(),
            );

            if let Some(class) = middleware_class
                && middleware_def.class().as_deref() != Some(class)
            {
                continue;
            }

            middlewares_found.push(middleware_def);
        }
    }
    middlewares_found
}

#[rstest]
#[case::not_connection_name_aware(PHP7_MIDDLEWARE, false)]
#[case::connection_name_aware(CONNECTION_AWARE_PHP7_MIDDLEWARE, true)]
fn testAddMiddlewareWithExplicitTag(
    #[case] middleware_class: &str,
    #[case] connection_name_aware: bool,
) {
    let container = create_container(
        |container| {
            register_abstract(container, "middleware", middleware_class, &[php_array![]]);
            alias_configuration(container, "conf_conn1", "conn1");
            alias_configuration(container, "conf_conn2", "conn2");
        },
        true,
    );

    assert_middleware_injected(&container, "conn1", middleware_class, connection_name_aware);
    assert_middleware_injected(&container, "conn2", middleware_class, connection_name_aware);
}

#[test]
fn testAddMiddlewareWithExplicitTagsOnSpecificConnections() {
    let container = create_container(
        |container| {
            register_abstract(
                container,
                "middleware",
                PHP7_MIDDLEWARE,
                &[php_array! { "connection" => "conn1" }],
            );
            alias_configuration(container, "conf_conn1", "conn1");
            alias_configuration(container, "conf_conn2", "conn2");
        },
        true,
    );

    assert_middleware_injected(&container, "conn1", PHP7_MIDDLEWARE, false);
    assert_middleware_not_injected(&container, "conn2", PHP7_MIDDLEWARE);
}

#[test]
fn testAddMiddlewareWithAutoconfigure() {
    let container = create_container(
        |container| {
            register_autoconfigured(container, "middleware", AUTOCONFIGURED_PHP7_MIDDLEWARE);
            alias_configuration(container, "conf_conn1", "conn1");
            alias_configuration(container, "conf_conn2", "conn2");
        },
        true,
    );

    assert_middleware_injected(&container, "conn1", AUTOCONFIGURED_PHP7_MIDDLEWARE, false);
    assert_middleware_injected(&container, "conn2", AUTOCONFIGURED_PHP7_MIDDLEWARE, false);
}

#[rstest]
#[case::without_specifying_connection(AUTOCONFIGURED_MIDDLEWARE, true)]
#[case::specifying_connection(AUTOCONFIGURED_MIDDLEWARE_WITH_CONNECTION, false)]
fn testAddMiddlewareWithAttributeForAutoconfiguration(
    #[case] class_name: &str,
    #[case] registered_on_conn1: bool,
) {
    let container = create_container(
        |container| {
            register_autoconfigured(container, "middleware", class_name);
            alias_configuration(container, "conf_conn1", "conn1");
            alias_configuration(container, "conf_conn2", "conn2");
        },
        true,
    );

    if registered_on_conn1 {
        assert_middleware_injected(&container, "conn1", class_name, false);
    } else {
        assert_middleware_not_injected(&container, "conn1", class_name);
    }

    assert_middleware_injected(&container, "conn2", class_name, false);
}

#[rstest]
#[case::not_connection_name_aware(PHP7_MIDDLEWARE)]
#[case::connection_name_aware(CONNECTION_AWARE_PHP7_MIDDLEWARE)]
fn testDontAddMiddlewareWhenDbalIsNotUsed(#[case] middleware_class: &str) {
    let mut container = create_container(
        |container| {
            register_abstract(container, "middleware", middleware_class, &[php_array![]]);
        },
        false,
    );

    let middleware_definitions = container
        .find_tagged_service_ids("doctrine.middleware", false)
        .unwrap();

    // no middleware was created as child definition
    assert_eq!(middleware_definitions.len(), 0);
}

#[test]
fn testAddMiddlewareOrderingWithDefaultPriority() {
    let container = create_container(
        |container| {
            register_abstract(container, "middleware1", PHP7_MIDDLEWARE, &[php_array![]]);
            register_abstract(
                container,
                "middleware2",
                CONNECTION_AWARE_PHP7_MIDDLEWARE,
                &[php_array![]],
            );
            alias_configuration(container, "conf_conn1", "conn1");
        },
        true,
    );

    assert_middleware_injected(&container, "conn1", PHP7_MIDDLEWARE, false);
    assert_middleware_injected(&container, "conn1", CONNECTION_AWARE_PHP7_MIDDLEWARE, true);
    let expected_middlewares = expected(
        &container,
        &[PHP7_MIDDLEWARE, CONNECTION_AWARE_PHP7_MIDDLEWARE],
    );
    assert_middleware_ordering(&container, "conn1", &expected_middlewares);
}

#[test]
fn testAddMiddlewareOrderingWithExplicitPriority() {
    let container = create_container(
        |container| {
            register_abstract(container, "middleware1", PHP7_MIDDLEWARE, &[php_array![]]);
            register_abstract(
                container,
                "middleware2",
                CONNECTION_AWARE_PHP7_MIDDLEWARE,
                &[php_array! { "priority" => 2 }],
            );
            alias_configuration(container, "conf_conn1", "conn1");
        },
        true,
    );

    assert_middleware_injected(&container, "conn1", PHP7_MIDDLEWARE, false);
    assert_middleware_injected(&container, "conn1", CONNECTION_AWARE_PHP7_MIDDLEWARE, true);
    let expected_middlewares = expected(
        &container,
        &[CONNECTION_AWARE_PHP7_MIDDLEWARE, PHP7_MIDDLEWARE],
    );
    assert_middleware_ordering(&container, "conn1", &expected_middlewares);
}

#[test]
fn testAddMiddlewareOrderingWithExplicitPriorityAndConnection() {
    let container = create_container(
        |container| {
            register_abstract(container, "middleware1", PHP7_MIDDLEWARE, &[php_array![]]);
            register_abstract(
                container,
                "middleware2",
                CONNECTION_AWARE_PHP7_MIDDLEWARE,
                &[php_array! { "connection" => "conn1", "priority" => 2 }],
            );
            alias_configuration(container, "conf_conn1", "conn1");
            alias_configuration(container, "conf_conn2", "conn2");
        },
        true,
    );

    assert_middleware_injected(&container, "conn1", PHP7_MIDDLEWARE, false);
    assert_middleware_injected(&container, "conn1", CONNECTION_AWARE_PHP7_MIDDLEWARE, true);
    assert_middleware_injected(&container, "conn2", PHP7_MIDDLEWARE, false);
    assert_middleware_not_injected(&container, "conn2", CONNECTION_AWARE_PHP7_MIDDLEWARE);
    let expected_middlewares = expected(
        &container,
        &[CONNECTION_AWARE_PHP7_MIDDLEWARE, PHP7_MIDDLEWARE],
    );
    assert_middleware_ordering(&container, "conn1", &expected_middlewares);
}

#[test]
fn testAddMiddlewareOrderingWithExplicitPriorityPerConnection() {
    let container = create_container(
        |container| {
            register_abstract(container, "middleware1", PHP7_MIDDLEWARE, &[php_array![]]);
            register_abstract(
                container,
                "middleware2",
                CONNECTION_AWARE_PHP7_MIDDLEWARE,
                &[
                    php_array! { "connection" => "conn1", "priority" => 2 },
                    php_array! { "connection" => "conn2", "priority" => -2 },
                ],
            );
            alias_configuration(container, "conf_conn1", "conn1");
            alias_configuration(container, "conf_conn2", "conn2");
        },
        true,
    );

    assert_middleware_injected(&container, "conn1", PHP7_MIDDLEWARE, false);
    assert_middleware_injected(&container, "conn1", CONNECTION_AWARE_PHP7_MIDDLEWARE, true);
    assert_middleware_injected(&container, "conn2", PHP7_MIDDLEWARE, false);
    assert_middleware_injected(&container, "conn2", CONNECTION_AWARE_PHP7_MIDDLEWARE, true);
    let expected_middlewares = expected(
        &container,
        &[CONNECTION_AWARE_PHP7_MIDDLEWARE, PHP7_MIDDLEWARE],
    );
    assert_middleware_ordering(&container, "conn1", &expected_middlewares);
    let expected_middlewares = expected(
        &container,
        &[PHP7_MIDDLEWARE, CONNECTION_AWARE_PHP7_MIDDLEWARE],
    );
    assert_middleware_ordering(&container, "conn2", &expected_middlewares);
}

#[test]
fn testAddMiddlewareOrderingWithInheritedPriorityPerConnection() {
    let container = create_container(
        |container| {
            register_abstract(container, "middleware1", PHP7_MIDDLEWARE, &[php_array![]]);
            register_abstract(
                container,
                "middleware2",
                CONNECTION_AWARE_PHP7_MIDDLEWARE,
                &[
                    php_array! { "priority" => 2 },
                    php_array! { "connection" => "conn1" },
                ],
            );
            register_abstract(
                container,
                "middleware3",
                "some_middleware_class",
                &[
                    php_array! { "priority" => 1 },
                    php_array! { "connection" => "conn1" },
                    php_array! { "connection" => "conn2", "priority" => -1 },
                ],
            );
            alias_configuration(container, "conf_conn1", "conn1");
            alias_configuration(container, "conf_conn2", "conn2");
        },
        true,
    );

    assert_middleware_injected(&container, "conn1", PHP7_MIDDLEWARE, false);
    assert_middleware_injected(&container, "conn1", CONNECTION_AWARE_PHP7_MIDDLEWARE, true);
    assert_middleware_injected(&container, "conn1", "some_middleware_class", false);
    assert_middleware_injected(&container, "conn2", PHP7_MIDDLEWARE, false);
    assert_middleware_not_injected(&container, "conn2", CONNECTION_AWARE_PHP7_MIDDLEWARE);
    assert_middleware_injected(&container, "conn2", "some_middleware_class", false);
    let expected_middlewares = expected(
        &container,
        &[
            CONNECTION_AWARE_PHP7_MIDDLEWARE,
            "some_middleware_class",
            PHP7_MIDDLEWARE,
        ],
    );
    assert_middleware_ordering(&container, "conn1", &expected_middlewares);
    let expected_middlewares = expected(&container, &[PHP7_MIDDLEWARE, "some_middleware_class"]);
    assert_middleware_ordering(&container, "conn2", &expected_middlewares);
}

#[test]
fn testInjectedMiddlewaresPreserveParentDefinition() {
    let container = create_container(
        |container| {
            container
                .register("middleware", Some(PHP7_MIDDLEWARE))
                .unwrap()
                .set_public(true)
                .set_autowired(true)
                .set_autoconfigured(true)
                .add_tag("doctrine.middleware", php_array![])
                .add_tag("custom.tag", php_array![]);
            alias_configuration(container, "conf_conn", "conn1");
        },
        true,
    );
    assert_middleware_injected(&container, "conn", PHP7_MIDDLEWARE, false);
    let definition = container.get_definition("middleware.conn1").unwrap();
    let middlewares = get_middlewares_for_conn(&container, "conn", Some(PHP7_MIDDLEWARE));
    assert_eq!(middlewares.len(), 1);
    assert!(definition.is_autowired());
    assert!(definition.is_autoconfigured());
    assert_eq!(
        definition.tags(),
        php_array! { "custom.tag" => php_array![php_array![]] }
    );
    assert!(middlewares[0].ptr_eq(&definition));
}

#[test]
fn testAddMiddlewareOrderingWithAttributeForAutoconfiguration() {
    let container = create_container(
        |container| {
            register_autoconfigured(container, "middleware1", AUTOCONFIGURED_MIDDLEWARE);
            register_autoconfigured(
                container,
                "middleware2",
                AUTOCONFIGURED_MIDDLEWARE_WITH_CONNECTION,
            );
            register_autoconfigured(
                container,
                "middleware3",
                AUTOCONFIGURED_MIDDLEWARE_WITH_PRIORITY,
            );
            alias_configuration(container, "conf_conn1", "conn1");
            alias_configuration(container, "conf_conn2", "conn2");
        },
        true,
    );

    assert_middleware_injected(&container, "conn1", AUTOCONFIGURED_MIDDLEWARE, false);
    assert_middleware_not_injected(
        &container,
        "conn1",
        AUTOCONFIGURED_MIDDLEWARE_WITH_CONNECTION,
    );
    assert_middleware_injected(
        &container,
        "conn1",
        AUTOCONFIGURED_MIDDLEWARE_WITH_PRIORITY,
        false,
    );
    assert_middleware_injected(&container, "conn2", AUTOCONFIGURED_MIDDLEWARE, false);
    assert_middleware_injected(
        &container,
        "conn2",
        AUTOCONFIGURED_MIDDLEWARE_WITH_CONNECTION,
        false,
    );
    assert_middleware_injected(
        &container,
        "conn2",
        AUTOCONFIGURED_MIDDLEWARE_WITH_PRIORITY,
        false,
    );
    let expected_middlewares = expected(
        &container,
        &[
            AUTOCONFIGURED_MIDDLEWARE_WITH_PRIORITY,
            AUTOCONFIGURED_MIDDLEWARE,
        ],
    );
    assert_middleware_ordering(&container, "conn1", &expected_middlewares);
    let expected_middlewares = expected(
        &container,
        &[
            AUTOCONFIGURED_MIDDLEWARE_WITH_PRIORITY,
            AUTOCONFIGURED_MIDDLEWARE,
            AUTOCONFIGURED_MIDDLEWARE_WITH_CONNECTION,
        ],
    );
    assert_middleware_ordering(&container, "conn2", &expected_middlewares);
}

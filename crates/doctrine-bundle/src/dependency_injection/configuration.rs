//! Port of Doctrine\Bundle\DoctrineBundle\DependencyInjection\Configuration:
//! the `doctrine` configuration tree.
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project; distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle src/DependencyInjection/Configuration.php

use php2rs_compatibility_tools::value::{Key, PhpArray, Value, php_array};
use php2rs_doctrine_orm::mapping::class_metadata;
use symfony_config::definition::builder::{ArrayNodeDefinition, TreeBuilder};
use symfony_config::{Class, ConfigurationInterface, Error};

/// `Configuration::class`.
pub const CLASS: &str = "Doctrine\\Bundle\\DoctrineBundle\\DependencyInjection\\Configuration";

/// `Doctrine\ORM\Mapping\ClassMetadataFactory::class`.
const CLASS_METADATA_FACTORY: &str = "Doctrine\\ORM\\Mapping\\ClassMetadataFactory";

/// `Doctrine\ORM\EntityRepository::class`.
const ENTITY_REPOSITORY: &str = "Doctrine\\ORM\\EntityRepository";

/// The DBAL drivers a `driver_schemes` entry cannot name.
const OFFICIAL_DRIVER_SCHEMES: [&str; 11] = [
    "pdo-mysql",
    "pdo-sqlite",
    "pdo-pgsql",
    "pdo-oci",
    "oci8",
    "ibm-db2",
    "pdo-sqlsrv",
    "mysqli",
    "pgsql",
    "sqlsrv",
    "sqlite3",
];

/// The `dbal` keys that are not moved into the default connection.
const DBAL_EXCLUDED_KEYS: [&str; 5] = [
    "default_connection",
    "driver_schemes",
    "driver_scheme",
    "types",
    "type",
];

/// The `orm` keys that are not moved into the default entity manager.
const ORM_EXCLUDED_KEYS: [&str; 5] = [
    "default_entity_manager",
    "enable_native_lazy_objects",
    "resolve_target_entities",
    "resolve_target_entity",
    "controller_resolver",
];

/// The options a `url` conflicts with.
const URL_CONFLICTING_OPTIONS: [&str; 8] = [
    "host",
    "port",
    "user",
    "password",
    "path",
    "dbname",
    "unix_socket",
    "memory",
];

/// The root node, `doctrine`.
type Root = ArrayNodeDefinition<TreeBuilder>;

/// `final class Configuration implements ConfigurationInterface`.
#[derive(Debug, Clone, Copy)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "upstream's $debug, and what it asks method_exists()"
)]
pub struct Configuration {
    debug: bool,
    schema_editor: bool,
}

impl Configuration {
    /// `new Configuration($debug)`.
    pub const fn new(debug: bool) -> Self {
        Self {
            debug,
            schema_editor: true,
        }
    }

    /// Whether `Doctrine\DBAL\Schema\Schema` has the method `edit()`
    /// (DBAL 4.5), which upstream asks PHP.
    #[must_use]
    pub const fn with_schema_editor(mut self, schema_editor: bool) -> Self {
        self.schema_editor = schema_editor;
        self
    }
}

impl ConfigurationInterface for Configuration {
    /// `getConfigTreeBuilder()`.
    fn get_config_tree_builder(&self) -> Result<TreeBuilder, Error> {
        let tree_builder = TreeBuilder::new("doctrine")?;
        let root_node = tree_builder.get_root_node();

        self.add_dbal_section(&root_node)?;
        self.add_orm_section(&root_node)?;

        Ok(tree_builder)
    }
}

/// `$v[$key]` of an array value.
fn get<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    v.as_array().and_then(|a| a.get(&Key::from(key)))
}

/// `isset($v[$key])`.
fn isset(v: &Value, key: &str) -> bool {
    get(v, key).is_some_and(|x| !x.is_null())
}

/// `(bool) array_diff_key($v, $excludedKeys)`.
fn has_other_keys(v: &PhpArray, excluded: &[&str]) -> bool {
    v.keys()
        .any(|key| !excluded.iter().any(|x| Key::from(*x) == *key))
}

/// The closure that moves every key but the excluded ones into
/// `$v[$plural] = [($v[$default] ?? 'default') => [...]]`.
fn move_into_default(v: Value, excluded: &[&str], plural: &str, default: &str) -> Value {
    let Value::Array(mut v) = v else {
        return v;
    };
    let mut moved = PhpArray::new();
    let keys: Vec<Key> = v.keys().cloned().collect();
    for key in keys {
        if excluded.iter().any(|x| Key::from(*x) == key) {
            continue;
        }
        if let Some(value) = v.remove(&key) {
            moved.insert(key, value);
        }
    }
    let name = v
        .get(&Key::from(default))
        .filter(|x| !x.is_null())
        .cloned()
        .unwrap_or_else(|| Value::from("default"));
    let mut named = PhpArray::new();
    named.insert(
        Key::from_value(&name).unwrap_or_else(|| Key::from("default")),
        Value::Array(moved),
    );
    v.insert(plural, Value::Array(named));
    Value::Array(v)
}

/// `$v[$to] = $v[$from]; unset($v[$from]);`.
fn rename_key(v: Value, from: &str, to: &str) -> Value {
    let Value::Array(mut v) = v else {
        return v;
    };
    let value = v.get(&Key::from(from)).cloned().unwrap_or(Value::Null);
    v.insert(to, value);
    v.remove(&Key::from(from));
    Value::Array(v)
}

impl Configuration {
    /// `addDbalSection($node)`: the `dbal` section.
    fn add_dbal_section(self, node: &Root) -> Result<(), Error> {
        let dbal = node.children().array_node("dbal", None)?;
        dbal.before_normalization()
            .if_true_with(|v| {
                let Some(v) = v.as_array() else {
                    return false;
                };
                if v.contains_key(&Key::from("connections"))
                    || v.contains_key(&Key::from("connection"))
                {
                    return false;
                }

                // Is there actually anything to use once excluded keys are considered?
                has_other_keys(v, &DBAL_EXCLUDED_KEYS)
            })
            .then(|v| {
                Ok(move_into_default(
                    v,
                    &DBAL_EXCLUDED_KEYS,
                    "connections",
                    "default_connection",
                ))
            })
            .end()?;
        dbal.children().scalar_node("default_connection")?.end();

        dbal.fix_xml_config("type", None);
        let types = dbal
            .children()
            .array_node("types", None)?
            .use_attribute_as_key("name", true)
            .array_prototype()?;
        types
            .before_normalization()
            .if_string()
            .then(|v| Ok(Value::from(php_array!["class" => v])))
            .end()?;
        types.children().scalar_node("class")?.is_required()?.end();

        dbal.fix_xml_config("driver_scheme", None);
        dbal.children()
            .array_node("driver_schemes", None)?
            .use_attribute_as_key("scheme", true)
            .normalize_keys(false)
            .scalar_prototype()?
            .end()
            .info("Defines a driver for given URL schemes. Schemes being driver names cannot be redefined. However, other default schemes can be overwritten.")
            .validate()
            .always()
            .then(|value| {
                let unsupported_schemes: Vec<String> = value
                    .as_array()
                    .map_or_else(Vec::new, |a| {
                        a.keys()
                            .map(|key| String::from_utf8_lossy(&key.bytes()).into_owned())
                            .filter(|scheme| OFFICIAL_DRIVER_SCHEMES.contains(&scheme.as_str()))
                            .collect()
                    });

                if !unsupported_schemes.is_empty() {
                    return Err(Error::new(
                        Class::InvalidArgument,
                        format!(
                            "Registering a scheme with the name of one of the official drivers is forbidden, as those are defined in DBAL itself. The following schemes are forbidden: {}",
                            unsupported_schemes.join(", ")
                        ),
                    ));
                }

                Ok(value)
            })
            .end()?;

        dbal.fix_xml_config("connection", None);
        dbal.append(&self.get_dbal_connections_node()?);
        Ok(())
    }

    /// `getDbalConnectionsNode()`: the `connections` node.
    fn get_dbal_connections_node(self) -> Result<Root, Error> {
        let tree_builder = TreeBuilder::new("connections")?;
        let node = tree_builder.get_root_node();

        // a single connection given directly under "dbal" is the one named by "default_connection"
        let connection_node = node
            .accept_elements_at_parent_level()
            .requires_at_least_one_element()
            .use_attribute_as_key("name", true)
            .array_prototype()?;

        configure_dbal_driver_node(&connection_node)?;

        connection_node
            .fix_xml_config("option", None)
            .fix_xml_config("mapping_type", None)
            .fix_xml_config("replica", None)
            .fix_xml_config("default_table_option", None);
        let children = connection_node.children();
        children
            .scalar_node("driver")?
            .default_value(Value::from("pdo_mysql"))?
            .end();
        children.boolean_node("auto_commit")?.end();
        children.scalar_node("schema_filter")?.end();
        children
            .boolean_node("logging")?
            .default_value(Value::Bool(self.debug))?
            .end();
        children
            .boolean_node("profiling")?
            .default_value(Value::Bool(self.debug))?
            .end();
        children
            .boolean_node("profiling_collect_backtrace")?
            .default_value(Value::Bool(false))?
            .info("Enables collecting backtraces when profiling is enabled")
            .end();
        children
            .boolean_node("profiling_collect_schema_errors")?
            .default_value(Value::Bool(true))?
            .info("Enables collecting schema errors when profiling is enabled")
            .end();
        children.scalar_node("server_version")?.end();
        children
            .integer_node("idle_connection_ttl")?
            .default_value(Value::from(600))?
            .end();
        children.scalar_node("driver_class")?.end();
        children.scalar_node("wrapper_class")?.end();
        children.boolean_node("keep_replica")?.end();
        children
            .array_node("options", None)?
            .use_attribute_as_key("key", true)
            .variable_prototype()?
            .end()
            .end();
        children
            .array_node("mapping_types", None)?
            .use_attribute_as_key("name", true)
            .scalar_prototype()?
            .end()
            .end();
        children
            .array_node("default_table_options", None)?
            .info("This option is used by the schema-tool and affects generated SQL. Possible keys include 'charset','collation', and 'engine'.")
            .use_attribute_as_key("name", true)
            .scalar_prototype()?
            .end()
            .end();
        children
            .scalar_node("schema_manager_factory")?
            .cannot_be_empty()?
            .default_value(Value::from("doctrine.dbal.default_schema_manager_factory"))?
            .end();
        children.scalar_node("result_cache")?.end();

        let replica_node = connection_node
            .children()
            .array_node("replicas", None)?
            .use_attribute_as_key("name", true)
            .array_prototype()?;
        configure_dbal_driver_node(&replica_node)?;

        Ok(node)
    }

    /// `addOrmSection($node)`: the `orm` section.
    fn add_orm_section(self, node: &Root) -> Result<(), Error> {
        let orm = node.children().array_node("orm", None)?;
        orm.before_normalization()
            .if_true_with(|v| {
                // doctrine/orm is a dependency of this port: the
                // EntityManager class always exists.
                let Some(v) = v.as_array() else {
                    return false;
                };
                if v.contains_key(&Key::from("entity_managers"))
                    || v.contains_key(&Key::from("entity_manager"))
                {
                    return false;
                }

                // Is there actually anything to use once excluded keys are considered?
                has_other_keys(v, &ORM_EXCLUDED_KEYS)
            })
            .then(|v| {
                Ok(move_into_default(
                    v,
                    &ORM_EXCLUDED_KEYS,
                    "entity_managers",
                    "default_entity_manager",
                ))
            })
            .end()?;

        let children = orm.children();
        children.scalar_node("default_entity_manager")?.end();
        children
            .boolean_node("enable_native_lazy_objects")?
            .default_true()?
            .validate()
            .if_true_with(|v| matches!(v, Value::Bool(false)))
            .then_invalid("The setting \"enable_native_lazy_objects\" can no longer be disabled and should not be set")
            .end()?
            .set_deprecated(
                "doctrine/doctrine-bundle",
                "3.1",
                "The \"%node%\" option is deprecated and will be removed in DoctrineBundle 4.0, as native lazy objects are now always enabled.",
            )
            .end();
        let controller_resolver = children
            .array_node("controller_resolver", None)?
            .can_be_disabled(None)?;
        let resolver_children = controller_resolver.children();
        resolver_children
            .boolean_node("auto_mapping")?
            .default_false()?
            .validate()
            .if_true_with(|v| !matches!(v, Value::Bool(false)))
            .then_invalid("The setting \"controller_resolver.auto_mapping\" can no longer be enabled and must be set to false")
            .end()?
            .set_deprecated(
                "doctrine/doctrine-bundle",
                "3.1",
                "The \"%path%.%node%\" option is deprecated and will be removed in DoctrineBundle 4.0, as it only accepts `false` since 3.0.",
            )
            .info("Set to true to enable using route placeholders as lookup criteria when the primary key doesn't match the argument name")
            .end();
        resolver_children
            .boolean_node("evict_cache")?
            .info("Set to true to fetch the entity from the database instead of using the cache, if any")
            .default_false()?
            .end();

        orm.fix_xml_config("entity_manager", None);
        orm.append(&self.get_orm_entity_managers_node()?);
        orm.fix_xml_config("resolve_target_entity", Some(b"resolve_target_entities"));
        orm.append(&get_orm_target_entity_resolver_node()?);
        Ok(())
    }

    /// `getOrmEntityManagersNode()`: the `entity_managers` node.
    #[expect(clippy::too_many_lines, reason = "upstream's method, node by node")]
    fn get_orm_entity_managers_node(self) -> Result<Root, Error> {
        let schema_editor = self.schema_editor;
        let tree_builder = TreeBuilder::new("entity_managers")?;
        let node = tree_builder.get_root_node();

        // a single entity manager given directly under "orm" is the one named by "default_entity_manager"
        let manager = node
            .accept_elements_at_parent_level()
            .requires_at_least_one_element()
            .use_attribute_as_key("name", true)
            .array_prototype()?;
        manager
            .add_defaults_if_not_set()
            .append(&get_orm_cache_driver_node("query_cache_driver")?)
            .append(&get_orm_cache_driver_node("metadata_cache_driver")?)
            .append(&get_orm_cache_driver_node("result_cache_driver")?)
            .append(&get_orm_entity_listeners_node()?)
            .fix_xml_config("schema_ignore_class", Some(b"schema_ignore_classes"));

        let children = manager.children();
        children.scalar_node("connection")?.end();
        children
            .scalar_node("class_metadata_factory_name")?
            .default_value(Value::from(CLASS_METADATA_FACTORY))?
            .end();
        children
            .scalar_node("default_repository_class")?
            .default_value(Value::from(ENTITY_REPOSITORY))?
            .end();
        children.scalar_node("auto_mapping")?.default_false()?.end();
        children
            .boolean_node("auto_discover_entities")?
            .default_null()?
            .info("Registers all entity classes discovered by the container scan, removing the need for explicit \"mappings\". When not set, enabled if neither \"mappings\" nor \"auto_mapping\" is configured and Symfony 8.2 and doctrine/orm 3.6 are available.")
            .end();
        children
            .scalar_node("naming_strategy")?
            .default_value(Value::from("doctrine.orm.naming_strategy.default"))?
            .end();
        children
            .scalar_node("quote_strategy")?
            .default_value(Value::from("doctrine.orm.quote_strategy.default"))?
            .end();
        children
            .scalar_node("typed_field_mapper")?
            .default_value(Value::from("doctrine.orm.typed_field_mapper.default"))?
            .end();
        children
            .scalar_node("entity_listener_resolver")?
            .default_null()?
            .end();
        children
            .scalar_node("fetch_mode_subselect_batch_size")?
            .end();
        children
            .boolean_node("use_schema_editor_api")?
            .default_null()?
            .info("Set to \"true\" or \"false\" to explicitly opt in or out of the schema editor API for schema generation. Requires doctrine/dbal 4.5 or higher and doctrine/orm 3.8 or higher.")
            .validate()
            .if_true_with(move |v| !v.is_null() && !schema_editor)
            .then_invalid("The setting \"use_schema_editor_api\" requires doctrine/dbal 4.5 or higher.")
            .end()?
            .end();
        children
            .scalar_node("repository_factory")?
            .default_value(Value::from("doctrine.orm.container_repository_factory"))?
            .end();
        children
            .array_node("schema_ignore_classes", None)?
            .scalar_prototype()?
            .end()
            .end();
        children
            .boolean_node("validate_xml_mapping")?
            .default_false()?
            .info("Set to \"true\" to opt-in to the new mapping driver mode that was added in Doctrine ORM 2.14 and will be mandatory in ORM 3.0. See https://github.com/doctrine/orm/pull/6728.")
            .end();

        let second_level_cache = manager.children().array_node("second_level_cache", None)?;
        let slc_children = second_level_cache.children();
        slc_children.append(&get_orm_cache_driver_node("region_cache_driver")?);
        slc_children
            .scalar_node("region_lock_lifetime")?
            .default_value(Value::from(60))?
            .end();
        slc_children
            .boolean_node("log_enabled")?
            .default_value(Value::Bool(self.debug))?
            .end();
        slc_children
            .scalar_node("region_lifetime")?
            .default_value(Value::from(3600))?
            .end();
        slc_children
            .boolean_node("enabled")?
            .default_value(Value::Bool(true))?
            .end();
        slc_children.scalar_node("factory")?.end();
        second_level_cache.fix_xml_config("region", None);
        let region = second_level_cache
            .children()
            .array_node("regions", None)?
            .use_attribute_as_key("name", true)
            .array_prototype()?;
        let region_children = region.children();
        region_children.append(&get_orm_cache_driver_node("cache_driver")?);
        region_children
            .scalar_node("lock_path")?
            .default_value(Value::from("%kernel.cache_dir%/doctrine/orm/slc/filelock"))?
            .end();
        region_children
            .scalar_node("lock_lifetime")?
            .default_value(Value::from(60))?
            .end();
        region_children
            .scalar_node("type")?
            .default_value(Value::from("default"))?
            .end();
        region_children
            .scalar_node("lifetime")?
            .default_null()?
            .end();
        region_children.scalar_node("service")?.end();
        region_children.scalar_node("name")?.end();
        second_level_cache.fix_xml_config("logger", None);
        let logger = second_level_cache
            .children()
            .array_node("loggers", None)?
            .use_attribute_as_key("name", true)
            .array_prototype()?;
        let logger_children = logger.children();
        logger_children.scalar_node("name")?.end();
        logger_children.scalar_node("service")?.end();

        manager.fix_xml_config("hydrator", None);
        manager
            .children()
            .array_node("hydrators", None)?
            .use_attribute_as_key("name", true)
            .scalar_prototype()?
            .end()
            .end();

        manager.fix_xml_config("mapping", None);
        let mapping = manager
            .children()
            .array_node("mappings", None)?
            .use_attribute_as_key("name", true)
            .array_prototype()?;
        mapping
            .before_normalization()
            .if_string()
            .then(|v| Ok(Value::from(php_array!["type" => v])))
            .end()?;
        mapping
            .treat_null_like(Value::Array(PhpArray::new()))
            .treat_false_like(Value::from(php_array!["mapping" => false]))
            .perform_no_deep_merging();
        let mapping_children = mapping.children();
        mapping_children
            .scalar_node("mapping")?
            .default_value(Value::Bool(true))?
            .end();
        mapping_children.scalar_node("type")?.end();
        mapping_children.scalar_node("dir")?.end();
        mapping_children
            .scalar_node("alias")?
            .set_deprecated(
                "doctrine/doctrine-bundle",
                "3.4",
                "The \"%path%.%node%\" option is deprecated and will be removed in DoctrineBundle 4.0, as Doctrine ORM no longer supports entity namespace aliases.",
            )
            .end();
        mapping_children.scalar_node("prefix")?.end();
        mapping_children.boolean_node("is_bundle")?.end();

        let dql = manager.children().array_node("dql", None)?;
        dql.fix_xml_config("string_function", None)
            .fix_xml_config("numeric_function", None)
            .fix_xml_config("datetime_function", None);
        for name in [
            "string_functions",
            "numeric_functions",
            "datetime_functions",
        ] {
            dql.children()
                .array_node(name, None)?
                .use_attribute_as_key("name", true)
                .scalar_prototype()?
                .end()
                .end();
        }

        manager.fix_xml_config("filter", None);
        let filter = manager
            .children()
            .array_node("filters", None)?
            .info("Register SQL Filters in the entity manager")
            .use_attribute_as_key("name", true)
            .array_prototype()?;
        filter
            .before_normalization()
            .if_string()
            .then(|v| Ok(Value::from(php_array!["class" => v])))
            .end()?;
        filter
            .before_normalization()
            // The content of the XML node is returned as the "value" key so we need to rename it
            .if_true_with(|v| v.as_array().is_some() && isset(v, "value"))
            .then(|v| Ok(rename_key(v, "value", "class")))
            .end()?;
        filter.fix_xml_config("parameter", None);
        let filter_children = filter.children();
        filter_children.scalar_node("class")?.is_required()?.end();
        filter_children
            .boolean_node("enabled")?
            .default_false()?
            .end();
        filter_children
            .array_node("parameters", None)?
            .use_attribute_as_key("name", true)
            .variable_prototype()?
            .end()
            .end();

        manager.fix_xml_config("identity_generation_preference", None);
        let preference = manager
            .children()
            .array_node("identity_generation_preferences", None)?
            .info("Configures the preferences for identity generation when using the AUTO strategy. Valid values are \"SEQUENCE\" or \"IDENTITY\".")
            .use_attribute_as_key("platform", true)
            .scalar_prototype()?;
        preference
            .before_normalization()
            .if_string()
            .then(|v| generator_type_constant(&v))
            .end()?;

        Ok(node)
    }
}

/// `constant(ClassMetadata::class . '::GENERATOR_TYPE_' . strtoupper($v))`.
fn generator_type_constant(v: &Value) -> Result<Value, Error> {
    let name = v
        .to_php_string()
        .map_or_else(String::new, |s| s.to_string_lossy().to_ascii_uppercase());
    let value = match name.as_str() {
        "AUTO" => class_metadata::GENERATOR_TYPE_AUTO,
        "SEQUENCE" => class_metadata::GENERATOR_TYPE_SEQUENCE,
        "IDENTITY" => class_metadata::GENERATOR_TYPE_IDENTITY,
        "NONE" => class_metadata::GENERATOR_TYPE_NONE,
        "CUSTOM" => class_metadata::GENERATOR_TYPE_CUSTOM,
        _ => {
            return Err(Error::new(
                Class::Error,
                format!(
                    "Undefined constant Doctrine\\ORM\\Mapping\\ClassMetadata::GENERATOR_TYPE_{name}"
                ),
            ));
        }
    };
    Ok(Value::from(value))
}

/// `configureDbalDriverNode($node)`: the keys DBAL drivers read, for
/// connections and replicas.
#[expect(clippy::too_many_lines, reason = "upstream's method, node by node")]
fn configure_dbal_driver_node<P: Clone>(node: &ArrayNodeDefinition<P>) -> Result<(), Error> {
    node.validate()
        .always_then(|values| {
            if !isset(&values, "url") {
                return Ok(values);
            }

            let mut url_conflicting_values: Vec<String> = values
                .as_array()
                .map_or_else(Vec::new, |a| {
                    a.keys()
                        .map(|key| String::from_utf8_lossy(&key.bytes()).into_owned())
                        .filter(|key| URL_CONFLICTING_OPTIONS.contains(&key.as_str()))
                        .collect()
                });

            if !url_conflicting_values.is_empty() {
                let tail = if url_conflicting_values.len() > 1 {
                    format!(
                        "or \"{}\" options",
                        url_conflicting_values.pop().unwrap_or_default()
                    )
                } else {
                    "option".to_owned()
                };

                return Err(Error::new(
                    Class::Runtime,
                    format!(
                        "Setting the \"doctrine.dbal.{}\" {tail} while the \"url\" one is defined is not allowed.",
                        url_conflicting_values.join("\", \""),
                    ),
                ));
            }

            Ok(values)
        })
        .end()?;

    let children = node.children();
    children
        .scalar_node("url")?
        .info("A URL with connection information; any parameter value parsed from this string will override explicitly set parameters")
        .end();
    children.scalar_node("dbname")?.end();
    children
        .scalar_node("host")?
        .info("Defaults to \"localhost\" at runtime.")
        .end();
    children
        .scalar_node("port")?
        .info("Defaults to null at runtime.")
        .end();
    children
        .scalar_node("user")?
        .info("Defaults to \"root\" at runtime.")
        .end();
    children
        .scalar_node("password")?
        .info("Defaults to null at runtime.")
        .end();
    children
        .scalar_node("dbname_suffix")?
        .info("Adds the given suffix to the configured database name, this option has no effects for the SQLite platform")
        .end();
    children.scalar_node("application_name")?.end();
    children.scalar_node("charset")?.end();
    children.scalar_node("path")?.end();
    children.boolean_node("memory")?.end();
    children
        .scalar_node("unix_socket")?
        .info("The unix socket to use for MySQL")
        .end();
    children
        .boolean_node("persistent")?
        .info("True to use as persistent connection for the ibm_db2 driver")
        .end();
    children
        .scalar_node("protocol")?
        .info("The protocol to use for the ibm_db2 driver (default to TCPIP if omitted)")
        .end();
    children
        .boolean_node("service")?
        .info("True to use SERVICE_NAME as connection parameter instead of SID for Oracle")
        .end();
    children
        .scalar_node("servicename")?
        .info("Overrules dbname parameter if given and used as SERVICE_NAME or SID connection parameter for Oracle depending on the service parameter.")
        .end();
    children
        .scalar_node("sessionMode")?
        .info("The session mode to use for the oci8 driver")
        .end();
    children
        .scalar_node("server")?
        .info("The name of a running database server to connect to for SQL Anywhere.")
        .end();
    children
        .scalar_node("default_dbname")?
        .info("Override the default database (postgres) to connect to for PostgreSQL connection.")
        .end();
    children
        .scalar_node("sslmode")?
        .info("Determines whether or with what priority a SSL TCP/IP connection will be negotiated with the server for PostgreSQL.")
        .end();
    children
        .scalar_node("sslrootcert")?
        .info("The name of a file containing SSL certificate authority (CA) certificate(s). If the file exists, the server's certificate will be verified to be signed by one of these authorities.")
        .end();
    children
        .scalar_node("sslcert")?
        .info("The path to the SSL client certificate file for PostgreSQL.")
        .end();
    children
        .scalar_node("sslkey")?
        .info("The path to the SSL client key file for PostgreSQL.")
        .end();
    children
        .scalar_node("sslcrl")?
        .info("The file name of the SSL certificate revocation list for PostgreSQL.")
        .end();
    children
        .boolean_node("pooled")?
        .info("True to use a pooled server with the oci8/pdo_oracle driver")
        .end();
    children
        .boolean_node("MultipleActiveResultSets")?
        .info("Configuring MultipleActiveResultSets for the pdo_sqlsrv driver")
        .end();
    children
        .scalar_node("instancename")?
        .info("Optional parameter, complete whether to add the INSTANCE_NAME parameter in the connection. It is generally used to connect to an Oracle RAC server to select the name of a particular instance.")
        .end();
    children
        .scalar_node("connectstring")?
        .info("Complete Easy Connect connection descriptor, see https://docs.oracle.com/database/121/NETAG/naming.htm.When using this option, you will still need to provide the user and password parameters, but the other parameters will no longer be used. Note that when using this parameter, the getHost and getPort methods from Doctrine\\DBAL\\Connection will no longer function as expected.")
        .end();

    node.before_normalization()
        .if_true_with(|v| !isset(v, "sessionMode") && isset(v, "session_mode"))
        .then(|v| Ok(rename_key(v, "session_mode", "sessionMode")))
        .end()?;
    node.before_normalization()
        .if_true_with(|v| {
            !isset(v, "MultipleActiveResultSets") && isset(v, "multiple_active_result_sets")
        })
        .then(|v| {
            Ok(rename_key(
                v,
                "multiple_active_result_sets",
                "MultipleActiveResultSets",
            ))
        })
        .end()?;
    Ok(())
}

/// `getOrmTargetEntityResolverNode()`: the `resolve_target_entities` node.
fn get_orm_target_entity_resolver_node() -> Result<Root, Error> {
    let tree_builder = TreeBuilder::new("resolve_target_entities")?;
    let node = tree_builder.get_root_node();

    node.use_attribute_as_key("interface", true)
        .scalar_prototype()?
        .cannot_be_empty()?
        .end();

    Ok(node)
}

/// The YAML form of `entity_listeners`, normalized:
/// `[entity => [listener => [event => method(s)]]]` to `entities`.
fn normalize_entity_listeners(mappings: &Value) -> Value {
    let mut entities = PhpArray::new();
    for (entity_class, mapping) in mappings.as_array().into_iter().flat_map(PhpArray::iter) {
        let mut listeners = PhpArray::new();
        for (listener_class, listener_event) in
            mapping.as_array().into_iter().flat_map(PhpArray::iter)
        {
            let mut events = PhpArray::new();
            for (event_type, event_mapping) in listener_event
                .as_array()
                .into_iter()
                .flat_map(PhpArray::iter)
            {
                let methods = match event_mapping {
                    Value::Null => vec![Value::Null],
                    Value::Array(methods) => methods.values().cloned().collect(),
                    _ => Vec::new(),
                };
                for method in methods {
                    let _ = events.push(Value::from(php_array![
                        "type" => event_type.to_value(),
                        "method" => method,
                    ]));
                }
            }
            let _ = listeners.push(Value::from(php_array![
                "class" => listener_class.to_value(),
                "event" => Value::Array(events),
            ]));
        }
        let _ = entities.push(Value::from(php_array![
            "class" => entity_class.to_value(),
            "listener" => Value::Array(listeners),
        ]));
    }

    Value::from(php_array!["entities" => Value::Array(entities)])
}

/// `getOrmEntityListenersNode()`: the `entity_listeners` node.
fn get_orm_entity_listeners_node() -> Result<Root, Error> {
    let tree_builder = TreeBuilder::new("entity_listeners")?;
    let node = tree_builder.get_root_node();

    node.before_normalization()
        // Yaml normalization
        .if_true_with(|v| {
            v.as_array()
                .and_then(PhpArray::first)
                .and_then(|(_, first)| first.as_array())
                .is_some_and(|first| first.first().is_some_and(|(key, _)| key.as_str().is_some()))
        })
        .then(|mappings| Ok(normalize_entity_listeners(&mappings)))
        .end()?;
    node.fix_xml_config("entity", Some(b"entities"));
    let entity = node
        .children()
        .array_node("entities", None)?
        .use_attribute_as_key("class", true)
        .array_prototype()?;
    entity.fix_xml_config("listener", None);
    let listener = entity
        .children()
        .array_node("listeners", None)?
        .use_attribute_as_key("class", true)
        .array_prototype()?;
    listener.fix_xml_config("event", None);
    let event = listener
        .children()
        .array_node("events", None)?
        .array_prototype()?;
    let event_children = event.children();
    event_children.scalar_node("type")?.end();
    event_children.scalar_node("method")?.default_null()?.end();

    Ok(node)
}

/// `getOrmCacheDriverNode($name)`: a cache driver node.
fn get_orm_cache_driver_node(name: &str) -> Result<Root, Error> {
    let tree_builder = TreeBuilder::new(name)?;
    let node = tree_builder.get_root_node();

    node.before_normalization()
        .if_string()
        .then(|v| Ok(Value::from(php_array!["type" => v])))
        .end()?;
    let children = node.children();
    children.scalar_node("type")?.default_null()?.end();
    children.scalar_node("id")?.end();
    children.scalar_node("pool")?.end();

    if name != "metadata_cache_driver" {
        node.add_defaults_if_not_set();
    }

    Ok(node)
}

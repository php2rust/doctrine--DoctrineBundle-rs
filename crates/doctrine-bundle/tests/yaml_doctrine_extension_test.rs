//! `YamlDoctrineExtensionTest`: `AbstractDoctrineExtensionTestCase`'s
//! tests (`abstract_doctrine_extension_test_case.rs`) on the
//! `Fixtures/config/yml` files, loaded with symfony-rs's `YamlFileLoader`.
//! `!php/const PDO::ATTR_STRINGIFY_FETCHES` is PHP's value (17).
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project; distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle tests/DependencyInjection/YamlDoctrineExtensionTest.php

#![expect(
    clippy::disallowed_types,
    reason = "the loader and its locator are shared as an Arc, as symfony-config holds them"
)]

use std::sync::{Arc, LazyLock};

use php2rs_compatibility_tools::value::Value;
use rstest::rstest;
use symfony_config::FileLocator;
use symfony_dependency_injection::loader::{
    IgnoreErrors, YamlFileLoader, from_config_error, shared,
};
use symfony_dependency_injection::{ContainerBuilder, Error, Result};
use symfony_yaml::inline::Environment;

use crate::abstract_doctrine_extension_test_case::AbstractDoctrineExtensionTestCase;
use crate::di_support::dir;

/// `ArrayAdapter::class`, `PhpArrayAdapter::class`.
const ARRAY_ADAPTER: &str = "Symfony\\Component\\Cache\\Adapter\\ArrayAdapter";
const PHP_ARRAY_ADAPTER: &str = "Symfony\\Component\\Cache\\Adapter\\PhpArrayAdapter";

/// The constants the fixtures name with `!php/const`.
static YAML_ENVIRONMENT: LazyLock<Arc<Environment>> = LazyLock::new(|| {
    let mut environment = Environment::new();
    environment
        .constants
        .define("PDO::ATTR_STRINGIFY_FETCHES", Value::Int(17));
    Arc::new(environment)
});

/// `class YamlDoctrineExtensionTest extends AbstractDoctrineExtensionTestCase`.
struct YamlDoctrineExtensionTest;

impl AbstractDoctrineExtensionTestCase for YamlDoctrineExtensionTest {
    fn load_from_file(&self, container: ContainerBuilder, file: &str) -> Result<ContainerBuilder> {
        let dir = dir().expect("upstream/");
        let shared = shared(container);
        let load_yaml = YamlFileLoader::new(
            shared.clone(),
            Arc::new(FileLocator::new([format!("{dir}/Fixtures/config/yml")])),
            None,
            false,
        );
        load_yaml.set_yaml_environment(YAML_ENVIRONMENT.clone());
        let result = load_yaml.file_loader().import(
            &Value::from(format!("{file}.{{yml}}")),
            None,
            IgnoreErrors::Bool(false),
            None,
            &Value::Null,
        );
        drop(load_yaml);
        let container = Arc::try_unwrap(shared)
            .map_err(|_| Error::logic("the loader kept the container"))?
            .into_inner()
            .expect("the loader did not panic");
        result.map_err(|e| from_config_error(&e))?;
        Ok(container)
    }
}

/// Runs a test, or skips it when `upstream/` is not fetched.
fn run(test: impl FnOnce(&YamlDoctrineExtensionTest)) {
    if dir().is_some() {
        test(&YamlDoctrineExtensionTest);
    }
}

#[test]
fn testDbalLoadFromXmlMultipleConnections() {
    run(YamlDoctrineExtensionTest::testDbalLoadFromXmlMultipleConnections);
}

#[test]
fn testDbalLoadFromXmlSingleConnections() {
    run(YamlDoctrineExtensionTest::testDbalLoadFromXmlSingleConnections);
}

#[test]
fn testDbalDbnameSuffix() {
    run(YamlDoctrineExtensionTest::testDbalDbnameSuffix);
}

#[test]
fn testDbalDriverScheme() {
    run(YamlDoctrineExtensionTest::testDbalDriverScheme);
}

#[test]
fn testDbalLoadSinglePrimaryReplicaConnection() {
    run(YamlDoctrineExtensionTest::testDbalLoadSinglePrimaryReplicaConnection);
}

#[test]
fn testDbalSchemaManagerFactory() {
    run(YamlDoctrineExtensionTest::testDbalSchemaManagerFactory);
}

#[test]
fn testDbalResultCache() {
    run(YamlDoctrineExtensionTest::testDbalResultCache);
}

#[test]
fn testLoadSimpleSingleConnection() {
    run(YamlDoctrineExtensionTest::testLoadSimpleSingleConnection);
}

#[test]
fn testLoadSimpleSingleConnectionWithoutDbName() {
    run(YamlDoctrineExtensionTest::testLoadSimpleSingleConnectionWithoutDbName);
}

#[test]
fn testLoadSingleConnection() {
    run(YamlDoctrineExtensionTest::testLoadSingleConnection);
}

#[test]
fn testLoadMultipleConnections() {
    run(YamlDoctrineExtensionTest::testLoadMultipleConnections);
}

#[test]
fn testEntityManagerMetadataCacheDriverConfiguration() {
    run(YamlDoctrineExtensionTest::testEntityManagerMetadataCacheDriverConfiguration);
}

#[test]
fn testSingleEntityManagerMultipleMappingBundleDefinitions() {
    run(YamlDoctrineExtensionTest::testSingleEntityManagerMultipleMappingBundleDefinitions);
}

#[test]
fn testMultipleEntityManagersMappingBundleDefinitions() {
    run(YamlDoctrineExtensionTest::testMultipleEntityManagersMappingBundleDefinitions);
}

#[test]
fn testSingleEntityManagerDefaultTableOptions() {
    run(YamlDoctrineExtensionTest::testSingleEntityManagerDefaultTableOptions);
}

#[test]
fn testSetTypes() {
    run(YamlDoctrineExtensionTest::testSetTypes);
}

#[test]
fn testSetCustomFunctions() {
    run(YamlDoctrineExtensionTest::testSetCustomFunctions);
}

#[test]
fn testSetNamingStrategy() {
    run(YamlDoctrineExtensionTest::testSetNamingStrategy);
}

#[test]
fn testSetIdentityGenerationPreferences() {
    run(YamlDoctrineExtensionTest::testSetIdentityGenerationPreferences);
}

#[test]
fn testSetQuoteStrategy() {
    run(YamlDoctrineExtensionTest::testSetQuoteStrategy);
}

#[test]
fn testSetTypedFieldMapper() {
    run(YamlDoctrineExtensionTest::testSetTypedFieldMapper);
}

#[test]
fn testSecondLevelCache() {
    run(YamlDoctrineExtensionTest::testSecondLevelCache);
}

#[test]
fn testSingleEMSetCustomFunctions() {
    run(YamlDoctrineExtensionTest::testSingleEMSetCustomFunctions);
}

#[test]
fn testAddCustomHydrationMode() {
    run(YamlDoctrineExtensionTest::testAddCustomHydrationMode);
}

#[test]
fn testResolveTargetEntity() {
    run(YamlDoctrineExtensionTest::testResolveTargetEntity);
}

#[test]
fn testSchemaIgnoreClasses() {
    run(YamlDoctrineExtensionTest::testSchemaIgnoreClasses);
}

#[test]
fn testFetchModeSubselectBatchSize() {
    run(YamlDoctrineExtensionTest::testFetchModeSubselectBatchSize);
}

#[test]
fn testUseSchemaEditorApi() {
    run(YamlDoctrineExtensionTest::testUseSchemaEditorApi);
}

#[test]
fn testUseSchemaEditorApiRequiresDbal45() {
    run(YamlDoctrineExtensionTest::testUseSchemaEditorApiRequiresDbal45);
}

#[test]
fn testAttachEntityListeners() {
    run(YamlDoctrineExtensionTest::testAttachEntityListeners);
}

#[test]
fn testDbalAutoCommit() {
    run(YamlDoctrineExtensionTest::testDbalAutoCommit);
}

#[test]
fn testDbalOracleConnectstring() {
    run(YamlDoctrineExtensionTest::testDbalOracleConnectstring);
}

#[test]
fn testDbalOracleInstancename() {
    run(YamlDoctrineExtensionTest::testDbalOracleInstancename);
}

#[test]
fn testEntityListenerResolver() {
    run(YamlDoctrineExtensionTest::testEntityListenerResolver);
}

#[test]
fn testAttachEntityListenerTag() {
    run(YamlDoctrineExtensionTest::testAttachEntityListenerTag);
}

#[test]
fn testAttachEntityListenersTwoConnections() {
    run(YamlDoctrineExtensionTest::testAttachEntityListenersTwoConnections);
}

#[test]
fn testAttachLazyEntityListener() {
    run(YamlDoctrineExtensionTest::testAttachLazyEntityListener);
}

#[test]
fn testAttachLazyEntityListenerForCustomResolver() {
    run(YamlDoctrineExtensionTest::testAttachLazyEntityListenerForCustomResolver);
}

#[test]
fn testLazyEntityListenerResolverWithoutCorrectInterface() {
    run(YamlDoctrineExtensionTest::testLazyEntityListenerResolverWithoutCorrectInterface);
}

#[test]
fn testPrivateLazyEntityListener() {
    run(YamlDoctrineExtensionTest::testPrivateLazyEntityListener);
}

#[test]
fn testAbstractEntityListener() {
    run(YamlDoctrineExtensionTest::testAbstractEntityListener);
}

#[test]
fn testRepositoryFactory() {
    run(YamlDoctrineExtensionTest::testRepositoryFactory);
}

#[test]
fn testDisableSchemaValidation() {
    run(YamlDoctrineExtensionTest::testDisableSchemaValidation);
}

#[test]
fn testNativeLazyObjectsWithConfigFalse() {
    run(YamlDoctrineExtensionTest::testNativeLazyObjectsWithConfigFalse);
}

#[test]
fn testDbalSchemaFilterNewConfig() {
    run(YamlDoctrineExtensionTest::testDbalSchemaFilterNewConfig);
}

#[test]
fn testAddFilter() {
    run(YamlDoctrineExtensionTest::testAddFilter);
}

/// `cacheConfigProvider()`.
#[rstest]
#[case::metadata_cache_none(
    Some(PHP_ARRAY_ADAPTER),
    "metadata_cache_none",
    Some("getMetadataCache")
)]
#[case::metadata_cache_pool(Some(ARRAY_ADAPTER), "metadata_cache_pool", Some("getMetadataCache"))]
#[case::metadata_cache_service_psr6(
    Some(ARRAY_ADAPTER),
    "metadata_cache_service_psr6",
    Some("getMetadataCache")
)]
#[case::second_level_cache_pool(None, "second_level_cache_pool", None)]
#[case::second_level_cache_service_psr6(None, "second_level_cache_service_psr6", None)]
fn testCacheConfig(
    #[case] expected_class: Option<&str>,
    #[case] entity_manager_name: &str,
    #[case] cache_getter: Option<&str>,
) {
    run(|test| test.testCacheConfig(expected_class, entity_manager_name, cache_getter));
}

#[test]
fn testNativeLazyObjectsWithoutConfig() {
    run(YamlDoctrineExtensionTest::testNativeLazyObjectsWithoutConfig);
}

#[test]
fn testNativeLazyObjectsWithConfigTrue() {
    run(YamlDoctrineExtensionTest::testNativeLazyObjectsWithConfigTrue);
}

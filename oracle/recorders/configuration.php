<?php
// DoctrineBundle's Configuration tree on the oracle's Composer install
// (scripts/record.sh configuration).
//
// Records:
// - "yaml", "xml" and "json_schema": YamlReferenceDumper's,
//   XmlReferenceDumper's and JsonSchemaDumper's (as JSON) output
//   for the tree (debug false and true);
// - "cases": [name, debug, configs, outcome, deprecations] where the
//   outcome is the processed configuration (lib/typed.php) or ["throws",
//   class, message].
//
// Output: crates/doctrine-bundle/tests/data/configuration.json

ini_set('display_errors', 'stderr');
error_reporting(E_ALL);
require '/oracle/vendor/autoload.php';
require __DIR__.'/lib/typed.php';

use Doctrine\Bundle\DoctrineBundle\DependencyInjection\Configuration;
use Symfony\Component\Config\Definition\Dumper\JsonSchemaDumper;
use Symfony\Component\Config\Definition\Dumper\XmlReferenceDumper;
use Symfony\Component\Config\Definition\Dumper\YamlReferenceDumper;
use Symfony\Component\Config\Definition\Processor;

// symfony/ux-live-component's tests/Fixtures/Kernel.php, on this install.
$uxKernel = [
    'dbal' => ['url' => '%env(resolve:DATABASE_URL)%'],
    'orm' => [
        'validate_xml_mapping' => true,
        'auto_mapping' => true,
        'mappings' => [
            'Default' => ['is_bundle' => false, 'type' => 'attribute', 'dir' => '%kernel.project_dir%/tests/Fixtures/Entity', 'prefix' => 'Symfony\UX\LiveComponent\Tests\Fixtures\Entity', 'alias' => 'Default'],
            'XML' => ['is_bundle' => false, 'type' => 'xml', 'dir' => '%kernel.project_dir%/tests/Fixtures/config/doctrine', 'prefix' => 'Symfony\UX\LiveComponent\Tests\Fixtures\Dto', 'alias' => 'XML'],
        ],
        'enable_native_lazy_objects' => true,
    ],
];

$cases = [
    'empty' => [false, [[]]],
    'no configs' => [false, []],
    'dbal only' => [false, [['dbal' => []]]],
    'dbal url' => [true, [['dbal' => ['url' => 'sqlite:///%kernel.project_dir%/var/data.db']]]],
    'dbal url and host' => [false, [['dbal' => ['url' => 'sqlite:///x', 'host' => 'h']]]],
    'dbal url and others' => [false, [['dbal' => ['url' => 'sqlite:///x', 'host' => 'h', 'user' => 'u', 'dbname' => 'd']]]],
    'dbal default_connection' => [false, [['dbal' => ['default_connection' => 'foo', 'driver' => 'pdo_sqlite']]]],
    'dbal connections' => [false, [['dbal' => ['connections' => ['a' => ['driver' => 'pdo_sqlite'], 'b' => ['url' => 'mysql://x']]]]]],
    'dbal connection xml key' => [false, [['dbal' => ['connection' => ['a' => ['driver' => 'pdo_sqlite']]]]]],
    'dbal empty connections' => [false, [['dbal' => ['connections' => []]]]],
    'dbal types' => [false, [['dbal' => ['types' => ['a' => 'App\A', 'b' => ['class' => 'App\B']]]]]],
    'dbal type without class' => [false, [['dbal' => ['types' => ['a' => []]]]]],
    'dbal driver_schemes' => [false, [['dbal' => ['driver_schemes' => ['my-scheme' => 'pdo_sqlite']]]]],
    'dbal official driver scheme' => [false, [['dbal' => ['driver_schemes' => ['pdo-mysql' => 'x', 'sqlite3' => 'y']]]]],
    'dbal session_mode' => [false, [['dbal' => ['session_mode' => 2, 'multiple_active_result_sets' => true]]]],
    'dbal options and replicas' => [false, [['dbal' => ['options' => ['a' => 1], 'mapping_types' => ['enum' => 'string'], 'replicas' => ['r1' => ['url' => 'sqlite:///y']], 'default_table_options' => ['charset' => 'utf8']]]]],
    'dbal replica url and host' => [false, [['dbal' => ['replicas' => ['r1' => ['url' => 'sqlite:///y', 'port' => 1]]]]]],
    'dbal idle ttl' => [false, [['dbal' => ['idle_connection_ttl' => 0, 'logging' => true, 'profiling' => false]]]],
    'dbal schema_manager_factory empty' => [false, [['dbal' => ['schema_manager_factory' => '']]]],
    'merge two' => [false, [['dbal' => ['url' => 'sqlite:///x']], ['dbal' => ['driver' => 'pdo_sqlite']]]],
    'orm only' => [false, [['orm' => []]]],
    'orm defaults' => [true, [['dbal' => [], 'orm' => []]]],
    'orm auto_mapping' => [false, [['dbal' => [], 'orm' => ['auto_mapping' => true]]]],
    'orm entity_managers' => [false, [['dbal' => [], 'orm' => ['default_entity_manager' => 'em', 'entity_managers' => ['em' => ['connection' => 'default'], 'other' => []]]]]],
    'orm entity_manager xml key' => [false, [['dbal' => [], 'orm' => ['entity_manager' => ['em' => []]]]]],
    'orm native lazy false' => [false, [['dbal' => [], 'orm' => ['enable_native_lazy_objects' => false]]]],
    'orm native lazy true' => [false, [['dbal' => [], 'orm' => ['enable_native_lazy_objects' => true]]]],
    'orm controller_resolver' => [false, [['dbal' => [], 'orm' => ['controller_resolver' => ['evict_cache' => true]]]]],
    'orm controller_resolver disabled' => [false, [['dbal' => [], 'orm' => ['controller_resolver' => false]]]],
    'orm controller_resolver auto_mapping' => [false, [['dbal' => [], 'orm' => ['controller_resolver' => ['auto_mapping' => true]]]]],
    'orm resolve_target_entities' => [false, [['dbal' => [], 'orm' => ['resolve_target_entities' => ['App\I' => 'App\C']]]]],
    'orm mappings forms' => [false, [['dbal' => [], 'orm' => ['mappings' => ['A' => 'attribute', 'B' => null, 'C' => false, 'D' => ['type' => 'xml', 'dir' => '/d', 'prefix' => 'App', 'alias' => 'D', 'is_bundle' => false]]]]]],
    'orm cache drivers' => [false, [['dbal' => [], 'orm' => ['query_cache_driver' => 'pool', 'metadata_cache_driver' => ['type' => 'service', 'id' => 'x'], 'result_cache_driver' => ['type' => 'pool', 'pool' => 'p']]]]],
    'orm second level cache' => [true, [['dbal' => [], 'orm' => ['second_level_cache' => ['region_cache_driver' => 'pool', 'regions' => ['r' => ['lifetime' => 10]], 'loggers' => ['l' => ['service' => 's']]]]]]],
    'orm entity_listeners yaml' => [false, [['dbal' => [], 'orm' => ['entity_listeners' => ['App\E' => ['App\L' => ['postPersist' => null, 'preUpdate' => ['a', 'b']]]]]]]],
    'orm entity_listeners canonical' => [false, [['dbal' => [], 'orm' => ['entity_listeners' => ['entities' => ['App\E' => ['listeners' => ['App\L' => ['events' => [['type' => 'postPersist']]]]]]]]]]],
    'orm filters' => [false, [['dbal' => [], 'orm' => ['filters' => ['a' => 'App\F', 'b' => ['class' => 'App\G', 'enabled' => true, 'parameters' => ['x' => [1]]], 'c' => ['value' => 'App\H']]]]]],
    'orm dql' => [false, [['dbal' => [], 'orm' => ['dql' => ['string_functions' => ['f' => 'App\F'], 'numeric_functions' => ['g' => 'App\G']], 'hydrators' => ['h' => 'App\H']]]]],
    'orm identity_generation_preferences' => [false, [['dbal' => [], 'orm' => ['identity_generation_preferences' => ['Doctrine\DBAL\Platforms\PostgreSQLPlatform' => 'identity', 'x' => 'SEQUENCE']]]]],
    'orm identity_generation_preferences unknown' => [false, [['dbal' => [], 'orm' => ['identity_generation_preferences' => ['x' => 'nope']]]]],
    'orm use_schema_editor_api' => [false, [['dbal' => [], 'orm' => ['use_schema_editor_api' => true, 'schema_ignore_classes' => ['App\X']]]]],
    'orm empty entity_managers' => [false, [['dbal' => [], 'orm' => ['entity_managers' => []]]]],
    'ux kernel' => [true, [$uxKernel]],
];

$processor = new Processor();

$deprecations = [];
set_error_handler(static function (int $type, string $message) use (&$deprecations) {
    if (\E_USER_DEPRECATED === $type || \E_DEPRECATED === $type) {
        $deprecations[] = $message;

        return true;
    }

    return false;
});

$recorded = [];
foreach ($cases as $name => [$debug, $configs]) {
    $deprecations = [];
    $configuration = new Configuration($debug);
    $outcome = typed_call(static fn () => $processor->processConfiguration($configuration, $configs));
    $recorded[] = [$name, $debug, typed_value($configs), $outcome, $deprecations];
}
restore_error_handler();

$dumps = [];
foreach ([false, true] as $debug) {
    $schema = (new JsonSchemaDumper())->dump((new Configuration($debug))->getConfigTreeBuilder()->buildTree());
    $dumps[] = [
        'debug' => $debug,
        'json_schema' => json_encode($schema, \JSON_UNESCAPED_SLASHES),
        'yaml' => base64_encode((new YamlReferenceDumper())->dump(new Configuration($debug))),
        'xml' => base64_encode((new XmlReferenceDumper())->dump(new Configuration($debug))),
    ];
}

echo json_encode([
    'dumps' => $dumps,
    'cases' => $recorded,
], \JSON_PRETTY_PRINT | \JSON_UNESCAPED_SLASHES), "\n";

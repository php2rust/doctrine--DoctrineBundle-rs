<?php
// DoctrineExtension and DoctrineBundle on the oracle's Composer install
// (scripts/record.sh extension).
//
// Each case builds a container as DoctrineExtensionTest::getContainer()
// does (kernel parameters, no bundles, dummy cache pools), with
// kernel.project_dir = /work/crates/doctrine-bundle/tests/data (the
// mapping directories are there), and records it, or the exception:
// - "load": DoctrineExtension::load() with the configs only;
// - "compile": DoctrineBundle::build(), load(), then compile() as
//   DoctrineExtensionTest::compileContainer() does (optimization =
//   ResolveChildDefinitionsPass only, no removing passes).
//
// Records:
// - "versions": the installed versions the tree asks Composer about;
// - "cases": [name, mode, debug, configs (lib/typed.php), outcome]; the
//   outcome is the container (definitions, aliases and parameters, as
//   lib/dump.php writes them) or ["throws", class, message];
// - "classes": what PHP's reflection says of the classes the port names
//   (every quoted class name in crates/doctrine-bundle/src) and their
//   ancestors, in the form of symfony_dependency_injection::recorded_classes.
//   A class that is not installed is left out: class_exists() is false.
//
// Output: crates/doctrine-bundle/tests/data/extension.json

ini_set('display_errors', 'stderr');
error_reporting(E_ALL & ~E_DEPRECATED & ~E_USER_DEPRECATED);
require '/oracle/vendor/autoload.php';
require __DIR__.'/lib/typed.php';
require __DIR__.'/lib/dump.php';
require __DIR__.'/lib/extension.php';

use Symfony\Component\Cache\Adapter\ArrayAdapter;

$url = ['url' => 'sqlite:///%kernel.project_dir%/var/data.db'];
$sqlite = ['driver' => 'pdo_sqlite', 'path' => '%kernel.project_dir%/var/data.db'];

// symfony/ux-live-component's tests/Fixtures/Kernel.php (the URL without
// its env var), on this install.
$uxKernel = [
    'dbal' => $url,
    'orm' => [
        'validate_xml_mapping' => true,
        'auto_mapping' => true,
        'mappings' => [
            'Default' => ['is_bundle' => false, 'type' => 'attribute', 'dir' => '%kernel.project_dir%/mapping/Entity', 'prefix' => 'Symfony\UX\LiveComponent\Tests\Fixtures\Entity', 'alias' => 'Default'],
            'XML' => ['is_bundle' => false, 'type' => 'xml', 'dir' => '%kernel.project_dir%/mapping/config', 'prefix' => 'Symfony\UX\LiveComponent\Tests\Fixtures\Dto', 'alias' => 'XML'],
        ],
        'enable_native_lazy_objects' => true,
    ],
];

// [mode, debug, configs]
$cases = [
    'dbal url' => ['load', false, [['dbal' => $url]]],
    'dbal url compiled' => ['compile', false, [['dbal' => $url]]],
    'dbal url debug' => ['load', true, [['dbal' => $url]]],
    'dbal sqlite path' => ['load', false, [['dbal' => $sqlite]]],
    'dbal connections' => ['load', false, [['dbal' => [
        'default_connection' => 'second',
        'connections' => [
            'first' => $sqlite + ['logging' => true, 'profiling' => false, 'schema_filter' => '~^(?!t_)~'],
            'second' => ['driver' => 'pdo_mysql', 'host' => 'localhost', 'dbname' => 'db', 'user' => 'u', 'password' => 'p', 'server_version' => '8.0.0', 'charset' => 'utf8mb4', 'options' => [1002 => 'SET NAMES utf8'], 'default_table_options' => ['charset' => 'utf8mb4'], 'idle_connection_ttl' => 300],
        ],
    ]]]],
    'dbal connections compiled' => ['compile', true, [['dbal' => [
        'connections' => [
            'default' => $sqlite + ['profiling_collect_backtrace' => true],
            'other' => $url + ['logging' => false],
        ],
    ]]]],
    'dbal replicas' => ['load', false, [['dbal' => ['driver' => 'pdo_mysql', 'host' => 'primary', 'dbname' => 'db', 'replicas' => ['r1' => ['host' => 'replica1', 'dbname' => 'db'], 'r2' => ['url' => 'mysql://u:p@replica2/db']], 'options' => [1002 => 'SET NAMES utf8']]]]],
    'dbal types' => ['compile', false, [['dbal' => $url + ['types' => ['my_type' => 'Doctrine\DBAL\Types\StringType', 'other' => ['class' => 'Doctrine\DBAL\Types\IntegerType']], 'mapping_types' => ['enum' => 'string']]]]],
    'dbal invalid type' => ['compile', false, [['dbal' => $url + ['types' => ['my_type' => 'stdClass']]]]],
    'two configs' => ['load', false, [['dbal' => $url], ['dbal' => ['connections' => ['default' => ['logging' => true]]], 'orm' => []]]],
    'orm default' => ['load', false, [['dbal' => $url, 'orm' => []]]],
    'orm default compiled' => ['compile', false, [['dbal' => $url, 'orm' => []]]],
    'orm debug' => ['load', true, [['dbal' => $url, 'orm' => ['auto_mapping' => true]]]],
    'ux kernel' => ['load', false, [$uxKernel]],
    'ux kernel compiled' => ['compile', false, [$uxKernel]],
    'ux kernel debug compiled' => ['compile', true, [$uxKernel]],
    'orm managers' => ['load', false, [['dbal' => ['connections' => ['default' => $url, 'other' => $sqlite]], 'orm' => [
        'default_entity_manager' => 'em2',
        'entity_managers' => [
            'em1' => ['connection' => 'default', 'naming_strategy' => 'doctrine.orm.naming_strategy.underscore_number_aware', 'quote_strategy' => 'doctrine.orm.quote_strategy.ansi', 'class_metadata_factory_name' => 'Doctrine\ORM\Mapping\ClassMetadataFactory', 'default_repository_class' => 'Doctrine\ORM\EntityRepository'],
            'em2' => ['connection' => 'other', 'mappings' => ['M' => ['is_bundle' => false, 'type' => 'attribute', 'dir' => '%kernel.project_dir%/mapping/Entity', 'prefix' => 'App\Entity']]],
        ],
    ]]]],
    'orm managers compiled' => ['compile', false, [['dbal' => ['connections' => ['default' => $url, 'other' => $sqlite]], 'orm' => ['entity_managers' => ['em1' => ['connection' => 'default'], 'em2' => ['connection' => 'other']]]]]],
    'orm options' => ['load', false, [['dbal' => $url, 'orm' => [
        'resolve_target_entities' => ['App\UserInterface' => 'App\Entity\User'],
        'controller_resolver' => ['auto_mapping' => false],
        'identity_generation_preferences' => ['Doctrine\DBAL\Platforms\PostgreSQLPlatform' => 'identity'],
        'filters' => ['soft' => ['class' => 'App\Filter\Soft', 'enabled' => true, 'parameters' => ['p' => 'v']], 'off' => 'App\Filter\Off'],
        'dql' => ['string_functions' => ['s' => 'App\S'], 'numeric_functions' => ['n' => 'App\N'], 'datetime_functions' => ['d' => 'App\D']],
        'hydrators' => ['h' => 'App\Hydrator'],
        'schema_ignore_classes' => ['App\Ignored'],
        'metadata_cache_driver' => ['type' => 'pool', 'pool' => 'my_pool'],
        'query_cache_driver' => ['type' => 'service', 'id' => 'my_pool'],
        'result_cache_driver' => ['type' => 'pool', 'pool' => 'my_pool'],
        'entity_listeners' => ['App\Entity\User' => ['App\Listener' => ['prePersist' => ['m']]]],
        'repository_factory' => 'my_repository_factory',
        'typed_field_mapper' => 'my_typed_field_mapper',
    ]]]],
    'orm second level cache' => ['load', false, [['dbal' => $url, 'orm' => ['second_level_cache' => [
        'enabled' => true,
        'log_enabled' => true,
        'region_lifetime' => 60,
        'regions' => ['r1' => ['lifetime' => 10, 'cache_driver' => ['type' => 'pool', 'pool' => 'my_pool']], 'r2' => ['type' => 'filelock', 'lock_path' => '/tmp/l', 'cache_driver' => ['type' => 'service', 'id' => 'my_pool']]],
        'loggers' => ['l' => ['name' => 'l', 'service' => 'my_logger']],
    ]]]]],
    'orm without dbal' => ['load', false, [['orm' => []]]],
    'orm missing mapping dir' => ['load', false, [['dbal' => $url, 'orm' => ['mappings' => ['M' => ['is_bundle' => false, 'type' => 'attribute', 'dir' => '%kernel.project_dir%/nope', 'prefix' => 'App']]]]]],
    'orm unknown connection' => ['load', false, [['dbal' => $url, 'orm' => ['entity_managers' => ['default' => ['connection' => 'nope']]]]]],
    'no configs' => ['load', false, []],
];

echo json_encode([
    'versions' => versions(['doctrine/doctrine-bundle', 'doctrine/orm', 'doctrine/dbal', 'symfony/doctrine-bridge']),
    'cases' => $runCases($cases),
    'classes' => record_classes(class_names([ArrayAdapter::class, 'stdClass', 'Doctrine\DBAL\Types\StringType', 'Doctrine\DBAL\Types\IntegerType'])),
], \JSON_UNESCAPED_SLASHES | \JSON_UNESCAPED_UNICODE | \JSON_THROW_ON_ERROR), "\n";

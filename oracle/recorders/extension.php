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

use Composer\InstalledVersions;
use Doctrine\Bundle\DoctrineBundle\DependencyInjection\DoctrineExtension;
use Doctrine\Bundle\DoctrineBundle\DoctrineBundle;
use Symfony\Component\Cache\Adapter\ArrayAdapter;
use Symfony\Component\DependencyInjection\Compiler\ResolveChildDefinitionsPass;
use Symfony\Component\DependencyInjection\ContainerBuilder;
use Symfony\Component\DependencyInjection\Definition;
use Symfony\Component\DependencyInjection\ParameterBag\ParameterBag;

const PROJECT_DIR = '/work/crates/doctrine-bundle/tests/data';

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

$dumpContainer = static function (ContainerBuilder $c) use ($value, $definition): array {
    $definitions = [];
    foreach ($c->getDefinitions() as $id => $d) {
        if ('service_container' === $id) {
            continue;
        }
        $definitions[] = ['id' => $id] + $definition($d, $id);
    }
    $aliases = [];
    foreach ($c->getAliases() as $id => $a) {
        if ('Psr\Container\ContainerInterface' === $id || 'Symfony\Component\DependencyInjection\ContainerInterface' === $id) {
            continue;
        }
        $aliases[] = [$id, (string) $a, $a->isPublic(), $a->isDeprecated() ? array_values($a->getDeprecation($id)) : null];
    }
    $parameters = [];
    foreach ($c->getParameterBag()->all() as $name => $v) {
        $parameters[] = [$name, $value($v)];
    }

    return ['definitions' => $definitions, 'aliases' => $aliases, 'parameters' => $parameters];
};

// DoctrineExtensionTest::getContainer([]) with kernel.project_dir.
$container = static function (bool $debug): ContainerBuilder {
    $container = new ContainerBuilder(new ParameterBag([
        'kernel.debug' => $debug,
        'kernel.bundles' => [],
        'kernel.bundles_metadata' => [],
        'kernel.cache_dir' => '/tmp/cache',
        'kernel.build_dir' => '/tmp/build',
        'kernel.environment' => 'test',
        'kernel.project_dir' => PROJECT_DIR,
    ]));
    $container->setDefinition('cache.system', (new Definition(ArrayAdapter::class))->setPublic(true));
    $container->setDefinition('cache.app', (new Definition(ArrayAdapter::class))->setPublic(true));
    $container->setDefinition('my_pool', (new Definition(ArrayAdapter::class))->setPublic(true));

    return $container;
};

$out = [];
foreach ($cases as $name => [$mode, $debug, $configs]) {
    try {
        $c = $container($debug);
        if ('compile' === $mode) {
            (new DoctrineBundle())->build($c);
        }
        (new DoctrineExtension())->load($configs, $c);
        if ('compile' === $mode) {
            $c->getCompilerPassConfig()->setOptimizationPasses([new ResolveChildDefinitionsPass()]);
            $c->getCompilerPassConfig()->setRemovingPasses([]);
            $c->compile();
        }
        $outcome = $dumpContainer($c);
    } catch (\Throwable $e) {
        $outcome = ['throws', $e::class, $e->getMessage()];
    }
    $out[] = [$name, $mode, $debug, typed_value($configs), $outcome];
}

// The classes the port names, and their ancestors.
$names = [ArrayAdapter::class, 'stdClass', 'Doctrine\DBAL\Types\StringType', 'Doctrine\DBAL\Types\IntegerType'];
$sources = new \RecursiveIteratorIterator(new \RecursiveDirectoryIterator('/work/crates/doctrine-bundle/src', \FilesystemIterator::SKIP_DOTS));
foreach ($sources as $file) {
    if ('rs' !== $file->getExtension()) {
        continue;
    }
    preg_match_all('/"([A-Z][A-Za-z0-9]*(?:\\\\\\\\[A-Za-z0-9_]+)+)"/', file_get_contents($file->getPathname()), $m);
    foreach ($m[1] as $quoted) {
        $names[] = str_replace('\\\\', '\\', $quoted);
    }
}
$names = array_values(array_unique($names));
sort($names);

function attributes_of(array $attributes): array
{
    $list = [];
    foreach ($attributes as $attribute) {
        try {
            $arguments = typed_value($attribute->getArguments());
        } catch (\Throwable $e) {
            $arguments = ['unsupported', $e->getMessage()];
        }
        $list[] = [$attribute->getName(), $arguments];
    }

    return $list;
}

function type_of(?\ReflectionType $type): ?string
{
    return null === $type ? null : (string) $type;
}

function visibility(\ReflectionMethod|\ReflectionProperty $member): string
{
    return $member->isPublic() ? 'public' : ($member->isProtected() ? 'protected' : 'private');
}

$root = static fn (string $s): string => str_replace(['/oracle/vendor'], ['ROOT/vendor'], $s);
$seen = [];
$classes = [];
// A class whose ancestors are not installed cannot load: it is left out.
$exists = static function (string $n): bool {
    try {
        return class_exists($n) || interface_exists($n) || trait_exists($n);
    } catch (\Throwable) {
        return false;
    }
};
$queue = array_values(array_filter($names, $exists));
while ($queue) {
    $name = array_shift($queue);
    if (isset($seen[strtolower($name)])) {
        continue;
    }
    $seen[strtolower($name)] = true;
    $r = new \ReflectionClass($name);
    $kind = $r->isEnum() ? 'enum' : ($r->isInterface() ? 'interface' : ($r->isTrait() ? 'trait' : 'class'));
    $parent = $r->getParentClass() ?: null;
    $interfaces = $r->isInterface() ? $r->getInterfaceNames() : array_values(array_diff($r->getInterfaceNames(), $parent?->getInterfaceNames() ?? []));
    foreach ([...$interfaces, ...$r->getTraitNames(), ...($parent ? [$parent->name] : [])] as $ancestor) {
        $queue[] = $ancestor;
    }
    if ($r->isInternal()) {
        $classes[] = ['name' => $r->name, 'kind' => $kind, 'internal' => true, 'parent' => $parent?->name, 'interfaces' => $interfaces];
        continue;
    }
    $methods = [];
    foreach ($r->getMethods() as $method) {
        if ($method->class !== $r->name) {
            continue;
        }
        $parameters = [];
        foreach ($method->getParameters() as $p) {
            $default = null;
            if ($p->isDefaultValueAvailable()) {
                try {
                    $default = typed_value($p->getDefaultValue());
                } catch (\Throwable $e) {
                    $default = ['unsupported', $e->getMessage()];
                }
            }
            $parameters[] = [
                'name' => $p->name,
                'type' => type_of($p->getType()),
                'default' => $default,
                'optional' => $p->isOptional(),
                'variadic' => $p->isVariadic(),
                'reference' => $p->isPassedByReference(),
                'attributes' => attributes_of($p->getAttributes()),
            ];
        }
        $methods[] = [
            'name' => $method->name,
            'returns' => null,
            'visibility' => visibility($method),
            'static' => $method->isStatic(),
            'abstract' => $method->isAbstract(),
            'parameters' => $parameters,
            'return' => type_of($method->getReturnType()),
            'doc' => null,
            'attributes' => attributes_of($method->getAttributes()),
        ];
    }
    $properties = [];
    foreach ($r->getProperties() as $property) {
        if ($property->class !== $r->name) {
            continue;
        }
        $properties[] = [
            'name' => $property->name,
            'visibility' => visibility($property),
            'static' => $property->isStatic(),
            'readonly' => $property->isReadOnly(),
            'type' => type_of($property->getType()),
            'attributes' => attributes_of($property->getAttributes()),
            'default' => null,
        ];
    }
    $classes[] = [
        'name' => $r->name,
        'kind' => $kind,
        'internal' => false,
        'file' => $root($r->getFileName()),
        'abstract' => $r->isAbstract() && !$r->isInterface() && !$r->isTrait(),
        'final' => $r->isFinal(),
        'parent' => $parent?->name,
        'interfaces' => $interfaces,
        'traits' => $r->getTraitNames(),
        'doc' => null,
        'attributes' => attributes_of($r->getAttributes()),
        'methods' => $methods,
        'properties' => $properties,
        'constants' => [],
    ];
}
usort($classes, static fn ($a, $b) => strcmp($a['name'], $b['name']));

echo json_encode([
    'versions' => array_map(static fn ($p) => InstalledVersions::getVersion($p), array_combine($v = ['doctrine/doctrine-bundle', 'doctrine/orm', 'doctrine/dbal', 'symfony/doctrine-bridge'], $v)),
    'cases' => $out,
    'classes' => $classes,
], \JSON_UNESCAPED_SLASHES | \JSON_UNESCAPED_UNICODE | \JSON_THROW_ON_ERROR), "\n";

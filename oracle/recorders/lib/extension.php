<?php
// What the extension recorders share (extension.php, messenger.php):
// DoctrineExtensionTest::getContainer() as the recorders build it, the
// container dump, the cases run, and the classes the port names with
// their ancestors (in the form of symfony_dependency_injection::recorded_classes).
//
// Needs lib/typed.php and lib/dump.php.

use Composer\InstalledVersions;
use Doctrine\Bundle\DoctrineBundle\DependencyInjection\DoctrineExtension;
use Doctrine\Bundle\DoctrineBundle\DoctrineBundle;
use Symfony\Component\Cache\Adapter\ArrayAdapter;
use Symfony\Component\DependencyInjection\Compiler\ResolveChildDefinitionsPass;
use Symfony\Component\DependencyInjection\ContainerBuilder;
use Symfony\Component\DependencyInjection\Definition;
use Symfony\Component\DependencyInjection\ParameterBag\ParameterBag;

const PROJECT_DIR = '/work/crates/doctrine-bundle/tests/data';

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

// [name, mode, debug, configs, outcome] for each case.
$runCases = static function (array $cases) use ($container, $dumpContainer): array {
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

    return $out;
};

// The installed versions the tree asks Composer about.
function versions(array $packages): array
{
    return array_map(static fn ($p) => InstalledVersions::getVersion($p), array_combine($packages, $packages));
}

// The classes the port names: every quoted class name in
// crates/doctrine-bundle/src, and $names.
function class_names(array $names): array
{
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

    return $names;
}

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

// What PHP's reflection says of the classes $names and their ancestors,
// sorted by name; $keep(ReflectionClass) selects the ones to write (all
// by default; their ancestors are walked either way). A class that is not
// installed is left out: class_exists() is false.
function record_classes(array $names, ?\Closure $keep = null): array
{
    $root = static fn (string $s): string => str_replace(['/oracle/vendor'], ['ROOT/vendor'], $s);
    $seen = [];
    $classes = [];
    // A class whose ancestors are not installed cannot load: it is left out.
    // Loading one whose method signatures name a class that is not
    // installed is a fatal error: those are checked first.
    $requires = array_fill_keys(['Symfony\Bridge\Doctrine\Types\DatePointType', 'Symfony\Bridge\Doctrine\Types\DayPointType', 'Symfony\Bridge\Doctrine\Types\TimePointType'], 'Symfony\Component\Clock\DatePoint');
    $exists = static function (string $n) use ($requires): bool {
        if (isset($requires[$n]) && !class_exists($requires[$n])) {
            return false;
        }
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
        if (null !== $keep && !$keep($r)) {
            continue;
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

    return $classes;
}

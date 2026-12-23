<?php
// The upstream test fixtures the Rust tests declare as PHP classes
// (scripts/record.sh orm-fixtures): each class's kind, flags, parent and
// interfaces, its declared properties (type, default, visibility) and
// methods, an enum's cases, and the mapping attributes of the class, its
// properties and its methods (newInstance()'s public properties), in the
// format of symfony_doctrine_bridge's test::recorded_classes (the format
// of php2rust-doctrine-orm's model recorder), which declares them in
// persistence's class registry and the ORM's attribute registry, as a
// derive macro would.
//
// The fixtures are the classes of the PHP files under FIXTURES (relative
// to upstream's tests/); "file" is the class's file with upstream's
// directory written UPSTREAM.
//
// Output: crates/doctrine-bundle/tests/data/orm_fixtures.json

namespace {
    ini_set('display_errors', 'stderr');
    error_reporting(E_ALL & ~E_DEPRECATED & ~E_USER_DEPRECATED);
    require '/oracle/vendor/autoload.php';
    require __DIR__.'/lib/typed.php';
}

namespace {
    use Doctrine\ORM\Mapping\MappingAttribute;

    const UPSTREAM = '/work/upstream/doctrine/doctrine-bundle';

    /** The fixture files and directories, relative to upstream's tests/. */
    const FIXTURES = [
        'ArgumentResolver/Fixtures/Post.php',
        'DependencyInjection/Fixtures/Bundles/AttributesBundle/Entity',
        'DependencyInjection/Fixtures/Bundles/RepositoryServiceBundle/Entity',
        'DependencyInjection/Fixtures/Bundles/RepositoryServiceBundle/Repository',
        'DependencyInjection/Fixtures/MoneyEntity.php',
        'DependencyInjection/Fixtures/TestDefaultRepoEntityProxy.php',
        'Repository/Fixtures/Article.php',
        'PropertyInfo/Fixtures/TestEmbeddable.php',
    ];

    // composer.json's autoload-dev
    spl_autoload_register(static function (string $class): void {
        foreach (['Doctrine\\Bundle\\DoctrineBundle\\Tests\\' => UPSTREAM.'/tests/', 'Fixtures\\' => UPSTREAM.'/tests/DependencyInjection/Fixtures/'] as $prefix => $dir) {
            if (str_starts_with($class, $prefix)) {
                $file = $dir.str_replace('\\', '/', substr($class, strlen($prefix))).'.php';
                if (is_file($file)) {
                    require $file;
                }

                return;
            }
        }
    });

    /** Mapping attributes as [class, typed public properties]. */
    function attributes(array $reflectionAttributes): array
    {
        $out = [];
        foreach ($reflectionAttributes as $attribute) {
            $name = $attribute->getName();
            if (! is_subclass_of($name, MappingAttribute::class)) {
                continue;
            }

            $instance = $attribute->newInstance();
            if (str_starts_with($name, 'Doctrine\\ORM\\Mapping\\')) {
                $out[] = typed_value($instance);
                continue;
            }

            // A mapping attribute the application declares.
            $flags = (new ReflectionClass($name))->getAttributes(Attribute::class)[0]->newInstance()->flags;
            $out[] = ['custom', $name, ($flags & Attribute::IS_REPEATABLE) > 0, typed_value($instance)];
        }

        return $out;
    }

    function type_of(?ReflectionType $type): ?array
    {
        if ($type === null) {
            return null;
        }

        $name = $type instanceof ReflectionNamedType ? $type->getName() : (string) $type;

        return [$name, $type->allowsNull()];
    }

    function describe(ReflectionClass $class): array
    {
        $kind = match (true) {
            $class->isEnum() => 'enum',
            $class->isInterface() => 'interface',
            $class->isTrait() => 'trait',
            default => 'class',
        };

        $properties = [];
        $defaults   = $class->getDefaultProperties();
        foreach ($class->getProperties() as $property) {
            if ($property->class !== $class->name || $kind === 'enum') {
                continue;
            }

            $properties[] = [
                'name' => $property->name,
                'visibility' => $property->isPrivate() ? 'private' : ($property->isProtected() ? 'protected' : 'public'),
                'static' => $property->isStatic(),
                'readonly' => $property->isReadOnly(),
                'type' => type_of($property->getType()),
                'default' => $property->hasDefaultValue()
                    ? typed_value($property->isStatic() ? $property->getValue() : $defaults[$property->name] ?? null)
                    : null,
                'attributes' => attributes($property->getAttributes()),
            ];
        }

        $methods = [];
        foreach ($class->getMethods() as $method) {
            if ($method->class !== $class->name) {
                continue;
            }

            $methods[] = [
                'name' => $method->name,
                'visibility' => $method->isPrivate() ? 'private' : ($method->isProtected() ? 'protected' : 'public'),
                'static' => $method->isStatic(),
                'required' => $method->getNumberOfRequiredParameters(),
                'attributes' => attributes($method->getAttributes()),
            ];
        }

        $parent = $class->getParentClass();
        $own    = $class->getInterfaceNames();
        if ($parent !== false) {
            $own = array_values(array_diff($own, $parent->getInterfaceNames()));
        }

        return [
            'name' => $class->name,
            'kind' => $kind,
            'abstract' => $kind === 'class' && $class->isAbstract(),
            'final' => $class->isFinal(),
            'parent' => $parent === false ? null : $parent->name,
            'interfaces' => $own,
            'file' => str_replace(UPSTREAM, 'UPSTREAM', (string) $class->getFileName()),
            'properties' => $properties,
            'methods' => $methods,
            'cases' => $kind === 'enum' ? array_map(typed_value(...), $class->name::cases()) : [],
            'attributes' => attributes($class->getAttributes()),
        ];
    }

    /** The PHP files of FIXTURES, sorted. */
    function fixture_files(): array
    {
        $files = [];
        foreach (FIXTURES as $fixture) {
            $path = UPSTREAM.'/tests/'.$fixture;
            if (is_file($path)) {
                $files[] = $path;
                continue;
            }
            $iterator = new RecursiveIteratorIterator(new RecursiveDirectoryIterator($path, FilesystemIterator::SKIP_DOTS));
            foreach ($iterator as $file) {
                if ($file->getExtension() === 'php') {
                    $files[] = $file->getPathname();
                }
            }
        }
        sort($files);

        return $files;
    }

    $files = fixture_files();
    foreach ($files as $file) {
        require_once $file;
    }

    $described = [];
    foreach ([...get_declared_classes(), ...get_declared_interfaces(), ...get_declared_traits()] as $name) {
        $class = new ReflectionClass($name);
        if (in_array($class->getFileName(), $files, true)) {
            $described[$name] = describe($class);
        }
    }
    ksort($described);

    // Parents and interfaces before the classes that use them.
    $ordered = [];
    $visit   = static function (string $name) use (&$visit, &$ordered, $described): void {
        if (isset($ordered[$name]) || ! isset($described[$name])) {
            return;
        }
        $class = new ReflectionClass($name);
        if ($class->getParentClass() !== false) {
            $visit($class->getParentClass()->name);
        }
        foreach ($class->getInterfaceNames() as $interface) {
            $visit($interface);
        }
        $ordered[$name] = $described[$name];
    };
    foreach (array_keys($described) as $name) {
        $visit($name);
    }

    $lines = array_map(
        static fn (array $class): string => json_encode($class, JSON_UNESCAPED_SLASHES | JSON_THROW_ON_ERROR),
        array_values($ordered),
    );
    echo '{"php": ', json_encode(PHP_VERSION), ', "classes": [', "\n", implode(",\n", $lines), "\n]}\n";
}

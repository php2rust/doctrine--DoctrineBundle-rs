<?php
// DoctrineExtension and DoctrineBundle on the messenger recorder's Composer
// install (oracle/messenger/composer.json: the oracle's packages with
// symfony/messenger and symfony/doctrine-messenger; scripts/record.sh
// messenger), as extension.php records them.
//
// Records:
// - "versions": the installed versions the tree asks Composer about;
// - "cases": [name, mode, debug, configs (lib/typed.php), outcome], as
//   extension.php writes them;
// - "classes": the classes the port names and their ancestors that only
//   load with symfony/messenger (a class, or an ancestor, in its files),
//   in the form of symfony_dependency_injection::recorded_classes;
// - "transport_classes": those that only load with
//   symfony/doctrine-messenger.
// The Rust tests add them to the classes of extension.json.
//
// Output: crates/doctrine-bundle/tests/data/messenger.json

ini_set('display_errors', 'stderr');
error_reporting(E_ALL & ~E_DEPRECATED & ~E_USER_DEPRECATED);
require '/oracle/vendor/autoload.php';
require __DIR__.'/lib/typed.php';
require __DIR__.'/lib/dump.php';
require __DIR__.'/lib/extension.php';

use Symfony\Component\Messenger\MessageBusInterface;

$url = ['url' => 'sqlite:///%kernel.project_dir%/var/data.db'];

// [mode, debug, configs]
$cases = [
    'messenger dbal' => ['load', false, [['dbal' => ['connections' => ['default' => ['password' => 'foo']]]]]],
    'messenger dbal url compiled' => ['compile', false, [['dbal' => $url]]],
    'messenger orm' => ['load', false, [['dbal' => $url, 'orm' => []]]],
    'messenger orm compiled' => ['compile', true, [['dbal' => $url, 'orm' => []]]],
];

// Whether the class, or one of its ancestors, is declared in a file of
// one of these packages.
$declaredIn = static function (\ReflectionClass $r, array $packages): bool {
    $classes = [$r];
    for ($parent = $r->getParentClass(); $parent; $parent = $parent->getParentClass()) {
        $classes[] = $parent;
    }
    foreach ([...$r->getInterfaceNames(), ...$r->getTraitNames()] as $ancestor) {
        $classes[] = new \ReflectionClass($ancestor);
    }
    foreach ($classes as $class) {
        foreach ($packages as $package) {
            if (str_starts_with((string) $class->getFileName(), "/oracle/vendor/$package/")) {
                return true;
            }
        }
    }

    return false;
};

$names = class_names([MessageBusInterface::class]);

echo json_encode([
    'versions' => versions(['doctrine/doctrine-bundle', 'symfony/doctrine-bridge', 'symfony/messenger', 'symfony/doctrine-messenger']),
    'cases' => $runCases($cases),
    'classes' => record_classes($names, static fn (\ReflectionClass $r): bool => $declaredIn($r, ['symfony/messenger']) && !$declaredIn($r, ['symfony/doctrine-messenger'])),
    'transport_classes' => record_classes($names, static fn (\ReflectionClass $r): bool => $declaredIn($r, ['symfony/doctrine-messenger'])),
], \JSON_UNESCAPED_SLASHES | \JSON_UNESCAPED_UNICODE | \JSON_THROW_ON_ERROR), "\n";

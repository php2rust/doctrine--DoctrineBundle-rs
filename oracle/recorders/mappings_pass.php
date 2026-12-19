<?php
// DoctrineOrmMappingsPass's factories with a real mapping
// (scripts/record.sh mappings-pass).
//
// The mapping files of upstream's fixture Article are in
// crates/doctrine-bundle/tests/data/mappings_pass (written DIR in the
// output). Each factory with a map gets it in both orders: directory =>
// namespace (its docblock) and namespace => directory (upstream's test).
//
// Records, per case: the addDriver() calls the pass adds to the chain
// driver's definition (the driver's class and arguments, the namespace),
// and what the chain driver service of the compiled container says of
// Article: its drivers' namespaces, getAllClassNames(), and the table and
// fields loadMetadataForClass() gives. A failure is ["throws", class,
// message].
//
// Output: crates/doctrine-bundle/tests/data/mappings_pass.json

ini_set('display_errors', 'stderr');
error_reporting(E_ALL & ~E_DEPRECATED & ~E_USER_DEPRECATED);
require '/oracle/vendor/autoload.php';
require '/work/upstream/doctrine/doctrine-bundle/tests/Repository/Fixtures/Article.php';

use Doctrine\Bundle\DoctrineBundle\DependencyInjection\Compiler\DoctrineOrmMappingsPass as Pass;
use Doctrine\Bundle\DoctrineBundle\Tests\Repository\Fixtures\Article;
use Doctrine\ORM\Mapping\ClassMetadata;
use Doctrine\Persistence\Mapping\Driver\MappingDriverChain;
use Doctrine\Persistence\Mapping\RuntimeReflectionService;
use Symfony\Component\DependencyInjection\ContainerBuilder;
use Symfony\Component\DependencyInjection\Definition;

const DIR = '/work/crates/doctrine-bundle/tests/data/mappings_pass';
const FIXTURES = 'Doctrine\Bundle\DoctrineBundle\Tests\Repository\Fixtures';

function plain(mixed $value): mixed
{
    return match (true) {
        $value instanceof Definition => [$value->getClass(), array_map(plain(...), $value->getArguments())],
        is_array($value) => array_map(
            static fn ($k, $v) => [is_string($k) ? str_replace(DIR, 'DIR', $k) : $k, plain($v)],
            array_keys($value),
            $value,
        ),
        is_string($value) => str_replace(DIR, 'DIR', $value),
        default => $value,
    };
}

function attempt(callable $call): mixed
{
    try {
        return $call();
    } catch (Throwable $e) {
        return ['throws', $e::class, str_replace(DIR, 'DIR', $e->getMessage())];
    }
}

function outcome(Pass $pass): array
{
    $container = new ContainerBuilder();
    $container->setParameter('doctrine.default_entity_manager', 'default');
    $chain = $container->register('doctrine.orm.default_metadata_driver', MappingDriverChain::class)->setPublic(true);
    $container->addCompilerPass($pass);
    $pass->process($container);
    $calls = array_map(
        static fn ($call) => [$call[0], plain($call[1][0]), plain($call[1][1])],
        $chain->getMethodCalls(),
    );
    $chain->setMethodCalls([]);
    $container->compile();
    $driver = fn () => $container->get('doctrine.orm.default_metadata_driver');

    return [
        'calls' => $calls,
        'namespaces' => attempt(fn () => array_map(plain(...), array_keys($driver()->getDrivers()))),
        'classes' => attempt(fn () => $driver()->getAllClassNames()),
        'metadata' => attempt(function () use ($driver) {
            $metadata = new ClassMetadata(Article::class);
            $metadata->initializeReflection(new RuntimeReflectionService());
            $driver()->loadMetadataForClass(Article::class, $metadata);

            return ['table' => $metadata->getTableName(), 'fields' => $metadata->getFieldNames()];
        }),
    ];
}

$cases = [];
foreach (['directory => namespace' => [DIR => FIXTURES], 'namespace => directory' => [FIXTURES => DIR]] as $order => $map) {
    $cases[] = ['xml', $order, outcome(Pass::createXmlMappingDriver($map))];
    $cases[] = ['php', $order, outcome(Pass::createPhpMappingDriver($map))];
}

echo json_encode(['cases' => $cases], JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_THROW_ON_ERROR), "\n";

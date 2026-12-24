<?php
// The second level cache of an entity manager of a booted kernel
// (scripts/record.sh second-level-cache): TestKernel of upstream's tests
// with an orm.second_level_cache of every kind of region, a logger of the
// application and the statistics logger. Two of the fixtures' entities
// are made cacheable, then saved, found, queried and removed.
//
// Records:
// - "regions": the class and the name of the region of each entity;
// - "lifetimes": the lifetime and lock lifetime of each region;
// - "loggers": the class of each logger of the chain;
// - "steps": after each step, what the data collector says of the cache
//   (getCacheCounts(), getCacheRegions()) and the counts of the
//   application's logger.
//
// Output: crates/doctrine-bundle/tests/data/second_level_cache.json

ini_set('display_errors', 'stderr');
error_reporting(E_ALL & ~E_DEPRECATED & ~E_USER_DEPRECATED);
require '/oracle/vendor/autoload.php';

use Doctrine\Bundle\DoctrineBundle\Tests\DependencyInjection\Fixtures\TestKernel;
use Doctrine\ORM\Cache\Logging\StatisticsCacheLogger;
use Doctrine\ORM\Cache\Region\DefaultRegion;
use Doctrine\ORM\Mapping\ClassMetadata;
use Doctrine\ORM\Tools\SchemaTool;
use Fixtures\Bundles\RepositoryServiceBundle\Entity\TestCustomClassRepoEntity;
use Fixtures\Bundles\RepositoryServiceBundle\Entity\TestDefaultRepoEntity;
use Symfony\Component\Cache\Adapter\ArrayAdapter;
use Symfony\Component\Config\Loader\LoaderInterface;
use Symfony\Component\DependencyInjection\ContainerBuilder;
use Symfony\Component\DependencyInjection\Reference;
use Symfony\Component\HttpFoundation\Request;
use Symfony\Component\HttpFoundation\Response;

const UPSTREAM = '/work/upstream/doctrine/doctrine-bundle';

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

$kernel = new class (true, '/tmp/doctrine-bundle-kernel') extends TestKernel {
    public function registerContainerConfiguration(LoaderInterface $loader): void
    {
        parent::registerContainerConfiguration($loader);

        $loader->load(static function (ContainerBuilder $container): void {
            $container->loadFromExtension('framework', ['profiler' => ['collect' => false]]);
            $container->register('app.pool', ArrayAdapter::class);
            $container->register('app.region', DefaultRegion::class)
                ->setArguments(['service_region', new Reference('app.pool'), 5]);
            $container->register('app.cache_logger', StatisticsCacheLogger::class)->setPublic(true);
            $container->loadFromExtension('doctrine', ['orm' => ['second_level_cache' => [
                'enabled' => true,
                'log_enabled' => true,
                'region_lifetime' => 100,
                'region_lock_lifetime' => 10,
                'region_cache_driver' => ['type' => 'pool', 'pool' => 'app.pool'],
                'regions' => [
                    'my_region' => ['lifetime' => 7, 'cache_driver' => ['type' => 'pool', 'pool' => 'app.pool']],
                    'my_lock' => ['type' => 'filelock', 'lock_lifetime' => 50, 'cache_driver' => ['type' => 'pool', 'pool' => 'app.pool']],
                    'service_region' => ['type' => 'service', 'service' => 'app.region'],
                ],
                'loggers' => ['app' => ['service' => 'app.cache_logger']],
            ]]]);
        });
    }
};
$kernel->boot();
$container = $kernel->getContainer();
$em = $container->get('doctrine.orm.default_entity_manager');
$collector = $container->get('profiler')->get('db');
$logger = $container->get('app.cache_logger');

$em->getClassMetadata(TestDefaultRepoEntity::class)
    ->enableCache(['usage' => ClassMetadata::CACHE_USAGE_READ_ONLY, 'region' => 'my_region']);
$em->getClassMetadata(TestCustomClassRepoEntity::class)
    ->enableCache(['usage' => ClassMetadata::CACHE_USAGE_READ_WRITE, 'region' => 'my_lock']);
(new SchemaTool($em))->createSchema([
    $em->getClassMetadata(TestDefaultRepoEntity::class),
    $em->getClassMetadata(TestCustomClassRepoEntity::class),
]);

$steps = [];
$step = static function (string $name) use (&$steps, $em, $collector, $logger): void {
    $em->clear();
    $collector->collect(new Request(), new Response());
    $steps[] = [
        $name,
        $collector->getCacheEnabled(),
        $collector->getCacheCounts(),
        array_map(static fn (array $regions): object => (object) $regions, $collector->getCacheRegions()),
        [$logger->getPutCount(), $logger->getHitCount(), $logger->getMissCount()],
    ];
};

$step('start');

$em->persist(new TestDefaultRepoEntity());
$em->persist(new TestDefaultRepoEntity());
$em->persist(new TestCustomClassRepoEntity());
$em->flush();
$step('flush');

$em->find(TestDefaultRepoEntity::class, 1);
$em->find(TestDefaultRepoEntity::class, 99);
$em->find(TestCustomClassRepoEntity::class, 1);
$step('find');

$dql = 'SELECT e FROM '.TestDefaultRepoEntity::class.' e';
$em->createQuery($dql)->setCacheable(true)->getResult();
$step('query');
$em->createQuery($dql)->setCacheable(true)->getResult();
$step('query again');
$em->createQuery($dql)->setCacheable(true)->setCacheRegion('service_region')->getResult();
$step('query in another region');

$em->remove($em->find(TestCustomClassRepoEntity::class, 1));
$em->flush();
$step('remove');

$em->find(TestCustomClassRepoEntity::class, 1);
$step('find removed');

$regions = [];
foreach ([TestDefaultRepoEntity::class, TestCustomClassRepoEntity::class] as $class) {
    $region = $em->getCache()->getEntityCacheRegion($class);
    $regions[$class] = [$region::class, $region->getName()];
}

$cache = $em->getConfiguration()->getSecondLevelCacheConfiguration();
$configuration = $cache->getRegionsConfiguration();
$lifetimes = [];
foreach (['my_region', 'my_lock', 'service_region', 'unknown'] as $name) {
    $lifetimes[$name] = [$configuration->getLifetime($name), $configuration->getLockLifetime($name)];
}

echo json_encode([
    'regions' => $regions,
    'lifetimes' => $lifetimes,
    'loggers' => array_map('get_class', $cache->getCacheLogger()->getLoggers()),
    'steps' => $steps,
], JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_THROW_ON_ERROR), "\n";

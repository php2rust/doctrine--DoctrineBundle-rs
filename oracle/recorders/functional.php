<?php
// The kernels that need symfony/expression-language or fixtures of their
// own (scripts/record.sh functional, on the install of
// oracle/functional/composer.json):
// - tests/ArgumentResolver/Fixtures/EntityValueResolverFunctionalKernel.php,
//   booted and asked for the three routes, as
//   EntityValueResolverFunctionalTest does;
// - TestKernel with framework.test, as ContainerTest::
//   testEntityValueResolverExpressionLanguageUsesTheSystemCache boots it;
// - RegisterDbalTypePassTestKernel, as RegisterDbalTypePassTest's
//   testCustomTypeIsAvailableForOrmEntityMapping and
//   testCustomTypeIsUsableForOrmPersistence use it. Its file declares a
//   PHPUnit test case: TestCase is an empty class here, and the test case
//   is left out of the classes.
//
// Records "versions", "dev", "platform", "classes" as kernel.php does, and
// "responses": the status and the body of each response.
//
// Paths are written from ROOT as in kernel.php.
//
// Output: crates/doctrine-bundle/tests/data/functional.json

namespace PHPUnit\Framework {
    abstract class TestCase
    {
    }
}

namespace {

ini_set('display_errors', 'stderr');
error_reporting(E_ALL & ~E_DEPRECATED & ~E_USER_DEPRECATED);
require '/oracle/vendor/autoload.php';
require __DIR__.'/lib/declared_classes.php';

use Composer\InstalledVersions;
use Doctrine\Bundle\DoctrineBundle\Tests\ArgumentResolver\Fixtures\EntityValueResolverFunctionalKernel;
use Doctrine\Bundle\DoctrineBundle\Tests\ArgumentResolver\Fixtures\Post;
use Doctrine\Bundle\DoctrineBundle\Tests\DependencyInjection\Compiler\RegisterDbalTypePassTestKernel;
use Doctrine\Bundle\DoctrineBundle\Tests\DependencyInjection\Fixtures\MoneyEntity;
use Doctrine\Bundle\DoctrineBundle\Tests\DependencyInjection\Fixtures\TestKernel;
use Doctrine\ORM\Tools\SchemaTool;
use PHPUnit\Framework\TestCase;
use Symfony\Component\Config\Loader\LoaderInterface;
use Symfony\Component\DependencyInjection\ContainerBuilder;
use Symfony\Component\HttpFoundation\Request;

const UPSTREAM = '/work/upstream/doctrine/doctrine-bundle';
const KERNEL_DIR = '/tmp/doctrine-bundle-kernel';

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

$root = static fn (string $s): string => str_replace(
    ['/oracle/vendor', UPSTREAM, KERNEL_DIR],
    ['ROOT/vendor', 'ROOT/project', 'ROOT/kernel'],
    $s,
);

$responses = [];

// EntityValueResolverFunctionalTest
$kernel = new EntityValueResolverFunctionalKernel();
$kernel->boot();
$em = $kernel->getContainer()->get('doctrine.orm.default_entity_manager');
$em->getConnection()->executeStatement('CREATE TABLE posts (id INTEGER NOT NULL, title VARCHAR(255) NOT NULL, PRIMARY KEY(id))');
$em->persist(new Post('Another post'));
$em->persist(new Post('Hello world'));
$em->flush();
$em->clear();
foreach (['/posts/2', '/posts/tagged', '/service-argument'] as $path) {
    $response = $kernel->handle(Request::create($path, 'GET'));
    $responses[$path] = [$response->getStatusCode(), $response->getContent()];
}
$kernel->shutdown();
restore_exception_handler();

// ContainerTest::testEntityValueResolverExpressionLanguageUsesTheSystemCache()
$kernel = new class (false, KERNEL_DIR) extends TestKernel {
    public function registerContainerConfiguration(LoaderInterface $loader): void
    {
        parent::registerContainerConfiguration($loader);

        $loader->load(static function (ContainerBuilder $container): void {
            $container->loadFromExtension('framework', ['test' => true]);
        });
    }
};
$kernel->boot();
$kernel->getContainer()->get('test.service_container')->get('doctrine.orm.entity_value_resolver.expression_language');
$kernel->shutdown();
restore_exception_handler();

// RegisterDbalTypePassTest
require_once UPSTREAM.'/tests/DependencyInjection/Compiler/RegisterDbalTypePassTest.php';
$kernel = new RegisterDbalTypePassTestKernel();
$kernel->boot();
$em = $kernel->getContainer()->get('doctrine.orm.default_entity_manager');
@unlink($em->getConnection()->getParams()['path'] ?? '');
(new SchemaTool($em))->createSchema([$em->getClassMetadata(MoneyEntity::class)]);
$entity         = new MoneyEntity();
$entity->amount = '12.34';
$em->persist($entity);
$em->flush();
$em->clear();
$em->find(MoneyEntity::class, 1);
$kernel->shutdown();
restore_exception_handler();

$versions = [];
$dev = [];
foreach (InstalledVersions::getAllRawData() as $data) {
    foreach ($data['versions'] as $packageName => $package) {
        $versions[$packageName] = $package['version'] ?? null;
        if ($package['dev_requirement'] ?? false) {
            $dev[] = $packageName;
        }
    }
}
ksort($versions);
sort($dev);

$ciphers = [];
foreach (get_defined_constants() as $constant => $value) {
    if (str_starts_with($constant, 'OPENSSL_CIPHER_')) {
        $ciphers[$constant] = $value;
    }
}
$platform = ['extensions' => get_loaded_extensions(), 'openssl_ciphers' => $ciphers];

$json = static fn (mixed $value): string => json_encode($value, JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_THROW_ON_ERROR);
echo '{"versions": ', $json($versions), ",\n", '"dev": ', $json($dev), ",\n", '"platform": ', $json($platform), ",\n", '"responses": ', $json($responses), ",\n", '"classes": [', "\n";
$classes = array_filter(
    declared_classes($root),
    static fn (array $class): bool => $class['name'] !== TestCase::class && ! is_subclass_of($class['name'], TestCase::class),
);
echo implode(",\n", array_map($json, $classes)), "\n]}\n";
}

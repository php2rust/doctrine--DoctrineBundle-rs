<?php
// The containers upstream's functional tests build, on the oracle's
// Composer install (scripts/record.sh kernel): tests/DependencyInjection/
// Fixtures/TestKernel.php booted as RegistryTest, ContainerTest,
// BundleTest and DoctrineExtractorTest boot it (with its project
// directory under /tmp), and the
// containers CacheSchemaSubscriberTest, LockStoreSchemaListenerTest,
// IdGeneratorPassTest and ServiceRepositoryTest compile
// (FrameworkExtension and DoctrineExtension loaded into a
// ContainerBuilder). The install has no symfony/lock: the lock store case
// of LockStoreSchemaListenerTest is not built.
//
// Records:
// - "versions": vendor/composer/installed.php's versions (package name to
//   normalized version, null for a package only provided or replaced)
//   and "dev": the packages only the root's require-dev reaches;
// - "platform": what FrameworkExtension asks of PHP: the loaded
//   extensions;
// - "classes": every class PHP declared once the containers were
//   compiled (lib/declared_classes.php).
//
// Paths are written from ROOT: the vendor directory is ROOT/vendor,
// upstream's package ROOT/project and the kernel's project directory
// ROOT/kernel.
//
// Output: crates/doctrine-bundle/tests/data/kernel.json

ini_set('display_errors', 'stderr');
error_reporting(E_ALL & ~E_DEPRECATED & ~E_USER_DEPRECATED);
require '/oracle/vendor/autoload.php';
require __DIR__.'/lib/declared_classes.php';

use Composer\InstalledVersions;
use Doctrine\Bundle\DoctrineBundle\DependencyInjection\Compiler\CacheSchemaSubscriberPass;
use Doctrine\Bundle\DoctrineBundle\DependencyInjection\Compiler\IdGeneratorPass;
use Doctrine\Bundle\DoctrineBundle\DependencyInjection\Compiler\RegisterDbalTypePass;
use Doctrine\Bundle\DoctrineBundle\DependencyInjection\Compiler\ServiceRepositoryCompilerPass;
use Doctrine\Bundle\DoctrineBundle\DependencyInjection\DoctrineExtension;
use Doctrine\Bundle\DoctrineBundle\Tests\DependencyInjection\Fixtures\CustomClassMetadataFactory;
use Doctrine\Bundle\DoctrineBundle\Tests\DependencyInjection\Fixtures\CustomIdGenerator;
use Doctrine\Bundle\DoctrineBundle\Tests\DependencyInjection\Fixtures\TestEntityManagerDecorator;
use Doctrine\Bundle\DoctrineBundle\Tests\DependencyInjection\Fixtures\TestKernel;
use Doctrine\Bundle\DoctrineBundle\Tests\PropertyInfo\Fixtures\AliasClassMetadataFactory;
use Doctrine\Bundle\DoctrineBundle\Tests\PropertyInfo\Fixtures\TestEmbeddable;
use Fixtures\Bundles\AttributesBundle\AttributesBundle;
use Fixtures\Bundles\RepositoryServiceBundle\Entity\TestDefaultRepoEntity;
use Fixtures\Bundles\RepositoryServiceBundle\Repository\TestCustomServiceRepoRepository;
use Fixtures\Bundles\RepositoryServiceBundle\RepositoryServiceBundle;
use Symfony\Bundle\FrameworkBundle\DependencyInjection\FrameworkExtension;
use Symfony\Component\Cache\CacheBundle;
use Symfony\Component\Config\Loader\LoaderInterface;
use Symfony\Component\DependencyInjection\Alias;
use Symfony\Component\DependencyInjection\Compiler\PassConfig;
use Symfony\Component\DependencyInjection\ContainerBuilder;
use Symfony\Component\DependencyInjection\ParameterBag\ParameterBag;
use Symfony\Component\DependencyInjection\Reference;
use Symfony\Component\Security\Core\User\UserInterface;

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

/** A TestKernel with more configuration (RegistryTest::bootKernel()). */
function kernel_with(array $orm, string $dir): TestKernel
{
    return new class ($orm, $dir) extends TestKernel {
        public function __construct(private array $orm, string $dir)
        {
            parent::__construct(true, $dir);
        }

        public function registerContainerConfiguration(LoaderInterface $loader): void
        {
            parent::registerContainerConfiguration($loader);

            $loader->load(function (ContainerBuilder $container): void {
                $container->loadFromExtension('doctrine', ['orm' => $this->orm]);
            });
        }
    };
}

$kernels = [
    new TestKernel(true, KERNEL_DIR),
    kernel_with([
        'entity_managers' => [
            'other' => [
                'mappings' => [
                    'AttributesBundle' => [
                        'type' => 'attribute',
                        'dir' => UPSTREAM.'/tests/DependencyInjection/Fixtures/Bundles/AttributesBundle/Entity',
                        'prefix' => 'Fixtures\Bundles\AttributesBundle\Entity',
                    ],
                    'RepositoryServiceBundle' => [
                        'type' => 'attribute',
                        'dir' => UPSTREAM.'/tests/DependencyInjection/Fixtures/Bundles/RepositoryServiceBundle/Entity',
                        'prefix' => 'Fixtures\Bundles\RepositoryServiceBundle\Entity',
                    ],
                ],
            ],
        ],
    ], KERNEL_DIR.'/several'),
    kernel_with(['class_metadata_factory_name' => CustomClassMetadataFactory::class], KERNEL_DIR.'/factory'),
    new class (true, KERNEL_DIR.'/decorated') extends TestKernel {
        public function registerContainerConfiguration(LoaderInterface $loader): void
        {
            parent::registerContainerConfiguration($loader);

            $loader->load(static function (ContainerBuilder $container): void {
                $container->register(TestEntityManagerDecorator::class, TestEntityManagerDecorator::class)
                    ->setDecoratedService('doctrine.orm.default_entity_manager')
                    ->setArguments([new Reference('.inner')]);
            });
        }
    },
];
foreach ($kernels as $kernel) {
    $kernel->boot();
    $registry = $kernel->getContainer()->get('doctrine');
    $registry->getManagerForClass(\stdClass::class);
    $registry->reset();
    $kernel->shutdown();
    restore_exception_handler();
}
// DoctrineExtractorTest::testClassesTheEntityManagerResolves: the
// entity manager of each kernel resolves the class (as the extractor asks
// it for the class's metadata).
$extractorKernels = [
    'resolve' => [['resolve_target_entities' => [UserInterface::class => TestDefaultRepoEntity::class]], UserInterface::class],
    'alias' => [['class_metadata_factory_name' => AliasClassMetadataFactory::class], \stdClass::class],
    'embeddable' => [[
        'mappings' => [
            'PropertyInfo' => [
                'type' => 'attribute',
                'dir' => UPSTREAM.'/tests/PropertyInfo/Fixtures',
                'prefix' => 'Doctrine\\Bundle\\DoctrineBundle\\Tests\\PropertyInfo\\Fixtures',
            ],
        ],
    ], TestEmbeddable::class],
];
foreach ($extractorKernels as $dir => [$orm, $class]) {
    $kernel = kernel_with($orm, KERNEL_DIR.'/'.$dir);
    $kernel->boot();
    $kernel->getContainer()->get('doctrine')->getManager()->getClassMetadata($class);
    $kernel->shutdown();
    restore_exception_handler();
}

/** The parameters of the containers the tests build. */
function parameters(array $bundles): array
{
    return [
        'kernel.debug' => false,
        'kernel.bundles' => $bundles,
        'kernel.cache_dir' => sys_get_temp_dir(),
        'kernel.build_dir' => sys_get_temp_dir(),
        'kernel.share_dir' => sys_get_temp_dir(),
        'kernel.environment' => 'test',
        'kernel.runtime_environment' => '%%env(default:kernel.environment:APP_RUNTIME_ENV)%%',
        'kernel.runtime_mode.web' => false,
        'kernel.root_dir' => UPSTREAM.'/tests/../../../../',
        'kernel.project_dir' => UPSTREAM.'/tests/../../../../',
        'kernel.bundles_metadata' => [],
        'kernel.charset' => 'UTF-8',
        'kernel.container_class' => ContainerBuilder::class,
        'kernel.secret' => 'test',
        'container.build_id' => uniqid(),
        'env(base64:default::SYMFONY_DECRYPTION_SECRET)' => 'foo',
        'env(bool:default::SYMFONY_TRUST_X_SENDFILE_TYPE_HEADER)' => '',
        'env(default::SYMFONY_TRUSTED_HOSTS)' => '',
        'env(default::SYMFONY_TRUSTED_PROXIES)' => '',
        'env(default::SYMFONY_TRUSTED_HEADERS)' => '',
        'debug.file_link_format' => null,
    ];
}

/** CacheBundle, FrameworkExtension and DoctrineExtension loaded, the first and the last with these configs. */
function extensions(array $bundles, array $doctrine, array $cache = []): ContainerBuilder
{
    $container = new ContainerBuilder(new ParameterBag(parameters($bundles)));
    (new CacheBundle())->getContainerExtension()?->load($cache, $container);
    $extension = new FrameworkExtension();
    $container->registerExtension($extension);
    $extension->load(['framework' => ['http_method_override' => false, 'php_errors' => ['log' => true], 'handle_all_throwables' => true]], $container);
    $extension = new DoctrineExtension();
    $container->registerExtension($extension);
    $extension->load([$doctrine], $container);

    return $container;
}

$sqlite = ['driver' => 'pdo_sqlite', 'charset' => 'UTF8', 'schema_manager_factory' => 'doctrine.dbal.default_schema_manager_factory'];

// CacheSchemaSubscriberTest
$container = extensions([], ['dbal' => [], 'orm' => []], [['pools' => ['my_cache_adapter' => ['adapter' => 'cache.adapter.doctrine_dbal']]]]);
$container->setAlias('test_subscriber_alias', new Alias('doctrine.orm.listeners.doctrine_dbal_cache_adapter_schema_listener', true));
$container->register('uses_my_cache_adapter', 'stdClass')->addArgument(new Reference('my_cache_adapter'))->setPublic(true);
$container->addCompilerPass(new CacheSchemaSubscriberPass(), PassConfig::TYPE_BEFORE_REMOVING, -10);
$container->compile();

// LockStoreSchemaListenerTest, without a lock store
$container = extensions([], ['dbal' => [], 'orm' => []]);
$container->setAlias('test_subscriber_lock_alias', new Alias('doctrine.orm.listeners.lock_store_schema_listener', true));
$container->compile();

// IdGeneratorPassTest
$container = extensions(['AttributesBundle' => AttributesBundle::class], ['dbal' => $sqlite, 'orm' => ['mappings' => ['AttributesBundle' => [
    'type' => 'attribute',
    'dir' => UPSTREAM.'/tests/DependencyInjection/Compiler/../Fixtures/Bundles/AttributesBundle/Entity',
    'prefix' => 'Fixtures\Bundles\AttributesBundle\Entity',
]]]]);
$container->register('my_id_generator', CustomIdGenerator::class)->setAutoconfigured(true);
$container->addCompilerPass(new IdGeneratorPass());
$container->addCompilerPass(new RegisterDbalTypePass(), PassConfig::TYPE_BEFORE_OPTIMIZATION, -10);
$container->compile();
$container->get('doctrine.orm.default_entity_manager')->getClassMetadata(Fixtures\Bundles\AttributesBundle\Entity\TestCustomIdGeneratorEntity::class);

// ServiceRepositoryTest
$container = extensions(['RepositoryServiceBundle' => RepositoryServiceBundle::class], ['dbal' => $sqlite, 'orm' => ['mappings' => ['RepositoryServiceBundle' => [
    'type' => 'attribute',
    'dir' => UPSTREAM.'/tests/DependencyInjection/Fixtures/Bundles/RepositoryServiceBundle/Entity',
    'prefix' => 'Fixtures\Bundles\RepositoryServiceBundle\Entity',
]]]]);
$def = $container->register(TestCustomServiceRepoRepository::class, TestCustomServiceRepoRepository::class)->setPublic(false);
$container->setAlias('test_alias__'.TestCustomServiceRepoRepository::class, new Alias(TestCustomServiceRepoRepository::class, true));
$def->setAutowired(true);
$def->setAutoconfigured(true);
$container->addCompilerPass(new ServiceRepositoryCompilerPass());
$container->addCompilerPass(new RegisterDbalTypePass(), PassConfig::TYPE_BEFORE_OPTIMIZATION, -10);
$container->compile();
$em = $container->get('doctrine.orm.default_entity_manager');
foreach (['TestCustomClassRepoEntity', 'TestDefaultRepoEntity', 'TestCustomServiceRepoEntity'] as $entity) {
    $em->getRepository('Fixtures\Bundles\RepositoryServiceBundle\Entity\\'.$entity)->createQueryBuilder('tc');
}

// RegisterDbalTypePassTest and the tests of the bridge's services: with
// symfony/clock, RegisterDatePointTypePass chains the mappers.
class_exists(Doctrine\ORM\Mapping\ChainTypedFieldMapper::class);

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

$platform = ['extensions' => get_loaded_extensions()];

$json = static fn (mixed $value): string => json_encode($value, JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_THROW_ON_ERROR);
echo '{"versions": ', $json($versions), ",\n", '"dev": ', $json($dev), ",\n", '"platform": ', $json($platform), ",\n", '"classes": [', "\n";
echo implode(",\n", array_map($json, declared_classes($root))), "\n]}\n";

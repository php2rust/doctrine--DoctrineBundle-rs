# DoctrineBundle

Private workspace crate: a port of `doctrine/doctrine-bundle` 3.4.2 (`46774077`), the
version symfony/ux-live-component's test kernel installs. MIT; DoctrineBundle source
and tests copyright Fabien Potencier, Doctrine Project. Unofficial, not affiliated
with or endorsed by the Doctrine or Symfony projects.

Each PHP file ported adds a row here; nothing outside this table is
claimed. The bundle wires Doctrine's classes into the container by name;
`class_exists()`, `interface_exists()` and `method_exists()` look in the
container's class registry (what the application has installed).

The recorded vectors come from PHP 8.4.27 on a Composer install of
`oracle/composer.json` (`scripts/record.sh configuration`,
`tests/data/configuration.json`; `scripts/record.sh extension`,
`tests/data/extension.json`). The extension tests run on the class
metadata that recorder takes from PHP's reflection of the classes the port
names, on an install with symfony/form, validator, property-info and
security-core (as the ux test kernel) and without symfony/messenger.

The service files `config/dbal.php`, `config/middlewares.php` and
`config/orm.php` are embedded under `vendor://doctrine/doctrine-bundle/config`
with their Rust ports, which the `PhpFileLoader` that loads them runs
(`config::php_files()`).

| Contract | Source | Evidence |
|---|---|---|
| The `doctrine` tree: every `dbal` and `orm` option with upstream's defaults, normalizations, XML plural names, validation rules and messages; `YamlReferenceDumper`'s and `XmlReferenceDumper`'s reference of it | `src/DependencyInjection/Configuration.php` | recorded cases and both reference dumps (debug and not) |
| `DoctrineExtension::load()`: `config/dbal.php`, `config/middlewares.php` and `config/orm.php` loaded; connections (URL or parameters, replicas, options renamed as upstream, DSN scheme map, types, schema filters, logging, profiling, backtraces, idle connection TTL), entity managers (configuration, mapping drivers for attribute, XML, PHP and static PHP mappings with upstream's directory checks, auto-mapping, entity auto-discovery, naming and quote strategies, filters, DQL functions, hydrators, resolve target entities, metadata/query/result cache drivers, second-level cache with regions and loggers, entity listeners, repository factory, typed field mapper), autoconfiguration of the bundle's attributes; upstream's messages and exception classes | `src/DependencyInjection/DoctrineExtension.php`, `config/dbal.php`, `config/middlewares.php`, `config/orm.php` | 24 recorded containers or exceptions (`load()` alone and with `DoctrineBundle::build()` and `compile()`), including the ux test kernel's configuration |
| The compiler passes (`CacheSchemaSubscriberPass`, `DbalSchemaFilterPass`, `DecoratedEntityManagersPass`, `EntityAutoDiscoveryPass`, `EntityListenerPass`, `EntityValueResolverExpressionLanguageProviderPass`, `IdGeneratorPass`, `MiddlewaresPass`, `RegisterDbalTypePass` (types registered in the configuration), `RemoveLoggingMiddlewarePass`, `RemoveProfilerControllerPass`, `ServiceRepositoryCompilerPass`), and `DoctrineOrmMappingsPass` with its XML, PHP, attribute and static PHP factories (bool `$enableXsdValidation` only: the deprecated alias map is not ported) | `src/DependencyInjection/Compiler/*.php` | the compiled recorded containers; DecoratedEntityManagersPassTest 9 of 9, DoctrineOrmMappingsPassTest 4 of 5, EntityAutoDiscoveryPassTest 3 of 3, EntityListenerPassTest 2 of 2, EntityValueResolverExpressionLanguageProviderPassTest 5 of 5, MiddlewarePassTest 12 of 12, RegisterDbalTypePassTest 4 of 33 (the rest need DBAL 4.6's type provider, the bridge's date point types or a booted kernel), RemoveLoggingMiddlewarePassTest 2 of 2 |
| `DoctrineBundle::build()`: the passes in upstream's order and types, with the bridge's `RegisterEventListenersAndSubscribersPass`, `DoctrineValidationPass`, `RegisterUidTypePass` and `RegisterDatePointTypePass` (when its class is installed); the extension is `DoctrineExtension` | `src/DoctrineBundle.php` | the compiled recorded containers |
| Run-time service constructors adopted by `DoctrineBundle::build()` (`services`, `twig`): `Registry` (managers and connections from the container, `reset()`, `getManagerForClass()`), `ConnectionFactory` with the DBAL `Configuration` and middlewares, the ORM `Configuration` setters, attribute and simplified XML mapping drivers in a driver chain, `ArrayAdapter` caches, naming and quote strategies, `EntityManager` with `ManagerConfigurator`, `ContainerAwareEventManager` listeners, the bridge's `DoctrineInitializer`, `DoctrineLoader`, `DoctrineExtractor`, `EntityValueResolver`, `EntityType` (with `reset()`), `DoctrineOrmTypeGuesser`, and the twig `DoctrineExtension`; the bridge's entity property writer is registered (Rust only: entities keep their own properties) | `config/dbal.php`, `config/orm.php`, `src/Registry.php`, `src/ConnectionFactory.php`, `src/ManagerConfigurator.php`, `src/Twig/DoctrineExtension.php` | the symfony/ux live-component test kernel (php2rust/symfony--ux-rs), which boots this bundle and runs its Doctrine tests |
| `ConnectionFactory::initializeTypes()`: the types the container builds (`$types`) are registered as instances in the DBAL type registry (the DBAL port has no type provider), but the bridge's date point types, which symfony-rs does not port; MySQL's default charset and collation, the charset of a URL, `dbname_suffix` (replicas included) without resolving the platform | `src/ConnectionFactory.php` | ConnectionFactoryTest 7 of 10 (2 n/a: they need DBAL 4.6's type provider; `testDefaultCharsetNonMySql` needs a `wrapperClass` subclass of `Connection`, which the DBAL port cannot have) |
| `Registry` over a plain container: default names, connections and managers by name, the unknown-name errors | `src/Registry.php` | RegistryTest 10 of 16 (the rest boot `TestKernel`) |
| `ContainerEntityListenerResolver` (`EntityListenerServiceResolver`): listeners registered as objects or as services of a PSR-11 container, resolved or created by class, cleared; upstream's messages | `src/Mapping/ContainerEntityListenerResolver.php`, `src/Mapping/EntityListenerServiceResolver.php` | ContainerEntityListenerResolverTest 7 of 7 |
| `ContainerRepositoryFactory`: a custom repository class that is a service of the container (a `ServiceEntityRepository`, or an ORM `EntityRepository` as a `RepositoryObject`) is that service; upstream's messages for a service that is not an `EntityRepository`, for a `ServiceEntityRepositoryInterface` class without its service and for a repository class that does not exist; other repositories are made once per entity manager and entity | `src/Repository/ContainerRepositoryFactory.php` | ContainerRepositoryFactoryTest 7 of 7 |
| `IdleConnectionMiddleware` wraps the driver in the bridge's `IdleConnection\Driver` | `src/Middleware/IdleConnectionMiddleware.php` | IdleConnectionMiddlewareTest 1 of 1 |
| `ServiceEntityRepository` (and `ServiceEntityRepositoryInterface`): the entity manager of the class from the registry when a method first needs it (upstream's `LogicException` when there is none), the `EntityRepository` methods forwarded; `find($id, null)` triggers the deprecation `https://github.com/doctrine/DoctrineBundle/pull/2284` (the bundle's `deprecations` module counts doctrine/deprecations' deprecations) and lets the ORM apply its default lock mode. Rust: the resolved repository is an `EntityRepository` of the repository's own class | `src/Repository/ServiceEntityRepository.php`, `src/Repository/ServiceEntityRepositoryInterface.php` | ServiceEntityRepositoryTest 4 of 4 (the fixture entity recorded: `scripts/record.sh orm-fixtures`) |
| `RegexSchemaAssetFilter` (an invalid pattern matches nothing) and `SchemaAssetsFilterManager` | `src/Dbal/RegexSchemaAssetFilter.php`, `src/Dbal/SchemaAssetsFilterManager.php` | RegexSchemaAssetFilterTest 1 of 1, SchemaAssetsFilterManagerTest 1 of 1 |
| The twig `DoctrineExtension`: `doctrine_prettify_sql`, `doctrine_format_sql`, `doctrine_replace_query_parameters`, parameter escaping | `src/Twig/DoctrineExtension.php` | DoctrineExtensionTest (Twig) 14 of 14 |

Not ported yet: `DoctrineBundle::boot()`/`shutdown()`, the security `entity`
user provider (`EntityFactory`), `config/messenger.php` (an application
with symfony/messenger installed gets an error) and the commands. The upstream PHPUnit tests are listed in
`parity/doctrine/doctrine-bundle.tsv`.

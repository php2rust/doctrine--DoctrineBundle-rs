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
| `DoctrineExtension::load()`: `config/dbal.php`, `config/middlewares.php` and `config/orm.php` loaded; connections (URL or parameters, replicas, options renamed as upstream, DSN scheme map, types, schema filters, logging, profiling, backtraces, idle connection TTL), entity managers (configuration, mapping drivers for attribute, XML, PHP and static PHP mappings with upstream's directory checks, auto-mapping, entity auto-discovery, naming and quote strategies, filters, DQL functions, hydrators, resolve target entities, metadata/query/result cache drivers, second-level cache with regions and loggers, entity listeners, repository factory, typed field mapper), autoconfiguration of the bundle's attributes; upstream's messages and exception classes | `src/DependencyInjection/DoctrineExtension.php`, `config/dbal.php`, `config/middlewares.php`, `config/orm.php` | 24 recorded containers or exceptions (`load()` alone and with `DoctrineBundle::build()` and `compile()`), including the ux test kernel's configuration; DoctrineExtensionTest 41 of 44 (3 pending: symfony/messenger is not installed, PHP skips them too) and YamlDoctrineExtensionTest 42 of 49 (AbstractDoctrineExtensionTestCase on the YAML fixtures; 7 pending: run-time services not ported, or PHP skips them on DBAL 4.5.0); XmlDoctrineExtensionTest is pending, as symfony/dependency-injection 8 has no `XmlFileLoader` |
| The compiler passes (`CacheSchemaSubscriberPass`, `DbalSchemaFilterPass`, `DecoratedEntityManagersPass`, `EntityAutoDiscoveryPass`, `EntityListenerPass`, `EntityValueResolverExpressionLanguageProviderPass`, `IdGeneratorPass`, `MiddlewaresPass`, `RegisterDbalTypePass` (types registered in the configuration), `RemoveLoggingMiddlewarePass`, `RemoveProfilerControllerPass`, `ServiceRepositoryCompilerPass`) | `src/DependencyInjection/Compiler/*.php` | the compiled recorded containers |
| `DoctrineBundle::build()`: the passes in upstream's order and types, with the bridge's `RegisterEventListenersAndSubscribersPass`, `DoctrineValidationPass`, `RegisterUidTypePass` and `RegisterDatePointTypePass` (when its class is installed); the extension is `DoctrineExtension` | `src/DoctrineBundle.php` | the compiled recorded containers |
| Run-time service constructors adopted by `DoctrineBundle::build()` (`services`, `twig`): `Registry` (managers and connections from the container, `reset()`, `getManagerForClass()`), `ConnectionFactory` with the DBAL `Configuration` and middlewares, the ORM `Configuration` setters, attribute and simplified XML mapping drivers in a driver chain, `ArrayAdapter` caches, naming and quote strategies, `EntityManager` with `ManagerConfigurator`, `ContainerAwareEventManager` listeners, the bridge's `DoctrineInitializer`, `DoctrineLoader`, `DoctrineExtractor`, `EntityValueResolver`, `EntityType` (with `reset()`), `DoctrineOrmTypeGuesser`, and the twig `DoctrineExtension`; the bridge's entity property writer is registered (Rust only: entities keep their own properties) | `config/dbal.php`, `config/orm.php`, `src/Registry.php`, `src/ConnectionFactory.php`, `src/ManagerConfigurator.php`, `src/Twig/DoctrineExtension.php` | the symfony/ux live-component test kernel (php2rust/symfony--ux-rs), which boots this bundle and runs its Doctrine tests |
| `ConnectionFactory::initializeTypes()`: the types the container builds (`$types`) are registered as instances in the DBAL type registry (the DBAL port has no type provider), but the bridge's date point types, which symfony-rs does not port | `src/ConnectionFactory.php` | ConnectionFactoryTest 1 of 3 (2 n/a: they need DBAL 4.6's type provider) |

Not ported yet: `DoctrineBundle::boot()`/`shutdown()`, the repositories, the security `entity`
user provider (`EntityFactory`), `config/messenger.php` (an application
with symfony/messenger installed gets an error), `DoctrineOrmMappingsPass`
and the commands. The upstream PHPUnit tests are listed in
`parity/doctrine/doctrine-bundle.tsv`.

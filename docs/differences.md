# Differences from PHP

This is the complete list of the known differences between `php2rs-doctrine-bundle` and
`doctrine/doctrine-bundle` 3.4.2. Each one has its reason, and the test that fixes the behaviour
of the port. "Types" in the last column means that the compiler enforces it.

Review: tests and source compared with the PHP source on 2026-12-24
(`parity/ported-test-audit.tsv`). Approved by the owner on 2026-12-25.

| No. | In PHP | In this port | Reason | Test |
|---|---|---|---|---|
| 1 | A service is made with `new $class()` of any class that can be autoloaded | The constructors of the classes the bundle uses are registered (`services`); an application registers those of its own classes | Rust cannot make an object from a class name | `container_test.rs`, `application_classes_test.rs` |
| 2 | `class_exists()`, `interface_exists()` and `method_exists()` look at the installed PHP packages | They look in the class registry of the container | A Rust program has no list of installed classes; the converter writes the registry | `doctrine_extension_test.rs`, `register_dbal_type_pass_test.rs` |
| 3 | Attributes such as `#[AsEntityListener]` are read with reflection | They are read from the metadata of the class (`from_attribute()`) | Rust keeps no attributes at run time | `attribute_recorded.rs` |
| 4 | Every service of the bundle is there when its package is installed | The parts for messenger, lock, session, security and the profiler are Cargo features | A program compiles only what it uses | `messenger_test.rs`, `security_test.rs`, `schema_listeners_test.rs` |
| 5 | A custom repository class inherits `ServiceEntityRepository` | The repository holds an `EntityRepository` that knows the class name; its methods are registered | Rust has no class inheritance | `service_entity_repository_test.rs`, `container_repository_factory_test.rs` |
| 6 | The data collector and the commands inherit the classes of Symfony | They hold the object of the parent class and forward to it | Same reason | `doctrine_data_collector_test.rs`, `create_database_doctrine_test.rs` |
| 7 | A `wrapperClass` is any subclass of `Connection` | The class is registered with the DBAL port | Same reason | `connection_factory_test.rs` |
| 8 | The backtrace of a query has PHP files, classes and calls | It has the functions of the Rust stack, without `type`; a class name needs debug information of the program | The program has no PHP stack | `backtrace_debug_data_holder_test.rs` |
| 9 | The collector gives the file and line of each entity class | `file` and `line` are `false`, as for a class of PHP itself | A class has no source file here | `doctrine_data_collector_test.rs` |
| 10 | The metadata cache is written to a PHP file when the cache is warmed | The file is written without metadata, and `PhpArrayAdapter` reads its fallback pool. The metadata are loaded when they are first used | The metadata are Rust objects, which a PHP file cannot hold | `doctrine_metadata_cache_warmer_test.rs` |
| 11 | The parsed expressions of `#[MapEntity]` are kept in a cache pool | They are kept in memory | They are Rust objects | `expression_language_recorded.rs` |
| 12 | A schema filter gets the name or the asset object, and may throw | It gets the name. When it throws or cannot be called, the asset is left out | The filters of the DBAL port take a name and give true or false | `schema_assets_filter_manager_test.rs` |
| 13 | The database commands run their queries at once | They wait for the asynchronous DBAL on the thread of the command | A console command is a synchronous function | `create_database_doctrine_test.rs`, `drop_database_doctrine_test.rs` |
| 14 | The factories of `DoctrineOrmMappingsPass` take a deprecated map of aliases | They do not have this argument | It is deprecated and has no effect with ORM 3 | Types |
| 15 | `Mapping\ClassMetadataFactory` asserts that the generator is an `AbstractIdGenerator` | Not checked | Assertions are off, as in PHP in production | No test |
| 16 | `shutdown()` leaves closing the connections to the container from Symfony 8.2 | It always closes them itself | The Symfony ports are of version 8.1, where PHP does the same | `bundle_test.rs` |

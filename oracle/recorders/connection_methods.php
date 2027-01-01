<?php
// The methods of a connection that the code of an application calls
// (scripts/record.sh connection-methods), on an SQLite database in memory.
//
// Records for each case of the list: its name, the calls [method,
// arguments], and the answer of each call, or the class and the message of
// the exception. A call with a third element calls that method on the
// result of the query. "types" in the arguments are names of cases of
// ParameterType and ArrayParameterType.
//
// Output: crates/doctrine-bundle/tests/data/connection_methods.json

ini_set('display_errors', 'stderr');
error_reporting(E_ALL & ~E_DEPRECATED & ~E_USER_DEPRECATED);
require '/oracle/vendor/autoload.php';

use Doctrine\DBAL\ArrayParameterType;
use Doctrine\DBAL\DriverManager;
use Doctrine\DBAL\ParameterType;
use Doctrine\DBAL\Result;

$all = 'SELECT id, name FROM item ORDER BY id';
$none = 'SELECT id, name FROM item WHERE id = 99';
$setUp = [
    ['executeStatement', ['CREATE TABLE item (id INTEGER PRIMARY KEY, name VARCHAR(20), price INTEGER)']],
    ['insert', ['item', ['name' => 'mug', 'price' => 5]]],
    ['insert', ['item', ['name' => 'shirt', 'price' => 20], ['name' => 'string', 'price' => 'integer']]],
    ['insert', ['item', ['name' => 'cap', 'price' => null]]],
];

$cases = [
    'the first row' => [
        ['fetchAssociative', [$all]],
        ['fetchNumeric', [$all]],
        ['fetchOne', ['SELECT name FROM item WHERE price > ?', [5]]],
        ['fetchOne', ['SELECT name FROM item WHERE price > :price', ['price' => 5], ['price' => 'integer']]],
    ],
    'no row' => [
        ['fetchAssociative', [$none]],
        ['fetchNumeric', [$none]],
        ['fetchOne', [$none]],
        ['fetchAllAssociative', [$none]],
        ['fetchFirstColumn', [$none]],
    ],
    'all rows' => [
        ['fetchAllAssociative', [$all]],
        ['fetchAllNumeric', [$all]],
        ['fetchAllKeyValue', [$all]],
        ['fetchAllAssociativeIndexed', [$all]],
        ['fetchFirstColumn', ['SELECT name FROM item ORDER BY name']],
    ],
    'types that are cases of an enum' => [
        ['fetchFirstColumn', ['SELECT name FROM item WHERE id IN (?) ORDER BY id', [[1, 3]], ['ArrayParameterType::INTEGER']]],
        ['fetchFirstColumn', ['SELECT name FROM item WHERE name IN (:names) ORDER BY id', ['names' => ['cap', 'mug']], ['names' => 'ArrayParameterType::STRING']]],
        ['fetchOne', ['SELECT id FROM item WHERE name = ?', ['cap'], ['ParameterType::STRING']]],
    ],
    'the result of a query' => [
        ['executeQuery', [$all], 'columnCount'],
        ['executeQuery', [$all], 'fetchAllAssociative'],
        ['executeQuery', [$all], 'fetchOne'],
        ['executeQuery', [$none], 'fetchAssociative'],
    ],
    'changes' => [
        ['update', ['item', ['price' => 6], ['name' => 'mug']]],
        ['update', ['item', ['price' => 7], ['price' => null]]],
        ['delete', ['item', ['name' => 'shirt']]],
        ['delete', ['item', ['name' => 'nothing']]],
        ['executeStatement', ['UPDATE item SET price = price + ?', [1]]],
        ['lastInsertId', []],
        ['fetchAllKeyValue', ['SELECT name, price FROM item ORDER BY id']],
    ],
    'transactions' => [
        ['isTransactionActive', []],
        ['beginTransaction', []],
        ['isTransactionActive', []],
        ['beginTransaction', []],
        ['getTransactionNestingLevel', []],
        ['commit', []],
        ['isRollbackOnly', []],
        ['setRollbackOnly', []],
        ['isRollbackOnly', []],
        ['executeStatement', ['DELETE FROM item']],
        ['rollBack', []],
        ['fetchOne', ['SELECT COUNT(*) FROM item']],
        ['isTransactionActive', []],
    ],
    'no transaction' => [
        ['commit', []],
        ['rollBack', []],
        ['setRollbackOnly', []],
    ],
    'savepoints' => [
        ['beginTransaction', []],
        ['createSavepoint', ['one']],
        ['executeStatement', ['DELETE FROM item']],
        ['rollbackSavepoint', ['one']],
        ['releaseSavepoint', ['one']],
        ['commit', []],
        ['fetchOne', ['SELECT COUNT(*) FROM item']],
    ],
    'the connection' => [
        ['isConnected', []],
        ['close', []],
        ['isConnected', []],
        ['isAutoCommit', []],
        ['getDatabase', []],
    ],
    'texts and values' => [
        ['quote', ["it's"]],
        ['quoteSingleIdentifier', ['order']],
        ['convertToDatabaseValue', [['a' => 1], 'json']],
        ['convertToPHPValue', ['{"a":1}', 'json']],
        ['convertToPHPValue', ['5', 'integer']],
    ],
    'a wrong query' => [
        ['fetchOne', ['SELECT missing FROM item']],
        ['executeStatement', ["INSERT INTO item (id, name) VALUES (1, 'twice')"]],
    ],
];

function typed(array $arguments): array
{
    $last = array_key_last($arguments);
    if ($last >= 2 && is_array($arguments[$last])) {
        $arguments[$last] = array_map(
            static fn ($type) => match ($type) {
                'ArrayParameterType::INTEGER' => ArrayParameterType::INTEGER,
                'ArrayParameterType::STRING' => ArrayParameterType::STRING,
                'ParameterType::STRING' => ParameterType::STRING,
                default => $type,
            },
            $arguments[$last],
        );
    }

    return $arguments;
}

$recorded = [];
foreach ($cases as $name => $calls) {
    $connection = DriverManager::getConnection(['driver' => 'pdo_sqlite', 'memory' => true]);
    foreach ($setUp as [$method, $arguments]) {
        $connection->$method(...$arguments);
    }
    $answers = [];
    foreach ($calls as $call) {
        try {
            $answer = $connection->{$call[0]}(...typed($call[1]));
            $answers[] = ['answer' => $answer instanceof Result ? $answer->{$call[2]}() : $answer];
        } catch (Throwable $e) {
            $answers[] = ['thrown' => [$e::class, $e->getMessage()]];
        }
    }
    $recorded[] = ['name' => $name, 'calls' => $calls, 'answers' => $answers];
}

echo json_encode(['set_up' => $setUp, 'cases' => $recorded], JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_THROW_ON_ERROR), "\n";

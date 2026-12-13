<?php
// The container dump the recorders share (from symfony--symfony-rs's
// framework_bundle_services.php): $value() for a value, $definition() for
// a definition, as crates/monolog-bundle/tests/dump.rs reads them.

use Symfony\Component\DependencyInjection\Alias;
use Symfony\Component\DependencyInjection\Argument\AbstractArgument;
use Symfony\Component\DependencyInjection\Argument\BoundArgument;
use Symfony\Component\DependencyInjection\Argument\IteratorArgument;
use Symfony\Component\DependencyInjection\Argument\ServiceClosureArgument;
use Symfony\Component\DependencyInjection\Argument\ServiceLocatorArgument;
use Symfony\Component\DependencyInjection\Argument\TaggedIteratorArgument;
use Symfony\Component\DependencyInjection\ChildDefinition;
use Symfony\Component\DependencyInjection\Definition;
use Symfony\Component\DependencyInjection\Parameter;
use Symfony\Component\DependencyInjection\Reference;
use Symfony\Component\ExpressionLanguage\Expression;

$definition = null;
$value = static function (mixed $v) use (&$value, &$definition): mixed {
    if ($v instanceof Reference) {
        return ['ref', (string) $v, $v->getInvalidBehavior()];
    }
    if ($v instanceof Definition) {
        return ['def', $definition($v, null)];
    }
    if ($v instanceof Parameter) {
        return ['param', (string) $v];
    }
    if ($v instanceof BoundArgument) {
        // Its identifier counts every BoundArgument made: left out.
        [$bound, , $used, $type, $file] = $v->getValues();

        return ['bound', $value($bound), $used, $type, $file];
    }
    if ($v instanceof AbstractArgument) {
        return ['abstract', $v->getText()];
    }
    if ($v instanceof ServiceClosureArgument) {
        return ['closure', $value($v->getValues())];
    }
    if ($v instanceof TaggedIteratorArgument) {
        return ['tagged', $v->getTag(), $v->getIndexAttribute(), $v->getDefaultIndexMethod(), $v->needsIndexes(), $v->getDefaultPriorityMethod(), $v->getExclude(), $v->excludeSelf()];
    }
    if ($v instanceof ServiceLocatorArgument) {
        $tagged = $v->getTaggedIteratorArgument();

        return ['locator', null === $tagged ? $value($v->getValues()) : $value($tagged)];
    }
    if ($v instanceof IteratorArgument) {
        return ['iterator', $value($v->getValues())];
    }
    if ($v instanceof Expression) {
        return ['expr', (string) $v];
    }
    if (\is_array($v)) {
        $out = [];
        foreach ($v as $k => $x) {
            $out[] = [$k, $value($x)];
        }

        return ['array', $out];
    }
    if (\is_object($v)) {
        return ['object', $v::class];
    }

    return $v;
};
$definition = static function (Definition $d, ?string $id) use ($value): array {
    $deprecation = $d->isDeprecated() ? array_values($d->getDeprecation($id ?? 'inline')) : null;

    return [
        'class' => $d->getClass(),
        'parent' => $d instanceof ChildDefinition ? $d->getParent() : null,
        'public' => $d->isPublic(),
        'shared' => $d->isShared(),
        'synthetic' => $d->isSynthetic(),
        'abstract' => $d->isAbstract(),
        'lazy' => $d->isLazy(),
        'autowired' => $d->isAutowired(),
        'autoconfigured' => $d->isAutoconfigured(),
        'deprecation' => $deprecation,
        'factory' => $value($d->getFactory()),
        'configurator' => $value($d->getConfigurator()),
        'file' => $d->getFile(),
        'arguments' => $value($d->getArguments()),
        'calls' => $value($d->getMethodCalls()),
        'properties' => $value($d->getProperties()),
        'tags' => $value($d->getTags()),
        'decorated' => $d->getDecoratedService(),
        'errors' => $d->getErrors(),
        'changes' => $value($d->getChanges()),
        'bindings' => $value($d->getBindings()),
    ];
};

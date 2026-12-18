<?php
// Copied from php2rust/symfony--ux-rs oracle/recorders/lib/declared_classes.php (9abb9a4), itself a copy of php2rust/symfony--symfony-rs oracle/recorders/lib/declared_classes.php (9247deb).
// Every class, interface, trait and enum PHP has declared (Composer's own
// left out), with what ReflectionClass says of it, as
// framework_bundle_kernel.php records it (read by symfony-dependency-
// injection's recorded_classes): kind, file (through $root), abstract,
// final, internal, parent, interfaces, traits, the methods it declares,
// properties, attributes and constants; a declared ancestor PHP defines is
// listed too, as internal. The static hooks the compiler passes call get
// their return value recorded.

require_once __DIR__.'/typed.php';

function attributes_of(array $attributes): array
{
    $list = [];
    foreach ($attributes as $attribute) {
        try {
            $arguments = typed_value($attribute->getArguments());
        } catch (\Throwable $e) {
            $arguments = ['unsupported', $e->getMessage()];
        }
        $list[] = [$attribute->getName(), $arguments];
    }

    return $list;
}

function type_of(?ReflectionType $type): ?string
{
    return null === $type ? null : (string) $type;
}

function visibility(ReflectionMethod|ReflectionProperty $member): string
{
    return $member->isPublic() ? 'public' : ($member->isProtected() ? 'protected' : 'private');
}

/** @return list<array> sorted by name */
function declared_classes(callable $root): array
{
    $names = array_merge(get_declared_classes(), get_declared_interfaces(), get_declared_traits());
    $seen = [];
    $classes = [];
    $queue = $names;
    while ($queue) {
        $name = array_shift($queue);
        if (isset($seen[strtolower($name)])) {
            continue;
        }
        $seen[strtolower($name)] = true;
        if (str_starts_with($name, 'Composer\\')) {
            continue;
        }
        $r = new ReflectionClass($name);
        $kind = $r->isEnum() ? 'enum' : ($r->isInterface() ? 'interface' : ($r->isTrait() ? 'trait' : 'class'));
        $parent = $r->getParentClass() ?: null;
        $interfaces = $r->isInterface() ? $r->getInterfaceNames() : array_values(array_diff($r->getInterfaceNames(), $parent?->getInterfaceNames() ?? []));
        foreach ([...$interfaces, ...$r->getTraitNames(), ...($parent ? [$parent->name] : [])] as $ancestor) {
            $queue[] = $ancestor;
        }
        if ($r->isInternal()) {
            $classes[] = ['name' => $r->name, 'kind' => $kind, 'internal' => true, 'parent' => $parent?->name, 'interfaces' => $interfaces];
            continue;
        }
        $methods = [];
        foreach ($r->getMethods() as $method) {
            if ($method->class !== $r->name) {
                continue;
            }
            $parameters = [];
            foreach ($method->getParameters() as $p) {
                $default = null;
                if ($p->isDefaultValueAvailable()) {
                    try {
                        $default = typed_value($p->getDefaultValue());
                    } catch (\Throwable $e) {
                        $default = ['unsupported', $e->getMessage()];
                    }
                }
                $parameters[] = [
                    'name' => $p->name,
                    'type' => type_of($p->getType()),
                    'default' => $default,
                    'optional' => $p->isOptional(),
                    'variadic' => $p->isVariadic(),
                    'reference' => $p->isPassedByReference(),
                    'attributes' => attributes_of($p->getAttributes()),
                ];
            }
            // The build-time port cannot run PHP, so the static hooks the
            // compiler passes call get their return value recorded here.
            $returns = null;
            if ($method->isStatic() && $method->isPublic() && !$method->isAbstract()
                && 0 === $method->getNumberOfRequiredParameters()
                && (in_array($method->name, ['getProvidedTypes', 'getSubscribedServices', 'getSubscribedEvents', 'getTemplate', 'getFormats', 'getPriority'], true)
                    || str_starts_with($method->name, 'getDefault'))) {
                try {
                    $returns = typed_value($method->invoke(null));
                } catch (\Throwable $e) {
                    $returns = null;
                }
            }
            $methods[] = [
                'name' => $method->name,
                'returns' => $returns,
                'visibility' => visibility($method),
                'static' => $method->isStatic(),
                'abstract' => $method->isAbstract(),
                'parameters' => $parameters,
                'return' => type_of($method->getReturnType()),
                'doc' => $method->getDocComment() ?: null,
                'attributes' => attributes_of($method->getAttributes()),
            ];
        }
        $properties = [];
        foreach ($r->getProperties() as $property) {
            if ($property->class !== $r->name) {
                continue;
            }
            $properties[] = [
                'name' => $property->name,
                'visibility' => visibility($property),
                'static' => $property->isStatic(),
                'readonly' => $property->isReadOnly(),
                'type' => type_of($property->getType()),
                'attributes' => attributes_of($property->getAttributes()),
                'default' => $property->hasDefaultValue() ? typed_value($property->getDefaultValue()) : null,
            ];
        }
        $constants = [];
        foreach ($r->getReflectionConstants() as $constant) {
            if ($constant->class !== $r->name) {
                continue;
            }
            try {
                $constants[] = [$constant->name, typed_value($constant->getValue())];
            } catch (\Throwable $e) {
                $constants[] = [$constant->name, ['unsupported', $e->getMessage()]];
            }
        }
        $classes[] = [
            'name' => $r->name,
            'kind' => $kind,
            'internal' => false,
            'file' => $root($r->getFileName()),
            'abstract' => $r->isAbstract() && !$r->isInterface() && !$r->isTrait(),
            'final' => $r->isFinal(),
            'parent' => $parent?->name,
            'interfaces' => $interfaces,
            'traits' => $r->getTraitNames(),
            'doc' => $r->getDocComment() ?: null,
            'attributes' => attributes_of($r->getAttributes()),
            'methods' => $methods,
            'properties' => $properties,
            'constants' => $constants,
        ];
    }
    usort($classes, static fn ($a, $b) => strcmp($a['name'], $b['name']));

    return $classes;
}

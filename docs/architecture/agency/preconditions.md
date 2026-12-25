# Conditions, Terms, and Binding

> Status: **canonical vocabulary and categorical planning built.** Conditions
> constrain functional relation and locus slots, component presence, existence,
> and registered qualitative gauge regions. The planner admits every member but
> gauges (Extension 1).

The planner applies declared effects to modeled state and reads conditions there.
A predicate is therefore not an arbitrary app callback. It is a condition in a
closed state algebra with a known matching effect.

## Terms

```text
Term = Actor
     | Input(ParameterId)
     | Result(ParameterId)
     | Local(LocalId)
     | Constant(Value)
```

- `Actor` is fixed to the planning agent.
- An `Input` is supplied before execution and may occur in conditions and effects.
- A `Result` is produced by execution and may occur only in effects and
  narration.
- A `Local` is existentially quantified within a formula.
- A `Constant` pins a specific typed value.

Parameter ids are affordance-local. Their authoring names improve readability but carry
no semantics; renaming `item` to `picture` changes nothing.

## Conditions

The planner-visible state slots and their condition forms are:

```text
RelationTarget(source, relation): Option<Entity>
    == target | == None | != target
ComponentPresent(entity, component): bool
LocusOf(entity): Option<Entity>
    == locus | == None | != locus
Gauge(entity, gauge, test): named value, presence or comparison
Exists(entity): bool
```

Surface `source.relation_is(relation, target)` is equality on `RelationTarget`;
its negation is inequality. Relations are source-functional, so setting one
target implicitly displaces the previous target. Surface `AtLocus` is locus
equality; locus absence and inequality are equally available. All three are
evaluated by the engine's transitive `enclosing_locus` query rather than a stored
`LocatedIn` relation.

A formula is initially a conjunction with explicit local existential
quantification. Disjunction is not part of the foundational representation. A
shared domain disjunction is reified as categorical state rather than duplicated
across many affordances.

Relation, component, gauge, and qualitative-region ids are app vocabulary
registered with the engine. The slot and constraint variants themselves are
engine vocabulary. Adding `Food`, `Locked`, `MountedOn`, or `Affinity` adds an id,
not a new condition kind.

## Comparable effects

Effects update those same slots:

```text
RelationTarget ↔ SetRelation / ClearRelation
ComponentPresent ↔ SetComponent / RemoveComponent
LocusOf        ↔ SetLocus / ClearLocus
GaugeRegion    ↔ ShiftGauge
Exists         ↔ Create / Destroy
```

A successor applies each effect to its slot. An assignment to a relation source
and kind displaces the previous target; clearing the slot leaves none. The planner
never matches prose names or invokes an opaque predicate implementation.

`SetLocus(root, locus)` and `ClearLocus(root)` assign the derived locus slots of
the root and all of its post-transition containment descendants.

For measures, a directional effect promises strict progress in the required
orientation, not a magnitude or exact landing. The [X1 query](planner.md#layer-1-query) accepts gauge
conditions and effects.

## Identity through repeated terms

Repeated use of a term enforces identity:

```text
requires:
    HasComponent(target, Picture)
    RelationTargetIs(target, ControlledBy, Actor)

effects:
    Destroy(target)
```

Binding `target` to `Photo42` asks about `Photo42` in every requirement and
effect. A fact about another picture cannot satisfy the requirement.

Binding is sort-checked. An `Entity` parameter cannot take a `Text` value, and
a relation position accepts only entity-valued terms.

Different variables may denote the same value unless the formula explicitly
requires distinctness. `Distinct` is a built logical primitive, used by reference
`attack` and `give` schemas. A result bound by `Create` is
intrinsically fresh and therefore distinct from every live input, constant, and
previously produced result.

## Inputs, results, and local witnesses

Inputs define an action's supplied values. Locals support internal joins:

```text
exists locus:
    AtLocus(Actor, locus)
    AtLocus(item, locus)
```

The common locus is evidence for the condition but need not appear in the
action. If the handler needs its identity, it is declared as an input.

A positive `Exists(input)` requirement is rejected as a tautology because entity
input binding already requires a live entity. Existence remains available for
goals, result freshness, negative conditions, and route revalidation.

Effects may refer to the actor, inputs, results, and constants. A local needed by
an effect is promoted to an input unless successful execution produces a fresh
value, in which case it is a result. `Create(result)` introduces a fresh entity
and binds that result. The planner allocates a modeled result at the frontier,
and a later step may take it as an input. Results remain distinct from inputs
in schemas, `ActionResults`, and wire projections.

## Binding inputs

The planner binds each Entity input from the query's Known values for that
input and from the results of earlier steps, then keeps a label only where its
guards hold at the modeled node. For:

```text
eat(food: Entity)

requires:
    RelationTargetIs(food, ContainedBy, Actor)
    HasComponent(food, Edible)

effects:
    RemoveComponent(food, Edible)
    SetComponent(Actor, Fed)
```

a `Fed` goal names no food. The search tries `eat` with each known `food`, and
the containment guard holds only after an earlier `take` of that food.

Input domains are sort-specific:

- entities come from the actor's knowledge/perception model;
- symbols may be supplied, but enumeration of unbound symbol inputs is deferred
  until a planned affordance needs it; registered finite domains alone do not
  implement planner enumeration;
- text and other non-enumerable values must be supplied as constants.

An empty Known set means no known value can bind the input. The planner does not scan
the whole world and does not invent non-enumerable values.

## Structural facts, not semantic callbacks

The planning projection distinguishes facts precisely:

```text
AtLocus(thing, locus)
RelationTargetIs(thing, ContainedBy, Actor)
RelationTargetIs(thing, ControlledBy, Actor)
```

Co-location, possession, and control are not interchangeable. An affordance names
the relation it actually requires.

A convenience such as `available(actor, thing)` or
`feels_really_fondly_about(a, b)` is not a chainable atom. It must either:

- lower to a formula over registered relations, components, existence, and
  gauges or the engine-owned locus projection;
- become categorical or ordered world state in that algebra; or
- make the affordance opaque and non-plannable, or remain a weight input when it is
  soft.

This boundary keeps every planner condition readable at a modeled node.
Queryability of the live world alone is not enough.

## Component values

Component presence expresses categorical state. Arbitrary component content is
not exposed as a generic field/operator/value predicate:

- A category that actions establish or remove becomes a component-presence or
  relation fact.
- An ordered quantity becomes a gauge.
- A hard calculation outside the algebra makes the affordance `Opaque` and
  therefore unavailable as a planner edge.
- A soft choice between valid actions belongs in the app's `Weights`.

This prevents the planner from accumulating bespoke comparisons that no effect can
produce.

## Knowledge

Binding is constrained by what the actor knows. Knowledge bounds the Known values
and the witness domain of every Entity local, rather than granting permission to
query arbitrary world entities.
If observations are world entities, their owner and subject are separate
source-functional relation slots; a single generic many-to-many `Known` edge is
not assumed.

The planner reads current truth about known entities, except at a knowledge
rung's root, where the app's beliefs replace remembered slots
([movement.md](movement.md)), without changing the condition/effect algebra.

## Relation to the other docs

- [../affordances.md](../affordances.md): typed signatures, binding, guards,
  and the complete engine representation.
- [affordances.md](affordances.md): concrete affordance schemas and execution.
- [planner.md](planner.md): the search over these forms.
- [../gauges.md](../gauges.md): the quantitative state member of the algebra.

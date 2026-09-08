# Regression Semantics

> Status: **categorical and qualitative regression built.** Relation, component,
> locus, existence, and one-sided qualitative gauge goals participate in
> assignment achievement and full grounded side-effect interference. Functional
> inequalities and boundary-aware locus proofs are built. Fresh-result
> and destruction-cascade regression remain pending.

The planner first selects candidate affordances through the reverse effect index
described in [planner.md](planner.md). It then applies the assignment and derived
state rules here. These rules determine both whether an effect can establish a
condition and whether a side effect interferes with another required condition.

## State-slot assignments and interference

Conditions regress through assignments to the same state slot:

```text
RelationTarget == target  through SetRelation
RelationTarget == None    through ClearRelation
RelationTarget != target  through ClearRelation or a provably different SetRelation
ComponentPresent          through SetComponent / RemoveComponent
LocusOf == locus           through SetLocus
LocusOf == None            through ClearLocus
LocusOf != locus           through ClearLocus or a provably different SetLocus
Exists / ¬Exists          through Create / Destroy
```

The slot identity for a relation is `(source, RelationId)`, not a three-term set
member. Setting a target implicitly removes the old target. Two effects that assign
different targets to a unifiable relation slot are mutually exclusive; clearing a
slot interferes with every positive target constraint. The same assignment logic
rejects contradictory component, locus, existence, and gauge effects.

`SetLocus(root, locus)` and `ClearLocus(root)` guarantee the root's derived locus
and that of its descendants up to the next locus boundary, including the boundary
shell. A marked root shields its contents. Containment and marker assignments can
also change derived loci; retained locus conditions regress through those writes
even when a step has no explicit locus effect.

Execution still rechecks every step because another actor or a contested outcome
can invalidate a sound symbolic plan. A deterministic handler may not add an
undeclared applicability veto.

Entity inputs are live by grounding, so a positive `Exists(input)` requirement is
rejected as a tautology. `Create(result)` binds a fresh step result that later
effects and steps may reference. The schema, outcome, offers, and wire reserve
that shape now; every result-bearing effect stays out of the reverse index, and a
schema containing an effect the planner cannot ground is conservatively rejected
as a predecessor until fresh-result unification is implemented.

## Gauge regression

A planner gauge goal is a registered qualitative threshold:

```text
GaugeAtMost(Actor, Hunger, Sated)
```

The current reading determines the required direction:

```text
on satisfying side -> satisfied
on other side      -> required Up or Down
```

Only effects on the same entity term and `GaugeId` in the required direction are
candidate predecessors. A directional effect guarantees crossing at least one
registered region boundary in the required direction, so the number of
intervening regions bounds repeated applications. Regression conservatively
advances one region per application. Raw singleton levels and bounded interior
bands are handler-query facilities, not canonical planner conditions, guards,
goals, or effects: a direction-only effect may skip over them. The QSIM model
reasons about registered qualitative regions and orientation, never generic
numeric distance.

## Movement and derived location

Movement must expose planner-comparable location facts. A callback such as
`same_locus(actor, item)` is not sufficient because regression cannot identify the
effect that establishes it.

The planning projection therefore exposes the engine-owned derived functional
slot `LocusOf(entity)`, evaluated by `enclosing_locus`. A shared-locus requirement
is a join:

```text
exists locus:
    AtLocus(Actor, locus)
    AtLocus(item, locus)
```

`go(exit, destination)` advertises both its containment assignment and
`SetLocus(Actor, destination)`. The app grounds `destination` as an ordinary input.
Planner-eligible handlers declare every resulting containment and locus-marker
change. A locus guarantee alone cannot identify the immediate container.

Regression constructs paths to the first marked ancestor for equality, or to
unset containment for an absent locus. Inequality requires a different marked
ancestor or an unset path. Each edge and marker condition is explicit; the queried
entity's own marker is irrelevant. Proofs use known entities, the actor, and
entities named by the grounded effects or goal. Hidden intermediate containers
cannot be discovered through a global scan.

Each proof regresses through all same-step structural assignments. Matching writes
discharge conditions, contradictory writes reject branches, and untouched
conditions remain requirements for earlier steps. The live tree can prioritize
paths but cannot establish that a future path remains unchanged. This supports
`take coin; go hall`, nested boundaries, and earlier marker changes.

Every advertised locus root guarantee contributes proof requirements, even when
it is not the selected goal. Conjoining these with retained goal proofs checks
compatibility between overlapping effects. Contradictory grounded aliases, edges,
and marker states reject the branch; different compatible witnesses combine.

Witness construction limits paths to eight containment edges, each proof search
to 4096 path expansions, and each proof/branch set to 128 alternatives. Branch
products are built incrementally within those limits. Hitting a bound emits the
planner's exhaustion warning; missing witnesses never prove non-interference.
Explicit locus effects remain the reverse-index discovery mechanism. Structural
writes selected for another goal must still preserve locus requirements.

Destruction can remove or reparent dependencies through any registered relation's
cascade. Until cascade regression is available, a destruction predecessor with a
retained locus, containment, or locus-marker condition, or an advertised locus
guarantee, is declined. This also covers locus proofs already expanded into
ordinary conditions. Cascade modeling waits for a planning consumer that needs
destruction combined with structural requirements.

## Relation to the other docs

- [planner.md](planner.md): search structure, reverse indexing, binding, and
  termination.
- [preconditions.md](preconditions.md): terms, conditions, and candidate binding.
- [../affordances.md](../affordances.md): canonical slot and effect vocabulary.
- [../gauges.md](../gauges.md): qualitative regions and directional guarantees.
- [execution.md](execution.md): live-state revalidation and replanning.

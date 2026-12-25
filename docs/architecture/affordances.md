# Affordances, Conditions, and Effects

> Status: **built.** `musce_action::schema` provides stable symbolic affordance and
> parameter ids, dense input slots, results keyed by role, typed values,
> declarations, canonical terms, formulas, effects, resolution modes, partial
> actions, actions, and results. `musce_action::state` registers typed
> relation/component readers, creation templates, finite symbol domains and gauges,
> validates their world wiring, and evaluates the closed condition algebra with
> explicit errors for unknown vocabulary. `AffordanceRegistryBuilder` validates and
> freezes schemas with typed definitions; `Ctx` and `SystemCtx` lend actions to one
> authority-, binding-, guard-, result-, and post-commit-narration performer.
> The host builds the app registry once after world-type registration and injects
> it into every command and system context. Generic offer classification, app
> exposure policy, and the typed perform wire run through that registry. The
> `affordance!` macro authors the reference `take`, `take_from`, `drop`, `put`, `eat`, `give`,
> `go`, `say`, and `attack` affordances. Text, pointing, systems, sequences, and agency all
> converge on the registry performer. `EffectOracle` verifies the guarantees
> and selected outcome promises of all reference affordances.

An **affordance** describes an attempt an actor can make: the values that identify
the attempt, the world conditions under which it is applicable, the state changes
it advertises to planners, its authority requirement, and the app implementation
that validates and commits it.

The representation belongs in `musce_action`, not in the optional planner. Player
commands, pointing clients, scripts, and autonomous agents all need to bind and
validate the same action. GOAP is one consumer of that common representation.

## Actor and typed inputs/results

Every affordance has one privileged participant, `Actor`, and a fixed signature of
typed, affordance-local parameters:

```text
delete(target: Entity)
hang(item: Entity, support: Entity, fastener: Entity)
say(text: Text)
give(item: Entity, recipient: Entity)
go(exit: Entity, destination: Entity)
craft(material: Entity) -> (product: Entity)
```

`Actor` is supplied by the context that performs the action. It is privileged because authority,
cost, agency, and first-person narration are all actor-relative. Parameters define
the rest of one action occurrence.

The reference app captures labels for each participant and witness before
applying an action. A gift can move an item out of sight. The narrator uses
the evidence at handoff. Only a commit publishes views to connections and
[NPC listeners](command-dispatch.md#npc-observations).

The schema indexes local parameter IDs by declaration position. Inputs
use dense slots in `Action.inputs`. Each result has a stable `ParameterId`.
`AffordanceSchema::results` lists the union of roles. A role can occur in
several parts of the contract with the same sort.

```rust
struct ActionResults {
    outcome: Option<OutcomeId>,
    bindings: BTreeMap<ParameterId, Value>,
}
```

`Contract` lists roles and effects for guarantees, intent and named outcomes.
Prediction combines guarantees with intent. Resolution combines guarantees
with the selected outcome. The exhaustive flag requires a listed outcome.
A commit binds exactly the active roles. An undeclared role is an error.
Entity results must precede the post-action frontier. Only Entity results
can enter plans through a `ResultRef` naming the step and role.

The host sends only bound, public, visible results, in declaration order.
The outcome ID stays inside the engine and app.

An ordinary role has no predicted Create. A schema can attach a
`with_result_constraint` formula to filter candidate tuples on the
predecessor. Both declaration and request filters require at least one ordinary
Entity result, including when the formula is empty. Only [prediction](affordance-contracts.md#modeled-state)
uses this filter. The handler chooses the actual result.

## Rust-embedded affordance description language

App content normally uses a procedural `affordance!` macro rather than manually
assembling ids and type-erased values. It presents the canonical representation as
a typed signature with guards, guarantees, intent, outcomes and an `execute` handler.
The macro generates typed inputs/results, execution and narration adapters, and
registration metadata.

Every DSL construct lowers into the canonical term, formula, guard, and effect
nodes described here. Convenience forms expand before registration; they never
become opaque predicates. The full syntax, generated interface, validation split,
and future external-language boundary are specified in
[affordance-authoring.md](affordance-authoring.md).

## Terms and variable scope

A condition or effect refers to values through terms:

```text
Term = Actor
     | Input(ParameterId)
     | Result(ParameterId)
     | Local(LocalId)
     | Constant(Value)
```

Parameters are shared across the whole affordance. Reusing an input in a
condition and an effect requires both occurrences to denote the same value:

```text
delete(target: Entity)

requires:
    HasComponent(target, Picture)
    RelationTargetIs(target, ControlledBy, Actor)

effects:
    Destroy(target)
```

When `target` is bound to `Photo42`, the requirements become `HasComponent(Photo42, Picture)` and
`RelationTargetIs(Photo42, ControlledBy, Actor)`. Control of another picture does not
satisfy them.

Locals are existential witnesses scoped to a formula. They express joins whose
identity does not define the action occurrence:

```text
exists locus:
    AtLocus(Actor, locus)
    AtLocus(item, locus)
```

`AtLocus` finds the nearest containment ancestor marked `Locus`. A handler
that needs an existential witness takes the witness as an input. A result
can name an existing entity or a new one. Effects may refer only to
`Actor`, inputs, results and constants.

## A closed state algebra

Planner-visible conditions are constraints over a small set of state slots.
Effects assign or move those same slots:

| State slot | Conditions | Effects |
|---|---|---|
| `RelationTarget(source, K): Option<Entity>` | equals target, unset, or differs from target | `SetRelation(source, K, target)`, `ClearRelation(source, K)` |
| `ComponentPresent(entity, C): bool` | present or absent | `SetComponent(entity, C)`, `RemoveComponent(entity, C)` |
| `LocusOf(entity): Option<Entity>` | equals locus, unset, or differs from locus | `SetLocus(entity, locus)`, `ClearLocus(entity)` |
| `Gauge(entity, G, test)` | named value, presence or same-gauge comparison | `SetGauge`, `ClearGauge`, and, for measures, `ShiftGauge` |
| `Exists(entity): bool` | exists or absent | `Create(result)`, `Destroy(entity)` |

Relations are source-functional in the world: a source has at most one target for
one relation kind. `SetRelation` overwrites that slot and therefore falsifies an
equality to every other target. `ClearRelation` has no target argument. Two
incompatible assignments to the same `(source, K)` slot interfere even when no
delete effect was separately declared. Surface
`source.relation_is(K, target)` syntax lowers to
`RelationTarget(source, K) == target`; its negation lowers to inequality, not set
removal.

`LocusOf` is a derived functional slot. Its evaluator calls `enclosing_locus` over
containment. Surface `entity.at_locus(locus)`, `entity.has_no_locus()`, and
`entity.not_at_locus(locus)` constrain equality, absence, and inequality.
`SetLocus` and `ClearLocus` are planner-visible guarantees made by movement; they
do not materialize or maintain `LocatedIn` edges.

`SetLocus(root, locus)` guarantees that enclosing locus for the root and its
contents through ordinary containers. Include a nested locus's shell, then stop
below it. A marked root shields its contents while its own enclosing locus changes.
`ClearLocus(root)` guarantees `None` over the same boundary-respecting area. Use
resulting containment and marker state.

Planner-eligible affordances declare every resulting containment and `Locus` marker
change. Effects describe final state, not intermediate mutation order. Reference
`Go` advertises both `SetRelation(Actor, Containment, destination)` and
`SetLocus(Actor, destination)`. A locus guarantee does not identify an immediate
parent: an ordinary container inside the destination also satisfies it.

A successor derives each locus from its modeled containment paths: the first
ancestor bearing the `Locus` marker. `StateRegistry::new` and `Default` include the engine-owned
containment and locus-marker readers; app readers remain explicit registrations.
Outside a formula, `component_ids` lists the registered components in sorted
order, `read_component` reads one component's presence (the same read guard
evaluation uses), and `component_kind` classifies a component as `Identity`
(`Id`), `RelationLink` (a relation's forward link), or `Stored`. Only a `Stored`
component is a primitive read; the other two always equal liveness and relation
presence. The classification is the component type's `musce_core` `ROLE` const,
fixed at registration.

`Create` binds a fresh entity result and establishes its existence. The planner
allocates a modeled result at the world's frontier, and a later step may take it
as an input; the driver binds that result when the creating step commits.
A positive `Exists(input)` requirement is rejected because an
entity input must already be live; positive existence remains meaningful for
goals, results, and route validity.

The slot kinds are closed; relation, component, gauge, and qualitative-region ids
are open app vocabulary. A successor applies each effect to its state slot, and a
condition reads that slot at the modeled node.

This constraint is what makes planning possible. A callback named
`feels_really_fondly_about(a, b)` could answer a query about the live world but
not about a modeled node, since no effect declares how an action changes it. Instead, ordered sentiment is
a registered qualitative gauge threshold and actions advertise a direction on the
same gauge. See [gauges.md](gauges.md).

The logical model is a planning projection of world state, not a vocabulary of
English conveniences. "Same locus" is a join over `AtLocus`; meaningful control is
a relation-target equality. They remain distinct formulas. A convenience is
planner-visible only when it lowers to this algebra and actions expose comparable
effects on its backing slot.

Categorical state uses relations or component presence. Ordered quantitative
state uses gauges. An arbitrary calculation that cannot lower into these forms is
permitted only on an opaque, non-plannable affordance. Soft preferences belong in
the cost model.

## Creation templates

Register readers first. This book supplies mass for [inventory load](gauges.md#inventory-load).

```rust
state.register_template(
    TemplateId::new("book")?,
    EntityTemplate::new().with(Item).with(Mass(2)),
)?;
```

Use `book.create("book")` in intent or guarantees. `Contract::templates`
maps each predicted Create role to at most one template. A plain `create()`
starts empty. In a handler, `ctx.spawn_result("book")?` looks up the role,
clones the components into a new entity and applies the links. Each component
clone must be independent. The handler applies further changes and reports
the result. Outside the handler, use `state.template(&id)` and `RegisteredTemplate::spawn`.

A link such as `.link::<Containment>(shelf)` names a concrete live target.
Activation and spawn check targets. A fresh controller has no controlled
descendants, so a template cannot initialize Focus. Only opaque gauges accept
`.opaque(gauge, region)` defaults. The live reader uses actual world data.
[Direct successors](affordance-contracts.md) use defaults for prediction.
The Layer 0 planner excludes schemas with templates. The
[X1 admission rule](../proofs/affordance-planning/x1-02-transitions.md#x1-d23-prediction-frame)
accepts a template link as the target for a presence clause on its Create role.

## Conditions, guards, and resolution contracts

Ordered guards pair applicability formulas with refusal prose. Every affordance
also declares `Deterministic`, `Contested`, or `Opaque` resolution. For a
deterministic affordance, bound inputs whose entity values are live plus an admitting
gate plus true guards require a successful commit; contested failure is explicit,
and opaque affordances do not enter planning. A handler that writes to the world and then refuses raises
`RefusalAfterWrite`. Every commit must establish the guarantees and the
promises of the selected outcome. A perform ends as a commit, a refusal (a
pre-handler block or a contested declination), or an error; the outcome table is
in [affordance-contracts.md](affordance-contracts.md#perform-outcomes).

The complete applicability contract, structural-invariant boundary, conditional
reaction rule, and executable-oracle obligations are specified in
[affordance-contracts.md](affordance-contracts.md).

## Authority is separate

An affordance carries an authority `Gate` alongside its world-state guards.
Authority is resolved from a principal's `Verdict`; it is not a world condition
and no effect changes it. The planner checks it against the query's verdict.

| | Guard | Gate |
|---|---|---|
| concerns | actor and input state | principal authority |
| source | world | `Verdict` |
| planner reads | yes | no |
| failure | gameplay refusal | authorization refusal |

The affordance carries its gate so every entry point enforces the same authority
requirement. Automation without an authority source receives the app's default
verdict.

## Registration validation

Registration rejects malformed schemas before binding or indexing. The complete
validation and reverse-index construction rules live with the behavioral contract
in [affordance-contracts.md](affordance-contracts.md#schema-registration).

## Relation to the other docs

- [affordance-authoring.md](affordance-authoring.md): the Rust macro syntax and
  generated typed handler interface.
- [affordance-contracts.md](affordance-contracts.md): applicability, resolution
  modes, active promises and behavioral oracles.
- [agency/affordances.md](agency/affordances.md): how app verbs instantiate this
  representation and lower actions to handlers.
- [agency/preconditions.md](agency/preconditions.md): formula evaluation and input
  binding.
- [agency/planner.md](agency/planner.md): the forward search over the
  condition/effect pairs.
- [mutations.md](mutations.md): the structural mutations a successful action
  ultimately commits.
- [gauges.md](gauges.md): named readings, dependencies and directional effects.
- [offers.md](offers.md): opt-in discovery, private inputs derived from guards,
  candidate filtering and result disclosure after commit.

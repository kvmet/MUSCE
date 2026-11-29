# Agency

> Status: **planner, arbiter, and pursuit driver built.** The planner searches
> forward from the world over relation, component, locus, and existence state
> for a cheapest bounded route to the goal. It binds Entity inputs from
> app-supplied Known values and earlier created results, validates each query
> before reading the goal, and excludes refused groundings during pursuit. The
> driver binds each committed result for the later steps that use it. Gauge
> vocabulary does not plan.

Agency lets an entity pursue a world-state goal through the same gameplay acts a
player uses. It adds selection and planning, not a second mutation or rule path.

## The stack

1. **Drives** read an actor's internal state and propose goals with urgency.
2. **The arbiter** chooses among goals and maintains commitment with hysteresis.
3. **The planner** searches forward from the world through registered
   affordance effects to a state where the chosen goal holds.
4. **The execution driver** runs steps and replans around contested outcomes.
5. **Affordance implementations** honor their resolution contract and commit through the
   structural action executor.

An imperative goal may enter at the arbiter, and a hand-authored sequence may enter
at execution. These are intentional bypass seams for behavior that does not need
planning.

## The shared affordance representation

The non-optional engine layer owns:

- `Actor` and typed action-local inputs/results;
- terms, substitutions, grounded actions, and result bindings;
- the closed functional state-slot algebra and derived locus slot;
- guards with refusal reasons;
- deterministic, contested, and opaque resolution modes;
- affordance authority gates;
- schema validation and condition evaluation.

The optional `musce_agency` crate owns:

- the planning admission rule and query validation;
- label construction from actor knowledge and earlier results;
- step weights (`Weights`);
- bounded forward search and exclusion;
- the arbiter and execution driver.

App content owns concrete relation/component/gauge ids, affordance schemas,
handlers, costs, drives, goals, and knowledge/perception policy.

## Why the vocabulary is closed

Planning applies each action's advertised transition to modeled state and reads
the goal there, so every transition must be a closed, declared effect. The state
algebra is:

```text
RelationTarget    ↔ SetRelation / ClearRelation
ComponentPresent ↔ SetComponent / RemoveComponent
LocusOf           ↔ SetLocus / ClearLocus
GaugeRegion       ↔ ShiftGauge
Exists            ↔ Create / Destroy
```

Relation kinds, component ids, gauge ids, and qualitative-region ids are open app
vocabulary. Arbitrary semantic predicate callbacks are excluded because no
declared effect says how an action changes their answer. Relation and locus slots
are functional, so assignment and interference are explicit. The planner admits
no gauge row (Extension 1).

Creation writes a fresh result parameter. The planner models `Create` by
allocating at the world's frontier, and a later step may take that result as an
input (`ResultRef`). The driver binds each committed result and resolves the
reference to the live entity before the later step runs.

Categorical facts use functional relations or component presence. Spatial scope
uses the derived `LocusOf` slot. Ordered values use registered gauge regions and
QSIM direction. A rule outside that algebra makes an act opaque and non-plannable;
soft preferences belong in cost.

## Action identity

An affordance has one privileged actor plus a fixed typed signature:

```text
take(item: Entity)
put(item: Entity, container: Entity)
go(exit: Entity, destination: Entity)
say(text: Text)
craft(material: Entity) -> (product: Entity)
```

Input and result names are local authoring labels, not universal semantic roles. The
canonical runtime representation assigns them compact ids. Conditions and effects
refer to those ids, so repeating a parameter preserves entity identity across the
whole transition.

A grounded action and outcome are:

```text
(affordance id, actor, typed input values) -> typed result values
```

Text syntax, clicked controls, scripts, and planning each produce partial
substitutions and converge on this one ground form.

## Knowledge and binding

The planner binds entity inputs only from the Known values the caller supplies
and from results earlier steps create. Knowledge is gameplay: the planner never
scans a global index to discover an unknown object.

The current truth about a known entity is read when planning and again when
executing. A later belief model may allow remembered state to diverge from truth,
but that changes the knowledge source rather than the condition/effect algebra.

Non-entity parameter domains are explicit. Finite symbols may be enumerable;
non-enumerable text must be supplied and is never invented by the planner.

## Planning and execution

The planner searches forward from the world. At each modeled node it forms every
applicable label: each admitted affordance with each tuple of Known values and
earlier results, checked by the same liveness, gate, and guard function the
performer runs. Each label's canonical successors apply its declared effects to
modeled state. The search keeps the cheapest route, under the app's `Weights`,
of at most the query's horizon, to a node where the goal holds. See
[planner.md](planner.md).

Execution calls the same app implementation as a player command or pointing
action. It first revalidates that every entity input is live, then rechecks the
gate and declarative guards before following the declared resolution mode. A
stale input is a refusal and triggers replanning. Live inputs, an admitting gate,
and true guards require a deterministic act to commit; refusal after that point is
a contract violation, reported as an error. A contested failure triggers
replanning from live state. A perform error stops the pursuit without replanning.
Opaque acts do not enter planning.

Planning is single-actor. A step always names the planning `Actor`; it never
silently schedules another entity's action. Cooperation is modeled as an act the
actor can attempt, such as `ask_to_give(item, holder)`, with structural conditions
such as an `Obeys` relation and `Contested` resolution for the other entity's
choice. This keeps authority and causal responsibility explicit.

## Gauges

Gauges expose ordered derived readings without leaking backing component
representations. Apps register qualitative regions over the raw finite reading.
Goals and guards use one-sided named thresholds; effects promise strict `Up` or
`Down` progress. Exact raw points and interior bands remain handler-query values
outside goals and affordance guards. The planner admits no gauge condition or
effect, so a gauge goal is a planning error until Extension 1.

State about a relationship is represented on a reified relationship entity. For
example, an attitude entity relates an owner to a subject and carries an
`Affinity` gauge. This keeps gauges unary while supporting dyadic social state.

## Plans are transient

Synthesized plans, affordance steps, and result bindings are runtime values. They do not
embed in persisted `Intent` or `Steps` components. The app lowers each step
directly through its affordance implementation.

This keeps the dependency direction clean:

- `musce_action` owns the shared representation and structural executor;
- `musce_agency` depends on it for generic planning;
- the app depends on both and supplies concrete content and execution.

## Authoring

The canonical AST defines the semantics, and the normal app-facing authoring
surface is a Rust-embedded `affordance!` description language. Its typed signature
declares inputs and results; `requires` and `effects` construct the closed logical
algebra; `resolution` states the execution guarantee; `execute` names an ordinary
Rust handler; and `narrate` names the typed shared narrator. Each ordered
requirement carries the refusal reason used when it is the first failed guard. The
procedural macro generates typed values, adapters, and registration metadata
before lowering the declaration into the canonical AST.

DSL conveniences must expand into canonical formulas during schema construction.
They cannot introduce opaque planning predicates or bypass registration
validation. A future data format, Lua surface, or Lisp-like syntax may target the
same AST if content needs justify it; that would be another authoring front end,
not a second semantic model.

## Documents

- [affordances.md](affordances.md): concrete signatures, effects, and grounded
  execution.
- [preconditions.md](preconditions.md): terms, the condition algebra, and input
  binding.
- [planner.md](planner.md): admission, query validation, labels, and the
  bounded forward search.
- [arbiter.md](arbiter.md): goal selection and commitment.
- [execution.md](execution.md): result-aware execution and contested replanning.
- [drives.md](drives.md): urgency-producing app policy.
- [../affordances.md](../affordances.md): engine-owned canonical representation.
- [../affordance-authoring.md](../affordance-authoring.md): Rust macro syntax and
  generated typed handler interface.
- [../affordance-contracts.md](../affordance-contracts.md): applicability,
  resolution modes, and behavioral guarantees.
- [../gauges.md](../gauges.md): quantitative state model.

## Deferred

### Performance track

This track is scheduled next, before Extension 1, because both costs below grow with the world. Each
item keeps the exact behavior as the test oracle for its faster form.

- **Guided search.** The exhaustive search grows as the branching factor to the
  horizon, and a reachable goal saves nothing
  ([measured growth](../benchmarks.md#what-the-set-already-shows)). The
  specified entry point now runs a greedy best-first search over a delete
  relaxation, with lazy estimates, a relaxed filter on groundings, and
  helpful labels expanded first
  ([D4.10](../../proofs/affordance-planning/04-estimators.md),
  [D4.11](../../proofs/affordance-planning/04-guided-search.md)). It returns a
  successful route at its exact cost, not the cheapest one, and is sound and
  complete against the exhaustive search (T4.7, T4.8). Both proofs are on paper,
  outside the Lean target. The planner in `musce_agency` comes next, with a
  differential test against the exhaustive search.
- **Support-check journal.** The [commit check](execution.md#checking-a-commit)
  observes the whole world at dispatch and again after the commit. A
  `musce_core` journal of each changed slot and its old value replaces both
  scans: `StateRegistry::supporting` then compares only the journaled slots and
  the successor's `Expected` writes, with the same signature and the same
  `Expected`. A differential test against the full scan shows the journal is
  exact. It needs a `musce_core` edit.

### Other

- Gauge planning (Extension 1).
- Unbound finite-symbol input enumeration with the first planned affordance that
  requires it.
- Multi-room knowledge with content that needs it; belief separate from truth with
  a consumer that can act on mistaken information.
- One-beat-per-tick or round-robin interleaving with a concrete multi-actor consumer.
  Runtime retention and persisted pursuit continuity are separate decisions.
- Per-actor weight learning with an actual learning policy.
- Non-Rust authoring with a content author or hot-reload requirement.

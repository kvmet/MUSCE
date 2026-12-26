# Agency

> Status: **planner, arbiter, pursuit driver, planning manager, and travel across rooms built.** The planner searches
> forward from the world over relation, component, locus, and existence state
> for a bounded route to the goal, guided by a delete relaxation. It binds
> Entity inputs from app-supplied Known values and earlier created results,
> validates each query before reading the goal, and excludes actions a handler refused
> during pursuit. The driver checks each commit against the world's write
> journal and binds each committed result for the later steps that use it. The
> planning manager holds each actor's pursuit across ticks,
> one turn per tick, and plans queued replans within a per-tick budget. A
> request plans over what the actor perceives, then over each wider rung of
> knowledge, and any step may walk to the room where it applies. The separate
> [X1 driver](execution.md#x1-pursuit) supports gauges, action goals,
> conditional exclusions and bounded replay under the same manager.

Agency lets an entity pursue a world-state goal through the same affordances a
player uses. It adds selection and planning, not a second mutation or rule path.

## The stack

1. **Drives** read an actor's internal state and propose goals with urgency.
2. **The arbiter** chooses among goals and holds the incumbent goal with
   hysteresis.
3. **The planner** searches forward from the world through registered
   affordance effects to a state where the chosen goal holds.
4. **The execution driver** runs steps and replans around contested outcomes,
   and the planning manager schedules each actor's turns and replans.
5. **Affordance implementations** honor their resolution contract and commit through the
   mutation path.

An imperative goal may enter at the arbiter, and a hand-authored sequence may enter
at execution. These are intentional bypass seams for behavior that does not need
planning.

## The shared affordance representation

The non-optional engine layer owns:

- `Actor` and typed affordance-local inputs/results;
- terms, substitutions, actions, and result bindings;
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
- the arbiter, the execution driver, and the planning manager.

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
are functional, so assignment and interference are explicit. The X1 query admits
gauge tests and effects.

Creation writes a fresh result parameter. The planner models `Create` by
allocating at the world's frontier, and a later step may take that result as an
input (`ResultRef`). The driver binds each committed result and resolves the
reference to the live entity before the later step runs.

Categorical facts use functional relations or component presence. Spatial scope
uses the derived `LocusOf` slot. Ordered values use registered gauge regions and
QSIM direction. A rule outside that algebra makes an affordance opaque and non-plannable;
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

An action and its results are:

```text
(affordance id, actor, typed input values) -> typed result values
```

Text syntax, clicked controls, scripts, and planning each produce partial
actions and converge on this one form.

## Knowledge and binding

The planner binds entity inputs only from the Known values the caller supplies
and from results earlier steps create. Even when a guard determines an input,
the [planner](planner.md) uses that value only to narrow the Known values.

In `musce_ref`, immediate perception uses the same visibility rule as
[direct reads](../command-dispatch.md). A creature knows its room and visible
entities directly in places it watches, even strangers. Ownership lets it watch
its nest at a distance, subject to nested locus boundaries. Wider knowledge
from memory or the map remains separate from current sight.

The current truth about a known entity is read when planning and again when
executing, except at a knowledge rung's root, where the app's beliefs replace
remembered slots or supply typed components ([movement.md](movement.md)).

Non-entity parameter domains are explicit. Finite symbols may be enumerable;
non-enumerable text must be supplied and is never invented by the planner.

## Planning and execution

The Layer 0 planner searches forward from the world. At each modeled node it forms every
applicable label: each admitted affordance with each tuple of Known values and
earlier results, checked by the same liveness, gate, and guard function the
performer runs. Each label's canonical successors apply its declared effects to
modeled state. A delete relaxation of the goal orders the search and cuts
nodes that cannot reach the goal in time. The search returns the first route it
reaches at its exact cost under the app's `Weights`. A cheaper route can
exist. A plain query bounds actions. A travel request bounds levels and
expands each walk into individual actions. See
[planner.md](planner.md).

Execution calls the same app implementation as a player command or pointing
action. It first revalidates that every entity input is live, then rechecks the
gate and declarative guards before following the declared resolution mode.
Planning checks guards among known entities. Execution checks guards in the
live world and the goal among entities the actor currently perceives. A
dead input blocks dispatch. A step is stale only if its dispatch checks
pass but no successor exists. Both trigger replanning. Live inputs, an admitting gate,
and true guards require a deterministic affordance to commit; refusal after that point is
a contract violation, reported as an error. A contested failure triggers
replanning from live state. A perform error stops the pursuit without replanning.
[Direct predictions](../affordance-contracts.md#modeled-state) can bind
ordinary results from app candidates. Layer 0 admits guarantees alone and requires Create for every result.
X1 [binds inputs and rejects impossible prefixes](planner.md#layer-1-query),
searches over intent, ordinary results and templates and supports
[fixed-label replay](planner.md#revalidating-a-fixed-sequence). Both planners exclude opaque affordances.
A completed search with no route lets a drive give up a goal. Exhaustion
and the replan limit report separate outcomes.

Planning is single-actor. A step always names the planning `Actor`; it never
silently schedules another entity's action. Cooperation is modeled as an affordance
the actor can attempt, such as `ask_to_give(item, holder)`, with structural conditions
such as an `Obeys` relation and `Contested` resolution for the other entity's
choice. This keeps authority and causal responsibility explicit.

## Gauges

[Gauges](../gauges.md) expose named values from live or modeled observations.
Measures support ordered comparisons and strict directional effects.
Attributes support equality and inequality. Direct successors model gauge
effects. The X1 query uses these successors.

State about a relationship is represented on a reified relationship entity. For
example, an attitude entity relates an owner to a subject and carries an
`Affinity` gauge. This keeps gauges unary while supporting dyadic social state.

## Routes are transient

Routes, steps, and result bindings are runtime values. They do not embed in
persisted `Intent` or `Program` components. The app lowers each step
directly through its affordance implementation.

This keeps the dependency direction clean:

- `musce_action` owns the shared representation and the mutation path;
- `musce_agency` depends on it for generic planning;
- the app depends on both and supplies concrete content and execution.

## Authoring

The canonical AST defines the semantics, and the normal app-facing authoring
surface is a Rust-embedded `affordance!` description language. Its typed signature
declares inputs. Guarantees, intent and outcome rows declare result roles
and effects. `resolution` states the commit policy. `execute` names an ordinary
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

- [affordances.md](affordances.md): concrete signatures, effects, and
  execution.
- [preconditions.md](preconditions.md): terms, the condition algebra, and input
  binding.
- [planner.md](planner.md): admission, query validation, labels, and the
  bounded forward search.
- [arbiter.md](arbiter.md): goal selection and the incumbent goal.
- [execution.md](execution.md): result-aware execution and contested replanning.
- [drives.md](drives.md): urgency-producing app policy.
- [planning-manager.md](planning-manager.md): when actors replan and where
  planning runs.
- [movement.md](movement.md): walks found by graph search, and knowledge rungs
  (built; the reference memory and search built, the truth rung proposed;
  common knowledge is app policy).
- [goal-commands.md](goal-commands.md): `go home` as a player goal, and the
  engine seams it uses.
- [../affordances.md](../affordances.md): engine-owned canonical representation.
- [../affordance-authoring.md](../affordance-authoring.md): Rust macro syntax and
  generated typed handler interface.
- [../affordance-contracts.md](../affordance-contracts.md): applicability,
  resolution modes, and behavioral guarantees.
- [../gauges.md](../gauges.md): quantitative state model.

## A controlled session as a drive

> Status: built, for typed and pointed commands and the one goal command,
> `go home` ([goal-commands.md](goal-commands.md)).

A player's commands run through the
[command queue](../command-dispatch.md#the-command-queue): in order, at one
action per actor per tick, the pace the [planning manager](planning-manager.md)
gives an NPC. For these commands the player is the planner. A refused command
drops the commands behind it, and the player replans by typing. A controlled
body's NPC pursuits are released, so its drives do not compete with the player.

The queue stores commands, not routes. Each command resolves its names when it
runs. A single `go` line can supply multiple steps. The player's `stop`
clears waiting commands and releases the active pursuit immediately.

`go home` hands the route to a home set with `sethome` to the planning manager,
which runs it one action per tick under the player's verdict. It is the only
goal command; see [goal-commands.md](goal-commands.md).

Rendering reads two seams: the command, which is what the actor set out to do,
and the event a commit emits. Event payloads stay domain data, so the text
renderer projects them.

## Deferred

- Unbound finite-symbol input enumeration with the first planned affordance that
  requires it.
- The truth rung, a memory cap, and remembered components; see
  [movement.md](movement.md).
- Persisted pursuit continuity with a restart-continuity consumer.
- Per-actor weight learning with an actual learning policy.
- Non-Rust authoring with a content author or hot-reload requirement.

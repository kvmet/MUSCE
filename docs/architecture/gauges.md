# Gauges

> Status: Rust evaluates gauges and builds [predicted successors](../proofs/affordance-planning/x1-02-transitions.md).
> The contract oracle checks strict shifts. The X1 query accepts gauge
> goals, guards and effects. [X1 pursuit](agency/execution.md#x1-pursuit)
> checks active promises before narration.

## Registered values

A gauge reads one entity at one observation. Its result is a registered
`GaugeRegionId` or absence. The app owns the backing data and the rule
that chooses a value. Unknown IDs, failed reads and outputs outside the
registered set are errors. A nonlive entity has no reading. A live entity
may also have no reading.

A `GaugeId` identifies one nonempty vocabulary of distinct values.
Names are stable IDs. Display text plays no part in comparison.

- A measure orders its values in declaration order. For example, Load
  uses `empty < light < heavy`.
- An attribute such as Colour admits equality and inequality. Registration
  order has no meaning for an attribute.

## Conditions

`Condition::Gauge` names the subject, gauge and a `GaugeTest`.

| Test | When it holds |
| --- | --- |
| `Is(v)` | The reading is present and equals v. |
| `IsNot(v)` | The reading is absent or differs from v. |
| `IsSet`, `IsUnset` | The reading is present or absent, respectively. |
| `AtLeast(v)`, `AtMost(v)` | A measure has a reading on the named side of v, including v. |
| `Compare(op, other)` | Both subjects have readings of this gauge and the comparison holds. |

`Eq` and `Ne` apply to either kind. `Lt`, `Le`, `Gt` and `Ge` require a
measure. With an absent reading, even `Ne` fails. Combine `IsSet` and
`IsNot(red)` to require a known colour other than red. Combine existence
with `IsUnset` to require a live subject lacking a reading.

Validate the signature, all input bindings and every term and condition
before testing a gauge formula. Check both subjects of a comparison. A false guard or empty witness domain
cannot hide an invalid test. Once validated, evaluation short circuits
in formula order. An encountered reader error ends the check.

## Authoring

Gauge conditions use registered IDs. The macro accepts these forms.

```rust
item.gauge_is("colour", "red")
item.gauge_is_not("colour", "blue")
item.gauge_is_set("colour")
item.gauge_is_unset("colour")
Actor.gauge_at_least("health", "critical")
Actor.gauge_at_most("load", "light")
Actor.gauge_compare("load", Lt, target)
```

`Eq` and `Ne` compare two defined readings. `Lt`, `Le`, `Gt` and `Ge`
require a measure. Negation swaps `is` with `is_not` and `is_set` with
`is_unset`. Negated bounds and comparisons would also accept absent
readings, so the macro rejects them.

## Readers

Register gauges on the [state registry](../../musce_action/src/state/gauges.rs).

- `register_gauge` supplies an opaque app callback on the live world.
  `Node::observed` borrows the world and registry for one observation.
  Branches share the first read of each original slot, including absence
  and errors. The meter charges once for the observation and once per
  gauge read, including repeat reads. `Node::new` lacks this snapshot and returns
  `GaugeAtModeledState` if a read needs an original opaque value.
- `register_derived` supplies a list of dependencies and a callback on
  `GaugeInputs`. Register dependencies first. A reader can only depend on
  earlier gauges, including gauges used to select query members. This
  rules out cycles. Reading an undeclared input is an error.
  The first failed input read stops evaluation even if the callback discards
  the error. Only a failed meter charge can signal exhaustion.
- The callback can enumerate live identities, check component presence,
  follow a relation, project a fixed field, or read another gauge.
  Readers must terminate. Declare every dependency that affects membership.
  Equal [inputs](../proofs/affordance-planning/lean-coverage.md#x1-reader-dependencies)
  for one subject give equal readings. Witness limits apply only to formula locals.

`FixedField` projects a value from a typed component. A modeled node
checks presence first. A typed belief supplies the component when present.
Otherwise the node reads the [template](affordances.md#creation-templates)
for a new entity or the borrowed world for an existing entity. A present
component without its value is an error.

A belief can remove a component. Adding a component with fixed fields
requires its value. Use `Node::believe_component` to add or replace one.
After native repairs, every survivor keeps its [fixed inputs](../proofs/affordance-planning/x1-02-transitions.md#fixed-input-construction),
including absence. The rule covers entities born in earlier steps.
The meter charges once per component edit checked in each candidate.
Registration rejects a predicted component assignment on a Create result
if the component supplies a fixed field and the template lacks its value.
Successors repeat the check because constants can alias Create results.
The [effect oracle](affordance-contracts.md#behavioral-oracles) checks fixed
inputs across a commit. Each declared projection queries the entities
carrying its component before and after the action. Compare the union of
both sets of keys on surviving old subjects. This detects additions,
removals, replacements and in-place edits even when every gauge stays
equal. Births and deaths owe no preservation. X1 checks preservation on commit.

A fixed projection must implement `Eq + Send + Sync + 'static` so an
[owned prediction](agency/planner.md#retaining-predictions) can keep the
exact value after the world borrow ends. The value must stay independent
of later component edits. Multiple readers declaring the same projection
share one entry per subject.

## Inventory load

The [reference reader](../../musce_ref/src/inventory.rs) applies to
players, creatures and containers. It sums the mass of direct contents
marked `Item`. An item without an explicit `Mass` contributes one unit.
Zero reads Empty, one or two units read Light and larger loads read Heavy.
The app counts a held container only if the container is an item. Contents
inside it contribute to that container's own reading.

Moving a book of mass two from an actor carrying a coin into an empty
chest leaves both loads Light. The same reader computes both sides from
containment in a hypothetical node and from the live world after the move.

## Gauge effects

`target.set_gauge("health", "hurt")` requires the final named reading.
`target.clear_gauge("health")` requires absence. Both work on attributes
and measures. A shift requires a measure. All active clauses constrain the
same pair of readings. Repeated shifts require only one strict change.

A shift must cross a region boundary in the given direction with both
readings defined. For example, adding a book to a Heavy inventory cannot
satisfy `Up` even if the total mass increases.

After native repairs, direct successors group clauses by entity and gauge.
An explicit opaque assignment or clear overrides a birth default. A shift
tries every compatible value nearest first. Slots follow entity and gauge
ID order, with the last slot varying fastest. Only absence survives death.

For each [joint assignment](../proofs/affordance-planning/x1-02-transitions.md#joint-gauge-enumeration), derived clauses test the complete candidate. Readers
recompute on demand from that node. A failed test discards the combination.
The meter charges rejected choices too. Reader errors abort construction.

## Quantities about relationships

Gauges are addressed by one entity. Quantitative state about a pair is represented
by reifying the relationship:

```text
RelationTargetIs(attitude, Owner, Alice)
RelationTargetIs(attitude, Toward, Bob)
GaugeAtLeast(attitude, Affinity, Fond)
```

The attitude entity can carry the backing component and expose other
gauges such as trust or fear.

An action that praises Bob binds the same `attitude` parameter and advertises:

```text
ShiftGauge(attitude, Affinity, Up)
```

Term identity ensures the action changes the attitude entity named by the goal.

## Reference health vertical

The engine defines none of Health, damage, combat, or death. The reference app
stores `Health { current, max }`, registers a monotone `health` evaluator, and
partitions the normalized range into `depleted < critical < hurt < sound`.
Normalization uses floor scaling, clamps positive health to at least level 1, and
reserves level 255 for full health. Only zero health maps to `depleted`.
Its canonical `attack(target)` affordance advertises
`ShiftGauge(target, health, Down)` and guarantees that every successful strike
crosses at least one region boundary. A gauge planner could therefore repeat
attacks to reach `GaugeAtMost(target, health, depleted)` without knowing hit points or damage
arithmetic.

Reaching `depleted` sets hit points to zero as part of the strike. A separate app
system reacts to that threshold and destroys the entity with a `Destroy`
mutation through `apply`. This keeps the attack's advertised effect unconditional: ordinary
attacks do not falsely promise that every hit destroys its target.

## Planner and perform obligations

The planner must match the same subject and gauge ID. The current
region and threshold select the direction. The horizon limits route
length and the meter limits search work. The number of regions gives
no bound on attempts across replans.

For a live subject with a defined reading, count the boundaries left to
one inclusive measure threshold. Each progress commit removes at least one.
Add back every boundary lost to adverse outcomes or changes between turns.
The [C2 bound](../proofs/affordance-planning/x1-03-proof.md#x1-t33-progress-with-interference-c2)
uses these counts only in the proof and [tests](../../musce_agency/src/manager/tests/x1/progress.rs).
A miss can repeat indefinitely. Loss of the reading ends the bound.

Perform rechecks gauge guards before commit. In tests and X1 pursuit the oracle checks
that a promised shift crosses a boundary in the required direction.
`EffectOracle` captures potential shifts in guarantees and outcome rows.
It reads actor, input and constant subjects directly and scans live identities
for result subjects. The selected row determines which readings to check.
A missing reading on a selected shift fails with the effect index and phase.
A birth has no before reading, so registration rejects a shift on that role.

## Relation to the other docs

- [affordances.md](affordances.md): the complete condition/effect algebra and
  typed term representation.
- [agency/preconditions.md](agency/preconditions.md): the condition algebra and
  input binding.
- [agency/planner.md](agency/planner.md): gauge goals and pricing in the X1 query.
- [ecs-and-relations.md](ecs-and-relations.md): stored truth and reified
  relationships.

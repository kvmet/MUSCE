# Gauges

> Status: [X1 Section 1](../proofs/affordance-planning/x1-01-state-and-evaluation.md)
> has live and modeled evaluation in Rust. Strict directional effects are
> checked by the contract oracle. The planner still excludes gauge goals,
> guards and effects pending [transitions](../proofs/affordance-planning/x1-02-transitions.md)
> and [execution](../proofs/affordance-planning/x1-03-execution.md).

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
  `Node::observed` captures opaque readings before hypothetical edits.
  Clones share the projections. A missing projection at a modeled node
  raises `GaugeAtModeledState`. A captured absence is a valid projection.
- `register_derived` supplies a list of dependencies and a callback on
  `GaugeInputs`. Register dependencies first. A reader can only depend on
  earlier gauges, including gauges used to select query members. This
  rules out cycles. Reading an undeclared input is an error.
  The first failed input read stops evaluation even if the callback discards
  the error. Only a failed meter charge can signal exhaustion.
- The callback can enumerate live identities, check component presence,
  follow a relation, project a fixed field, or read another gauge.
  It must terminate and give the same answer for the same subject and
  declared inputs. The app must include all inputs that affect membership.
  The formula's witness domain only restricts local variables.

`FixedField` identifies a projection of one app component. A modeled node
checks presence at that node and projects the field from the borrowed
world for existing entities or the [template](affordances.md#creation-templates)
for new entities. A missing value for a present component causes an error.
Registration rejects a predicted component assignment on a Create result
if the component supplies a fixed field and the template lacks its value.
After binding, successor construction repeats this check for each new
identity because a constant can name the same entity as a Create result.
Enforcement across committed writes belongs to X1 Section 3.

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
The actor can leave the chest outside its witness domain without changing
the chest's contents.

## Gauge effects

`target.set_gauge("health", "hurt")` requires the final named reading.
`target.clear_gauge("health")` requires absence. Both work on attributes
and measures. A shift requires a measure. All active clauses constrain the
same pair of readings. Repeated shifts require only one strict change.

`ShiftGauge` requires a measure. A committed `Up` or `Down` shift must
cross at least one region boundary with both readings defined. A hit
that leaves the same region fails that contract. A derived reading can
also change when an action changes membership or another declared input.

## Quantities about relationships

Gauges are addressed by one entity. Quantitative state about a pair is represented
by reifying the relationship:

```text
RelationTargetIs(attitude, Owner, Alice)
RelationTargetIs(attitude, Toward, Bob)
GaugeAtLeast(attitude, Affinity, Fond)
```

The attitude entity may carry the backing component for affinity and may expose
other gauges such as trust or fear. This follows the relation layer's general
approach to richer many-to-many state: the relationship becomes an entity with
ordinary relations and components.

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

The planning obligations are Extension 1 design; the perform obligations are
built.

- Matching a shift to a threshold requires the same subject and gauge ID.
- The current region and threshold select the required direction.
- A committed directional effect moves to a strictly different qualitative region
  in that direction.
- The horizon limits route length in levels. The meter limits search work.
  The region count gives no bound on attempts across replans.
- Perform rechecks any gauge guard before the action commits.
- In contract tests, the oracle checks both readings for the selected entity
  and verifies strict movement in the advertised direction.
- Staying in the same region or moving oppositely is metadata drift and fails the
  oracle.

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
- [agency/planner.md](agency/planner.md): the planner, which admits no gauge
  vocabulary.
- [ecs-and-relations.md](ecs-and-relations.md): stored truth and reified
  relationships.

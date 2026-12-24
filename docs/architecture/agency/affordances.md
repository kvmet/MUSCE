# Affordance Instances and Execution

> Status: **built for the reference categorical and directional actions.**
> Concrete app affordances use the engine-owned input/result and functional
> state-slot representation described in [../affordances.md](../affordances.md).

Every front end shares the same affordances. A text command, a clicked control,
a script, and the planner may bind an affordance differently, but all produce
the same action and run the same app implementation.

## Signature, model, and implementation

A concrete affordance carries:

- a name and typed affordance-local input/result signature;
- ordered guards over the closed condition algebra;
- declared effects over the matching effect algebra;
- a deterministic, contested, or opaque resolution mode;
- an authority gate;
- a typed narrator;
- an app implementation that commits the action and returns results.

Cost is not intrinsic to the affordance. The app's `Weights` reads the query's
snapshot, the planned prefix, and the planned action, so a weight may vary by
actor and selected inputs.

The declared effects are unconditional promises of every successful action.
Execution does not interpret them as structural commands. The shared performer
checks the gate and guards, then calls the app implementation to resolve the
declared mode and commit through the `Mutation` vocabulary. A deterministic
implementation cannot add another applicability refusal.

## Reference signatures

The signatures describe action occurrences without imposing global participant
roles:

| Affordance | Parameters | Successful state change |
|---|---|---|
| `take` | `item: Entity` | loose item moves from the room to the actor |
| `take_from` | `item: Entity`, `container: Entity` | item moves from that container to the actor |
| `drop` | `item: Entity`, `destination: Entity` | item becomes contained by destination |
| `give` | `item: Entity`, `recipient: Entity` | item becomes contained by recipient |
| `put` | `item: Entity`, `container: Entity` | item becomes contained by container |
| `go` | `exit: Entity`, `destination: Entity` | actor becomes located at destination |
| `open` | `door: Entity` | `Locked` is removed from door |
| `unlock` | `door: Entity`, `key: Entity` | `Locked` is removed from door |
| `eat` | `food: Entity` | food loses `Edible`; actor gains `Fed` |
| `hang` | `item: Entity`, `support: Entity`, `fastener: Entity` | item's mounted relation slot is assigned to support |
| `say` | `text: Text` | no persistent effect; emits speech |
| `craft` | input `material: Entity`; result `product: Entity` | product is created and categorized |

The planner can retrieve a known item from a known container, including a
magpie's nest. Both `take_from` and `put` require a shared locus and a
container distinct from any room or being. The item must be directly inside
the source container for `take_from` or directly held for `put`. The contested
handlers check that the actor carries the container or the container sits on
the room floor. Before moving the item, `put` also checks that the actor can
still see both participants. A container changing hands can block either plan.

For `give`, the actor must hold the item directly. The recipient must be
someone else with `GiftRecipient` directly in the actor's room. The handler
checks that the actor can still see the item and recipient before moving
the item. The marker allows immediate transfer without a separate acceptance.

Names such as `item`, `recipient`, and `fastener` are local documentation. The
engine sees typed parameter ids. Alternate grammar can bind the same signature:

```text
hang {item} on {support}
decorate {support} with {item}
```

The preposition is parser syntax, not a generic action field.

## Worked examples

### Delete the entity actually controlled

```text
delete(target: Entity)

requires:
    HasComponent(target, Picture)
    RelationTargetIs(target, ControlledBy, Actor)

effects:
    Destroy(target)
```

`target` names one entity in every requirement and effect. The actor must
therefore control the exact entity being destroyed, not merely some entity
bearing `Picture`.

### Hang with an inferred fastener

```text
hang(item: Entity, support: Entity, fastener: Entity)

requires:
    RelationTargetIs(item, ControlledBy, Actor)
    RelationTargetIs(fastener, ControlledBy, Actor)
    HasComponent(support, HangingSurface)
    HasComponent(fastener, Fastener)

effects:
    SetRelation(item, MountedOn, support)
```

A parser may bind `item` and `support` while the actor's knowledge supplies
`fastener`. The action contains all three inputs before execution. If
the fastener is consumed, the same parameter appears in `Destroy(fastener)`.

### Speech as an executable, non-planning affordance

The reference `say(text: Text)` requires the actor to be in a room. The
handler refuses blank text. The schema uses `Opaque` because the guard
vocabulary cannot test text content. Speech has no persistent effects and
the planner never invents words. Commands and scripts supply the text.
After a commit the narrator sends each listener a filtered `Said` observation
under the [hearing rules](../command-dispatch.md#per-witness-narration).

## Binding paths

Each front end produces a partial input substitution:

- A text parser binds the parameters named by its grammar.
- A pointing client binds the selected entity to the parameter declared by the
  offer and supplies further picks as needed.
- A planner binds each Entity input from known entities and earlier results.
- A script may provide every input directly.

Entity parameters left open may be solved against entities known to the actor.
Non-enumerable inputs such as `Text` must already be bound. An `Action` is created
only when every input has a value of the declared sort. Results (`ActionResults`)
are absent until the action commits; offers never request them.

No front end receives special permission from having resolved a value. The
action runs the gate, guards, and declared resolution contract through
the shared performer.

## Effects and mutations

The condition/effect algebra mirrors the planner-relevant dimensions of the
mutation set:

- functional relation targets;
- component presence;
- derived enclosing locus;
- entity existence;
- qualitative gauge thresholds and strict direction.

The mapping need not be one mutation per affordance. `eat` may destroy a
food entity and alter a backing hunger component; its planning effects are
`Destroy(food)` and `ShiftGauge(Actor, Hunger, Down)`. Conversely, speech emits an
event and applies no mutation.

Executable-oracle tests bind the affordance's inputs and run its real
implementation. A deterministic applicable action must commit, every result must
have its declared sort, every advertised slot assignment must hold afterward, and
every gauge shift must cross into a different registered region in its
advertised direction. Contested affordances are checked across successful
outcomes; opaque affordances have no planner contract.
This prevents metadata from drifting from gameplay truth.

## Guards and resolution

Possession, control, locus, and categorical component presence are planner
conditions; qualitative gauge thresholds join them with Extension 1. A condition
whose state slot no action changes is still declared as a guard and filters
actions.

For a deterministic affordance, bound inputs whose entity values are live plus
an admitting gate plus true guards require a commit. A normal refusal or
structural failure is contract drift. A contested affordance may fail a valid
attempt and trigger replanning. An opaque affordance may apply richer unmodeled
rules, but it never plans. A
containment-cycle check belongs to the declared acyclic relation transition
semantics, which both the planner and the mutation path enforce.

Effects describe only what every successful commit guarantees. A consequence that
fires only at a threshold or on some outcomes is a reaction to a guaranteed state
change, not a conditional affordance effect.

## Indexes over affordances

The registry indexes affordances by id for commands, pointing, scripts, and
the driver's dispatch. The planner walks every registered schema in id order and
skips the schemas the admission rule rejects. The registry also builds an index
by effect shape, which no planner reads.

## Authoring surface

App content normally declares an affordance with the Rust-embedded `affordance!`
description language. It resembles a typed function signature with a logical
contract:

```rust
affordance! {
    encourage(attitude: Entity) {
        requires {
            attitude.has_component(InterpersonalAttitude)
                => "That attitude cannot be influenced.";
        }

        effects {
            attitude.shift_gauge("affinity", Up);
        }

        gate Open;
        resolution Deterministic;
        execute musce_ref::act::encourage;
        narrate musce_ref::act::narrate_encourage;
    }
}
```

The procedural macro generates typed input/result structs, execution and narration
adapters, and registration metadata, then lowers the logical declarations into the
canonical AST. Each `requires` entry pairs a condition with its ordered execution
refusal reason; the planner consumes the condition and ignores the prose.

```text
             Rust affordance! declaration
                         ↓
typed handler adapter + canonical affordance representation
                         ↓
          validation, binding, and execution
```

Convenience forms are syntax-level expansions, not new predicates. For example,
`same_locus(Actor, item)` lowers to two canonical `AtLocus` constraints sharing an
existential local. No authoring surface may introduce opaque planner callbacks or
bypass schema validation.

The canonical representation remains independent of Rust macro syntax. A future
data file or scripting language may lower to the same AST, but it does not define
a parallel condition/effect model.

## Relation to the other docs

- [../affordances.md](../affordances.md): canonical engine representation,
  guards, gates, and registration validation.
- [../affordance-authoring.md](../affordance-authoring.md): complete Rust macro
  syntax and generated handler interface.
- [../affordance-contracts.md](../affordance-contracts.md): applicability,
  resolution modes, and executable oracles.
- [preconditions.md](preconditions.md): the logical algebra and binding rules.
- [planner.md](planner.md): admission, labels, and the forward search.
- [../mutations.md](../mutations.md): structural commit path and atomicity.

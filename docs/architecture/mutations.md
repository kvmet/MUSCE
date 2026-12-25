# Mutations and `apply`

> Status: **built.** The structural vocabulary, canonical action
> performer, typed narration, runtime registry injection, and reference consumer
> migration are complete. The engine
> owns the mutation path
> (`Mutation::Move`/`Relate`/`Unrelate`/`Create`/`Destroy`/`SetComponent`/`RemoveComponent` +
> `apply` + `ApplyError`), the `CommandTable` lookup and registration, `Ctx` and
> its emit API, and the sim-side audience resolver (`musce_action`), plus the
> shared vocabulary (`musce_proto`). The app content (the verbs `look`, `go`/bare
> direction, `take`, `drop`, `put`, `eat`, `give`, `attack`, `say`, `help`, name
> resolution, the seed world, the
> takeable rule, and the `@play` actor policy) lives in the reference app
> `musce_ref`,
> which builds the `App` the runtime is parameterized over (see
> [engine-and-app.md](engine-and-app.md)). This document covers `apply`,
> the mutation vocabulary, and atomicity; the structural-fact/reaction
> channel is in [facts.md](facts.md); the
> command/action boundary, the dispatch registry, and the `Event` output channel
> are in [command-dispatch.md](command-dispatch.md), and the type-erased reflection
> primitives and the admin/builder `@`-verbs that ride them
> (`@tel`/`@goto`/`@summon`/`@create`/`@dig`/`@set`/`@destroy`/`@purge`/`@possess`/
> `@unpossess`) are in [admin-verbs.md](admin-verbs.md).

## Mutation is the only thing that changes the world

`Mutation` is the single vocabulary of world change. Several *sources* produce
mutations; one function, `apply`, writes them:

- an affordance handler, run when a player's command, a pointed `Perform`, a
  sequence beat, or an agent performs an action
- a sequence beat's rule-free self-`Destroy` (see `sequences.md`)
- a system or an admin verb

```
apply(world, mutation) -> Result<EntityId, ApplyError>
```

`apply` is **structural only**: it calls the typed mutator and enforces only
the invariants that hold for every source (the entity exists, the relation stays
acyclic), returning the mutation's subject `EntityId`, or `ApplyError` on a
structural violation. It runs no gameplay rules and emits no perception events;
the mutation set is just the typed reflection of the `World` mutators.

### The structural-fact channel

Structural mutations emit typed **facts** (`Destroyed`, `Moved`, `LocusChanged`) for
app logic to react to, drained once per tick into `SystemCtx::facts`. A fact is an
*observation* of a mutation, not a mutation, so the rule that a mutation is the only
thing that changes the world still holds: a reaction reads facts and may produce
its own mutations, but the fact stream changes nothing on its own. The channel,
its selection principle (a fact recovers only what a reaction cannot reconstruct
by querying the post-mutation world), each fact's shape, and why most mutations
emit none are in [facts.md](facts.md).

Gameplay rules and perception prose live one layer up, in affordance
implementations. An **action** (`Action`) is an affordance id, actor, and
complete typed input array. Text parsing, pointing, scripting, and planning all produce
that same form; a committed action returns typed results. The shared
performer checks the gate and declarative guards before calling the implementation.
A deterministic affordance must then commit; contested resolution is the explicit
failure mode, and an opaque affordance is excluded from planning. Rules do not move
into `apply`: each primitive stays atomic and rule-free, `apply` owns
structural truth, and affordance contracts own gameplay meaning.

`PerformCtx::spawn_result` uses [creation templates](affordances.md#creation-templates).
A role without a template returns `ApplyError::MissingTemplate`. The helper
checks link types and live targets before allocating an identity.

**Narration is shared too, one layer higher.** An affordance's typed narrator
receives its actor, generated input fields, and successful result fields, so prose
does not depend on universal participant roles. The canonical performer invokes
that narrator after every successful commit, so a text command, clicked control,
script, and autonomous agent narrate the same affordance identically. A verb owns
only parsing and name resolution; a planner or system supplies the same typed
action through `SystemCtx::perform`. First-person is **entity-addressed** (`to_entity(actor)`, not
`to_connection`), so it follows embodiment: it reaches a self-acting player, a
piloting player through the body they drive, and no one for a connless NPC, while
each witness receives its own view. Callers cannot suppress or replace
an affordance's narration. Different behavior is a different app-defined
affordance, optionally distinguished by an actor-kind guard. `NarrationCtx` carries the
pre-commit observations captured by the performer plus post-commit world access,
so `go` can address departure and arrival loci without hiding location state in a
caller-owned side channel or recomputing the vanished source after movement.

A **command** is what a player tells their actor to do, and it may be refused. A
verb parses it into an action (`Action`) and performs it; the affordance's
handler makes the `Mutation`s. The command/action boundary,
the `CommandTable` registry that dispatches a parsed command to a verb, and the
`Event` output channel verbs emit into are covered in
[command-dispatch.md](command-dispatch.md). This document covers the mutations
those handlers make.

## Three buckets

Sorting everything into three buckets keeps the layering clear:

1. **Mutators** (the `World` API, not player-facing): `spawn`, `despawn`,
   `relate`/`unrelate`, `insert`/`remove`/`set` component. The machine
   instructions, mostly built already in `world.rs`.
2. **Gameplay verbs** (rule-checked, event-emitting): containment affordances (take, drop,
   give, put, go) and app-state affordances such as attack. They compile to mutators and emit perception
   events.
3. **Admin verbs** (permission-gated, rule-bypassing by design): `@create`,
   `@destroy`, `@dig`, `@tel`/`@goto`/`@summon`, `@set`. They compile to the same
   mutators, directly, skipping gameplay rules. A builder spawning a sword should
   not run through "can you reach and take this."

Both kinds of verb use the same mutators when changing the world.
`@set`/`SetComponent` lives in bucket 3,
mapping straight to the component-insert mutator the way `@tel` maps to
`move_entity`. Gameplay never calls the generic setter.

## The mutation set, and verbs as sugar over it

The mutation vocabulary is small and purely structural:

- `Move(entity, into)` — all containment movement
- `Relate(source, target, kind)` / `Unrelate(source, kind)` — functional
  non-containment relationship assignment and clearing;
  `Move` is the containment face of `Relate`
- `Create` / `Destroy`
- `SetComponent / RemoveComponent`

Every mutation names a live subject. `Destroy` returns
`ApplyError::NoSuchEntity { operation: Destroy, entity }` instead of inheriting the
typed despawn mutator's idempotent no-op; type-erased `Unrelate` likewise rejects a
missing source after resolving its relation kind. Relation errors retain the kind,
the missing endpoint role, or the source/target that would close a cycle, so a
structural failure says what operation and identity need correction.

Most verbs are parse-layer sugar that resolve to one mutation by computing a
destination and applying a rule predicate. Containment movement is the clearest
case: a room is just another container, so drop is give-to-the-room. All of these
are one `Move`:

| Verb | Mutation | Destination it computes | Rule |
|------|----------|------------------------|------|
| `take <i>` | `Move` | into me | takeable and on the room floor |
| `take <i> from <c>` | `Move` | into me | takeable and directly in a reachable container |
| `drop <i>` | `Move` | into my container (room) | I hold it |
| `give <i> to <who>` | `Move` | into `who` | held item, another `GiftRecipient` directly in the room, both visible |
| `put <i> in <c>` | `Move` | into container `c` | I hold `i` directly, see both objects and can reach `c` |
| `@tel <t> <dest>` | `Move` | into `dest` | admin |
| `@goto <t>` | `Move` | into `enclosing_locus(t)` | admin |
| `@summon <t>` | `Move` | into `container_of(me)` | admin |
| `@create <kind>` | `Create` | spawn, then `Move` into my room | admin |
| `@destroy <t>` | `Destroy` | `despawn(t)` | admin |
| `@dig <dir> [name]` | `Create` + `Relate` | spawn a room (a `Locus`), then `Create` + `Relate` an exit entity each way | admin |

The reference `take`, `take_from`, `drop`, `put`, `eat`, `give`, and `go` rows are app-defined
canonical affordances. Admin rows intentionally remain direct privileged uses of
`apply`.

The `say` affordance commits with no mutation. Its narrator sends speech
to each listener. The sim resolves the audience for each `Event`. The
Event channel and its audience model are covered in
[command-dispatch.md](command-dispatch.md).

## Atomicity: validate, then commit

Every action is shaped validate -> mutate -> narrate. The shared
performer evaluates gate and guards, the typed handler mutates and returns results,
and the typed narrator emits only after the commit. The boundary between validate
and mutate is the commit point. **All permitted failures precede the first
mutation, and the mutate phase is infallible by construction.** On the single sim
thread with exclusive `&mut World` this makes an action atomic for free: no
concurrency can interleave it, and there is no failure point partway through to
unwind. The engine therefore needs no transactions, rollback, or two-phase commit
inside a tick, and we deliberately do not add them. This is a standing decision,
not a missing feature; see the README principle.

For a deterministic affordance, the shared gate and guards are the complete
gameplay validation phase. An implementation that refuses afterward violates its
contract. A contested handler may refuse before the first mutation. A
gameplay failure can also commit. Every commit must satisfy the guarantees
and any promises of the reported outcome. Intent guides prediction only.
Threshold-triggered or delayed consequences belong to reactions.

A handler that still cannot complete its commit reports `Failed(diagnostic)`,
never a refusal or a panic. The performer returns it as
`PerformError::HandlerFailed` in every resolution mode, so the caller stops
instead of treating the attempt as declined. A write made before the failure
stays: the error stops the caller and is not rolled back.

`relate` in `world.rs` already embodies this: it returns `Err` for missing
entities and cycles up front, and only then runs `remove_source` / `insert_one` /
`add_source`, none of which can bail.

Two consequences:

- **Reactions respond, they do not refuse.** A trap firing on entry does not
  un-move the entity; it reacts to a move that already committed, possibly by
  issuing a new Move to throw it back out. "You cannot enter" must be a pre-commit
  rule, not a post-event reaction. The refuse/react split is exactly the
  validate/mutate line.
- **Compound verbs front-load every check.** `@dig` creates a room and two exit
  entities. No concurrency can split it, but exhausted identity capacity after the
  room exists would leave a partial result. It checks capacity for all three new
  identities before the first mutation, then the mutation sequence runs clean.

## No command buffer needed

ECS command buffers (Bevy `Commands`, flecs deferred mode) are exactly the mutator
set, buffered and flushed at a sync point because structural changes are illegal
during parallel system iteration. With no auto-scheduler (see `concurrency.md`),
the sim thread runs ordered systems with exclusive `&mut World`, so a mutation
changes the world directly and immediately inside `apply`. The deferral
machinery those engines need does not arise here.

## Recovery and event history

Recovery restores stored world state. Delta snapshots capture mutations from
commands, systems, and reactions through the `World` dirty tracking boundary.
The [durability investigation](production-hardening-durability.md) will compare
save cadence with a state-delta journal only if measurements justify one. Recovery
must not rerun affordance handlers or repeat narration and external operations.

A durable chat/experience log would be a separate consumer of the Event stream.
Defer it until an application needs durable history. Choose a versioned log format
with that consumer: once event text is stored, changing its shape requires a
migration.

## Where it lives

The verbs, the seed world, and name resolution are app content and live in the
reference app crate `musce_ref`, over the world queries and the public command
surface the engine exposes. `musce_action` is pure engine mechanism: the
mutation path, the `CommandTable` lookup and registration, `Ctx` and its emit API, and
the audience resolver. See [engine-and-app.md](engine-and-app.md).

`Ctx` is constructed from one `Caller` carrying actor, connection, and the
account-scoped `Verdict`. The command table checks that verdict before invoking the
verb; the verb retains read-only `verdict`, `permits`, and `is_su` access for
scoped rules a flat command gate cannot express. Authority therefore follows the
account, never the actor body, through both dispatch and verb code. `Caller`
remains private inside `Ctx`; verbs read `actor()`/`conn()`/`verdict()` but cannot
rewrite one principal field independently of the others.

The action layer is its own crate, `musce_action`, depending on `musce_core` and
`musce_proto` and free of `tokio`, so it stays pure synchronous logic and fast to
test. The wire vocabulary (`Incoming`/`Input` in, `Outgoing`/`Output` out,
`EventKind`, `ConnectionId`) lives in a small `musce_proto` crate shared by
`musce_net` and `musce_host`. The semantic authoring form verbs and narrators emit,
`Event` and its world-addressed `Audience`, lives in `musce_action` itself, since
it references world entities and never crosses to net. The resolver turns it into
`Delivery`s, also defined in `musce_action`. A `Delivery` is the action layer's
only output: it has no form for closing a connection or answering a typed
client message, so no verb, handler, or narrator can do either. `musce_host`
wraps each `Delivery` as an `Outgoing` event. The action layer never depends on the transport. `musce_host` invokes the dispatcher and holds
no command knowledge.

## MVP starting set

Engine mutators are already built; they stay `World` methods. The `Mutation` enum
is only as large as the verbs need. The first slice (built) is deliberately
minimal:

- `Mutation::Move { entity, into }` only, with `apply` and `ApplyError`. (The
  mutation set has since grown to the full structural vocabulary, and the
  structural-fact channel is now live; see "The structural-fact channel" above.)
- Verbs `look`, `go <dir>` / bare direction, `take`, `drop`, `say`, and `help`
  (the app documents its own in-world surface), in a `CommandTable` looked up by
  exact name then first registered prefix (movement registered before `say`, so
  `s` is south and `sa` is say). The account floor's `@quit`/`@who`/`@help` stay,
  and `@help` lists only those account commands, not the app's verbs.
- `@play` records a connection's actor `EntityId` as a session attachment on the
  floor (session state), so bare commands have an actor; the audience resolver
  reads a conn->actor index derived from those attachments
  (`musce_action::Actors`). Built durable `Controls` and `Focus` relations
  resolve the attachment to its live actor. Verbs take that actor explicitly.
- A code-seeded world (a hall, a garden, a cellar linked by exit entities; a
  takeable key; a player avatar), built with `World::spawn` when the DB loads empty,
  as ground truth for tests and play.

Verbs can send feedback to the issuing connection or address a body.
The reference app stages a separate [view for each witness](command-dispatch.md#per-witness-narration),
excluding participants who already have a direct view. Publication queues
selected views once per live listener for the next tick. The audience resolver
uses the final focus of each character for the whole batch. Each live witness
keeps its captured view and all connections driving that body receive it.
A plain `Locus` broadcast selects current occupants when the buffer flushes.
Both paths produce connection-bound `Delivery` values before anything reaches
the network.

The full mutation set (`Create`/`Destroy`/`SetComponent`/
`RemoveComponent`), the type-erased reflection primitives it rides
(`World::create`/`set_component`/`component_value`, the guards, the registry
extensions), and the admin/builder `@`-verbs built over them
(`@tel`/`@goto`/`@summon`/`@create`/`@dig`/`@set`/`@destroy`/`@purge`/`@possess`/
`@unpossess`) live in [admin-verbs.md](admin-verbs.md).

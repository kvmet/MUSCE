# Structural Facts

> Status: **built.** `Destroyed`, `Moved`, `LocusChanged`, and `ComponentChanged`
> are emitted at the `World` mutator layer and drained once per tick into
> `SystemCtx::facts`; the reference app's `reap_depleted` threshold reaction
> destroys entities through `Mutation::Destroy`, and `death_cry` consumes the
> resulting `Destroyed` fact on the following system pass.
> `ComponentChanged` is the bounded trigger a derived index rides; its first
> consumer (`musce_index`) is built separately. See
> [fact.rs](../../musce_core/src/fact.rs) and
> [world.rs](../../musce_core/src/world.rs). `apply` and the mutation vocabulary
> that sit above this channel are in [mutations.md](mutations.md).

Structural mutations emit typed **facts** for app logic to react to. A fact is an
*observation* of a mutation, not a mutation, so the rule that a mutation is the only
thing that changes the world still holds (see [mutations.md](mutations.md)): a reaction
reads facts and may produce its own mutations, but the fact stream changes nothing on its own.

## Which mutations get a fact, and why most do not

The set is deliberately small and is *not* one-fact-per-mutator. A mutation earns a
fact for one of two reasons, and only these:

1. **It carries unrecoverable state a reaction needs.** The post-mutation world can
   no longer answer the question: either the mutation *destroyed* the state (a
   destroyed entity's locus and name) or the change happened somewhere a system
   cannot otherwise observe (a cascade removal below `apply`). This is the
   **payload-carrier** role; the fact ships exactly the vanished data and no more.
   `Destroyed`, `Moved`, and `LocusChanged` fill it.
2. **It is a bounded trigger a per-tick maintainer cannot cheaply poll for.** A
   consumer that keeps a derived read-model current (a secondary index) would
   otherwise rescan the world every tick to discover what changed. A trigger lets it
   react to the handful of entities that moved instead of the whole table. This is
   the **trigger** role; `ComponentChanged` fills it. It stays bounded by an explicit
   opt-in (`World::track_component`): a component emits nothing until a consumer asks
   to track it. `Index::build` makes that request before its scan, so an index and
   the tracking it depends on cannot drift apart.

The two roles are not disjoint, and that is the point that keeps widening honest:
`Destroyed` already serves both. It carries an unrecoverable payload for `death_cry`
*and* an index consumes the very same fact purely as a lifecycle trigger (evict the
gone entity, reread nothing). `ComponentChanged` extends that existing
trigger-consumption rather than inverting the charter.

A mutation whose result is fully queryable afterward *and* that no maintainer needs a
trigger for earns no fact; an app that wants to fire on such an event uses a marker
or a system, not this channel. Facts recover the *unrecoverable* or feed a *bounded
maintainer*; they do not narrate. This is the test every candidate fact is measured
against. `Created` has no consumer requiring a separate birth signal: every
creation path (`spawn` and `create`) emits `ComponentChanged` per tracked
component, and an index activated later covers earlier writes with its
baseline scan.

## Where facts are emitted, and when they are read

The `World` mutators emit facts because only the mutators see every cascade.
For example, `World::despawn` observes both the room targeted by `@destroy`
and the exits that `DespawnSources` removes below `apply`.

The system loop drains the world's facts **once per tick** before running
systems. Every system reads the same `SystemCtx::facts` slice. Command facts
arrive in the same tick. Facts emitted by systems arrive in the next tick.
A system querying the live world sees earlier systems' writes immediately.

The reference app's `death_cry` selects witnesses in the last room at reaction
time. The reaction uses the stored name only under ordinary visibility and
recognition. With either custom rule installed the reaction stays silent
because the fact lacks observer-specific evidence and the entity is gone.

## Destroyed

`Fact::Destroyed { entity, last_locus, name, cause }`. `last_locus` and `name` are a
**pre-removal snapshot** (captured while the entity is still live, before cascade
handlers run, because a reaction reads them after it is gone): `name` is the entity's `Name` handle, falling back to its `Description` (`None`
if it carries neither), and `last_locus` the `enclosing_locus` (`None` for a top-level
locus or a location-less entity). `cause` is `Direct` for the targeted entity and
`Cascade` for one swept up by a cascade; this discriminator lets one reaction catch
every removal in a recursive `@purge` (all `Direct`) yet skip the collateral of a
single `@destroy <room>` (room `Direct`, exits `Cascade`). A `Cascade { root }`
enrichment is deferred until a reaction needs to group a cascade by origin.

`Destroyed` is the exemplar of the test: destruction annihilates the dying entity's
locus and name (unrecoverable after the fact, hence the pre-removal snapshot) *and*
its cascade removals happen below `apply` (otherwise unobservable). Both halves of
the test at once, which is why it was the first fact.

Destruction captures the name and locus before running any cascade handler. An
entity already being destroyed cannot reenter destruction through another relation
kind, so it emits one fact and retains its first destruction cause.

## Movement: Moved and LocusChanged

Two facts, both about movement, meet the test and are emitted at the containment
mutator:

- **`Moved { entity, from, to }`** on every containment change. `from`/`to` are
  containers; querying after a move yields only `to`, so the prior container `from` is
  the vanished state this recovers (`None` at either end for a root). It serves
  containment-scoped reactions (encumbrance, "the idol left the pedestal fires the
  trap").
- **`LocusChanged { entity, from, to }`**, emitted *additionally* and *only* when the
  move crosses the enclosing `Locus`. `from`/`to` are loci; `from` is the vanished
  prior locus. It serves perception-scoped reactions (presence, "X left" / "X
  arrived", region triggers, and the future shard handoff, which happens at the locus
  boundary).

They are two facts, not one `Moved` carrying four fields, because their audiences
differ: a containment reaction never wants to think about loci, and a perception
reaction never wants to recompute `from_locus != to_locus`. The engine computes the
distinction once, at the mutator, where the vanishing `from_locus` is still
resolvable. A same-locus reparent emits only `Moved`; a room-to-room walk emits both.

### What a carrier's movement records

`Moved` and `LocusChanged` describe the entity whose own containment link
changed. Moving a bag keeps each item's link to the bag intact, so the move
emits no facts for the items. Destroying the bag reparents the surviving
children, so each child emits its own movement facts.

A reaction can call `walk_descendants::<Containment>(entity, visitor)` to see
the mover's **current** descendants. If a bag crosses rooms, a carried coin
is destroyed and a key is picked up before the batch is read, the walk finds
only the key. The carrier's facts do not record which items made the trip.

Walking on demand avoids scanning every subtree on every move. For reactions
that follow the mover's enclosing locus, visit each nested `Locus` and prune
below it. If the mover itself is a `Locus`, its contents retain their own
enclosing loci.

## ComponentChanged

`Fact::ComponentChanged { entity, tag }`. Unlike the others this is a **trigger, not
a payload-carrier**: it names only the entity and the changed component's `tag` and
carries no value. A maintainer reconciles by **rereading** the current world: the
value is present after a set (upsert it) and absent after a remove (drop it,
recovering the old key from the maintainer's own `entity -> key` reverse map). Nothing
here is unrecoverable, so on principle nothing is carried; and on cost, `Fact` is a
non-generic enum, so any payload would be type-erased (`Json` or `Box<dyn Any>`) at a
serialization or heap cost per write that a free typed reread beats. The one variant
also does not split set from remove: reread folds both into one reconcile step
(present = upsert, absent = drop), so an add-vs-remove distinction would hand a
consumer nothing it cannot already see by presence, and is not added.

**Bounded by opt-in.** A component emits nothing until a consumer calls
`World::track_component::<C>()`; `Index::build` does so automatically for its
source component before scanning. The tracked set is what stops this from becoming a
narrate-every-write channel: fact volume is proportional to the components someone
actually indexes, not to all mutation.

**Emitted from the mutator layer, at every write it mediates:** `set_component` /
`remove_component` (tag-driven), the typed `insert<C>` / `remove<C>`, `create` (once
per tracked tag in the blob) and `spawn` (once per tracked component type in the
builder), both post-spawn so a rereading maintainer sees the new values, and
`modify<C>`. Each successful write through these mutators emits for tracked tags.
`World::load` is not a mutator write and emits no facts, so an index already
active before a load must be re-baselined after it.
For a live entity without the component, `remove<C>`, `remove_component` and
`modify<C>` return `Ok(false)`. A missing entity yields `MutateError::NoSuchEntity`.
Neither case runs the `modify` closure, marks the entity dirty or emits a fact.

**Idempotent and order-free.** Duplicate triggers for one entity in a tick are safe
because reread converges regardless; a maintainer may coalesce its dirty set but is
not required to. Order against a same-entity `Destroyed` in the same tick is likewise
irrelevant: whether the index rereads-then-evicts or evicts-then-rereads-nothing, it
ends empty for a gone entity. A maintainer must still consume `Destroyed` (both
`Direct` and `Cascade`): `despawn` tears an entity down wholesale and emits only
`Destroyed`, never a per-component remove, so without it a destroyed tracked entity
leaves a stale index entry.

**Writes through shared reads or aliases bypass tracking.** Apps must keep
persisted and indexed state immutable through shared borrows and retained
handles. For in-place changes, `World::modify<C>(id, f)` marks the entity dirty
and emits a trigger for tracked components.

The public API excludes raw mutable component borrows. The hygiene check in
`bb/guards.clj` requires an explicit `hygiene:allow-raw-mut` waiver for each
raw borrow inside `musce_core`. The single waiver is on `raw_get_mut`, used by
`modify`.

## Created, Related, and Unrelated get no fact

By the test above, `Related` and `Unrelated` earn **no** fact: their result is fully
queryable afterward (a new link is readable) and no maintainer needs a trigger for
them yet, so an app hooks them with a marker or a system. They become facts only if a
concrete reaction ever needs pre-mutation state they destroy (e.g. the old target a
re-`relate` overwrote), and then carrying exactly that and no more.

There is likewise no `RelationChanged` *trigger* paralleling `ComponentChanged`, and
the asymmetry is the point: a component index needed a trigger because nothing
maintained it, but relations already ship a derived reverse index (the `reverse`
side map, rebuilt on load), so there is no per-tick maintainer left to feed. Such a
trigger would earn its place only if an app wanted a *keyed* index over relations
rather than the reverse-membership the side map already gives, which nothing needs
yet.

`Created` carries no unrecoverable state and has no current trigger consumer.
Creation reaches a maintainer through `ComponentChanged` from `spawn` and `create`,
and through the baseline scan for writes made before the index activated.

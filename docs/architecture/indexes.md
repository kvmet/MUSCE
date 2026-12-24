# Secondary indexes

> Status: **built.** The typed index crate (`musce_index`), the engine resource
> store it lives in, and the reference app's spatial consumer (`Xyz` on rooms with
> `@setpos`/`@pos`/`@nearby`) all exist and are exercised by unit tests and a
> crossover benchmark. This records why a maintained index is shaped the way it is.

A secondary index answers "which entities key to X" without scanning the world.
The world is authoritative and stored as an entity table; a query like "rooms near
here" or "everything on this z-level" would otherwise walk every entity every time.
`musce_index` maintains a `key -> entities` lookup that stays current as the world
changes, so the query reads the bucket instead of the table.

## What lives where

- **`musce_index`** (app-side crate) provides one type, `Index<C, K>`: an index over
  component `C` under key `K`, computed by an app-supplied key closure. The crate
  never learns what a key means; a spatial cell hash is just a key closure, and a
  closure may capture configuration such as a cell size.
- **`musce_ref`** supplies the concrete consumer: an integer `Xyz` on rooms, the
  `Spatial` struct that holds its indexes, and the spatial queries over them. This
  is app vocabulary; the engine reads no coordinate.
- **The engine** contributes exactly two things the index rides on: the
  `Fact::ComponentChanged` trigger (see [facts.md](facts.md)) and a `World` resource
  store to home the index in. Nothing index-specific lives in the engine.

## The API

```rust
impl<C: NamedComponent, K: Eq + Hash + Clone> Index<C, K> {
    pub fn build(world: &mut World, key: impl Fn(&C) -> K + Send + Sync + 'static)
        -> Result<Self, UnregisteredSource>;
    pub fn apply(&mut self, world: &World, facts: &[Fact]);
    pub fn get(&self, key: &K) -> &[EntityId];
}
```

`build` is the only constructor, so an index that was never baselined cannot exist.
It errors with `UnregisteredSource { tag }` when the world has not registered `C`.
`get` returns the entities keyed to `key` in arbitrary order, or an empty slice.

## The app owns its indexes as typed fields

An app holds its indexes as fields of its own struct and stores that struct as one
`World` resource:

```rust
pub struct Spatial { pub cell: Index<Xyz, Cell> }
```

A reader borrows the resource and reaches the field directly, so the key type is
checked at compile time. A reader errors when the
resource is absent: an empty answer would hide a wiring bug. The maintainer
destructures the struct exhaustively (`Spatial { cell }`), so a field added without
maintenance is a compile error.

Several indexes may read one component with different key closures. Each is its own
field, and each applies the same fact batch independently. One `Xyz` write emits
one `ComponentChanged`; every index over `xyz` rereads it.

## The index is derived state, never persisted

An index is a pure function of the world; persisting it would store a second copy
of truth that can drift. So it is rebuilt on boot and never written to the database.

It cannot be homed on a marker *entity*: `World` accepts only registered
components and `snapshot` enumerates every live entity by `Id`, so any marker
entity persists, and a fresh one spawned each boot leaks. Instead the index lives in a
**`World` resource**: type-keyed transient state (`insert_resource`/`resource`/
`take_resource`) that sits beside the entity table and that `snapshot` never sees,
the same category as the per-tick facts buffer. It costs nothing at save time and
starts empty every boot. This is the honest home for any derived, rebuilt-on-boot
state.

## Maintenance: build once, then triggers

A read-model rebuilt by full scan on every query is not maintained: it just moves
the scan. So the index is built once and kept current by reacting to change:

- **Build** on the maintainer system's first run. `build` first calls
  `track_component::<C>()`, then scans every entity holding `C`. The scan covers
  earlier writes. Later writes must go through `World` mutators. Changing indexed
  state through a shared read or retained alias leaves the index stale because
  the world emits no trigger. The build runs post-load, so the scan
  sees the loaded world. `World::load` emits no facts, so an index built before a
  load would miss it.
- **Incremental** thereafter: each tick the maintainer applies the fact batch.
  `Fact::ComponentChanged { entity, tag }` is a payload-free trigger; an index whose
  component has that tag *rereads* the entity's current key and moves it between
  buckets (a missing component drops it, and an emptied bucket is removed).
  An unrelated tag skips the key closure.
  `Fact::Destroyed` evicts by the reverse map. Reread makes the order within a batch
  irrelevant: a change and a destroy for one entity converge either way, and a
  duplicate trigger is idempotent. Every creation path (`spawn` and `create`) emits
  `ComponentChanged` for a tracked component, so an entity created at run time
  enters the index on the next apply.

The maintainer takes the resource out of the world, applies the facts through
`&World`, and puts it back. The index rereads components while it updates itself, so
it cannot be borrowed from the world it reads.

The maintainer is registered **first** in `App.systems`, so a later system in the
same tick reads the updated index. A command-phase reader (`@nearby`) runs before
the system loop, so it sees last-boundary (one-tick-lagged) values, which is
consistent with the rest of the reaction channel. The inbox drains before systems, so
a command in the first tick runs before the first build and gets the reader's error.
A boot hook that builds indexes before the first command is deferred until a
consumer needs indexed reads in that tick.

Only components a consumer opts into emit the trigger, so the fact stream stays
bounded. `Index::build` is that explicit consumer opt-in and performs the tracking;
non-index consumers may still call `World::track_component` directly.

A relation link cannot be a source: `build` is bounded by `NamedComponent`, which
`RelTarget<R>` does not implement, because relation writes maintain the core reverse
index and emit no `ComponentChanged` trigger.

Every key maps to a slice of entities. When an app needs a key to identify one
entity, the app enforces that at its write boundary: a rebuilt read model cannot
intercept writes.

## The reference consumer

`musce_ref::spatial` puts an integer `Xyz` on rooms (only rooms; ordinary
containment stays room-based) and answers range queries over it:

- `@setpos #<room> <x> <y> <z>` writes the tracked `Xyz`, so the index updates.
- `@pos [#<thing>]` reports coordinates.
- `@nearby [<radius>]` lists the rooms in the region around the room you are in. It
  is a pure retrieve: `near` enumerates the spatial-hash cell keys the region covers
  and unions their buckets, reading no coordinate. The region is quantized to the
  cell grid, so it is a superset of an exact sphere; a caller that wants exact metric
  distance filters the returned batch itself. Enumerating the covering cell keys is
  the only spatial-specific code; the index itself only does exact-key `get`.

## Retrieval, not geometry

The index does one thing: retrieve. A query is a set of keys the app builds, and
each key's bucket comes back in O(1). "Match a key" is one `get`; "match a range" is
the app enumerating the keys the range covers (only the app knows what "range"
means for its key type, so a sphere becomes the cells it covers) and unioning their
gets. Cost is O(keys + results).

What the index must **not** do is scan the buckets it retrieves. Filtering each
retrieved entity by re-reading its component (an exact-distance test, say) turns an
O(results) retrieve back into an O(candidates) scan of random ECS lookups, and a
linear archetype scan beats that until the world is enormous. Exact geometry,
sorting, nearest-first: all of it is the caller's, layered over the batch, never the
index's. Results come back in arbitrary bucket order; an app that needs
request-order or range-order sorts the batch itself.

## Ranges

A range query ("floors 3 through 5", "everything in cells the sphere covers") is the
app enumerating the keys the range covers and unioning their `get`s:

```rust
let rooms: Vec<EntityId> = (3..=5).flat_map(|z| idx.get(&z)).copied().collect();
```

O(keys touched + results), and it needs nothing the hash index does not already
have. This is the right tool whenever the keys in the range are **dense and
enumerable**: small-integer floors, the bounded cube of cells `near` walks. The key
count *is* the range width, so there is nothing to save.

Enumeration breaks down when the keys are **sparse or continuous**, or the interval
is wide or open: "floors -1000..1000" with ten floors present hammers the map with
empty gets; a continuous coordinate or timestamp key cannot be enumerated at all;
"floor >= 3" has no upper key to stop at. That regime wants an **ordered** index: a
`BTreeMap<K, Vec<EntityId>>` whose `range(3..=5)` walks only the keys actually
present, O(log n + matched keys + results). It is a distinct index *type* (`K: Ord`
instead of `K: Hash`, a `range` method the hash index cannot offer), added beside
`Index` as a new field type in an app's struct, touching neither `Index` nor any
existing caller. So it stays deferred: it is a clean addition, not a migration, and the only
range query in sight (dense integer floors) is one enumeration already serves. The
first query over sparse or continuous keys is the trigger to build it.

## When an index is worth it

The `index_query` benchmark ([benchmarks.md](benchmarks.md)) compares the indexed
`near` retrieve against a naive full scan that selects the same region, both
returning the set unordered so the numbers are pure retrieval cost. The retrieve is
flat in world size (O(keys + results)); the scan is linear (O(rooms)). They cross
around **~1k rooms**, and past that the retrieve wins by the full O(world)/O(results)
margin (at 100k it is ~25x faster). Below ~1k the scan's tight linear pass beats the
retrieve's fixed per-cell-lookup constant. So an index earns its keep at small-MUD
scale, not just a large one. Cell size trades region precision (how tightly the
covered cells hug the requested radius) against the number of bucket lookups; it is
a granularity knob, not a performance lever.

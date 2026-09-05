# Secondary indexes

> Status: **built.** The generic index crate (`musce_index`), the engine resource
> store it lives in, and the reference app's spatial consumer (`Xyz` on rooms with
> `@setpos`/`@pos`/`@nearby`) all exist and are exercised by unit tests and a
> crossover benchmark. This records why a maintained index is shaped the way it is.

A secondary index answers "which entities key to X" without scanning the world.
The world is authoritative and stored as an entity table; a query like "rooms near
here" or "everything on this z-level" would otherwise walk every entity every time.
`musce_index` maintains a `key -> entities` lookup that stays current as the world
changes, so the query reads the bucket instead of the table.

## What lives where

- **`musce_index`** (app-side crate) is generic and type-agnostic. It indexes an
  arbitrary component `C` under an arbitrary key `K` produced by an app-supplied key
  function. The default is a plain value hash; a custom key (a spatial cell hash) is
  just a different function, so the crate never learns what a coordinate means.
- **`musce_ref`** supplies the concrete consumer: an integer `Xyz` on rooms and the
  spatial queries over it. This is app vocabulary; the engine reads no coordinate.
- **The engine** contributes exactly two things the index rides on: the
  `Fact::ComponentChanged` trigger (see [facts.md](facts.md)) and a `World` resource
  store to home the index in. Nothing index-specific lives in the engine.

## The index is derived state, never persisted

An index is a pure function of the world; persisting it would store a second copy
of truth that can drift. So it is rebuilt on boot and never written to the database.

It cannot be homed on a marker *entity*: `snapshot` enumerates every live entity by
`Id`, so even an entity carrying only an unregistered component persists as a bare
`{id}` shell, and a fresh one spawned each boot leaks. Instead the index lives in a
**`World` resource**: type-keyed transient state (`insert_resource`/`resource`/
`take_resource`) that sits beside the entity table and that `snapshot` never sees,
the same category as the per-tick facts buffer. It costs nothing at save time and
starts empty every boot. This is the honest home for any derived, rebuilt-on-boot
state; the index is its first user.

## Maintenance: baseline once, then triggers

A read-model rebuilt by full scan on every query is not maintained: it just moves
the scan. So the index is built once and kept current by reacting to change:

- **Baseline** on the maintainer system's first run: activation first calls
  `track_component::<C>()` for every registered source (and errors with the source
  tag if the component was not registered), then a full scan seeds every index,
  and the registry is stored in the resource. The scan absorbs all writes before
  activation; tracking covers all writes after it, so index registration and its
  trigger prerequisite cannot drift. This runs post-load, inside the tick
  loop, not from a host boot hook. No client is connected at tick 0 (sessions are
  not persisted) and commands drain before systems within a tick, so there is no
  observable window where a query sees an empty index. A host hook stays a cheap
  later addition if that ever changes; it was not worth adding for a non-problem.
- **Incremental** thereafter: each tick the maintainer applies the fact batch.
  `Fact::ComponentChanged { entity, tag }` is a payload-free trigger; the index
  *rereads* the entity's current key and moves it between buckets (a missing
  component drops it). `Fact::Destroyed` evicts by the reverse map. Reread makes the
  order within a batch irrelevant: a change and a destroy for one entity converge
  either way, and a duplicate trigger is idempotent.

The maintainer is registered **first** in `App.systems`, so a later system in the
same tick reads the updated index. A command-phase reader (`@nearby`) runs before
the system loop, so it sees last-boundary (one-tick-lagged) values, which is
consistent with the rest of the reaction channel.

Only components a consumer opts into emit the trigger, so the fact stream stays
bounded. `IndexRegistry` registration is that explicit consumer intent and
activation performs the tracking; non-index consumers may still call
`World::track_component` directly.

Registration is a pre-activation schema. One source tag denotes exactly one Rust
component type, matching the component registry's invariant; attempting to reuse a
tag for another type is rejected before baseline can validate or track the wrong
source. A successful baseline freezes the schema, so a later registration cannot
install an untracked, unscanned index. Repeating baseline for the existing schema is
allowed as an explicit rebuild.

Baseline validates all sources before enabling tracking or scanning. Registered
relation links are rejected with `IndexBuildError::RelationSource`: their writes
maintain the core reverse index but emit no `ComponentChanged` trigger.

`maintain` calls `init` only when the resource is absent. A caller may install a
configured registry before its first run; `maintain` baselines it if it is not yet
activated. Resource presence alone does not imply activation.

## Many indexes over one component

An index is identified by its own **name**, not the component it reads, so several
indexes may read one component with different keys. Over `Xyz`, `xyz_cell` (a
spatial hash for range queries) and `xyz_level` (a bucket per z-level) are two
indexes both keyed off `"xyz"`. Because the trigger names the *component*, one
`Xyz` write emits one `ComponentChanged` that the maintainer fans out to every
index over that component. The engine never learns the index registry exists.

## Cardinality is explicit; uniqueness is diagnosed

Every key maps to a slice of entities. Registration says whether shared keys are
expected: `register_many` for ordinary buckets, `register_unique` for a key expected
to identify at most one entity. A rebuilt read model cannot intercept writes, so
`Unique` is diagnostic metadata, never enforcement. `conflicts()` borrows each
violating `(key, entities)` bucket without allocating; the app enforces the invariant
at its write boundary and can inspect the index for drift.

Named lookup is diagnostic rather than optional once a registry exists:
`index::<K>(name)` returns `IndexLookupError::UnknownName` or `WrongKeyType`, retaining
the name plus requested/registered Rust type names. A configured registry must
complete baseline before serving queries; `maintain` activates it on its first run.
The reference `near` query returns lookup misconfiguration instead of turning it
into an empty gameplay result.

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
request-order or range-order sorts the batch itself. A `preserve_order` retrieval
convenience could live in the index later, but ordering is not what an index is for
and it is not built.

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
present, O(log n + matched keys + results). It is a distinct index *kind* (`K: Ord`
instead of `K: Hash`, a `range` method the hash index cannot offer), added as a new
`AnyIndex` implementation beside the hash one, touching neither it nor any existing
caller. So it stays deferred: it is a clean addition, not a migration, and the only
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

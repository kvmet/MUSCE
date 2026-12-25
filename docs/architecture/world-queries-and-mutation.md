# World Queries and Mutation

> Status: **built; sanctioned bulk mutator deferred until a consumer fixes its shape.**

This document defines the public `World` read/write boundary. The identity and
relation invariants it preserves are in
[ecs-and-relations.md](ecs-and-relations.md); dirty/fact bookkeeping is detailed in
[persistence.md](persistence.md) and [facts.md](facts.md).

## Query kinds

Two kinds, and the split drives what machinery exists:

- **Archetypal** ("which entities have components X?") is what hecs does natively
  and fast. It needs only marker components to filter by kind.
- **Relational** ("which entity is related to this one?") hecs does not do. MUSCE
  answers it with relation components as indexes plus the `EntityId` index.

Reads go through `World`'s addressed-by-id surface, never a raw hecs handle:
`world.query::<Q>()` for archetypal iteration, `world.get::<C>(id)` for one
component, `world.has::<C>(id)`, `world.contains(id)`, and `world.entity_count()`.
The raw `hecs::World`, `EntityRef`, and the `EntityIndex` are not reachable
outside the crate: there is no `ecs()` or index accessor, and `entity_ref` is
`pub(crate)` for trusted internal use such as snapshot serialization.

This is load-bearing. hecs does runtime borrow checking, so a shared
`&hecs::World` can still hand out `&mut C`; exposing it would let a reader mutate
below the mutator layer, silently skipping the identity index, despawn cascade,
reverse lists, persistence dirty set, and structural facts. `query` is therefore
bounded by the privately sealed
[`ReadQuery`](../../musce_core/src/world.rs): shared borrows and their tuples only,
never `&mut`, and an app cannot add an implementation. `get` returns a shared
`Ref`. The compiler checks the borrow type. Apps must keep persisted and
indexed state immutable through shared reads and aliases, including handles
retained after insertion. Mutating a component through a lock or atomic skips
the write revision, dirty mark and change fact, leaving indexes stale.

## Typed mutation contract

Apps must change persisted and indexed components through `World` mutators:
`set_component`/`insert`/`remove`/`modify` and `move_entity`/`relate`. A raw
`ecs.despawn` would skip cascades, a raw spawn could create an `Id`-less entity,
and a raw `get::<&mut C>` would omit a change from the next delta snapshot.

What a write may name is decided by two traits, so the compiler rejects what it
can and a runtime check covers only runtime inputs:

- [`NamedComponent`](../../musce_core/src/component.rs) is what an app defines and
  writes. It bounds `insert<C>`, `remove<C>`, `modify<C>`, `EntityBuilder::add`,
  `ComponentBlob::with`, `ComponentBlob::try_with`, `register_component`, and
  `track_component`.
- `Component` is what `World` can read. It is sealed: every `NamedComponent`, plus
  `Id` and `RelTarget<R>`, which only the core writes. It bounds `get`, `has`, and
  `query`. Its `ROLE` const (`Identity`, `RelationLink`, `Stored`) says which of
  the three a type is.

`Id` and `RelTarget<R>` are not `NamedComponent`, so a typed write of identity or
of a forward link does not compile, and neither can be registered as a plain
component or used as an index source. `compile_fail` doctests on `NamedComponent`
and `EntityBuilder` pin this. The tag-driven paths (`create`, `set_component`,
`remove_component`) take runtime strings, so they keep the runtime
`IdentityTag`/`RelationTag` guards.

Registration is the one typed fact left to runtime, because load needs the
tag-to-type map before any write. `insert<C>` and `spawn` reject a type never
passed to `register_component` with `MutateError::UnregisteredComponent`, which
carries the component's tag, before writing or allocating an id. An unregistered
component can therefore never be on an entity. The absence contract of the typed
mutators is exact:

- missing entity: contextual `MutateError` for all three;
- missing component on `remove` or `modify`: `Ok(false)`, with no dirty mark or
  fact, and `modify` does not invoke its closure;
- successful `insert`: `Ok(())`.

Tag-driven `remove_component` follows the same contract as typed `remove`: it
returns whether the component was present, and an absent component gets no dirty
mark and no fact. `component_value` returns `Ok(None)` for a missing entity or an
absent component. On a live entity, an unknown tag yields
`RegistryError::UnknownComponent`. JSON encoding failures yield
`RegistryError::Encode` with the entity, tag and underlying error.

`spawn` takes the core's own `EntityBuilder`, and `musce_core` does not re-export
`hecs`, so no caller can name a hecs type. The only hecs types a caller holds are
the read guards `get` and `query` return. Apps register in `App.register`, before load or seed, as required by
[engine-and-app.md](engine-and-app.md). `create` rejects the identity tag and
relation tags in its blob before spawning. Both creation paths establish
relations separately through `relate`, whose typed entry point rejects
unregistered relation kinds with `UnknownKind`.
`is_component_registered<C>` and `is_relation_registered<R>` expose that startup
fact read-only so assembled derived-state vocabularies can validate their typed
reader prerequisites before serving queries, rather than interpreting missing
wiring as absent state.

## The write journal

`World::write_revision` changes on each entity write, including component
replacement and in-place modification, and on resource insertion or removal.
The performer compares revisions across a handler call because a handler that
restores the original value still wrote to the world. The revision is transient.
Changes inside an app's resource through interior mutability stay outside this check.

Every mutator also appends a `Change` to the world's write journal, with the
value its slot held before the write: `Born` and `Died` for liveness, a
component's prior presence, and a relation's prior forward target. A write that
keeps a component present (`modify`, or `insert` over a present component)
records nothing, because presence is the slot. A despawn records `Died` and
then each cascade write through the mutator that makes it. Load bypasses the
journal: a load is a new world, not a change to one.

A reader takes a `Mark` with `journal_mark` and reads `changes_since(mark)`:
the first change of a slot after the mark holds its value at the mark, and a
slot with no change still holds it. So a reader compares the world across a
span by reading only the slots the span touched. `run_systems` clears the
journal once per tick, before the systems run, so it holds at most one tick of
writes. Each journal gets a unique ID at creation. Before reading the offset,
`changes_since` checks the journal ID and generation. A mark from another world
or from before the last clear causes a panic.

Its one reader is the agency [commit check](agency/execution.md#checking-a-commit).

## Bulk mutation boundary

Current write mutators are per-entity: `modify(id, f)` performs an `EntityId` to
hecs-handle lookup and archetype fetch on every call. A system that writes one
component across many entities each tick therefore pays that lookup per entity,
where a raw mutable query would make one columnar pass.

A sanctioned bulk mutator (`modify_each`) can close that gap without reopening the
raw-borrow hole: iterate internally, collect touched ids, then mark them dirty and
emit `ComponentChanged` after releasing the ECS query. It remains deferred until a
real hot consumer determines whether the API needs one component or a filtered
multi-component query, and whether its closure reports whether it changed a value.
This is an additive performance seam, not permission to expose raw mutation.

## Relation traversal

Relations promising acyclicity implement `AcyclicRelation`; ancestor and descendant
traversals require that marker, so a cyclic relation cannot enter a tree
traversal. A marker on a relation whose `ACYCLIC` is `false` is a compile error at
the traversal's instantiation, not a runtime panic.
`ancestors` is an allocation-free iterator, immediate target first, letting
`find`/`any`/`last` terminate without materializing the chain. A caller needing
ownership across mutation explicitly collects. `walk_descendants` owns only its DFS
stack and gives the consumer `Walk::{Descend, Prune, Stop}` control. Descendant
order is unspecified because reverse lists are unordered.

Proximity queries are different: they need an app-defined secondary index rather
than a relation traversal. See [indexes.md](indexes.md).

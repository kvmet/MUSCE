# Sharding

> Status: deferred until measured capacity or a concrete deployment requires
> multiple world owners. Paging may independently require zone-scoped loading.

A sharded world gives each entity one owner at a time. The current engine runs one
complete `World`; mutations and component reads are synchronous within it.

## Built seams

- Stable `EntityId` values are separate from local `hecs::Entity` handles.
- Snapshots and both database backends carry a nullable `zone` column.
  `World::zone_of` currently returns `None`; zones and subset loads are unbuilt.
- Complete-world load validates relation targets and cycles before rebuilding
  reverse indexes. Live mutation and cascades also assume local targets.
- The live `World` allocates from a monotonic id counter and snapshots persist its
  high-water mark. This is a single-writer allocation contract.

There is no shard locator, remote interaction protocol, distributed id reservation,
or durable ownership handoff. Those require new contracts with their consumers.

## Zones and partial loading

Pair real zones and subset loading with paging or an actual sharded deployment.
Keep one zone per entity, derived at snapshot time or represented by a relation so
reference validation and cascades can see it. Paging and sharding should share the
subset-load design.

An absent local relation target needs an explicit unloaded or remote representation
and validation against its authoritative owner. A subset loader must not simply
turn off dangling-link validation. Several live allocators also need durable,
disjoint id reservations, such as ranges issued by a hub.

## Routing and ownership transfer

Build a locator and addressed routing with the first multi-shard topology. Room
exits provide a discrete candidate boundary, but a local move does not itself
implement transfer. A cross-shard interaction that leaves both entities in place
needs its own message protocol when gameplay actually requires it; the saved DB is
not a live-world query bus.

Ownership transfer must prevent duplicate or lost entities across failures. Design
and test these steps together:

1. Freeze the source entity and buffer addressed work.
2. Serialize the migrating state and commit ownership durably.
3. Instantiate at the destination and acknowledge it.
4. Remove the source copy and forward buffered work.

The ownership commit and locator update must be atomic, and stale routes must
forward in-flight work. Destination insertion into a running world also needs a
contract; the existing fresh-world loader does not provide it.

## Topology and global services

For a concrete small multi-shard deployment, a DB-backed restartable hub is the
candidate owner of locator and handoff arbitration. Review its failure/recovery
contract with that topology rather than introducing a coordinator for one world.

Add shared nonspatial services only when a cross-process consumer needs them.
Chat, presence, or economy need not be assigned to a spatial owner. A game model
that derives clock or weather from a shared epoch can compute it locally; choose
that model with the actual consumer. Extract a global service into another process
only when its measured load warrants the operating cost.

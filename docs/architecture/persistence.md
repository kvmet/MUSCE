# Persistence

The database is the **saved** form of the world; the in-memory world is the live
truth. The DB is never queried on the runtime tick path. It is written and read for
save/load, and, because entities are stored shredded into per-component rows (see
Storage shape), it also serves **out-of-band** analytics run by tooling off the hot
path (a component census, a cross-entity aggregation). That single decision (the tick
never waits on the DB) shapes everything here. See
[musce_persistence](../../musce_persistence/src/lib.rs) and
[snapshot.rs](../../musce_core/src/snapshot.rs).

## Snapshot model

A `Snapshot` is a point-in-time save payload produced on the sim thread and handed
to the persistence thread, which does the actual writes, so the sim never blocks on
the database for the write. It is a **delta**: the `World` marks an entity dirty at
every mutator chokepoint that writes a persisted component or forward relation link,
and `snapshot()` serializes only that dirty set, so a save costs O(changed), not
O(world), and carries no periodic tick-time spike. That is what makes a high save
cadence affordable: the loss window shrinks toward the save interval without a
whole-world write behind it. A freshly seeded world's first snapshot is still full
(every spawn dirtied it); a loaded world starts clean (the store already matches),
so nothing is rewritten until it mutates. The one exception is a schema migration:
a differing stored version marks every loaded entity dirty (`mark_all_dirty`) so the
migrated form is re-persisted.

The dirty set is marked at the `World` mutator layer, so its coverage is exactly the
coverage of that layer: a persisted component changed *through* `World`
(`set_component`/`insert`/`remove`/`modify`, `move_entity`/`relate`) is always seen.
The only way to change one *without* being seen is a raw `&mut` component borrow
below the mutator layer, and that is no longer reachable outside the engine core:
there is no public raw hecs handle (see ecs-and-relations.md), so app and app code
cannot open this hole at all. The one in-crate raw borrow is module-private inside
`modify`, which immediately performs the dirty and trigger bookkeeping; the hygiene
gate rejects any new unwaived raw component borrow.

What is and isn't serialized:

- **Persisted:** real component data and forward relation links (`RelTarget`).
- **Not persisted:** reverse relation lists (the `reverse` side map on `World`)
  and the `EntityId` index. Both are derived and rebuilt on load. This shrinks the
  save and removes a class of "the two sides disagree on disk" bugs.
- **Not persisted:** `World` resources (`insert_resource`/`resource`/
  `take_resource`), type-keyed transient singletons for derived state such as a
  secondary index (see indexes.md). `snapshot` serializes entity rows only, so a
  resource is never written; it is rebuilt on boot, the same as the reverse lists.

`World::load` accepts only a fresh world with no prior entity-derived state (startup
registrations, tracking choices, and transient resources may already be installed).
It stages all deserialization and identity checks before spawning, then inserts the complete set,
validates every relation kind, and only after all validation succeeds rebuilds
reverse lists. Forward links are `EntityId`s, so blob order remains irrelevant.
Duplicate blob ids, non-object blobs, missing/malformed/mismatched `Id`s, dangling
relation targets, and cycles in an `ACYCLIC` relation are contextual hard errors. A relation-validation failure
clears only entity-derived load state, preserving registrations/resources so the
fresh receiver is reusable for a corrected attempt; no partially rebuilt reverse
indexes escape.

Once the individual relation graphs validate, load also checks each `Focus`
against its controller's transitive `Controls` chain. `InvalidFocus` retains both
endpoints and leaves the receiver clean and retryable. Live control changes clear
invalidated cursors through ordinary relation mutation, so the next delta persists
their removal.

## Storage shape

The tick never queries the DB, so components need not be individually SQL-queryable
for the *engine*. They are still stored **one row per component**, because that shape
costs nothing on the save/load path and makes the data legible to out-of-band tools
(a `GROUP BY tag` census, a `json_extract` filter across entities). An entity is a
roster row plus its component rows:

```sql
entities (
  entity_id INTEGER PRIMARY KEY,   -- the global EntityId
  zone      INTEGER                -- extracted for shard-scoped load (unused yet)
)
components (
  entity_id INTEGER NOT NULL REFERENCES entities(entity_id),
  tag       TEXT    NOT NULL,      -- the component's stable string tag
  data      TEXT    NOT NULL,      -- that one component's value as JSON text (both backends)
  PRIMARY KEY (entity_id, tag)
)
meta (key TEXT PRIMARY KEY, value TEXT)  -- next_id high-water mark, schema version
```

`data` is **JSON text** on both backends: human-readable while the schema churns
(JSONB on Postgres is a deferred optimization, see Backends). A component's value is
stored as its JSON string, so a marker (which
serializes to `null`) is the text `"null"`, never a SQL `NULL`. The `entities` roster
carries entity-level columns (only `zone` today) and anchors existence for load; the
component rows hang off it.

The split costs more write volume than one blob per entity: a saved entity rewrites
`1 + components` rows instead of `1`. A delta save bounds that to the dirty set (see
the save contract), so only changed entities pay it, each with its whole component
set replaced. Per-component-row precision (rewriting only the changed rows *within* a
dirty entity, not its whole set) is a further optimization, deferred until it hurts.

## Hot and cold data

Registered components are the **hot** tier: resident in memory and written into the
per-component rows above when they change. Large, rarely-read payloads (a book's full
text, a mail archive, a long audit log) are wasteful to keep resident, so they belong
in **cold storage**: a separate `KvStore` keyspace of engine-opaque bytes, fetched on
demand off the sim thread, that never enters the component rows. That store, its
async cold-op path, and the dedup/ordering rules it deliberately leaves to the app
are their own concern: see [cold-storage.md](cold-storage.md). "Cold" means exactly
"not a registered hot component," so the `ComponentRegistry` stays the single
authority for what the world's rows contain. `World` refuses to store an
unregistered component (`MutateError::UnregisteredComponent` from `insert` and
`spawn`), so a missed registration fails at the write instead of at save.

## The save / confirm contract

A delta save carries two pending sets with **opposite** confirm rules, because a
delete and a live change fail differently. A despawned entity is gone from the live
world, so the pending-delete set is its only record; a dirtied live entity is still
in the world, but the dirty set is the only record that it is *unsaved*. The
asymmetry that follows is the crux of the contract:

**Deletes are copied.** A despawned entity is already gone from the live world, so
the pending-delete set is the *only* record of it. Therefore:

- `snapshot()` **copies** the pending deletes; it does not clear them.
- The persistence layer's `save()` runs in one transaction. Each upserted entity has
  its component set **replaced** (delete its rows, insert the current set), so a
  component dropped since the last save cannot leak and resurrect on reload. Each
  despawned id deletes its component rows then its roster row (the FK is RESTRICT, so
  correctness never rides on the `foreign_keys` pragma being on). The roster upserts,
  the per-entity component clears, and the component inserts are each issued as
  **batched multi-row** statements (chunked to stay under the backend's bind-variable
  limit: 999 on SQLite, 65535 on Postgres), not row-at-a-time, so save cost is bound by
  the number of batches, not the number of rows. The delete-then-insert semantics are
  unchanged: the batched form clears every live entity's old rows (`DELETE ... WHERE
  entity_id IN (…)`) before inserting the current set.
- Only after a successful save does the caller invoke
  `World::confirm_saved(&snapshot.deletes)`, which drops exactly those ids from
  the pending set. Deletes that accumulated since the snapshot are preserved.

**Dirty ids are drained, and restored on failure.** A full snapshot could copy the
live set too and rely on idempotent re-writes, but a delta cannot: a live entity
re-mutated *after* the snapshot must re-enter the set for the next one, so the
snapshot **drains** the dirty set rather than copying it. That makes a save failure
the fragile case, and it is handled explicitly:

- `snapshot()` **drains** the dirty set into the delta.
- On a **successful** save, nothing more is needed: the drained entities are durable
  at their snapshot state, and anything mutated since has already re-dirtied for the
  next delta.
- On a **failed** save, the persistence layer hands the delta's entity ids back
  (`Ack::Failed`), and the sim calls `World::remark_dirty(&ids)` to return them to
  the dirty set before stopping the sim with an error.
  A since-despawned id is dropped here (it rides `deletes` instead), never resurrected
  into the live set.

The writer stops on the first failed save and drops later queued deltas. Later
snapshots can depend on entities created by an earlier snapshot, so continuing
past a failure could persist dangling references. The sim returns an error when
it observes a failed acknowledgement or a closed persistence channel. The host
retains the writer's original error even if a send races with writer termination.
Dirty restoration preserves pending state but the host does not retry.

Shutdown settles successful pending saves, then captures one final snapshot and
waits for its success. A pending failure aborts shutdown without submitting a final
snapshot. Account and cold work already accepted by their queues drains before
`run` returns. See [world durability](production-hardening-durability.md).

Transactions preserve a committed prefix of the ordered delta stream. A COMMIT
error can leave its outcome uncertain: the failed call may have committed its
whole delta. The writer never submits a later delta after that error. Unsaved
simulation changes can be lost on restart; this is not a durable-before-feedback
contract.

The design
spike in [production-hardening.md](production-hardening.md) compares saving every
tick with a schema-versioned world-delta journal. It deliberately does not journal
raw commands, because systems and reactions mutate without one and command replay
could repeat external effects.

## ID allocation

`EntityId`s come from a monotonic counter whose high-water mark lives in `meta`.
The live `World` owns allocation and snapshots persist the high-water mark.
Multiple writers would need a separate allocation contract, such as disjoint
ranges, when a concrete sharded deployment is designed.

Both persistence assembly and the public `World::load` boundary clamp `next_id` to
`max(stored marker, max live id + 1)`, so a direct snapshot load cannot fall to or
below a live id and reissue it. A missing or stale-low marker (a restored dump with
no `meta`) is corrected and warned by persistence; `World::load` independently
enforces the floor. A live `u64::MAX` identity is rejected because no successor can
be represented. The floor is computed in unsigned order after decoding SQL IDs;
negative SQL integers preserve the high-bit `u64` identities. A counter of
`u64::MAX` is valid but exhausted: `spawn` and `create` return
`MutateError::IdSpaceExhausted` without changing world state.

## Integrity and evolution

- Both save backends validate every blob before writing: object shape, a valid
  `Id` matching the blob ID, unique live IDs, no live/delete overlap, and a
  representable identity successor. Component vocabulary and relation validation
  belong to the complete core load, since a delta is not a complete world.
- Each load reads roster, components, and metadata in one transaction. PostgreSQL
  uses a read-only REPEATABLE READ transaction; SQLite holds one read transaction.
- Stored column decode errors return storage errors rather than panicking. Present
  malformed `next_id` or `schema_version` values are errors, including on an empty
  database. Only absent metadata receives the documented missing-marker fallback.

- On load, the DB primary key and the entity's own `Id` component are checked to
  agree in every build. `LoadError::IdMismatch` retains both the blob id and the
  optional component id, malformed `Id` values retain their parse error, non-object
  blobs are diagnosed separately, unknown component tags and malformed component
  values (`LoadError::InvalidComponentData`) retain the blob id and the registry
  error, and duplicate entity blobs are rejected before spawn.
- Per-component storage can represent states a single blob could not, so load rejects
  them rather than dropping data: an entity whose rows reassemble with no `Id`
  component is a hard error (an Id-less entity would otherwise only detonate at the
  next snapshot), and component rows referencing an entity absent from the roster
  (orphans a roster-driven load would silently skip) are a hard error too.
- An unknown component tag on load is a hard error, not a silent skip, and a load
  error is **fatal**: the runtime refuses to boot rather than run an empty world.
  Running empty would reissue ids from 1 that the next save would write over the
  still-stored entities, so refusing to boot is what keeps a load failure from
  becoming data loss. Surfacing the mismatch beats silently dropping data.
- A complete-world load rejects every relation target absent from that world and
  every cycle in an `ACYCLIC` relation before rebuilding derived indexes. This is a
  full-world invariant; future shard-scoped loading must replace locality with
  locator-aware remote-reference validation rather than disabling the check (see
  [sharding.md](sharding.md)).
- **Schema version and the migration seam.** Every save stamps a `schema_version`
  into `meta` (`SCHEMA_VERSION` in `musce_persistence`). On load, the stored
  version is compared against the current one and the blobs pass through a
  migration seam (`migrate_blobs` in `musce_host`) before they are deserialized.
  Bumping `SCHEMA_VERSION` and adding a transform keyed by the version it migrates
  from is how a renamed or reshaped component lands without breaking old saves: the
  transform is a function you write at the seam, not surgery on the load path. The
  version marker exists from the start precisely so the *first* migration is
  possible; retrofitting versioning onto already-written worlds is the harder
  problem it avoids. No transforms exist yet (the schema has only ever been at
  version 1), and the seam is a no-op for a current-version world. A nonempty
  world with no marker, or any version without an explicit transform, is a hard
  boot failure. Loading it unchanged could succeed and let the next save stamp the
  current version over untransformed data. A truly empty database may omit the
  marker because it contains no vocabulary to migrate. The seam takes the full
  `&mut Vec<EntityBlob>` (not a fixed slice), so a transform can add or drop whole
  entities, not just mutate them in place; whole-world or structural migrations
  (splitting an entity, not just renaming a tag) are still deferred until a concrete
  case asks for it.
- **`schema_version` versions the vocabulary, not the layout.** It marks the
  component tag/value shape, and the seam runs on already-reassembled blobs, so it
  cannot express or migrate a change to the *physical* table layout. Pointing new
  code at a database written in an older physical layout fails to load and refuses to
  boot (it never corrupts): the stored data is left untouched. With only dev worlds
  today that means recreating the DB; a real layout migration would be a one-time
  operational step outside the seam.

## Backends

Two backends exist behind the `Persistence` + `KvStore` traits: `SqliteStore`
(dev and embedded) and `PostgresStore` (production). The runtime holds a
`WorldStore` enum that forwards to whichever the connection URL's scheme names
(`sqlite://…` / `sqlite::memory:` vs `postgres://…`), so app code, `run`, and the
persistence task never name a backend. Accounts use the same selected
`WorldStore` through `AccountStore`. Account initialization creates the keyed
`account_preferences` table on both backends. Preference edits run through
the account task independently of world saves and account row upserts.
See [accounts.md](accounts.md).

The schema is **logically identical** across backends and stays that way by
construction: each table is written once as a template whose only variable is the
dialect's type word, so structural drift is impossible. The forced differences are
exactly three, dictated by Postgres's type system and how sqlx maps Rust types:

| Column kind | SQLite | Postgres |
|-------------|--------|----------|
| 64-bit ids  | `INTEGER` | `BIGINT` (SQLite `INTEGER` is already 64-bit; PG's is 32) |
| cold bytes (`kv.value`) | `BLOB` | `BYTEA` (PG has no `BLOB`) |
| `is_su` flag | `INTEGER` | `BOOLEAN` (sqlx binds a Rust `bool` per dialect) |

Everything else, including `data` as **JSON text** on both, is identical. JSONB is a
Postgres-specific optimization left deferred behind the trait, not used yet; the two
backends stay parallel until a concrete need earns it.

The risky load logic (the id-less and orphan checks, the `next_id` floor, and schema
version refusal) is a single backend-free function each store hands its extracted
rows, so both inherit the same invariants and it is unit-tested without a database.
Cross-backend parity is verified in CI, which reruns the black-box store tests against
a real Postgres.

**Deployment note:** unlike SQLite (`create_if_missing`), Postgres has no
create-on-connect. The database must already exist; `init` only creates tables
within it. A remote Postgres only adds latency to the async save path, never to the
tick. Off-box deployment remains an operational option when measured capacity or
operating requirements justify it; the built backend does not imply that deployment.

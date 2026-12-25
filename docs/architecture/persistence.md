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

The sim thread calls `World::try_snapshot` to capture a **delta** and hands the
completed snapshot to the persistence thread. The writer handles database I/O.
After `App.seed` the host marks all live entities dirty. The first save includes
both spawned entities and any template rows loaded by the seed.
A world restored from storage starts clean. Once the sim thread has rebuilt the world, it
releases the input blobs before the host creates the operator or starts play.

Each `World` mutator marks the entity dirty when it writes a persisted component
or forward link. Apps must use these mutators even when a component allows
writes through shared references. A write through a retained alias bypasses
dirty tracking. See the [component contract](world-queries-and-mutation.md).

Capture checks each dirty app component against its registered decoder before
the writer can replace the last good save. Identity and relation links always
encode as unsigned integers. `Name` and `Description` accept any string.
These core types skip the extra decode. Encoding rejects nonfinite floats
before JSON can turn them into `null`. A marker or an optional field can
legitimately encode as `null`. The app owns the meaning of custom encodings.
The convenience method `World::snapshot` panics on a capture error.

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

- Capture copies the pending deletes. Only confirmation clears them.
- The writer prepares the roster and encodes component rows before it takes
  the store's only connection. The writer checks the stored metadata and
  applies the delta in one transaction. Each upserted entity has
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

**Dirty IDs clear only after capture succeeds.** An encoding or decoding error
identifies the entity and component tag. The host stops with that error before
queuing a save. All dirty IDs and pending deletes remain intact.

- After capture, any further write enters the next delta.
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
snapshot. The sim checks for cancellation after pending saves settle and
after capture, before submitting a delta. A network timeout cannot hide a
capture error. Account and cold workers finish accepted writes before `run`
returns. See [world durability](production-hardening-durability.md).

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

- Both stores require an object with an `Id` matching the blob ID, unique live
  IDs, disjoint live and deleted sets, and a representable identity successor.
  The writer checks that the JSON reader can parse the encoded values, even
  for snapshots built directly by a caller. Core validates component types
  and relations when the complete world is available.
- The incoming `next_id` must exceed every live and deleted ID in the delta
  and must never fall below the stored counter. Compare counters as unsigned
  integers. An empty delta can otherwise cause reuse of a deleted ID after
  restart. Equal counters are valid. The host still has to order saves.
- A malformed component row reports its unsigned entity ID, component tag
  and JSON parser error. The error omits the stored payload.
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
- **Schema version and the migration seam.** Each save records
  `SCHEMA_VERSION` in `meta`. An ordinary delta can initialize an empty store
  or update a world at the current version. The transaction rejects a missing
  version over existing rows, a malformed version or a different version.
  Otherwise a delta could label untouched rows as current. At boot the host
  checks the version in `migrate_blobs` before typed deserialization. Only
  version 1 is supported. A future migration must commit the transformed rows
  and the new version together. See [deferred work](../deferred.md#game-versioning).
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
| `su` flag | `INTEGER` | `BOOLEAN` (sqlx binds a Rust `bool` per dialect) |

Both backends use **JSON text** for `data`. Portable text fields, including
[cold keys](cold-storage.md), must exclude NUL. JSONB is a
Postgres-specific optimization left deferred behind the trait, not used yet; the two
backends stay parallel until a concrete need earns it.

The risky load logic (the id-less and orphan checks, the `next_id` floor, and schema
version refusal) is a single backend-free function each store hands its extracted
rows, so both inherit the same invariants and it is unit-tested without a database.
CI reruns the store tests against PostgreSQL using `MUSCE_TEST_DB`. Each test
creates its own schema and drops it after the test, so separate processes
can share a database.

**Deployment note:** unlike SQLite (`create_if_missing`), Postgres has no
create-on-connect. The database must already exist; `init` only creates tables
within it. A remote Postgres only adds latency to the async save path, never to the
tick. Off-box deployment remains an operational option when measured capacity or
operating requirements justify it; the built backend does not imply that deployment.

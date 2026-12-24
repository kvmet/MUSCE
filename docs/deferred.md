# Deferred engine work

## World and ECS

### Journal marks across worlds

Revisit when a reader uses multiple worlds or keeps a mark across world
replacement. A [mark](architecture/world-queries-and-mutation.md#the-write-journal)
checks its generation and offset within one journal. A different journal can
accept the same pair and skip writes. Bind marks to their journal and test
two worlds with identical offsets and generations.

### Large index buckets

Revisit when profiling shows that moving or removing many entities from one
[index bucket](architecture/indexes.md) threatens the tick budget. Each removal
scans the remaining bucket. Tracking positions would speed up removal but add
state to every entry. Compare the cost under the game's workload and verify
the resulting membership against a fresh build.

### Carried entities at movement time

Revisit when a reaction needs to know exactly what an entity carried at the
instant it moved. A [movement fact](architecture/facts.md) identifies the mover.
A later traversal sees current contents, including later pickups and excluding
items already destroyed. Test both cases before adding any per-move capture.

### Nested possession

Revisit when a game lets players drive characters that also control other
entities. The [control root](architecture/ecs-and-relations.md#control-and-focus)
can differ from the character attached to a session. Define who can drive each
body and how a player releases control when several controllers share a target.

## Accounts and persistence

### Game versioning

Revisit game versioning in Pass 7 at the [engine and app boundary](architecture/engine-and-app.md),
before the first game keeps a saved world. The [engine schema version](architecture/persistence.md#integrity-and-evolution)
cannot identify a game's component vocabulary. Decide how a game declares its
version and how to treat existing worlds without a game version. Save the
version with the rows in one transaction.

Add a fallible game migration hook before `World::load` with the first
incompatible game change. Test a renamed tag at an unchanged engine version.
A failed migration must leave the old rows and version intact. After a
successful commit, a second boot must skip the transform.

### Migrations that add or remove entities

Revisit with the first migration that changes which entities exist. Marking
survivors dirty leaves removed entities in storage. Record deletions, preserve
the ID counter and decide whether an empty result should trigger the game
seed. Verify restart after removing one entity and after removing the last.

### Superuser indexes

Revisit if the [operator check](architecture/authorization.md#the-operator-seed)
causes measurable startup delays. Compare query plans and boot times on a
representative account table. Preserve detection of malformed authority even
when a valid operator exists.

### Portable cold keys

Revisit before transferring SQLite data with NUL in text keys to PostgreSQL,
or when a game needs such keys. Decide how to encode or reject those keys
without stranding [cold content](architecture/cold-storage.md). Check existing
references and round trips on both stores. Check preference text for the same
restriction before a transfer.

## Host runtime

### Store reuse after cancellation

Revisit when a caller needs to restart immediately after cancelling
[`run`](architecture/concurrency.md). A write can race cancellation or
already be in flight. Until then, set the shutdown flag and await `run`
before reusing the store. Require a way to wait for the old writers or
prevent them from committing after restart. Test with a blocked write to
an entity that the replacement host saves. Releasing the old write must
leave the newer value intact.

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

### Command audiences after a focus change

Address this in the separate `musce_action` review. Commands and pointed
actions pass an audience index into dispatch before the handler runs.
If the handler changes focus, even narration emitted after the change
can reach the old body's connections. By delivery time, the host has lost
the original target and exclusions. Resolve the audience at publication
and decide how to treat earlier events in the same batch. Test both
paths with two drivers, direct replies, exclusions and observation counts.
See [command output](architecture/command-dispatch.md).

### Waiting commands across character changes

Revisit when a game supports multiple selectable characters or needs
per-character queues. Commands wait on the connection and use its current
actor at execution. Decide whether to keep, discard or bind waiting input
when `@play` changes characters. Test lines and pointed actions on a switch,
on reselecting the same character and on a failed selection.

### Admin actions after a spent turn

Revisit with the first admin verb that needs turn pacing or a policy
barring admin verbs from performing actions. The host records performed
actions for queues and systems. Admin verbs still run immediately, so
recording an action cannot prevent a second admin commit. Test both
orders of admin and ordinary actions, repeated admin actions and ordinary
builder mutations.

### Lookups during a pending login

Revisit if a client needs reads suspended during an identity change.
[Pending credentials](architecture/authorization.md#the-runtime-flow)
leave lookups with the current session. Test snapshots and offers during
both successful and refused account switches before changing this rule.

## Affordance authoring

### Comparing text and symbols

Extend [`distinct`](architecture/affordance-authoring.md#closed-logical-vocabulary)
when a game guard needs to compare two Text values or two Symbols in the
same domain. The evaluator supports these comparisons in ordinary guards.
The macro accepts only Entity operands. Test mismatched sorts and domains.
Keep the Entity restriction in prediction filters and formulas that read gauges.

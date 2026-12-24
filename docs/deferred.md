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

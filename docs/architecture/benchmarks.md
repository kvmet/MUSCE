# Benchmarks

The engine carries a small set of [criterion](https://docs.rs/criterion) benchmarks
so a performance decision is made against measured cost, not a guess about where the
time goes. They exist to answer one recurring question: *where should effort go
next?* A bench earns its place only if it can move that answer, so the set stays
small and each one targets a cost that could realistically drive a redesign.

## Layout: micro next to the code, macro at the assembly point

Benchmarks live with the layer they measure:

- **Microbenchmarks** sit in the crate that owns the hot path, so they measure it
  directly with no indirection: `musce_core/benches/world_ops.rs` for the in-memory
  ECS, `musce_persistence/benches/snapshot_roundtrip.rs` for the DB round-trip.
- **Macrobenchmarks** sit in `musce_ref`, the only crate that assembles the whole
  stack into a running app with a real command table and seed. A command-latency
  or tick-cost number is only meaningful end-to-end, so it belongs where the app
  is composed, not against a stubbed world.

This split is deliberate: a micro-bench wedged into `musce_ref` would measure the
hot path through three layers of app content and tell you nothing crisp; a macro
bench in a lower crate can't see the real verbs or systems.

| Bench | Crate | Question it answers |
|-------|-------|---------------------|
| `world_ops` | `musce_core` | How do containment lookups, the move/relate path, the cascade despawn, and in-memory snapshot serialize/deserialize (`world_load` rebuilds the reverse relation lists) scale with world size? |
| `snapshot_roundtrip` | `musce_persistence` | How does the DB save/load cost scale with entity count, and how much of it is SQL vs serialization? |
| `command_latency` | `musce_ref` | What does dispatch cost for `look`, `go`, and `say` with 128 connected witnesses or 128 NPCs? |
| `tick_work` | `musce_ref` | What do 100 idle ticks cost in the seed world and with 128 additional controlled bodies without connections? |
| `index_query` | `musce_ref` | When does a maintained secondary index (the spatial `near`) beat a naive full scan, and at what world size do they cross? |
| `plan_search` | `musce_agency` | Which axis drives the forward planner's cost (Known values, horizon, schemas the goal cannot use, independent subgoals), and how does the commit check grow with the world? |
| `pursuit` | `musce_ref` | What does one replan with metered goal assignments cost over the reference vocabulary as a room fills, or as three rooms fill when the route crosses them, and what does a whole performed pursuit cost as the world grows? |

## Running them

```
cargo bench                              # every bench in the workspace
cargo bench -p musce_core                # one crate
cargo bench -p musce_core --bench world_ops -- contents   # one bench, one filter
```

Criterion writes HTML reports and its own run-over-run comparison under
`target/criterion/`; a second run reports the delta against the previous one
automatically.

## Reading the numbers

- **Slope beats absolute time.** The size-swept benches (`contents`, `snapshot`,
  `save`, `load`, `despawn_reparent`) matter for how cost grows, not the raw µs on
  one machine. A cost that turns from linear to superlinear as the world grows is
  the signal; a single fast number is not. Absolute timings are machine-relative
  and not worth committing to a doc, which is why none are pasted here.
- **The scaling benches are the decision-drivers.** They exist to catch a cost
  that only bites at scale, which is exactly the cost a redesign is weighed
  against.

`contents` measures iterating the borrowed reverse-index slice. The lookup itself is
O(1) and allocation-free; the sweep catches regressions in per-occupant traversal.

`move_entity/reparent` moves one item between two rooms. Each timed iteration
includes draining facts and clearing the write journal so neither buffer
grows across samples.

`snapshot` marks the full world dirty before each timed serialization. Dirty
marking and snapshot disposal are outside the timer; each iteration checks that
the payload contains every item plus its room. Throughput counts those rows.

`snapshot_roundtrip` opens an in-memory SQLite store for app
`snapshot_roundtrip`, version `1`. Timed saves and loads include app metadata checks.

`dispatch/say_128` reuses a prepared audience index and drops deliveries
before network rendering. `dispatch/say_npc_128` queues views for 128 extra
creatures without connections. Both rotate the queue once per command.
`tick_work/crowd_128` runs the real systems with an empty connection map to
measure witness capture without network fan-out.

### What the set already shows

These findings are durable enough to record, because they point at where the next
work is (re-check them, don't trust the prose blindly):

- **The world save is the cost that scales, and it was dominated by SQL
  round-trips, not serialization.** Building the in-memory `Snapshot` is roughly two
  orders of magnitude cheaper per entity than writing it through the SQLite backend.
  The backend wrote one row per component inside a transaction, so the row-at-a-time
  inserts, not the JSON work, were where the time went. Batched multi-row inserts
  were the cheaper first win, and they landed: `save` now flattens the snapshot and
  issues batched `INSERT`/`DELETE` statements (chunked under each backend's
  bind-variable limit) instead of a statement per row. Measured against a `pre-batch`
  baseline on the in-memory SQLite bench, that cut `save` by ~9-10x across the sweep
  (100/1k/10k entities: ~4.6->0.5 ms, ~52->5.1 ms, ~504->54 ms), leaving `load`
  unchanged (it was already three bulk SELECTs). Delta snapshots and per-component
  storage are also built (see [persistence.md](persistence.md)); current save cost
  scales with changed entities. These batch measurements do not measure the
  incremental-save gain or establish a new optimization requirement.
- **The in-memory engine loop is not currently a concern.** Command dispatch and a
  bare tick sit in the low microseconds against the seed; the ECS hot paths (`hecs`
  queries) are fast. Effort spent there now would be premature.
- **The spatial index is a retrieve, and it earns its keep at small-MUD scale.**
  `index_query` pits the indexed `near` against a naive full scan that selects the
  same region, both returning the set unordered so the number is pure retrieval cost.
  The indexed retrieve is flat in world size (O(keys + results): ~2.4 us at 100 rooms
  rising to a ~5.5 us plateau once the region is fully populated); the scan is linear
  (~0.6 us at 100 rooms up to ~138 us at 100k). They cross around **~1k rooms**, and
  past that the retrieve wins by the full O(world)/O(results) margin (~25x at 100k).
  The earlier "~70k crossover" was an artifact of a `near` that scanned its retrieved
  candidates and re-read each one's position from the ECS; a linear archetype scan
  beats that random-access pattern until the world is huge. Turning `near` into a
  pure retrieve (union the covered cells' buckets, filter nothing) is what moved the
  crossover by ~70x. Cell size trades region precision against the number of bucket
  lookups; it is a granularity knob, not a performance lever (see indexes.md).

- **The guided planner's cost grows about linearly on each axis.** `plan_search`
  reports meter units, which count search work exactly. The table holds only the
  groundings relevant to the goal, so binary schemas cost no more per doubling
  than unary ones. Units double per doubling of Known values: 10,046 units
  (1.0 ms) at 256 values for unary schemas, and 3,275 units (0.32 ms) at 64
  values for binary schemas. Relevance cost unary schemas 5 to 23% over the full
  table, because the backward pass costs more than the few groundings it drops.
  A unit costs 85 to 105 ns across the sweep, so units track time within 2x.
  Units grow about linearly in schemas the goal cannot use (374 to 7,414 units
  from 0 to 64 at K=8), and about 1.5x per independent subgoal. An unreachable
  goal costs the table and one estimate, flat in the horizon, because the root
  is a dead end. Over the reference vocabulary (`pursuit` `replan`), the mouse's
  replan costs 946, 1,621, 2,971, and 5,671 units (0.11, 0.18, 0.33, and
  0.62 ms) at 5, 10, 20, and 40 items, well inside the game's `BUDGET` of
  100,000. The exhaustive search, kept as the test reference, grows as the
  branching factor to the horizon (about 4x per doubling of K at H=2, 8x per
  horizon step, 12x per subgoal), a reachable goal saves it nothing, and the
  `BUDGET` abandons the mouse's replan at 20 items.
- **A route across rooms costs about 1,900 units more than a route in one
  room, plus 225 units per item against 135.** The magpie's
  request (`pursuit` `replan/magpie`) walks to a den, takes a bead, walks to a
  roost, and stows it, with the items spread over the three rooms. It costs
  3,294, 4,398, 6,684, and 11,178 units (0.42, 0.54, 0.75, and 1.2 ms) at 5,
  10, 20, and 40 items, linear in items. At 40 items the query over what the
  magpie perceives costs 514 units and the rung's table 5,008; each walk search
  costs 133 units. `helpful` takes every tied achiever: `drop(bead, nest)`
  ties `put` in the relaxation but is never applicable, and with one achiever per
  atom the search expanded every other candidate first, at 24,749 units.
- **A turn costs about the same in any size of world.** The commit check reads
  the world's write journal, so it reads only the slots the commit wrote. One
  `support` turn (dispatch, perform, check) costs 19 us at 100 entities outside
  the room and 63 us at 100k, where two full-world scans cost 74 ms. A whole
  `pursuit` (plan, take, eat) costs 0.20 ms at 100 entities and 0.26 ms at 10k,
  where the scans cost 23 ms. Both benches return the world from the timed
  routine, so its drop is not timed.

## Measuring a change's gain

The reason to keep baselines: when a performance change lands, its gain should be
*measured*, not asserted. Criterion supports named baselines for exactly this. Just
before the change merges, capture the pre-change numbers on the current code:

```
cargo bench -- --save-baseline pre-<change>
```

then after the change, compare against it:

```
cargo bench -- --baseline pre-<change>
```

The baseline must be captured on the immediately-preceding code, not weeks earlier,
or unrelated drift pollutes the delta. The batched-save win already used this: a
`pre-batch` baseline on `snapshot_roundtrip` is what turned "batching should help"
into the ~9-10x above. Capture a fresh baseline for the next measured change.
The [durability investigation](production-hardening-durability.md) should measure
the built delta-save path at the proposed cadence before adding storage machinery.

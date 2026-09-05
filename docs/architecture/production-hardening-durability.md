# Production Hardening: World Durability

> Status: final-save failure handling is built and tested. Crash-window
> investigation is worthwhile now; a world-delta journal remains conditional.

## Final-save contract

Shutdown settles outstanding saves before capturing the final snapshot. Failed
periodic deltas are re-dirtied first, so the final snapshot includes their latest
state and pending deletes. The host returns success only after that write succeeds.
A failed final write returns its storage error; a closed snapshot or acknowledgement
channel also returns an error. Shutdown makes one final save attempt rather than
retrying indefinitely. Background account and cold work drains before `run` returns,
including on failure.

Tests cover a forced read-only SQLite failure, closed channels, and recovery of
unchanged, changed, and deleted entities after a pending periodic save fails.

## Investigate the crash window

Choose the acceptable crash-loss window and what player-visible success promises.
The current snapshot includes command, system, sequence, and reaction mutations;
load restores state without executing game handlers. Account and cold-store writes
already use separate directly durable paths.

Benchmark the existing delta save at the required cadence, including every tick,
before adding storage machinery. Measure write latency, queue growth, and restart
cost on the intended backend and workload. If ordinary delta transactions meet the
chosen window and throughput, use that path.

A durable-before-success promise would also require withholding mutation success
until acknowledgement and defining the fault policy for failed writes. Because the
world has already mutated and has no rollback, that policy must stop further
mutation or otherwise preserve the promise. These requirements are conditional on
choosing that stronger contract; final-save correctness is independent of them.

## Conditional candidate: world-delta journal

Build a journal only if the measurements justify it. Its recovery unit is stored
state, because commands do not cover every mutation and replay can duplicate
narration or external operations:

- Capture schema-versioned dirty entity blobs and deletes after commands and
  systems at a defined tick boundary, with explicit ordering.
- Append each batch atomically, then acknowledge it.
- Load the base world and apply committed deltas without rerunning handlers,
  emitting events, or replaying account and cold-store operations.
- Compact into the base tables transactionally and remove only the incorporated
  prefix.
- Give dirty draining, failed append recovery, confirmation, and compaction one
  ownership contract so failure cannot drop or apply a delta twice.

If selected, test crashes before append, before acknowledgement, during compaction,
and before truncation. Cover repeated mutation/despawn ordering, schema migration,
id high-water behavior, backend parity, and bounded restart cost. Completion means
the chosen crash-loss window and success promise are explicit and verified.

# Production Hardening: World Durability

> Status: ordered-save failure handling is built and tested. Further work waits
> for a concrete crash-loss objective, backend, and representative workload. A
> world-delta journal remains conditional on measurement.

## Ordered-save contract

If [snapshot capture](persistence.md#snapshot-model) fails, the host stops
before submitting the delta. The error names the entity and component tag.
Earlier accepted saves can still complete.

The writer stops on the first failed world save and discards later queued deltas.
The sim exits on the failed acknowledgement or channel closure. The host retains
the original save error across channel races. Later deltas can depend on earlier
creates, so skipping a failed delta would break the stored world's relations.

Shutdown settles successful outstanding saves before capturing the final snapshot.
A pending failure aborts that submission. Success requires the final write to
succeed. Accepted account and cold writes drain even if the login veto or
decoder panics or the sim drops its reply channels. Cancelling `run` does
not wait for writes. Await [shutdown](concurrency.md) before reusing the store.

A transaction commits all its changes or none, but a COMMIT error can leave the
caller uncertain which occurred. Fail-stop prevents later deltas from committing
past that point. It does not recover unsaved simulation state or promise that
player-visible success is already durable.

Regression tests cover queued dependent saves, periodic and final failure, closed
channels, original error propagation, and draining accepted background operations.

## Measurement gate

Begin this work only when a deployment chooses the acceptable crash-loss window,
backend, representative workload, and what player-visible success promises.
The current snapshot includes command, system, sequence, and reaction mutations;
load restores state without running game handlers. Account and cold-store writes
already use separate directly durable paths.

Benchmark the existing delta save at the required cadence, including every tick,
before adding storage machinery. Measure write latency, queue growth, and restart
cost on the intended backend and workload. If ordinary delta transactions meet the
chosen window and throughput, use that path.

The current synthetic in-memory SQLite snapshot benchmark is only partial evidence.
If measurements show queue growth, first evaluate the cheaper response: cap
outstanding saves or suppress a new snapshot while one is pending, while preserving
dirty state. A journal is not the first backpressure mechanism.

A durable-before-success promise would also require withholding mutation success
until acknowledgement and aligning the existing fail-stop policy with that promise. The
world has already mutated and has no rollback. Withholding feedback remains
conditional on choosing that stronger contract.

## Conditional candidate: world-delta journal

Build a journal only if the measurements justify it. Its recovery unit is stored
state, because commands do not cover every mutation and replay can duplicate
narration or external operations:

- Capture schema version, dirty entity blobs, deletes, and the `next_id` high-water
  mark after commands and systems at a defined tick boundary, with explicit
  ordering.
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

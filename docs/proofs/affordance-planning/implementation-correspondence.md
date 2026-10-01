# Implementation correspondence
> Status: reviewed and approved (register step 7). This is the
> coverage map of completion criterion 6: what production implements,
> partially implements, diverges from, or lacks, relative to the approved
> Layer 0 specification and proofs. It maps; it certifies nothing. A spec
> lemma's approval says nothing about these rows, and closing a row needs its
> own conformance work and check.

Statuses: `implemented` (the surface behaves as specified), `partial` (some
specified checks or clauses exist, others do not), `divergent` (production
behavior contradicts the specification), `absent` (no counterpart runs).
Sources were read for the Section 4 and 5 rewrites; re-read them before
closing a row.

## Per-definition map

| Specification | Status | Production counterpart and gap |
| --- | --- | --- |
| C-D1.1 to C-D1.6 language and evaluation | partial | Evaluator uses live Entity locals and tagged values ([schema.rs](../../../musce_action/src/schema.rs), [state.rs](../../../musce_action/src/state.rs)); executable `Value::Text`/`Value::Symbol` comparisons exist outside the approved Entity-only sorts (Text locals are rejected on the planner path); the planner collapses evaluation errors to false, contradicting C-D1.6; no whole-query validation |
| C-D2.x effects and nominal transitions | partial | Infallible mutate phase on the sim thread ([actions.md](../../architecture/actions.md)); `alloc_id` uses `checked_add` before it advances the frontier or spawns ([world.rs](../../../musce_core/src/world.rs)), so `IdSpaceExhausted` leaves no partial entity. A compound handler can mutate then fail, which D5.2 permits: it stops and withholds bindings, and no C-D2/C-D3 blanket no-partial-commit obligation exists to contradict |
| C-D3.x identity, allocation, binding | partial | Exact Entity equality native; no binding store or `ResultRef`: plans are `Vec<GroundAction>` with plan-time inputs, so result handoff means re-planning against an expanded `known` list ([planner.rs](../../../musce_agency/src/planner.rs)) |
| D4.1 query validation | absent | Planner takes no validated query: no validation pass, no authority context; exclusions exist only as plan-time `Step` filtering via `plan_excluding`, not D4.1's validated resolved exclusions |
| D4.2 to D4.4 edges, routes, results | divergent | Backward regression with an effect index and condition-vector dominance, not D4.6's forward traversal; `Option<Plan>` reports cutoffs through logging; an incumbent can be returned after a cutoff, which D4.4 reserves |
| D4.5 exact arithmetic and metering | divergent | `u32` saturating weights ([lib.rs](../../../musce_agency/src/lib.rs)); no shared work meter |
| D4.7 reduction discipline | divergent | Dominance pruning runs with neither of D4.7's open proofs (register P4); the reference procedure uses no reduction |
| D5.1 dispatch | partial | `validate_grounding` plus gate and guard per attempt cover items 2 to 4 ([perform.rs](../../../musce_action/src/perform.rs)); item 1 is moot (concrete inputs, no store); no exclusion re-check (item 5) |
| D5.2 commit boundary, store, interval | partial | The mutate phase is infallible once run, but the handler holds mutable world access before the outcome and result validation ([perform.rs](../../../musce_action/src/perform.rs)): refusal or validation error after mutation is possible, and a compound handler can leave an earlier step's mutation behind (a primitive create's `alloc_id` checks exhaustion before it mutates, so that partial state is the compound handler's, not a primitive's). A post-mutation error is no D5.2 violation by itself (D5.2 demands stopping and withholding bindings, not rollback); mutate-only-on-commit and refusal-without-change are open handler-discipline obligations; no store, so no binding rules; the commit-interval discipline (D6.1 premise 4) is unaudited |
| D5.3 continuation support | absent | No post-commit support test; `EffectOracle` checks post-commit state only in tests ([contract.rs](../../../musce_action/src/contract.rs)) |
| D5.4 sufficiency, reduced validators | absent | No validator, so nothing to reduce; invariance proofs owed by any future one |
| D5.5 mismatch and replanning | partial | Driver discards the tail on `Refused` and re-derives when the plan empties ([driver.rs](../../../musce_agency/src/driver.rs)); with no support test, mismatch has no trigger; `MAX_REPLANS` is policy as allowed |
| D5.6 result taxonomy | partial | `PerformOutcome`, `Refusal`, `PerformError` cover most: `Refused(Gate)`/`Refused(Guard)` are D5.1 `Blocked`, a non-deterministic handler refusal (`Refusal::Resolution`) is D5.2 `Refused`, and a Deterministic handler refusal is `PerformError::DeterministicRefusal` (a D5.2 `Error`, a contract violation); post-commit `Mismatch` does not exist; the reference app's pursuit callers convert `PerformError` into `Beat::Refused` and continue replanning ([hoard.rs](../../../musce_ref/src/hoard.rs), [consume.rs](../../../musce_ref/src/consume.rs)), an error-to-refusal collapse D5.6 and C-D1.6 forbid |
| D6.1 composition premises | absent | Premise 2 fails (D4 rows), premise 3 unchecked, premise 4 unaudited, premise 5 unmet (rows above); T6.1's production claim is therefore open as a whole |

## Open obligations this map closes against

| Obligation | Closure condition visible here |
| --- | --- |
| O1 read coherence | A reader-contract conformance check on the world and app read paths; currently unchecked |
| E1 dispatch | An exclusion re-check plus an occurrence-keyed result store (C-D3.1/C-D3.2) with `PlanArgument` references resolved before the dispatch checks would make the D5.1 row `implemented`; a store without item-1 resolution changes nothing executable |
| E2 mismatch detection | A post-commit support test (D5.3) in the execution path |
| D5.2 commit boundary (E1/E2 adjacent) | Handler discipline: mutate only on commit, refuse without world change. A primitive create is already atomic (allocation exhaustion precedes any mutation); what remains is a compound handler leaving an earlier step's mutation behind. Post-mutation errors need no rollback, only stopping and withholding bindings |
| P1 to P3, P4 | Planner conformance work per the D4 rows; P4 needs D4.7's proofs before any reduction, or dominance removal |
| C1 | Conformance to D6.1 premises 2 to 5, each tracked in the map above |
| C2 | Not on this map: owed by Extension 1 per D6.2, outside Layer 0 |

## Relation to the language coverage audit

The [language coverage audit](language-coverage-audit.md) answers the intended-
API question L0 (does the language represent the required engine
functionality), with L0.2 and L0.3 closed in the inexpressibility sense and
L0.5 decided at step 6. This file answers the different question of criterion
6: which specified behaviors the current code implements. The two do not
subsume each other: full L0 coverage with these rows open would still leave no
production guarantee, and closing rows without L0 coverage would certify
conformance to an inadequate spec.

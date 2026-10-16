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
Sources were last re-read against every row at commit `cbb9b32`; re-read them
before closing a row.

## Per-definition map

| Specification | Status | Production counterpart and gap |
| --- | --- | --- |
| C-D1.1 to C-D1.6 language and evaluation | partial | Evaluator uses live Entity locals and tagged values ([schema.rs](../../../musce_action/src/schema.rs), [state.rs](../../../musce_action/src/state.rs)); executable `Value::Text`/`Value::Symbol` comparisons exist outside the approved Entity-only sorts (Text locals are rejected at schema registration; a non-Entity goal local yields no planner grounding); guards are validated whole at registry build (`validate_schema`, [perform/validation.rs](../../../musce_action/src/perform/validation.rs)), goals are not; the planner collapses evaluation errors to false, contradicting C-D1.6: `holds` and guard evaluation in `regress` ([planner.rs](../../../musce_agency/src/planner.rs)), `gauge_impact` ([regression.rs](../../../musce_agency/src/planner/regression.rs)) |
| C-D1.7 affordances, gate, planner admission | partial | Schemas carry a typed signature, ordered guards with reasons, effects, a gate, and a resolution mode ([schema.rs](../../../musce_action/src/schema.rs)); the gate reads only the account `Verdict` (`Gate::permits`, [dispatch.rs](../../../musce_action/src/dispatch.rs)), a stable state-free case of `gate(auth, actor, GroundAction)`; the effect vocabulary adds `ShiftGauge` (Extension 1). The planner never evaluates the gate, and `effect_index` admits an affordance whose declared results are non-Entity, contrary to the Entity-only grounding rule; non-Entity inputs get no grounding only because input candidates are Entity values (`ground_inputs`, [planner.rs](../../../musce_agency/src/planner.rs)) |
| C-D2.x effects and nominal transitions | partial | A stated infallible mutate phase on the sim thread ([actions.md](../../architecture/actions.md)) that handlers cannot report against (no failure outcome, see D5.2); `alloc_id` uses `checked_add` before it advances the frontier or spawns ([world.rs](../../../musce_core/src/world.rs)), so `IdSpaceExhausted` leaves no partial entity. A compound handler can mutate then fail, which D5.2 permits: it stops and withholds bindings, and no C-D2/C-D3 blanket no-partial-commit obligation exists to contradict. No production successor construction (C-D2.4 to C-D2.10) exists; the test-only `EffectOracle` ([contract.rs](../../../musce_action/src/contract.rs)) checks advertised clauses, not the frame |
| C-D3.x identity, allocation, binding | partial | Exact Entity equality native; C-D3.4's frontier is implemented (`alloc_id`, [world.rs](../../../musce_core/src/world.rs)); the C-D3.5 Create certificate is not checked at commit (`validate_results` checks arity and sort only, [perform.rs](../../../musce_action/src/perform.rs)); no binding store or `ResultRef`: plans are `Vec<GroundAction>` with plan-time inputs, so result handoff means re-planning against an expanded `known` list ([planner.rs](../../../musce_agency/src/planner.rs)); `CostModel` takes a concrete `GroundAction` and the world, without C-D3.8's planned prefix ([lib.rs](../../../musce_agency/src/lib.rs)); no C-D3.9 enumeration |
| D4.1 query validation | partial | Planner takes no validated query: no goal, exclusion, domain, horizon, or policy validation and no authority context; participating schemas are validated once at registry build (`validate_schema`, `validate_world`), which D4.1 lets a query reuse for the same registry, and alias admission holds by construction for typed registration (a relation's forward component is its own `RelTarget<R>`, never `Id`); exclusions exist only as plan-time `Step` filtering via `plan_excluding`, not D4.1's validated resolved exclusions |
| D4.2 to D4.4 edges, routes, results | divergent | Backward regression with an effect index and condition-vector dominance, not D4.6's forward traversal; applicability never evaluates the gate, and a guard with locals is evaluated in the initial world, not at the modeled node (`regress`, [planner.rs](../../../musce_agency/src/planner.rs)); `Option<Plan>` reports cutoffs through logging; an incumbent can be returned after a cutoff, which D4.4 reserves |
| D4.5 exact arithmetic and metering | divergent | `u32` weights ([lib.rs](../../../musce_agency/src/lib.rs)) accumulated with `saturating_add` (`regress`, [planner.rs](../../../musce_agency/src/planner.rs)); no shared work meter: `SearchBudget` counts only settled condition vectors and witness expansions |
| D4.7 reduction discipline | divergent | Dominance pruning (`visited` in `regress`) runs with neither of D4.7's open proofs (register P4); the reference procedure uses no reduction |
| D5.1 dispatch | partial | `validate_grounding` then gate then guards per attempt check items 2 to 4 in order ([perform.rs](../../../musce_action/src/perform.rs)), but an item 2 failure returns `PerformError::DeadActor`/`DeadInput`, an `Error`, where D5.1 requires `Blocked`; item 1 is moot (concrete inputs, no store); no exclusion re-check (item 5), which cannot fail while every dispatched step was planned with concrete inputs under the driver's current exclusion list, and becomes reachable once `ResultRef` resolution exists |
| D5.2 commit boundary, store, interval | partial | The handler holds mutable world access before the outcome and result validation ([perform.rs](../../../musce_action/src/perform.rs)): refusal or validation error after mutation is possible. A post-mutation error is no D5.2 violation by itself (D5.2 demands stopping and withholding bindings, not rollback). `HandlerOutcome` and `TypedHandlerOutcome` have no failure variant, so commit failure has no `Error` channel: `execute_move` turns a non-cycle structural error into a refusal, and `execute_eat`/`execute_attack` panic through `expect` ([affordances.rs](../../../musce_ref/src/affordances.rs)). The reference handlers refuse only before their first write (`World::relate` checks every failure first); `execute_eat` is the only two-write handler, and grounding excludes its failure modes. A narration adapter error after commit returns `Err` while the commit stands. No store, so no binding rules; the commit-interval discipline (D6.1 premise 4) is unaudited |
| D5.3 continuation support | absent | No post-commit support test; `EffectOracle` checks post-commit state only in tests ([contract.rs](../../../musce_action/src/contract.rs)) |
| D5.4 sufficiency, reduced validators | absent | No validator, so nothing to reduce; invariance proofs owed by any future one |
| D5.5 mismatch and replanning | partial | Driver discards the tail on `Refused` and re-derives when the plan empties ([driver.rs](../../../musce_agency/src/driver.rs)); with no support test, mismatch has no trigger; `Beat` has no error outcome, so a caller must report a `PerformError` as `Committed` or `Refused`; the goal is re-checked before every beat through the error-collapsing `goal_holds`; `MAX_REPLANS` is policy as allowed |
| D5.6 result taxonomy | partial | `PerformOutcome`, `Refusal`, `PerformError` cover most: `Refused(Gate)`/`Refused(Guard)` are D5.1 `Blocked`, a non-deterministic handler refusal (`Refusal::Resolution`) is D5.2 `Refused`, and a Deterministic handler refusal is `PerformError::DeterministicRefusal` (a D5.2 `Error`, a contract violation); a dead actor or input is an `Error`, not `Blocked` (D5.1 row); post-commit `Mismatch` does not exist; the reference app's pursuit callers convert `PerformError` into `Beat::Refused` and continue replanning ([hoard.rs](../../../musce_ref/src/hoard.rs), [consume.rs](../../../musce_ref/src/consume.rs)), and `execute_move` converts a structural error into a handler refusal ([affordances.rs](../../../musce_ref/src/affordances.rs)): error-to-refusal collapses D5.6 and C-D1.6 forbid |
| D6.1 composition premises | absent | Premise 2 fails (D4 rows), premise 3 unchecked, premise 4 unaudited, premise 5 unmet (rows above); T6.1's production claim is therefore open as a whole |

## Open obligations this map closes against

| Obligation | Closure condition visible here |
| --- | --- |
| O1 read coherence | A reader-contract conformance check on the world and app read paths; currently unchecked |
| E1 dispatch | An exclusion re-check plus an occurrence-keyed result store (C-D3.1/C-D3.2) with `PlanArgument` references resolved before the dispatch checks, and liveness failure reported as `Blocked`, would make the D5.1 row `implemented`; a store without item-1 resolution changes nothing executable |
| E2 mismatch detection | A post-commit support test (D5.3) in the execution path |
| D5.2 commit boundary (E1/E2 adjacent) | Handler discipline: mutate only on commit, refuse without world change, and a handler failure outcome so commit failure is an `Error`, never a refusal or a panic. A primitive create is already atomic (allocation exhaustion precedes any mutation); what remains is a compound handler leaving an earlier step's mutation behind. Post-mutation errors need no rollback, only stopping and withholding bindings |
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

# X1 Section 3. Execution and replanning

> Status: Reviewed on paper, in Lean and in Rust through X1-T3.3.

Use [X1 predictions and contracts](x1-02-transitions.md),
[action goals](x1-02-planning.md) and [revalidation](x1-02-continuation.md).
The [execution proofs](x1-03-proof.md) cover the decisions below for one
actor. The app decides whether to pursue a goal again.

## X1-D3.1 Request and observations

A pursuit holds a goal for an actor under one principal. The goal includes
the state formula and bindings or the requested action, supplied values
and constraint. Refreshing urgency leaves the same active request intact.
Replanning keeps the request but installs a new trace with an empty store.
A replacement or cancellation drops the old trace and bindings.
Achievement ends the request. A later offer, even of the same action,
starts a fresh request. No old commit can answer it.

Keep the executed labels, each occurrence's active role set, actual bindings
keyed by StepId and ParameterId, and the remaining labels with their
predicted nodes. Keep the original cost with its search result. Record
actual outcomes separately. Each X1-T2.3 witness is usable even when
the search stopped on an improvement cutoff.

An observation supplies X1-D1.2 reads, all declared fixed inputs including
availability, and the allocator frontier. Obtain coherent observations
at the start of the turn and immediately after a commit. Use the same
uninterrupted interval as D5.2 from dispatch through commit validation and
achievement, before any subsequent reactions. No outside edit can enter
that interval. Between turns, take fresh reads.

The app supplies the goal's domain at each check, including current
perception for a perception-limited goal. Limiting locals does not mask
constants. Requiring the actor to know a fact needs a goal testing that
knowledge. Neither success nor failure changes app beliefs implicitly.

## X1-D3.2 Dispatch

Check a state goal before planning or dispatch. If true, finish immediately,
even with no route or a nonlive actor. A past action or a true guard cannot
complete a new `Perform`. With no remaining steps and an open goal, request
a plan. Use X1-D2.7 and report its stop reason. A wider belief that supplies
only an empty plan cannot establish live achievement.

Before running a step, use the live predecessor and the actual store.

1. Resolve the label. A malformed reference or corrupt store is an error.
   A role absent on a valid outcome cannot support the step.
2. Follow X1-D2.8 in order. Check actor and Entity input liveness, the
   current authority gate, exact resolved exclusions, ordered guards over
   live witnesses, then app rules with their current witness policies.
3. For a `Perform` goal record whether this action matches, including
   payload and the constraint on these inputs at this read. If the planned
   terminal action no longer matches, drop the tail before running it.
   A prerequisite may legitimately fail to match.
4. Keep D5.3's stale check. Require some predicted successor from this
   live predecessor before dispatch. Use X1-D2.4 under the engine meter,
   stopping at the first accepted candidate. A true guard alone does
   not establish a planned edge. This check cannot certify the handler.

A failed live check, excluded action, unavailable role or stale step drops
the tail and requests replanning. No handler ran. A cutoff seeking a
successor reports exhaustion and prevents dispatch. Never interpret an
encountered read error as a failed guard. All execution errors stop the
pursuit and report a diagnostic.

## X1-D3.3 Resolution and publication

Once dispatched, resolution, validation, publication and the immediate
achievement check run outside the planning and replay budgets. Only
after those checks can replay spend the remaining engine allowance.

Run the handler once. A contested refusal before any write discards the
tail, excludes the exact resolved action and requests replanning. A
deterministic refusal after dispatch, refusal after a write or handler
failure is an error. No refusal publishes a binding. Evidence of writes
must include edits that were subsequently reversed.

For a reported commit take the post-state and validate before publishing:

1. Require coherent reads, monotone frontier and lawful allocation under
   C-D3.4. Check the reported outcome against the table. An unlisted
   outcome is allowed only on an open table.
2. Select the active roles and promises by X1-D2.1. Validate the exact
   tuple. Each distinct active Create role must give a different live
   identity in the interval from the old frontier up to but excluding the
   new one. Ordinary roles can alias but must also lie below the new frontier.
   Resolve all promise terms with the
   actual results. Evidence of other births is subject to the allocation
   contract. Only the active roles enter the store.
3. Check all unconditional guarantees and selected outcome clauses jointly
   on this pair of observations, including final native reads, gauge changes
   and derived readings. Compare every fixed input on each surviving old
   subject, including presence. Check even a replacement or in-place edit
   that would leave the same gauge reading.

A failed contract check is an error even if the action achieved the goal.
No partial tuple is published. The engine does not undo writes. A valid
surprise can change extra state or return different roles from intent.
The prediction frame and template defaults alone impose no extra promise.

Publish exactly the active tuple at this occurrence and report the outcome.
Never overwrite an earlier binding. A later evaluation error leaves the
commit and its published tuple intact and ends this run.

## X1-D3.4 Achievement and continuation

Check achievement before deciding whether to keep any remaining step.

- A state request completes when its formula holds on the fresh read
  under its goal policy. Another actor can satisfy it between turns.
  A dose can be observed empty before cleanup. If the handler itself
  destroys the vial, its reading is absent at the check.
- A matching action from X1-D3.2 completes `Perform` on any validated
  commit, including a miss or an allowed unlisted resolution. The
  constraint need not hold after the step. Return the actual outcome.
  The app can issue another request.

On achievement, discard the tail and any queued replan for this request.
With an open goal and no tail, request replanning. Otherwise compare the
actual post-state, frontier and extended store with the **chosen** predicted
child. For the reference check use full equality, including fixed inputs
and all readings. The outcome name alone decides neither equality nor
failure. If equal, the predicted suffix still has its witness in the
planning context. Live dispatch checks remain mandatory.

On disagreement run X1-D2.9 on the remaining labels from this commit.
Even a different possible child of the same step can invalidate a later
guard. Retain only a returned witness, replacing predicted annotations
and keeping the actual store. For example, an Exceptional sword can
still satisfy the equip guard. Scrap may fail it. A missing `product`
role prevents the planned reference from resolving.

On `Unsupported` or `Exhausted` discard the tail, report the distinction
and queue a fresh plan if the pursuit continues. Do not fall back to
checking only the next step. An error stops the pursuit. Neither replay
nor dispatch monitors weights. The app can request a new plan or rely
on a periodic refresh for fresh prices.

## X1-D3.5 Retry scope

Carry exact handler refusals across ordinary replans of this pursuit.
A periodic plan refresh clears those refusals and the retry count.
Updating urgency preserves both. The app supplies its own exclusions
independently. No automatic exclusion follows a missed
strike, a valid backlash, a block or a stale prediction. Fresh requests
can use observed results as Known inputs under app policy. Never carry
a ResultRef across routes.

Apply engine work limits and a finite retry limit. Report a limit,
exhausted search, complete lack of a route in the query, or an error
separately. None authorizes the engine to decide that the NPC has given
up. No rule guarantees another attempt or an eventual commit.

## Lean coverage

[Observation.lean](../../../proofs/Planning/Observation.lean) models one
validator decision. `Agree` compares native reads, tracked projections,
opaque values and frontiers. `same_view` and `same_point` give equal
reader inputs and equal search points under the supplied actual prefix.
`initial` covers the state check even without a route.

`x1_t3_1` compares `decideTurn` with the same context and report.
Dispatch checks label scope and the committed store before direct
admission, the terminal request test and the first successor test.
`dispatch_store` requires exact active bindings at each occurrence.
`invalid_before_fault` preserves the validation diagnostic for a fault
outside the work spent on an invalid replay. The caller fixes the probe cost function, fault positions
and diagnostics. `same_contract` checks active promises, Create freshness,
the post-action bound and survivor fields. `same_settlement` preserves the
published tuple through the immediate check and any bounded replay.
The post-action goal mask and replay query can differ from the dispatch
context. The model assumes coherent reads and lawful allocation.

`delta_exact` gives the per-slot condition for lossless edits, including
explicit absence. `reduce_iff` characterizes smaller observations on legal
inputs. Neither proves the cost of a Rust representation.

[Execution.lean](../../../proofs/Planning/Execution.lean) proves
`x1_t3_2` by induction on finite `Run` prefixes. Installation requires
`Guided.success` for the returned trace, horizon and exact predicted cost.
`planned` derives this from `x1_t2_5`. `canonical_success` transfers the
particular reduced witness and its price. Each turn uses `decideTurn`
with the prior actual trace and the chosen child. `turn_sound` proves
live admission, successor existence, terminal matching and the accepted
contract with exact publication. `post_truth` uses either the post-state
domain or the action match on the predecessor. `continuation` retains
the original witness on equality. When a commit leads to replay,
`certifiedTurn` uses the published prefix and the observed post-state.
For that valid input, `Certified` requires `Replay.correct` at every
remaining budget. `reference_replay` uses `x1_t2_6`. `canonical_certified`
requires transport only at this root. It uses `canonical_replay` to
transfer the returned witness, including the first achievement, or the
proof of no support. Both algorithms use the same
validation, fault and limit checks. Their enumeration order and cutoff
results may differ. The remaining steps have no claim to their original prices.

[Progress.lean](../../../proofs/Planning/Progress.lean) proves
[`x1_t3_3`](x1-03-proof.md#x1-t33-progress-with-interference-c2).
`Prefix` follows the execution log for a fixed subject, measure and threshold.
The caller supplies the initial reading and intervening changes.
`interval` takes the pre- and post-readings from each dispatch and credits
only an accepted commit that reduces the distance. Installing a plan adds
no live reading. `recordable` shows that each log with defined readings
admits a prefix using the net change between observations.
`promised_progress` uses C1 and the active resolution to prove that a
matching shift counts while the threshold is false. `bounded_reversals`
and `no_setbacks` give the conditional bounds.

## Production boundary

The [manager](../../../musce_agency/src/manager.rs) schedules Layer 0
and [X1](../../../musce_agency/src/plan/x1/pursuit.rs) separately on
one queue. Only the X1 path calls `SystemCtx::perform_x1`. The
[performer](../../../musce_action/src/perform.rs) checks the live gate
and guards again under the turn meter. It verifies the active tuple and
[promises](../../../musce_action/src/contract.rs) before narration.
The driver publishes actual results and checks achievement in the same
turn. A commit report survives a later error or replay cutoff.

[Retention](../../../musce_action/src/state/retained.rs) shares the
post-state baseline between full comparison and any replacement
predictions. [Replay](../../../musce_agency/src/plan/x1/replay.rs) uses
the remaining engine units and a separate allowance. See the
[manager tests](../../../musce_agency/src/manager/tests/x1.rs).
The Lean model does not check Rust operation costs, app callbacks,
scheduler behavior or the absence of intervening writes.

# X1 Section 3. Execution and progress proofs

> Status: Reviewed on paper. [X1-T3.1](../../../proofs/Planning/Observation.lean), [X1-T3.2](../../../proofs/Planning/Execution.lean) and [X1-T3.3](../../../proofs/Planning/Progress.lean) are reviewed in Lean and Rust.

Use [X1-D3.1 through X1-D3.5](x1-03-execution.md). All claims concern
the reference validator. A claim about production needs independent
correspondence evidence.

## X1-D3.6 Premises

1. The registry and requests are validated. Each installed plan comes
   from X1-T2.3 with X1-D2.8 exclusions. A reduced search must also meet
   X1-T2.4 or prove its own correspondence. The search implementer owns
   enumeration, exact arithmetic and charging.
2. The world supplies coherent, stable reads and lawful allocation.
   The app supplies terminating, deterministic readers on all declared
   inputs, current authority, knowledge and domain policies. This is O1.
   Successful reads are required for positive decisions.
3. The caller maintains the dispatch interval of X1-D3.1 and supplies
   faithful handler reports, including result identities and evidence of
   writes for refusals. The engine enforces the checks in X1-D3.2 through
   X1-D3.5. The chosen prediction and the actual store remain distinct.
4. The app determines goal meaning and what counts as a fresh request.
   Replans preserve that goal. The reference decisions below assume the
   same registry throughout a pursuit.

The handler's promised effects are checked conclusions. A hidden side
effect outside the observations or a dishonest report of the outcome
name is beyond what this validator can establish.

## X1-T3.1 Observation sufficiency (O2)

**Claim.** With equal full inputs the validator makes equal decisions.
Fix the registry, request, policies, gate context, exclusions, position,
labels, annotations, active roles, actual store, handler report and write
evidence. Fix the evaluation order, algorithm, budgets and counters. Supply
equal pre- and post-observations as appropriate, including frontiers.
The decisions cover dispatch, acceptance, binding, achievement and
continuation. They exclude the handler's own choice of resolution.

**Proof.** Equality of native reads, fixed values and opaque projections
determines every derived reading by X1-T1.1, including membership changes.
Resolution gives the same tuple or missing key. Identical live domains,
bindings, gate context and witness policies give the same guard, request
match, exclusion and state goal by X1-T1.2 and X1-D2.8. The stale test
sees the same predicted successors by X1-T2.1.

The report chooses the same active roles and clauses. Equal frontiers
and liveness give the same freshness verdict. Comparing the same pairs
of readings and fixed inputs gives the same promise checks. Publication
therefore adds the same actual bindings or none. Equal full nodes compare
equally to the chosen prediction. During replay, induction on the
remaining labels gives equal candidate children and decisions in order.
Equal charges stop both evaluations at the same point. For operations
that can fail, include the same read failures and diagnostics in the
inputs. No determinism of future world changes follows.

A smaller observation suffices exactly when every legal pair agreeing on
it, with other inputs fixed, gives the same decisions. Necessity follows
because a function cannot distinguish equal inputs. For sufficiency take
the common decision on each class of agreeing full inputs. A working
implementation must also compute it within its meter. Presence alone
cannot detect mass changing from 2 to 3 while both values still read
Light. Omitting a result role can change reference resolution. Omitting
the outcome ID can hide a broken promise. These examples establish no
global minimality claim.

## X1-T3.2 Execution correctness (C1)

**Claim.** For a pursuit under X1-D3.6, each dispatched action passed the
live checks. Each accepted commit satisfies its active contract and has
exactly its actual published roles. Every retained suffix has a predicted
witness at retention. Reported achievement has either a satisfying state
observation or a matching validated commit for this request. Each search
result retains its exact predicted cost. No equality with later costs
or guarantee of future achievement follows.

**Proof.** Induct on finite run prefixes. Initially the store is empty.
A successful state check is already a witness. No action goal can finish
here. Installing a plan supplies an applicable predicted trace and its
exact sum by X1-T2.3 and X1-T2.5, including on a cutoff after publication.
For reduced search, transfer the returned witness by X1-T2.4. The
reference traversal need not choose the same path at that cutoff.
A fresh query resets occurrence scope. No earlier store can justify an
input in that query.

At a turn the live check can end a state pursuit without another step.
Otherwise, only the successful dispatch branch runs a handler. Actual
bindings come from validated earlier occurrences by induction. Rechecking
applicability in X1-D2.8 order and then terminal constraints on the live
predecessor prevents a stale belief or a past verdict from authorizing
a step. A block, stale step, failed dispatch charge or refusal supplies
no commit. A contract error prevents publication and achievement.

For a commit the uninterrupted interval supplies the observed pair.
X1-T3.1 and the checks of X1-D3.3 establish the active contract and
extend the store once. A successful state check uses that post-state
before cleanup. A successful action check combines the match on this
predecessor with this commit. The intended effect need not hold.
A replay cutoff discards the tail and preserves the published tuple.

If the goal remains open, equality with the annotated child preserves
the existing suffix witness. In particular its starting bindings and
frontier still agree. The witness uses its own planning policies, which
may differ from the next turn's live checks. Otherwise X1-T2.6 supplies
a new witness from the observed node or the driver discards the tail.
A scheduled replan that leaves a route in place does not renew its
witness. Any replacement starts the installation case again. These cases
preserve the claims through intervening commits and repeated replans.

Layer 0's stronger [cost and route conclusion](06-composition-proof.md)
does not follow. A valid miss can complete `Perform(attack)` outside all
predicted damage branches. Even two predicted branches of one heal can
carry weights 2 and 5. Identical labels cannot determine which was priced.

## X1-T3.3 Progress with interference (C2)

**Claim.** Fix one measure, subject and target rank `t`. Ranks are
positions in the declared order starting at zero. Assume a live subject
with a defined reading at the initial check and through the segment under
study. For rank `v` use

```text
AtLeast(t): d(v) = max(0, t - v)
AtMost(t):  d(v) = max(0, v - t)
```

Start at the initial check. Record the pre- and post-read of each action
and every intervening change or its net effect up to the next check.
Stop at the first check satisfying the threshold or any earlier cutoff.
For each adjacent pair let `delta = d(next) - d(previous)`. Let `R` sum
all positive deltas, including adverse resolutions. Let `P` count only
accepted pursuit commits with negative delta. For every such prefix,

```text
P + d(current) ≤ d(initial) + R
```

**Proof.** At the start both counters vanish. A positive delta adds
equally to distance and reversals. A zero delta changes neither side.
A negative delta decreases distance by at least one while increasing
the progress count by at most one. Induction proves the inequality.
By X1-D1.3 zero distance is exactly threshold truth, including a jump
past an interior threshold. The dual formula proves the downward case.

If reversals total at most `B`, reaching `d(initial) + B` progress commits
forces zero distance at or before that last commit's immediate check.
Initial zero needs no step. With no setbacks, the endpoints need at most
`|V(g)| - 1` progress commits. The counters are proof quantities only.
The conclusion concerns this threshold alone. A conjunction or a goal
requiring knowledge may still be false.

**When a step counts.** A dispatchable step requires the live tests and
a witnessed successor of X1-D3.2. At a false upward threshold a validated
commit promising Up has two defined readings and a strictly greater final
rank by X1-D2.2. Distance therefore strictly decreases. Down is dual.
X1-T3.2 supplies contract support, even if the step differs from the
prediction. To infer eventual achievement one must additionally establish
that while short of the target, the pursuit continues to obtain such
progress commits and setbacks stay bounded. No guard, authority, work
budget or willingness to continue follows from the order alone.

A miss can repeat forever at Sound. A healer can restore Sound after each
strike to Hurt before the next attempt at Depleted. Each strike counts,
but each heal adds one reversal. Neither attempts nor time are bounded.
Destruction or loss of a reading ends the premise. Absence is never an
endpoint. A later cleanup cannot erase an earlier observed achievement.

The [Lean proof](../../../proofs/Planning/Progress.lean) proves the inequality
for every recorded prefix. Apply it through the first successful threshold
check or an earlier cutoff. `Threshold.zero` relates distance to the
existing inclusive tests. `Threshold.absent` rules out success on a missing
reading. The [execution model](x1-03-execution.md#lean-coverage) supplies
the accepted commits.

## Evidence and limits

From the repository root run

```sh
python3 docs/proofs/affordance-planning/checks/x1_continuation.py
python3 docs/proofs/affordance-planning/checks/x1_execution.py
```

The [continuation checks](checks/x1_continuation.py) passed 810 cases
varying target and weapon bindings, provenance and optional Health.
For all two-state, two-label graphs, two goal forms and three exclusion
policies, 23,040 fixed sequences of length 0 through 3 agreed with
independent state enumeration. The same graphs gave 1,536 comparisons
of guided search with the exhaustive minimum. Fixtures cover removed
curses, missing roles, branch failure, read errors and cutoffs including
partial witness assembly on a coarse meter.

The [execution checks](checks/x1_execution.py) passed 256 combinations
of goal form, outcome, table policy, tuple, product and fixed field.
Across 256 combinations of outcome, binding, mass, frontier, surviving
birth, sword status, curse and equipment, only the full set of eight
fields determined the next status among all 256 subsets in this fixture.
Fixtures cover authority, refusal, dead results, changed bindings, replay
cutoffs, repeated requests and cleanup. For the four Health regions, both
threshold directions and every target, 131,072 seven-reading cases agreed
with an independent count of crossed boundaries. Separate examples cover
repeated healing and misses.

The [Rust pursuit tests](../../../musce_agency/src/manager/tests/x1/progress.rs)
exercise both directions, jumps past interior thresholds, initial success,
outside help, lost readings and cleanup. With three boundaries remaining,
a miss, one external reversal and one backlash, five progress commits
reach the endpoint. A handler that reaches the goal while breaking a
selected promise fails validation.

These finite models do not establish arbitrary reader or handler behavior,
journal completeness, full allocation search, scheduling or Rust and Lean
correspondence. See the [obligations](obligations.md#extension-1).

# 4. Planning proof

> Status: rewritten over the approved Entity-only core; reviewed and approved,
> except T4.6, which is written, pending review. Production correspondence and
> execution guarantees remain open.

These results use [D4.1 through D4.6](04-bounded-planning.md); T4.6 also uses
D4.8 and D4.9. The query scope
includes its horizon, input and witness domains, exclusions, authority, and
resolution policy. Every route below is in that scope.

## T4.1 Prefix and edge correspondence

**Statement.** The full tree of represented prefixes of length at most `H`
represents every concrete-value nominal route in the query scope, and every
represented prefix has a concrete-value nominal witness. Representation preserves
goal truth, planned labels, and supplied costs.

**Assumptions.** Sections 1 through 3 apply, including C-D3.8 and C-T3.5, over
the exact unreduced representation. The root
and fixed query data satisfy D4.1. We consider declared modeled success, not
execution of a particular handler.

**Proof.** At the root, C-D3.6 preserves the observation, frontier, and pinned
values. C-T1.3 preserves goal interpretation. Suppose correspondence holds
for a prefix. C-D3.3 supplies exactly its permitted next labels. C-T3.1 and
C-T3.2 preserve resolution and guard meanings; C-D3.8's exclusion comparison
runs on fixed query data, so it agrees. Liveness and fixed authority select the
same applicable labels.
C-T3.5 supplies exactly their represented nominal successors and concrete-value
witnesses. C-D3.8 supplies the same step weights. Extending the prefix
therefore preserves the correspondence and its exact accumulated cost. Induction
covers every length through `H`.

Equal observations with different result stores or planned prefixes remain
distinct nodes. This is required because their eligible references or future
weights may differ. History is retained explicitly; the argument does not depend
on a particular order of enumeration.

## T4.2 Stopping at the first goal preserves an optimum

**Statement.** Restricting successful routes to those with no earlier goal state
preserves existence and minimum cost.

**Assumptions.** D4.3's weights are nonnegative and depend only on the fixed query
context, preceding planned prefix, and current action.

**Proof.** Any successful route has a first goal state because its length is
finite. Its prefix ending there is a successful route within the same horizon.
Removing the suffix removes only nonnegative terms from its cost. Earlier weights
are unchanged because none reads the removed suffix. Conversely, every such
prefix is already a route of the unrestricted set. Thus existence is equivalent.
Every route has a retained prefix of no greater cost, while the retained set is
a subset of the original set, so their minima agree whenever a route exists.
This includes an initially true goal and zero-cost suffixes.

## T4.3 Finite traversal and coverage

**Statement.** With no work cutoff or operational errors, D4.6 terminates and
visits every represented prefix through `H` that has no proper prefix satisfying
the goal. It visits no other prefix. Duplicate construction witnesses are harmless.

**Assumptions.** Query validation and preparation terminate. C-T3.5 applies; all
called readers, membership tests, evaluators, and weight callbacks return valid
results in finite time. Arithmetic is exact.

**Proof.** The root is visited. At a goal node the procedure stops. At a non-goal
node of depth `H`, it also stops. At every other node it enumerates all applicable
labels and all their successors, visiting each. Induction on prefix length
therefore proves the claimed coverage. Conversely, each visited child extends
an applicable label through an enumerated successor of a non-goal node below the
horizon, so it belongs to the claimed set.

Each label and successor enumeration is finite by C-T3.5. Each recursive call
increases depth by one. Induction on remaining depth shows that the complete
subtree is finite and finishes, including a node with no successors. Validation,
preparation, evaluation, and cost calls terminate by assumption. A cycle in the
world projection does not invalidate this argument: recursion is bounded by
depth, not by changes in the observation or increases in cost.

This coverage deliberately omits extensions after a goal. T4.2 establishes why
those omissions preserve the objective; it is not a claim to enumerate every
possible longer trace.

## T4.4 Soundness, completeness, and minimum supplied cost

**Statement.** On complete traversal, D4.6 returns Optimal if and only if a
successful nominal route exists in the query scope. Its returned route is valid
and has minimum supplied cost. It returns NoRoute if and only if no such route
exists.

**Assumptions.** T4.1 through T4.3 apply. Entire-query validation completes before
goal evaluation; a detected error aborts rather than producing a semantic result.

**Proof.** Induction on recursive calls gives two invariants: the trace consists
only of D4.2 edges, and `cost` is its exact D4.3 sum. A candidate is retained only
after evaluation of the original goal succeeds. Thus every retained candidate
is a successful represented route at its recorded cost.

After any finite number of candidate comparisons, `best` is None exactly when
no goal route has been considered, and otherwise has the least cost among all
considered goal routes. Initially this is immediate. The comparison retains the
old minimum or replaces it by a strictly cheaper candidate, preserving the
invariant, including ties and zero weights.

By T4.3, completion has considered every first-goal prefix. T4.2 preserves the
existence and minimum cost of all represented successful routes. T4.1 transfers
these properties to the concrete-value nominal model, using C-T3.5's exhaustive
successor correspondence for every label in the query scope. Therefore a returned
Optimal has the claimed minimum, while a returned NoRoute proves the specified
bounded absence. No statement about larger horizons or actual handler success
follows from either result.

## T4.5 Metering and diagnostic separation

**Statement.** A search with `B` work units performs at most `B` charged
operations. It either completes with T4.4's answer, reports an encountered error,
or reports exhaustion without asserting route absence or optimality. If the
uncut execution uses `W` units, every budget `B >= W` completes with that answer
under the same enumeration order and successful dependencies.

**Assumptions.** D4.5's shared meter is used before every specified operation,
including internal generator and validation work. Invoked callbacks terminate;
no unmetered engine loop can perform arbitrarily many search steps.

**Proof.** Each successful charge subtracts one from a nonnegative counter. A
failed charge performs no associated operation and aborts as Exhausted. Induction
therefore bounds successful charges by `B` and makes every unfinished metered run
a prefix of the corresponding uncut run. An encountered error aborts as Error;
the procedure never replaces it or a failed charge with NoRoute or Optimal.

If no abort occurs, metering changes no semantic operation, so the complete run
has T4.4's result. If `B >= W`, every charge of the uncut run succeeds, giving the
same operations and result. Finite traversal supplies finite `W` under T4.3's
assumptions. If validation is interrupted, even query validity may be unknown;
no truth-dependent answer is issued. A discovered incumbent does not change this
reasoning, because the public procedure discards it on an abort.

The bound counts charged operations only. It does not establish a fixed time
bound or interrupt a callback that fails to return. Overflow is an explicit
arithmetic error in a checked machine implementation; it is not an alternative
minimum or a complete negative result.

## T4.6 Canonical successor procedure

> Status: written, pending review.

**Statement.** Over a valid query that meets C-T3.6's two premises, D4.8 on
complete traversal returns NoRoute if and only if no successful nominal route
exists in the query scope. Its returned Optimal route is a successful route of
canonical steps, at its exact cost, and that cost is the minimum over all
successful routes of D4.2's model within `H`. D4.8 has T4.3's complete
traversal and T4.5's metering.

Over a valid query whose gates meet premise 2, D4.9 on complete traversal
returns NoRoute if and only if no successful nominal route exists in the query
scope, and its returned Optimal route is a successful route of D4.2's model at
its exact cost, of minimum cost among all of them within `H`. It never returns
Error on a valid query, and it has T4.5's metering.

**Assumptions.** T4.1 through T4.5 apply. For D4.8, premise 1 holds, as D4.9
decided before running it. Premise 2 holds as declared (D4.8).

**Proof.** Restrict D4.2's edges to those whose step is canonical. D4.8's
successors are exactly the restricted edges: a binding that passes C-D3.9's
certificate is injective on the Create parameters, so its step's `createSlots`
is `cq` with each parameter replaced by its binding. The step is canonical
exactly when `F' = F + |cq|` and the parameter at position `i` of `cq` is bound
to `F + i`, which is D4.8's choice. T4.1 through T4.5 therefore hold for D4.8
over the restricted graph, by the same proofs. Every restricted route is a
D4.2 route with the same cost. By C-T3.6, every successful D4.2 route has a
successful route of canonical steps with the same cost, which is a restricted
route. So the two graphs have successful routes together, with the same
minimum cost, and T4.4 over the restricted graph gives the statement.

For D4.9, D4.1's validation passes on a valid query, and D4.9 then decides
premise 1. When premise 1 holds, D4.9's result is D4.8's, and the statement
above gives it. When premise 1 fails, D4.9's result is D4.6's, and T4.4 over
T4.1's correspondence gives it. Both procedures complete by T4.3, so neither
branch returns Error. D4.9 is one procedure run under the uncut and the
metered interpretation, so T4.5's argument gives its metering.

## Evidence

Run `python3 docs/proofs/affordance-planning/checks/planning.py` from the repository
root. The [checker](checks/planning.py) compares depth-first search, stopping at
first goals, with independent enumeration by length that also extends goal paths.
It compares result status and minimum cost. The executed checks passed:

| Check | Domain | Result |
| --- | --- | --- |
| Exhaustive route comparison | Two states, two actions, all 256 successor maps, all four goal sets, both starts, horizons 0 through 3, both action weights independently in {0,1,3} | 73,728 comparisons |
| Boundary fixtures | Goal/horizon order, cheaper later routes, overflowing sums of valid u32 step weights, prefix-sensitive costs, existential outcomes, empty Post, validation/read/weight errors, and work cutoffs | 11 groups |
| Complete work threshold | One rejected and one accepted successor | Budgets 0 through 17 exhausted; 18 completed |

An `accepted=False` candidate stands for a C-D3.9 assignment rejected by its
constraints; it consumes enumeration work without producing a search edge.

An instrumented iterator verifies charging before advancement. Another fixture
observes an expensive goal, then starts pricing a later cheap branch: a cutoff
still reports Exhausted; 27 units complete that search. Four mutations of the
actual search function are caught against the same independent reference: testing
the horizon before the goal, keeping the first route, saturating cost addition,
and discarding repeated states despite different prefixes.

These are finite graph checks. Query validation is represented by a validity flag
and a horizon check; they do not execute the full typed validator, C-D3.9's native
successor construction, or the production Rust planner. Sections 1 through 3
supply those model dependencies. The [specification](04-bounded-planning.md)
records production correspondence gaps separately.

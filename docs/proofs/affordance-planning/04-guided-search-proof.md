# 4. Guided search proof

> Status: written, pending review (planning rework register, "Guided search at
> the entry point"). Not machine checked: T4.7 is outside the Lean target
> ([gate](README.md#lean-completion-gate), obligation P6), and T4.7(1) enters C1
> as `c1_route`'s route premises.

This result uses [D4.10.1](04-estimators.md) and [D4.11](04-guided-search.md)
with D4.1 through D4.9 and T4.1 through T4.6
([planning proof](04-planning-proof.md)). Every route below is in the query
scope.

## T4.7 Guided search

**Statement.** Fix a valid query that meets C-T3.6's two premises and an
estimator that meets D4.10.1. On complete traversal D4.11 terminates, and:

1. **Soundness.** If it returns `Route(trace, c)`, the trace is a successful
   route of canonical steps of D4.2's model within `H`, and `c` is its exact
   D4.3 cost.
2. **Completeness.** It returns NoRoute exactly when no successful nominal route
   exists in the query scope, which is exactly when D4.6 returns NoRoute (T4.4).

No claim relates `c` to the minimum cost. With `B` work units, D4.11 performs at
most `B` charged operations; it either completes with the answer above, reports
an encountered error, or reports exhaustion without asserting route absence.

D4.9 is one metered procedure: D4.1's validation, the premise-1 check, the
table, then D4.11. Over a valid query whose gates meet premise 2, a run that
completes the premise-1 check returns Error from it exactly when premise 1
fails. When premise 1 holds, D4.9 has D4.11's answer, with the delete
relaxation as its estimator (T4.8, [relaxation proof](04-relaxation-proof.md)), and T4.5's metering over the whole run.

**Assumptions.** T4.1 through T4.6 apply. Premise 1 holds, as D4.9 decided;
premise 2 holds as declared (D4.8). The estimator's functions terminate.

**Proof.** *Invariant.* Every filed entry's trace is a path of D4.8's restricted
graph from the root, and its cost is the exact sum of its steps' weights. The
root's empty trace has cost 0. A child extends its parent's trace by an
applicable label and one of its canonical successors, at the parent's cost plus
the label's weight. Refiling changes only the key. So a returned trace is a
path of canonical steps within `H` (no node of depth `H` is expanded), its last
node passed `evaluate_goal`, and `c` is its exact cost. By T4.6 every restricted
path is a D4.2 route of the same cost. That is (1).

*Termination.* Each filed node has depth at most `H`. A node is expanded at most
twice, the second time only over labels its first expansion did not take, so
each child, fixed by its parent, its label, and its successor, is filed once.
Each label set and successor set is finite (C-T3.5 through T4.6), so finitely
many nodes are filed. An entry is popped at most three times: once under its
inherited estimate, once after a refile with its own estimate, and once as a
remainder. The estimator's functions and every other call terminate by
assumption, so D4.11 terminates.

*Completeness.* If D4.11 returns a route, a successful route exists by (1).
Conversely, let a successful route exist. By C-T3.6 and T4.6, a successful
route `x0, a0, ..., a(n-1), xn` of canonical steps exists with `n <= H`;
suppose D4.11 returns NoRoute. We show by induction that each `xi` is filed.
`x0` is the root, and `dead(x0, H)` is false by E1, because the route starts at
`x0` with `n <= H` steps. Let `xi` be filed. NoRoute is returned only when the
frontier is empty, so `xi`'s entry is popped. If it was filed with an inherited
estimate, `dead(xi, H - i)` is false by E1, because the route's suffix from
`xi` has `n - i <= H - i` steps; the entry is either refiled, and popped again
with its own estimate, or kept. At its first pop that passes the dead and key
tests (a kept pop, or the pop after the refile), `evaluate_goal` is false, or
D4.11 would return a route. Then `i < n <= H`, so
`xi` is expanded. `ai` is applicable at `xi`, so it is not rejected by E2. If the
first expansion takes the helpful labels and `ai` is not among them, the node
is filed as a remainder and popped again, because the frontier empties, and
that expansion takes every applicable unrejected label it has not expanded,
`ai` among them.
So `ai` is expanded, and `x(i+1)` is one of its canonical successors, so it is
filed. Thus `xn` is filed and popped. `dead(xn, H - n)` is false by E1, since
`xn` with zero steps is a successful route, so `xn` reaches a pop that passes
the dead and key tests (a kept pop, or the pop after the refile). There
`evaluate_goal(xn)` is true, so D4.11 returns a route: a contradiction. That is (2).

*Metering.* T4.5's argument applies unchanged: each operation charges before
it runs, a failed charge aborts as Exhausted, an error aborts as Error, and
neither is replaced by NoRoute or Route. D4.11 returns at its first goal, so no
route is held when an abort occurs. With no abort, metering changes no
operation, so the completed run has the answer above.

For D4.9, D4.1's validation passes on a valid query and D4.9 then decides
premise 1, returning Error when it fails. When it holds, D4.9 builds the table
and its result is D4.11's, under the relaxation, which meets D4.10.1 by T4.8.
Every step charges before it runs, so T4.5's argument covers the whole run. ∎

## Evidence

Run `python3 docs/proofs/affordance-planning/checks/guided_search.py` from the
repository root.

The [guided search checker](checks/guided_search.py) runs D4.11's frontier,
lazy estimates, remainders, and label filter against the
[planning checker](checks/planning.py)'s independent enumeration by length. It
checks T4.7's two clauses: a route is returned exactly when the enumeration
finds one, and every returned route replays to a goal at its reported cost. A
label in this abstract model is an action. E2 reads "a rejected action has no
accepted successor", and an applicable action can have none (D4.2).

| Check | Domain | Result |
| --- | --- | --- |
| Contract estimators | The planning differential's 73,728 two-state queries (shortest routes of at most one step) and 65,536 three-state queries with at most one accepted successor (shortest routes of two steps); four estimators that meet D4.10.1 (exact distance; all zero; a key that grows toward the goal with a helpful set off the shortest routes; an exact filter); with and without helpful-first; every key checked to lie in `N union {inf}` | 1,114,112 runs |
| Broken contract | An estimator that cuts a node with a route, and one that rejects an action with an accepted successor | Each produces a wrong NoRoute |
| Broken procedure | A remainder that expands nothing; a goal tested only at remainder pops; a child's dead test one step short; a refiled entry dropped | Each produces a wrong answer |
| Metering | One query of two steps | Budgets 0 through 65 exhausted; 66 completed with the same route |

These are finite checks over abstract graphs. They do not run production code.

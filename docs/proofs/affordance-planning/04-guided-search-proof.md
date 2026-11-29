# 4. Guided search proof

> Status: written, pending review (rework register, "Guided search at the
> entry point"). Not machine checked: the Lean proof of T4.7 and T4.8 is open
> (obligation P6).

These results use [D4.10 and D4.11](04-guided-search.md) with D4.1 through D4.9
and T4.1 through T4.6 ([planning proof](04-planning-proof.md)). Every route
below is in the query scope.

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

Over a valid query whose gates meet premise 2, D4.9 returns Error exactly when
premise 1 fails. When premise 1 holds, D4.9 has D4.11's answer and metering,
with the delete relaxation as its estimator (T4.8).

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
with its own estimate, or kept. At its first pop with its own estimate,
`evaluate_goal` is false, or D4.11 would return a route. Then `i < n <= H`, so
`xi` is expanded. `ai` is applicable at `xi`, so it is not rejected by E2. If the
first expansion takes the helpful labels and `ai` is not among them, the node
is filed as a remainder and popped again, because the frontier empties, and
that expansion takes every applicable unrejected label it has not expanded,
`ai` among them.
So `ai` is expanded, and `x(i+1)` is one of its canonical successors, so it is
filed. Thus `xn` is filed and popped at least once with its own estimate.
`dead(xn, H - n)` is false by E1, since `xn` with zero steps is a successful
route, and `evaluate_goal(xn)` is true, so D4.11 returns a route: a
contradiction. That is (2).

*Metering.* T4.5's argument applies unchanged: each operation charges before
it runs, a failed charge aborts as Exhausted, an error aborts as Error, and
neither is replaced by NoRoute or Route. D4.11 returns at its first goal, so no
route is held when an abort occurs. With no abort, metering changes no
operation, so the completed run has the answer above.

For D4.9, D4.1's validation passes on a valid query and D4.9 then decides
premise 1, returning Error when it fails. When it holds, D4.9's result is
D4.11's, under the relaxation, which meets D4.10.1 by T4.8. ∎

## T4.8 The delete relaxation meets the contract

**Statement.** Under C-T3.6's premise 1, D4.10.2's estimator meets E1 and E2.

**Lemma A (needs are guard conjuncts).** Let `a` be a label candidate at `x`
and `alpha` an atom of `needs(g(a))`. `alpha` is a guard condition of `a`
with no unnamed term, so it reads no local, and each of its terms resolves at
`x` to the identity `g(a)` assigns it (C-T3.1, C-T3.2). A guard is a
conjunction under existential locals (C-D1.5); a conjunct that reads no local
has the same truth under every witness, so if the guard is true, the conjunct
is true at `x`, and the grounded atom holds at `x`. The same argument applies
to the goal and the goal atoms.

**E2.** Let `rejects(x, a)`. If `g(a)` is excluded, a guard of `a` contains
`Distinct(e, e)` for one named identity, which is false, so the guard is false.
Otherwise some atom of `needs(g(a))` does not hold at `x`, so by Lemma A some
guard of `a` is false at `x`. Either way `a` is not applicable (D4.2).

**Lemma B (achievers cover changes).** Let `a` be applicable at `x`, `x'` a
canonical successor of `a` at `x`, and `alpha` an atom that does not hold at
`x` and holds at `x'`. Then `alpha` is in `gives(g(a))`.

*Proof.* `alpha`'s truth reads one primitive slot: a component slot, a relation
target, or liveness; a forward-component atom reads its relation's target
(C-D2.2). The slot names an identity below `initF`, since every named identity
does. By the frame (C-D2.1) and the native construction (C-D2.4), a slot of an
identity below `initF` changes from `x` to `x'` only through one of these:

1. An effect of `a`'s schema that names the slot. The effect's term resolves to
   the slot's identity. If the term is named under `g(a)`, the table entry for
   that identity lists `alpha`; if it is unnamed, the entry lists `alpha` for
   every named identity. Each row lists every atom of its slot that the effect's
   final clause (C-D2.3) can make true.
2. A relation-presence choice made by `SetComponent` on a forward component,
   which the forward-component row covers for every target.
3. A destruction root's closure and repairs, from `Destroy` or
   `RemoveComponent(Id)`. Closure only removes identities, and a removed
   identity reads absent on every component; repairs only set or clear relation
   targets. Neither makes a stored component present, and the destruction row
   gives every other atom.

`Create` binds identities at or above `initF` (C-D3.4), and a new subject's
state names no identity below `initF`, so it changes no atom's slot. Locus
effects grant no containment write (C-D2.4) and change no primitive slot.
`SetComponent(s, Id)` creates nothing (C-D2.4). ∎

**Lemma C (levels bound route length).** Let `x0, a0, ..., a(n-1), xn` be a
route with `x0 = x` and `n <= r`. After round `i` of the cost computation at `x`,
every atom that holds at `xi` has `max <= i`.

*Proof.* Induction on `i`. At `i = 0` the atoms that hold at `x` have `max = 0`.
Let the claim hold for `i < n`, and let `alpha` hold at `x(i+1)`. If `alpha`
holds at `xi`, then `max(alpha) <= i` after round `i`, and values only fall.
Otherwise `alpha` is in `gives(g(ai))` by Lemma B. `ai` is applicable at `xi`, so
`g(ai)` is not excluded (its guards hold) and every atom of `needs(g(ai))`
holds at `xi` (Lemma A), so each has `max <= i` after round `i`. Round `i + 1`
visits `g(ai)` and lowers `max(alpha)` to at most `i + 1`. A round can stop the
computation early only when it changes nothing, and then every later round
would also change nothing, so the bound holds for every `i <= n <= r`. ∎

**E1.** Suppose a successful route of at most `r` steps starts at `x`. Its last
node satisfies the goal, so no goal atom is a never atom, and every goal atom
holds there (Lemma A). By Lemma C each goal atom has `max <= n <= r`, so
`h_max(x, r)` is finite and `dead(x, r)` is false. ∎

`key` and `helpful` enter neither argument, so T4.7 holds for any choice of
them, including D4.10.2's.

## Evidence

Run `python3 docs/proofs/affordance-planning/checks/guided_search.py` from the
repository root. The [checker](checks/guided_search.py) runs D4.11's frontier,
lazy estimates, helpful-first remainders, and label filter over the domain of
the [planning checker](checks/planning.py)'s exhaustive comparison, against its
independent enumeration by length. It checks T4.7's two clauses: a route is
returned exactly when the enumeration finds one, and every returned route
replays to a goal at its reported cost. A label in this abstract model is an
action, and E2 reads "a rejected action has no accepted successor".

| Check | Domain | Result |
| --- | --- | --- |
| Contract estimators | All 73,728 queries of the planning differential; four estimators that meet D4.10.1 (exact distance, all zero, an adversarial key and helpful set, and an exact filter); with and without helpful-first | 589,824 runs |
| Broken contract | An estimator that cuts a node with a route, and one that rejects an action with an accepted successor | Each produces a wrong NoRoute |
| Broken procedure | A remainder that expands nothing, and a goal test skipped at the first pop | Each produces a wrong answer |
| Metering | One query of two steps | Budgets 0 through 65 exhausted; 66 completed with the same route |

These are finite graph checks. They do not run D4.10.2's relaxation over typed
conditions and effects, C-D3.9's successor construction, or production code.
T4.8 is a paper proof; the Lean obligation is P6.

# 4. Walks proof

> Status: written, pending review (planning rework register, "Walk prefix and
> knowledge rungs"). Not machine checked: T4.9 and T4.10 are outside the Lean
> target ([gate](README.md#lean-completion-gate), obligation P6), as T4.7 is,
> and a request's route enters C1 as `c1_route`'s route premises for its room
> query.

These results use [D4.12 and D4.13](04-walks.md) with D4.1 through D4.11,
C-T3.6, and T4.7 ([guided search proof](04-guided-search-proof.md)).

## Lemma W (a canonical walk survives canonicalization)

**Statement.** Fix a valid query `Q` that meets C-T3.6's two premises and a
walk `w` of `Q` of length `m`. Every successful route of `Q^w` with prefix `w`
has a route with the same labels and cost, every step canonical, whose first
`m` steps are `w`.

**Proof.** C-T3.6 moves the route by one bijection `σ` that maps the trace's
Create values, in trace order, onto `initF, initF+1, ...` and fixes every other
identity outside both lists. `w`'s steps are canonical and `w` starts at
`initF`, so `w`'s Create values, in trace order, are already
`initF, initF+1, ...`, and `σ` maps each to itself. Every identity of a state of
`w` lies below that state's frontier (C-D3.4); one at or above `initF` is a
Create value of `w`, because a canonical step allocates no temporary. So `σ`
fixes every identity of `w`'s states, bindings, and labels, and `w`'s
frontiers are already the canonical ones. The moved route's first `m` steps are
`w`. ∎

## T4.9 Rooted run

**Statement.** Fix a valid query `Q` that meets C-T3.6's two premises, an
estimator that meets D4.10.1, a walk `w` of `Q` of length `m`, and a suffix
horizon `H`. On complete traversal the rooted run from `w` terminates, and:

1. **Soundness.** If it returns `Route(trace, c)`, the trace is `w` followed by
   at most `H` canonical steps, a successful route of `Q^w` (D4.3), and `c` is
   its exact D4.3 cost, the walk's weights included.
2. **Completeness.** It returns NoRoute exactly when no successful route of
   `Q^w` has prefix `w`.

Metering is T4.7's: with `B` work units the run performs at most `B` charged
operations, and exhaustion and errors assert nothing about routes. D4.9 from
`w` has the rooted run's answer when premise 1 holds, as D4.9 has D4.11's.

**Proof.** T4.7's proof with the root replaced by `xm` and its empty trace by
`w`.

*Invariant.* Every filed entry's trace extends `w` by a path of D4.8's
restricted graph, and its cost is the exact sum of its steps' weights: the root
is filed at `w`'s cost, and each child adds its label's weight, which reads the
whole prefix. No node of depth `m + H` is expanded, so a returned trace has at
most `H` steps after `w`. By T4.6 each restricted step is a D4.2 step of the
same cost. That is (1).

*Termination.* Each filed node has depth at most `m + H`, and T4.7's counting
applies unchanged.

*Completeness.* If the run returns a route, one exists by (1). Conversely, let
a successful route of `Q^w` have prefix `w`. By Lemma W a successful route
`x0, ..., xm, am, ..., xn` of canonical steps has prefix `w`, with
`n - m <= H`. T4.7's induction runs from `xm` instead of the root: `xm`'s
remaining horizon is `H`, and the route's suffix from `xm` takes `n - m <= H`
steps, so `dead(xm, H)` is false by E1. Every later step of T4.7's induction
reads only the node, its remaining horizon, and E1 and E2 at that node, which
D4.10.1 states for every node. So `xn` is filed and popped, and the run returns
a route. That is (2).

*Estimator.* T4.8 states E1 and E2 for D4.10.2's estimator at every node under
premise 1, so they hold at `xm` and below it. ∎

## T4.10 Request soundness

**Statement.** If D4.13's request returns `Route(trace, c)` from its first
plan, the trace is a successful route of `Q[K0]` at its exact cost. If it
returns one from room `r` of rung `(X, rooms)` with walk `w`, the trace is a successful route of canonical
steps of `Qr^w`, where `Qr = Q[X union K_r]`, and `c` is its exact D4.3 cost.
If it returns NoRoute, `Q[K0]` has no successful route within `H`, and for each
room `walks` yielded, no successful route of that room query extends its walk
within `H` more steps.

**Lemma M (applicability grows with the mask).** Let `Q[S]` and `Q[S']` be
two queries of one request with `S` a subset of `S'`. A label applicable at a
node in `Q[S]` is applicable there in `Q[S']`. *Proof.* Liveness, the gate at
the fixed `auth`, and the exclusions read no Known set or mask (D4.2). A guard
is `exists x1, ..., xn . (a1 and ... and am)` over its domain
`D = L intersect S` (C-D1.5), and no condition reads the domain, so a witness
assignment from `L intersect S` is one from `L intersect S'`. ∎

**Proof.** The first plan is D4.9 over `Q[K0]`, so T4.7 gives its clauses.
`walks` extends a walk only by a movement label applicable at its
end in `Q[X]` and one of its canonical successors, so `w` is a walk of `Q[X]`.
It is also a walk of `Qr`:

- Each label of `w` is a candidate of `Qr`: its Known values lie in `X`, which
  `Qr`'s Known sets contain, and its result references are the same.
- Each label is applicable in `Qr`, by Lemma M with `X` a subset of
  `X union K_r`.
- The successors are the same: C-D3.9's successor construction and C-D2.6
  through C-D2.10 read the node, the label, and the frontier, and no Known set
  or mask, so each canonical successor in `Q[X]` is one in `Qr`.
- The weights are the same: a weight reads the fixed snapshot, the prefix, and
  the label (C-D3.8), and both queries fix the same snapshot.

`Qr` is validated and premise 1 decided by D4.9, and premise 2 is the
registry's declaration. T4.9(1) then gives the first clause, and T4.9(2) for
each room tried gives the second. ∎

A route returned by the request is a route of one query, `Q[K0]` or `Qr^w`,
within its horizon at its exact cost, so `c1_route` and T6.1 apply to it with
that query.

## Evidence

Run `python3 docs/proofs/affordance-planning/checks/walks.py` from the
repository root.

The [walks checker](checks/walks.py) runs D4.11 from a walk's end in the
[guided search checker](checks/guided_search.py)'s abstract model and checks
T4.9's two clauses against an independent count of steps to the goal from the
walk's end.

| Check | Domain | Result |
| --- | --- | --- |
| Rooted runs | The deep domain's 4,096 tables and 8 goal sets, a weight that adds the prefix's length, suffix horizons 1 and 2, every walk of one or two accepted steps; four estimators that meet D4.10.1, with and without helpful-first | 253,952 cases, 2,031,616 runs passed |
| Broken procedure | The root filed at cost zero; the root's trace without the walk; the horizon counted from the walk's end; a weight that reads only the plan's prefix | 4 detected |

These are finite checks over abstract graphs. The model has no identities, so
Lemma W is not exercised, and no masks, so Lemma M is not either. They do
not run production code.

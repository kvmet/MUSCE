# 4. Guided search

> Status: reviewed. Production implements D4.11
> ([correspondence map](implementation-correspondence.md)).

D4.6 is the reference procedure: on complete traversal it returns a route of
minimum supplied cost (T4.4), and D4.8 keeps that minimum over canonical
successors (T4.6). Both visit every first-goal prefix through `H`, so their work
grows as the branching factor to the horizon on every query, whether or not a
route exists. The planning entry point (D4.9) runs D4.11 instead: a best-first
search over D4.8's successors, ordered by an estimate of the remaining work.
On complete traversal, D4.11 returns a successful route at its exact cost
whenever a successful route exists, and NoRoute exactly when D4.6 does (T4.7).
It does not return the minimum: a cheaper route can exist. That is the trade
the entry point makes for feasibility; D4.6 and D4.8 stay the baseline it is
measured against.

The search depends on two properties of its estimator and on nothing else the
estimator computes (D4.10.1, [estimators](04-estimators.md)). The delete
relaxation (D4.10.2) is one estimator that has them
(T4.8, [relaxation proof](04-relaxation-proof.md)). Another construction,
such as a relaxation grounded lazily per schema, replaces D4.10.2 and its proof
and leaves D4.11 and T4.7 unchanged.

## D4.11 Guided search procedure

D4.11 runs over D4.8's canonical successors, so it is used only on a query that
meets C-T3.6's two premises, as D4.9 arranges. An entry of its frontier is a
node, its trace and exact cost, a filing key `(k, f, c, n)` (estimate, preference
flag, cost, filing number), a flag `own` that records whether `k` is the node's
own estimate, and, for a remainder (a node filed again after its helpful
labels), the set of planned labels already expanded from it. The frontier pops
the least key in lexicographic order. The filing number increases with each
filing, so the order is total and the procedure is deterministic.

```text
guided(Q, est, meter):
    root = initial_node(Q, meter)
    if est.dead(root, H): return NoRoute
    file(root, (est.key(root), 1, 0, n), own)
    while the frontier is not empty:
        e = pop the least entry
        if not e.own:
            if est.dead(e.x, H - |e.x.p|): continue
            if est.key(e.x) > e.k:
                refile e at (est.key(e.x), e.f, e.c, n), own; continue
        if e is not a remainder:
            if evaluate_goal(Q, e.x, meter): return Route(e.trace, e.c)
        if |e.x.p| == H: continue
        if e is a remainder:
            labels = every applicable label at e.x that est does not reject,
                     except the planned labels e has already expanded
        else:
            labels = the applicable labels in est.helpful(e.x) that est does
                     not reject
            if labels is empty: labels = every applicable unrejected label
            else: file e as a remainder after its children,
                  at (est.key(e.x), 1, e.c, n), own,
                  recording labels as expanded
        for a in labels, in C-D3.9's enumeration order:
            w = validated_weight(Q, e.x.p, a, meter)
            for x' in canonical_successors(Q, e.x, a, meter):
                file(x', (k', f', exact_add(e.c, w, meter), n), not own)
    return NoRoute
```

An expansion computes its labels in one order: `rejects` on every label
candidate D4.2 would test, then D4.2's applicability test on each unrejected
candidate, then the helpful or expanded filter. The estimator may decide
`rejects` at once for every candidate that extends a prefix of slot values; the
candidates it rejects that way are not enumerated, and the rest keep C-D3.9's
enumeration order (D4.10.2 does this). The order fixes the charges; any order
gives the same label set.

A child is filed under its parent's estimate less one step, `k' = key(e.x) - 1`
(with `0 - 1 = 0` and `inf - 1 = inf`), and computes its own estimate only when
it is popped. Its flag `f'` is 0 when its label came from the helpful set and 1
otherwise, so children of helpful labels pop before their siblings at the same
estimate. A remainder files behind its own children, and its remaining
labels are expanded only if it is popped again.

Labels are compared as planned labels (affordance and PlanArgument tuple), not
as resolved Actions: two labels that resolve to the same action can
differ in provenance (C-D3.3) and weight (C-D3.8), and lead to different nodes.

The applicability test, weights, successors, goal evaluation, and cost
additions charge as D4.5 and D4.8 specify, and `rejects` as the estimator
specifies. Each filing, pop, and key comparison charges one unit. Results are
D4.4's: `Route(trace, cost)` or NoRoute on completion, Exhausted or Error on an
abort. D4.11 returns at its
first popped goal, so it holds no route when it aborts.

D4.11 merges no nodes: equal observations with different prefixes stay distinct
(C-D3.6), and D4.7's merge obligation stays open. Its reductions are the dead-end
cut and the label filter, which E1 and E2 license (T4.7).

D4.13 ([walks](04-walks.md)) runs this procedure over a different edge set: a
step at the node, a walk then one step, or a walk alone, each one level, with
the search depth measured in levels. A walk alone ends expansion.
T4.9 carries T4.7 to those edges.

## Source correspondence

The planner's entry runs D4.11
([guided.rs](../../../musce_agency/src/plan/guided.rs)) with D4.10.2's estimator
([estimate.rs](../../../musce_agency/src/plan/estimate.rs)). A
[differential test](../../../musce_agency/src/plan/tests/guided/differential.rs) requires it to find a route exactly when D4.8's traversal does, over
drawn registries and worlds, and each route it returns to replay at its cost.
The [correspondence map](implementation-correspondence.md) records the
production charge schedule. Rust meters each heap operation as one unit.
Comparisons internal to the heap consume no separate units. Budget cutoffs
can differ from a reference traversal.

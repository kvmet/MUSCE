# 4. Guided search

> Status: written, pending review (rework register, "Guided search at the
> entry point"). Production does not implement D4.10 or D4.11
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
estimator computes (D4.10.1). The delete relaxation (D4.10.2) is one estimator
that has them (T4.8). Another construction, such as a relaxation grounded
lazily per schema, replaces D4.10.2 and its proof and leaves D4.11 and T4.7
unchanged.

## D4.10 Estimators

### D4.10.1 Contract

At a node `x` with remaining horizon `r = H - |x.p|`, an estimator supplies:

- `dead(x, r)`, a truth value;
- `rejects(x, a)`, a truth value for each label candidate `a` that D4.2 would
  test at `x`, before its applicability test;
- `key(x)`, a value in `N union {inf}`;
- `helpful(x)`, a set of label candidates.

Each is a deterministic function of the query and `x`, terminates, and charges
D4.5's meter. The contract is two implications:

- **E1 (dead-end soundness).** If `dead(x, r)`, no successful route (D4.3)
  starts at `x` and takes at most `r` steps.
- **E2 (filter soundness).** If `rejects(x, a)`, then `a` is not applicable at
  `x` (D4.2).

`key` and `helpful` are unconstrained. They decide which route D4.11 returns and
how much work it charges, never whether it returns one (T4.7).

### D4.10.2 Delete relaxation

**Groundings.** For each planner-admitted schema, in registry order, ground its
inputs in slot order. Each slot ranges over the slot's eligible Known values
(C-D3.3) in their supplied order, followed by one unnamed value `*` when some
admitted schema declares a result. `*` stands for every value a result
reference can resolve to. A label candidate `a` has the grounding `g(a)` that
keeps each Known argument and maps each ResultRef argument to `*`.

**Named terms.** Under a grounding, a term is named when it is the actor, an
Entity constant, or an input bound to a Known value. A local, a result, and an
input bound to `*` are unnamed. Every named identity lies below `initF`
(C-T3.6 premise 1, which D4.9 decides).

**Atoms.** Ground each condition of the grounding's guards, and of the goal, by
replacing each named term with its identity:

| Condition | Grounded as |
| --- | --- |
| `ComponentPresent` of a component other than `Id`, `RelationTarget`, or `Exists(e, false)`, every term named | an atom: it holds at `x` when the grounded condition is true in `x.O` |
| `Distinct(e, f)`, both named, one identity | an atom that never holds |
| any other condition | free |

Free conditions are those with an unnamed term, `LocusOf`, `Exists(e, true)`,
`ComponentPresent(e, Id, ...)`, and `Distinct` of two distinct named
identities. `needs(g)` is the atoms of `g`'s guards. A grounding with a never
atom in `needs(g)` is excluded. The goal atoms are the goal's atoms.

**Achievers.** `gives(g)` is the atoms that the effects of `g`'s schema can make
true. In the table, `s` and `t` are an effect's resolved terms; an unnamed `s`
or `t` stands for every named identity, and `Rel(s, r, ...)` means every atom
over that source and relation of the listed target form.

| Effect | Atoms it gives |
| --- | --- |
| `SetComponent(s, c)`, `c` ordinary | `ComponentPresent(s, c, true)` |
| `RemoveComponent(s, c)`, `c` ordinary | `ComponentPresent(s, c, false)` |
| `SetRelation(s, r, t)` | `Rel(s, r, Is(t))`, `Rel(s, r, IsNot(...))`, the forward component of `r` on `s` present |
| `SetComponent(s, c)`, `c` the forward component of `r` | `Rel(s, r, Is(...))`, `Rel(s, r, IsNot(...))`, `c` on `s` present |
| `ClearRelation(s, r)`, or `RemoveComponent(s, c)` with `c` the forward component of `r` | `Rel(s, r, IsUnset)`, `Rel(s, r, IsNot(...))`, the forward component absent |
| `Destroy(s)`, `RemoveComponent(s, Id)` | every atom except `ComponentPresent(..., c, true)` with `c` ordinary |
| `SetComponent(s, Id)`, `SetLocus`, `ClearLocus`, `Create` | none |
| A relation or forward-component row above with `r` = Controls | also, for every named `u`: `Rel(u, Focus, IsUnset)`, `Rel(u, Focus, IsNot(...))`, the forward component of Focus on `u` absent |

The destruction row covers the native construction (C-D2.4): a destruction root
closes under cascades and repairs, which can remove any identity and its
components and can set or clear any relation target. The Controls row covers
Focus cleanup (C-D2.9): after the repairs, the construction clears every Focus
edge that the final Controls graph no longer supports, on any source. Cleanup
never sets a Focus target.

**Costs.** At `x`, give each atom `max = add = 0` when it holds and `inf` when it
does not. Then run at most `r` rounds, stopping early after a round that
changes nothing. A round visits the groundings in table order. For a grounding
`g` whose needs all have finite `max`, let `m = 1 + max over needs(g)` and
`s = 1 + sum over needs(g)` of `add` (an empty max or sum is 0); for each atom
`alpha` in `gives(g)`, lower `max(alpha)` to `m` and `add(alpha)` to `s` where
they are smaller, and record `g` as `alpha`'s achiever when `add(alpha)`
falls. `h_max(x, r)` is the max of `max` over the goal atoms and `h_add(x, r)` is
their sum of `add`; each is `inf` if a goal atom stays `inf`, and 0 when there
are no goal atoms.

**Estimator.**

- `dead(x, r)` holds when a goal atom never holds or `h_max(x, r) = inf`.
- `rejects(x, a)` holds when `g(a)` is excluded or some atom of `needs(g(a))`
  does not hold at `x`.
- `key(x) = h_add(x, r)`.
- `helpful(x)`: start from the goal atoms with `add > 0`; for each such atom,
  take its achiever and continue from that grounding's needs with `add > 0`,
  each atom once. The helpful groundings are the reached achievers whose needs
  all hold at `x`. A label candidate is helpful when its grounding is.

**Charges.** Building the table charges one unit per grounding, per condition
grounded, and per effect scanned. At each node, every atom read charges as a
goal or guard read does (D4.5), and each round charges one unit per grounding
visited and one per atom lowered. Each `rejects` test charges one unit.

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
candidate, then the helpful or expanded filter. The order fixes the charges;
any order gives the same label set.

A child is filed under its parent's estimate less one step, `k' = key(e.x) - 1`
(with `0 - 1 = 0` and `inf - 1 = inf`), and computes its own estimate only when
it is popped. Its flag `f'` is 0 when its label came from the helpful set and 1
otherwise, so children of helpful labels pop before their siblings at the same
estimate. A remainder files behind its own children, and its remaining
labels are expanded only if it is popped again.

Labels are compared as planned labels (affordance and PlanArgument tuple), not
as resolved GroundActions: two labels that resolve to the same action can
differ in provenance (C-D3.3) and weight (C-D3.8), and lead to different nodes.

The applicability test, weights, successors, goal evaluation, and cost
additions charge as D4.5 and D4.8 specify. Each filing, pop, and key
comparison charges one unit. Results are D4.4's: `Route(trace, cost)` or
NoRoute on completion, Exhausted or Error on an abort. D4.11 returns at its
first popped goal, so it holds no route when it aborts.

D4.11 merges no nodes: equal observations with different prefixes stay distinct
(C-D3.6), and D4.7's merge obligation stays open. Its reductions are the dead-end
cut and the label filter, which E1 and E2 license (T4.7).

## Source correspondence

No production code implements D4.10 or D4.11. The planner runs D4.8's
traversal behind the entry ([plan.rs](../../../musce_agency/src/plan.rs)), so
production returns D4.8's minimum where D4.9 now specifies D4.11's route. The
[correspondence map](implementation-correspondence.md) records the divergence.

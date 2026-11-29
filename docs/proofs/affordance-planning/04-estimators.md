# 4. Estimators

> Status: written, pending review (rework register, "Guided search at the
> entry point"). Production implements D4.10.2
> ([correspondence map](implementation-correspondence.md)).

[Guided search](04-guided-search.md) (D4.11) depends on two properties of its
estimator and on nothing else the estimator computes (D4.10.1). The delete
relaxation (D4.10.2) is one estimator that has them
(T4.8, [relaxation proof](04-relaxation-proof.md)).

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
grounded, per effect scanned, and per atom an effect gives. At each node, every atom read charges as a
goal or guard read does (D4.5), and each round charges one unit per grounding
visited and one per atom lowered. Each `rejects` test charges one unit.

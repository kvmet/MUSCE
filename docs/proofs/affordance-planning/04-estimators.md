# 4. Estimators

> Status: written, pending review (planning rework register, "Guided search at
> the entry point" and "Relevant groundings"). Production implements D4.10.2
> ([correspondence map](implementation-correspondence.md)).

[Guided search](04-guided-search.md) (D4.11) depends on two properties of its
estimator and on nothing else the estimator computes (D4.10.1). The delete
relaxation (D4.10.2) is one estimator that has them
(T4.8, [relaxation proof](04-relaxation-proof.md) and
[relevance proof](04-relevance-proof.md)).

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
reference can resolve to. Table order is registry order, then slot order. The
table holds only the relevant groundings (below). A label candidate `a` has the grounding `g(a)` that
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
| `RelationTarget` whose source is the actor's identity and whose relation is containment, or `ComponentPresent` of containment's forward component on the actor | free |
| any other condition | free |

Free conditions are those with an unnamed term, `LocusOf`, `Exists(e, true)`,
`ComponentPresent(e, Id, ...)`, `Distinct` of two distinct named identities,
and the reads of the actor's containment slot. The relaxation ignores where the
actor stands, as it ignores `LocusOf`: a step whose effects are
`SetRelation(Actor, containment, t)`, `SetLocus(Actor, t)`, or both then
changes no atom (checked in the [relaxation proof](04-relaxation-proof.md)'s
evidence). `needs(g)` is the atoms of `g`'s guards. A grounding with a never
atom in `needs(g)` is excluded.

**Goal alternatives.** The goal grounds once per assignment of its locals over
the witness domain (C-D1.5). Under `Live`, it has one alternative, with each
local unnamed. Under `LiveKnown(W)`, each local ranges over `W`'s distinct
values in first occurrence, and each assignment, with the last local varying
fastest, is one alternative with each local named by its value. A goal with
locals has no alternative when `W` is empty. An alternative's atoms are the
goal's atoms under its assignment, and the goal atoms are the atoms of every
alternative. Grounding charges one unit per condition of each alternative. A
witness of the goal at `x` is live and, under `LiveKnown(W)`, lies in `W`, so
some alternative's atoms all hold at `x` (Lemma A).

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

**Relevant groundings.** The relevant set is the least set of groundings that
holds every grounding whose `gives` contains a goal atom or an atom of
`needs(h)` for a relevant `h`. The relevant atoms are the goal atoms and the
needs of the relevant groundings. The table holds the relevant groundings, in
table order, and the relevant atoms; `gives(g)` in the table is its relevant
atoms.

The table finds them backward from the goal. Take an atom `alpha` and an effect
`e` of an admitted schema whose row gives `alpha`'s form. A term of `e` at
`alpha`'s subject, or at its target for an `Is` read of a `SetRelation`, pins a
slot when it is that slot's input: the slot then ranges over `alpha`'s identity
at that position, when it is one of the slot's values, and `*`, when the slot
has `*`. A named term that is not an input must be `alpha`'s identity at that
position, or `e` gives `alpha` under no grounding. An unnamed term pins nothing,
and neither do the destruction row and the Controls row's Focus atoms. Every
other slot ranges over all its values. The tuples so formed are exactly the
groundings of the schema under which `e` gives `alpha`. Keeping `*` in each
pinned slot keeps every atom a result term may give.

```text
relevant(Q, meter):
    R = pending = the goal atoms; G = {}
    while pending is not empty:
        alpha = take one atom from pending
        for each admitted schema, in registry order, and each effect e of it:
            charge one unit
            for each tuple t that e pins for alpha, in slot order:
                charge one unit
                if (schema, t) is in G: continue
                add (schema, t) to G and ground its needs
                add each need not in R to R and to pending
    order G in table order, then compute gives over R for each member
```

The order in which `pending` yields its atoms changes no set and no charge.

**Costs.** At `x`, give each relevant atom `max = add = 0` when it holds and
`inf` when it does not. Then run at most `r` rounds, stopping early after a
round that changes nothing. A round visits the relevant groundings in table
order. For a grounding `g` whose needs all have finite `max`, let
`m = 1 + max over needs(g)` and
`s = 1 + sum over needs(g)` of `add` (an empty max or sum is 0); for each atom
`alpha` in `gives(g)`, lower `max(alpha)` to `m` and `add(alpha)` to `s` where
they are smaller. Record `g` as `alpha`'s only achiever when `add(alpha)`
falls, and add `g` to `alpha`'s achievers when `s` equals a finite
`add(alpha)`; recording a tie charges one unit. For an alternative `A`, `h_max(A)` is the max of `max` over `A`'s atoms
and `h_add(A)` is their sum of `add`; each is `inf` if an atom of `A` stays
`inf`, and 0 when `A` has no atoms. The best alternatives are those with the
least `h_add` among those with finite `h_max`; scanning the alternatives
charges one unit each.

**Estimator.**

- `dead(x, r)` holds when no alternative has finite `h_max`. A never atom
  stays `inf`, so an alternative with one is never best.
- `rejects(x, a)` holds when `g(a)` is excluded or some atom of `needs(g(a))`
  does not hold at `x`. `g(a)` need not be relevant; it is decided slot by
  slot, below.
- `key(x)` is the best alternatives' `h_add`, and `inf` when `x` is dead.
- `helpful(x)`: start from every best alternative's atoms with `add > 0`, so
  that a later cost, such as a walk's, orders equal witnesses; for each such atom,
  take each of its achievers and continue from that grounding's needs with
  `add > 0`, each atom once. Every tied achiever is taken because the
  relaxation reads no locus, so a step that never applies can tie one that
  does. The helpful groundings are the reached achievers whose needs
  all hold at `x`. A label candidate is helpful when its grounding is.

**Rejection by prefix.** At an expansion of `x`, `rejects` is decided as
D4.11 enumerates each admitted schema's candidates slot by slot, in C-D3.9's
enumeration order. When a prefix fixes a slot, each guard condition whose input
terms the prefix now all fixes, and which grounds to an atom under the prefix,
is tested at `x`; a condition that reads no input is tested at the empty
prefix. A slot that holds a result reference grounds to `*`, so a condition
that reads it is free. If a tested atom does not hold at `x`, or is a never
atom, every candidate that extends the prefix is rejected and none is
enumerated. A complete candidate that no test cut is not rejected. The
candidates rejected are exactly those for which `rejects(x, a)` holds, and the
rest keep their order (T4.8, Lemma F,
[relevance proof](04-relevance-proof.md)).

**Binding by guard.** Every enumeration of label candidates, D4.8's and
D4.11's, may bind a slot from its guards before it enumerates the slot's Known
values. A guard condition `RelationTarget(s, R, Is(t))` or `LocusOf(s, Is(t))`
binds the slot when the slot is `s` or `t` and the other side is the actor, a constant, a slot the
prefix fixes with a Known value or a bound result reference, or a local of the
same guard fixed at `x`. A local is fixed by a condition `LocusOf(u, Is(l))` or
`RelationTarget(u, R', Is(l))` whose `u` is known in the same sense, to `u`'s
locus or `R'` target at `x`, or to no value when that read is unset. The bound
values are the sources of `R` at the other side's value read at `x` when the
slot is `s`, and the `R` target of that value when the slot is `t`. For
`LocusOf`, they are the live entities whose locus is that value, read through
its contents down to the next locus, when the slot is `s`, and that value's
locus when the slot is `t`. When
several conditions bind the slot, it takes their intersection. The slot then
takes the Known values among the bound ones, in the Known order, then every
result reference. A slot no condition binds takes every Known value and result
reference. The candidates dropped are inapplicable at `x`, and the rest keep
C-D3.9's order (Lemma G, [relevance proof](04-relevance-proof.md)).

A travel step's candidates (D4.13, [walks](04-walks.md)) bind the same way at
`x` with the actor's place free: a read of a slot a walk moves, the actor's
containment or the locus of the actor or of anything it encloses, neither
binds the slot nor fixes a local, and a slot bound as a source also takes the
entities whose read slot a walk moves. The candidates dropped are inapplicable
at the end of every walk from `x` (Lemma S, [walks proof](04-walks-proof.md)).

**Charges.** Building the table charges as `relevant` shows, then, for each
relevant grounding, one unit per condition grounded, per effect scanned, and per
atom an effect gives. At each node, every relevant atom read charges as a goal
or guard read does (D4.5), and each round charges one unit per grounding
visited and one per atom lowered. Rejection by prefix charges one unit per
schema walked, per prefix extended, and per condition tested, and each atom it
reads charges as a guard read, at most once per node. Binding by guard charges
one unit per condition read, per container whose contents a `LocusOf` binding
reads, and per value bound; with the actor's place free, also one unit per
container whose contents a walk moves.

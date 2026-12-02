# 4. Relevance proof

> Status: written, pending review (planning rework register, "Relevant
> groundings"). Not machine checked: T4.8 is outside the Lean target
> ([gate](README.md#lean-completion-gate), obligation P6).

These lemmas complete T4.8 ([relaxation proof](04-relaxation-proof.md)) for
D4.10.2's relevant groundings and rejection by prefix
([estimators](04-estimators.md)). The full computation is D4.10.2's costs over
every grounding, every atom of their needs, and the goal atoms; Lemmas A
through C and E1 hold for it.

**Lemma D (relevance keeps every relevant cost).** Call a set `S` of groundings
closed when it holds every grounding whose `gives` meets `R_S`, the goal atoms
and the needs of `S`'s members; the relevant set is the least closed set. Fix
`x` and `r`, and run the full computation and the computation over `S` and
`R_S`, each in table order. After each round, every atom of `R_S` has the same
`max`, `add`, and achievers in both, and the two give the same `dead`, `key`, and
`helpful`.

*Proof.* Both start from equal values on `R_S`: 0 or `inf` by truth at `x`.
Compare one round of each, visit by visit, from equal values on `R_S`. A
grounding outside `S` gives no atom of `R_S`, since `S` holds every grounding
whose `gives` meets `R_S`, so its visit changes nothing on `R_S`. A member `g`
of `S` reads only `needs(g)`, which lie in `R_S` and are equal in both, so it
computes the same `m` and `s`, lowers the same atoms of `gives(g)` within
`R_S`, and records the same ties. The members visit in the same relative
order. So the round ends with equal values on `R_S`, and it lowers an atom of
`R_S` in one computation exactly when it does in the other.

The full computation stops after a round that changes nothing, which changes
nothing on `R_S`, so the computation over `S` stops no later. If the
computation over `S` stops after round `j`, round `j` changed nothing on `R_S`:
each member of `S` read the values the round began with and lowered nothing.
The next round of the full computation starts from the same values on `R_S`, so
it again lowers nothing there, and by induction neither does any later round.
Such a round computes the `s` that round `j` computed, so each tie it finds
was recorded in round `j`, and it records no new one.
Both run at most `r` rounds, so the final values on `R_S` agree.

`dead` and `key` read only the goal atoms of every alternative, which lie in
`R_S`. `helpful` starts from the best alternatives' atoms and steps from an atom to
its achievers, which give that atom and so lie in `S`, then to their needs,
which lie in `R_S`. Each
value it reads is equal in both, so the reached achievers are the same, and so
are the helpful groundings. ∎

By Lemma D with the relevant set, D4.10.2's `dead` is the full computation's,
so the relaxation proof's E1 holds for it.

**Corollary (the table changes no route).** On complete traversal, D4.11 with
D4.10.2's estimator files, pops, and returns exactly what it does with the full
computation's estimator. The four answers agree at every node (Lemma D), and
each expansion's labels and their order depend only on those answers and on
D4.2, with rejection by prefix keeping C-D3.9's order (Lemma F). Only the charges differ.

**Lemma E (the procedure finds the relevant set).** D4.10.2's `relevant`
terminates and returns the relevant set and its atoms.

*Proof.* *Pins.* Fix an atom `alpha` and an effect `e` of an admitted schema.
The achiever table gives `alpha` from `e` under a grounding exactly when `e`'s
row gives `alpha`'s form and, except for the destruction row and the Controls
row's Focus atoms, `e`'s subject term covers `alpha`'s subject and, for an `Is`
read of a `SetRelation`, `e`'s target term covers `alpha`'s target. A term
covers an identity `w` when it is named `w` or unnamed. Under a grounding, a
slot's input is named `w` when the slot holds `w` and unnamed when it holds `*`;
the actor and an Entity constant are named and the same under every grounding;
a result is unnamed under every grounding. So `e` gives `alpha` exactly under
the tuples whose pinned slots hold `alpha`'s identity at that position or `*`,
when a fixed named term at a pinned position is that identity. A slot pinned at
both positions must hold a value both allow. These are the tuples `e` pins for
`alpha`. Dropping `*` from a pinned slot would drop each grounding whose result
term gives `alpha`.

*Closure.* An atom enters `pending` once, when it enters `R`, and is taken
once. When it is taken, every grounding that gives it is proposed and kept. So
the returned `G` holds every grounding whose `gives` meets `R`, and `R` is the
goal atoms and the needs of `G`'s members: `G` is closed.

*Least.* A grounding is added when it gives an atom already in `R`: a goal
atom, or a need of a grounding added earlier. By induction on the order of
addition, that earlier grounding lies in every closed set, so the atom lies in
that set's atoms, and the new grounding in the set. So `G` is the least closed
set.

*Termination.* The groundings and their atoms are finite, each atom is taken
once, and each tuple is proposed once per atom and effect. ∎

**Lemma F (rejection by prefix is `rejects`).** At a node `x`, rejection by
prefix rejects a candidate `a` exactly when `rejects(x, a)` holds, and yields the
others in C-D3.9's enumeration order.

*Proof.* A condition `c` tested at a prefix of `a` reads, of `a`'s slots, only
slots the prefix fixes, so it grounds under the prefix as under `g(a)`: a Known
value is named, and a result reference is `*`, in both. Its atom is therefore an
atom of `needs(g(a))`, or the never atom that excludes `g(a)`. If `a` is skipped,
such an atom does not hold at `x`, or is the never atom, so `rejects(x, a)`.
Conversely, let `rejects(x, a)`: some condition `c` of `a`'s guards grounds under
`g(a)` to an atom that does not hold at `x`, or to the never atom. That atom has
no unnamed term, so each slot `c` reads holds a Known value, and `c` is tested
at the prefix of `a` that fixes the last of them, or at the empty prefix. That
prefix, or a shorter one, is cut, so `a` is skipped. The enumeration visits
prefixes in slot order and cuts only every extension of a prefix, so the
candidates it yields keep C-D3.9's order. ∎

**Lemma G (binding by guard drops only inapplicable candidates).** At a node
`x`, binding by guard yields every candidate applicable at `x` (D4.2), and
yields the candidates it keeps in C-D3.9's enumeration order. With rejection by
prefix, the enumeration yields every applicable candidate less `rejects`, in
order, so the labels and their order are unchanged.

*Proof.* Let a condition `c = RelationTarget(s, R, Is(t))` or
`c = LocusOf(s, Is(t))` of guard `γ` bind slot `k` at a prefix of `a`, and let `a` be applicable at `x`. Every guard holds
at `x`, so `γ` has a witness assignment that makes every condition of `γ` true
(C-D1.5). A local fixed by `LocusOf(u, Is(l))` or `RelationTarget(u, R', Is(l))`
takes the one value that read gives at `x`, since locus and relation targets
are functional, and when the read is unset no assignment makes that condition
true, so `γ` holds for no candidate and the slot binds to the empty set. So
the other side of `c` has the value binding read, and `c` true at `x` puts
`a`'s slot `k` among the sources of `R` at that value, or makes it that value's
`R` target. For `LocusOf`, an entity's locus is its nearest container that is a
locus, so the entities whose locus is `v` are `v`'s contents and theirs, down to
and including the next locus, and none when `v` is not a locus; `c` true at `x`
puts slot `k` among them, or makes it `v`'s locus. The value is live, because D4.2 requires live inputs and the reads
at `x` give no relation for a dead entity. Each condition binds a superset of
the slot's applicable values, so their intersection does too. A result
reference is always kept. So `a` is yielded. The kept Known values are
enumerated in the Known order and the result references after them, which is
C-D3.9's order with some candidates removed. Rejection by prefix cuts a prefix
by its own conditions alone (Lemma F), so the two compose. ∎

## Evidence

Run `python3 docs/proofs/affordance-planning/checks/relevance.py` from the
repository root.

The [relevance checker](checks/relevance.py) draws registries of one to three
schemas with zero to two input slots. Each slot ranges over one to three named
identities, and `*` when a schema declares a result. Effects and guards read
named identities, slot inputs, Create and other results, and locals. The checker
reuses the relaxation checker's achiever table, grounding, and successor
construction, and compares the backward procedure and rejection by prefix
with the full computation and the full enumeration.

| Check | Domain | Result |
| --- | --- | --- |
| Lemma E | 20,000 sampled registries and goals; half the goals are atoms a walk of one or two steps gains | The procedure's set and atoms equal the least closed set's; 30,428 of 139,765 groundings relevant |
| Lemma D | The same registries, three sampled nodes each, `r` from 1 to 3; tied achievers in 18,966 estimates | `max`, `add`, and achievers on every relevant atom, and `dead`, `key`, and `helpful`, equal the full computation's |
| E1 over the table | 1,500 sampled queries; the root with `r = 2` and up to four of its successors with `r = 1`; routes of at most two steps | No dead node has a route |
| E1 over known witnesses | 1,500 sampled queries as above, each goal with one named identity it reads made a local, under a drawn subset of the named identities as `W`; the table cut for every alternative | No dead node has a route; 1,132 nodes routed, 1,216 dead only under `W` |
| Lemma F | 20,000 sampled registries and nodes, with a result reference in each slot when `*` exists | Rejection by prefix yields every candidate less `rejects`, in order |
| Broken variants | A pinned slot without `*`; an `IsNot` read that pins the target; destruction pinning its subject; the Focus atoms pinning their source; needs added to the atoms but never taken; relevant groundings out of table order; a round that stops when no goal atom changed; a condition tested before its last slot, with each unfixed slot read as its first value; a result-reference slot tested as a named identity; alternatives over the first value of `W` only; a node dead when any alternative is | Each is detected (11): the five pin variants by Lemmas E and D, the next two by Lemma D, the next two by Lemma F, the last two by E1 over known witnesses. The first three also give a dead node that has a route |

These checks sample a domain of three named identities and one unnamed one, and
do not run production code. Lemma G is checked in Rust: at every node of the
drawn walks in [differential.rs](../../../musce_agency/src/plan/tests/guided/differential.rs),
`Query::labels` equals an enumeration without binding. Over 20,000 drawn worlds
with loci and guards of `LocusOf` and `RelationTarget` conditions in
[guards.rs](../../../musce_action/src/state/tests/guards.rs), every value that
makes the guard hold is bound, and a guard of one binding condition binds
exactly those values. Tests in
[plan/tests.rs](../../../musce_agency/src/plan/tests.rs) and
[plan/tests/walk.rs](../../../musce_agency/src/plan/tests/walk.rs) cover a
bound result reference, an unfixed local, two guards that bind one slot, the
Known order of two bound exits, and a locus fixed through a container.

Goal alternatives are checked in Rust as well. Over 4,000 drawn scenes in
[differential.rs](../../../musce_agency/src/plan/tests/guided/differential.rs),
a goal that holds at the end of a drawn walk has one named entity it reads made
a local, sometimes with a `Distinct` excluding one entity, and is planned under
a drawn `LiveKnown` set. The guided search finds a route exactly when the
reference search does, and at the root the `LiveKnown` estimate is dead
whenever the `Live` one is and its key is never lower. Of 609 scenes, 75 roots
are dead only under the known set and 277 have a higher key. A test in
[plan/tests/guided.rs](../../../musce_agency/src/plan/tests/guided.rs) checks
that `key` and `helpful` follow the witness in best reach.

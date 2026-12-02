# 4. Relaxation proof

> Status: written, pending review (planning rework register, "Guided search at
> the entry point" and "Relevant groundings"). Not machine checked: T4.8 is
> outside the Lean target ([gate](README.md#lean-completion-gate), obligation
> P6).

This result uses [D4.10.2](04-estimators.md) with D4.1 through D4.9 and the
native construction (C-D2.*). T4.7 ([guided search proof](04-guided-search-proof.md))
takes it as the entry point's estimator.

## T4.8 The delete relaxation meets the contract

**Statement.** Under C-T3.6's premise 1, D4.10.2's estimator meets E1 and E2.

Lemmas A through C and E1 below are stated for the full computation:
D4.10.2's costs over every grounding, every atom of their needs, and the goal
atoms. The [relevance proof](04-relevance-proof.md) carries them to D4.10.2's
table: Lemma D shows that the table's answers are the full computation's,
Lemma E that the table's procedure finds the relevant set, and Lemma F that
rejection by prefix rejects exactly the candidates `rejects` names.

**Lemma A (needs are guard conjuncts).** Let `a` be a label candidate at `x`
and `alpha` an atom of `needs(g(a))`. `alpha` is a guard condition of `a`
with no unnamed term, so it reads no local, and each of its terms resolves at
`x` to the identity `g(a)` assigns it (C-T3.1, C-T3.2). A guard is a
conjunction under existential locals (C-D1.5); a conjunct that reads no local
has the same truth under every witness, so if the guard is true, the conjunct
is true at `x`, and the grounded atom holds at `x`. For the goal, take a
witness that makes it true at `x`. An atom of the alternative that assigns that
witness (D4.10.2), or of the one alternative under `Live`, is a goal conjunct
whose locals that alternative names by the witness's values, so it is true at
`x` under that witness and holds at `x`.

**E2.** Let `rejects(x, a)`. If `g(a)` is excluded, a guard of `a` contains
`Distinct(e, e)` for one named identity, which is false, so the guard is false.
Otherwise some atom of `needs(g(a))` does not hold at `x`, so by Lemma A some
guard of `a` is false at `x`. Either way `a` is not applicable (D4.2).

**Lemma B (achievers cover changes).** Let `a` be applicable at `x`, `x'` a
member of `Post_Q(x, a)` (D4.2), and `alpha` an atom that does not hold at `x`
and holds at `x'`. Then `alpha` is in `gives(g(a))`.

*Proof.* `alpha` reads one slot of a named identity: liveness, a component, or
a relation target, which a forward-component atom also reads (C-D2.2). Every
named identity lies below `initF`. C-D2.10 lists each permitted cause of a
change to such a slot; take its rows in turn. Where the cause is an effect of
`a`'s schema, the effect's term resolves to the slot's identity: a term named
under `g(a)` gives the row for that identity, and an unnamed term gives the row
for every named identity.

1. *Liveness.* `alpha` is `Exists(e, false)`, so `e` joined the death closure.
   The closure has a root only through `Destroy` or `RemoveComponent(Id)`
   (C-D2.7), and the destruction row gives `alpha`.
2. *Ordinary component presence.* An explicit assignment is an effect on the
   slot, and its row lists the atom that its final clause (C-D2.3) makes true.
   Subject death only makes components absent, which the destruction row gives.
3. *Relation target.* An explicit assignment is a relation or forward-component
   effect on the slot; its row lists every atom of the slot for every target
   the effect can choose (C-D2.4). Subject death and target cascade repair
   occur only under a destruction root, and the destruction row gives every
   relation atom. Invalid Focus cleanup (C-D2.9) only clears Focus targets, and
   only where the repaired Controls graph differs from `x`'s. That graph
   changes only through a Controls target change: a Controls effect, whose row
   gives every Focus clearing atom on every named source, or destruction.
4. *Id or relation-component presence* changes only with liveness or a relation
   target, which cases 1 and 3 cover.
5. *Locus* has no atom (D4.10.2), and Locus effects grant no containment write
   (C-D2.4).

`Create` binds identities at or above `initF` (C-D3.4), so every slot of a new
subject belongs to an identity that no atom reads. A new identity lies on a
Controls path from an old identity only if an old identity's Controls target
is set to it, which is a Controls effect. `SetComponent(s, Id)` creates nothing
(C-D2.4). ∎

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

**E1.** Suppose a successful route of at most `r`
steps starts at `x`. Its last node satisfies the goal with some witness, which
is live there and, under `LiveKnown(W)`, lies in `W`. The alternative that
assigns that witness, or the one alternative under `Live`, has no never atom,
and each of its atoms holds at the last node (Lemma A). By Lemma C each of those
atoms has `max <= n <= r`, so that alternative's `h_max` is finite and the full
computation's `dead(x, r)` is false. ∎

E2 is D4.10.2's as stated, because `rejects(x, a)` reads `needs(g(a))` and
truth at `x`, not the table. E1 holds for D4.10.2's `dead` by Lemma D. `key`
and `helpful` enter neither E1 nor E2, so T4.7 holds for any choice of them,
including D4.10.2's.

## Evidence

Run `python3 docs/proofs/affordance-planning/checks/relaxation.py` from the
repository root.

The [relaxation checker](checks/relaxation.py) runs D4.10.2's grounding,
achiever table, and costs over typed effects, against a successor construction
that follows C-D2.6 through C-D2.9: patch, Create allocation, death closure,
repair under each cascade policy, Controls and containment acyclicity, Focus
cleanup, and C-D2.3's final clauses, including the locus clauses over `Area`.
The extended domain adds an unnamed identity at or above `initF`, containment,
and the locus marker; each label resolves every `*` slot to every existing
identity.

| Check | Domain | Result |
| --- | --- | --- |
| Lemma B, core | Every coherent state of three live named identities over Controls, Focus, and one more relation (3,712 states), under the nine Controls and relation cascade policies; all 66 single effects and 40 sampled effect pairs per state | Every gained atom is in `gives` |
| E1, core | 20,000 sampled queries of six guarded single-effect schemas; every route of at most two steps | Every atom true after `n` steps has `max <= n` |
| Lemma B, extended | 10,000 sampled coherent states (named identities live or dead) and schemas of one to three effects over named, `*`, and Create result terms, including `SetComponent(Id)` and the Locus effects, under the 27 cascade policies | Every gained atom is in `gives`; the successors include Create, Locus effects, destruction, `*` terms that gain an atom, and Focus cleanup |
| Lemma A and E2, extended | 10,000 sampled guards of one to three conditions over named, `*`, and local terms, including `Exists`, `Distinct`, and `LocusOf` | Wherever a guard holds, its grounding is not excluded and its needs hold |
| E1, extended | 10,000 sampled queries of six schemas with such guards and effects; every route of at most two steps | Every atom true after `n` steps has `max <= n` |
| Movement frame | 10,000 sampled extended states, each with a step of `SetRelation(actor, containment, t)`, `SetLocus(actor, t)`, or both, in equal shares, under the 27 cascade policies; about one state in eight has a successor that differs from it | Every atom outside the free list keeps its truth |
| E1 over levels | 4,000 sampled extended queries of six schemas with such guards and effects; every route of at most two levels, each a walk of up to two pure movement steps and then one step ([walks proof](04-walks-proof.md), T4.9) | Every atom outside the free list that holds after `n` levels has `max <= n` |
| Broken variants | Each atom form dropped from each table row (20); the table without the Focus rule; the destruction row limited to its own source; a `*` term that gives nothing; a local grounded as a named identity; the cost computation one round short; the actor's containment bound, or only one of its two reads free, each detected by both the movement frame and E1 over levels | Each is detected (28) |

These are finite checks over three named identities and one unnamed one. The
row that gives no atoms (`SetComponent(Id)`, Locus, Create) has no mutant: an
added atom only over-approximates. They do not run production code.

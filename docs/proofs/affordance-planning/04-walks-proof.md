# 4. Walks proof

> Status: written, pending review (planning rework register, "Travel steps"
> and "Belief roots").
> Not machine checked: T4.9 and T4.10 are outside the Lean target
> ([gate](README.md#lean-completion-gate), obligation P6), as T4.7 is, and a
> request's route enters C1 as `c1_route`'s route premises for its query.

These results use [D4.12 and D4.13](04-walks.md) with D4.1 through D4.11,
C-T3.6, T4.7 ([guided search proof](04-guided-search-proof.md)), and T4.8
([relaxation proof](04-relaxation-proof.md)).

A *leveled route* of a query `Q` within `H` is a successful route of `Q`
whose steps split into at most `H` levels. A level is a walk (D4.12) whose
rooms are distinct and differ from the room at the level's start, followed by
one step that is not pure movement; or, as the last level, such a walk of
length at least one alone. A travel edge (D4.13) is one level.

## Lemma P (a walk moves only the actor's place)

**Statement.** A pure movement step applicable at `y` writes the actor's
containment target and changes the locus of the actor and of every entity it
encloses, and no other slot. A walk of length at least one from `x` whose room
`r` differs from `x`'s ends at the node `x` with the actor directly in `r`.

**Proof.** The step's effects are `SetLocus(Actor, t)` and at most
`SetRelation(Actor, containment, t)`. Its patch writes only the actor's
containment slot (C-D2.4: a Locus effect grants no containment write). It has
no Destroy, no `RemoveComponent(Id)`, and no Controls write, so the native
construction (C-D2.6 through C-D2.9) adds no destruction root, repairs no
target, and clears no Focus. Loci are derived from containment and markers, so
only the members of `Area(y', Actor)` change locus (C-D2.3), and each lies
under the actor. A step without the containment effect has a successor only
when its locus clause already holds, and then changes nothing. So the last
step that changes the node sets the actor's containment to `t` with locus `t`,
which makes `t` a Locus-marked room, and every other slot keeps its value at
`x`. ∎

The atoms of D4.10.2 read no locus and, under the free actor containment, not
the actor's containment slot, so a walk changes no atom.

## Lemma S (binding and stations after a walk)

**Statement.** Let `a` be a label that is not pure movement and is applicable
at the end `y` of a walk from `x`. Then each input value of `a` lies in the
set `bind_by_guards` returns at `x` under `ActorPlace::Free`, and when
`stations` returns a set at `x` for `a`'s chosen inputs, the walk's room is in
it.

**Proof.** Binding reads `RelationTarget` and `LocusOf` slots. Under `Free` it
first reads the actor and everything the actor encloses at `x`. A condition
whose known side is the actor's containment slot or the locus of an entity in
that set fixes no local and narrows nothing; a condition with the parameter as
its source adds that set's members to the values it allows (the actor alone
for containment). By Lemma P every other slot it reads has the same value at
`x` and at `y`. So each condition the binding uses gives at `x` a superset of
the values that make it true at `y`, and the guard, which is true at `y`, has
every input value in the intersection. A station is a target `t` of
`LocusOf(Actor, Is(t))` or `RelationTarget(Actor, containment, Is(t))` that a
constant, a chosen input, or a local fixed from an unmoved slot names; that
value is the same at `y`, where the condition holds, so the actor's locus or
containment at `y` is `t`, and by Lemma P both are the walk's room. ∎

## Lemma R (a belief root is coherent)

**Statement.** Each root `y_i` of D4.13 is a coherent observation (C-D1.3)
with the live observation's frontier.

**Proof.** By induction over the beliefs applied, from `O`, which is coherent.
An applied belief writes one primitive slot of a live entity and allocates
nothing. A relation belief sets `R_r(s)` for a live `s` to None or to a live
`t`, so endpoints stay live (invariant 1) and no dead identity gains a read
(invariant 2). It is not Controls or Focus, and Focus validity reads only
those two relations, so it still holds (invariant 5). If `r` is declared
acyclic, a cycle after the write must use the new edge `s -> t`, so `t`
reaches `s` along targets that do not leave `s`, which are targets before the
write. The check walks those targets from `t` and refuses the belief when it
meets `s` or repeats an entity, so no cycle is formed (invariant 4). A
component belief sets a stored component of a live entity, which no invariant
constrains beyond invariant 2. The identity component, the link components,
and the locus are derived reads; a belief never sets them, and the node
derives them from the primitive slots (invariant 3). ∎

## T4.9 Travel search

**Statement.** Fix a valid query `Q` that meets C-T3.6's two premises. On
complete traversal `travel(Q)` terminates, and:

1. **Soundness.** If it returns `Route(trace, c)`, the trace is a leveled route
   of `Q` within `H` of canonical steps, and `c` is its exact D4.3 cost.
2. **Completeness.** It returns NoRoute exactly when `Q` has no leveled route
   within `H`.

Metering is T4.7's: with `B` work units it performs at most `B` charged
operations, and exhaustion and errors assert nothing about routes.

**Proof.** T4.7's proof over the travel graph, whose nodes are D4.11's and
whose edges are D4.13's.

*Edges.* Each edge's trace is canonical steps, each applicable at its node:
a walk from `paths` by construction, a travel step's label by the test at the
walk's end, and a local step as in D4.11. Each child's cost adds each step's
weight over the whole prefix before it. A walk's rooms are distinct and differ
from its start's, because `paths` records a room once and the start's room
first. So every filed trace is a leveled route prefix, one level per edge, at
its exact cost, and no entry of level `H` is expanded. That is (1).

*Termination.* Each node has finitely many edges: finitely many labels, and
`paths` visits each room once. Levels are bounded by `H`, and T4.7's counting
applies.

*Every edge is reached.* Let a level `v, b` start at node `x`, with `v` a walk
to room `r` and `b` a step at `v`'s end. If `v` is empty, `b` is a local step.
Otherwise `paths(x)` holds a walk `w` to `r`, which by Lemma P ends at the same
node as `v`. `b`, with its result references renumbered to `w`'s length, is a
candidate at `x` by Lemma S (pure movement has no results, so the same results
exist), the walk to `r` is among the walks tried by Lemma S, and `b` is
applicable at `w`'s end. Its successors at that node are `b`'s. An arrival
level is the walk `w` alone, offered when the goal reads a walk-moved slot; a
goal that reads none has the same truth at `w`'s end as at `x` by Lemma P, so
the arrival is not needed.

*Estimator.* E2 for a travel candidate: `rejects(x, a)` reads `needs(g(a))`
and truth at `x`; by Lemma P each atom has the same truth at every walk's end,
so a rejected candidate is applicable at none (T4.8's E2). E1 over levels:
after a level from `x`, every atom that holds has `max` at most one more than
before, because the walk changes no atom and the step's gained atoms are in
`gives` (T4.8's Lemmas B and C); an arrival changes no atom. So T4.8's E1
holds with routes of `n` levels in place of `n` steps.

*Completeness.* If `travel` returns a route, one exists by (1). Conversely, by
C-T3.6 take a leveled route of canonical steps. T4.7's induction runs over its
levels: each node on it is filed and popped, `dead` is false by E1 over
levels, and its next level's edge is expanded, in the helpful set or in the
remainder, which takes every unexpanded candidate and makes the arrivals. ∎

## T4.10 Request soundness

**Statement.** If D4.13's request returns `Route(trace, c)`, the trace is a
leveled route within `H` of `Q[S_i, y_i]` for the first `i` whose search
returned a route, and `c` is its exact D4.3 cost. If it returns NoRoute, then
for each `i`, `Q[S_i, y_i]` has no leveled route within `H`, or `i` is at least
one and the goal holds at `y_i` under `LiveKnown(S_i)`.

**Proof.** By Lemma R each `y_i` is a coherent observation with `O`'s
frontier, so `Q[S_i, y_i]` is a query of D4.1. Each is validated and premise 1
decided by `travel`, and premise 2 is the registry's declaration. T4.9(1) gives the first clause.
For the second, each search returned NoRoute, and T4.9(2) applies, or a rung's
search returned the empty route, which D4.11 returns only when the goal holds
at the root. ∎

A route the request returns is a route of one query within its horizon at its
exact cost, so `c1_route` and T6.1 apply to it with that query. Execution
never trusts the root: D5.3 dispatches each step at the live observation, so a
belief the world contradicts costs a refusal, not a success claim.

## Evidence

Run `python3 docs/proofs/affordance-planning/checks/walks.py` and
`python3 docs/proofs/affordance-planning/checks/relaxation.py` from the
repository root, and `cargo test -p musce_agency plan::tests::walk`,
`cargo test -p musce_action state::tests`, and
`cargo test -p musce_ref agency::tests`.

| Check | Domain | Result |
| --- | --- | --- |
| [walks.py](checks/walks.py): T4.9 | 3,000 sampled maps of three rooms over three abstract states, exits open in some states, actions that apply in some rooms, goals that read a room or none, horizons 1 and 2, a weight that reads the prefix's length; four estimators that meet D4.10.1, with and without helpful-first | Every run agrees with an independent count of levels, and every route expands to plain labels that replay at its cost; 1,346 maps have a route and 463 of those routes walk |
| walks.py: broken variants | The walk's cost left out; an action weight that reads only the plan's own prefix; no arrival; doors or stations read at the start state; applicability tested before the walk; walk weights that read no prefix | 7 detected |
| [relaxation.py](checks/relaxation.py): E1 over levels | 4,000 sampled extended queries of six schemas, every route of at most two steps, each step after a walk of up to two pure movement steps | Every atom outside the free list that holds after `n` levels has `max <= n`; binding the actor's containment, or only one of its two reads, is detected |
| [travel.rs](../../../musce_agency/src/plan/tests/walk/travel.rs): T4.9 in production | 1,000 drawn maps of three or four rooms with drawn exits, bars, a box, items, and schemas that take, stow, drop, mark, polish in a marked room, and unbar; eight goal kinds; horizons 1 and 2; unit and prefix-reading weights | `Query::travel` finds a route exactly when a search over every label finds a leveled route, and each route replays label by label at its cost |
| [guards.rs](../../../musce_action/src/state/tests/guards.rs): Lemma S in production | 6,000 drawn worlds and guards, the actor moved directly into each room | Every value the guard allows there is bound under `Free`, and the room is a station whenever `stations` names any |
| [belief.rs](../../../musce_action/src/state/tests/belief.rs): Lemma R in production | 2,000 drawn worlds, one entity dead half the time, six drawn beliefs each on containment, a cyclic relation, the locus marker, or a malformed slot; each belief also applied to a copy of the world through its own mutators | The node accepts exactly what the copy accepts, refuses a cycle exactly where the copy does, and then reads as the copy on every slot; 6,922 accepted, 986 cycles, 1,147 dead endpoints |
| travel.rs: T4.9 from belief roots | The same 1,000 drawn maps, half of them from up to three drawn beliefs on the actor's, an item's, or the box's place, or a mark | The travel search and the search over every label agree from the root, and each route replays from it; 260 routes start from a belief |
| [walk/belief.rs](../../../musce_agency/src/plan/tests/walk/belief.rs) and [agency.rs](../../../musce_ref/src/agency.rs): D4.13's beliefs | A rung that believes an item elsewhere; a belief that makes the goal hold, then a truth rung; a belief about a perceived entity; stale and malformed beliefs; the reference magpie remembering its one bead where it is not, with and without a wider rung | The route follows the belief, the next rung plans from the live world, perceived and stale beliefs are skipped, a malformed one is an Error, and the magpie is refused once, forgets where the bead is, and stows that bead from the wider rung or abandons the pursuit without one |
| Production broken variants | Travel bound at the node; stations read the actor's place; only the actor's own locus moved; no widening; carried items fix locals; no arrival, or arrival only on the actor's locus, for a local's or the constant actor's containment; no station fallback; applicability untested at the walk's end; the step renumbering kept; pure movement as an edge; no remainder; rungs not cumulative; a rung's empty route accepted; helpful from the first tied alternative; no cycle check, or no liveness check on the source or the target, of a belief; a derived component or Controls believed; the root ignored; beliefs carried to later rungs; a belief about a perceived entity applied; a stale belief an Error; a malformed belief skipped | Each fails a test |

walks.py and relaxation.py are finite checks over abstract or small models and
do not run production code. travel.rs and guards.rs run production code over
drawn cases.

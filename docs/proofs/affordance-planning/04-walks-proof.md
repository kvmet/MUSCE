# 4. Walks proof

> Status: reviewed.
> Not machine checked: T4.9 and T4.10 are outside the Lean target
> ([gate](README.md#lean-completion-gate), obligation P6), as T4.7 is, and a
> request supplies scoped labels and level bounds to `c1_travel`.

These results use [D4.12 and D4.13](04-walks.md) with D4.1 through D4.11,
C-T3.6, T4.7 ([guided search proof](04-guided-search-proof.md)), and T4.8
([relaxation proof](04-relaxation-proof.md)).

Use D4.13's expanded action bound for the query's label scope and D4.3.
A *leveled route* within `H` is a successful route in this expanded query
whose steps split into at most `H` levels. A level is a walk (D4.12) whose
rooms are distinct and differ from the room at the level's start, followed by
one step other than pure movement. The last level can also be a walk of
length at least one alone. A travel edge (D4.13) is one level.

## Lemma P (a walk moves only the actor's place)

**Statement.** A canonical pure movement step can change only the actor's
containment target, its forward component and the loci of the actor and
entities it encloses. A walk from `x` to a different room `r` ends with the
actor directly in `r`.

**Proof.** The step's effects are `SetLocus(Actor, t)` and at most
`SetRelation(Actor, containment, t)`. Its patch writes only the actor's
containment slot (C-D2.4: a Locus effect grants no containment write). It has
no Destroy, no `RemoveComponent(Id)`, and no Controls write, so the native
construction (C-D2.6 through C-D2.9) adds no destruction root, repairs no
target, and clears no Focus. Loci are derived from containment and markers, so
only the actor and its descendants can change locus. Every other entity's
strict ancestor path misses the actor, including any change to a marker
derived from the actor's link. Containment is distinct from Controls by
D4.12, so the move preserves the Controls chain supporting each Focus.
A step without the containment effect has a successor only
when its locus clause already holds, and then changes nothing. So the last
step that changes the node sets the actor's containment to `t` with locus `t`,
which makes `t` a Locus-marked room. The forward component reads whether
containment has a target. Entering from no container changes that read.
No other primitive slot changes, no result is bound and the frontier stays
fixed. ∎

The atoms of D4.10.2 read no locus and, under the free actor containment, not
the actor's containment slot, so a walk changes no atom.

## Lemma S (binding and stations after a walk)

**Statement.** Let `a` be a label that is not pure movement and is applicable
at the end `y` of a nonempty walk from `x` to a different room. Then each input value of `a` lies in the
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

**Statement.** Fix a valid D4.12 travel query `Q` that meets C-T3.6's two premises. On
complete traversal `travel(Q)` terminates, and:

1. **Soundness.** If it returns `Route(trace, c)`, the trace is a leveled route
   of `Q` within `H` of canonical steps, and `c` is its exact D4.3 cost.
2. **Completeness.** It returns NoRoute exactly when `Q` has no leveled route
   within `H`.

Metering is T4.7's: with `B` work units it performs at most `B` charged
operations, and exhaustion and errors assert nothing about routes.

**Proof.** T4.7's proof over the travel graph, whose nodes are D4.11's and
whose edges are D4.13's.

*Walk selection.* Each room reachable by a simple walk is popped. Induct
along that walk. The start is expanded even without a locus. At a subsequent
room the first prefix popped has the same observation, frontier and bindings
as the given prefix by Lemma P. The next move still applies. Pure movement
produces no results, so earlier result references keep their positions
throughout this walk. The queue is finite since only the first pop at each
room expands. With fixed nonnegative edge costs, suppose the first room
popped at excess cost has a cheaper path. The first unpopped room along
that path already has a queued prefix costing at most the cheaper path,
a contradiction. Prefix-dependent costs need only preserve reachability.

*Edges.* Each edge's trace is canonical steps, each applicable at its node:
a walk from `paths` by construction, a travel step's label by the test at the
walk's end, and a local step as in D4.11. Each child's cost adds each step's
weight over the whole prefix before it. A walk's rooms are distinct and differ
from its start's, because `paths` records a room once and the start's room
first. An arrival has no children. Each other edge consumes one level.
Thus every filed trace has at most `H` levels, each of length at most
`R + 1`. The trace fits the expanded action bound and each result reference
names an earlier occurrence in that window. A returned trace passes the
goal check, proving (1).

*Termination.* Each node has finitely many edges: finitely many labels, and
`paths` visits each room once. Levels are bounded by `H`, and T4.7's counting
applies.

*Every edge is reached.* Let a level `v, b` start at node `x`, with `v` a walk
to room `r` and `b` a step at `v`'s end. If `v` is empty, `b` is a local step.
Otherwise `paths(x)` holds a walk `w` to `r` with the same resulting observation,
frontier and bindings as `v`. Lemma S retains `b` and its station. Renumber
the occurrence of `b` after `w`, keeping references to earlier producers.
Its resolved inputs and possible effects agree. In the suffix, shift each
reference to `b` or a later producer by the change in walk length. This
preserves every resolved value, gate, guard, exclusion and successor choice.
Recompute weights on the new prefix. The cost may differ.

An arrival is needed only when the walk changes goal truth. By Lemma P
the goal must read a locus or the actor's containment, including presence of
the forward component. A local or a fixed input can name the actor. D4.12 substitutes the latter.
D4.13 covers all these
cases, so the selected walk gives a terminal candidate.

*Estimator.* E2 for a travel candidate: `rejects(x, a)` reads `needs(g(a))`
and truth at `x`; by Lemma P each atom has the same truth at every walk's end,
so a rejected candidate is applicable at none (T4.8's E2). E1 over levels:
after a level from `x`, every atom that holds has `max` at most one more than
before, because the walk changes no atom and the step's gained atoms are in
`gives` (T4.8's Lemmas B and C); an arrival changes no atom. So T4.8's E1
holds with routes of `n` levels in place of `n` steps.

*Completeness.* If `travel` returns a route, one exists by (1). Conversely, by
C-T3.6 applied to the expanded query take a route of canonical steps.
The bijection preserves movement labels, room equality and the level split.
Induct on levels as in T4.7, using the selected walk and shifted suffix at
each expansion. E1 retains every prefix with such a continuation. The
helpful set or remainder takes the next edge, including a final arrival.
An arrival needs only the goal test, so zero remaining levels suffice. ∎

## T4.10 Request soundness

**Statement.** If D4.13's request returns `Route(trace, c)`, the trace is a
leveled route within `H` for the first `i` whose search in `Q[S_i, y_i]`
returned an accepted route (any at perception, nonempty above it), and `c` is its exact D4.3 cost. If it returns NoRoute, then
for each `i`, `Q[S_i, y_i]` has no leveled route within `H`, or `i` is at least
one and the goal holds at `y_i` under `LiveKnown(S_i)`.

**Proof.** By Lemma R each `y_i` is a coherent observation with `O`'s
frontier, so `Q[S_i, y_i]` is a query of D4.1. Each is validated and premise 1
decided by `travel`, and premise 2 is the registry's declaration. The loop stops at
the first accepted route. T4.9(1) gives its level bound and cost.
For the second, each search returned NoRoute, and T4.9(2) applies, or a rung's
search returned the empty route, which D4.11 returns only when the goal holds
at the root. ∎

For execution, D6.1 takes the expanded labels of the accepted route or a
prefix. Cutting within a walk can leave a final arrival. Every prefix still
meets the level and length bounds. T6.1's travel case uses live guards and
terminal perception, so success requires fresh evidence.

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
| [walk/belief.rs](../../../musce_agency/src/plan/tests/walk/belief.rs) and [agency.rs](../../../musce_ref/src/agency.rs): D4.13's beliefs | A rung that believes an item elsewhere; a belief that makes the goal hold, then a truth rung; a belief about a perceived entity; stale and malformed beliefs; the reference magpie remembering its one bead where it is not, with and without a wider rung | The route follows the belief, the next rung plans from the live world, perceived and stale beliefs are skipped, a malformed one is an Error, and a live guard blocks the magpie once, forgets where the bead is, and stows that bead from the wider rung or abandons the pursuit without one |
| [walk.rs](../../../musce_agency/src/plan/tests/walk.rs): arrival | An actor with no container enters a room. An actor in a box cannot chain two arrivals to revisit its starting room. | The forward component becomes present in one step. The return trip fails as in the independent search. |
| Production broken variants | Travel bound at the node; stations read the actor's place; only the actor's own locus moved; no widening; carried items fix locals; no arrival, or arrival only on the actor's locus, for a local's or the constant actor's containment; no station fallback; applicability untested at the walk's end; the step renumbering kept; pure movement as an edge; no remainder; rungs not cumulative; a rung's empty route accepted; helpful from the first tied alternative; no cycle check, or no liveness check on the source or the target, of a belief; a derived component or Controls believed; the root ignored; beliefs carried to later rungs; a belief about a perceived entity applied; a stale belief an Error; a malformed belief skipped | Each fails a test |

walks.py and relaxation.py are finite checks over abstract or small models and
do not run production code. travel.rs and guards.rs run production code over
drawn cases.

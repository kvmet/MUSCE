# 4. Walks and travel steps

> Status: written, pending review (planning rework register, "Travel steps"
> and "Belief roots").
> Implemented ([correspondence map](implementation-correspondence.md)).

A request plans one actor's goal across rooms. Its search is D4.11 over a
*travel graph*: each edge is a step at the node, a walk to a room followed by
one step there, or a walk alone. A walk is found by a least-cost search over
pure movement labels (D4.12), and the whole edge counts one level of the
horizon (D4.13). T4.9 ([walks proof](04-walks-proof.md)) gives the search
T4.7's answer over the travel graph: on complete traversal it returns a route
whenever a route of at most `H` levels exists, and every route it returns is a
route of its query at its exact cost, so C1 applies to it unchanged.

The [movement design](../../architecture/agency/movement.md) gives the
rationale: a walk found by planning costs a horizon step per room and branches
on every exit without guidance, and a graph search finds it in time linear in
rooms and exits.

## D4.12 Pure movement and walks

A *pure movement schema* is a planner-admitted schema with no results whose
effects are exactly one `SetLocus(Actor, t)` and at most one
`SetRelation(Actor, containment, t)`, for one input term `t`. A *pure movement
label* is a label of a pure movement schema. A schema that moves the actor and
does more is not pure movement. The engine finds pure movement schemas by their
effects and names no exit kind.

A *walk* from a node `x` with prefix `p` is a sequence
`x = y0, a0, y1, ..., a(m-1), ym` in which each `ai` is a pure movement label
applicable at `yi` (D4.2) with prefix `p` followed by `a0 ... a(i-1)`, and
`y(i+1)` is one of its canonical successors (D4.8). Its *end* is `ym`, its
*room* is the actor's locus at `ym`, its *length* is `m`, and its cost is the
sum of its weights, each read over the whole prefix before it.

**Walk-moved slots.** A pure movement step changes the actor's containment
target and the locus of the actor and of every entity it encloses, and no
other slot (C-D2.4 through C-D2.10). The actor's containment slot and loci have
no atom of D4.10.2 under the free actor containment, so a walk changes no atom
of the estimate (the relaxation proof's movement frame). Two walks from `x`
with the same room end at the same node.

`paths(x, p)` is the least-cost walk from `x` to each room, found by a search
that pops the least (cost, filing number), keeps the first walk to reach each
room, and extends each room only from that walk:

```text
paths(x, p, meter):
    file (x, the empty walk, 0)
    while the frontier is not empty:
        pop the least (cost, filing number)
        r = the actor's locus at the walk's end
        if r is a room reached before: continue
        if r is a room: record the walk for r
        for each pure movement label a applicable at the end, in C-D3.9 order:
            wt = validated_weight(Q, p followed by the walk's labels, a, meter)
            for each canonical successor y of a:
                file (y, the walk followed by (a, y), exact_add(cost, wt))
```

A node with no locus is extended but recorded for no room. The actor's own
room is recorded with the empty walk. Each filing, pop, and locus read charges
one unit; labels, applicability, weights, successors, and cost additions charge
as D4.5 and D4.8 specify.

## D4.13 The travel graph and the request

Fix a query `Q` (D4.1). At a node `x` with prefix `p`, the *travel edges* are:

1. **Local step.** A label `a` applicable at `x` that is not pure movement,
   with each canonical successor. This is D4.11's edge.
2. **Travel step.** A walk `w` in `paths(x, p)` of length at least one, then a
   label `a` that is not pure movement and is applicable at `w`'s end with
   prefix `p` followed by `w`'s labels, with each canonical successor of `a`
   there. Its trace is `w`'s steps then `a`'s, and its cost is `w`'s cost plus
   `a`'s weight over the whole prefix before it.
3. **Arrival.** A walk `w` in `paths(x, p)` of length at least one, alone.
   Offered only when the goal reads a `LocusOf`, or a containment target whose
   source is the actor, a local, or a constant that names the actor: no other
   goal condition reads a walk-moved slot.

No pure movement label is a local step. Each edge counts one *level*, and the
horizon `H` bounds the levels from the root, not the steps.

A travel step's label is a candidate built at `x`, not at `w`'s end. Its
inputs are bound with the actor's place free: a guard condition that reads a
walk-moved slot neither narrows a binding nor fixes a local, and a value whose
slot a walk moves stays in the bound set. Its *stations* are the rooms that
its guard conditions on the actor's own place force, `LocusOf(Actor, Is(t))`
and `RelationTarget(Actor, containment, Is(t))`, for each `t` that a constant,
a chosen input, or a local fixed from a slot no walk moves names. The step is
tried only at the walks to its stations, or at every walk when no station is
known, and its applicability is tested at each walk's end.

`travel(Q, meter)` is D4.9 with D4.11 run over the travel edges:

- An expansion takes the label candidates of local and travel steps that
  D4.10.2 does not reject at `x`. A walk changes no atom, so a rejection at
  `x` holds at every walk's end.
- The helpful filter applies to both, by planned label. Arrival is offered
  only when no candidate is helpful or in the remainder.
- A child's level is its parent's plus one, and an entry of level `H` is not
  expanded.
- `paths(x, p)` is computed once per entry, when a travel step or arrival needs
  it.

A *request* fixes everything of `Q` but its Known sets, witness domain, and
initial observation, and carries the actor's perception `K0` and an ordered
list of *rungs*. Rung `i` is a finite set `K_i` of identities and an ordered
list `B_i` of *beliefs*, each a primitive slot of C-D1.3 with a reading. With
`S0 = K0` and `S_i = S_(i-1) union K_i`, `Q[S, y]` is the request's query
whose Known set for every Entity input role is `S`, whose witness domain is
`LiveKnown(S)`, and whose initial observation is `y`.

Rung `i`'s *root* `y_i` is the live observation `O` with the beliefs of `B_i`
applied in order, and `y_0 = O`. A belief sets one relation target or one
stored component's presence. It is skipped when its slot's entity is in `K0`,
because what the actor perceives overrides what it remembers. It is skipped as
*stale* when its entity, or the target it names, is not live at the root so
far, or when the target closes a cycle in a relation the registry declares
acyclic. A belief on liveness, the identity component, a relation's link
component, Controls, or Focus, one that names unknown vocabulary, and one whose
reading is of the other kind are *malformed*, and the request aborts with an
Error. Only the Known sets accumulate across rungs: rung `i`'s root carries
`B_i` alone, so a later rung such as the truth plans from the live world.

```text
request(R, meter):
    answer = travel(Q[S0, O], meter)
    if answer is Route: return answer
    for i = 1 .. the number of rungs:
        y_i = O with B_i applied
        answer = travel(Q[S_i, y_i], meter)
        if answer is Route with at least one step: return answer
    return NoRoute
```

Applying a belief charges one unit, and one for each entity the cycle check
walks.

The app supplies `K0` and the rungs. `K0` must hold every witness of a goal
the actor can bring about, because the driver tests the goal at each beat with
`K0` as the witness domain. A rung's empty route means the goal holds now only
under a witness outside `K0`, which the driver would not see, so the request
treats it as no route.

The request shares one meter across every query. An Error or exhaustion in
any of them aborts the request, as D4.6 aborts.

**Results.** `Route(trace, cost)` is a successful route of `Q[S_i, y_i]` for
the first `i` that returned one, at its exact D4.3 cost, whose steps group into
at most `H` levels (T4.9). `NoRoute` means that for each `i`, `Q[S_i, y_i]` has
no successful route of at most `H` levels, where a level is one label that is not
pure movement after a walk, or a walk alone. A door the actor must open first
costs a level of its own: fetching a key, unlocking the door, and taking what
lies behind it is three levels however far apart the rooms are.

A belief may be wrong. Execution reads only the live observation (D5.3), so a
step that a belief made applicable is refused at dispatch (D5.1). The refusal
excludes nothing (D5.5 leaves exclusions optional): the replan reads the app's
knowledge again, and the app decides what the failed belief teaches.

## Source correspondence

[walk.rs](../../../musce_agency/src/plan/walk.rs) holds the request and the
travel edges.

- `Request::plan` is `request`, with `S_i` built by `union` in order.
  `Request::believed` builds `y_i` with `Node::believe`
  ([belief.rs](../../../musce_action/src/state/belief.rs)), skipping a belief
  about a perceived entity and each `BeliefError::stale`, and returning
  `PlanError::Belief` for the rest.
- `Query::travel` is `travel` from a given root: validation, the
  named-identity check, the relevance table, then `Query::guided` with
  `Edges::Travel`.
- `Query::walks` is `paths`'s search, with a heap keyed by walk cost and
  filing number; `Query::paths` collects its walks by room.
- `Query::travel_candidates` builds the travel step candidates with
  `ActorPlace::Free` and D4.10.2's cut. `Query::stations_reached` reads
  `musce_action::state::stations` and picks the walks to those rooms, or every
  walk when it returns `None`. `Query::arrives` is arrival's goal test.
- [guided.rs](../../../musce_agency/src/plan/guided.rs) holds D4.11:
  `Edges::Labels` gives D4.11's own edges, and `Edges::Travel` drops pure
  movement labels from the local steps and adds the travel steps and arrival.
  `Entry::levels` counts levels, and `Entry::paths` holds `paths(x, p)`.
- [binding.rs](../../../musce_action/src/state/binding.rs) holds
  `ActorPlace::Free`: `Walked` reads the actor and everything it encloses at
  the node, and binding and `stations` skip and widen by it.
- `Knowledge` holds `K0` and the rungs, and an app's `KnowledgePolicy` gives
  them for each actor. The driver reads `K0` at every beat and the rungs only
  to plan.

Differences that change no answer: `paths` charges one unit for each locus
read; a travel step's label is renumbered to its step after the walk; and the
request builds each query's Known sets from its knowledge list with
`known_inputs`.

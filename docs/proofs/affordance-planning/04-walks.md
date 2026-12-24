# 4. Walks and travel steps

> Status: reviewed.
> Implemented ([correspondence map](implementation-correspondence.md)).

A request plans one actor's goal across rooms. Its search is D4.11 over a
*travel graph*: each edge is a step at the node, a walk to a room followed by
one step there, or a walk alone. A walk is found by a search in cost order over
pure movement labels (D4.12), and the whole edge counts one level of the
horizon (D4.13). T4.9 ([walks proof](04-walks-proof.md)) gives the search
T4.7's answer over the travel graph: on complete traversal it returns a route
whenever a route of at most `H` levels exists, and every route it returns is a
trace at its exact cost. D6.1 uses the expanded labels for execution.

The [movement design](../../architecture/agency/movement.md) gives the
rationale: a walk found by planning costs a horizon step per room and branches
on every exit without guidance, and the walk search expands each reached room once.

## D4.12 Pure movement and walks

Travel requires containment to be distinct from Controls. Otherwise a
move can clear a Focus edge supported by the old Controls chain. Substitute
each fixed goal input with its bound identity before testing for arrivals.
A fixed input naming the actor then counts as the actor. Rust uses distinct
native relations and root goals without input parameters.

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

**Walk-moved slots.** A pure movement step can change the actor's containment
target, the presence of its forward component, and loci of the actor and
entities it encloses (C-D2.4 through C-D2.10). All are free in D4.10.2.
Two walks from `x` to the same room other than the starting room give the
same observation, frontier and result bindings. Their prefixes can differ.

`paths(x, p)` selects one walk from `x` to each room by a search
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

With fixed edge weights the selected walk is cheapest among walks with no
repeated room. Fixed means that reaching the same room by a different prefix
leaves the cost of each outgoing move unchanged, including after renumbering.
C-D3.8 also permits prefix-dependent weights. In that case only the cost of
the selected walk is guaranteed. For example, reaching B directly costs 1
and reaching B through C costs 3. If the next move to D costs 99 after the
first prefix and 1 after the second, expanding B once can yield 100 instead
of 4. The reference app uses fixed unit weights.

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
   Offered only when the goal reads a `LocusOf`, or reads containment through
   `RelationTarget` or its forward `ComponentPresent` on the actor, a local,
   or a constant naming the actor. An arrival can pass the goal test but
   cannot be expanded. Only the last level can be a walk alone.

No pure movement label is a local step. Each edge counts one *level*, and the
horizon `H` bounds the levels from the root. For D4.2 and D4.3 use the
expanded query with action bound `H * (R + 1)`, where `R` bounds the number of
rooms at any level start. The identity space is a finite upper bound. Each
walk visits at most `R` rooms after its start and can add one action.
Number occurrences and result references by position in the expanded trace.
The bound describes the trace. Search still stops at `H` levels and need
never compute the product in machine arithmetic.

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
- A child spends one level. An arrival has zero remaining levels, as does
  any child at level `H`. Neither expands.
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

The app supplies perception and the rungs. A wider rung can see a witness
outside perception or believe a goal already holds. Its empty route cannot
establish completion. The driver checks the goal over current perception on
each turn ([Travel execution](05-execution.md#travel-execution)).

The request shares one meter across every query. An Error or exhaustion in
any of them aborts the request, as D4.6 aborts.

**Results.** Accept the first route that is nonempty or comes from perception.
Its expanded trace succeeds at its exact D4.3 cost within `H` levels in that
rung's query (T4.9). `NoRoute` means each search found no such trace or
returned an empty route on a wider rung (T4.10). A door the actor must open first
costs a level of its own: fetching a key, unlocking the door, and taking what
lies behind it is three levels however far apart the rooms are.

Execution tests guards against the live world. A different witness can
satisfy a guard. If the guard fails, the driver replans from current
knowledge without excluding the action. The app decides what to learn.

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
  `Entry::remaining` bounds further expansion, and `Entry::paths` holds `paths(x, p)`.
- [binding.rs](../../../musce_action/src/state/binding.rs) holds
  `ActorPlace::Free`: `Walked` reads the actor and everything it encloses at
  the node, and binding and `stations` skip and widen by it.
- `Knowledge` holds `K0` and the rungs, and an app's `KnowledgePolicy` gives
  them for each actor. The driver reads `K0` at every turn and the rungs only
  to plan.

Differences that change no answer: `paths` charges one unit for each locus
read; a travel step's label is renumbered to its step after the walk; and the
request builds each query's Known sets from its knowledge list with
`known_inputs`.

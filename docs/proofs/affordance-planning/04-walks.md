# 4. Walks and knowledge rungs

> Status: written, pending review (planning rework register, "Walk prefix and
> knowledge rungs"). Implemented ([correspondence
> map](implementation-correspondence.md)).

A request plans one actor's goal over several rooms. A search over movement
labels finds a walk to each room (D4.12), and each room's plan is D4.9 run from
the walk's end over that room's knowledge (D4.13). The answer is one route of
one query: the walk, then the plan. T4.9
([walks proof](04-walks-proof.md)) gives a run from a walk's end T4.7's answer,
and T4.10 makes the request's route a route of its room's query, so C1 applies
to it unchanged. Completeness across rooms is not claimed.

The [movement design](../../architecture/agency/movement.md) gives the
rationale: a walk found by planning costs a horizon step per room and branches
on every exit without guidance, and a graph search finds it in time linear in
rooms and exits.

## D4.12 Walks and rooted runs

A *movement schema* is a planner-admitted schema with no results whose effects
are exactly one `SetLocus(Actor, t)` and at most one
`SetRelation(Actor, containment, t)`, for one input term `t`. A *movement
label* is a label of a movement schema. Such a step writes only loci and the
actor's containment slot, which D4.10.2's relaxation leaves free, so a walk
changes no atom of the estimate. A schema that moves the actor and does more is
a step of D4.11, not a walk edge. The engine finds movement schemas by their
effects and names no exit kind.

A *walk* of a query `Q` is a sequence `w = x0, a0, x1, ..., a(m-1), xm` from
`Q`'s root `x0` in which each `ai` is a label applicable at `xi` in `Q` (D4.2)
and `x(i+1)` is one of its canonical successors (D4.8). A walk is a route
prefix of canonical steps (D4.3 without the goal test). Its *end* is `xm`, its
*length* is `m`, and its cost is D4.3's sum of its weights.

For a walk `w` of length `m` and a suffix horizon `H`, `Q^w` is `Q` with horizon
`m + H`. The *rooted run* from `w` is D4.11 over `Q^w` with `initial_node`
replaced by `xm`, filed with the trace `w` at `w`'s cost. Every other line of
D4.11 is unchanged, so each node's remaining horizon is `m + H - |x.p|`, the
root's is `H`, and each weight reads the whole prefix, the walk's labels
included. D4.9 *from* `w` is D4.9 with its last line replaced by the rooted run.

## D4.13 Knowledge rungs and the request

A *request* fixes everything of a D4.1 query but its Known sets and witness
domains, a suffix horizon `H`, the actor's perception `K0`, a finite set of
identities, and an ordered list of *rungs*. A rung is
`(X, rooms)`: a finite set `X` of identities, the exits and rooms the walk may
use, and a finite map from each of its rooms `r` to a finite set `K_r`, the
Known values in `r`. The app supplies the rungs.

For a set `S`, `Q[S]` is the request's query whose Known set for every Entity
input role is `S` and whose formulas use the knowledge mask `S` (C-D3.3). A
rung's *walk query* is `Q[X]`, and its *room query* for room `r` is
`Q[X union K_r]`.

```text
request(R, meter):
    answer = D4.9 over Q[K0]
    if answer is Route: return answer
    for each rung (X, rooms) in order:
        for each (r, w) in walks(Q[X], rooms, the empty walk, meter):
            answer = D4.9 over Q[X union K_r] from w
            if answer is Route: return answer
    return NoRoute

walks(QX, rooms, v, meter):
    file (v's end, v, v's cost)
    while the frontier is not empty:
        pop the least (cost, filing number)
        r = the actor's locus at the walk's end
        if r was reached before: continue
        mark r reached
        if r is a room of rooms: yield (r, the walk)
        for each movement label a applicable at the end in QX, in C-D3.9 order:
            wt = validated_weight(QX, the walk's prefix, a, meter)
            for each canonical successor x' of a:
                file (x', the walk followed by (a, x'), exact_add(cost, wt))
```

The first plan is the actor's own position with the empty walk, over what it
perceives there, whether or not the actor has a locus. `walks` from a walk `v`
yields walks that extend `v`, so each is a walk of `QX`, and each weight reads
`v`'s labels; the request starts from the empty walk. `walks` yields one walk
per room, in order of walk cost with ties in filing order, and extends each
room only from the first walk to reach it. A node with no locus, or a locus
outside `rooms`, is extended but yields nothing. The actor's own room, when it
is a room of the rung, comes first with the empty walk. The search is bounded
by the request's meter alone. Each filing, pop, and comparison charges one unit; labels, applicability, weights, successors, and
cost additions charge as D4.5 and D4.8 specify.

A walk of the walk query is a walk of each room query (T4.10's Lemma M): a
room query's Known sets and mask contain the walk query's, and applicability
only gains witnesses from a larger mask.

The request shares one meter across every walk search and room query.
An Error or exhaustion in any of them aborts the request, as D4.6 aborts.

**Results.** `Route(trace, cost)` is a route of `Q[K0]` or of one room query
from its walk (T4.10). `NoRoute` is weaker than D4.4's: `Q[K0]` has no route,
and for each room `walks` yielded, no successful route of that room query extends its walk within
`H` more steps (T4.9). It says nothing about a room `walks` did not reach, a
walk other than the one `walks` found, or a route that needs a step before the
walk, such as fetching a key before a door.

## Source correspondence

[walk.rs](../../../musce_agency/src/plan/walk.rs) holds the request.

- `Request::plan` is `request`: `Query::plan` over `Q[K0]`, then each rung's
  `Query::walks` over `Q[X]`, and for each room `Query::plan_from`, D4.9 from
  the walk over `Q[X union K_r]` with horizon `m + H`.
- `Query::walks` is `walks`, with a heap keyed by walk cost and filing number.
  It takes the start walk `v`, and `Request::plan` passes `Walk::root`. A
  label passes the filter only when its schema is a movement schema
  (`pure_movement`).
- `Query::guided` takes a `Walk` and files its end with the walk's prefix,
  bindings, steps, and cost. `Query::plan` passes the empty walk.
- `Knowledge` holds `K0` and the rungs, and an app's `KnowledgePolicy` gives
  them for each actor. The driver reads `K0` at every beat and the rungs only
  to plan.

Differences that change no answer: `walks` charges one unit for each locus
read; `walks` passes every room it reaches to the request, which skips the
rooms a rung does not name; `Query::guided` counts each entry's levels below
the walk's end and bounds them by `H`, which is `m + H` bounding the prefix's
length; and the request builds each query's Known sets from its knowledge list
with `known_inputs`.

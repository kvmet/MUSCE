# Movement

> Status: the walk, the rooted plan, and the request are built
> (`musce_agency::plan::Request`) and specified (D4.12, D4.13, T4.9, T4.10),
> pending review. The reference app has one rung: a creature knows the way to
> its nest. Memory as belief, common knowledge, and the truth rung are
> proposed, not built.

A walk is found by graph search, not by planning. The planner plans what to do
in one room. A pathfinder finds the walk to that room, and the route the driver
runs is the walk followed by the plan. The rooms tried come from what the actor
knows, in rungs: its own memory first, then wider knowledge when the goal allows
it.

## Why a walk is not planning

The [planner](planner.md)'s estimate treats `LocusOf` as free, so every exit
scores the same. A walk of N rooms would cost N steps of the horizon, and the
search would branch on every exit at every room without guidance. A search over
the room graph finds the same walk exactly, in time linear in rooms and exits.

## The walk prefix

A movement schema is an admitted schema with no results whose effects are
exactly `SetLocus(Actor, x)` and at most `SetRelation(Actor, containment, x)`,
for one input `x`. Such a step changes only where the actor stands, which the
estimate does not read, so a walk leaves the estimate unchanged. A schema that
moves the actor and does more is planned as an ordinary step. The engine finds
movement schemas by their effects, so it names no exit kind; in the reference
app, `go` is the only one.

The pathfinder searches outward from a walk's end, the actor's room at the
root for a request. At each room it builds
the movement labels over the actor's knowledge at that room and tests each at
the modeled node, as [`Query::labels`](planner.md) does: input liveness, the
guards, and the exclusions. A locked exit fails its guard, so it is not an
edge. Each edge costs its label's weight from the app's `Weights`, and rooms are
visited in order of walk cost. The request's meter is the only bound on the
search; a bound on walk cost is an addition if a game needs one.

Each walk the pathfinder finds is a sequence of applicable labels, so it is a
route prefix (D4.3). Its end node is the modeled world with the actor in the
target room.

## Knowledge rungs

A request carries an ordered list of knowledge rungs. Each rung names a set of
rooms and the Known values in each, and the request climbs to the next rung only
when the current one finds no route. The app supplies the rungs through its
`KnowledgePolicy`, which also gives what the actor perceives at each beat; the
engine sees only the list. The reference app builds one rung today: when a
creature's nest is in another room, it knows every room and exit, and in the
nest's room it knows the room's contents, the nest's, and its own. The design
for the reference app:

1. **Memory.** The rooms where the actor saw an entity that could serve the
   goal, and what it saw there. The plan starts from that memory as belief
   (below).
2. **Common knowledge.** Places any actor would know, such as stores and
   landmarks, held once per zone and shared.
3. **Truth.** The rooms that hold the goal's kind now, found through an
   app-registered index in [`musce_index`](../indexes.md). The index names the
   rooms, so the Known values stay one room's contents, not the world's.

The drive sets which rungs a goal may climb. A goal for a cucumber may climb to
truth: an actor that crosses districts to find one in stock is plausible.
A goal to find a player stops at memory, so an actor that never saw the player
has to go and look.

A memory rung selects rooms by relevance: a room is tried only when it holds a
remembered entity that some relevant grounding (D4.10.2) can bind. A room with
nothing relevant in memory is not tried.

Schemas are what every actor knows about how the world works, so they cost no
per-actor state: `buy`'s guards say what a seller must be. A fungible item the
actor never saw enters the route as the result of the step that produces it
(a `ResultRef`), not as a Known value.

## Memory as belief

The plan on a memory rung starts from the actor's belief, not from the truth. A
remembered slot, such as "cucumber X is contained in room N", replaces the
live value for that entity at the plan's root. The root is then a modeled node
over the live world, as every later node of the search already is. The planner
never needs to know whether a memory is still true, because dispatch reads the
truth: a wrong memory costs one refused beat. The actor perceives its own room,
so belief applies only to the rooms it remembers.

## Planning across rooms

One request plans room by room, starting at the lowest rung:

1. Take the next room the rung names, in order of walk cost. The actor's own
   room comes first, with an empty walk.
2. Plan from the walk's end node, with the rung's Known values for that room.
3. If the plan finds a route, return the walk followed by that route. Otherwise
   take the next room, and after the rung's last room, the next rung.

The pathfinder walks over the exits the rung knows. The search stops at the
first room with a route: the nearest room on the lowest rung where the goal can
be met, not the cheapest route overall. This matches the guided search, which
returns its first route.

The horizon counts only the plan after the walk, so a walk of any length counts
as one level. Every room's plan charges the request's one meter, and the
[planning manager](planning-manager.md)'s per-tick budget charges the whole
request. A room where the goal is out of reach costs its table and one
estimate, because the root is a dead end.

## Execution

The driver runs the walk and the plan as one route, one beat per tick, with no
new rules:

- Dispatch rechecks each `go` beat at the live world.
- A refused beat excludes its grounding and requests a replan, and the next walk
  avoids it. A door locked after planning costs one refusal.
- Exclusions hold across rungs. A remembered store found out of stock refuses
  `buy`, the replan on memory finds no other route, and the request climbs a
  rung; the empty store is not tried again.
- On arrival the actor perceives the room's truth. If the remembered cucumber is
  gone, the replan after the refusal takes any cucumber that is there.
- The commit check compares each beat with its modeled transition, as it does
  for any beat.

## Specification

[Walks](../../proofs/affordance-planning/04-walks.md) states this design
formally. D4.12 defines movement labels, walks, and the rooted plan from a
walk's end. D4.13 defines rungs and the request. Each room's query holds the
rung's walk knowledge and the room's Known values. Applicability only grows
with knowledge, because a guard's locals are existential, so the walk is a
route prefix of that query too. The returned route is a route of one query, so
C1 and T6.1 apply to it unchanged.

The [walks proof](../../proofs/affordance-planning/04-walks-proof.md) gives the
rooted plan T4.7's answer (T4.9) and the request's route its soundness (T4.10).
One obligation remains, with memory: a belief root must be coherent, as the
live world is (C-D1.3). Remembered slots replace live ones one functional slot
at a time, and a remembered containment must not close a cycle with the live
ones.

Completeness across rooms is not claimed: a route that needs a step between two
rooms, such as fetching a key before a door, is out of reach (below).

## Open decisions

- **The shape of memory.** Each actor stores its sightings: a remembered value
  per slot it saw, and persists them. The open choices are which slots it keeps,
  how much an actor keeps before it forgets, and how a sighting persists across
  thousands of actors.
- **Who keeps common knowledge.** Authored content, a slot the zone derives from
  components such as a store's kind, or both.

## Deferred

- **A reach step inside the planner.** "Reach room X" as one planner step whose
  guard is "a walk exists at the modeled node". It plans steps between rooms
  (key, door, room), and the pathfinder above serves it unchanged. It needs a
  reachability condition, which the predicate language cannot state, so it
  needs new D4 and relaxation (T4.8) work. It waits for content with such a
  puzzle.
- **Positions inside a room.** Grid cells and adjacency stay app state, like
  `Xyz`.

## Relation to the other docs

- [planner.md](planner.md): the search each room's plan runs.
- [execution.md](execution.md): the driver that runs the walk and the plan.
- [planning-manager.md](planning-manager.md): the budget a request charges.
- [drives.md](drives.md): goals that name no object, and knowledge as app
  policy.
- [preconditions.md](preconditions.md): knowledge as the bound on Known values.

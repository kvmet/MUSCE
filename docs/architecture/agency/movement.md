# Movement

> Status: proposed, not built. Today `go` is an ordinary planner schema, and the
> reference app's knowledge holds only the actor's room, so no route leaves the
> room.

A walk is found by graph search, not by planning. The planner plans what to do
in one room. A pathfinder finds the walk to that room, and the route the driver
runs is the walk followed by the plan.

## Why a walk is not planning

The [planner](planner.md)'s estimate treats `LocusOf` as free, so every exit
scores the same. A walk of N rooms would cost N steps of the horizon, and the
search would branch on every exit at every room without guidance. A search over
the room graph finds the same walk exactly, in time linear in rooms and exits.

## The walk prefix

A movement schema is an admitted schema with an effect `SetLocus(Actor, x)` for
an input `x`. The engine finds these by their effects, so it names no exit kind;
in the reference app, `go` is the only one.

The pathfinder searches outward from the actor's room. At each room it builds
the movement labels over the actor's knowledge at that room and tests each at
the modeled node, as [`Query::labels`](planner.md) does: input liveness, the
guards, and the exclusions. A locked exit fails its guard, so it is not an
edge. Each edge costs its label's weight from the app's `Weights`, and rooms are
visited in order of walk cost.

Each walk the pathfinder finds is a sequence of applicable labels, so it is a
route prefix (D4.3). Its end node is the modeled world with the actor in the
target room.

## Planning across rooms

One request plans room by room, nearest first:

1. Take the next room in order of walk cost. The actor's own room comes first,
   with an empty walk.
2. Plan from the walk's end node, with the actor's knowledge at that room as the
   Known values.
3. If the plan finds a route, return the walk followed by that route. Otherwise
   take the next room.

The search stops at the first room with a route. The result is the nearest room
where the goal can be met, not the cheapest route overall; this matches the
guided search, which returns its first route.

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
- The commit check compares each beat with its modeled transition, as it does
  for any beat.

## Specification

The route a request returns is a D4.3 route: the walk is a prefix of applicable
labels, and the plan after it is a route from the prefix's end node. C1 and T6.1
are stated over any returned route, so soundness needs no new proof. Two
obligations remain:

- D4.9 states the walk prefix and the room order as its entry point.
- T4.7 is stated for a search from the live world. It must be checked, or
  restated, for a search from a modeled node.

Completeness across rooms is not claimed: a route that needs a step between two
rooms, such as fetching a key before a door, is out of reach (below).

## Open decisions

- **What the actor knows about other rooms.** The pathfinder needs the exits and
  rooms; each room's plan needs that room's contents. Knowledge stays app
  policy, supplied per room (see [drives.md](drives.md#knowledge)). The choices
  for the reference app:
  - **The truth for every room.** Nothing to store, but an actor finds food it
    has never seen, which goes against ignorance as gameplay.
  - **Remembered rooms and entities.** An actor knows what it has perceived and
    the planner reads those entities' current truth, as it does in the actor's
    own room ([preconditions.md](preconditions.md#knowledge)). It is per-actor
    state that persists, so its shape is a persistence decision: a
    many-to-many known set across thousands of actors.
  - **The room graph as truth, contents remembered.** The actor can always walk;
    it can plan only for what it has seen.
- **How far the search goes.** A bound on walk cost set in app configuration,
  the request's meter, or both.
- **Where the walk's weights come from.** The app's `Weights`, the same source
  every other label's weight comes from, or unit weight per exit.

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

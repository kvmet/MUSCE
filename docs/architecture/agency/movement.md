# Movement

> Status: travel steps, the request, and belief roots are built
> (`musce_agency::plan::Request`, `Node::believe`) and specified (D4.12, D4.13,
> T4.9, T4.10, Lemma R), pending review. In the reference app a creature with
> a memory plans from it and goes to look for what it has lost; a creature
> without one plans from one flat rung: every room, every exit, and each room's
> direct contents. The truth rung and near and far rungs are proposed, not
> built. Common knowledge is app policy; the reference app keeps none.

A walk is found by graph search, not by planning. The planner plans steps; any
step may first walk to the room where it applies, and the walk and the step
together count one level of the horizon. The Known values come from what the
actor knows, in rungs: what it perceives first, then wider knowledge when that
finds no route.

## Why a walk is not planning

The [planner](planner.md)'s estimate treats `LocusOf` as free, so every exit
scores the same. A walk of N rooms would cost N steps of the horizon, and the
search would branch on every exit at every room without guidance. The graph search
expands the start and each newly reached room once.

## Walks and travel steps

A pure movement schema is an admitted schema with no results whose effects are
exactly `SetLocus(Actor, x)` and at most `SetRelation(Actor, containment, x)`,
for one input `x`. Such a step changes only where the actor stands and where
what it carries lies, which the estimate does not read, so a walk leaves the
estimate unchanged. A schema that moves the actor and does more is planned as an
ordinary step. The engine finds pure movement schemas by their effects, so it
names no exit kind; in the reference app, `go` is the only one.

The pathfinder searches outward from a node. At each room it builds the pure
movement labels over the query's Known values and tests each at the modeled
node, as [`Query::labels`](planner.md) does: input liveness, the guards, and the
exclusions. A locked exit fails its guard, so it is not an edge. Each edge costs
its label's weight from the app's `Weights`, read over the whole prefix, and
the lowest cost queued walk is tried first. With fixed edge costs, including
the reference app's unit weights, the first walk to a room is cheapest.
When earlier steps affect a later weight, a more expensive way into the room
could make the next move cheaper. Only the selected walk's exact cost is
guaranteed. The request's meter bounds the search.

At each node the search expands, a step can be:

- a step there, as in one room;
- a **travel step**: the selected walk to a room, then a step there. Its
  inputs are bound at the node with the actor's place free, and it is tried
  only in the rooms its guards place the actor in (its stations), or in every
  reached room when its guards name none;
- an **arrival**: a final walk alone, when the goal reads a locus, the
  actor's containment target or its link component. A walk cannot revisit
  a room, including the start. An arrival cannot start a fresh walk.

Each counts one level. Unbarring a door and then walking through it to
finish a trip takes two levels. Fetching a key, unlocking a
door, and taking what lies behind it takes three levels however far apart the
rooms are.

## Knowledge rungs

A request carries an ordered list of knowledge rungs, each a set of Known
values. The first query uses what the actor perceives; each later query adds
the next rung to everything before it, and runs only when every earlier query
finds no accepted route. The app supplies the rungs through its `KnowledgePolicy`, which
also gives what the actor perceives at each turn; the engine sees only the list.

The driver checks the goal against current perception at every turn. A wider
rung may supply a witness outside perception or a false belief. An empty
route there is skipped and the request tries the next rung.

The reference app builds one rung: a creature's memory when it keeps one
(below), else a flat rung of every room, every exit, and each room's direct
contents. Near and far knowledge is a choice of rungs, not of search: a
first rung of the rooms within a few exits and what lies in them, then a rung
of everything else. The flat rung waits for a map large enough to tell them
apart. The design for the reference app:

1. **Memory.** The rooms where the actor saw an entity that could serve the
   goal, and what it saw there. The query starts from that memory as belief
   (below).
2. **Common knowledge.** Places any actor would know, such as stores and
   landmarks. The app keeps it: a shared store of sightings with the same
   shape as one actor's memory, joined to the actor's own knowledge, and a
   faction's knowledge works the same way. Rungs and beliefs already carry it,
   so the engine needs nothing new.
3. **Truth.** The rooms that hold the goal's kind now, found through an
   app-registered index in [`musce_index`](../indexes.md). The index names the
   rooms, so the Known values stay one room's contents, not the world's.

The drive sets which rungs a goal may climb. A goal for a cucumber may climb to
truth: an actor that crosses districts to find one in stock is plausible.
A goal to find a player stops at memory, so an actor that never saw the player
has to go and look.

A memory rung holds rooms by relevance: a room enters it only when it holds a
remembered entity that some relevant grounding (D4.10.2) can bind. A room with
nothing relevant in memory stays out. The reference memory rung holds every
sighting and the whole map; relevance waits for a memory large enough to cost
planning.

Schemas are what every actor knows about how the world works, so they cost no
per-actor state: `buy`'s guards say what a seller must be. A fungible item the
actor never saw enters the route as the result of the step that produces it
(a `ResultRef`), not as a Known value.

## Memory as belief

The query on a memory rung starts from the actor's belief, not from the truth. A
rung carries beliefs, each a remembered slot such as "cucumber X is contained
in room N": a relation target or a stored component. Each replaces the live
value at that rung's root, in order, so the root is a modeled node over the
live world, as every later node of the search already is. The planner never
needs to know whether a memory is still true, because dispatch reads the
truth: a wrong memory costs a refused action.

The engine has no model of a wrong memory. The app keeps the actor's memory and
decides what a failed belief teaches. In the reference app, a magpie that
reaches the roost and does not see the bead it remembered there forgets where
the bead is: the bead leaves that memory rung. It still knows the bead exists,
but no rung it holds can place the bead. The next replan reads the app's
memory again, so the route only has to move the actor the right way; a drive
that persists picks the pursuit up again when perception shows the item.

The reference app's memory is a `Memory` component on a creature: a list of
sightings, each an entity and the place it was directly inside. A `remember`
system runs every tick before pursuit, so the replan after a refused action reads
the corrected memory. It records where the creature sees each shiny thing, the
only things the reference drives look for, so a creature or player passing
through does not rewrite the memory. It forgets a sighting in a place the
creature sees into (its room, itself, its nest) when the entity is not there,
and drops a sighting whose entity or place is dead or whose entity lost its
shine. The memory rung knows the map, the creature's nest, each remembered
entity and its place, and believes each entity is where it was last seen.

`Node::believe` keeps the root coherent. It refuses a belief whose entity or
target is dead, or whose target closes a cycle in an acyclic relation, such as
a bag remembered in a box that is now in the bag; the request skips these as
stale. It refuses liveness, the identity and link components, Controls, and
Focus, and the request reports those as a malformed belief. A belief about an
entity the actor perceives is skipped, because perception overrides memory.
Beliefs hold for their rung alone, so a later rung, such as the truth, plans
from the live world; the Known values still accumulate.

## Go and look

What a creature with a memory has not seen, or has forgotten the place of, it
finds only by going to look. Searching is game policy, not a planner feature:
the planner only walks to a room the drive names.

The magpie's seek drive fires when hoarding or admiring is over its threshold
and it is lost: its memory holds no shiny thing, or the manager reports its
hoard or admire goal abandoned because no route reaches the shiny things it
remembers. Hoarding and admiring stay quiet while it is lost, and its urgency is the stronger of the two wants, so the arbiter selects
the search. Its goal is to be in the room the magpie searched longest ago:
one it never searched first, then the earliest in its memory's search order,
ties to the lowest id. Entering a room makes it the most recently searched.
Once the magpie sees a shiny thing, the drive that wants it takes over. An
unreachable sighting stays in memory, so the magpie alternates: hoarding tries
the remembered things again, and the magpie searches again while no route
reaches them.

The target cannot change during a trip: passing through other rooms makes them
more recent than the target. A room no route reaches would hold the target
forever, so when the manager reports the search's goal abandoned
(`Manager::abandoned`), the drive marks that room searched and picks the next.

## Planning across rooms

One request runs one search per rung, starting with what the actor perceives:

1. Plan over the rung's Known values, added to every earlier rung's. Any step
   may walk first; the horizon counts levels.
2. Accept any route from perception and a nonempty route from a wider rung.
   Otherwise try the next rung.

The search returns its first route, as the guided search does: not the
cheapest route overall. The helpful labels of the estimate pick which step to
try first, and equal witnesses, such as two beads in different rooms, are tried
in order of walk cost. Every query charges the request's one meter, and the
[planning manager](planning-manager.md)'s per-tick budget charges the whole
request. A rung where the goal is out of reach costs its table and one
estimate, because the root is a dead end.

## Execution

The driver runs the route, walks included, one turn per tick, with no new
rules:

- Dispatch rechecks each `go` step at the live world.
- A refused action requests a replan from the app's current knowledge. A door
  locked after planning costs one refusal; the replan sees the lock and finds
  another way or unlocks the door, then goes through it.
- A guard refusal excludes nothing, so an item remembered in the wrong room is
  still taken where it really is, once some rung places it there.
- A remembered store found out of stock refuses `buy`. If the app's memory
  records the empty store, the replan on memory finds no other route and the
  request climbs a rung. If the memory never changes, the actor repeats the
  refusal each turn until the driver's replan cap ends the pursuit.
- On arrival the actor perceives the room's truth. If the remembered cucumber is
  gone, the replan after the refusal takes any cucumber that is there.
- The commit check compares each step's commit with its modeled transition, as
  it does for any step.

## Specification

[Walks](../../proofs/affordance-planning/04-walks.md) states this design
formally. D4.12 defines pure movement labels and walks. D4.13 defines travel
steps, arrival, and the request. A request counts levels. Execution
counts each action in the expanded route, including each move. The
[T6.1 travel corollary](../../proofs/affordance-planning/06-composition-proof.md#t61-travel-corollary)
covers the executed prefix at its own cost.

The [walks proof](../../proofs/affordance-planning/04-walks-proof.md) gives the
search T4.7's soundness and completeness over routes of at most `H` levels
(T4.9) and the request's route its soundness (T4.10). Lemma R makes each
belief root a coherent observation (C-D1.3), as the live world is, so both
hold from it.

## Memory decisions

- **What memory keeps.** The reference memory keeps where each shiny thing was
  last seen, with no cap: it shrinks only when the creature forgets or an entity
  dies. Any write puts the whole creature in the next save, so the memory, the
  needs, and the incumbent are written only when they change. A cap waits
  for content with many memory-keeping creatures, or a save-size bench at that
  scale. It needs no "seen at" tick: `sightings` is already ordered from least
  to most recently seen, so a cap drops from the front. A saved tick would also
  misorder sightings across a reboot, because the sim tick restarts at 0.
- **Remembered components.** A remembered entity with no other belief reads its
  true components, which is wrong only for a component that changes, such as a
  lock. Memory of a lock waits for a gameplay affordance that locks or unlocks
  an exit. Until then only a builder changes `Locked`, and dispatch reads the
  live lock, so no plan goes through a locked exit.
- **Where to look.** The room searched longest ago. The item's last place is no
  better: a creature forgets a sighting only when it looks there and the item is
  gone, so that place is the one memory knows is empty. The nearest unsearched
  room waits for a map where near and far rooms differ; in the seed both rules
  pick the same room from every start.

## Deferred

- **Door guidance.** The estimate reads no locus, so it gives no pull toward
  the door that blocks a walk; unbarring is found by search, not guidance. For
  the same reason a step whose guard the actor can never meet, and which is
  cheaper in the relaxation than one that applies, becomes the only helpful
  label. The reference vocabulary has no unlock step, so a locked exit is a
  wall to planning. An addition when a synthetic bench of locked doors, each
  with a key to fetch, shows that search costly, or when content shows that
  cheaper dead step.
- **A walk cache.** Each expansion that tries a travel step computes its walks
  once. In the magpie's fetch at 40 items, two walk searches cost 532 of the
  11,178 units, so a cache saves at most 5%. It waits for a measurement that
  shows walks dominate.
- **Positions inside a room.** Grid cells and adjacency stay app state, like
  `Xyz`.

## Relation to the other docs

- [planner.md](planner.md): the search each query runs.
- [execution.md](execution.md): the driver that runs the route, walks included.
- [planning-manager.md](planning-manager.md): the budget a request charges.
- [drives.md](drives.md): goals that name no object, and knowledge as app
  policy.
- [preconditions.md](preconditions.md): knowledge as the bound on Known values.

# The Planning Manager

> Status: built (`musce_agency::manager`). The reference app's magpie and
> mouse pursue through it (`musce_ref/src/agency.rs`).

The planning manager decides when an actor replans and where that planning runs.
Its measure is the total planning work the server does per second, summed over
every actor. The cost of one replan matters only through that sum.

## The load is continuous

Planning never stops. Thousands of actors each replan at least once every 10 s
and at most once every 200 ms. One room can hold 40 characters before its items
are counted, and every character an actor perceives is a Known value for every
input. The guided planner's cost grows with Known values (see
[benchmarks.md](../benchmarks.md)): about 0.66 ms per replan at 40 items over
the reference vocabulary. At 1 ms per replan, 1,000 actors replanning once per 10 s
already spend 0.1 s of compute every second.

Total work is replans per second times work per replan. The manager owns the
first factor. [Relevance](#follow-on-engine-side-relevance) owns the second.

## When an actor replans

An actor replans only when its route can no longer be trusted or its goal
changed. Each case below is a request to the manager:

- **A new goal.** The [arbiter](arbiter.md) selected a different goal: a
  challenger cleared the hysteresis band, or the incumbent retired. A goal of
  lower priority than the incumbent does not displace it, so it causes no
  replan. Goal tracking is therefore the main control on planning load. The app
  passes the arbiter's choice to `Manager::pursue` each time its drives run.
  The same goal changes
  nothing; a new goal, a goal with no pursuit, or a goal whose pursuit stopped
  starts a fresh pursuit.
- **A failed turn.** The [driver](execution.md) replans on a block or refusal, on
  a step with no modeled successor at the live world, and on an excluded result.
  A Layer 0 mismatch stops the pursuit. X1 checks the remaining labels by replay.
- **An app trigger.** The app asks for a replan when its own policy says the
  route is stale, for example when another character interacts with the actor.
  The trigger is a call, so the engine names no trigger kinds.
- **The staleness interval.** An actor replans once the interval has passed
  since its last planning run. The interval is app configuration, likely 10 to
  60 s. It catches a better route that new knowledge opened, because no failure
  ever reports one, and it retries an actor whose last request found no route. A
  staleness replan forgets the actions a handler refused before, so it may
  retry one; a replan after a failed turn keeps them.

An already true goal needs no request: the driver completes it before planning.

## Scheduling

Requests wait in a queue, served first in, first out. Each tick the manager
spends a work budget across the queue, counted in meter units, which track time
within 2x. The budget is a fixed number of units, set in app configuration. A
request that overruns the rest of a tick's budget finishes, and the overrun
comes out of the next ticks' budgets, so the budget is the average planning work
per tick. The per-request meter stays as the runaway cutoff for one pathological
request. Planning load is set by the per-tick budget instead.

An actor holds at most one queued request. A new request for the same actor
replaces the older one but keeps the older one's place, so a burst of triggers
costs one replan and no actor starves.

## X1 limits and reports

[Manager::pursue_x1](../../../musce_agency/src/manager.rs) takes an actor,
an optional connection and an owned [request](../../../musce_agency/src/plan/x1/pursuit.rs).
The same active goal and principal keep the request, refusals and retry
count. Named input order does not matter. Duplicate names remain invalid
and formula order matters. Release the pursuit before replacing just the
policy. A new route starts at occurrence zero with an empty store. Search
freezes Known inputs for that route and applies beliefs to the search root only.

`Policy::witnesses` supplies the goal domain. Search and replay use it for
guards by default. For a `Perform` request, set `Inputs::perform_guards`
to choose a separate guard domain, such as `Some(WitnessDomain::Live)`
with a perception-limited constraint. Replay refreshes both domains,
result filters and exclusions. Dispatch always checks guards over live
witnesses and tests the constraint under the current goal policy.

[Both drivers](execution.md#x1-pursuit) share one queue. An X1 search
charges preparation, search and improvement to the tick budget and debt.
Each actor gets a fresh `cutoff` for dispatch each turn. Replay spends
at most the smaller of the unused units and the request's replay limit.
Each phase pays before calling a policy or copying a refusal and its inputs.
The app owns the work inside each callback. A queued refresh keeps the
current predictions until planning starts. A terminal error drops them.
Resolution, promise checks, publication, live achievement and comparison
run outside those budgets.

`Manager::x1_updates` holds the current tick's reports in order. A commit
and a replacement plan can both appear. A plan reports its predicted
cost and search stop reason. A commit reports its actual step, frontier
and continuation. Achievement removes the pursuit and any queued request.
An error stops the pursuit. No route, exhaustion and the retry limit
remain distinct. Idle state goals still get checked.

## While a request waits

What the actor does while its request waits depends on the request:

- **A staleness or app-trigger request.** The actor keeps running its old
  route. The route may be stale, which is safe (below).
- **A new goal.** The actor idles. Its old route serves the old goal.
- **A failed turn.** The actor idles. It has no route left to run.

## A tick

`Manager::run` takes the manager out of the world's resource store, runs one
tick, and puts it back:

1. Drop closed principals. Check idle X1 state goals, including those
   of destroyed actors, before dropping destroyed actors.
2. Request a staleness replan for each actor whose interval has passed.
3. Run one turn for each actor with a route that did not act through command
   dispatch this tick. A turn's dispatch, perform, and
   commit check run back to back, because the check reads the world as dispatch
   saw it.
4. Plan the queued requests, oldest first, within the tick's budget. A route
   planned this tick runs from the next.

The app pursues, replans, and releases through `Manager::scoped`, which puts
the manager back when its closure returns. `Manager::abandoned` gives the goal
of an actor whose last request found no route, so a drive can give that goal up
instead of waiting on the staleness retry. `Exhausted` and `ReplanLimit`
wait for another request and never count as evidence of an unreachable
goal. A live block drops the tail for the next turn. A stale or excluded
step queues a new request immediately. `Manager::pursue_as` starts a pursuit
under a principal connection: each turn and request reads that connection's
verdict from the session floor, and `Manager::principals` lists these pursuits
([goal commands](goal-commands.md)). The app passes the default verdict, the
weights and a `KnowledgePolicy` for Layer 0. A Layer 0 turn reads only
what the actor perceives. A request also reads the knowledge rungs
([movement](movement.md)). X1 uses the policy in the owned request.
The manager boxes both drivers so each entry in the actor map holds only
a pointer to the selected driver alongside the pursuit state. Drivers live
in memory only. After a reboot the app's next drive tick starts a fresh
pursuit for each persisted goal.

## Where planning runs

Planning runs on the sim thread, inside the per-tick budget. The sim thread
stays the only writer of the [world](../concurrency.md), and the planner reads
the live world, so no copy is made.

The driver's two halves are separate: `Driver::turn` runs the route and never
plans, and `Driver::plan` replaces the route. The manager calls `Driver::plan`
for each request, and the app systems never call the planner.

At 0.66 ms per replan at 40 items, 1,000 actors replanning once per 10 s spend
0.07 s of compute every second, which fits in one core's spare tick time. The
worst case, every actor replanning every 200 ms, would spend 3.3 s every
second. If measured load gets near that, planning moves to a worker. The queue,
the budget, and `Driver::plan` stay the same.

Each turn also costs a commit check outside the planning budget. Layer 0
reads the slots touched by the commit or a candidate successor and checks
new entities ([execution.md](execution.md#checking-a-commit)). See the
[benchmarks](../benchmarks.md) for turn costs.

## Why a stale route is safe

A route kept while a replan waits, or planned a tick before it runs, may be
stale. The driver checks each step before continuing.

- Dispatch rechecks each step at the live world: input liveness, the gate, and
  the guards.
- Layer 0 compares the commit with the modeled transition from the live world.
  X1 verifies active promises and checks the chosen child before retaining a tail.
- A blocked, stale or excluded step discards the tail. A handler refusal also
  excludes the action.

## Deferred

- **World changes as requests.** Today only the cases above request a replan.
  The [write journal](../world-queries-and-mutation.md#the-write-journal) could
  name the changed slots a route reads, so a change to one of them requests a
  replan.
- **Priority order.** A queue ordered by request kind, with aging, if measured
  latency for failed turns calls for it.
- **A budget that follows the tick's spare time.**
- **The worker.** The world and the registry are `Sync`, so a tick's queued
  requests can run on scoped threads over the live `&World` while the sim thread
  waits, with no copy; this needs `Weights: Sync`. Planning that overlaps the
  sim thread's writes needs a copy instead: a room-scoped `World`, or a read
  interface the planner takes in place of `&World`, which the action layer's
  evaluation would read through.

## Follow-on: engine-side relevance

> Status: built (`plan/estimate/relevant.rs`, `plan/estimate/prefix.rs`); the
> specification and proof are reviewed
> ([D4.10.2](../../proofs/affordance-planning/04-estimators.md),
> [T4.8](../../proofs/affordance-planning/04-relevance-proof.md)).

The second factor of planning load is work per replan. Three parts of a replan
grow as K to each schema's arity: the [delete relaxation](planner.md)'s table,
each node's cost rounds, which visit every grounding, and each expansion's
label enumeration, which tests every tuple. Over the full table, at 40 items,
they take 49,331, 11,030, and 28,331 of the replan's 104,978 units, and only 82
of the table's 6,806 groundings can affect the goal. With both cuts below, the
replan costs 5,668 units (0.62 ms).

Two cuts remove that growth, and both are needed:

- **Relevant groundings.** The table grounds backward from the goal: only the
  groundings whose effects give a goal atom, or a need of such a grounding. An
  effect's subject and target terms pin the slots they read, and `*` stays in
  each pinned slot, so every atom a result term may give is kept. The table then
  grows with the goal's reach, not with K to the arity.
- **Rejection by prefix.** The search binds a label's slots one at a time, and a
  guard condition that fails on a partial tuple rejects every completion
  without enumerating it.

Neither changes an answer: the estimator's four answers equal those of the full
table, so the search returns the same route, and T4.7 holds unchanged. Skipping applicable labels outside the relevant set is not a cut the
engine makes: locus reads are free in the relaxation, so a move between rooms
gives no relevant atom and is still the only route to food in another room.

A schema whose goal-relevant effect writes the actor or a constant, such as
`eat`, still grounds every tuple, so a binary one stays K squared.

## Relation to the other docs

- [arbiter.md](arbiter.md): the incumbent goal, whose changes are the main
  source of requests.
- [execution.md](execution.md): the driver, its replans, and the commit check.
- [planner.md](planner.md): the queries each request runs.
- [../concurrency.md](../concurrency.md): the single sim thread.
- [../benchmarks.md](../benchmarks.md): the measured cost per replan.

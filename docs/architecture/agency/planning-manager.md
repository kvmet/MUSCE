# The Planning Manager

> Status: proposed, not built. Today each app system plans and runs a whole
> pursuit synchronously on the sim thread, inside one call, under a per-replan
> meter budget.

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

- **A new commitment.** The [arbiter](arbiter.md) committed to a different goal:
  a challenger cleared the hysteresis band, or the incumbent retired. A goal of
  lower priority than the commitment does not displace it, so it causes no
  replan. Goal tracking is therefore the main control on planning load.
- **A failed beat.** The [driver](execution.md) already replans on a refusal, on
  a beat with no modeled successor at the live world, and on an excluded result.
  A mismatch stops the pursuit and is not a request.
- **An app trigger.** The app asks for a replan when its own policy says the
  route is stale, for example when another character interacts with the actor.
  The trigger is a call, so the engine names no trigger kinds.
- **The staleness interval.** A route older than the interval replans. The
  interval is app configuration, likely 10 to 60 s. It catches a better route
  that new knowledge opened, because no failure ever reports one.

An already true goal needs no request: the driver completes it before planning.

## Scheduling

Requests wait in a queue. Each tick the manager spends a work budget across the
queue, counted in meter units, which track time within 2x. The per-plan meter
stays as the runaway cutoff for one pathological query. Planning load is set by
the per-tick budget instead.

An actor holds at most one queued request. A new request for the same actor
replaces the older one, so a burst of triggers costs one replan.

## Where planning runs

Planning runs on a worker, not on the sim thread. The sim thread stays the only
writer of the [world](../concurrency.md). The worker plans over a copy of the
state its queries read: the room around the requesting actors. All queued
requests in one room in one tick share one copy, so a copy costs time
proportional to the room, not the world.

The worker hands each finished route back to the sim thread, and the actor's
driver runs it from the next tick.

## Why a stale route is safe

A route planned over a copy may be stale by the time it runs. That costs at most
one refused beat, never a wrong commit:

- Dispatch rechecks each beat at the live world: input liveness, the gate, and
  the guards.
- The commit check compares each commit with the modeled transition from the
  live world at dispatch, not from the copy.
- A refusal excludes the grounding and requests a replan, as it does today.

## Open decisions

- The copy's shape: a room-scoped `World`, or a read interface the planner takes
  in place of `&World`. Both keep each `EntityId`.
- Whether world changes request replans, and which ones. A change journal could
  name the slots a route reads; see the [performance track](README.md#deferred).
- The queue's priority order, and how a low-urgency actor avoids starving.
- Whether an actor keeps running its old route while its replan waits.
- The per-tick budget's size, and whether it follows the tick's spare time.
- How the driver accepts a route it did not plan itself.

## Follow-on: engine-side relevance

> Status: built (`plan/estimate/relevant.rs`, `plan/estimate/prefix.rs`); the
> specification and proof are written, pending review
> ([D4.10.2](../../proofs/affordance-planning/04-estimators.md),
> [T4.8](../../proofs/affordance-planning/04-relevance-proof.md)).

The second factor of planning load is work per replan. Three parts of a replan
grow as K to each schema's arity: the [delete relaxation](planner.md)'s table,
each node's cost rounds, which visit every grounding, and each expansion's
label enumeration, which tests every tuple. Over the full table, at 40 items,
they take 49,331, 11,030, and 28,331 of the replan's 104,978 units, and only 82
of the table's 6,806 groundings can affect the goal. With both cuts below, the
replan costs 6,490 units (0.66 ms).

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

- [arbiter.md](arbiter.md): the commitment whose changes are the main request.
- [execution.md](execution.md): the driver, its replans, and the commit check.
- [planner.md](planner.md): the query each request runs.
- [../concurrency.md](../concurrency.md): the single sim thread.
- [../benchmarks.md](../benchmarks.md): the measured cost per replan.

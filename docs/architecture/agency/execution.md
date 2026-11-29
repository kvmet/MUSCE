# Execution and Replanning

> Status: **canonical pursuit state machine built.** It owns no world or registry
> borrow, yields one grounded canonical action at a time, binds each committed
> result for the later steps that use it, detects a goal reached ahead of a
> conservative plan tail, classifies each perform result, excludes refused
> groundings, replans from live state, and stops on a perform error or a goal it
> cannot decide. Each replan is one bounded [planner](planner.md) query.
> Cross-tick scheduling and the post-commit support test remain unbuilt.

The driver is the executing half of agency. Given a committed goal, it asks the
planner for a transient plan, runs its steps through the app's shared affordance
implementation, and replans when a contested step fails or live state invalidates
the remaining plan. A perform error stops the pursuit instead.

## Planning a beat

When the plan tail is empty and the goal is false, `Driver::next` builds one
`Query` and calls `Query::plan`. The caller's `known` list is the Known values
of every Entity input of every schema and the witness domain
(`LiveKnown(known)`) of the goal and of every guard, so a guard local such as
`same_locus`'s shared locus needs its witness in `known`. The query plans
Deterministic and Contested schemas, checks gates against the verdict the caller
performs with, excludes every grounding refused so far, and spends at most the
`horizon` and `budget` given to `Driver::new`.

| Plan result | Driver |
|---|---|
| a route | its steps' `PlannedAction`s become the plan tail, with an empty result store |
| no route, or the budget runs out | `Progress::Abandoned` |
| `PlanError` | `Progress::PlanError`; the next `next` returns `Progress::Failed` |

The planner admits no gauge vocabulary, so a gauge goal is
`PlanError::InvalidGoal`.

## Grounded beats

The plan tail holds the route's `PlannedAction`s. Each input is a Known entity or
a reference to a result an earlier step of the same route declares:

```rust
enum PlanArgument {
    Known(EntityId),
    ResultRef { step: StepId, result: ParameterId },
}
```

When a step commits, the driver binds each of its declared results from the
actual outcome into the route's store (`Bindings`). Before a step runs, the
driver resolves each reference through the store, so a later step takes the
entity the earlier step actually created, which need not be the one the planner
modeled. The resolved `GroundAction` is the beat:

| Resolution | Driver |
|---|---|
| every input resolves, action not excluded | yields `Next::Action` |
| a reference has no binding | `Progress::PlanError(MissingBinding)`; the next `next` returns `Progress::Failed` |
| the resolved action is excluded | not performed; drops the tail and replans |

`perform` then validates the inputs against the signature, and a missing or
destroyed entity blocks the beat before gate or guard evaluation; execution
performs no grammar interpretation or entity name resolution.

The caller passes the perform result to `Driver::record` unchanged, so the
classification lives in one place:

| Perform result | Driver |
|---|---|
| `Ok(Committed(_))` | binds the step's results and keeps the plan tail |
| `Ok(Committed(_))` whose results do not fit the schema | binds nothing; the next `next` returns `Progress::Failed` |
| `Ok(Refused(_))`: dead actor or input, gate, guard, contested resolution | excludes the exact grounding, drops the tail, replans |
| `Err(PerformError)` | drops the tail without exclusion; the next `next` returns `Progress::Failed` |

A deterministic refusal or a handler's reported commit failure after live
inputs, an admitting gate, and true guards is a `PerformError`, never a refusal.
An error says nothing about whether the grounding applies, so it excludes
nothing.

## Replan on a refusal

The planner is a proposer. A symbolic plan may be invalidated by:

- another actor changing the world;
- a grounded entity input being destroyed before its beat;
- a stochastic or contested outcome;
- stale or incomplete beliefs.

The planner and structural executor share relation invariants such as acyclicity.
An opaque execution-only rule is permitted only on an `Opaque` affordance, which
never plans.

On a refusal, the driver:

1. records the exact grounded step in an exclusion set;
2. reads the current live world;
3. asks the planner for another route to the same goal;
4. executes the replacement plan or abandons the pursuit.

An exclusion key is:

```text
(affordance id, actor, resolved typed input values)
```

The failed grounding is not proposed again during that pursuit. Another grounding
of the same affordance remains available.

Committed earlier steps are not rolled back. Their effects are already part of
world truth, so the replacement plan begins from the partial result.

## Termination

Each refusal adds a distinct resolved input grounding to the exclusion
set. Known values are finite and knowledge-scoped, and each replan is bounded by
its horizon and budget. `MAX_REPLANS` provides an outer bound.

The driver therefore reports:

```text
Progress = Achieved | Abandoned | Failed | GoalError(GoalError)
         | PlanError(PlanError)
```

Before each beat the driver checks the goal with `evaluate_goal`: it validates the
whole goal with the check registration runs on guards, then evaluates it with its
Entity locals ranging over the live known entities. An already-satisfied goal
produces an empty plan and `Achieved`. Exhausting every route produces
`Abandoned`. A perform error produces `Failed`. A goal that fails validation or a
read produces `GoalError`, never a false goal. A failed pursuit stays failed: every
later beat request returns `Failed`.

## Tick integration

The logical driver is independent of scheduling. An app may:

- run a short plan to completion in one scheduled turn;
- execute one beat per tick;
- budget several beats per actor;
- interleave actors round-robin.

With a concrete interleaved-actor consumer, one-beat-per-tick execution can retain
the committed goal, remaining plan, and exclusions as app-owned runtime state.
Persisting that pursuit is a separate decision requiring a restart-continuity
consumer. Retained pursuit state stays separate from scripted `Steps`. Before
each beat, the driver revalidates action inputs and guards against the live world.

## Gauge steps

After a committed `ShiftGauge` affordance, execution re-reads the gauge:

- movement to a different registered region in the advertised direction validates
  the effect;
- reaching the goal may finish the pursuit;
- the same region or opposite movement is a contract violation;
- partial movement permits another planned application within bounds.

The region movement must be strict. The driver never assumes a raw numeric
magnitude from `GaugeDirection`; the finite registered region order bounds
progress.

## Duration

Duration is represented by state and repeated beats, not by an effect scheduled to
become true later. A long activity establishes a categorical marker such as
`Sleeping` or `Cooking`; a system or repeated affordance performs one guaranteed
per-beat change; only a beat that guarantees crossing a qualitative region may
advertise `ShiftGauge`. A completion reaction removes the marker or establishes the
final categorical state at its modeled threshold. Every planner-visible effect
therefore describes the immediate successful commit.

## API shape

```rust
let mut pursuit = Driver::new(actor, goal, horizon, budget);
loop {
    let known = app_knowledge(world, actor);
    match pursuit.next(registry, &verdict, &weights, &known, world) {
        Next::Action(action) => {
            let result = perform_through_context(action);
            pursuit.record(&result);
        }
        Next::Complete(progress) => break progress,
    }
}
```

The caller owns scheduling and execution authority. The generic pursuit sees the
canonical registry and world only while proposing a beat; it never receives an
app handler callback or a narration override. Knowledge candidates are supplied
for each `next` decision rather than stored in the pursuit, so a replan observes
the app's current perception policy after movement or intervening world changes.

## Falsifiability

Tests must prove:

- a generated plan commits through real affordance implementations;
- an already-true goal executes zero beats;
- a stale or destroyed entity input invalidates a beat and replans without being
  reported as deterministic contract drift;
- a contested failed grounding is not retried during the pursuit;
- another grounding of the same affordance may recover;
- replanning observes effects committed before the contested failure;
- an unreachable goal terminates as `Abandoned`;
- a perform error stops the pursuit as `Failed` without excluding the grounding
  or attempting another;
- deterministic applicable steps commit and bind well-typed results;
- a later step takes the live created result, even when it differs from the
  modeled one;
- a result that resolves to an excluded action is never performed;
- gauge effects cross a qualitative region strictly in their advertised direction.

## Relation to the other docs

- [planner.md](planner.md): the proposer and its exclusion-aware search.
- [affordances.md](affordances.md): concrete grounded implementations.
- [../affordance-contracts.md](../affordance-contracts.md): deterministic and
  contested execution guarantees.
- [arbiter.md](arbiter.md): committed goal selection above the driver.
- [../actions.md](../actions.md): structural commit-time authority.

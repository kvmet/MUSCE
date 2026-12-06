# Execution and Replanning

> Status: **canonical pursuit state machine built.** It owns no world or registry
> borrow, yields one grounded canonical action at a time, checks each commit
> against the step's modeled successors, binds each committed result for the
> later steps that use it, detects a goal reached ahead of a conservative plan
> tail, classifies each perform result, excludes groundings a handler refused,
> replans from live state, and stops on a perform error, a mismatch, or a goal it cannot
> decide. Each replan is one bounded [planner](planner.md) query. The
> [planning manager](planning-manager.md) holds drivers across ticks and runs
> one beat per tick. The support check reads only the slots the commit wrote
> (see [Checking a commit](#checking-a-commit)).

The driver is the executing half of agency. Given a committed goal, it asks the
planner for a transient plan, runs its steps through the app's shared affordance
implementation, and replans when a contested step fails or live state invalidates
the remaining plan. A perform error stops the pursuit instead.

## Planning a beat

When the plan tail is empty and the goal is false, `Driver::next` builds one
`Request` and calls `Request::plan` with the caller's `Knowledge`. Its `here`
list, what the actor perceives, is the Known values of every Entity input of
every schema and the witness domain (`LiveKnown(here)`) of the goal and of
every guard, so a guard local such as `same_locus`'s shared locus needs its
witness in `here`, and so does any goal the actor can bring about. Any step may
walk to the room where it applies; when the plan over `here` finds no route,
the request plans again over each knowledge rung added to `here`
([movement](movement.md)). The query plans
Deterministic and Contested schemas, checks gates against the verdict the caller
performs with, excludes every grounding a handler refused so far, and spends at most the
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
| the action has no modeled successor at the live world | not performed; drops the tail and replans |

`perform` then validates the inputs against the signature, and a missing or
destroyed entity blocks the beat before gate or guard evaluation; execution
performs no grammar interpretation or entity name resolution.

The caller passes the perform result to `Driver::record` unchanged, with the
world right after the commit, so the classification lives in one place:

| Perform result | Driver |
|---|---|
| `Ok(Committed(_))` matching a modeled successor | binds the step's results and keeps the plan tail |
| `Ok(Committed(_))` matching none | binds nothing; `Progress::Mismatch(step)`, then `Progress::Failed` |
| `Ok(Refused(_))`: dead actor or input, gate, guard | drops the tail, replans |
| `Ok(Refused(Resolution))`: a contested handler declined | excludes the exact grounding, drops the tail, replans |
| `Err(PerformError)` | drops the tail without exclusion; the next `next` returns `Progress::Failed` |

A deterministic refusal or a handler's reported commit failure after live
inputs, an admitting gate, and true guards is a `PerformError`, never a refusal.
An error says nothing about whether the grounding applies, so it excludes
nothing.

Only a handler's refusal excludes. The planner reads liveness, the gate against
the same verdict, and every guard, and each reads true under the actor's
knowledge only if it reads true in the live world. So any other refusal means
the actor's picture was wrong: a belief, or a world that changed after the
plan. A replan from the app's current knowledge either avoids the step or, once
the cause is fixed, takes the same grounding again. A handler's reason is
invisible to the planner, which would propose the grounding again.

## Checking a commit

At dispatch, the driver computes the step's successors from the live world, the
same successors the planner expands, and keeps a `Baseline` (the world's
[write journal](../world-queries-and-mutation.md#the-write-journal) position)
plus each successor's results and `Expected` writes. `record` then requires the
committed world to agree with one successor:

1. the actual results equal the successor's modeled results;
2. every registered relation target, stored component, and liveness read equals
   the dispatch-time world with the successor's writes applied;
3. the frontier equals the successor's frontier.

Locus and the identity and relation-link components are functions of those
reads, so they agree whenever the primitive reads do. A step with several
successors (an unpinned relation target) is supported by any one of them.

The witness node of each step is the live world at its dispatch: D5.3's
witness, the previous step's supported successor rebased onto the world the
step reads. When another actor commits between beats, the check still asks
whether this step's commit is a modeled transition from the world it started
in, so other actors' work never invalidates a pursuit. A step with no successor
at its witness is `Stale` (D5.6): the driver does not perform it, clears the
plan tail, and replans. The commit interval (dispatch, handler, `record`) admits no other
commit, so a mismatch always means the handler committed something its
declared effects do not describe. The driver therefore stops instead of
replanning, which would run the broken handler again.

`StateRegistry::supporting` reads condition 2 from the journal. A slot the
commit did not write, and no successor writes, holds its dispatch-time value on
both sides, so the check reads only three kinds of slot: those the journal
touched since the baseline, those a successor writes, and every slot of an
entity born in the commit. A touched slot's dispatch-time value is its first
journaled old value; an untouched slot's is its current value. The cost is
linear in the commit's writes, not in the world. A full-world scan of the same
condition stays as the test reference, and a differential test over random
mutation sequences, cascades included, holds the two equal.

The baseline is valid only until the journal's next per-tick clear, so a
step's dispatch and `record` run in the same tick.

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

1. records the exact grounded step in an exclusion set, if a handler refused it;
2. reads the current live world and the app's current knowledge;
3. asks the planner for another route to the same goal;
4. executes the replacement plan or abandons the pursuit.

An exclusion key is:

```text
(affordance id, actor, resolved typed input values)
```

A grounding a handler refused is not proposed again during that pursuit. Another
grounding of the same affordance remains available.

The engine has no model of a wrong belief. The app's knowledge policy decides
what the actor believes after a refusal; the manager asks it again at each
replan. A belief the app never corrects repeats the refusal until the replan
cap ends the pursuit.

Committed earlier steps are not rolled back. Their effects are already part of
world truth, so the replacement plan begins from the partial result.

## Termination

Each handler refusal adds a distinct resolved input grounding to the exclusion
set. Known values are finite and knowledge-scoped, and each replan is bounded by
its horizon and budget. `MAX_REPLANS` (64) bounds the rest: a refusal that
excludes nothing, and a step with no successor at the live world. `Driver::refresh`
clears the exclusions and the replan count; the planning manager calls it only
for a staleness replan, so each refresh starts a new bounded run.

The driver therefore reports:

```text
Progress = Achieved | Abandoned | Failed | GoalError(GoalError)
         | PlanError(PlanError) | Mismatch(StepId)
```

Before each beat the driver checks the goal with `evaluate_goal`: it validates the
whole goal with the check registration runs on guards, then evaluates it with its
Entity locals ranging over the live known entities. An already-satisfied goal
produces an empty plan and `Achieved`. Exhausting every route produces
`Abandoned`. A perform error produces `Failed`. A goal that fails validation or a
read produces `GoalError`, never a false goal. A failed pursuit stays failed: every
later beat request returns `Failed`.

## Tick integration

The logical driver is independent of scheduling. `Driver::next` plans whenever
the pursuit has no route, so a loop over it runs a short pursuit in one call.
`Driver::beat` and `Driver::plan` are its two halves, for a scheduler that
plans on its own budget. The [planning manager](planning-manager.md) is that
scheduler: it holds each actor's driver across ticks, runs one beat per actor
per tick, and plans queued requests within a per-tick budget.

A beat's request, perform, and `record` run back to back. The commit check
reads the world as dispatch saw it, so a commit between them reads as a
mismatch. Drivers live in memory only; persisting a pursuit is a separate
decision requiring a restart-continuity consumer. Retained pursuit state stays
separate from scripted `Steps`. Before each beat, the driver revalidates action
inputs and guards against the live world.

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

A short pursuit in one call:

```rust
let mut pursuit = Driver::new(actor, goal, horizon, budget);
loop {
    let known = app_knowledge(world, actor);
    match pursuit.next(registry, &verdict, &weights, &known, world) {
        Next::Action(action) => {
            let result = perform_through_context(action);
            pursuit.record(registry, world, &result);
        }
        Next::Complete(progress) => break progress,
    }
}
```

A scheduler splits each `next` into `beat`, which returns `None` when the
pursuit needs a plan, and `plan`, which charges the meter the scheduler passes.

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
- a guard-refused grounding commits once its cause is fixed, and a belief the
  app never corrects ends the pursuit at the replan cap;
- another grounding of the same affordance may recover;
- replanning observes effects committed before the contested failure;
- an unreachable goal terminates as `Abandoned`;
- a perform error stops the pursuit as `Failed` without excluding the grounding
  or attempting another;
- deterministic applicable steps commit and bind well-typed results;
- a later step takes the live created result, even when it differs from the
  modeled one;
- a result that resolves to an excluded action is never performed;
- a commit outside the step's modeled successors stops the pursuit as a
  mismatch, and a commit matching any one successor is supported;
- another actor's commit between beats leaves the next step supported;
- gauge effects cross a qualitative region strictly in their advertised direction.

## Relation to the other docs

- [planner.md](planner.md): the proposer and its exclusion-aware search.
- [affordances.md](affordances.md): concrete grounded implementations.
- [../affordance-contracts.md](../affordance-contracts.md): deterministic and
  contested execution guarantees.
- [arbiter.md](arbiter.md): committed goal selection above the driver.
- [../actions.md](../actions.md): structural commit-time authority.

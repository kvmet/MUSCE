# Execution and Replanning

> Status: **canonical pursuit state machine built.** It owns no world or registry
> borrow, yields one canonical action at a time, checks each commit against the
> step's modeled successors, binds each committed result for the later steps
> that use it, detects a goal reached ahead of a conservative route tail,
> classifies each perform result, excludes actions a handler refused, replans
> from live state, and stops on a perform error, a mismatch, or a goal it cannot
> decide. Each replan is one bounded [planner](planner.md) request. The
> [planning manager](planning-manager.md) holds drivers across ticks and runs
> one turn per tick. The support check reads only the slots the commit wrote
> (see [Checking a commit](#checking-a-commit)).
> [X1 Section 3](../../proofs/affordance-planning/x1-03-execution.md) has
> [owned predictions](planner.md#retaining-predictions). The driver still uses Layer 0. Action goals and
> conditional exclusions are available in [X1 search](planner.md#layer-1-query).
> [Fixed-label replay](planner.md#revalidating-a-fixed-sequence) is available separately.

The driver is the executing half of agency. Given the goal an actor pursues, it
asks the planner for a transient route, runs its steps through the app's shared
affordance implementation, and replans when a contested step fails or live state
invalidates the rest of the route. A perform error stops the pursuit instead.

## Planning a route

When the route tail is empty and the goal is false, `Driver::next` builds one
`Request` and calls `Request::plan` with the caller's `Knowledge`. Its `here`
list supplies the first query's Entity inputs and witnesses for guards and
the goal. If the query finds no route, the request widens the set one
[rung](movement.md) at a time. Each query plans Deterministic and Contested
schemas, checks gates with the caller's verdict and excludes actions a handler
refused. The horizon bounds levels per query. All queries share one budget.

| Request result | Driver |
|---|---|
| a route | its steps' `PlannedAction`s become the route tail, with an empty result store |
| no accepted route after complete search | `Progress::Abandoned` |
| search budget spent | `Progress::Exhausted` |
| request limit reached | `Progress::ReplanLimit` |
| `PlanError` | `Progress::PlanError`; the next `next` returns `Progress::Failed` |

The driver's Layer 0 planner admits no gauge vocabulary, so a gauge goal is
`PlanError::InvalidGoal`.

## Resolving a step

The route tail holds the route's `PlannedAction`s. Each input is a Known entity or
a reference to a result an earlier step of the same route declares:

```rust
enum PlanArgument {
    Known(EntityId),
    ResultRef { step: StepId, result: ParameterId },
}
```

When a step commits, the driver binds each of its declared results from the
actual results into the route's store (`Bindings`). Before a step runs, the
driver resolves each reference through the store, so a later step takes the
entity the earlier step actually created, which need not be the one the planner
modeled. The resolved `Action` is what the turn performs:

| Resolution | Driver |
|---|---|
| missing reference | `Progress::PlanError(MissingBinding)` |
| dead actor or input, denied gate or false guard | `Next::Blocked(reason)` |
| resolved action excluded | `Next::Excluded(step)` |
| no successor at the live world | `Next::Stale(step)` |
| checks pass | `Next::Action(action)` |

The first failing check wins. Only `Action` creates a pending step.
The performer validates the action and checks liveness, gate and guards again.

The caller passes the perform result to `Driver::record` unchanged, with the
world right after the commit, so the classification lives in one place:

| Perform result | Driver |
|---|---|
| `Ok(Committed(_))` matching a modeled successor | binds the step's results and keeps the route tail |
| `Ok(Committed(_))` matching none | binds nothing; `Progress::Mismatch(step)`, then `Progress::Failed` |
| `Ok(Refused(_))`: dead actor or input, gate, guard | drops the tail, replans |
| `Ok(Refused(Resolution))`: a contested handler declined | excludes the exact action, drops the tail, replans |
| `Err(PerformError)` | drops the tail without exclusion; the next `next` returns `Progress::Failed` |

A deterministic refusal or a handler's reported commit failure after live
inputs, an admitting gate, and true guards is a `PerformError`, never a refusal.
An error says nothing about whether the action applies, so it excludes
nothing.

The planner checks guards over a rung's known entities. At dispatch the
shared performer checks the same guards over all live entities. A different
witness may satisfy a guard, while action inputs stay bound to their planned
values or committed results. The driver tests the goal before each step
over current perception. A goal reached early ends the trip and only the
executed prefix counts toward its cost.

Only a handler's refusal excludes. A gate, liveness or guard check can fail
because a belief was wrong or the world or authority changed. A replan can
retry the action when the cause clears. The planner cannot see a handler's
reason for refusal.

## Checking a commit

At dispatch, the driver computes the step's successors from the live world, the
same successors the planner expands, and keeps a `Baseline` (the world's
[write journal](../world-queries-and-mutation.md#the-write-journal) position)
plus each successor's results and `Expected` writes. `record` then requires the
committed world to agree with one successor:

1. actual and modeled bindings match by role ID and value, regardless of order;
2. every native relation, registered stored component and liveness read
   agrees, including relations only a cascade uses;
3. the frontier equals the successor's frontier.

Locus and the identity and relation-link components are functions of those
reads, so they agree whenever the primitive reads do. Handlers must allocate
each role once, in order of its last `Create` clause, without temporary
allocations. The driver checks the canonical frontier.

The witness node of each step is the live world at its dispatch: D5.3's
witness, the previous step's supported successor rebased onto the world the
step reads. When another actor commits between turns, the check still asks
whether this step's commit is a modeled transition from the world it started
in, so other actors' work never invalidates a pursuit. A step with no successor
at its witness is `Stale` (D5.6): the driver does not perform it, clears the
route tail, and replans. The commit interval (dispatch, handler, `record`) admits no other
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

A block, exclusion, stale step or refusal drops the tail. On a refusal, the driver:

1. records the step's exact action in an exclusion set, if a handler refused it;
2. reads the current live world and the app's current knowledge;
3. asks the planner for another route to the same goal;
4. runs the replacement route or abandons the pursuit.

An exclusion key is:

```text
(affordance id, actor, resolved typed input values)
```

An action a handler refused is not proposed again during that pursuit. Another
action of the same affordance remains available.

The engine has no model of a wrong belief. The app's knowledge policy decides
what the actor believes after a refusal; the manager asks it again at each
replan. An uncorrected belief can keep blocking the same action until the
driver reports `ReplanLimit`.

Committed earlier steps are not rolled back. Their effects are already part of
world truth, so the replacement route begins from the partial result.

## Termination

Each handler refusal adds a distinct action to the exclusion set. Known values
are finite and knowledge-scoped, and each replan is bounded by its horizon and
budget. `MAX_REPLANS` (64) also bounds retries after a block, exclusion or
stale step. `Driver::refresh` clears the
exclusions and the replan count; the planning manager calls it only for a
staleness replan, so each refresh starts a new bounded run.

The driver therefore reports:

```text
Progress = Achieved | Abandoned | Exhausted | ReplanLimit | Failed | GoalError(GoalError)
         | PlanError(PlanError) | Mismatch(StepId)
```

Before each turn the driver checks the goal with `evaluate_goal`: it validates the
whole goal with the check registration runs on guards, then evaluates it with its
Entity locals ranging over the live known entities. An already-satisfied goal
produces `Achieved`. A completed request with no accepted route produces
`Abandoned`. A meter cutoff produces `Exhausted`. A perform error produces
`Failed`. A goal that fails validation or a
read produces `GoalError`, never a false goal. A failed pursuit stays failed: every
later turn returns `Failed`.

## Tick integration

The logical driver is independent of scheduling. `Driver::next` plans whenever
the pursuit has no route, so a loop over it runs a short pursuit in one call.
`Driver::turn` and `Driver::plan` are its two halves, for a scheduler that
plans on its own budget. The [planning manager](planning-manager.md) is that
scheduler: it holds each actor's driver across ticks, runs one turn per actor
per tick, and plans queued requests within a per-tick budget.

A turn's dispatch, perform, and `record` run back to back. The commit check
reads the world as dispatch saw it, so a commit between them reads as a
mismatch. Drivers live in memory only; persisting a pursuit is a separate
decision requiring a restart-continuity consumer. Retained pursuit state stays
separate from a sequence's `Program`. Before each turn, the driver revalidates
action inputs and guards against the live world.

## X1 observations

Compare [Observation::live](../../../musce_action/src/state/retained.rs)
with the [chosen prediction](planner.md#retaining-predictions), including
the frontier. Compare bindings separately. The Layer 0 journal expires
each tick and records only presence for stored components.

## Gauge steps

The driver's Layer 0 planner excludes gauge effects. The [effect oracle](../affordance-contracts.md#behavioral-oracles)
checks promised shifts in tests. A shift requires defined readings before
and after the commit and strict movement in the promised direction.

[X1 execution](../../proofs/affordance-planning/x1-03-execution.md) will check
the guarantees and the reported outcome before publishing results. A shift
declared only in intent can fail or reverse without breaking a promise.

## Duration

Duration is represented by state and repeated actions, not by an effect scheduled
to become true later. A long activity establishes a categorical marker such as
`Sleeping` or `Cooking`; a system or repeated affordance makes one guaranteed
change each time it runs; only an affordance that guarantees crossing a
qualitative region on every run may advertise `ShiftGauge`. A completion
reaction removes the marker or establishes the final categorical state at its
modeled threshold. Every planner-visible effect therefore describes the
immediate successful commit.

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
        Next::Blocked(_) | Next::Excluded(_) | Next::Stale(_) => continue,
        Next::Complete(progress) => break progress,
    }
}
```

The scheduler passes the current verdict to `turn` and the meter to `plan`.
A turn returns `None` when the pursuit needs a route.

The caller owns scheduling and execution authority. The generic pursuit sees the
canonical registry and world only while proposing a turn; it never receives an
app handler callback or a narration override. Knowledge candidates are supplied
for each `next` decision rather than stored in the pursuit, so a replan observes
the app's current perception policy after movement or intervening world changes.

## Falsifiability

Tests must prove:

- a generated route commits through real affordance implementations;
- an already-true goal performs no action;
- a stale or destroyed entity input invalidates a step and replans without being
  reported as deterministic contract drift;
- a contested failed action is not retried during the pursuit;
- a guard-refused action commits once its cause is fixed, and a belief the
  app never corrects ends the pursuit at the replan cap;
- another action of the same affordance may recover;
- replanning observes effects committed before the contested failure;
- an unreachable goal terminates as `Abandoned`;
- a perform error stops the pursuit as `Failed` without excluding the action
  or attempting another;
- deterministic applicable steps commit and bind well-typed results;
- a later step uses the created identity from a supported commit;
- a result that resolves to an excluded action is never performed;
- a commit outside the step's modeled successors stops the pursuit as a
  mismatch, and a commit matching any one successor is supported;
- another actor's commit between turns leaves the next step supported;
- the effect oracle checks each promised gauge shift against both readings.

## Relation to the other docs

- [planner.md](planner.md): the proposer and its exclusion-aware search.
- [affordances.md](affordances.md): concrete affordance implementations.
- [../affordance-contracts.md](../affordance-contracts.md): deterministic and
  contested execution guarantees.
- [arbiter.md](arbiter.md): goal selection above the driver.
- [../mutations.md](../mutations.md): structural commit-time authority.

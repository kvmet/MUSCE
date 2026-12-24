# 5. Execution (Layer 0)

> Status: new construction (no pre-rewrite predecessor); reviewed and approved
> (register step 6). Production correspondence remains open. The L0.5 gate is
> resolved: state is a product of gauge enums, handled by Extension 1
> state-attribute gauges and their equality atoms; no Symbol or Text state slot
> exists, and Text is payload-only. D5.3's rebased witness, D5.6's `Stale`,
> the reads between steps and travel execution are revised, pending review.

A D4.4 `Optimal` or `Route` result certifies a nominal route, not its
execution. This
section runs a route one occurrence at a time against actual committed state:
dispatch (D5.1), commit boundary and result binding (D5.2), continuation
(D5.3), sufficiency (D5.4), mismatch and replanning (D5.5), and the taxonomy
(D5.6); the proofs are in the [execution proof](05-execution-proof.md).

For D4.4 fix a validated query `Q` and the labels of its returned route.
For a travel request use the execution query below and the expanded labels
through the terminal check. Write `n` for the number of labels in this run.
The annotated successors witness the search. Execution validates against `Post_Q` from its own witness node (D5.3), so a commit may
legitimately land on a different successor of the same label. Execution holds a
binding store `Bnd` (C-D3.2); step `j` attempts occurrence `j` (route position,
C-D3.1). Other actors may commit between steps, but never inside a commit
interval (D5.2). Step `j` therefore reads the world when it dispatches: `O` and
`F` name that read's observation and frontier, which equal the last commit's
when nothing else committed since. The terminal check reads the world the same
way after the last step.

### Travel execution

A request plans with `LiveKnown(S_i)` for both guards and the goal. For a
single run of its selected route, use this execution query `Q` throughout
D5.1 to D5.6 ([D6.1](06-composition.md)).

- Keep the selected rung's input sets, exclusions, schemas, actor, policy,
  goal, fixed bindings and weight function. Use D4.13's expanded action bound.
- Start at the first live read. Each guard ranges over all live entities at
  dispatch. This can admit a replacement witness outside the rung. It never
  supplies a new action input.
- The driver tests the goal before each step with that turn's perception.
  On success, that read ends the run. The goal mask of the execution query
  is the perception supplied at that read. The mask may differ from the
  planning set. It is used only at the terminal check. Earlier failed goal
  checks do not affect guards, successors or weights.

This describes a completed run retrospectively. An early success uses only
the executed prefix. A replan starts a separate run with a fresh store.

## D5.1 Dispatch

Resolve every `PlanArgument` input of occurrence `j` through `Bnd` (C-D3.2). The
step is `Dispatchable` exactly when all of the following hold:

1. Every input resolves to a value. A `Missing(i,p)` reference is a store error.
2. The actor and every resolved Entity input are live in `O`.
3. `gate(auth_j, actor, Action)` holds, where `auth_j` is the current
   authority context at step `j` (C-D1.7). It need not equal the query's fixed
   context: authority may change during execution.
4. Every guard is true in `O` under its selected witness domain (C-D3.3, live
   domain recomputed in `O`).
5. The resolved `Action` identity is not excluded.

Evaluation failure is an error, not a refusal and not falsehood (C-D1.6). A step
that is not `Dispatchable` is `Blocked(reason)`, where `reason` names the first
failing condition of 2 to 5 above; for item 4 it also carries the index and
declared refusal reason of the first false guard in declaration order. A
`Missing(i,p)` reference (item 1) is instead an `Error`. The step is not executed; `Blocked` stops execution per
D5.5. Production calls this outcome `Refused(Gate)` or `Refused(Guard)`; the
distinction to the `Refused` below is that no handler ran and nothing committed.
Pre-handler gate/guard blocking (`Blocked`) and a post-handler Contested/Opaque
declination (`Refused`) are separate from the `Error` a Deterministic handler
raises by refusing after gate and guards passed; the three never coincide.

Dispatch applies D4.2 with the execution domains at the actual observation.
planned applicability at a modeled node never substitutes (D5.3).

## D5.2 Commit boundary and actual result binding

The dispatched step's handler runs once at the commit boundary. Dispatch,
handler run, and the post-commit read form one uninterrupted interval on the
single-writer thread: no other commit lands inside it, and reads are coherent
and stable during evaluation (O1). The interval assumption, not the support
test, excludes intervening changes: the test compares final states and cannot
detect one a later effect reverted or overwrote. Exactly one outcome occurs:

- `Committed`: the handler reports commitment with an actual result tuple `beta`.
  Take the observation `O'` and the frontier `F'` inside the interval. The tuple
  has the declared arity (C-D3.2); a wrong arity is an `Error`, not a partially
  bound tuple. Then extend `Bnd` to bind `(j, p)` to `beta(p)` for each declared
  result `p`, last, only after the commit and the read succeed. Extension adds
  keys only; it never changes an earlier binding.
  `F' >= F`: C-D3.4 models the frontier, and the single-writer/persistence
  contract keeps it monotone ([sharding](../../architecture/sharding.md),
  [mutations](../../architecture/mutations.md)).
- `Refused(reason)`: a Contested or Opaque resolution declines the attempt before
  the first mutation. No world change is recorded and no store key is added for
  `j`. A Deterministic resolution has no such outcome: once Dispatchable (gate
  and guards passed at D5.1), its contract obliges the handler to commit, so a
  Deterministic handler that reports refusal after those checks is a contract
  violation and an `Error`, not a `Refused`.
- `Error(diagnostic)`: a Deterministic post-check refusal (the contract violation
  above), or commit failure (allocation exhaustion, mutation failure, reader
  failure), or the malformed tuple above. All precede publication, so the
  store stays unextended and an `Error` leaves no key for `j`. A post-publication
  evaluation failure (support, terminal goal) is likewise an `Error`, stops
  execution per D5.5, and keeps its published keys: the commit stands.

No silent partial commit: when the occurrence leaves neither a committed tuple
nor a refusal, it is an `Error` with no key for `j`, so any later step
referencing `(j, .)` reaches a store error. The committed observation is the
only post-state a continuation may read; there is no unannounced re-read.

## D5.3 Continuation validation

Each step `j` has a witness node `r_j`: the read of step `j` as a node, with the
execution's store and the route prefix so far. That is, `r_j = (O.model,
F.model, Bnd.model, p)`, where `O` and `F` are step `j`'s read and `p` is the
prefix of the previous step's supporting successor (empty at step 0). At step 0,
`r_0` is the root of `Q` rerooted at the first read: `Q` with its initial
observation and frontier replaced by the read's, which keeps its scope, horizon,
and weights. When nothing commits between steps, each later witness is
the previous supporting successor because support makes the committed
state equal that successor's.

A step that is dispatchable (D5.1) but whose witness has no successor under its
label (`Post_Q(r_j, a_j)` empty) is `Stale`: its handler does not run, and
execution stops (D5.5). Otherwise, after step `j` commits with actual result
tuple `beta`, observation `O'`, and frontier `F'`, a successor
`x' = (O'.model, F'.model, Bnd'.model, p + a_j)` in `Post_Q(r_j, a_j)` (D4.2)
supports the commit exactly when:

1. `beta(p) = Bnd'.model(j, p)` for every declared result `p` of occurrence `j`,
   by exact Entity equality (C-D3.8).
2. `O'` agrees with `O'.model` on every C-D1.3 read.
3. `F' = F'.model`.

If one exists, step `j+1`'s witness is that successor rebased onto step `j+1`'s
read; the next step is validated against it. The route's annotated successor
chain is the search witness, not an execution constraint: `Post_Q` holds
several successors under one label differing on a relation-presence target
(C-D2.4), so comparing actual state against the stale annotation chain would
be wrong.

Rebasing keeps each test about its own step's commit. Full agreement against
the previous supporting successor would fail on any slot another actor changed
between the steps, though this step's commit is a modeled transition from the
world it started in. The prefix and store carry over, so the weights and the
result references of the remaining steps are unchanged.

The result tuple alone never identifies the successor (C-D3.2), so condition 2 is
required. Support uses only these tests, on values from the commit just taken,
and every later decision reads a later read: a suffix never reads an
observation older than its most recent commit, and every guard and liveness
test at step `j+1` reads step `j+1`'s read, never the pre-step `O` (D5.4).

If supported, continue at D5.1 for step `j+1` with step `j+1`'s read and `Bnd'`
against witness `r(j+1)`. If `j+1 = n` and support holds, evaluate the goal in
the terminal read with the query's fixed bindings and recomputed live witnesses
(D4.3); true is observed success, false is a mismatch. If no successor supports
the commit, the suffix is unsupported (D5.5). An empty route (`n = 0`, legal
under D4.4) dispatches nothing and imposes no actor-liveness requirement:
evaluate the goal in `O` the same way; true is observed success, false is a
mismatch.

## D5.4 Observation sufficiency (O2)

Full agreement (D5.3) is sufficient: every continuation decision (dispatch,
support, terminal goal) is a function of the committed observation, the
frontier, the binding store, the current authority context, the current witness
node, and fixed query data (validated guards, witness domains, exclusions,
signature arity). The support test quantifies over `Post_Q(r_j, a)`, so the
witness node is an input: the read, with the store and prefix the execution
carries. Formula truth is determined by
the C-D1.3 reads under C-D1.5; no other channel is read. That is the O2
discharge for the reference validator.

A reduced validator may retain a set `S` of observation and frontier slots only
under an invariance condition: for every pair of full states (observation plus
frontier) that agree on `S`, with identical stores, witness nodes, authority
verdicts, and query data, all continuation decisions coincide. T5.4 proves the
full-set sufficiency and, in a bounded model, pairs that flip the support verdict
per variable read coordinate; no minimality claim holds for an arbitrary
retained set, because legality fixes some slots and derived reads (locus,
presence) are functions of the primitive reads (C-D1.3). An unproved reduction
is not used (the discipline of D4.7).

Layer 0 atoms read liveness, relation targets, component presence, locus, and
frontier only. Extension 1 debt: the gauge enum readings that L0.5 admits join
the committed observation; Extension 1 must then re-prove T5.4 over the enlarged
read set and enlarge `Post_Q` support accordingly.

## D5.5 Mismatch and replanning

A mismatch is a committed step with no supporting successor or a false terminal
goal; `Blocked`, `Stale`, `Refused`, and `Error` steps stop execution likewise.
On a stop:

1. Discard the rest of the suffix; its occurrence identifiers have no
   meaning in a new query (C-D3.1). Never dispatch an unsupported step.
2. Do not undo committed state. No restoration or rollback obligation exists
   (C-D2.1).
3. Replan by starting a fresh query `Q'` on `(O', F')`: a new observation, the
   app-supplied Known sets (already observed results may be supplied as `Known`
   values, C-D3.3), and optionally extended exclusions (for example the refused
   or mismatched grounding). D4.1 through D4.4 apply unchanged.

No theorem guarantees that a replanning sequence ends in success; repeated
`Exhausted` or `NoRoute` answers are legal, and termination policy is app-owned.

## D5.6 Result taxonomy

```text
StepResult ::= Committed(step, result tuple) | Refused(reason)
             | Blocked(dispatch condition) | Stale(step)
             | Mismatch(step or terminal) | Error(diagnostic)
PlanResult ::= ObservedSuccess(terminal observation, goal witness)
             | Unsupported(step, StepResult)
             | Error(diagnostic)
```

`Refused`, `Blocked`, `Stale`, `Error`, and `Mismatch` are distinct, as each is
from modeled `NoRoute` and search `Exhausted` (D4.4). `Refused` is a Contested
or Opaque declination after the handler ran; a Deterministic refusal is an
`Error` (D5.2), and pre-handler blocking is `Blocked` (D5.1). `Stale` also
stops before the handler, but on a dispatchable step whose witness has no
successor, not on a failing dispatch condition. A refusal or a block proves
neither that a guard is false under a different domain nor that no route
exists. An execution error is never converted to falsehood (C-D1.6).
`ObservedSuccess` states the terminal observation and the goal evaluation
witnessing it; combined with T5.2 it is modeled success of the executed label
sequence, and no claim about unobserved intermediate slots or future behavior.

## Source correspondence

[perform.rs](../../../musce_action/src/perform.rs) `perform` is the single
dispatch path. `validate_action` rejects a malformed grounding (arity, sort,
registered symbol domain) as an error; then actor and Entity-input liveness, the
gate, and guards run per attempt, matching D5.1 items 2 to 4 in order, and the
symbol-input check admits no planner grounding under the Section 1 preamble.
`validate_results` checks arity and sort only; the C-D3.5 Create freshness
certificate is not enforced at commit by `perform`, but the driver's support
test rejects a non-fresh result, because condition 1 compares it with the
successor's frontier allocation.

The [planner](../../../musce_agency/src/plan.rs) returns routes of `PlannedAction`s
whose inputs may be `ResultRef`s, bound during search by a modeled result store.
The [driver](../../../musce_agency/src/driver.rs) keeps the route's
`PlannedAction`s and an execution store (`Bindings`) that starts empty for each
route. Before dispatch it resolves every input through the store (item 1); a
reference with no binding stops the pursuit as
`Progress::PlanError(MissingBinding)`. It then checks the resolved action against
the exclusions (item 5): an excluded action is not performed, and the driver
drops the tail and replans. Because items 2 to 4 run later in `perform`, an
action failing both item 5 and an earlier item is reported as excluded; either
way the driver replans. `record` of a commit binds each declared result from the
actual tuple (D5.2); a tuple whose length or sorts do not fit the schema binds
nothing and stops the pursuit as `Failed`.

[driver.rs](../../../musce_agency/src/driver.rs) checks the goal against
current perception before taking a step. An empty tail with a false goal
requests another plan. `record` of a refusal drops the tail and, for a handler's
refusal (`Refusal::Resolution`) alone, excludes the refused action, and `record` of an error drops the tail and stops the pursuit as
`Failed` without exclusion, matching D5.5. `record` runs the D5.3 support test
against successors computed at dispatch (`StateRegistry::successors`,
`Node::expected`) over the dispatch world, read back through the world's
write journal from a `Baseline` taken at dispatch
([state/observation.rs](../../../musce_action/src/state/observation.rs)). The
journal holds each written slot's prior value, so the test reads only written
slots; a differential test holds it equal to a full-world scan. An unsupported
commit stops the pursuit as `Progress::Mismatch`. The witness node is D5.3's:
the live world at dispatch (`Node::new` in `Driver::dispatch`), with the
driver's store resolving the step's inputs. A step whose successors at
dispatch are empty is not performed, and the driver replans: D5.3's `Stale`.
The driver tests this before `perform` checks D5.1 items 2 to 4, so a step
that fails one of those and also has no successor is reported as stale, not
blocked; either way the driver replans. The retry cap (`MAX_REPLANS`) is app
policy as D5.5 allows.

The mutate phase is infallible once run
([mutations.md](../../architecture/mutations.md)), but the handler mutates before
validation, so refusal and error can follow mutation. A primitive create cannot
leave a partial entity: `alloc_id` (world.rs) fails on `IdSpaceExhausted` before
it advances the frontier or spawns. A compound handler can still leave an earlier
step's mutation behind when a later step fails, which D5.2 permits: stopping and
withholding bindings, not rollback. The [map](implementation-correspondence.md)
records these and the handler duty.
`PerformError`, `Refusal`, and `PerformOutcome` (perform.rs) cover much of D5.6:
production `Refused(DeadActor)`, `Refused(DeadInput)`, `Refused(Gate)`, and
`Refused(Guard)` correspond to D5.1 `Blocked`, a non-deterministic handler
refusal (`Refusal::Resolution`) to D5.2 `Refused`, and a Deterministic handler
refusal (`PerformError::DeterministicRefusal`) or a handler's reported commit
failure (`PerformError::HandlerFailed`) to a D5.2 `Error`, not a refusal. The
driver adds `Progress::Mismatch` for an unsupported commit; `Stale` has no
`Progress` of its own, because the driver replans.

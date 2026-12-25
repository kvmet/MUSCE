# Affordance Execution Contracts

> Status: **registration, shared perform, and reusable effect verification
> built.**
> The immutable registry validates the structural and assembled-vocabulary rules
> and runs binding, liveness, authority, ordered guards, handlers, and result
> validation through one performer. The typed adapter boundary enforces
> mutation-only execution followed by read-only post-commit narration.
> `EffectOracle` captures the identity allocation frontier and gauge state before
> perform. After a commit, it requires every `Create`
> result to be a fresh, live identity distinct from the other created results and
> verifies the guarantees and the selected outcome against the committed
> world. All reference affordances run successful paths through it.

Logical planning requires more than effects that describe successful outcomes. It
also requires a contract for when an applicable action succeeds and which effects
are reliable.

## Applicability and guards

An affordance's applicability is a conjunction of conditions. Conditions used for
player-facing refusal are grouped into ordered guards:

```rust
struct Guard {
    condition: Formula,
    reason: &'static str,
}
```

The first unsatisfied guard supplies the refusal reason. The planner reads the same
formula and ignores the prose.

Input binding and entity-liveness validation precede guard evaluation. A text
verb resolves noun phrases into a partial input substitution; a pointing
client supplies typed values; a planner draws each input from known entities and
earlier results. Once all inputs are bound and live, the shared performer
evaluates the gate and guards immediately before resolution. A stale or destroyed
input blocks the proposed action before the deterministic contract's antecedent
is established; it is a refusal that triggers replanning, not contract drift.

A condition whose state slot no registered effect changes still belongs in guards
as a candidate filter. Being unachievable does not justify hiding applicability
policy in Rust. It must still belong to the canonical condition algebra. The app may use
raw quantities to compute effects. A deterministic handler must declare
every refusal condition in its guards.

## Work budget

`Meter` is the work budget for bounded evaluation and planning. A budget of `n`
allows exactly `n` single charges; `charge_n(k)` charges `k` at once. A charge the
budget cannot cover returns `Exhausted`, and metered work stops with
`Abort::Exhausted` or, for a real failure, `Abort::Error`. `Exhausted` says only
that the budget ran out: it never makes a guard false or a route absent. The
charge per unit of work is Rust's own; the planning proofs fix only that a
completed answer is the specified answer.

`StateRegistry::evaluate_metered` uses an explicit stack for local bindings.
It charges one unit per candidate bound and condition tested, stopping at
the first false condition. A `LocusOf` lookup also charges one unit per
ancestor visited. If `LocusOf` or `RelationTarget` fixes a local, the
evaluator charges the lookup and tries only the resulting value. The
shortcut stops at an earlier gauge condition to preserve reader errors.

Every Entity witness scan pays for the identities it examines. `Live`
charges for the world and modeled births. `LiveKnown` charges for the
supplied list, including dead identities, even when checking a fixed
candidate. Gauge formulas and prediction filters also pay for validation.
Each gauge read and declared input read costs one unit.
Dispatch, offers and the effect oracle use `evaluate` with an unlimited budget.

`AffordanceRegistry::blocked` checks actor and Entity input liveness, the
gate and ordered guards. Each guard costs one unit before its formula
runs, even for an empty formula. The first refusal stops evaluation.
Perform uses the live world and `Live` witnesses. Both [planners](agency/planner.md#shared-work-budget)
use the same checks. X1 tests exact exclusions between the gate and guards.

## Modeled state

`evaluate_metered` reads either a `World` or a `Node` through `StateReads`.
A node borrows the world and records sparse edits. Dead entities have no
components or links. Allocation starts at `World::next_id` with any
[template defaults](affordances.md#creation-templates).
Explicit assignments replace defaults. Link presence keeps a default
target until repair. After repair only explicit clauses must hold.
Id and relation-link presence derive from liveness and
the relation target, and locus traverses the node's own containment. Derived gauges
use these same reads and declared fixed inputs. `Node::observed` shares
[opaque readings](gauges.md#readers) across branches on first use.
`StateRegistry::successors` predicts changes. At a belief root the app
uses `Node::believe_component` for typed values or `Node::believe`, which
sets one relation target or stored component and keeps the node coherent: it
refuses a dead endpoint, a cycle in an acyclic relation, liveness, the identity
and link components, and Controls and Focus.

`StateRegistry::visit_successors` streams predictions. [X1 search](agency/planner.md#layer-1-query)
takes one [ResultRequest](../../musce_action/src/state/successor/results.rs) per schema.
Ordinary roles need a provider. Charge every pull. Skip IDs at or above
the post-action frontier before forming tuples. Dead IDs and aliases of current births remain eligible.
Layer 0 requires Create for every result. See [binding rules](../proofs/affordance-planning/x1-02-transitions.md#x1-d24-predicted-successor-enumeration)
for the two filters, candidate order and stopping.

Rust assigns fresh IDs from the frontier in order of each role's last Create.
The [Lean reference](../proofs/affordance-planning/lean-coverage.md#x1-allocation-and-results)
allows every certified assignment, including gaps for temporary allocations.
Its [successor proof](../proofs/affordance-planning/x1-02-transitions.md#x1-t21-exact-successors-and-frame)
covers both supplied result domains and the full identity space.
The [core embedding](../proofs/affordance-planning/x1-02-transitions.md#x1-t22-preservation-of-core-predictions) preserves Layer 0 routes, bindings and frontiers on the common domains.
Overflow or a dead Create result rules out the candidate. Destruction
ignores unallocated IDs. Effects are normalized by resolved slot.
A relation-link component write is a relation clause and `SetComponent(Id)`
requires a live entity. Clauses on one slot must agree, and a positive clause
needs live endpoints. A slot required set but not pinned yields one successor
per live target. An empty list means no prediction qualified. `Destroy` and `RemoveComponent(Id)` are death roots. The
closure kills every live source whose `DespawnSources` target dies, over the
patched graph, so an explicit detach in the same action rescues a source. Each
survivor pointing into the dead set is then repaired from the patched graph:
`Detach` clears it, `Reparent` follows the dead chain to the first survivor.
Each check starts from a changed slot, since the node is coherent: deaths are
found through `World::sources_by_tag`, a new cycle must pass through a patched
or repaired edge, and a Focus edge can break only if it changed or a Controls
edge below its controller changed. Invalid Focus edges are cleared, then every
relation clause is rechecked, and a positive clause on a dead entity fails. A
locus effect writes nothing; it is a final clause. `SetLocus(e, t)` holds when
`e`'s locus is `t`, which is the Area clause of C-D2.3: every Area member
reaches `e` through unmarked entities, so each has `e`'s locus. A test compares
this against a literal whole-graph construction, with Area built by traversal,
on every small world it enumerates, with and without Create effects.
[Gauge clauses](gauges.md#gauge-effects) constrain the repaired candidates.

## Resolution modes

Every affordance declares one mode:

- **Deterministic:** bound inputs whose entity values are live, an admitting
  gate, and true guards require the handler to commit. An ordinary refusal
  afterward is contract drift.
- **Contested:** the same facts establish that an attempt is valid, but resolution
  may fail without committing. The planner may attempt it and replan from live
  state.
- **Opaque:** the outcome depends on unmodeled rules. The affordance remains available to
  commands or scripts but never plans.

A deterministic, planner-relevant refusal must therefore be a guard. A
deterministic handler contains calculations, mutations, and result
construction, not another applicability policy. Contested resolution is the
explicit exception to a guaranteed commit, not a general handler-refusal hatch.

`Committed` means the attempt resolved. A gameplay failure can commit.
Speech can commit with empty effects and shared narration.

## Perform outcomes

`perform` returns `Result<PerformOutcome, PerformError>`. A refusal is a normal
non-commit; an error is never reported as one.

| Check or handler result | Outcome |
|---|---|
| unknown affordance, or malformed action: arity, sort, symbol domain | `Err` |
| dead actor, then dead Entity input | `Refused(DeadActor)`, `Refused(DeadInput)` |
| gate, then guards in order | `Refused(Gate)`, `Refused(Guard)` |
| guard evaluation failure | `Err(Evaluation)` |
| handler `Committed` with well-formed results | `Committed` |
| handler refuses after a world write, any resolution | `Err(RefusalAfterWrite)` |
| contested or opaque handler `Refused` | `Refused(Resolution)` |
| deterministic handler `Refused` | `Err(DeterministicRefusal)` |
| handler `Failed(diagnostic)`, any resolution | `Err(HandlerFailed)` |
| malformed results or adapter failure | `Err` |

A contested or opaque handler may refuse only before its first write. The
performer compares [world revisions](world-queries-and-mutation.md#the-write-journal)
across the call. A later refusal stops the pursuit. Writes already made stand.

The structural transition model rejects invalid assignments such as cycles in an
acyclic relation. The planner must reject the same invalid successor; `apply`
is the commit-time backstop. An `ApplyError` in an applicable
deterministic action is a schema, planner, or implementation bug.

## Predictions and promises

Registration checks guarantees alone, with intent and separately with each
outcome. Prediction uses guarantees and intent. Verification uses guarantees
and the reported row. An unnamed or unlisted commit on an open table owes
only the guarantees. An exhaustive table rejects either case. The performer
validates the selected roles, sorts and symbol domains before narration.
The typed adapter returns an `AdapterError` from `encode_results` if
`Other` names a listed outcome.
The [effect oracle](../../musce_action/src/contract.rs) checks the actual
state changes in tests. Runtime enforcement of all promises belongs to X1
Section 3.

`SetLocus` and `ClearLocus` promise the root's enclosing locus and the same locus
for descendants reached through ordinary containers. A nested locus's shell is
included; its contents are behind a boundary and are excluded. A locus-marked
root changes its own enclosing locus but blocks propagation to its contents.
The oracle uses the resulting containment tree and locus markers, including
changes made in the same commit.

Planner-eligible affordances must declare every resulting containment and locus
marker assignment, including changes made through helpers. Effects describe final
state. A locus guarantee does not specify a direct containment parent: moving
into an ordinary container within the destination satisfies the same guarantee.
Declare that parent with `SetRelation` or `ClearRelation` separately.

For example, an attack may guarantee `ShiftGauge(target, Health, Down)`. A kill
goal targets the fatal health threshold; reaching it triggers a death reaction
that destroys the entity. Only guarantee
`Destroy(target)` if every commit destroys the target.

Narration is not an effect. `PerformCtx` has no output capability. A typed
definition captures app-owned observations before mutation; after the handler
commits with valid result bindings, its narrator receives those observations,
typed inputs/results, and a read-only `NarrationCtx`. Only that context can stage
the shared first- and third-person account. Refusal and contract-error paths never
invoke it or release output.

## Schema registration

Affordance registration rejects malformed schemas:

- duplicate parameter IDs, duplicate input slots or gaps in input slots;
- a discovery template with no entity input or a placeholder outside the inputs;
- a term referring to an undeclared parameter or local;
- a value sort used in an incompatible condition/effect position;
- an input or result used in an illegal position;
- `Create` not targeting exactly one entity result;
- unknown templates, repeated assignments to a role or a role without a
  predicted Create, and missing fixed values for components set at birth;
- incompatible assignments to the same state slot;
- duplicate outcome IDs, role scope errors and empty exhaustive tables;
- contradictory liveness or gauge requirements after native normalization.
  Distinct target terms can alias. Reject a clash only when the targets
  must differ. A strict shift requires an existing subject, so a shifted
  target cannot equal a fresh result.
- an effect whose declared state id is not registered;
- a positive `Exists` condition on an entity input whose binding already proves
  liveness;
- an implementation missing for an executable affordance.

These checks are built in `AffordanceRegistryBuilder`; supplying the handler in
the same registration call makes a missing implementation unrepresentable.
`StateRegistry::new` and `Default` include the engine-owned `Containment` relation
and `Locus` component readers. Typed re-registration is idempotent; another type
using either stable id is a collision. App vocabulary still needs registration.
Non-enumerable inputs are valid. A text command or script may supply them; a
planner simply cannot form an action while one remains unbound. Registration
rejects incompatible assignments; an effect already implied by a guard is allowed.

Validation happens once at registration. Binding then uses compact ids and typed
values without repeating schema checks. The authoring macro catches structural
and sort errors knowable during Rust compilation; registration handles errors that
depend on the assembled app vocabulary, such as unknown ids or duplicate
registrations.
The built performer treats a deterministic handler refusal and malformed result
bindings as contract errors, and a handler's `Failed` as a commit error. `EffectOracle` checks guarantees and outcome
promises that registration cannot infer from arbitrary Rust handler code. It is a
test utility rather than a performer phase: discovering drift after mutation
cannot retroactively roll the mutation back.

## Behavioral oracles

Registration validates the schema but cannot inspect arbitrary Rust behavior.
Each behavioral test uses the reusable oracle and checks the applicable cases.

1. binds live inputs across representative applicable states;
2. proves refusal when each declared guard is false;
3. proves an applicable deterministic affordance commits;
4. validates every returned result sort and required result binding;
5. requires every `Create` result to be live, distinct from the other created
   results, and at or beyond the identity allocation frontier captured before
   perform;
6. verifies every active state-slot assignment after the commit, including
   the root and its descendants through ordinary containers, stopping below each
   locus boundary, for a `SetLocus` or `ClearLocus` effect;
7. verifies movement to a strictly different registered region for every
   active gauge shift;
8. checks the guarantees and the promises of each reported outcome;
9. treats structural failure in an applicable deterministic case as a test
   failure.

These tests do not mathematically prove arbitrary code over every world. They make
the intended completeness and soundness obligations executable, reviewable, and
fail-fast when content changes.

Gauge capture reads actor, input and constant subjects directly. For a result
subject the oracle reads every live entity once per relevant gauge. It keeps
the values, absences and errors by identity. Only the active shifts require
successful readings on their resolved subjects. Direct contracts
retain their existing capture cost.

## Relation to the other docs

- [affordances.md](affordances.md): canonical inputs, results, terms, and state
  slots.
- [affordance-authoring.md](affordance-authoring.md): macro declarations for
  guards, resolution, handlers, and narrators.
- [agency/planner.md](agency/planner.md): the forward search that relies on these
  contracts.
- [mutations.md](mutations.md): atomic structural commit below the handler.

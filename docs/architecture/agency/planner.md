# The Planner

> Status: **built** through the D4.9 entry point (`Query::plan`), which runs
> the guided search (D4.11). The [driver](execution.md) uses Layer 0 through
> `Request::plan`. The X1 query supports state and action goals, gauges,
> ordinary results, creation templates, conditional exclusions, bounded improvement and fixed-label replay.
> [X1 pursuit](execution.md#x1-pursuit) uses this query. X1 supports E2 prefix cuts.
> [Dead ends and travel](../../tech-debt.md#x1-dead-ends-e1) remain open.

## Shared work budget

Both planners use the [metered guard check](../affordance-contracts.md#work-budget).
Death closure, repair and guard binding pay for each reverse lookup.
Before filtering, the node charges one unit per indexed source of the
target and one per modeled relation override, including overrides on
other relations. Processing the surviving sources costs additional work.

## Layer 1 query

[`plan::x1::Query::plan`](../../../musce_agency/src/plan/x1.rs) takes a fixed
snapshot. Use `Node::observed` with the registry for opaque readings.
A nonempty winner needs projections even for opaque gauges unused by
the goal. Missing modeled projections fail publication.
Apply beliefs before starting search. The query validates
the goal, Known inputs, request filters, exclusions and named identities
before testing the root. State goals use the actor, constants and locals.
A `Perform` goal supplies a partial action, a guard formula and its own
witness domain. A matching step must pass the formula on the predecessor
and emit a successor. Supplying an Entity never adds it to Known.
Text and Symbol inputs must be supplied and appear only on a matching
final step. A planned label keeps Entity arguments and payloads in two
sequences, each in slot order. The concrete action interleaves them.

X1 binds Entity inputs in slot order at the current node.
[`bind_x1_input`](../../../musce_action/src/state/binding.rs) uses positive
relation and locus equalities in leading gauge-free guards. An earlier
input, including a resolved reference, can fix a later one. Binding stops
before the first guard containing any gauge test. Rejecting a tuple on
a later condition could hide a reader error. Each slot keeps surviving Known
values in order with duplicates, then every earlier result reference.

Before binding each slot, [E2](../../../musce_action/src/state/prefix.rs)
checks conditions from the same leading guards. Each condition runs at
the first proper prefix that resolves its terms. The empty prefix can
test the actor and constants. Later checks use resolved Entity values,
including references. A false condition skips every completion of that
prefix. Conditions with locals and checks requiring the final Entity
wait for full admission.

The binder uses the schema's parameter index to look up earlier inputs
by slot. Payload slots keep their positions. Each lookup costs one unit,
including a lookup of an unchosen input. Binding also charges each guard
inspected, each condition on every pass to fix locals and bind the slot,
each option visited, reads and bound values. E2 schedules checks once per
schema expansion, charging each guard, condition, term and input lookup.
Each prefix lookup, condition, input lookup and locus ancestor costs one
unit. Work limits can therefore stop at different tuples.

Each surviving tuple still faces the full guard check with the witness mask.
X1 checks liveness, the gate, exact exclusions, guards, then conditional
exclusions. The first rejection stops work on the candidate. An exact
`excluded` entry includes the actor and every resolved value. Each entry
in `rules` uses the query actor and a partial action. Omitted inputs
match any value, including payloads. A supplied value matches literally,
including when a reference resolves to that value. The optional guard
formula reads the predecessor with the rule's own witness domain. An
absent formula means true. Rules run in order before the `Perform` test.
Rules never supply candidates. Validation includes unused rules, even
when the root satisfies the goal. Validation resolves supplied inputs to
slots once for each rule and `Perform` request. Matching charges one unit
per slot compared, in the supplied order. Only the request supplies payloads.

[Admission](../../../musce_agency/src/plan/x1/validate.rs) requires every
declared result to be an Entity, including roles used only in an outcome.
Replay rejects a label outside this result vocabulary anywhere in the
committed prefix or remaining steps. Search checks the joint prediction
from guarantees and intent. A concrete template link can pin a
relation on its Create role. For each applicable label the [edge loop](../../../musce_agency/src/plan/x1/edges.rs)
streams predictions with that schema's `ResultRequest`. A missing ordinary
provider gives no predictions. Each emitted successor gets its own price
using the fixed snapshot, prefix, planned label, predecessor and successor.
Both endpoints expose their modeled state, frontier and result bindings.

[Search](../../../musce_agency/src/plan/x1/search.rs) ranks entries by
accumulated cost plus estimated remaining steps times the default step
cost. Filing order breaks ties. Only accumulated costs justify a bound.
An optional positive `max_plans` counts distinct sequences of planned
labels. A second witness for the same sequence can improve the price.
The first witness wins a tie. Work to publish a key and price must finish
before either takes effect. The first publication starts a fresh improvement
budget. Both phases spend one shared engine allowance. Schema lookup and
exclusion validation each cost work. Cost addition and rank calculation
each need a fresh charge after the callback. A cutoff reports the last
published route or exhaustion. Errors propagate in either phase.

[Canonical allocation](../../proofs/affordance-planning/x1-02-planning.md#x1-t24-canonical-allocation-is-conditional)
requires the app to keep identities in fixed data and callback context
below the initial frontier. Rust checks the names visible in descriptors.
Each app must check its [callbacks](../../proofs/affordance-planning/implementation-correspondence.md#x1-callback-conformance).
Renaming births must preserve readings and prices, including when compaction
removes unused IDs. An estimate may change search order and work to cutoff.

For each ordinary role, check membership after the frontier cutoff.
Every eligible candidate must still be offered under its renamed ID below
the compacted frontier. Live subjects, Known IDs and this action's Create
bindings meet that bound. A provider that guesses an ID by adding one to
a Known ID can return a temporary allocation that compaction removes.
Both result filters read the predecessor with the renamed tuple.

### Retaining predictions

A published route has one `Prediction` per step in `Route::predictions`.
Each pairs the chosen child's [observation](../../../musce_action/src/state/retained.rs)
with its occurrence bindings. The same label and tuple can reach two
different gauge values at different prices. Search keeps references to
prefix points while the world is borrowed. Only a winning route needs
owned predictions. Replay returns each step with its owned prediction.

The first nonempty winner pays for one immutable baseline. Capture
liveness, native targets, registered component presence, declared fixed
projections and opaque readings. Share the baseline across improvements.
Each child records its cumulative edits from the world, including beliefs,
birth defaults, cleared slots and deaths, plus the allocator frontier.
A replay witness shares the baseline from the replay root. X1 pursuit
already captured that baseline for the comparison after the commit.
Equality checks all keys from both baselines and both deltas. Death
masks every slot of a subject. An explicit clear overrides the baseline.
Equal native, fixed and opaque inputs determine every derived reading
under the [reader contract](../gauges.md#readers).

Search charges the price comparison before capturing a new winner.
Capture charges the active meter for the live scan, vocabulary, slot
reads, edits and bindings before publishing. A read error aborts the run.
An improvement cutoff preserves the last complete winner. A replay cutoff
discards the entire partial witness.

### Revalidating a fixed sequence

[Query::revalidate](../../../musce_agency/src/plan/x1/replay.rs) takes the
original request with a fresh snapshot and verdict, the committed labels
with actual outcomes and positive post-action frontiers, and the remaining labels.
Replay rejects edits on the root, including beliefs that repeat a live
value. Charging those edits could change a cutoff for equal observations.
Count all occurrences against the original horizon. Check the full label
sequence against predicted roles. Resolve visited references using actual
outcomes or the current branch. An absent role on a valid outcome makes
that branch unsupported. A missing promised binding is an error.

The registry validates each actual tuple by schema ID against its own state.
Schemas index predicted roles in declaration order. The index for each
outcome lists only its additional roles. This keeps tuple validation from
scanning all guarantees for each role in the outcome.

Replay checks each fixed label directly with the same guards and exclusions
as search. Each depth keeps a [successor cursor](../../../musce_action/src/state/successor/cursor.rs)
on an explicit stack. Backtracking resumes the provider at the next choice.
Charge each poll before advancing, including the poll that ends a branch.
The first successful branch returns only the steps through
achievement, with predicted nodes and private bindings. No pricing, estimate
or plan cap applies. Charge the separate allowance against the shared
engine meter. Exhaustion discards partial work. A tie reports the engine
limit. Only a completed negative traversal reports `Unsupported`.

Canonical replay requires the same transport laws at the new root. Provider
membership must survive the post-action frontier check after compaction.
Actual bindings stay fixed because each precedes the current frontier.

## Layer 0 query

The planner implements D4.8 through D4.11 of the
[planning proofs](../../proofs/affordance-planning/README.md). `musce_agency::plan`
holds its occurrences (`StepId`), planned inputs (`PlanArgument::Known` or
`ResultRef`), and the result store (`Bindings`, filled from each successor's
results). `admitted` applies the planning admission rule: a mode in the query's
`ResolutionPolicy`, Entity parameters only, a `Create` for each result,
no creation templates, intent clauses, outcome rows, gauge condition, gauge effect,
non-Entity local, or non-Entity `Distinct` constant, and a `SetRelation` on the
same source term for each relation-presence constraint, whose target would
otherwise branch over every live entity. `Query::labels` builds the
applicable labels at a modeled node: each admitted schema with each tuple of the
input's Known values and a `ResultRef` to every earlier declared result, each
resolved through the store, then checked by `AffordanceRegistry::blocked` at the
node over the query's witness domain, then against the exclusions.

`bind_by_guards` returns a `Binding` for one Entity input. A forward read of
a relation target or locus gives `Determined(id)`. A reverse lookup gives
`Candidates`, even if only one entity survives the intersection of all
lookups. A determined value stays determined if every other binding allows it.
An empty intersection or missing target gives `Impossible`. If no condition
binds the input, the result is `Unconstrained`.

The planner uses `Binding::into_candidates()` to filter Known values in their
original order. A determined value gives a singleton set, `Impossible` an
empty set, and `Unconstrained` leaves all Known values eligible. Every result
reference remains a candidate. A step after a walk
binds the same way with the actor's place free (`ActorPlace::Free`): what a
walk moves, the actor's containment and the locus of the actor and what it
carries, binds nothing ([movement](movement.md)). A reference
and an equal Known value stay two labels. A prefix result missing from the store
is `PlanError::MissingBinding`.

`Query::plan` is the D4.9 entry point. It validates the query first (D4.1),
before any goal truth is read: the goal must be a well-formed goal formula in
the Layer 0 vocabulary (`PlanError::InvalidGoal`), each Known key must name an
Entity input of a registered affordance (`InvalidKnown`), and each exclusion
must be a well-typed action of a registered affordance, checked by
`AffordanceRegistry::validate_action` (`InvalidExclusion`). A dead entity in
an exclusion is valid. Then every identity the query names must lie below the
world's frontier (C-T3.6 premise 1), or the answer is `NamedAboveFrontier`: the
actor, the Entity constants of the goal and of each admitted schema's guards and
effects, the Known values, the members of a `LiveKnown` witness domain, and the
actor and Entity inputs of each exclusion. An unadmitted schema names nothing.
Each check charges the query's meter, so validation spends the same budget as
the search.

The search is D4.11's best-first search from the world's root node
(`plan/guided.rs`), ordered by D4.10.2's delete relaxation (`plan/estimate.rs`).
The relaxation's table is built once per query, backward from the goal
(`plan/estimate/relevant.rs`): the goal's conditions over named identities are
atoms, and each atom names the groundings whose effects can make it true, each
schema grounded over its Known values and `*`, which stands for any earlier
result. Those groundings' guard conditions join the atoms. Under a `LiveKnown`
witness domain, the goal grounds once per assignment of its locals to the
witness values. Each assignment costs one unit plus one per condition, even
for an empty conjunction. "Some known bead in the nest" gives one alternative
per bead. A node is a dead end only when every alternative is, and the key and the
helpful labels follow the bead in best reach. A grounding that
gives no atom the goal can need is never built, so the table grows with the
goal's reach, not with Known values to each schema's arity. From the atoms that
hold at a node, the costs over the remaining horizon give four answers: a dead
end (no route in time) is cut, a label whose grounding needs a false atom is
not tested, the frontier key is `h_add`, and the helpful labels expand first.
The helpful labels are the cheapest achievers on the way to the best
alternatives, ties included, whose guard atoms all hold at the node: the relaxation reads no locus, so a step whose
guard the actor can never meet ties one that applies.
The search enumerates a schema's labels slot by slot, and a guard condition
that is false once its slots are fixed rejects every label that extends them
(`plan/estimate/prefix.rs`). These answers equal those of a table over every
grounding, so the search returns the same route. A node with
helpful labels is filed again behind its children, and its other labels expand
only if it pops again. A child is filed under its parent's key less one and
computes its own when it pops. Each label gets its weight from the app's
`Weights` (the snapshot, the planned prefix, and the planned action, never the
modeled state) and its canonical successors, each recorded in the result store.

The search returns at the first goal node it pops: a route at its exact cost,
not necessarily the cheapest (T4.7). The answer is `Ok(Some(Route))`,
`Ok(None)` for no route, or `Abort`: `Exhausted` returns no route, and a
successor error or a cost past `u64` is an error. D4.8's depth-first traversal,
which keeps the cheapest route, stays in the test build as the reference: the
tests require the guided search to find a route exactly when it does, and each
route found to replay at its cost.

## Relation to the other docs

- [preconditions.md](preconditions.md): the condition algebra and term scopes.
- [affordances.md](affordances.md): concrete schemas and execution.
- [execution.md](execution.md): result-aware execution and contested replanning.
- [../affordance-contracts.md](../affordance-contracts.md): applicability, the
  shared `blocked` check, and modeled state.
- [../../proofs/affordance-planning/implementation-correspondence.md](../../proofs/affordance-planning/implementation-correspondence.md):
  which proof rows the Rust code meets.

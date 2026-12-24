# The Planner

> Status: **built** through the D4.9 entry point (`Query::plan`), which runs
> the guided search (D4.11). The [driver](execution.md) plans every replan
> through `Request::plan`, which runs one query per knowledge rung. Gauge
> vocabulary does not plan (Extension 1), and no node merging runs (D4.7).
> The reviewed [X1-T2.3 Lean proof](../../proofs/affordance-planning/x1-02-planning.md#lean-coverage)
> covers action goals, pricing per successor and bounded improvement.
> Rust still stops at the first route and prices each label once.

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

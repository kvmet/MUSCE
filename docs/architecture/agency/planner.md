# The Planner

> Status: **canonical bounded planner built.** It regresses relation, component,
> locus, existence, and qualitative gauge state; handles functional equality and
> inequality, side-effect interference, and boundary-aware locus proofs; and emits
> grounded canonical actions. Multiple entity-input binding, existential entity
> goals, cost ordering, and exact-step exclusions are built. Fresh-result
> references and finite-symbol input enumeration remain deferred.

The planner finds a minimum-cost sequence of affordance steps whose contracted
successful execution makes a goal condition hold. It manipulates the same canonical
representation used by player verbs, pointing clients, and scripts, while real
execution remains the correctness authority.

## Backward regression

A search node is a conjunction of conditions that must become true. Expansion:

1. selects an unsatisfied condition;
2. looks up affordances with a statically comparable effect;
3. unifies that effect with the selected condition;
4. applies the resulting substitution throughout the affordance;
5. solves or regresses its requirements;
6. records the resulting grounded step.

The search succeeds when every remaining ground condition holds in the current
world.

Backward regression fits the engine because it does not require a mutable
hypothetical ECS world. Search manipulates symbolic conditions and substitutions,
then consults the real world only to test grounded conditions and enumerate known
candidates.

## Effect indexes and static matching

The affordance table carries a reverse index by effect shape:

```text
SetRelation / ClearRelation   keyed by RelationId
SetComponent / RemoveComponent keyed by ComponentId
SetLocus / ClearLocus          keyed by derived locus slot
ShiftGauge                     keyed by GaugeId and direction
Create / Destroy               keyed by existence direction
```

Lookup narrows the candidate affordances; unification then compares their terms.
There are no opaque semantic predicate names. The `Create` index shape is reserved
but remains inactive until fresh-result regression is implemented. More generally,
an effect containing any `Result` term is excluded from the reverse index during
this phase. This prevents a fresh result from unifying with an entity that already
exists merely because another effect mentions the result.

The current planner conservatively rejects a predecessor schema if any of its
effects cannot be grounded without result bindings. It therefore makes no claim
yet about assignment interference involving fresh results. The execution schema
and post-commit effect oracle retain those effects; planning support waits for
proper fresh symbols rather than approximating them as live entities. Destruction
predecessors with structural requirements also wait for cascade regression; see
[regression.md](regression.md#movement-and-derived-location).

For example, the goal:

```text
¬Exists(Photo42)
```

matches:

```text
delete(target: Entity)
effects: Destroy(target)
```

and yields `target = Photo42`. The bound requirements are consequently:

```text
HasComponent(Photo42, Picture)
RelationTargetIs(Photo42, ControlledBy, Actor)
```

An unrelated controlled picture cannot satisfy the branch.

## Terms and substitutions

The planning agent grounds `Actor`. Affordance inputs begin unbound unless a goal,
command, script, or caller pins them. Results are step-local symbols produced only
by successful execution. Locals are existential variables scoped to a formula.

Unification is typed:

- constants must be equal;
- a free input or local may bind consistently at its permitted scope;
- a previously bound variable must agree with its existing value;
- `Actor` must agree with the planning agent;
- incompatible sorts fail.

Result symbols do not unify with goal constants while fresh-result regression is
inactive. The later extension may bind them only as fresh step results and
`ResultRef`s, never as identities already live before their producing step.

Parameter names are irrelevant to matching. They are local authoring labels;
`ParameterId` and the substitution carry identity.

The intended result-aware `Step` can carry ground inputs or references to results
of earlier steps:

```rust
struct Step {
    affordance: AffordanceId,
    actor: EntityId,
    inputs: Box<[ValueOrResultRef]>,
}
```

The built planner's `Step` is currently the canonical `GroundAction` and therefore
contains only ground `Value`s. Result-aware planning will extend that execution
shape when `Create` regression lands. Plans are transient runtime output and are
not persisted as scripted intents.

## Binding parameters not fixed by the goal

An effect often leaves some parameters free. A hunger goal may select an `eat`
affordance by its gauge effect without identifying food:

```text
eat(food: Entity)

requires:
    RelationTargetIs(food, ContainedBy, Actor)
    HasComponent(food, Edible)

effects:
    ShiftGauge(Actor, Hunger, Down)
    Destroy(food)
```

The planner binds `food` from the actor's known entity set. Conditions whose state
dimension no affordance can establish act as candidate filters; achievable
conditions remain in the regressed subgoal. Thus `HasComponent(food, Edible)`
filters candidates while `RelationTargetIs(food, ContainedBy, Actor)` can regress through
`take`.

Binding several free parameters forms the constrained product of their candidate
sets. `ground_inputs` materializes compatible groundings for each candidate schema
and seed before recursive search visits them.

Non-enumerable input values are never invented. An unbound `Text` input makes that
grounding unavailable unless a caller supplied it. Finite symbol domains must be
declared explicitly. Enumerating unbound symbol inputs remains deferred until
a planned affordance needs one.

## Existential goals

A goal may contain locals:

```text
exists food:
    RelationTargetIs(food, ContainedBy, Actor)
    HasComponent(food, Edible)
```

Candidate binding grounds the local against known entities, retaining the cheapest
successful plan across groundings. Static conditions filter candidates; achievable
conditions are left for regression. Each entity local also contributes a live
existence requirement, including unused locals. Goal truth therefore quantifies
over live known entities, and regression retains these liveness conditions.
Constants retain their ordinary identity semantics and may refer to dead entities.

Identity-specific goals use constants:

```text
RelationTargetIs(Photo42, ContainedBy, Actor)
```

The two cases share the same substitution machinery. Fungibility is a free
variable; identity is a constant.

## Regression semantics

Functional assignment, interference, QSIM, and boundary-aware locus regression
are specified in [regression.md](regression.md). Those rules apply after
effect-goal unification and use only the closed state algebra.

## Cost and search order

Search uses bounded recursive regression and compares candidate plan costs.
`CostModel` receives the actor, affordance,
partial or complete grounding, and world:

```text
cost(actor, affordance, grounding, world)
```

This supports actor-specific preferences and input-sensitive choices without
placing cost in the affordance schema. Defer heuristic search until measured search
cost warrants it; any heuristic must be admissible for the mixed boolean/QSIM model.

## Termination

The search is total:

- a visited set keys nodes by a normalized formula plus substitution;
- a depth bound caps plan length;
- a settled-node budget caps pathological branching;
- locus witnesses bound path expansion and incremental branch products;
- gauge regression has a repetition bound;
- candidate enumeration is finite and knowledge-scoped.

It returns a plan or `None`, never an unbounded search. Hitting a configured
bound emits a warning so `None` from search exhaustion is operationally distinct
from an ordinary unreachable goal.

## Execution and replanning

The planner proposes steps whose inputs are ground when their turn arrives. The
driver executes each through the app's shared affordance implementation. A stale
or destroyed input fails live-state
revalidation and triggers replanning before applicability is established. A
deterministic refusal after live inputs, an admitting gate, and true guards is a
contract violation, reported as an error that stops the pursuit without
exclusion. A contested failure excludes that exact `(affordance, actor, inputs)`
grounding for the current search and replans from live world state.
Opaque affordances never enter the effect index.

Committed earlier effects remain in the world, so replanning begins from the
actual partial result. A different grounding of the same affordance remains
available.

## Falsifiability

Each concrete affordance needs an executable oracle:

1. ground live inputs across representative applicable states;
2. prove refusal when a declared guard is false;
3. for a deterministic affordance, prove that admitting gate plus true guards
   commits rather than refusing;
4. execute the real handler and validate all returned results;
5. verify every advertised slot assignment, including the derived locus of the
   moved root and every post-commit descendant for `SetLocus` or `ClearLocus`;
6. verify movement to a strictly different registered region in each advertised
   gauge direction;
7. verify that effects advertised as unconditional hold for every successful
   outcome.

Structural executor failures in an applicable deterministic case fail the oracle.
Registration can validate schema contradictions, but it cannot prove arbitrary
Rust handler behavior; the oracle is the behavioral half of the contract.

Planner tests then run generated plans through those same handlers and assert the
goal condition in the resulting world. Comparing against a hand-written plan is
insufficient because several correct plans may exist.

## Forward reference planner

> Status: labels and the D4.8 search built; query validation and the D4.9
> entry point not built. The regression planner above stays the production planner until the
> forward planner replaces it.

The forward planner implements D4.8 and D4.9 of the
[planning proofs](../../proofs/affordance-planning/README.md). `musce_agency::plan`
holds its occurrences (`StepId`), planned inputs (`PlanArgument::Known` or
`ResultRef`), and the result store (`Bindings`, filled from each successor's
outcome). `admitted` applies the planning admission rule: a mode in the query's
`Policy`, Entity parameters only, no gauge condition, gauge effect,
non-Entity local, or non-Entity `Distinct` constant, and a `SetRelation` on the
same source term for each relation-presence constraint, whose target would
otherwise branch over every live entity. `Query::labels` builds the
applicable labels at a modeled node: each admitted schema with each tuple of the
input's Known values and a `ResultRef` to every earlier declared result, each
resolved through the store, then checked by `AffordanceRegistry::blocked` at the
node over the query's witness domain, then against the exclusions. A reference
and an equal Known value stay two labels. A prefix result missing from the store
is `PlanError::MissingBinding`.

`Query::search` is D4.8's depth-first traversal from the world's root node. It
reads the goal at each node over the query's witness domain and keeps a route
when the goal holds and the route is cheaper than the best so far. At the
horizon it stops. Otherwise each label gets its weight from the app's `Weights`
(the snapshot, the planned prefix, and the planned action, never the modeled
state) and its canonical successors, each recorded in the result store before
the search descends. The answer is `Ok(Some(Route))`, `Ok(None)` for no route,
or `Abort`: `Exhausted` discards any route found, and a successor error or a
cost past `u64` is an error.

## Relation to the other docs

- [preconditions.md](preconditions.md): the condition algebra, term scopes, and
  candidate binding.
- [regression.md](regression.md): assignment, gauge, and derived-locus regression.
- [affordances.md](affordances.md): concrete schemas and grounded execution.
- [execution.md](execution.md): result-aware execution and contested replanning.
- [../gauges.md](../gauges.md): QSIM readings, targets, and directions.
- [../actions.md](../actions.md): the structural executor below successful acts.

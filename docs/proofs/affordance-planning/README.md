# Affordance planning specification and proof

> Status: Layer 0 reviewed through T6.1, including guided search, travel,
> rebased execution and the travel corollary. [Lean coverage](lean-coverage.md)
> separates machine proofs from the paper results T4.7 to T4.10.
> [Production correspondence](implementation-correspondence.md) records
> the narrower Rust contracts. [Extension 1](#extension-1) is reviewed
> on paper through transitions and planning. Execution remains open.

This package defines the intended predicate, planning, and execution contract for
`musce_action` and `musce_agency`. It is the implementation target. Architecture
documents describe the shipped system; differences are recorded explicitly here.

## Objective

For every valid query in the defined API, exhaustive search must find a modeled
successful route within the query's declared domains and horizon if and only if
one exists there, and return a route of minimum supplied cost. That search is the
reference baseline. The planning entry point keeps the same soundness and
completeness and gives up the minimum for feasibility: it returns a successful
route at its exact cost, not the cheapest one. Execution must resolve actual arguments
and check current applicability before each step. Continuation must be justified
against observed state.

The target theorem concerns routes through declared successful transitions. It does
not assert that a handler realizes every permitted successor, that failed
attempts preserve state, or that repeated attempts eventually achieve the goal.
The proof must cover arbitrary finite declarations and their valid compositions,
not just affordances or formulas present in the reference application.

Observation sufficiency (O2) requires retained observations to distinguish every
fact used to justify a continuation. Section 5 gives the spec-level discharge for
the reference validator (D5.4, T5.4); per-app reduced validators owe their own
invariance proofs. Section 6 chains the section results into the combined
theorem C1 (T6.1) under the named premises of D6.1, whose production status the
[implementation correspondence](implementation-correspondence.md) maps.
The [functionality audit (L0)](language-coverage-audit.md) is
re-scoped to the core: L0.2 (state/Symbol-Text correlation) and L0.3 (Text
equality) are closed in the inexpressibility sense by the one-value-sort boundary (no
such input sort), and only the L0.4 disjunction boundary remains, discharged per
intended condition. The L0.5 gate is decided (Section 5, register step 6): state is
a product of gauge enums, so no Symbol/Text state slot is planned and categorical
tests move to Extension 1 gauge equality atoms.

## Agreed contract

- Categorical predicates retain typed terms, existential joins, aliasing,
  component presence, functional relations, derived locus, and existence.
- Layer 0 carries no gauge atoms or effects. Ordinal state returns with
  Extension 1: measure chains (direction effects, one-sided goals) and state
  attributes (named states, set-to effects), each with its own obligations in
  the [rework register](rework-register.md).
- Plans refer to concrete Entity values or results of earlier action
  occurrences through `PlanArgument`. Execution resolves these into the shared
  concrete action interface. Only Create establishes freshness.
- The app supplies costs and owns effort estimates, success measurements,
  learning, defaults, and adjustments. Its cost callback receives concrete Known
  values or unresolved ResultRef inputs. Costs are fixed for one query. Macros
  and schemas carry no weight hints or runtime success percentages.
- Actual state is authoritative after every attempt. Failed predictions require
  observation and replanning. Arbitrary failures need no exhaustive effect list.
  Validation and programming errors remain explicit errors.
- Search bounds and work exhaustion are visible. No completeness claim may turn
  exhausted work into a proof that a route does not exist.

## Layer 0 decisions

These record specification and proof decisions, not shipped implementation: the
production correspondence and composition remain open; the written Section 5
specification and proofs are approved (register step 6). Decisions 1 and 2
and the grammar half of decision 3 are approved through the Section reviews (register
steps 1 through 4), meaning their specification and proofs are approved, not that the
code exists. Decision 3's
discharge policy and decision 4 are recorded at and approved with step 5: the core adds no category constructor and the no-disjunction
grammar is already approved (C-D1.4, step 1), but the reviews never weighed these
policies. The [rework register](rework-register.md) and the section
theorems carry the detail; Section 4's later revisions are in the
[planning rework register](rework-register-planning.md).

1. One value sort: Entity. Terms, atoms, and effects are Entity-only
   (C-D1.1, C-D1.4, C-D1.7). Text and Symbol stay execution-layer wire and handler
   types the logic never sees.
2. The layering decision is made, not deferred: the Section 1 through 4 specification
   and proofs carry no gauge atoms or effects; the ordinal state layer returns later as
   Extension 1 with conservativity (unproved) plus cross-layer obligations.
3. No disjunction (L0.4) is a standing core boundary (grammar approved, C-D1.4).
   Recorded at step 5: discharged per intended
   condition by a sensor, planner search over action variants, or app-side goal
   splitting; a condition that fits none of these is evidence against the boundary,
   not a reason to add a constructor.
4. Recorded at step 5: category-as-entity is deferred, additive and syntax-free,
   admitted only when a concrete within-plan need appears.

## Extension 1

The [Layer 1 register](rework-register.md#layer-1-decisions) records the
agreed design. Review each part before implementing the corresponding rules.

| Part | Status | Review questions |
| --- | --- | --- |
| 1. [State vocabulary and evaluation](x1-01-state-and-evaluation.md) | Reviewed on paper | Check reader conformance before using X1-T2.4. |
| 2A. [Action goals](x1-02-planning.md#x1-d25-queries-edges-and-goals) and [selection](x1-02-transitions.md#x1-d21-two-uses-of-a-declaration) | Reviewed on paper | Which resolutions complete an action request? |
| 2B. [Transitions](x1-02-transitions.md) | Reviewed on paper | How does commit validation check fixed inputs and result roles? |
| 2C. [Search and cost](x1-02-planning.md) | Reviewed on paper | When does a changed successor require repricing? |
| 3. Execution and progress | Next discussion | How does the driver distinguish a surprise from a broken promise? Check achievement before cleanup, decide when to keep a suffix, extend C1 and bound progress under interference for [C2](06-composition.md#d62-endpoint-pursuit-c2-form-only-owed-by-extension-1). |

Use the reference health gauge to check thresholds, a shirt and its colour
to check equality, and a consumable to check the timing of achievement.
The [obligations](obligations.md#extension-1) track the remaining evidence.

### Action goals

> Status: [X1-D2.5](x1-02-planning.md) is reviewed on paper. Rust accepts state goals only.

Support `Perform(action)` alongside state goals. The planner can find the
prerequisites, but satisfying the guards alone leaves the action undone.

- A habit can request `Perform(smoke())` directly. An app modeling nicotine
  levels can request the same action with urgency based on the actor's state.
  A goal to relieve a craving instead leaves the choice of remedy open.
- For `Perform(tell(carl_id, "hi"))`, goal construction resolves Carl through
  the actor's knowledge and keeps his ID across replans. Another Carl cannot
  silently replace him. The message is supplied execution data. A request
  for any matching person leaves the choice of witness open.

Pair a partial action with a formula over its inputs. Keep supplied bindings
fixed and let the planner fill open Entity inputs. Check the goal's constraints
alongside the action's guards. A guard applies to every use of the action.
A constraint such as `Distinct(item, favourite)` applies to this request.

The reference [tell verb](../../../musce_ref/src/verbs/social.rs) has no
registered action schema yet. The [current planner](../../../musce_agency/src/plan.rs)
excludes actions with Text inputs even when the caller supplies the text.
In the execution discussion, settle which outcomes complete one request
and when a repeated offer starts a new one.

### Action selection

> Status: [X1-D2.1](x1-02-transitions.md) is reviewed on paper. Execution remains open.

A strike can lower health as intended while leaving a guard alive. If the
next step depended on the guard dying, replan. Another strike may still
be useful. The app can offer separate affordances for different uses of
one action and reflect experience in future weights.

### Outcomes and hypothetical state

[Result roles and templates](x1-02-transitions.md) determine what the next
step can refer to and what the planner predicts about each new entity.
Section 3 must handle an actual result that differs from the prediction.

### Search and cost

[Guided search](x1-02-planning.md#x1-d27-guided-procedure) prices each
successor. The app sets a default step cost, search and improvement budgets
and an optional plan cap. With `max_plans = 1`, the first plan wins.
Different predicted outcomes for the same planned actions count once.
The result identifies why search stopped even when it returns a route.

## Construction plan

Write and review one section at a time. Each section contains numbered definitions,
theorem statements, assumptions, proofs, and implementation obligations. Pseudocode
specifies algorithms independently of their eventual Rust implementation.

| Section | Deliverable | State |
| --- | --- | --- |
| 1 | [Language and domains](01-language-and-domains.md), with [evaluation proof](01-evaluation-proof.md) | Entity-only core; approved (register step 1) |
| 2 | [Transitions](02-transitions.md), [native construction](02-native-closure.md), and [proof](02-transition-proof.md) | Entity-only core; approved (register step 2) |
| 3 | [Arguments and allocation](03-arguments-and-allocation.md), [finite representation](03-finite-representation.md), and [proof](03-representation-proof.md) | Entity-only core; C-T3.4 relabeling lemma (over completed traces; pins `N union B union E`, exclusions, weights, frontier; allocation canonicalization under C-T3.6, merging deferred), C-T3.5 on the exact unreduced representation, Text/Symbol equality retired; checks passed; four review rounds applied; approved (register step 3) |
| 4 | [Bounded planning](04-bounded-planning.md), [reduced planning](04-reduced-planning.md), and [proof](04-planning-proof.md): soundness, completeness, costs, termination, and budgets; [guided search](04-guided-search.md), [estimators](04-estimators.md), and proofs ([search](04-guided-search-proof.md), [relaxation](04-relaxation-proof.md), [relevance](04-relevance-proof.md)) at the entry point; [walks](04-walks.md) and [proof](04-walks-proof.md) for a request over rooms | Entity-only core; search over the exact unreduced representation; T4.6 covers canonical search. Guided search and travel reviewed on paper (P6) |
| 5 | [Execution](05-execution.md) and [proof](05-execution-proof.md): dispatch, commit boundary, actual result binding, continuation, observation sufficiency, replanning, and error boundaries | New construction over the core; D5.1 to D5.6, T5.1 to T5.4; O2 spec-level discharge; checks passed; reviewed and approved (register step 6) |
| 6 | [Composition](06-composition.md), [proof](06-composition-proof.md), and [implementation correspondence](implementation-correspondence.md): named composition premises, the combined theorem, the deferred C2 form, and the coverage map | New construction; D6.1, D6.2 (Extension 1 form), T6.1 (C1), and the criterion-6 map; checks passed; reviewed and approved (register step 7); guided and travel cases reviewed |

Maintain the [obligation register](obligations.md). An open obligation stays an
explicit premise. Record the next section here so work can resume across sessions.

Use Sol for source mapping and Terra for bounded proof checks where practical.

Prioritize accuracy, focus, and complete logical coverage. Retain notation and
assumptions needed for precision. Cite primary sources where they support an
argument. Defer language simplification; remove repetition and unrelated material.
Use pseudocode and, when useful, small Python standard library checks. Use Rust
only to check the real implementation. State the checked domain: finite checks
support an arbitrary-size proof but cannot replace it.

## Completion criteria

1. Every required engine concept has a representation. Every intended constructor,
   domain, and composition has a meaning. A grammar alone does not prove adequacy.
2. Every algorithm has stated assumptions and a proof against that meaning.
3. Every finite representation preserves the observations needed by truth,
   transitions, argument identity, exclusions, and costs.
4. Every assumption has an owner and a way to check conformance where possible.
5. The combined theorem has no unresolved proof dependencies. Any necessary
   functionality restriction has explicit user approval.
6. A coverage map identifies the production obligations without claiming that
   the specification proves arbitrary Rust handlers or the existing planner.
7. Formalization coverage maps every required definition and theorem to its Lean
   counterpart ([coverage map](lean-coverage.md)), with matching domains, premises, and conclusion, directly or
   through a proved bridge. A narrower result or a result with stronger premises
   remains partial until that bridge supplies the documented claim.

Proof status uses **open**, **written**, and **reviewed**. Written means a complete
argument is present under its stated assumptions. Reviewed means the argument
has also received a separate critical pass. Neither means machine checked.
Implementation status is recorded separately.

### Lean completion gate

The Lean target covers Sections 1 through 6 and culminates in C1, independently
of production Rust correspondence. The Layer 0 tree lives in `proofs/L0/`
(build with `lake build L0`); `proofs/Planning/` is reserved for the future
Layer 1 model. Specification approval, a successful build,
and theorem names do not establish complete formalization coverage.

A section's formalization is complete only when its coverage satisfies criterion
7, every internal proof dependency is discharged, and a separate review checks
the definitions against the specification. Named external premises retain their
owners; a missing section result cannot become an assumed World or app contract.
The kernel checks must pass, and theorem dependency audits may contain only
`propext`, `Classical.choice`, and `Quot.sound`. In particular, no theorem may
depend on `sorryAx` or a custom axiom supplying an internal proof obligation.

Guided search and travel (D4.10 to D4.13, T4.7 to T4.10) are outside the
Lean target. For travel, `c1_travel` takes the level bounds, label scope
and prefix cost, derives the expanded action bound and applies `c1_route`
under live guards and terminal perception. For D4.9, C1 uses only T4.7's
soundness clause: `c1_route` takes a route of the model within the horizon at
its exact cost, which T4.7(1) gives on paper for D4.9's result, and `c1`
derives the same premises from T4.4 for D4.6. T4.7's completeness, termination,
and metering decide only whether NoRoute is correct, and T4.8's risk lies in an
estimator that a lazily grounded relaxation may replace. Both rest on their
paper proofs and finite checks. Mechanize T4.7 when D4.11's frontier changes
(for example, when merging lands), and T4.8 when the estimator construction
settles or a second Lemma B defect appears.

Boundary definitions carry mandatory Lean regressions.
`proofs/L0/BoundaryTests.lean`, imported from `L0.lean`, exercises the actual
`Schema`/`Query` definitions; for each gap the boundary closes it holds a
negative case rejecting the failure and a positive case admitting a
well-formed counterpart, so rejecting everything cannot pass. Restoring any
faulty definition must make a regression fail;
`checks/mutation_boundary.py` verifies this by applying each historical
mutation, asserting the build rejects it, and attributing the rejection to
a site. A mutation expected at the regression site must fail in
`L0/BoundaryTests.lean` with the model files still compiling; a build that
only the model's own proofs reject (a definition load-bearing in a bridge,
like `Term.fixedUnder` in `resolveEffects_fixes`) is labeled as such and
does not count as regression coverage. The mutation checks supplement the
Lean regressions, never replace them.

Finite sets establish finiteness. A claim about a terminating enumeration also
requires a terminating procedure and proof that it emits exactly the specified
choices. Coverage must retain the labels, bindings, frontier, observations, and
weights required by the documented claim. The
remaining coverage must be tracked separately from specification approval and
production conformance.

## Scope after review

C-T3.6 and T4.6 cover canonical allocation on completed routes under the
frontier and gate assumptions. They grant no permission to merge nodes.
The entry point uses T4.7 and T4.8 for guided search. T4.9 and T4.10 extend
that argument to travel and knowledge rungs. None promises the cheapest
route. C1 uses soundness of the selected labels and their exact cost.

The driver checks support at each dispatch and evaluates success over
terminal perception. A quiet run from the original root requires a matching
initial observation and frontier and no outside commit through the final read. The Rust driver accepts only
canonical allocations and publishes bindings only after support. See the
[map](implementation-correspondence.md) for the boundaries of this claim.

Extension 1 owns gauge planning and C2. A future node merge needs D4.7's
congruence proof before use.

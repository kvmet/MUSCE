# Affordance planning specification and proof

> Status: Layer 0 specification and proofs approved through Section 6 (not
> shipped implementation): Sections 1 through 4 rewritten to the core, Section 5
> (execution) and Section 6 (composition: the combined theorem, the deferred C2
> form, and the implementation correspondence map) as approved new construction
> (register steps 6 and 7). Track
> progress in the [rework register](rework-register.md). The
> Layer 0 rework (register steps 1 through 7) is approved. The guided search
> entry (D4.4's `Route`, D4.9, D4.10, D4.11, T4.7, T4.8) and T6.1's `Route` case
> are written, pending review, outside the Lean target (P6), with D4.10.2's
> relevant groundings and T4.8's Lemmas D through F. D5.3's rebased witness,
> D5.6's `Stale`, D6.1's premises 4 and 5, and T5.2(3) and T6.1(2) over a
> rebased route are revised, pending review. Production implementation
> correspondence is mapped, not met.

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

The gauge-internal design decisions in
[layered-language-opinion.md](layered-language-opinion.md) (the measure versus
state-attribute split, conforming readers, and raw-constant exclusion with the
one-sided interior threshold proof) are Extension 1's to ratify when it is designed;
they are agreed direction, not approved specification, and are tracked in the [rework register](rework-register.md)'s
Extension 1 obligations.

## Construction plan

Write and review one section at a time. Each section contains numbered definitions,
theorem statements, assumptions, proofs, and implementation obligations. Pseudocode
specifies algorithms independently of their eventual Rust implementation.

| Section | Deliverable | State |
| --- | --- | --- |
| 1 | [Language and domains](01-language-and-domains.md), with [evaluation proof](01-evaluation-proof.md) | Entity-only core; approved (register step 1) |
| 2 | [Transitions](02-transitions.md), [native construction](02-native-closure.md), and [proof](02-transition-proof.md) | Entity-only core; approved (register step 2) |
| 3 | [Arguments and allocation](03-arguments-and-allocation.md), [finite representation](03-finite-representation.md), and [proof](03-representation-proof.md) | Entity-only core; C-T3.4 relabeling lemma (over completed traces; pins `N union B union E`, exclusions, weights, frontier; prefix canonicalization and merge both open for Section 4), C-T3.5 on the exact unreduced representation, Text/Symbol equality retired; checks passed; four review rounds applied; approved (register step 3) |
| 4 | [Bounded planning](04-bounded-planning.md), [reduced planning](04-reduced-planning.md), and [proof](04-planning-proof.md): soundness, completeness, costs, termination, and budgets; [guided search](04-guided-search.md), [estimators](04-estimators.md), and proofs ([search](04-guided-search-proof.md), [relaxation](04-relaxation-proof.md), [relevance](04-relevance-proof.md)) at the entry point; [walks](04-walks.md) and [proof](04-walks-proof.md) for a request over rooms | Entity-only core; search over the exact unreduced representation; D4.7 records the open prefix-canonicalization and merge obligations; pre-rewrite review re-anchored; finite checks passed; reviewed and approved (register step 4); guided search and walks written, pending review, outside the Lean target (P6) |
| 5 | [Execution](05-execution.md) and [proof](05-execution-proof.md): dispatch, commit boundary, actual result binding, continuation, observation sufficiency, replanning, and error boundaries | New construction over the core; D5.1 to D5.6, T5.1 to T5.4; O2 spec-level discharge; checks passed; reviewed and approved (register step 6) |
| 6 | [Composition](06-composition.md), [proof](06-composition-proof.md), and [implementation correspondence](implementation-correspondence.md): named composition premises, the combined theorem, the deferred C2 form, and the coverage map | New construction; D6.1, D6.2 (Extension 1 form), T6.1 (C1), and the criterion-6 map; checks passed; reviewed and approved (register step 7); premise 2's entry case and T6.1's `Route` case pending review |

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

## Resume point

The Layer 0 rework is complete: Sections 1 through 6 are approved. Section 6
(register step 7) added D6.1's five named premises (Sections 1 through 5
applied; the search, D4.6 complete traversal or D4.9's entry under T4.7, the
second pending review; O1; the D5.2 commit interval; the reference validator), D6.2's C2 pursuit form deferred to Extension 1, T6.1 (C1:
ObservedSuccess implies goal truth in the terminal observation and a
re-anchored modeled route at the returned cost, with the anti-strengthening
limits as part of the claim), and the
[implementation correspondence](implementation-correspondence.md) map with
per-definition statuses and closure conditions.
The L0.5 gate was decided at step 6: state is a product of gauge enums, so
categorical tests are Extension 1 state-attribute gauges with equality atoms, and
no Symbol or Text state slot exists.
Sections 1 through 4 are rewritten to the core and approved. The step-4 rewrite resolved the
`04-*.md` citations to C-numbering and dropped the Text/Symbol residue; old
D3.7 (Text equality classes) and old T3.4 (Text representation) stay retired,
with C-D3.7 (identity reduction conditions and the witness floor) and C-T3.4
(the relabeling lemma) new under those numbers. D4.7 records the prefix-canonicalization continuation proof, discharged in
C-T3.6's restricted form (written, pending review), and the merge congruence
criterion, which stays open (register P4); the reference procedure uses neither.
D4.8 is a reduced procedure that uses C-T3.6 under its premises, with its
correspondence T4.6 (written, pending review). D4.9 is the planning entry
point: it rejects a query that fails premise 1 and otherwise runs D4.11, a
guided search over D4.8's successors with D4.10's estimator, which T4.7 and
T4.8 prove sound and complete against D4.6 without the minimum (written,
pending review).
T6.1 stands on the approved rework for `Optimal`; its `Route` case rests on
T4.7 and T4.8. Travel adds T4.9 and T4.10. The
[travel corollary](06-composition-proof.md#t61-travel-corollary) is pending review.
Section 5's continuation is revised, pending review: each step's witness is
the last supporting successor rebased onto the world the step reads, so other
actors may commit between turns, and a step with no successor at its witness
is `Stale`. T6.1(2) then concludes a rebased route at the returned cost, and a
route from the root when nothing commits between steps
([rework register](rework-register.md)).

Section 4 proves bounded nominal route completeness and minimum supplied cost
for the reference search, and soundness and completeness without the minimum
for the entry point, with explicit exhaustion and errors. Execution must resolve actual Values and justify continuation from
observed results and state; a modeled route does not guarantee its chosen outcome.

Production implementation and further minimization follow review of the complete
package. No package manager changes are part of this proof work.

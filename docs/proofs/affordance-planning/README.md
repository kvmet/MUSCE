# Affordance planning specification and proof

> Status: Layer 0 specification and proofs approved through Section 4 (not shipped
> implementation); step 5 (Layer 0 decision list,
> Extension 1 obligations, audit re-scope) recorded and awaiting review. Track
> progress in the [rework register](obligations.md#layer-0-rework-register). Sections
> 1 through 4 are rewritten to the core and approved. The
> combined theorem and production implementation are not proved.

This package defines the intended predicate, planning, and execution contract for
`musce_action` and `musce_agency`. It is the implementation target. Architecture
documents describe the shipped system; differences are recorded explicitly here.

## Objective

For every valid query in the defined API, exhaustive search must find a modeled
successful route within the query's declared domains and horizon if and only if
one exists there, and return a route of minimum supplied cost. Execution must resolve actual arguments
and check current applicability before each step. Continuation must be justified
against observed state.

The target theorem concerns routes through declared successful transitions. It does
not assert that a handler realizes every permitted successor, that failed
attempts preserve state, or that repeated attempts eventually achieve the goal.
The proof must cover arbitrary finite declarations and their valid compositions,
not just affordances or formulas present in the reference application.

Execution and the combined theorem remain blocked on observation sufficiency
(O2): retained observations must distinguish every fact used to justify a
continuation. The [functionality audit (L0)](language-coverage-audit.md) is
re-scoped to the core: L0.2 (state/Symbol-Text correlation) and L0.3 (Text
equality) are closed in the inexpressibility sense by the one-value-sort boundary (no
such input sort), and only the L0.4 disjunction boundary remains, discharged per
intended condition. The L0.5 category/signature intended-API decision stays open for
Section 5. O2 is an open proof obligation,
not a guarantee supplied by Sections 1 through 4.

## Agreed contract

- Categorical predicates retain typed terms, existential joins, aliasing,
  component presence, functional relations, derived locus, and existence.
- Layer 0 carries no gauge atoms or effects. Ordinal state returns with
  Extension 1: measure chains (direction effects, one-sided goals) and state
  attributes (named states, set-to effects), each with its own obligations in
  the rework register.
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
production correspondence, execution, and composition remain open. Decisions 1 and 2
and the grammar half of decision 3 are approved through the Section reviews (register
steps 1 through 4), meaning their specification and proofs are approved, not that the
code exists. Decision 3's
discharge policy and decision 4 are recorded at step 5 (this file and the register,
pending step-5 approval): the core adds no category constructor and the no-disjunction
grammar is already approved (C-D1.4, step 1), but the reviews never weighed these
policies. The [rework register](obligations.md#layer-0-rework-register) and the section
theorems carry the detail.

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
they are agreed direction, not approved specification, and are tracked in the register's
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
| 4 | [Bounded planning](04-bounded-planning.md) and [proof](04-planning-proof.md): soundness, completeness, costs, termination, and budgets | Entity-only core; search over the exact unreduced representation; D4.7 records the open prefix-canonicalization and merge obligations; pre-rewrite review re-anchored; finite checks passed; reviewed and approved (register step 4) |
| 5 | Execution: applicability, outcomes, observation, continuation, replanning, and error boundaries | Planned |
| 6 | Composition: combined theorem, endpoint pursuit, implementation correspondence, and coverage audit | Planned |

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

Proof status uses **open**, **written**, and **reviewed**. Written means a complete
argument is present under its stated assumptions. Reviewed means the argument
has also received a separate critical pass. Neither means machine checked.
Implementation status is recorded separately.

## Resume point

Next: register step 5 review and approval. It recorded the Layer 0
decisions (this README), the Extension 1 obligations with their gauge-internal
design decisions held for Extension 1 (obligations.md), and the audit re-scope
(L0.2/L0.3 closed by the one-value-sort boundary; their sort-split and
Text-elimination arguments relabeled as the historical T1.4 in git `ebce627`; L0.4
standing). Sections 1 through 4 are rewritten to the core and approved.
The step-4 rewrite resolved the
`04-*.md` citations to C-numbering and dropped the Text/Symbol residue; old
D3.7 (Text equality classes) and old T3.4 (Text representation) stay retired,
with C-D3.7 (identity reduction conditions and the witness floor) and C-T3.4
(the relabeling lemma) new under those numbers. Search reductions are open:
D4.7 records the prefix-canonicalization continuation proof and the merge
congruence criterion (register P4); the reference procedure uses neither.
After step 5 approval comes Section 5: actual result
binding, commit-boundary
observation, applicability, continuation validation, and replanning. The
Layer 0 rework must be fully approved before the combined theorem, which
remains in Section 6.

Section 4 proves bounded nominal route completeness and minimum supplied cost,
with explicit exhaustion and errors. Execution must resolve actual Values and justify continuation from
observed results and state; a modeled route does not guarantee its chosen outcome.

Production implementation and further minimization follow review of the complete
package. No package manager changes are part of this proof work.

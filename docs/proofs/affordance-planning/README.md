# Affordance planning specification and proof

> Status: specification under construction. Section 1 has a reviewed proof;
> the combined theorem and production implementation are not proved.

This package defines the intended predicate, planning, and execution contract for
`musce_action` and `musce_agency`. It is the implementation target. Architecture
documents describe the shipped system; differences are recorded explicitly here.

## Objective

For every valid query in the defined API, exhaustive search must find a modeled
successful route within the specified horizon if and only if one exists, and
return a route of minimum supplied cost. Execution must resolve actual arguments
and check current applicability before each step. Continuation must be justified
against observed state.

The target theorem concerns routes through declared successful transitions. It does
not assert that a handler realizes every permitted successor, that failed
attempts preserve state, or that repeated attempts eventually achieve the goal.
The proof must cover arbitrary finite declarations and their valid compositions,
not just affordances or formulas present in the reference application.

## Agreed contract

- Categorical predicates retain typed terms, existential joins, aliasing,
  component presence, functional relations, derived locus, and existence.
- Gauges have optional ordinal readings in `0..255`. The authored vocabulary
  uses Min, Max, Up, Down, and availability. Unmentioned state is preserved in
  the predicted successful transition. No interior landmarks or explicit Stay
  list is required.
- Repeated successful Up can reach Max; Down can reach Min. The proof must state
  the applicability, resource, and progress assumptions for that conclusion.
- Plans may refer to concrete values or typed results of earlier action
  occurrences through `PlanArgument`. Execution resolves these into the shared
  concrete action interface. Only Create establishes freshness.
- The app supplies costs and owns effort estimates, success measurements,
  learning, and adjustments. Costs are fixed for one query. Definitions contain
  no runtime success percentages.
- Actual state is authoritative after every attempt. Failed predictions require
  observation and replanning. Arbitrary failures need no exhaustive effect list.
  Validation and programming errors remain explicit errors.
- Search bounds and work exhaustion are visible. No completeness claim may turn
  exhausted work into a proof that a route does not exist.

## Construction plan

Write and review one section at a time. Each section contains numbered definitions,
theorem statements, assumptions, proofs, and implementation obligations. Pseudocode
specifies algorithms independently of their eventual Rust implementation.

| Section | Deliverable | State |
| --- | --- | --- |
| 1 | [Language and domains](01-language-and-domains.md), with [evaluation proof](01-evaluation-proof.md) | Reviewed under stated assumptions |
| 2 | State and transitions: final effects, frame, structural closure, derived state, and gauges | Planned |
| 3 | Planning arguments: producer identity, result bindings, freshness, finite representations, and substitution | Planned |
| 4 | Planning: exhaustive bounded procedure, soundness, completeness, costs, termination, and budgets | Planned |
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

Construct Section 2. Resolve structural closure and the preservation rule
together. Do not adopt restrictions on temporary
allocations, future numeric identities, or handler mutation order merely to make
a finite search proof easier. Their necessity remains to be established.

Production implementation and further minimization follow review of the complete
package. No package manager changes are part of this proof work.

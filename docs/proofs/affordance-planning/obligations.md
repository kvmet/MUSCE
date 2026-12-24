# Proof obligations

> Status: the rewrite to the Entity-only core is approved through step 7 of the
> [rework register](rework-register.md). Open obligations block the combined
> theorem. Production
> correspondence is not established by a written specification lemma.

## Register

| ID | Obligation | Owner | Proof state and remaining work |
| --- | --- | --- | --- |
| L0 | The language represents the required engine functionality, beyond covering its own constructors | Intended-API decision; Sections 1 through 6 | Re-scoped at step 5: L0.2 (state/Symbol-Text correlation) and L0.3 (Text equality) are closed in the inexpressibility sense by the one-value-sort boundary (no such input sort); L0.4's no-disjunction grammar is approved (C-D1.4), with its discharge policy recorded at and approved with step 5; the L0.5 gate is decided (step 6): state is a product of gauge enums, so categorical matching lives in Extension 1 state-attribute gauges and equality atoms, not a Symbol/Text state slot, and Text is payload-only; a future Symbol/Text state slot would be its own extension. [Audit](language-coverage-audit.md) re-scoped |
| L1 | Typed terms resolve uniquely; substitution preserves interpretation | Section 1 | C-T1.1/C-T1.2 reviewed and approved (step 1); pre-rewrite T1.1/T1.2 historical |
| L2 | Formula evaluation agrees with existential conjunction for all formula sizes | Section 1 | C-T1.3 through C-T1.5 reviewed and approved (step 1); pre-rewrite T1.3/T1.4 historical, T1.4's bounded check retired |
| L3 | Whole-input validation precedes truth-dependent short circuiting; evaluation errors remain errors | Public API implementation | Open correspondence; C-D1.6 and D4.1 specify the contract; production validation and error propagation violate it |
| L4 | Text-local coverage is explicit; current rejection cannot stand in for a domain proof | Sections 1 and 3 | Closed by the Layer 0 boundary: Text is outside the logic (see [layered-language-opinion.md](layered-language-opinion.md)); the elimination proof and public-syntax decision retired with the sort |
| O1 | Native reads and gauge observations are coherent and stable during evaluation | World and app reader contracts | Open correspondence; Section 1 assumes this contract |
| O2 | The observation used for continuation distinguishes every fact its proof uses | Sections 2 and 5 | Spec-level discharge written (step 6): D5.4 states the sufficient observation (full committed reads plus frontier, with the authority verdict and witness node as carried inputs) and the invariance criterion for reductions; T5.4 proves sufficiency, with bounded-model flipping pairs per variable read coordinate and no minimality claim, and checks/execution.py witnesses. Per-app reduced validators owe their own invariance proof; Extension 1 must re-prove T5.4 once gauge readings join the observation |
| S1 | Joint final effects, frame, native aliases, cascades, Focus, and locus have compatible semantics | Section 2 | Rewritten as C-D2.1 to C-D2.10 and C-T2.1 to C-T2.4; reviewed and approved (step 2) |
| S2 | Gauge appearance, disappearance, correlated readers, and dead subjects obey the modeled frame | Extension 1 and app conformance tests | Deferred to Extension 1; pre-rewrite nominal relation T2.4 reviewed at old numbering, app conformance remains separate |
| R1 | PlanArgument typing, producer scope, binding, liveness, and freshness compose | Section 3 | Rewritten as C-D3.1 to C-D3.5 and C-T3.1 to C-T3.3; reviewed and approved (step 3); execution checks remain E1 |
| R2 | Finite state representation preserves Entity identity multiplicities, costs, and exclusions (Text and Symbol equality retired with the sorts) | Section 3 | Rewritten as C-T3.4 (relabeling preserves the full planning contract; the sufficient merge criterion is an open obligation now owned by D4.7 and P4) and C-T3.5 (enumeration over the exact unreduced representation) under C-D3.8's app-owned weight contract; three step-3 review rounds applied; reviewed and approved (step 3) |
| R3 | Allocation and ordinary result domains cover the intended API without silent restrictions | Section 3 | Rewritten as C-D3.3 to C-D3.5 and C-T3.3 for the single-writer high-water contract; reviewed and approved (step 3); source conformance remains separate |
| P1 | Search enumerates every modeled candidate and successor within the query domain | Section 4 | Rewritten over the core (step 4): T4.1 to T4.3 cite C-D3/C-T3; C-T3.5 supplies exhaustive successor enumeration over the unreduced representation; first-goal truncation preserves the objective |
| P2 | Bounded search is sound, complete, terminating, and optimal for supplied costs | Section 4 | T4.3 and T4.4, reviewed pre-rewrite, re-anchored to the core at step 4, under exact arithmetic and terminating dependencies; reviewed and approved (step 4) |
| P3 | Enumeration consumes budget; exhaustion and negative results remain distinct | Section 4 | D4.4 to D4.6 and T4.5, reviewed pre-rewrite, re-anchored at step 4; production result and meter interfaces remain open |
| P4 | A search reduction is proved sound before the search uses it (D4.7) | Section 4 | Open: prefix canonicalization is discharged in C-T3.6's restricted form (written, pending review); merging owes the strengthened C-D3.7 condition 2 plus preservation proofs; the reference procedure uses neither; D4.8 uses C-T3.6 under its premises, with T4.6 (written, pending review); the entry point's guided search over D4.8's successors is P6 |
| P5 | A relation-presence constraint does not make search branch over every live identity | C-D2.4; D4.8 | Closed by planning admission (Section 1 preamble): a schema with a relation-presence constraint that no `SetRelation` on the same source term and relation pins executes but does not plan. No reference affordance declares one. Nominal (C-D2.4) still defines the unpinned case, so admitting it later is an addition |
| P6 | The entry point's guided search is sound and complete against the reference search without its minimum | Section 4 | Written, pending review: T4.7 proves D4.11 sound, complete, terminating, and metered for any estimator meeting D4.10.1, and T4.8 proves the delete relaxation meets it; finite checks passed ([guided search proof](04-guided-search-proof.md), [relaxation proof](04-relaxation-proof.md), [relevance proof](04-relevance-proof.md)); outside the Lean target by the [gate](README.md#lean-completion-gate), with T4.7(1) entering C1 as `c1_route`'s route premises; production implements D4.9 through D4.11, tested against D4.8's traversal ([correspondence](implementation-correspondence.md)). T4.9 and T4.10 carry the entry point to a run from a walk's end and to D4.13's request (written, pending review; [walks proof](04-walks-proof.md)); production does not implement them |
| E1 | Each executed step has resolved valid arguments and current authority and guards | Section 5 | Written (step 6): D5.1 dispatch and T5.1 dispatch agreement over the core; D5.2 binding rules; production correspondence implemented: the driver's execution store, item-1 resolution, and item-5 exclusion re-check ([implementation-correspondence.md](implementation-correspondence.md)) |
| E2 | Mismatches invalidate unsupported continuations; errors remain distinguishable | Section 5 | Written (step 6): D5.3 support test, D5.5 suffix discard, D5.6 taxonomy; T5.3 no-silent-continuation and distinctness; D5.3's rebased witness and `Stale` revised, pending review; production implements it ([implementation-correspondence.md](implementation-correspondence.md)) |
| C1 | Section theorems compose without strengthening modeled success into actual success | Section 6 | Spec-level discharge written (step 7): T6.1 chains T4.4 or T4.7 through T5.2 and T5.3 under exactly D6.1's five named premises, with the anti-strengthening limits stated as part of the claim; the `Route` case from T4.7 is pending review, and enters Lean as `c1_route`'s route premises (P6). Travel supplies scoped labels, level bounds and cost to `c1_travel` (pending review). Production premises open per [implementation correspondence](implementation-correspondence.md) |
| C2 | Repeated Up/Down reaches the endpoint under explicit progress and applicability assumptions | Section 6; effects are Extension 1 | Form stated as D6.2 (start in range with continued liveness and readability, progress, applicability and support, bounded reach of `Endpoint(s, g, Max)`; `Down`/`Min` is the order dual); proof owed by Extension 1 under X1 numbering; the rank lemma was pre-rewrite T2.5, reviewed at old numbering and preserved in checks/extension1_gauges.py; its applicability and support halves have no existing proof |

O2 is required by E2 and C1. Section 5 specifies the coherent actual result and
state observations at the committed boundary (D5.2, D5.3), including the
allocation frontier; raw gauge readings left the core with the sorts, so the
Layer 0 sufficiency statement (D5.4, T5.4) ranges over C-D1.3 reads and frontier
alone. A smaller observation is valid only under D5.4's invariance condition.
Extension 1 must enlarge the observation with the suffix's gauge readings and
re-prove T5.4 over the enlarged set. Current input liveness, authority, and
guards remain separate dispatch obligations (E1, D5.1).
This concerns modeled facts; it does not promise detection of every hidden handler
side effect. O1 supplies coherent reads, not their sufficiency for continuation.

## Restrictions requiring justification

The agreed endpoint-only gauge vocabulary (pre-rewrite; Extension 1 revises it
into measure chains and state attributes, see the [rework register](rework-register.md)) is the
selected language. Further restrictions are not granted by this document. In
particular:

- Future results must not be discarded because current planner inputs are
  concrete. Result provenance and value equality are separate concepts.
- Naming future objects through result references does not by itself prove that
  every temporary identity allocation must be declared, or that all other
  identity observations can be merged.
- Sparse effects do not prove gauges independent. A reader may observe other
  entities and may return a reading for a dead identity.
- A final-state structural model must account for native consequences. It must
  not silently require handler restoration steps or a particular mutation order.

Resolve technical details within the approved contract. Ask for a decision when
resolution would change the intended functionality or an app-facing obligation.

S2 conformance is observational: app readers own gauge behavior after death or
component removal. An undeclared change to an old gauge pair lies outside Nominal,
including after generic destruction, and triggers observation and replanning.
No universal absent reading or gauge-dependency metadata is assumed.

C-D3.8 defines the agreed weight interface on Known values and producer references
in a fixed query context. The app owns the assignment method and defaults;
affordance macros and schemas carry no weight hints. Production must extend the
current concrete Action cost interface to accept planned arguments.

## Evidence discipline

Keep executable checks reproducible within this package when introduced. Record
the command, checked domain, and result alongside the relevant theorem. Prior
finite experiments motivate obligations; the package must remain understandable
without ignored working files or a previous conversation.

For implementation correspondence, cite repository symbols and tests. Separate
source inspection, executed tests, and mathematical proof. A proof of the model
does not certify the current backward planner, handler callbacks, or app learning.

Section 1 (pre-rewrite D1/T1 set) received a Sol source-coverage review and a
Terra proof review. The reviews checked constructor coverage and T1.1 through
T1.5 under their assumptions. T1.4 received a later pass of its own, which
checked empty Entity domains, unused locals, ground Text atoms, and the
elimination rewrite, and which added the dependency recorded in L0; its bounded
model check was retired with it (git `ebce627`). The Layer 0 rewrite (C-D1,
C-T1) received two adversarial review passes with fixes applied, then a third
round with an independent re-audit and executable checks that found and fixed:
a false merge license in C-T1.4's implementation obligation, refuted by the
`exists x, y . Distinct(x, y)` twin countermodel in the same check that
confirms C-T1.4 renaming over 2,406,600 triples with zero mismatches
(`python3 docs/proofs/affordance-planning/checks/reduction.py`; checked
domain: identities of size 2, 3, and 4, formulas with at most two locals and
three conjuncts, one relation and one locus read, two components, canonical
domain only); per-local domain wording standardized to one domain per formula;
containment and its locus marker identified as the native reads that `Loc`
derives from; a required enumeration for knowledge-scoped domains; and a
definition of term availability. Approved (step 1). No
production correspondence test is claimed.

The pre-rewrite Section 2 received a Sol merits review and an independent
Terra validation of its final definitions, arguments, and finite checks; that
construction is preserved in git at `ebce627`. The Layer 0 rewrite (C-D2, C-T2)
removed the gauge clauses, the gauge relation and frame, and the ordinal
progress theorem, and received two adversarial reviews (diff-fidelity against
the preserved construction, and an independent audit) with fixes applied and
re-verified.
Executed Python checks and their exact coverage appear in
[Section 2](02-transition-proof.md); the preserved gauge checks appear in
`checks/extension1_gauges.py`. Production correspondence remains open.

The pre-rewrite Section 3 (D3/T1/T3, including the Text equality classes of old
D3.7) is preserved in git at `ebce627`. The Layer 0 rewrite (C-D3, C-T3) removed
the Text equality classes and Symbol result domains, replaced the Text
representation with identity reduction conditions and the witness floor (C-D3.7)
and the C-T3.4 relabeling
lemma, kept the allocation certificate theorem
(sort-free) as C-T3.3, and re-anchored the successor-enumeration theorem as
C-T3.5. Executable checks: `checks/arguments.py` was trimmed to Entity-only
resolution and allocation, and `checks/multiplicity.py` was added to falsify
C-T3.4's relabeling soundness, witness floor, and structure condition, and to
show that C-D3.7's merge conditions 1 and 3 alone admit truth-flipping merges.
Weighted
correspondence uses C-D3.8's agreed app-owned interface. Its exact checked
domains appear in [Section 3](03-representation-proof.md).

Section 4 received Sol source mapping and differential checks, followed by Terra
review of D4.1 through D4.6 and T4.1 through T4.5 under the pre-rewrite
numbering. That review covers bounded
nominal route search, exact supplied cost, first-goal truncation, and metered
errors and exhaustion. The step-4 rewrite re-anchored those theorems to the C
core over the exact unreduced representation and added D4.7's open reduction
obligations; its checked domains appear in [Section 4](04-planning-proof.md).

Step 5 changed no theorem. It recorded the Layer 0 decision list (grammar
approvals from steps 1 through 4; the L0.4 discharge policy and category deferral
as step-5 records), re-scoped
the audit (L0.2/L0.3 closed only in the inexpressibility sense by the one-value-sort
boundary, their pre-rewrite
sort-split and Text-elimination arguments relabeled as the historical T1.4 in git
`ebce627` and distinguished from the current C-T1.4 renaming-invariance lemma; the
L0.5 category/signature intended-API decision was left to Section 5 (decided at
step 6)), and confirmed
`checks/language_coverage.py` still runs while noting only its disjunction witness is
a live Layer 0 claim. It also renamed two register uses of "identity canonicalization"
to match C-D3.7's approved name (identity reduction conditions and the witness floor).

Step 6 wrote Section 5 (execution) as new construction; step 7 wrote Section 6:
D6.1's named composition premises, the C2 pursuit form deferred to Extension 1
(D6.2), the combined theorem T6.1, and the
[implementation correspondence](implementation-correspondence.md) map. Neither
step changed an approved theorem.

## Section 1 source coverage

| Source surface | Section 1 treatment |
| --- | --- |
| ValueSort, Value, Parameter, Term, OptionalEntity, Formula | C-D1.1 through C-D1.6 (Entity-only core; Text/Symbol are execution-layer sorts, deferred outside the logic) |
| RelationTarget, ComponentPresent, LocusOf, Exists, Distinct | C-D1.4 |
| GaugeAtLeast and GaugeAtMost over registered regions | Out of Layer 0; Extension 1 target (measure chains, state attributes) |
| SetRelation, ClearRelation, SetComponent, RemoveComponent | C-D1.7 syntax; C-D2.3 clauses and C-D2.6 to C-D2.10 construction |
| SetLocus, ClearLocus, ShiftGauge, Create, Destroy | C-D1.7 core effects (Create, Destroy, SetLocus, ClearLocus); ShiftGauge is Extension 1; fresh-allocation certification remains R3 |
| Min/Max and availability postconditions | Extension 1 (measure endpoints); old D2.3/D2.5 and T2.4 are pre-rewrite |
| PartialAction, Action, ActionResults, PlanArgument | Concrete Entity values and scope here; binding and execution proofs owed by Sections 3 and 5 |
| Gate and Deterministic, Contested, Opaque resolution | Applicability and outcome contracts owed by Sections 4 and 5 |

Repository anchors are [schema.rs](../../../musce_action/src/schema.rs),
[state.rs](../../../musce_action/src/state.rs),
[schema validation](../../../musce_action/src/perform/validation.rs), and
[plan.rs](../../../musce_agency/src/plan.rs). The runtime evaluator already
uses live Entity locals, registered Symbol locals, tagged values, and optional
entity comparisons. It rejects Text locals. The planner admits no non-Entity
local (Section 1 preamble), validates the whole goal, implements PlanArgument,
and reports every evaluation error as an error.
Raw evaluation does not validate Symbol membership in every supplied
binding; performer input/result validation supplies that check on its path.
These are correspondence gaps, not premises that remove cases from the model.

The reviewed proofs cover evaluation, nominal transitions, finite
representation, bounded search, execution, and their composition (T6.1) under
their stated contracts and the named assumptions of D5.2. Production
correspondence, mapped per definition in
[implementation correspondence](implementation-correspondence.md), and the
functionality audit remain open above.

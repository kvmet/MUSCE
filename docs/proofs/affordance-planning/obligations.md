# Proof obligations

> Status: the package is mid-rewrite to the Entity-only core. The
> [rework register](#layer-0-rework-register) tracks what is rewritten, under
> review, or approved. Open obligations block the combined theorem. Production
> correspondence is not established by a written specification lemma.

## Layer 0 rework register

The package is being rewritten to the Entity-only core proposed in
[layered-language-opinion.md](layered-language-opinion.md). The opinion doc's
recommended decisions are the working premises of the rewrite; each Section's
review is that step's approval gate. Old numbering (D1.x, T1.x, Sections
1 through 4) is preserved in git at `ebce627`. New core theorems use C-
prefixes (C-D1.1, C-T1.1, C-D3.1, C-T3.1); Extension 1 will use X1- prefixes,
so old-numbered citations in the audit and opinion docs never read ambiguously.
Sections 1 through 4 are renumbered: the core uses C-D/C-T, and Section 4 keeps
D4.x/T4.x for its own definitions and theorems while its Section 1 through 3
citations resolve to C-numbering or drop with the sort. Section 3 kept old
numbers for surviving definitions and retired old D3.7 (Text equality classes)
and old T3.4 (Text representation): C-D3.7
is now identity reduction conditions and the witness floor, not Text, and
C-T3.4 is the relabeling lemma; C-D3.8,
C-D3.9, and C-D3.10 are the pre-rewrite D3.8, D3.9, and D3.10 de-textured.

| Step | Scope | State |
| --- | --- | --- |
| 1 | Section 1: language and evaluation as the core; retire Text elimination and its sort_split check; add C-T1.4 renaming | Rewritten; three adversarial review rounds, fixes applied; reduction limits of C-T1.4 checked (checks/reduction.py); approved |
| 2 | Section 2: core effect list; move gauge clauses (old S2/T2.4) to the Extension 1 register, including the gauge-reader permissions the 02 files cite under old D1.3; those claims live in Extension 1 text, not in bare C-D1.3 citations | Rewritten as C-D2/C-T2; two adversarial reviews recorded, fixes applied and re-verified; approved |
| 3 | Section 3: representation over Entity identity and allocation, including the identity relabeling lemma and witness floor (C-T1.4 licenses relabeling; merging needs the open C-D3.7 criterion; checks/reduction.py and multiplicity.py refute over-broad merging); retire Text/Symbol equality machinery | Rewritten as C-D3/C-T3; Text/Symbol equality retired with the sorts (execution layer, not Extension 1); C-T3.4 proves relabeling preserves the full planning contract over completed traces (it pins `N union B union E`, exclusions, weights, and the frontier), prefix canonicalization awaits a continuation-preservation proof, the merge criterion is open, and C-T3.5 stays on the exact unreduced representation; arguments.py trimmed to Entity-only and multiplicity.py added; four review rounds (two adversarial, two user; exclusions/frontier/floor-necessity/checker-claims/prefix-license) applied and re-verified; approved |
| 4 | Section 4: bounded nominal route over the core | Rewritten over the core: Section 1 through 3 citations resolved to C-numbering, Symbol/Text/gauge residue dropped with the sorts, search stated over the exact unreduced representation; new D4.7 records the two open identity-reduction obligations (prefix canonicalization, merging) that no existing proof closes; T4.1's Text-comparison step replaced by C-D3.8 and the unnecessary renaming citation dropped; one adversarial review recorded (validation-clause attribution, orphaned Text-class residue, a C-D3.7 contract-list omission) and one user review (Known eligibility is candidate selection under C-D3.3, not query validity; the blanket membership check was removed), fixes applied and re-verified; approved |
| 5 | README and this file: Layer 0 decision list, Extension 1 obligations, audit re-scope; the audit's L0.2/L0.3 arguments rest on the old T1.4 and must cite it as historical (git `ebce627`) | README gained a Layer 0 decision list separating specification approvals (Entity one-sort grammar, the layering decision, the no-disjunction grammar, steps 1 through 4) from step-5 records (the L0.4 discharge policy, category-as-entity deferral), with the gauge-internal design decisions held for Extension 1; approved means specification and proofs approved, not shipped implementation. Audit re-scoped: L0.2/L0.3 closed in the inexpressibility sense by the one-value-sort boundary, their sort-split and Text-elimination arguments relabeled as the pre-rewrite T1.4 (git `ebce627`), distinct from the current C-T1.4 renaming-invariance lemma; L0.5 stays open for Section 5; the Language_coverage.py disjunction witness is the only live claim. One adversarial review and one user review (decision attribution, spec-versus-implementation wording, this row's table break) applied and re-verified. Pending user approval |

Extension 1 (ordinal state: measure chains with direction effects, state
attributes with set-to effects) owes, at minimum: conservativity over core
truth and core-atom transitions; evaluation, frame, and effect-alignment for
one-sided thresholds and equality atoms; the mixed case of set-to alongside
direction on one chain; correlated readers and reader stability (O1);
appearance, disappearance, and dead subjects under Destroy (old S2); the
comparative atom's frame and establishment rules, including sufficient
preconditions for direction effects; and goal satisfaction through either
preserved existing state or a justified establishing transition. Every condition
use needs a conforming reader; goal use does not require a producer at registration.

The gauge-internal design decisions (the measure versus state-attribute split,
conforming readers for condition use, and keeping raw level constants out of
formulas with the one-sided interior threshold proof) are
[layered-language-opinion.md](layered-language-opinion.md) recommendations,
ratified when Extension 1 is designed, not now: the Layer 0 core carries no
gauge atoms or effects, so none is approved specification. See the README's
Layer 0 decision list, which separates what Sections 1 through 4 approved from these.

The pre-rewrite gauge vocabulary leaves Layer 0 with Section 2's rework: the
gauge rows of old D2.3, the gauge relation and frame of old D2.5 together with
the old D2.2 reader permissions and Create-time availability claims, the
compatibility theorem of old T2.4, and the ordinal-progress rank lemma of old
T2.5. The C2 endpoint pursuit depends on that rank lemma. Like old D2.5, the
extension concerns finite ordinal action transitions; Kuipers's
[QSIM theorem](https://web.eecs.umich.edu/~kuipers/research/pubs/Kuipers-aij-86.html)
concerns abstractions of differential equations and supplies no proof of them.
The pre-rewrite gauge
checks are preserved and still executable in
[checks/extension1_gauges.py](checks/extension1_gauges.py): 32,896 clause-set
comparisons and 65,280 strict ordered-pair rank steps exhaust the old
endpoint-value semantics over readings `{None, 0..255}`, and 2 deliberate
mutants are detected; Extension 1's measure chains must re-derive them under X1
numbering or replace them.

Text and Symbol result machinery is not an Extension 1 obligation: the opinion
keeps them execution-layer wire and handler types the logic never sees, so the
pre-rewrite Text equality classes (old D3.7), their checks, and the Symbol result
domains retired with the sorts and are preserved in git. Within the core,
identity reduction conditions with the witness floor (C-D3.7) and the C-T3.4
relabeling lemma replace the Text representation. A future Symbol state slot (audit
L0.5) would be its own extension and owes a fresh representation and transition
proof; nothing in Layer 0 anticipates it.

## Register

| ID | Obligation | Owner | Proof state and remaining work |
| --- | --- | --- | --- |
| L0 | The language represents the required engine functionality, beyond covering its own constructors | Intended-API decision; Sections 1 through 6 | Re-scoped at step 5: L0.2 (state/Symbol-Text correlation) and L0.3 (Text equality) are closed in the inexpressibility sense by the one-value-sort boundary (no such input sort); L0.4's no-disjunction grammar is approved (C-D1.4), with its discharge policy recorded at step 5, pending approval; the L0.5 category/signature intended-API decision stays open for Section 5, and a future Symbol/Text state slot is its own extension. [Audit](language-coverage-audit.md) re-scoped |
| L1 | Typed terms resolve uniquely; substitution preserves interpretation | Section 1 | C-T1.1/C-T1.2 reviewed and approved (step 1); pre-rewrite T1.1/T1.2 historical |
| L2 | Formula evaluation agrees with existential conjunction for all formula sizes | Section 1 | C-T1.3 through C-T1.5 reviewed and approved (step 1); pre-rewrite T1.3/T1.4 historical, T1.4's bounded check retired |
| L3 | Whole-input validation precedes truth-dependent short circuiting; evaluation errors remain errors | Public API implementation | Open correspondence; C-D1.6 and D4.1 specify the contract; production validation and error propagation violate it |
| L4 | Text-local coverage is explicit; current rejection cannot stand in for a domain proof | Sections 1 and 3 | Closed by the Layer 0 boundary: Text is outside the logic (see [layered-language-opinion.md](layered-language-opinion.md)); the elimination proof and public-syntax decision retired with the sort |
| O1 | Native reads and gauge observations are coherent and stable during evaluation | World and app reader contracts | Open correspondence; Section 1 assumes this contract |
| O2 | The observation used for continuation distinguishes every fact its proof uses | Sections 2 and 5 | Open |
| S1 | Joint final effects, frame, native aliases, cascades, Focus, and locus have compatible semantics | Section 2 | Rewritten as C-D2.1 to C-D2.10 and C-T2.1 to C-T2.4; reviewed and approved (step 2) |
| S2 | Gauge appearance, disappearance, correlated readers, and dead subjects obey the modeled frame | Extension 1 and app conformance tests | Deferred to Extension 1; pre-rewrite nominal relation T2.4 reviewed at old numbering, app conformance remains separate |
| R1 | PlanArgument typing, producer scope, binding, liveness, and freshness compose | Section 3 | Rewritten as C-D3.1 to C-D3.5 and C-T3.1 to C-T3.3; reviewed and approved (step 3); execution checks remain E1 |
| R2 | Finite state representation preserves Entity identity multiplicities, costs, and exclusions (Text and Symbol equality retired with the sorts) | Section 3 | Rewritten as C-T3.4 (relabeling preserves the full planning contract; the sufficient merge criterion is an open obligation now owned by D4.7 and P4) and C-T3.5 (enumeration over the exact unreduced representation) under C-D3.8's app-owned weight contract; three step-3 review rounds applied; reviewed and approved (step 3) |
| R3 | Allocation and ordinary result domains cover the intended API without silent restrictions | Section 3 | Rewritten as C-D3.3 to C-D3.5 and C-T3.3 for the single-writer high-water contract; reviewed and approved (step 3); source conformance remains separate |
| P1 | Search enumerates every modeled candidate and successor within the query domain | Section 4 | Rewritten over the core (step 4): T4.1 to T4.3 cite C-D3/C-T3; C-T3.5 supplies exhaustive successor enumeration over the unreduced representation; first-goal truncation preserves the objective |
| P2 | Bounded search is sound, complete, terminating, and optimal for supplied costs | Section 4 | T4.3 and T4.4, reviewed pre-rewrite, re-anchored to the core at step 4, under exact arithmetic and terminating dependencies; reviewed and approved (step 4) |
| P3 | Enumeration consumes budget; exhaustion and negative results remain distinct | Section 4 | D4.4 to D4.6 and T4.5, reviewed pre-rewrite, re-anchored at step 4; production result and meter interfaces remain open |
| P4 | A search reduction is proved sound before the search uses it (D4.7) | Section 4 | Open: prefix canonicalization owes a continuation-preservation proof; merging owes the strengthened C-D3.7 condition 2 plus preservation proofs; no existing proof closes either; the reference procedure uses neither |
| E1 | Each executed step has resolved valid arguments and current authority and guards | Section 5 | Open |
| E2 | Mismatches invalidate unsupported continuations; errors remain distinguishable | Section 5 | Open |
| C1 | Section theorems compose without strengthening modeled success into actual success | Section 6 | Open |
| C2 | Repeated Up/Down reaches the endpoint under explicit progress and applicability assumptions | Section 6; effects are Extension 1 | Open pursuit theorem; local rank lemma was pre-rewrite T2.5, reviewed at old numbering and preserved in checks/extension1_gauges.py |

O2 is required by E2 and C1. Section 5 must specify coherent actual result and
state observations at the committed boundary, including allocation information
and raw gauge readings used by its continuation proof. A smaller observation is
valid only if equal observations justify the same continuation decisions. Current
input liveness, authority, and guards remain separate dispatch obligations (E1).
This concerns modeled facts; it does not promise detection of every hidden handler
side effect. O1 supplies coherent reads, not their sufficiency for continuation.

## Restrictions requiring justification

The agreed endpoint-only gauge vocabulary (pre-rewrite; Extension 1 revises it
into measure chains and state attributes, see the rework register) is the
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
current concrete GroundAction cost interface to accept planned arguments.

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
L0.5 category/signature intended-API decision stays open for Section 5), and confirmed
`checks/language_coverage.py` still runs while noting only its disjunction witness is
a live Layer 0 claim. It also renamed two register uses of "identity canonicalization"
to match C-D3.7's approved name (identity reduction conditions and the witness floor).

## Section 1 source coverage

| Source surface | Section 1 treatment |
| --- | --- |
| ValueSort, Value, Parameter, Term, OptionalEntity, Formula | C-D1.1 through C-D1.6 (Entity-only core; Text/Symbol are execution-layer sorts, deferred outside the logic) |
| RelationTarget, ComponentPresent, LocusOf, Exists, Distinct | C-D1.4 |
| GaugeAtLeast and GaugeAtMost over registered regions | Out of Layer 0; Extension 1 target (measure chains, state attributes) |
| SetRelation, ClearRelation, SetComponent, RemoveComponent | C-D1.7 syntax; C-D2.3 clauses and C-D2.6 to C-D2.10 construction |
| SetLocus, ClearLocus, ShiftGauge, Create, Destroy | C-D1.7 core effects (Create, Destroy, SetLocus, ClearLocus); ShiftGauge is Extension 1; fresh-allocation certification remains R3 |
| Min/Max and availability postconditions | Extension 1 (measure endpoints); old D2.3/D2.5 and T2.4 are pre-rewrite |
| PartialGrounding, GroundAction, ActionOutcome, PlanArgument | Concrete Entity values and scope here; binding and execution proofs owed by Sections 3 and 5 |
| Gate and Deterministic, Contested, Opaque resolution | Applicability and outcome contracts owed by Sections 4 and 5 |

Repository anchors are [schema.rs](../../../musce_action/src/schema.rs),
[state.rs](../../../musce_action/src/state.rs),
[schema validation](../../../musce_action/src/perform/validation.rs), and
[planner.rs](../../../musce_agency/src/planner.rs). The runtime evaluator already
uses live Entity locals, registered Symbol locals, tagged values, and optional
entity comparisons. It rejects Text locals. The current planner additionally
omits Symbol-local grounding and lacks whole-goal validation. Its concrete Step
type does not yet implement PlanArgument. Planner evaluation errors also collapse
to false, a production correctness defect: reader errors can be treated as an
unsatisfied goal or an inapplicable branch instead of an explicit failure.
Raw evaluation does not validate Symbol membership in every supplied
binding; performer input/result validation supplies that check on its path.
These are correspondence gaps, not premises that remove cases from the model.

The reviewed proofs cover evaluation, nominal transitions, finite representation,
and bounded search under their stated contracts. Production correspondence,
end-to-end execution, and the full functionality audit remain open above.

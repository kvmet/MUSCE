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
citations resolve to C-numbering or drop with the sort; the new Section 5 keeps
plain D5.x/T5.x, citing the core by C-numbering; the new Section 6 keeps plain
D6.x/T6.x, citing the core, Section 4, and Section 5 by their numbers.
Section 3 kept old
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
| 5 | README and this file: Layer 0 decision list, Extension 1 obligations, audit re-scope; the audit's L0.2/L0.3 arguments rest on the old T1.4 and must cite it as historical (git `ebce627`) | README gained a Layer 0 decision list separating specification approvals (Entity one-sort grammar, the layering decision, the no-disjunction grammar, steps 1 through 4) from step-5 records (the L0.4 discharge policy, category-as-entity deferral), with the gauge-internal design decisions held for Extension 1; approved means specification and proofs approved, not shipped implementation. Audit re-scoped: L0.2/L0.3 closed in the inexpressibility sense by the one-value-sort boundary, their sort-split and Text-elimination arguments relabeled as the pre-rewrite T1.4 (git `ebce627`), distinct from the current C-T1.4 renaming-invariance lemma; L0.5 was left to Section 5 (decided at step 6); the Language_coverage.py disjunction witness is the only live claim. One adversarial review and one user review (decision attribution, spec-versus-implementation wording, this row's table break) applied and re-verified; approved |
| 6 | Section 5: execution (new construction, no pre-rewrite predecessor): dispatch, commit boundary and actual result binding, continuation validation, observation sufficiency, mismatch and replanning, result taxonomy (Committed, Refused, Blocked, Mismatch, Error); the L0.5 gate decision was made with the user before writing: state is a product of gauge enums, so categorical state belongs to Extension 1 state-attribute gauges and their equality atoms; no Symbol or Text state slot, Text is payload-only | Written as D5.1 to D5.6 and T5.1 to T5.4 with checks/execution.py (tuple-only support mutant detected, stale-vs-fresh dispatch divergence in both directions, read-set invariance over all 32 retained sets on C-D1.3-legal states); execution re-anchors on the D5.3 witness node so a commit may land on a different Post_Q successor than the search annotation; one adversarial review and two external review rounds recorded, fixes applied and re-verified (witness-index shift in T5.2, T5.4's minimality claim restricted to bounded-model variable coordinates since legality and derivation fix the rest, authority verdict and witness node as decision inputs, commit-interval assumption, store published after the post-commit read with the no-key invariant scoped to pre-publication errors, Mismatch witnessed by a failed support test, empty-route case); approved |
| 7 | Section 6: composition (new construction): the C1 combined theorem over named premises, the C2 endpoint-pursuit form deferred to Extension 1, and the implementation correspondence map (criterion 6) | Written as D6.1 (five named premises, including the note that handler correctness is not among them), D6.2 (C2 form: start-in-range with continued liveness and readability, progress, applicability and support, bounded reach of the endpoint atom, Down/Min as the order dual; owed by Extension 1), T6.1 (C1: chains T4.4 through T5.2/T5.3, anti-strengthening limits part of the claim), and [implementation correspondence](implementation-correspondence.md) with per-definition statuses and closure conditions; checks/composition.py (reference safety on all worlds, a lax-pipeline mutant with three documented bypasses, stale dispatch plus tuple-only support plus modeled terminal goal, whose false successes a fresh terminal rule alone rejects, annotation-chain mutant lost success, empty route, refusal, failed commit, existential core goal); one adversarial review recorded, fixes applied and re-verified (closing-paragraph overstatement of T6.1's review status, the D4.1 row's false `plan_excluding` omission, honest attribution of the lax mutant to both bypasses, premise 4 unaudited versus premise 5 unmet, the Down/Min order dual and the undef-reading open decision in D6.2, the rank lemma placed behind the bounded reach); one user review recorded (D6.2 start clause and continued readability, the lax mutant's third documented bypass and the fresh-terminal variant, an admitted existential goal replacing the store-selected goal, post-mutation handler-discipline and error-to-refusal divergences on the map, E1 closure needing occurrence-keyed resolution). approved |

### Post-approval review round (specification corrections)

An external review after step 7 found three specification gaps and three check
improvements; all were verified against the cited Rust and applied. They are
corrections to approved text, not new obligations.

- Section 1 / C-D3.2 (steps 1, 3): the Entity-only admission rule covered inputs
  only, leaving `annotate(item: Entity) -> Text` (Entity input, Entity effect,
  non-Entity result) with no admission rule even though C-D3.2's store binds only
  Entity results. Extended to require every declared input and result be Entity
  for planner grounding; named both the input and result case.
- Section 5 / D5.6 and the map (steps 5, 7): D5.2's `Refused` was resolution-mode
  blind, but `perform.rs` makes a Deterministic handler's post-gate/guard refusal
  `PerformError::DeterministicRefusal` (an `Error`), not a refusal. Scoped
  `Refused` to Contested/Opaque resolution, made the Deterministic refusal an
  `Error`, and fixed the map rows and source correspondence that mapped it as
  `Refused`. Pre-handler gate/guard blocking stays `Blocked`.
- Map `C-D2.x` and `D5.2` rows (step 7): removed the false claim that
  `IdSpaceExhausted` leaves a partial create contrary to a "C-D2/C-D3
  no-partial-commit model"; `alloc_id` uses `checked_add` before it mutates, and
  D5.2 already permits a compound handler to stop and withhold bindings.
- C-T1.4 (step 1): "fixes every free term" was ambiguous because C-D1.5 reads
  "free term" against "constant"; pinned each formula `Constant`'s identity under
  `p`.
- D5.3 (step 5): stated that the observation carried between steps is always the
  latest commit's, never the pre-step `O` (wording alignment with D5.4; C1 and
  T5.x already read fresh).
- checks/planning.py (step 4): `result_key` compared only a reported cost, so a
  wrong route with a correct total passed. Added `verify_optimal`, which replays
  the returned route through the query's own successors, checks the goal within
  the horizon, and recomputes the prefix-sensitive cost; wired into both
  differential loops. A reversed-route forgery with the correct reported cost now
  fails while `result_key` still passes it. All nine checks still pass.

A second review round found three residues of the first round's fixes, also
applied:

- checks/planning.py: `verify_optimal` checked cost and successor feasibility but
  not action eligibility, so it accepted a route naming an undeclared action. It
  now asserts every route action is in `query.actions`, with that forgery as a
  regression fixture.
- C-T1.4: the theorem pinned constants while its Consequence still claimed any
  bijection fixing the free terms preserves truth. The Consequence now carries the
  constant requirement and states that search preservation is subject to C-T3.4's
  further conditions over a completed trace.
- Section 5 source correspondence and the map's D5.2 closure row: both still said
  exhaustion leaves a partial create. Both now distinguish the primitive create,
  atomic because allocation is checked before any mutation, from a compound
  handler's earlier-step residue, which D5.2 permits.

All nine checks pass again.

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
| P4 | A search reduction is proved sound before the search uses it (D4.7) | Section 4 | Open: prefix canonicalization owes a continuation-preservation proof; merging owes the strengthened C-D3.7 condition 2 plus preservation proofs; no existing proof closes either; the reference procedure uses neither |
| E1 | Each executed step has resolved valid arguments and current authority and guards | Section 5 | Written (step 6): D5.1 dispatch and T5.1 dispatch agreement over the core; D5.2 binding rules; production correspondence open (no exclusion re-check, no arity-exact store) |
| E2 | Mismatches invalidate unsupported continuations; errors remain distinguishable | Section 5 | Written (step 6): D5.3 support test, D5.5 suffix discard, D5.6 taxonomy; T5.3 no-silent-continuation and distinctness; production has no support test (divergence recorded) |
| C1 | Section theorems compose without strengthening modeled success into actual success | Section 6 | Spec-level discharge written (step 7): T6.1 chains T4.4 through T5.2 and T5.3 under exactly D6.1's five named premises, with the anti-strengthening limits stated as part of the claim; production premises open per [implementation correspondence](implementation-correspondence.md) |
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

The reviewed proofs cover evaluation, nominal transitions, finite
representation, bounded search, execution, and their composition (T6.1) under
their stated contracts and the named assumptions of D5.2. Production
correspondence, mapped per definition in
[implementation correspondence](implementation-correspondence.md), and the
functionality audit remain open above.

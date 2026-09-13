# Proof obligations

> Status: open obligations block the combined theorem. Production correspondence
> is not established by a written specification lemma.

## Register

| ID | Obligation | Owner | Proof state and remaining work |
| --- | --- | --- | --- |
| L0 | The language represents the required engine functionality, beyond covering its own constructors | Intended-API decision; Sections 1 through 6 | Open; [audit](language-coverage-audit.md) reviewed, with typed state matching, Text equality, and Boolean alternatives requiring a scope decision |
| L1 | Typed terms resolve uniquely; substitution preserves interpretation | Section 1 | Reviewed, T1.1 and T1.2 |
| L2 | Formula evaluation agrees with existential conjunction for all formula sizes | Section 1 | Reviewed, T1.3 and T1.4; T1.4 also has a bounded check |
| L3 | Whole-input validation precedes truth-dependent short circuiting; evaluation errors remain errors | Public API implementation | Open correspondence; D1.6/D4.1 specify the contract; production validation and error propagation violate it |
| L4 | Text-local coverage is explicit; current rejection cannot stand in for a domain proof | Sections 1 and 3 | Open public syntax decision; elimination reviewed in T1.4 |
| O1 | Native reads and gauge observations are coherent and stable during evaluation | World and app reader contracts | Open correspondence; Section 1 assumes this contract |
| O2 | The observation used for continuation distinguishes every fact its proof uses | Sections 2 and 5 | Open |
| S1 | Joint final effects, frame, native aliases, cascades, Focus, and locus have compatible semantics | Section 2 | Reviewed, D2.1 to D2.11 and T2.1 to T2.3 |
| S2 | Gauge appearance, disappearance, correlated readers, and dead subjects obey the modeled frame | Section 2 and app conformance tests | Reviewed nominal relation, T2.4; app conformance remains separate |
| R1 | PlanArgument typing, producer scope, binding, liveness, and freshness compose | Section 3 | Reviewed, D3.1 to D3.5 and T3.1 to T3.3; execution checks remain E1 |
| R2 | Finite result/state representation preserves identity, Text and Symbol equality of unresolved results (T1.4 obligation), costs, and exclusions | Section 3 | Reviewed, T3.4 and T3.5, under D3.8's app-owned weight contract |
| R3 | Allocation and ordinary result domains cover the intended API without silent restrictions | Section 3 | Reviewed for the single-writer high-water contract, D3.3 to D3.5; source conformance remains separate |
| P1 | Search enumerates every modeled candidate and successor within the query domain | Section 4 | Reviewed, T3.5 and T4.1 to T4.3; first-goal truncation preserves the objective |
| P2 | Bounded search is sound, complete, terminating, and optimal for supplied costs | Section 4 | Reviewed, T4.3 and T4.4, under exact arithmetic and terminating dependencies |
| P3 | Enumeration consumes budget; exhaustion and negative results remain distinct | Section 4 | Reviewed, D4.4 to D4.6 and T4.5; production result and meter interfaces remain open |
| E1 | Each executed step has resolved valid arguments and current authority and guards | Section 5 | Open |
| E2 | Mismatches invalidate unsupported continuations; errors remain distinguishable | Section 5 | Open |
| C1 | Section theorems compose without strengthening modeled success into actual success | Section 6 | Open |
| C2 | Repeated Up/Down reaches the endpoint under explicit progress and applicability assumptions | Section 6 | Open pursuit theorem; local rank lemma T2.5 reviewed |

O2 is required by E2 and C1. Section 5 must specify coherent actual result and
state observations at the committed boundary, including allocation information
and raw gauge readings used by its continuation proof. A smaller observation is
valid only if equal observations justify the same continuation decisions. Current
input liveness, authority, and guards remain separate dispatch obligations (E1).
This concerns modeled facts; it does not promise detection of every hidden handler
side effect. O1 supplies coherent reads, not their sufficiency for continuation.

## Restrictions requiring justification

The agreed endpoint-only gauge vocabulary is the selected language. Further
restrictions are not granted by this document. In particular:

- Current rejection of Text locals is an implementation fact. Section 1 supplies
  semantics and shows the locals can be eliminated (T1.4), separately from
  choosing to expose them in the public API.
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

D3.8 defines the agreed weight interface on Known values and producer references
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

Section 1 received a Sol source-coverage review and a Terra proof review. The
reviews checked constructor coverage and T1.1 through T1.5 under their
assumptions. T1.4 received a later pass of its own, which checked empty Entity
domains, unused locals, ground Text atoms, and the elimination rewrite, and
which added the dependency recorded in L0. T1.4 also has a bounded model check,
recorded with the theorem. No production correspondence test is claimed here.

Section 2 received a Sol merits review and an independent Terra validation of
its final definitions, arguments, and finite checks. The review covers the
nominal construction under its stated assumptions; Section 3 supplies complete
enumeration, while production correspondence remains open. Executed Python checks and their exact
coverage appear in [Section 2](02-transition-proof.md).

Section 3 received Sol source mapping and differential checks, followed by Terra
review of definitions, representation, and T3.1 through T3.5. Weighted
correspondence uses D3.8's agreed app-owned interface. Its exact
checked domains appear in [Section 3](03-representation-proof.md).

Section 4 received Sol source mapping and differential checks, followed by Terra
review of D4.1 through D4.6 and T4.1 through T4.5. The review covers bounded
nominal route search, exact supplied cost, first-goal truncation, and metered
errors and exhaustion. Its checked domains appear in [Section 4](04-planning-proof.md).

## Section 1 source coverage

| Source surface | Section 1 treatment |
| --- | --- |
| ValueSort, Value, Parameter, Term, OptionalEntity, Formula | D1.1 through D1.6 |
| RelationTarget, ComponentPresent, LocusOf, Exists, Distinct | D1.4 |
| GaugeAtLeast and GaugeAtMost over registered regions | Current implementation; replaced in the target by endpoint and availability tests |
| SetRelation, ClearRelation, SetComponent, RemoveComponent | D1.7 syntax; D2.3 clauses and D2.7 to D2.11 construction |
| SetLocus, ClearLocus, ShiftGauge, Create, Destroy | D2.3 clauses; fresh-allocation certification remains R3 |
| Min/Max and availability postconditions | D2.3 and D2.5; T2.4 gauge relation |
| PartialGrounding, GroundAction, ActionOutcome, PlanArgument | Concrete values and scope here; binding and execution proofs owed by Sections 3 and 5 |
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

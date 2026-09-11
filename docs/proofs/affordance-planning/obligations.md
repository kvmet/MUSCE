# Proof obligations

> Status: open obligations block the combined theorem. Production correspondence
> is not established by a written specification lemma.

## Register

| ID | Obligation | Owner | State |
| --- | --- | --- | --- |
| L0 | The language represents the required engine functionality, beyond covering its own constructors | Section 6 coverage audit | Open |
| L1 | Typed terms resolve uniquely; substitution preserves interpretation | Section 1 | Reviewed, T1.1 and T1.2 |
| L2 | Formula evaluation agrees with existential conjunction for all formula sizes | Section 1 | Reviewed, T1.3 and T1.4 |
| L3 | Whole-input validation precedes truth-dependent short circuiting | Public API implementation | Specified; current goal entry has a gap |
| L4 | Text-local coverage is explicit; current rejection cannot stand in for a domain proof | Sections 1 and 3 | Semantic extension covered by T1.4; public syntax decision open |
| O1 | Native reads and gauge observations are coherent and stable during evaluation | World and app reader contracts | Assumed by Section 1; implementation correspondence open |
| O2 | The observation used for continuation distinguishes every fact its proof uses | Sections 2 and 5 | Open |
| S1 | Joint final effects, frame, native aliases, cascades, Focus, and locus have compatible semantics | Section 2 | Open |
| S2 | Gauge appearance, disappearance, correlated readers, and dead subjects obey the modeled frame | Section 2 and app conformance tests | Open |
| R1 | PlanArgument typing, producer scope, binding, liveness, and freshness compose | Section 3 | Open; shape agreed |
| R2 | Finite result/state representation preserves identity, Text equality, costs, and exclusions | Section 3 | Open |
| R3 | Allocation and ordinary result domains cover the intended API without silent restrictions | Section 3 | Open |
| P1 | Search enumerates every modeled candidate and successor within the query domain | Section 4 | Open |
| P2 | Bounded search is sound, complete, terminating, and optimal for supplied costs | Section 4 | Open |
| P3 | Enumeration consumes budget; exhaustion and negative results remain distinct | Section 4 | Open |
| E1 | Each executed step has resolved valid arguments and current authority and guards | Section 5 | Open |
| E2 | Mismatches invalidate unsupported continuations; errors remain distinguishable | Section 5 | Open |
| C1 | Section theorems compose without strengthening modeled success into actual success | Section 6 | Open |
| C2 | Repeated Up/Down reaches the endpoint under explicit progress and applicability assumptions | Section 6 | Open |

## Restrictions requiring justification

The agreed endpoint-only gauge vocabulary is the selected language. Further
restrictions are not granted by this document. In particular:

- Current rejection of Text locals is an implementation fact. Section 1 supplies
  semantics and a finite evaluation argument separately from choosing to expose
  those locals in the public API.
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

## Evidence discipline

Keep executable checks reproducible within this package when introduced. Record
the command, checked domain, and result alongside the relevant theorem. Prior
finite experiments motivate obligations; the package must remain understandable
without ignored working files or a previous conversation.

For implementation correspondence, cite repository symbols and tests. Separate
source inspection, executed tests, and mathematical proof. A proof of the model
does not certify the current backward planner, handler callbacks, or app learning.

Section 1 received a Sol source-coverage review and a Terra proof review. The
reviews checked constructor coverage and T1.1 through T1.5 under their assumptions.
No executable proof check or production correspondence test is claimed here.

## Section 1 source coverage

| Source surface | Section 1 treatment |
| --- | --- |
| ValueSort, Value, Parameter, Term, OptionalEntity, Formula | D1.1 through D1.6 |
| RelationTarget, ComponentPresent, LocusOf, Exists, Distinct | D1.4 |
| GaugeAtLeast and GaugeAtMost over registered regions | Current implementation; replaced in the target by endpoint and availability tests |
| SetRelation, ClearRelation, SetComponent, RemoveComponent | Grammar in D1.7; transition meanings owed by Section 2 |
| SetLocus, ClearLocus, ShiftGauge, Create, Destroy | Grammar in D1.7; derived, directional, and lifecycle meanings owed by Section 2 |
| Min/Max and availability postconditions | Target gauge semantics owed by Section 2 |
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
to false. Raw evaluation does not validate Symbol membership in every supplied
binding; performer input/result validation supplies that check on its path.
These are correspondence gaps, not premises that remove cases from the model.

The written proofs cover the mathematical evaluator. They are not a proof of
the Rust implementation. Native transition closure, finite planning domains,
and end-to-end execution remain open in the register above.

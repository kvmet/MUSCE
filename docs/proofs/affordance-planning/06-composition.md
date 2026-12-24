# 6. Composition (Layer 0)

> Status: Layer 0 reviewed. T6.1 is conditional on D6.1. The X1 paper
> proof of C2 is reviewed. See [production correspondence](implementation-correspondence.md).

Sections 1 through 5 are approved separately: the language and its evaluation,
nominal transitions, the finite representation, bounded route search, and
execution against committed state. This section states the assumptions under
which those results compose, proves the combined correctness theorem C1
(T6.1, in the [composition proof](06-composition-proof.md)) over exactly those
assumptions, identifies the X1 endpoint result and anchors the coverage audit in
[implementation correspondence](implementation-correspondence.md). No claim
here strengthens modeled success into actual success.

## D6.1 Composition assumptions

C1 uses these premises and nothing else. Each has an owner; a premise without
conformance evidence bounds what C1 can claim.

1. Sections 1 through 5 apply with their stated assumptions, definitions, and
   approved theorems.
2. The search is D4.6's reference procedure with T4.4's assumptions, or
   D4.9's entry with T4.7's, or D4.13's request with T4.9 and T4.10.
   Each requires complete traversal, no work cutoff, no
   encountered error, exact arithmetic, and terminating readers, membership
   tests, evaluators, and weight callbacks. It returned
   `Optimal(route, exact_cost)` or `Route(route, exact_cost)` for a validated
   query (D4.1). A request uses the accepted rung and the expanded
   action bound of D4.13. The entry and travel cases add C-T3.6's premise 2 (gate blind), owned by
   the app that supplies the gates (D4.8), and an estimator that meets D4.10.1
   with terminating functions, which T4.8 gives for D4.10.2's. Owner: the
   search implementation. Production conformance is open.
3. O1: reads are coherent and stable during evaluation. Owner: the world and
   app reader contracts (Section 1); correspondence open.
4. D5.2's commit interval: dispatch, handler run, and the post-commit read
   form one uninterrupted interval on the single-writer thread. Other commits
   may land between intervals: they change what the next step reads, never
   the execution's store. Owner: the app's commit discipline.
5. The reference validator: dispatch (D5.1) reads the step's fresh read;
   support (D5.3) is full agreement against `Post_Q` of the step's witness
   node, the previous supporting successor rebased onto that read; a
   dispatchable step whose witness has no successor is `Stale` and does not
   run; the terminal goal is re-evaluated on the terminal read with the
   execution query's fixed bindings and recomputed live witnesses.
   For travel use [D5's execution query](05-execution.md#travel-execution).
   The app supplies perception at the terminal read and the shared performer
   checks guards over the live world. The validator never trusts a
   route annotation or an older observation for a decision. Owner: the
   validator implementer.

The executed handler's correctness is not a premise. A commit outside every
`Post_Q` successor finds no supporter, yields `Mismatch`, and produces no
success claim (T5.3): the support test replaces that trust.

## D6.2 Endpoint pursuit (C2)

Layer 0 has no gauge atoms or directional effects.
[X1-T3.3](x1-03-proof.md#x1-t33-progress-with-interference-c2) supplies
the paper argument for either endpoint and for interior one-sided
thresholds. It bounds progress commits under continued readability and
bounded reversals. Applicability, successful dispatch and the occurrence
of enough progress commits require separate evidence for the pursuit.

## Source correspondence

C1's premises are the audit's spine: premise 2 against
[plan.rs](../../../musce_agency/src/plan.rs) (D4.11 behind D4.9's entry: see
Section 4's [correspondence](04-reduced-planning.md)) and
[travel](04-walks.md) for requests. Check premises 4 and 5 against
[perform.rs](../../../musce_action/src/perform.rs) and
[driver.rs](../../../musce_agency/src/driver.rs) (see Section 5's
[correspondence](05-execution.md)); premise 3 against the world and app read
paths, which no production check verifies end to end. The consolidated map,
with per-definition
statuses and the open-obligation closure conditions, is
[implementation correspondence](implementation-correspondence.md). Production
conformance to D6.1 is open; C1 is therefore a specification-level result, and
this section makes no implementation claim.

# 6. Composition (Layer 0)

> Status: reviewed and approved (register step 7); premise 2's entry case is
> revised for guided search and travel, and premises 4 and 5 for other commits between
> steps and the rebased witness, pending review. This is the Layer 0 combined
> result and the audit anchor, not a production guarantee: the
> composition premises below are open obligations with named owners, and the
> [implementation correspondence](implementation-correspondence.md) records
> where production diverges.

Sections 1 through 5 are approved separately: the language and its evaluation,
nominal transitions, the finite representation, bounded route search, and
execution against committed state. This section states the assumptions under
which those results compose, proves the combined correctness theorem C1
(T6.1, in the [composition proof](06-composition-proof.md)) over exactly those
assumptions, records the endpoint-pursuit theorem C2 as a form whose proof is
owed by Extension 1, and anchors the coverage audit in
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

## D6.2 Endpoint pursuit (C2): form only, owed by Extension 1

Layer 0 has no gauge atoms or direction effects, so C2 cannot be stated over
core vocabulary. Its form, so the eventual proof has a fixed target:

Fix an Extension 1 measure chain `g` over a live subject `s`, with a totally
ordered finite reading range and legal endpoint values `Min` and `Max`, and an
action whose effect on `g` is `Up`. Assume, as Extension 1 theorems under X1
numbering: (start) the initial committed observation has a defined `g` reading
inside the range, and through every nonterminal step the subject stays live
and the reading stays defined and in range; (progress) whenever the reading is
below `Max` and the action
commits, the reading strictly increases; (applicability) while the reading is
below `Max` and the subject is live, the action is dispatchable (D5.1) and its
commit is supported (D5.3). Then repeated committed execution reaches a
committed observation where `Endpoint(s, g, Max)` holds, within a number of
steps bounded by the size of the reading range. The `Down`/`Min` form is the
order dual. The start clause and continued readability are premises, not
conclusions: without them the implications hold vacuously and the endpoint is
never reached. Whether an undefined reading lies inside the range or forms a
separate applicability case is an Extension 1 decision the form leaves open;
the preserved checks' semantics include such a reading.

The rank lemma behind the bounded reach was reviewed at pre-rewrite numbering
(old
T2.5) and its bounded checks are preserved in
[checks/extension1_gauges.py](checks/extension1_gauges.py); Extension 1 must
re-derive it under X1 numbering or replace it, and must prove the applicability
and support halves, which nothing existing supplies. No Layer 0 proof is
claimed here; Kuipers's QSIM theorem concerns abstractions of differential
equations and does not prove these finite transitions.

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

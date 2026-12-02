# Layer 0 rework register

> Status: steps 1 through 7 of the rewrite to the Entity-only core are approved
> as specification and proofs, not shipped implementation. The Extension 1
> obligations recorded here are open. Open [obligations](obligations.md) block
> the combined theorem.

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
| 3 | Section 3: representation over Entity identity and allocation, including the identity relabeling lemma and witness floor (C-T1.4 licenses relabeling; merging needs the open C-D3.7 criterion; checks/reduction.py and multiplicity.py refute over-broad merging); retire Text/Symbol equality machinery | Rewritten as C-D3/C-T3; Text/Symbol equality retired with the sorts (execution layer, not Extension 1); C-T3.4 proves relabeling preserves the full planning contract over completed traces (it pins `N union B union E`, exclusions, weights, and the frontier), prefix canonicalization is discharged in C-T3.6's restricted form (written, pending review), the merge criterion is open, and C-T3.5 stays on the exact unreduced representation; arguments.py trimmed to Entity-only and multiplicity.py added; four review rounds (two adversarial, two user; exclusions/frontier/floor-necessity/checker-claims/prefix-license) applied and re-verified; approved |
| 4 | Section 4: bounded nominal route over the core | Rewritten over the core: Section 1 through 3 citations resolved to C-numbering, Symbol/Text/gauge residue dropped with the sorts, search stated over the exact unreduced representation; new D4.7 records the two open identity-reduction obligations (prefix canonicalization, merging) that no existing proof closes; T4.1's Text-comparison step replaced by C-D3.8 and the unnecessary renaming citation dropped; one adversarial review recorded (validation-clause attribution, orphaned Text-class residue, a C-D3.7 contract-list omission) and one user review (Known eligibility is candidate selection under C-D3.3, not query validity; the blanket membership check was removed), fixes applied and re-verified; approved |
| 5 | README, this register, and the [obligation register](obligations.md): Layer 0 decision list, Extension 1 obligations, audit re-scope; the audit's L0.2/L0.3 arguments rest on the old T1.4 and must cite it as historical (git `ebce627`) | README gained a Layer 0 decision list separating specification approvals (Entity one-sort grammar, the layering decision, the no-disjunction grammar, steps 1 through 4) from step-5 records (the L0.4 discharge policy, category-as-entity deferral), with the gauge-internal design decisions held for Extension 1; approved means specification and proofs approved, not shipped implementation. Audit re-scoped: L0.2/L0.3 closed in the inexpressibility sense by the one-value-sort boundary, their sort-split and Text-elimination arguments relabeled as the pre-rewrite T1.4 (git `ebce627`), distinct from the current C-T1.4 renaming-invariance lemma; L0.5 was left to Section 5 (decided at step 6); the Language_coverage.py disjunction witness is the only live claim. One adversarial review and one user review (decision attribution, spec-versus-implementation wording, this row's table break) applied and re-verified; approved |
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

### New-subject frame (specification correction)

A Create identity starts empty: live, with no relation target and no ordinary
component. Its final state is what the schema's other effects declare about
it, plus the native consequences (C-D2.2, C-D2.6, C-D2.9, C-D2.10, C-D3.9).

- Rationale: this is the frame applied to a new subject. Unmentioned state of
  an old subject is preserved; unmentioned state of a new subject is absent.
  An effect list then states the whole predicted result of a Create, and a
  planner can read a new identity's state from the schema alone.
- Cost: leaving every slot of a new subject open gives about
  `(|U|+1)^relations * 2^components` successors per Create, none of which an
  author declared. The empty start gives one successor per choice of
  relation-presence targets.
- Unchanged: a relation-presence constraint still chooses any target in `U`
  (C-D2.4), on old and new subjects, and frontier choices `F'` still range
  over temporaries (C-D3.5). `Post_Q` therefore still holds several successors
  under one result tuple, and D5.3 condition 2 stays required.
- Handlers: a handler that attaches undeclared state to a new identity commits
  an outcome outside Nominal. D5.3 reports `Mismatch` and D5.5 replans.
- checks/composition.py: the Create action declares component `C` and a
  relation-presence constraint whose target ranges over three identities. The
  check keeps its mutant boundaries (3 world runs, 2 reference successes, 1
  `Blocked`, 1 lax false success, 1 annotation-chain lost success) and adds an
  undeclared-component commit that the reference reports as `Mismatch`.

### Guided search at the entry point (specification revision)

D4.9 runs D4.11, a best-first search over D4.8's canonical successors guided by
D4.10's estimator, and returns `Route(route, exact_cost)` (D4.4). D4.6 and
D4.8 keep their minimum (T4.4, T4.6) as the baseline. T4.7 proves D4.11 sound,
complete, terminating, and metered against it for any estimator meeting
D4.10.1, and T4.8 proves the delete relaxation meets that contract. T6.1 and
D6.1 premise 2 accept either result.

- Rationale: D4.8's work grows as the branching factor to the horizon on every
  query, and a reachable goal saves nothing. Measured over the reference
  vocabulary, one replan in a room of 40 items costs about 2 million units.
- Cost: the entry no longer returns the minimum. A cheaper route can exist. A
  goal that the relaxation reaches but the horizon does not still costs about
  the full search.
- Unchanged: D4.6, D4.8, T4.1 through T4.5, and every Section 5 result. T4.6
  narrows to D4.8's correspondence; its D4.9 clause moves to T4.7. D4.4 gains
  `Route`. No node merge enters the search; D4.7's merge obligation stays open.
- Review: Lemma B first omitted C-D2.9's Focus cleanup, so a Controls write
  that cleared another identity's Focus had no achiever and E1 failed. The
  Controls rule in D4.10.2 and Lemma B's per-slot cases over C-D2.10 close it.
- checks/guided_search.py: 1,114,112 contract runs over a two-state and a
  three-state domain; 6 broken variants detected; a budget sweep.
- checks/relaxation.py: Lemma B over typed effects and the native construction,
  exhaustive on a core domain and sampled over `*` terms, Create, locals, and
  Locus; Lemma A; sampled E1 routes; 25 broken variants detected.
- Lean: outside the target by the gate (P6); `c1_route` takes T4.7(1)'s route
  premises, and `c1` derives them from T4.4.
- Production: `Query::plan` runs D4.11 with D4.10.2's estimator, tested
  against D4.8's traversal over drawn scenes
  ([correspondence map](implementation-correspondence.md)).

### Relevant groundings (specification revision)

D4.10.2's table holds only the relevant groundings: the least set closed under
"gives a goal atom or a need of a member". The table finds them backward from
the goal, each effect pinning the slots its terms read, with `*` kept in every
pinned slot. `rejects` keeps its definition and is decided by prefix as D4.11
enumerates candidates, so a grounding outside the table is grounded only there.
D4.11 permits an estimator to reject every extension of a prefix at once.

- Rationale: the full table grows as K to each schema's arity, and so do each
  node's rounds and each expansion's candidate enumeration. Measured over the
  reference vocabulary at 40 items, 82 of 6,806 groundings are relevant, and the
  table, the candidate enumeration, and the estimates after the root take
  49,331, 28,331, and 11,030 of the replan's 104,978 units.
- Cost: none in answers. A schema whose goal-relevant effect writes the actor or
  a constant still grounds every tuple.
- Unchanged: D4.10.1, D4.11's answers, T4.7, and every route: T4.8's Lemma D
  ([relevance proof](04-relevance-proof.md))
  shows that the estimator's four answers equal the full computation's, Lemma F
  that rejection by prefix rejects exactly the candidates `rejects` names, and
  the corollary that the search returns the same route.
- Rejected: skipping applicable labels outside the relevant set. `LocusOf` is
  free in the relaxation, so a move between rooms gives no relevant atom and is
  still the only route to food in another room.
- checks/relevance.py: Lemmas E, D, and F over 20,000 sampled registries each,
  E1 over the table on 1,500 sampled queries; 9 broken variants detected.
- Lean: outside the target by the gate (P6).
- Production: `Query::table` builds the relevant table and the guided search
  rejects by prefix, tested against a test-only full table
  ([correspondence map](implementation-correspondence.md)).

### Entry point rejects queries named above the frontier (specification correction)

D4.9 runs its search over D4.8's successors when C-T3.6's premise 1 holds and
returns Error when it fails. It does not fall back to D4.6. T4.7 states the
Error case.

- Rationale: by C-D3.4 every allocated identity lies below `initF`, so premise
  1 fails only when a query names an identity that does not exist yet. D4.6
  answers that query by enumerating every frontier choice and Create value in
  `[F, M]`. With a machine identity bound for `M`, that enumeration cannot
  complete, so the fallback could only return Exhausted.
- Cost: a goal stated about a future allocation is rejected. A goal reaches a
  new identity through an existential witness instead.
- Unchanged: D4.6 stays the reference procedure. T4.1 through T4.5 are proved
  over it, and T4.6 relates D4.8 to it.

### Planning admission excludes unpinned presence constraints (specification correction)

The Section 1 preamble admits an affordance only when each relation-presence
constraint has a `SetRelation` on the same source term and relation.

- Rationale: an unpinned constraint's target ranges over `U`, so search
  branches once per live identity for each such slot.
- Cost: no reference affordance declares one. Such a schema still executes.
- Unchanged: C-D2.4 still defines the unpinned constraint, so Nominal, the
  successor construction, and every Section 2 theorem keep it.

### Walk prefix and knowledge rungs (specification revision)

A request plans room by room ([walks](04-walks.md)). D4.12 defines movement
labels, walks, and the rooted run of D4.11 from a walk's end, whose horizon
counts only the plan after the walk. D4.13 defines knowledge rungs, the walk
search that yields one walk per room in order of walk cost, and the request,
which returns the first room's route. T4.9 ([walks proof](04-walks-proof.md))
gives the rooted run T4.7's soundness and completeness, through Lemma W:
C-T3.6's canonical counterpart keeps a canonical walk. T4.10 makes a request's
route a route of its room query, through Lemma M: applicability only grows with
the knowledge mask.

- Rationale: a walk planned by D4.11 costs one horizon step per room, and the
  relaxation treats `LocusOf` as free, so every exit scores the same. A graph
  search finds the walk in time linear in rooms and exits.
- Cost: completeness across rooms. A route that needs a step before the walk,
  such as fetching a key before a door, is out of reach, and NoRoute is
  weaker than D4.4's.
- Unchanged: D4.1 through D4.11, T4.7, and T4.8. C1 and T6.1 apply to a
  request's route with its room query as the query.
- checks/walks.py: T4.9 over 253,952 rooted cases with prefix-sensitive
  weights; 4 broken variants detected.
- Lean: outside the target by the gate (P6).
- Production: implemented
  ([correspondence map](implementation-correspondence.md)).

### Binding by guard (specification revision)

Label enumeration may bind a slot from a guard's `RelationTarget` condition,
reading the relation's forward slot or reverse index at the node, before it
enumerates the slot's Known values ([estimators](04-estimators.md)). Lemma G
([relevance proof](04-relevance-proof.md)) shows the dropped candidates are
inapplicable and the rest keep C-D3.9's order, so labels are unchanged.

- Rationale: a schema such as `go(exit, destination)` grounds over every pair
  of Known values, so a walk over a map of `n` exits and rooms tested `n^2`
  candidates per room. Bound, a room tests its own exits.
- Cost: the charge text of D4.11's enumeration.
- Unchanged: D4.1 through D4.11's definitions, T4.7, and T4.8.
- Evidence: the Rust differential test and unit tests named in the relevance
  proof's evidence; the Python checkers do not model it.
- Lean: outside the target by the gate (P6).
- Production: implemented
  ([correspondence map](implementation-correspondence.md)).

 with direction effects, state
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

# Layer 0 rework register

> Status: Layer 0 reviewed through T6.1 under D6.1.
> [Extension 1](#layer-1-decisions) reviewed on paper through X1-T3.3.
> Section 1 has reviewed Rust and [Lean](lean-coverage.md#x1-section-1) implementations.
> Section 2 declarations and [templates](lean-coverage.md#x1-templates) are reviewed.
> [Modeled state](lean-coverage.md#x1-modeled-state) is reviewed.
> [Ordinary result binding](lean-coverage.md#x1-ordinary-results) is reviewed.
> [Native construction](lean-coverage.md#x1-native-construction) and
> [reader dependencies](lean-coverage.md#x1-reader-dependencies) are reviewed in Lean.
> [Allocation and result enumeration](lean-coverage.md#x1-allocation-and-results) and
> [fixed input construction](x1-02-transitions.md#fixed-input-construction) are reviewed in Lean.
> [Joint gauge enumeration](x1-02-transitions.md#joint-gauge-enumeration) is reviewed in Lean.
> [X1-T2.1](x1-02-transitions.md#x1-t21-exact-successors-and-frame),
> [X1-T2.2](x1-02-transitions.md#x1-t22-preservation-of-core-predictions) and
> [X1-T2.3](x1-02-planning.md#lean-coverage) are reviewed in Lean.
> [X1-T3.1](x1-03-execution.md#lean-coverage) is reviewed in Lean and Rust.
> [X1-T3.2](x1-03-execution.md#production-boundary) is reviewed in Lean and Rust.
> The [X1-T3.3](x1-03-proof.md#x1-t33-progress-with-interference-c2) proof in Lean and the Rust tests are reviewed.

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
| 3 | Section 3: representation over Entity identity and allocation, including the identity relabeling lemma and witness floor (C-T1.4 licenses relabeling; merging needs the open C-D3.7 criterion; checks/reduction.py and multiplicity.py refute over-broad merging); retire Text/Symbol equality machinery | Rewritten as C-D3/C-T3; Text/Symbol equality retired with the sorts (execution layer, not Extension 1); C-T3.4 proves relabeling preserves the full planning contract over completed traces (it pins `N union B union E`, exclusions, weights, and the frontier), prefix canonicalization is discharged in C-T3.6's restricted form (reviewed), the merge criterion is open, and C-T3.5 stays on the exact unreduced representation; arguments.py trimmed to Entity-only and multiplicity.py added; four review rounds (two adversarial, two user; exclusions/frontier/floor-necessity/checker-claims/prefix-license) applied and re-verified; approved |
| 4 | Section 4: bounded nominal route over the core | Rewritten over the core: Section 1 through 3 citations resolved to C-numbering, Symbol/Text/gauge residue dropped with the sorts, search stated over the exact unreduced representation; new D4.7 records the two open identity-reduction obligations (prefix canonicalization, merging) that no existing proof closes; T4.1's Text-comparison step replaced by C-D3.8 and the unnecessary renaming citation dropped; one adversarial review recorded (validation-clause attribution, orphaned Text-class residue, a C-D3.7 contract-list omission) and one user review (Known eligibility is candidate selection under C-D3.3, not query validity; the blanket membership check was removed), fixes applied and re-verified; approved |
| 5 | README, this register, and the [obligation register](obligations.md): Layer 0 decision list, Extension 1 obligations, audit re-scope; the audit's L0.2/L0.3 arguments rest on the old T1.4 and must cite it as historical (git `ebce627`) | README gained a Layer 0 decision list separating specification approvals (Entity one-sort grammar, the layering decision, the no-disjunction grammar, steps 1 through 4) from step-5 records (the L0.4 discharge policy, category-as-entity deferral), with the gauge-internal design decisions held for Extension 1; approved means specification and proofs approved, not shipped implementation. Audit re-scoped: L0.2/L0.3 closed in the inexpressibility sense by the one-value-sort boundary, their sort-split and Text-elimination arguments relabeled as the pre-rewrite T1.4 (git `ebce627`), distinct from the current C-T1.4 renaming-invariance lemma; L0.5 was left to Section 5 (decided at step 6); the Language_coverage.py disjunction witness is the only live claim. One adversarial review and one user review (decision attribution, spec-versus-implementation wording, this row's table break) applied and re-verified; approved |
| 6 | Section 5: execution (new construction, no pre-rewrite predecessor): dispatch, commit boundary and actual result binding, continuation validation, observation sufficiency, mismatch and replanning, result taxonomy (Committed, Refused, Blocked, Mismatch, Error); the L0.5 gate decision was made with the user before writing: state is a product of gauge enums, so categorical state belongs to Extension 1 state-attribute gauges and their equality atoms; no Symbol or Text state slot, Text is payload-only | Written as D5.1 to D5.6 and T5.1 to T5.4 with checks/execution.py (tuple-only support mutant detected, stale-vs-fresh dispatch divergence in both directions, read-set invariance over all 32 retained sets on C-D1.3-legal states); execution re-anchors on the D5.3 witness node so a commit may land on a different Post_Q successor than the search annotation; one adversarial review and two external review rounds recorded, fixes applied and re-verified (witness-index shift in T5.2, T5.4's minimality claim restricted to bounded-model variable coordinates since legality and derivation fix the rest, authority verdict and witness node as decision inputs, commit-interval assumption, store published after the post-commit read with the no-key invariant scoped to pre-publication errors, Mismatch witnessed by a failed support test, empty-route case); approved |
| 7 | Section 6: composition (new construction): the C1 combined theorem over named premises, the C2 endpoint-pursuit form deferred to Extension 1, and the implementation correspondence map (criterion 6) | Written as D6.1 (five named premises, including the note that handler correctness is not among them), D6.2 (C2 form: start-in-range with continued liveness and readability, progress, applicability and support, bounded reach of the endpoint atom, Down/Min as the order dual; owed by Extension 1), T6.1 (C1: chains T4.4 through T5.2/T5.3, anti-strengthening limits part of the claim), and [implementation correspondence](implementation-correspondence.md) with per-definition statuses and closure conditions; checks/composition.py (reference safety on all worlds, a lax-pipeline mutant with three documented bypasses, stale dispatch plus tuple-only support plus modeled terminal goal, whose false successes a fresh terminal rule alone rejects, annotation-chain mutant lost success, empty route, refusal, failed commit, existential core goal); one adversarial review recorded, fixes applied and re-verified (closing-paragraph overstatement of T6.1's review status, the D4.1 row's false `plan_excluding` omission, honest attribution of the lax mutant to both bypasses, the separate obligations for premises 4 and 5, the Down/Min order dual and the undef-reading open decision in D6.2, the rank lemma placed behind the bounded reach); one user review recorded (D6.2 start clause and continued readability, the lax mutant's third documented bypass and the fresh-terminal variant, an admitted existential goal replacing the store-selected goal, post-mutation handler-discipline and error-to-refusal divergences on the map, E1 closure needing occurrence-keyed resolution). approved |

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

The planning revisions to Section 4 since its approval (guided search,
relevance, the entry point's frontier check, admission, travel steps, binding by
guard, the free actor containment, goal witness grounding, tied achievers, and
belief roots) are in the
[planning rework register](rework-register-planning.md).

### Layer 1 decisions

> Status: Agreed design for Extension 1. [Section 1](x1-01-state-and-evaluation.md)
> is reviewed on paper. [Transitions and planning](README.md#extension-1)
> and [execution](x1-03-execution.md) are reviewed through X1-T3.3. The
> [current contracts](../../architecture/affordance-contracts.md) still
> govern Layer 0. Its advertised effects remain binding.

**State.** Measures and state attributes share a finite set of named values
per gauge. Both support `Is`, `IsNot`, `IsSet`, `IsUnset`, `Set` and `Clear`.
Measures add a total order, inclusive one-sided thresholds and strict
`Up` and `Down`. Raw constants stay outside formulas. Absence lies outside
the order and satisfies `IsNot(value)`. Comparing two subjects requires
defined readings of the same gauge. Every condition needs a conforming
reader. A goal can use an existing value even if no action produces it.

**What an action offers.**

- Intent tells the planner why to try an action. A heal can fall short of a
  region change or even hurt the patient. Intent alone establishes no fact.
- Guarantees hold across every resolved outcome, including gameplay failures.
  A spell can spend mana on every cast. A block or refusal before resolution
  spends none. A deterministic action must commit once dispatch succeeds.
- A declared outcome adds promises specific to that outcome. A successful
  heal can promise `Health Up`. A backlash can promise `Health Down`.
  Resolution belongs to the app. A gameplay failure can commit changes.
  A refusal cannot.
- Outcome lists are open by default. Authors may declare a list exhaustive.
  An unlisted outcome on an open list must still satisfy every guarantee.
  Observe the result, discard the unsupported tail and replan if needed.
  A broken guarantee, a broken promise of the selected outcome or an unlisted
  outcome on an exhaustive list is a contract violation.
- Keep an actor's expectations separate from these contracts. An NPC might
  believe poison heals. Defer beliefs about actions and learning from outcomes
  until a game needs them. A mistaken belief cannot excuse a broken guarantee.

**Transitions.** Predict from intent and guarantees. Check the selected
outcome and guarantees as simultaneous constraints. Two `Up` effects
require one strict increase. `Set(Sound)` and `Up` require a defined starting
value below Sound. Reject static contradictions at registration. A conflict
specific to a binding or state rules out that candidate. Enumerate all
compatible predictions. The app owns effort estimates. Repetition belongs
to pursuit.

**Readers and creation.**

- Derived readers evaluate at the modeled node. Restrict access to declared
  dependencies, including component and relation queries with bound subjects,
  fixed values and other modeled readings. Reject dependency cycles. A change
  to query membership can affect both the old and new owners. Compute derived
  values first, then check any promises about them. Opaque readers need
  explicit modeled effects for the planner to predict changes.
- Share the first opaque read across branches. Store changes per node.
  Try every compatible shift nearest first. Recompute derived values on demand.
- A belief can remove a component. Introducing a fixed input requires a
  typed component. A typed belief can replace an existing value.
- Fixed inputs such as base mass stay fixed across planned transitions.
  Check this at the commit boundary, including overwrites and in-place edits.
  External edits between turns are permitted. Revalidate against live state.
- New entities start with only declared state. The app defines reusable
  templates and recipes. The engine validates and instantiates templates and
  exposes the same initial facts and fixed values to planning. Instances are
  independent. Defer parameterized templates until a recipe needs them.
  Creation cannot shift an absent reading. Destruction removes the subject's
  readings and can change readings on surviving subjects.

**Achievement and knowledge.** The app chooses whether a state goal
requires a world fact, the actor's knowledge of that fact, or both.
Another actor can satisfy a world goal without informing the pursuer.
Require evidence of knowledge only when the goal asks for it.

**Achievement and maintenance.** Check the goal before each turn and again
after validating a resolved action, before later reactions. For example,
a dose can become empty during use and a cleanup reaction can remove the
empty vial. The driver can observe the empty vial at commit. If the action
itself destroys the vial, only the final state is observable. A drive can
request the goal again if the condition later lapses. Death, depletion and
entity destruction are separate game decisions.

**Persistence and work limits.** The engine bounds planning work and reports
why a run ended. A budget cutoff or replan limit says nothing about whether
the goal is reachable. The app decides whether the NPC keeps the goal,
when to retry and when to give up.

**Bounded progress (C2).** Fix a live, readable subject and a one-sided
measure threshold. Let `d` count the region boundaries remaining to reach
the threshold, zero once satisfied. Through the first achievement check
that succeeds, count supported commits that strictly reduce `d` as `P`.
Sum all increases in `d` as `R`, including setbacks from the actor's own
actions and changes between turns. Each counted commit removes at least
one boundary, so every prefix satisfies `P + d ≤ initial d + R`.

If total setbacks are bounded by `B`, then `initial d + B` progress
commits suffice to reach the threshold. Check an initially satisfied
goal immediately. Misses can continue indefinitely. The bound
assumes continued liveness and readability and imposes no runtime counter,
time limit or obligation to keep trying.

**Canonical allocation.** [Conformance evidence](implementation-correspondence.md#x1-callback-conformance)
covers the reference readers, `Unit` and example domains with both filters.
Check each new app's readers, weights and ordinary domains against
[X1-T2.4](x1-02-planning.md#x1-t24-canonical-allocation-is-conditional) before use.

**Guard binding and E2.** [X1](x1-02-planning.md#lean-coverage) uses leading
gauge-free guards and retains full admission. Both filters preserve ordered
applicability in Lean. The proofs and Rust implementation are reviewed.

**Open work.** Prove [E1](../../tech-debt.md#x1-dead-ends-e1) and
[travel compression](../../tech-debt.md#x1-travel-compression) against X1 before reuse.

### Extension 1 proof evidence

[Declarations](lean-coverage.md#x1-declarations) cover selection, roles and joint
clauses. The [authoring syntax](../../architecture/affordance-authoring.md#result-roles-and-outcomes)
expands intent inheritance before registration.

The [X1 bounded checks](x1-03-proof.md#evidence-and-limits) exercise
revalidation, observed achievement and progress under interference.
The [earlier gauge checks](checks/extension1_gauges.py) cover a separate
256-level vocabulary. X1-T3.3 uses the registered finite order and
excludes absence. Its progress argument depends only on crossed region
boundaries.

Text and Symbol result machinery is not an Extension 1 obligation: the opinion
keeps them execution-layer wire and handler types the logic never sees, so the
pre-rewrite Text equality classes (old D3.7), their checks, and the Symbol result
domains retired with the sorts and are preserved in git. Within the core,
identity reduction conditions with the witness floor (C-D3.7) and the C-T3.4
relabeling lemma replace the Text representation. A future Symbol state slot (audit
L0.5) would be its own extension and owes a fresh representation and transition
proof; nothing in Layer 0 anticipates it.

### Rebased witness (specification revision)

Step `j`'s witness is step `j`'s world read as a node: the supporting successor
of step `j-1`, or the root at step 0, with its observation and frontier replaced
by the read and its store and steps kept (D5.3). The world supplies a read
before each step after the first and before the terminal check, and the goal is
evaluated on the terminal read. A dispatchable step whose witness has no
successor under its label is `Stale` (D5.6): it is not performed, and execution
stops. T5.2(3) concludes a rebased route, each step an edge of the model from
its witness, and T6.1(2) gives that route the label sequence's cost, since
rebasing keeps the prefix that the weights read.

- Rationale: the planning manager runs one turn per tick, so other actors
  commit between turns, and before step 0 too, since a route planned this tick
  runs from the next. A witness carried from the last commit then disagrees
  with the world the next step reads. A premise that nothing commits between
  turns would make C1 vacuous for every pursuit the manager runs.
- Cost: T5.2(3) and T6.1(2) claim a rebased route, not a route from the root.
  When no outside commit intervenes from planning through the terminal read,
  the rebased route starts at the original root (`t6_1_quiet`, `c1_quiet`).
- Unchanged: D5.1, D5.2, D5.4, T5.1, T5.4, and premises 1 to 3 of D6.1. T5.1
  and `t5_1_faithful` need only an admitted query, which a rerooted one is.
- checks/composition.py: a noise commit before step 0 or step 1 gives the
  rebasing reference `Success` and the carried-witness mutant `Mismatch`; a
  retarget before the terminal check gives `Mismatch`; quiet runs agree. The
  carried-witness mutant fails the check.
- Rust: `a_commit_between_turns_leaves_the_route_supported`, which fails when
  the driver's baseline is carried from the last commit.
- Lean: `World.read`, `Rebases`, `rebaseNode`, `PlanQuery.reroot`,
  `PlanQuery.rebases`, `RRoute`, and `c1` over the rerooted query
  ([Lean coverage](lean-coverage.md)); a validator that never rebases fails the
  `Rebases` law.
- Production: implemented
  ([correspondence map](implementation-correspondence.md)).

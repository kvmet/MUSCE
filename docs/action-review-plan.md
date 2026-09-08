# Remaining action contract repairs

> Status: implemented and independently validated.

Scope: the three remaining findings in [the burndown](action-review-burndown.md).
Baseline: `b5d96a3`. The burndown records completion.

## Contracts

- A result-bound gauge shift compares the selected entity's actual pre-execution
  and post-execution regions. Both readings must exist.
- System audiences use current embodiment when each system's output is flushed.
  Every system still receives the same structural fact batch captured at tick start.
- `SetLocus` and `ClearLocus` describe the root and the descendants whose enclosing
  locus follows it through ordinary containers. Include a nested locus's shell,
  then stop below it. A locus-marked root changes its own enclosing locus but
  blocks propagation to its contents. Use resulting containment and marker state.
- Movement facts remain limited to entities whose own containment link changes.
  App systems choose whether to inspect carried items. No event subscriptions or
  per-descendant movement notifications are introduced.

## 1. Result-bound gauge verification: item 9

Files: `musce_action/src/contract.rs` and its tests.

1. Add a regression whose handler changes an existing entity's gauge and returns
   that entity through a result parameter. Confirm capture currently fails.
2. Retain direct subject snapshots for actor, input, and constant gauge terms.
   For result subjects, capture pre-execution readings across live entities once
   per distinct relevant gauge. Store readings by entity identity; absence of a
   gauge on unrelated entities is normal. Propagate evaluator errors explicitly.
   Retain the existing optional gauge-reader API and use sparse snapshots.
3. During verification, resolve each result subject from the committed outcome
   and compare that identity's before and after region ordinals. Use the existing
   indexed contract errors for missing readings and incorrect direction.
4. Keep the capture inside the test oracle. Work scales with live entities times
   distinct result gauges; direct-only contracts retain their current capture cost.

Tests: existing result with valid Up/Down movement; unchanged and opposite regions;
an unrelated entity changes while the returned one does not; unreadable selected
before/after values; a newly created result with no before reading; multiple result
slots sharing a gauge; unrelated entities without that gauge; direct subjects and
creation freshness still work. Include distinct returned identities, aliased
results, evaluation counts, and existing missing-result and wrong-sort errors.

## 2. Current system audiences: item 10

Files: `musce_action/src/ctx.rs`, `musce_host/src/dispatch.rs`, their tests, and
`musce_ref/benches/tick_work.rs`.

1. Add a host regression that destroys a focused body during one system, then
   narrates to the surviving character during a later system in the same tick.
   Confirm the current cached actor map loses the delivery.
2. Replace `run_systems`' fixed `Actors` argument with a binding provider accepting
   `&World` and returning `Actors`. The host supplies `Sessions::audience_index`;
   the action layer remains independent of session storage.
3. Call the provider after a system returns, once for each nonempty output buffer.
   Resolve every event and its exclusions against that mapping and current world.
   Preserve output order and the single fact drain before the pipeline.
4. Update the benchmark caller to supply an empty binding provider. Keep the public
   `Actors` type's existing meaning as resolved connection-to-actor bindings.

Tests: focused-body destruction and ordinary focus changes; entity/locus output,
exclusions, shared-avatar connections, direct connection output; no provider call
for an empty buffer; multiple events use one refreshed mapping; all systems see
the original fact batch and newly emitted facts remain queued for the next tick.
Output queued before a focus change within one system uses that system's final
binding; a later system cannot reroute an already flushed buffer.

## 3. Locus verification and planning: item 11

Files: `musce_action/src/contract.rs`, `musce_action/src/state.rs`,
`musce_agency/src/planner.rs`, `musce_agency/src/planner/regression.rs`, relevant
tests, and `musce_ref/src/affordances.rs`.

### Vocabulary and execution oracle

1. Add oracle regressions for ordinary containers, empty and occupied nested loci,
   a locus-marked mover, and both Set and Clear. Run the real structural mutations
   and compare with `World::enclosing_locus` as the ground truth.
2. Change descendant verification to include each boundary shell and prune below
   it, including pruning immediately below a marked root. Continue checking the
   root separately. Do not skip mismatches on descendants inside the affected area.
3. Supply the engine-owned `Containment` and `Locus` readers from both
   `StateRegistry::new` and `Default`. Explicit registration of the same typed
   readers remains idempotent; collisions with other types remain errors. This
   supports generated planner predicates without extra app wiring.
   Test both constructors, typed re-registration, collisions, and unknown app ids.

### Structural declaration contract

Planner-eligible handlers must declare every resulting containment and locus-marker
change they make. Effects describe final state, not intermediate mutation order.
A locus guarantee alone does not describe a containment change:
moving into an ordinary container inside a destination also satisfies that
guarantee. Do not infer a parent assignment from `SetLocus`.

Audit the registered handlers and planner fixtures against this rule, including
indirect calls to movement and component mutation helpers. Add reference `Go`'s
actual `SetRelation(Actor, Containment, destination)` alongside `SetLocus`, and
correct other affected declarations. This deliberately strengthens the authoring
contract and changes effect declarations; handler behavior and schema format stay
the same.

### Symbolic regression

1. Prove the resulting locus constructively. For equality, enumerate containment
   paths from the queried entity to the requested first marked ancestor. Require
   every intervening ancestor to lack `Locus`; the queried entity's own marker is
   irrelevant. For unset, require a path ending at unset containment without a
   marked ancestor. For inequality, use a different marked terminal or unset.
   Include every relied-on edge and marker as an ordinary condition.
2. Regress each proof atom through the complete same-step containment and marker
   assignments. Matching assignments discharge it, contradictory assignments
   reject the branch, and untouched atoms become predecessor requirements that
   earlier steps must preserve or establish. Current live paths can prioritize
   enumeration, but cannot discharge a future-state requirement.
3. Use these proofs for every retained locus condition when a step writes
   containment or a locus marker, even without a locus effect. Being outside a
   mover's resulting subtree does not prove that the complete step preserves a
   locus. Keep unchanged locus conditions only across steps with no structural
   consequences.
4. Translate each advertised locus root guarantee into the same resulting-state
   proof obligations and conjoin them with the goal proofs. In valid containment,
   descendants before the next boundary share that root's enclosing locus. This
   makes compatibility depend on predecessor requirements instead of a Boolean
   check against today's tree. Reject direct contradictory assignments, including
   aliases after grounding. Combine distinct compatible witness obligations.
5. Use existing condition conjunctions and knowledge-scoped candidates. Enumerate
   bounded simple paths and combine branches incrementally, rejecting contradictory
   edges and markers and deduplicating before retaining each branch. Bound path
   expansion and branch products themselves, before search-node accounting.
   Missing knowledge or exhausted bounds cannot prove absence or preservation.
6. Preserve the current reverse-index eligibility for locus achievers. Explicit
   locus guarantees remain the discovery mechanism; structural-only steps must
   preserve locus requirements when selected for another goal. Broader discovery
   of derived achievers can be added separately.
7. Account for destruction when preserving generated structural requirements.
   Until cascade effects have a sound symbolic representation, decline a
   destruction predecessor that relies on locus or containment/marker proofs.
   Do not assume an unrelated-looking destruction leaves those proofs intact.
   Existing exclusions for ungroundable result effects remain in force.
   Add cascade regression when a planning consumer needs destruction combined
   with structural requirements.

Tests must execute returned plans through real handlers, verify each declared
effect, and assert the final goal with ordinary world queries:

- Take an item, then move its carrier to satisfy the item's exterior locus goal.
- Move a nested locus's shell while preserving its contents' interior locus goal.
- Refuse to claim that moving an occupied locus moves its contents to the exterior.
- Put an item into or remove it from a nested boundary before moving the carrier.
- Add or remove a locus marker before movement and in a compound movement step.
- Add a marker to carrier C while moving it from Hall to Garden: reject retaining
  its item's Hall locus, and accept the item's resulting C locus. Also reparent
  an item out of the mover during the same step and check its actual destination.
- Preserve locus requirements through marker/relation-only steps, including when
  another goal selects that step; decline unsupported destruction dependencies.
  Check destruction after locus proofs become relation/marker atoms, including
  an apparently unrelated destruction whose cascade invalidates a dependency.
- Preserve a different, unaffected entity's locus goal; reject a move that
  invalidates a carried item's required exterior locus.
- Distinguish overlapping locus effects from effects separated by a boundary.
- Create or remove overlap and separating boundaries through earlier and same-step
  writes; cover grounded aliases and distinct compatible witness obligations.
- Exercise ClearLocus, direct root proofs, missing explicit built-in
  reader registration, equality/inequality/unset, incomplete knowledge, and bounds
  on both path expansion and branch products.
- Confirm ordinary movement still emits facts only for the directly moved root.

## Documentation and completion

Update the affected contracts in the same implementation change:

- `affordances.md`, `affordance-contracts.md`, `gauges.md`: result readings and
  the boundary-respecting locus guarantee.
- `agency/regression.md`, `agency/README.md`: predecessor witnesses, preservation,
  compatibility, and conservative destruction handling; `affordance-authoring.md`
  and `affordances.md`: complete structural declarations and the Go example.
- `networking-and-sessions.md`, `command-dispatch.md`, `concurrency.md`: current
  embodiment at the existing per-system output boundary.
- `facts.md`: make the carried-item derivation example precise about nested locus
  boundaries while retaining its existing emission policy.
- Architecture index and burndown: reflect completed behavior after validation.

Implement items 9 and 10 independently, then integrate item 11 without overlapping
edits to `contract.rs`. Add failing tests before each correction. Run focused
action, host, agency, and reference tests, then the workspace suite, all-target
Clippy, formatting checks, and project hygiene. Local listener tests need TCP
access. No dependency, configuration, wire, or persisted-schema changes are planned.

Have an independent reviewer validate all three fixes, emphasizing executed plans,
same-step effects, retained goals, and output/fact timing. Resolve concrete findings
before completing the burndown. This plan does not include fresh-result planning,
new gauge indexing, scheduling, persisted pursuits, or a full agency review.

# Action review burndown

> Status: in progress. 8 of 11 findings resolved.

Review baseline: `6a2cc69`. Covers `musce_action`, macro authoring, and direct
consumers in the reference app and host. All findings were independently
validated. Order below puts repairs with settled behavior first.

Check an item only after its regression test passes, affected architecture docs
match, and an independent validator confirms the repair.

## First: no design decisions

- [x] **1. Purge survives deletion cascades.** High.
  Snapshot the complete original containment subtree in postorder before deleting
  anything. Skip candidates already removed by a cascade; retain errors for live
  candidates. Test cascaded sibling deletion and descendants reparented during a
  cascade. Every original descendant must be removed without panic.
  Source: `musce_ref/src/admin/mod.rs`.

- [x] **2. Create verification requires a fresh identity.** Medium.
  Retain enough pre-execution identity state to reject an existing entity returned
  as a creation result. Test actor and unrelated existing identities, genuine
  creation, and creation followed by destruction.
  Source: `musce_action/src/contract.rs`.

- [x] **3. Reject existential locals named `Actor`.** Medium.
  Apply the existing reserved-name rule before lowering. Add a compile-failure
  case, cover raw spellings, and preserve binding with an ordinary local name.
  Source: `musce_macros/src/lib.rs`.

- [x] **4. Snapshots respect nested perception boundaries.** Medium.
  Keep a visible nested locus itself, but omit its hidden contents, exits, and
  references to hidden entities. Test that ordinary containers remain visible
  and snapshot membership agrees with the app's visibility predicate.
  Source: `musce_ref/src/pointing.rs`.

- [x] **5. Depleted health means exactly zero hit points.** Medium.
  Correct both gauge projection and strike boundary arithmetic. Test maxima of
  255, 256, 1000, and 65535: positive health must remain above depleted, and a
  strike into depleted must reach zero and permit the death reaction.
  Source: `musce_ref/src/verbs/combat.rs`.

- [x] **6. Social broadcasts reach every connection driving the speaker.** Medium.
  Address the successful first-person account to the acting entity for `say`,
  `wave`, and targeted `wave`, matching action narration. Keep command errors
  connection-addressed. Test shared-avatar connections and bystander delivery.
  Source: `musce_ref/src/verbs/social.rs`.

- [x] **7. Generated constructors accept an input named `actor`.** Low.
  Use the reserved internal naming namespace for the execution actor argument.
  Cover raw spellings and preserve distinct execution-actor and input IDs.
  Source: `musce_macros/src/lib.rs`.

- [x] **8. Dig checks allocation capacity before mutation.** Low.
  Check capacity for the room and both exits before creating any entity. With
  zero, one, or two allocations remaining, world state and the allocation cursor
  must stay unchanged. Three must produce the room and reciprocal exits.
  Source: `musce_ref/src/admin/mod.rs`.

## Next: settled behavior, implementation needs closer review

- [ ] **9. Verify gauge effects on result-bound existing entities.** Medium.
  Capture the necessary pre-execution gauge readings and resolve the result after
  execution. Test a handler that returns an existing entity and shifts its gauge.
  Preserve errors for unreadable before or after values. Inspect snapshot cost
  before choosing the representation. Fresh-result planning is outside this fix.
  Source: `musce_action/src/contract.rs`.

- [ ] **10. Resolve system audiences from current embodiment.** Medium.
  Establish the mutation and output boundary at which derived bindings refresh.
  Test a focused body's destruction followed by narration to the surviving
  character in the same tick. Preserve one shared fact batch per tick and direct
  connection delivery. This may require changing the host/action API boundary.
  Sources: `musce_host/src/dispatch.rs`, `musce_action/src/ctx.rs`.

## Decision required before implementation

- [ ] **11. Align movement effects with nested loci.** Medium.
  `Go` can commit while violating the advertised whole-subtree `SetLocus` effect.
  Choose whether movement must reject states that violate that guarantee, or
  locus effects should respect nested perception boundaries. The latter requires
  coordinated changes to effect verification, agency regression, and docs.
  Decide before hardening agency. Tests must distinguish ordinary containers,
  empty nested loci, occupied nested loci, and a locus-marked moving actor.
  Sources: `musce_ref/src/affordances.rs`, `musce_action/src/contract.rs`,
  `docs/architecture/affordances.md`, `musce_agency/`.

# Action review burndown

> Status: complete. All 11 findings resolved and independently validated.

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

## Result verification and system delivery

- [x] **9. Verify gauge effects on result-bound existing entities.** Medium.
  The oracle snapshots live readings once per distinct result gauge, then compares
  the returned identity's actual before/after regions. Direct subjects retain
  narrow snapshots. Tests cover aliases, scan counts, missing values, fresh
  results, incorrect direction, and indexed errors.
  Source: `musce_action/src/contract.rs`.

- [x] **10. Resolve system audiences from current embodiment.** Medium.
  A provider refreshes bindings once per nonempty system output buffer, after the
  system returns. Tests cover focus changes, destruction fallback, exclusions,
  shared avatars, direct delivery, ordering, and one shared initial fact batch.
  Sources: `musce_host/src/dispatch.rs`, `musce_action/src/ctx.rs`.

## Movement contracts and planning

- [x] **11. Align movement effects with nested loci.** Medium.
  Locus guarantees include boundary shells and stop below marked containers.
  Regression proves resulting loci through containment and marker conditions,
  including complete-step preservation and compatibility between root guarantees.
  Planner-eligible handlers declare all resulting structural changes; `Go`
  advertises its containment assignment. Built-in readers require no app wiring.
  Executed-plan tests cover nested boundaries, earlier and compound mutations,
  inequality/unset goals, grounded aliases, knowledge limits, and bounded search.
  Destruction with structural requirements is declined pending cascade regression.
  Movement facts remain limited to directly moved entities.
  Sources: `musce_ref/src/affordances.rs`, `musce_action/src/contract.rs`,
  `musce_action/src/state.rs`, `musce_agency/src/planner/`.

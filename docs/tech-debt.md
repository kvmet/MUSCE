# Tech debt

Work left for later on purpose. Each item says what it is, why it waits, and
what done looks like. Delete an item when it is done.

## `too_many_arguments` allows

Nine functions still need review for `clippy::too_many_arguments`.
Some take independent arguments. Others pass the same group through
several calls, and that group could be one value. Review each function
when working in its file.

| Function | File |
|---|---|
| `run_systems` | `musce_action/src/ctx.rs` |
| `evaluate_metered` | `musce_action/src/state.rs` |
| `evaluate_locals` | `musce_action/src/state.rs` |
| `bind_by_guards` | `musce_action/src/state/binding.rs` |
| `fixed_candidates` | `musce_action/src/state/fixed.rs` |
| `visit` | `musce_agency/src/plan.rs` |
| `filtered_labels` | `musce_agency/src/plan/guided.rs` |
| `travel_candidates` | `musce_agency/src/plan/walk.rs` |
| `cut` | `musce_agency/src/plan/estimate/prefix.rs` |

A known candidate: `run_systems` takes the audience index and the
`SessionView` separately, and the host's session floor supplies both.

Done when each site either takes a struct for a group its callers share, or
keeps the allow with a one-line reason.

## App terminology

Check engine code, tests, messages and docs for `game` where the engine
means `app`. Only `musce_ref` is a game in this repository.

This can wait for a wording pass. Review each match in context. Use `app`
for any application the engine hosts, including in test names such as
`fresh_boot_seeds_operator_and_game`. Keep `game` for the reference game.

## Nested possession

When an app lets players drive characters that have controllers of their own,
define who may drive each body and how players release control. The session
can attach to a character below the [control root](architecture/ecs-and-relations.md#control-and-focus).
Test control and release when several controllers share a target.

## App migrations

When an incompatible app change must preserve saves, add a fallible conversion
before `World::load`. Validate the converted world and preserve existing IDs and
`next_id`. In one transaction, check the expected old [app version](architecture/persistence.md#app-identity-and-version)
and commit all row changes and the new version before play. Reload after an
uncertain commit.

Test a renamed tag with an unchanged engine version, rollback on failure,
retry and a second boot that skips conversion. When a migration adds or removes
entities, allocate fresh IDs from the saved counter and record deletions.
Decide whether an empty result should trigger seeding. Test restart after
adding an entity, removing one and removing the last.

## Waiting commands across character changes

[Waiting commands](architecture/command-dispatch.md) belong to the connection
and use its actor at execution. When an app supports character selection or
needs per-character queues, decide whether `@play` keeps waiting input, discards
it or binds it to the original character. Test lines and pointed actions on a
switch, on reselecting the same character and on a failed selection.

## Session-specific snapshots

When two sessions driving the same actor need different views, give the app's
[snapshot callback](architecture/engine-and-app.md#the-app-injection) the session
verdict. Keep existing callbacks usable. Test the child record, contents links
and details for both sessions before and after one session uses `@quell`.

## X1 observation equality

[Observation equality](../musce_action/src/state/retained.rs) can visit a
shared key several times. Measure comparisons of live and predicted states
before adding a sorted merge of each baseline with its edits.

Keep the merge only if it improves representative workloads and agrees
with the current comparison across different baselines, explicit clears,
dead subjects, fixed inputs and unequal frontiers.

## X1 dead ends (E1)

Keep `steps_remaining` for ranking. Before pruning a node, prove
[E1](proofs/affordance-planning/04-estimators.md#d4101-contract) for both X1
goals. No successful continuation can fit the remaining action horizon.
Account for intent, ordinary results that alias existing entities, template
births, native repairs and gauge changes. A `Perform` goal needs a matching
edge even when the state stays the same. Check against exhaustive search
and specify which callback errors and charges remain observable.

## X1 travel compression

[Layer 0 walks](proofs/affordance-planning/04-walks-proof.md) count levels.
X1 counts actions. Prove which walks can be combined without changing the
horizon, result references, replay, distinct plans or minimum cost. Paths
to the same room can have different prefix costs. Check derived gauges
and `Perform` on arrival against search with individual movement steps.

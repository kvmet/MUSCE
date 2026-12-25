# Tech debt

Work left for later on purpose. Each item says what it is, why it waits, and
what done looks like. Delete an item when it is done.

## `too_many_arguments` allows

Eleven functions still need review for `clippy::too_many_arguments`.
Some take independent arguments. Others pass the same group through
several calls, and that group could be one value. Review each function
when working in its file.

| Function | File |
|---|---|
| `run_systems` | `musce_action/src/ctx.rs` |
| `evaluate_metered` | `musce_action/src/state.rs` |
| `evaluate_locals` | `musce_action/src/state.rs` |
| `gauge_threshold` | `musce_action/src/state.rs` |
| `bind_by_guards` | `musce_action/src/state/binding.rs` |
| `fixed_candidates` | `musce_action/src/state/fixed.rs` |
| `literal` (test helper) | `musce_action/src/state/tests/guards.rs` |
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

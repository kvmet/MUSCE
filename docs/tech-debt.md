# Tech debt

Work left for later on purpose. Each item says what it is, why it waits, and
what done looks like. Delete an item when it is done.

## Destroying an unallocated ID blocks a later Create

Call [`StateRegistry::successors`](../musce_action/src/state/successor.rs)
with `Destroy` on a constant equal to `World::next_id()`. The node records
the unused ID as dead. A plain `Create` from that node returns no successors.
The same `Create` from the original node returns one.

Layer 0 rejects constants at or above the frontier before search. Address
this before relying on direct successors with unrestricted constants.

Done when a regression test shows that destroying an unallocated ID leaves
the next creation's binding, liveness and frontier unchanged relative to
creating from the original node. A real destruction must still take effect.

## `too_many_arguments` allows

Twelve functions silence `clippy::too_many_arguments`. Some take arguments that
are independent, and a struct would only rename them. Others likely pass the
same group (such as the world, the registry, and the verdict) through several
calls, and that group could be one value. Nothing is broken, so this waits
until someone works in these files.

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
| `sim_loop` | `musce_host/src/lib.rs` |

A known candidate: `run_systems` takes the audience index and the
`SessionView` separately, and the host's session floor supplies both.

Done when each site either takes a struct for a group its callers share, or
keeps the allow with a one-line reason.

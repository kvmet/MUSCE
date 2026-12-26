# proofs

A Lean 4 model of the mutation path's evaluation rules: the validate/commit
split, atomicity, and invariant preservation from
`docs/architecture/mutations.md`, as `inductive` judgments plus the theorems
they exist to prove.

The model is a *model*. Theorems are about these definitions, not about the
Rust; `musce_core`/`musce_action` remain ground truth, and each file names the
Rust it mirrors. When they disagree, the Lean is the bug.

## Setup

```sh
curl https://elan.lean-lang.org/elan-init.sh -sSf | sh -s -- -y   # installs elan, then lake/lean
cd proofs && lake build                                  # core only, no deps to fetch
```

`~/.elan/bin` may need adding to your `PATH`. Edit in VS Code with the Lean
extension to see goals live, or read type info with
`lake env lean MusceProofs/Execute.lean`.

## Status

Partial. Four theorems are already proved with no `sorry`: `commit_total`
(mutate is infallible by construction), `success_unique` (success is unique),
`fail_no_change` (failures never touch the world), `subject_create` (a created
subject is live). Three are stubbed with `sorry`:

- `execute_agrees_Exec` — the function/judgment bridge.
- `inv_preserved` — invariant preservation; pre-cased into the seven action
  goals, which is where the real work lives. A case that will not close is a
  finding about `world.rs`.
- `afford_commit_whole` — the affordance-layer analog, needing its commit to
  ride valid structural actions.

Check with `#print axioms <name>` (a proved theorem must not list `sorryAx`)
and `rg sorry MusceProofs`. `TODO(model)` marks the remaining model gap: the
`Destroy` per-relation cascade, which must close before `inv_preserved` means
anything for `destroy`.

## Layout

| File | Mirrors |
|------|---------|
| `MusceProofs/World.lean` | `musce_core::World` (cold model + `Invariant`) |
| `MusceProofs/Action.lean` | `Mutation`, `MutationKind`, `ApplyError` |
| `MusceProofs/Execute.lean` | `apply`: `Ok`/`Fail` rules, total `commit`, `Exec`, theorems |
| `MusceProofs/Afford.lean` | affordance performer: gate/guards/contested judgment, separate from `Exec` |

## X1 state and evaluation

[Planning/Evaluation.lean](Planning/Evaluation.lean) extends L0.Language
with named measures, attributes, readers and gauge tests. The
[coverage map](../docs/proofs/affordance-planning/lean-coverage.md#x1-section-1)
lists the theorems and the CPU limited check.

[Planning/Contracts.lean](Planning/Contracts.lean) covers
[X1 declarations](../docs/proofs/affordance-planning/lean-coverage.md#x1-declarations).
[Planning/Templates.lean](Planning/Templates.lean) covers creation defaults.
[Planning/Modeled.lean](Planning/Modeled.lean) covers fixed inputs and gauge choices.
[Planning/Results.lean](Planning/Results.lean) covers ordinary binding and both filters.
[Planning/Native.lean](Planning/Native.lean) enumerates native repairs with templates.
[Planning/Transition.lean](Planning/Transition.lean) defines observable successors.
[Planning/Fixed.lean](Planning/Fixed.lean) constructs fixed inputs after native repair.
[Planning/Gauges.lean](Planning/Gauges.lean) enumerates joint gauge assignments.
[Planning/Bindings.lean](Planning/Bindings.lean) enumerates frontiers and result tuples.
[Planning/Successors.lean](Planning/Successors.lean) proves X1-T2.1 for one applicable label.
[Planning/Core.lean](Planning/Core.lean) embeds Layer 0 states, effects and result bindings.
[Planning/Preservation.lean](Planning/Preservation.lean) proves X1-T2.2 for successors and routes.
[Planning/Planner.lean](Planning/Planner.lean) proves X1-T2.3 for guided search.
[Planning/GuardBinding.lean](Planning/GuardBinding.lean) proves ordered applicability under guard binding.
[Planning/Prefix.lean](Planning/Prefix.lean) proves E2 for resolved conditions and ordered applicability with both filters.
[Planning/Canonical.lean](Planning/Canonical.lean) proves X1-T2.4 under transport laws.
[Planning/Exclusions.lean](Planning/Exclusions.lean) covers conditional exclusions in X1-T2.5.
[Planning/Frontier.lean](Planning/Frontier.lean) restricts ordinary domains and proves core agreement on common routes.
[Planning/FixedLabel.lean](Planning/FixedLabel.lean) proves direct admission equivalent to search admission.
[Planning/Revalidation.lean](Planning/Revalidation.lean) applies [Replay](Planning/Replay.lean)
to fixed X1 labels and proves X1-T2.6 and canonical equivalence at the new root.
[Planning/Observation.lean](Planning/Observation.lean) covers X1-T3.1 and the
criterion for a smaller observation.
[Planning/Execution.lean](Planning/Execution.lean) proves X1-T3.2 over finite pursuit prefixes.
[Planning/Progress.lean](Planning/Progress.lean) proves X1-T3.3 for one-sided measure thresholds.
The [coverage map](../docs/proofs/affordance-planning/x1-02-planning.md#lean-coverage)
links the query, core agreement, queue and metering proofs.
[Planning/BindingTests.lean](Planning/BindingTests.lean) checks allocation, aliases and filters.
[Planning/NativeTests.lean](Planning/NativeTests.lean) checks template pins and repairs.
[Planning/ReaderTests.lean](Planning/ReaderTests.lean) checks Load and query membership.
[Planning/FixedTests.lean](Planning/FixedTests.lean) checks Mass and Load across repairs.
[Planning/GaugeTests.lean](Planning/GaugeTests.lean) checks correlated readings and slot order.
[Planning/SuccessorTests.lean](Planning/SuccessorTests.lean) follows a created book across two actions.
With L0 built, run the checks in order from `proofs/`.

```sh
mkdir -p .lake/build/lib/lean/Planning
LEAN_NUM_THREADS=2 lake env lean -j2 -o .lake/build/lib/lean/Planning/Evaluation.olean Planning/Evaluation.lean
LEAN_NUM_THREADS=2 lake env lean -j2 -o .lake/build/lib/lean/Planning/Contracts.olean Planning/Contracts.lean
LEAN_NUM_THREADS=2 lake env lean -j2 -o .lake/build/lib/lean/Planning/Templates.olean Planning/Templates.lean
LEAN_NUM_THREADS=2 lake env lean -j2 -o .lake/build/lib/lean/Planning/Modeled.olean Planning/Modeled.lean
LEAN_NUM_THREADS=2 lake env lean -j2 -o .lake/build/lib/lean/Planning/Results.olean Planning/Results.lean
LEAN_NUM_THREADS=2 lake env lean -j2 -o .lake/build/lib/lean/Planning/Native.olean Planning/Native.lean
LEAN_NUM_THREADS=2 lake env lean -j2 -o .lake/build/lib/lean/Planning/Transition.olean Planning/Transition.lean
LEAN_NUM_THREADS=2 lake env lean -j2 -o .lake/build/lib/lean/Planning/Fixed.olean Planning/Fixed.lean
LEAN_NUM_THREADS=2 lake env lean -j2 -o .lake/build/lib/lean/Planning/Gauges.olean Planning/Gauges.lean
LEAN_NUM_THREADS=2 lake env lean -j2 -o .lake/build/lib/lean/Planning/Bindings.olean Planning/Bindings.lean
LEAN_NUM_THREADS=2 lake env lean -j2 -o .lake/build/lib/lean/Planning/Successors.olean Planning/Successors.lean
LEAN_NUM_THREADS=2 lake env lean -j2 -o .lake/build/lib/lean/Planning/Core.olean Planning/Core.lean
LEAN_NUM_THREADS=2 LEAN_IMPORT_WORKERS=2 lake env lean -j2 -o .lake/build/lib/lean/Planning/Preservation.olean Planning/Preservation.lean
for name in Query Goals GuardBinding GuardBindingTests Prefix PrefixTests Routes Agreement Guided Coverage Meter Guarantees Frontier Edges Work Planner PlannerTests Transport Canonical Exclusions Replay FixedLabel Revalidation Observation Execution Progress
do
  LEAN_NUM_THREADS=2 LEAN_IMPORT_WORKERS=2 lake env lean -j2 \
    -o ".lake/build/lib/lean/Planning/$name.olean" "Planning/$name.lean" || break
done
LEAN_NUM_THREADS=2 lake env lean -j2 Planning/BindingTests.lean
LEAN_NUM_THREADS=2 lake env lean -j2 Planning/NativeTests.lean
LEAN_NUM_THREADS=2 lake env lean -j2 -o .lake/build/lib/lean/Planning/ReaderTests.olean Planning/ReaderTests.lean
LEAN_NUM_THREADS=2 lake env lean -j2 Planning/FixedTests.lean
LEAN_NUM_THREADS=2 lake env lean -j2 Planning/GaugeTests.lean
LEAN_NUM_THREADS=2 lake env lean -j2 Planning/SuccessorTests.lean
```

## L0: the affordance-planning formalization

`L0/` encodes `docs/proofs/affordance-planning` Sections 1 through 6. The
Section 1 through 3 files hold the observation and language layers, the structural-fact transitions, the nominal
relation with its C-D2.5 certificate, the allocator and binding store, and the
trace layer (completed nominal traces, the C-D3.9 successor enumeration, the
C-T3.5 correspondence). `L0/Search.lean` holds Section 4's D4.6 procedure and
D4.5 meter over a successor interface, with T4.2 through T4.5.
`L0/Exec.lean` holds Section 5's reference validator over the same interface
(T5.2, T5.3, T5.4) and Section 6's combined theorem `t6_1` (C1).
`L0/Plan.lean` instantiates both with the Section 1 through 3 model: search
nodes are represented traces, `Post_Q` runs the C-D3.9 procedure of
`L0/Enumeration.lean` and charges its counted work, and
dispatch evaluates guards with C-T1.3's procedure. It proves T4.1, T5.1, and
C1 over the model (`c1`). `L0/FlipTests.lean` builds the T5.4(2) flipping
steps over that model, and `L0/MeterTests.lean` checks the D4.5 charges on
walks and scans, including exhaustion partway through.
`L0/Canonical.lean` holds C-T3.6, allocation canonicalization over completed
routes (`cT3_6_canonical`, written, pending review). The
[coverage map](../docs/proofs/affordance-planning/lean-coverage.md) records
each specification item's Lean counterpart and verdict. `L0/Travel.lean`
applies C1 to expanded travel prefixes with live guards and a goal tested
over terminal perception. The search over rooms remains a paper proof.
Resolve a disagreement between the model and the game in the specification
and check both implementations against the decision.

Build with `lake build L0` (Mathlib required). The C-T3.4 components
(`cT3_4_traceLift`, `cT3_4_trace_formulas`, `cT3_4_trace_exclusions`,
`cT3_4_trace_weights`, `cT3_4_trace_provenance`), the finiteness of the
successor set (`succSetL_finite`), the C-D3.9 procedure's exactness
(`mem_succOut`) and meter (`enumLabel_atomic`), finiteness of represented
traces within `H` (`cD3_10_traces_finite`), the C-D3.10 state-count bound
(`cD3_10_bound`), the one-step and trace-level
correspondence theorems (`emits_stepOk`, `cT3_9_step_complete`,
`cT3_5_trace_sound`, `cT3_5_trace_complete`), and allocation
canonicalization (`cT3_6_canonical`) are proved as stated with no
`sorry`; each
depends only on `[propext, Classical.choice, Quot.sound]`.

The authority context is an opaque type parameter `Au`. Each schema's gate
(`Schema.gate`) reads a context, the actor, and the resolved inputs; planning
evaluates it at the query's fixed context (`Query.auth`), and dispatch at the
current context the world supplies per step (`World.auth`).

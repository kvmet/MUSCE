# proofs

A Lean 4 model of the executor's evaluation rules: the validate/commit split,
atomicity, and invariant preservation from `docs/architecture/actions.md`, as
`inductive` judgments plus the theorems they exist to prove.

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
| `MusceProofs/Action.lean` | `Action`, `ActionKind`, `ExecError` |
| `MusceProofs/Execute.lean` | `execute`: `Ok`/`Fail` rules, total `commit`, `Exec`, theorems |
| `MusceProofs/Afford.lean` | affordance performer: gate/guards/contested judgment, separate from `Exec` |

import Lake
open Lake DSL

package musceProofs where
  -- Executor model is core-only; the planning formalization uses Mathlib.

@[default_target]
lean_lib MusceProofs

require mathlib from git "https://github.com/leanprover-community/mathlib4" @ "master"

@[default_target]
lean_lib Planning

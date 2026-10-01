import Lake
open Lake DSL

package musceProofs where
  -- Model-only: Lean core, no mathlib, so the checkout needs no dep fetch.

@[default_target]
lean_lib MusceProofs

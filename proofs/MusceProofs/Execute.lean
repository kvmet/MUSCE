/-
  The executor's evaluation rules, mirroring `musce_action::executor::execute`.
  Shape of the semantics, per the architecture's atomicity rule ("all permitted
  failures precede the first mutation, and the mutate phase is infallible by
  construction"):

  - `Ok` is the validation judgment: one rule per check the Rust mutators make,
    and a failed check yields an `Error`, never a half-applied mutation.
  - `commit` is a TOTAL function `Action → World → World`. Infallibility by
    construction is encoded in the type: there is no `Option` and no partiality
    to fail in. It is only meaningful on valid pairs; see `commit_total`.
  - `Exec` is the evaluation judgment tying them together.

  The theorem stubs at the bottom are the claims the model exists to prove.
  Each carries `sorry`; `#print axioms` on a closed theorem must never list
  `sorryAx`.
-/

import MusceProofs.Action

/-! # Executor evaluation rules and target theorems -/

open scoped Classical

/--
An id is available when the space has capacity and the id is unused. Stands for
the capacity check `World::create` performs (its `IdSpaceExhausted` error).
-/
def capacityOk (w : World) (fresh : Entity) : Prop :=
  ¬ w.live fresh ∧ w.capacityExhausted = false

/-- The validation judgment: exactly the pairs an executor may commit. -/
inductive Ok : Action → World → Prop where
  /-- `move_entity` rejects a missing entity or container. -/
  | move {e into : Entity} {w : World} (he : w.live e) (hto : w.live into) :
      Ok (.move e into) w
  /-- `create` needs a free identity and a live id space. -/
  | create {fresh : Entity} {c : Value} {w : World} (hfresh : capacityOk w fresh) :
      Ok (.create fresh c) w
  /-- `Destroy` names a live subject; the typed despawn's idempotent no-op is
  deliberately not inherited (the Rust returns `NoSuchEntity` here). -/
  | destroy {e : Entity} {w : World} (he : w.live e) : Ok (.destroy e) w
  /-- `SetComponent` needs a live entity and a tag the registry owns, which is
  never a reserved relation/identity tag (`RelationTag`/`IdentityTag`). -/
  | setComponent {e : Entity} {t : Tag} {v : Value} {w : World}
      (he : w.live e) (hreg : w.registered t) (hnot : ¬ w.reservedTags t) :
      Ok (.setComponent e t v) w
  | removeComponent {e : Entity} {t : Tag} {w : World}
      (he : w.live e) (hreg : w.registered t) : Ok (.removeComponent e t) w
  /-- `relate_tag` rejects an unknown kind, a missing endpoint, and, for an
  acyclic kind, a target that already reaches the source (`Cycle`). -/
  | relate {source target : Entity} {k : Kind} {w : World}
      (hk : w.registered k) (hsource : w.live source) (htarget : w.live target)
      (hacyclic : w.acyclicKinds k → ¬ World.Reach w k target source) :
      Ok (.relate source target k) w
  | unrelate {source : Entity} {k : Kind} {w : World}
      (hk : w.registered k) (hsource : w.live source) : Ok (.unrelate source k) w

/-- The error judgment: validation failed, so the world is untouched. -/
inductive Fail : Action → World → Error → Prop where
  | refused {a : Action} {w : World} {e} (h : ¬ Ok a w) : Fail a w e

/--
The mutate phase, total by construction. Every case below is a whole-world
update that cannot fail; the precondition that makes it *meaningful* lives in
`Ok`, not here.

TODO(model): `destroy` performs only the containment reparent for e's direct
contents. The full per-relation-kind `Cascade` policy (DespawnSources /
Reparent / Detach) and clearing e's own relation rows are not modeled yet; they
must be before `inv_preserved` is trusted for `destroy`.
-/
def commit : Action → World → World
  | .move e into, w =>
      { w with container := fun x => if x = e then some into else w.container x }
  | .create fresh _, w =>
      { w with
        live := fun x => x = fresh ∨ w.live x
        container := fun x => if x = fresh then none else w.container x }
  | .destroy e, w =>
      { w with
        live := fun x => x ≠ e ∧ w.live x
        -- Reparent e's direct contents up to e's own container.
        -- TODO(model): full per-kind cascade and clearing e's relation rows.
        container := fun x =>
          if w.container x = some e then w.container e
          else if x = e then none else w.container x }
  | .setComponent e t v, w =>
      { w with components := fun x tag => if x = e ∧ tag = t then some v else w.components x tag }
  | .removeComponent e t, w =>
      { w with components := fun x tag => if x = e ∧ tag = t then none else w.components x tag }
  | .relate source target k, w =>
      { w with rels := fun j x => if j = k ∧ x = source then some target else w.rels j x }
  | .unrelate source k, w =>
      { w with rels := fun j x => if j = k ∧ x = source then none else w.rels j x }

/-- `execute` as a function: validate, then commit, never anything between. -/
noncomputable def execute (a : Action) (w : World) : Sum World (Error × World) :=
  if _ : Ok a w then .inl (commit a w) else .inr (⟨⟨a.kind, a.subject, "validation failed"⟩, w⟩)

/-- The evaluation judgment: one constructor per rule of the semantics. -/
inductive Exec : Action → World → Sum World (Error × World) → Prop where
  | ok {a : Action} {w : World} (h : Ok a w) : Exec a w (.inl (commit a w))
  | fail {a : Action} {w : World} {e} (h : ¬ Ok a w) : Exec a w (.inr (e, w))

/--
The model is a faithful image of the Rust `execute`: the function and the
judgment agree. Everything proven about `Exec` transfers to `execute` through
this bridge.
-/
theorem execute_agrees_Exec (a : Action) (w : World) (r : Sum World (Error × World)) :
    execute a w = r ↔ Exec a w r := by
  unfold execute
  by_cases h : Ok a w
  · simp [h]
    sorry -- the reverse direction needs the `w'`/error component witnessed
  · simp [h]
    sorry

/-- The mutate phase is infallible by construction: it is a total function. -/
theorem commit_total (a : Action) (w : World) : ∃ w' : World, commit a w = w' :=
  ⟨commit a w, rfl⟩

/-- Every permitted failure leaves the world exactly as it was. -/
theorem fail_no_change {a : Action} {w : World} {r e} (h : Exec a w r) (he : r = .inr (e, w)) :
    r = .inr (e, w) ∧ ∀ w₂, Exec a w (.inr (e, w₂)) → w₂ = w := by
  cases h
  · cases he -- `inl` vs `inr`
  · exact ⟨he, fun w₂ h₂ => by cases h₂; rfl⟩

/--
Success is unique: a valid action in a given world has exactly one committed
outcome. (Full two-sided determinism, success *and* failure identity, also
holds at the structural layer because `execute` is a function; this one-sided
form is the version that survives the contested affordance layer in
`Afford.lean`, where failure may take more than one shape.)
-/
theorem success_unique {a : Action} {w w₁ w₂ : World}
    (h₁ : Exec a w (.inl w₁)) (h₂ : Exec a w (.inl w₂)) : w₁ = w₂ := by
  cases h₁
  cases h₂
  rfl -- both sides are `commit a w`

/--
Structural invariants survive every committed action: the whole model's reason
to exist. Each action case is real work, and a case that will not close is a
finding about `world.rs`.
-/
theorem inv_preserved {a : Action} {w w' : World}
    (hw : World.Invariant w) (h : Exec a w (.inl w')) : World.Invariant w' := by
  cases h
  cases a
  -- seven goals, one per executor primitive; each unfolds `commit` and the
  -- matching `Ok` premises.
  all_goals sorry

/-- `Create` returns a subject that is live in the resulting world. -/
theorem subject_create {fresh : Entity} {c : Value} {w w' : World}
    (h : Exec (.create fresh c) w (.inl w')) : w'.live fresh := by
  cases h
  simp [commit]

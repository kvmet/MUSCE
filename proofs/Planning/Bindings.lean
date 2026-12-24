import Planning.Transition

/-! X1-D2.4. Allocate Create roles before asking for ordinary candidates. -/

namespace Planning.Transition
open L0 Results

variable {R C G A P L : Type} {S : G → Scale} {V : C → Type}
variable [DecidableEq P] (step : Step A P L R V S)

def created : List P :=
  (step.prediction.effects.filterMap fun
    | .core (.create q) => some q
    | _ => none).dedup

theorem created_nodup : (created step).Nodup := List.nodup_dedup _

theorem mem_created (q : P) :
    q ∈ created step ↔ Clause.core (.create q) ∈ step.prediction.effects := by
  rw [created, List.mem_dedup, List.mem_filterMap]
  constructor
  · rintro ⟨c, h, eq⟩
    cases c with
    | gauge => contradiction
    | core ef => cases ef <;> simp_all
  · exact fun h => ⟨_, h, rfl⟩

theorem resolved_create (η : Env P) (q : P) :
    ResolvedEffect.create q ∈ nativeEffects step η ↔ q ∈ created step := by
  rw [mem_created, nativeEffects, List.mem_filterMap]
  constructor
  · rintro ⟨c, h, eq⟩
    cases c with
    | gauge => contradiction
    | core ef => cases ef <;> simp_all [resolveEffect]
  · exact fun h => ⟨_, h, rfl⟩

def seedOf (b : Binding P) : Binding P :=
  fun q => if q ∈ created step then b q else none

/-- Unused IDs in the interval are temporary allocations. -/
def allocations (start finish : Entity) : List (Binding P) :=
  let roles := created step
  let seeds := Results.tuples (fun _ => List.range' start (finish - start)) roles (fun _ => none)
  seeds.filter fun seed => decide ((roles.map fun q => (seed q).getD 0).Nodup)

theorem mem_allocations (start finish : Entity) (seed : Binding P) :
    seed ∈ allocations step start finish ↔
      (∀ q ∈ created step, ∃ e ∈ Issued start finish, seed q = some e) ∧
      (∀ q ∉ created step, seed q = none) ∧
      ∀ x ∈ created step, ∀ y ∈ created step, (seed x).getD 0 = (seed y).getD 0 → x = y := by
  have range (e : Entity) : e ∈ List.range' start (finish - start) ↔ e ∈ Issued start finish := by
    rw [List.mem_range'_1, Issued, Finset.mem_Ico]
    rcases le_total start finish with h | h
    · rw [Nat.add_sub_of_le h]
    · rw [Nat.sub_eq_zero_of_le h, Nat.add_zero]
      exact iff_of_false (fun a => (not_lt_of_ge a.1) a.2)
        (fun a => (not_lt_of_ge (h.trans a.1)) a.2)
  unfold allocations
  dsimp only
  rw [List.mem_filter, tuples_exact _ _ (created_nodup step), decide_eq_true_eq,
    List.nodup_map_iff_inj_on (created_nodup step)]
  simp only [fits, range, and_assoc]

variable (pre : Predecessor S P R C)

def allocated (start finish : Entity) (b : Binding P) : Prop :=
  let η := env pre b
  let es := nativeEffects step η
  let births := (createVals es η.resultVal).toFinset
  NominalInputs es pre.core births η.resultVal start ∧
    Certificate start finish ∧ births ⊆ Issued start finish

omit [DecidableEq P] in
theorem certified_iff [DecidableEq C] [DecidableEq R] [Fintype R] {F : C → Type}
    (m : Model R V F S) (before : State R A P F S) (finish : Entity) (b : Binding P)
    (after : Observation R C) :
    let pre := predecessor m step before
    let p := patch step before (env pre b)
    p.certified m.native before.frontier finish after ↔
      allocated step pre before.frontier finish b ∧ p.projects m.native after := by
  simp only [Patch.certified, allocated, patch, predecessor, and_assoc]

theorem allocation_iff {start finish : Entity} {b : Binding P}
    (active : ∀ q ∈ created step, q ∈ step.prediction.roles) (exactRoles : step.prediction.exact b) :
    allocated step pre start finish b ↔ FrontierAt start pre.core ∧ Certificate start finish ∧
      seedOf step b ∈ allocations step start finish := by
  let η := env pre b
  let es := nativeEffects step η
  have role (q : P) : q ∈ createParams es ↔ q ∈ created step := resolved_create step η q
  have val (q : P) (h : q ∈ created step) : (seedOf step b q).getD 0 = η.resultVal q := by
    simp [seedOf, h, η, env]
  rw [mem_allocations]
  constructor
  · rintro ⟨⟨front, _, _, inj⟩, cert, issued⟩
    refine ⟨front, cert, ?_, fun q h => by simp [seedOf, h], ?_⟩
    · intro q h
      obtain ⟨e, he, _⟩ := Part.bound exactRoles (active q h)
      refine ⟨η.resultVal q, issued (List.mem_toFinset.mpr ?_), by simp [seedOf, h, η, env, he]⟩
      exact List.mem_filterMap.mpr ⟨.create q, (role q).mpr h, rfl⟩
    · intro x hx y hy eq
      rw [val x hx, val y hy] at eq
      exact inj ((role x).mpr hx) ((role y).mpr hy) eq
  · rintro ⟨front, cert, inside, _, inj⟩
    have issued : (createVals es η.resultVal).toFinset ⊆ Issued start finish := by
      intro e he
      obtain ⟨q, hq, rfl⟩ := mem_createVals (List.mem_toFinset.mp he)
      have h := (role q).mp hq
      obtain ⟨v, hv, eq⟩ := inside q h
      rwa [← val q h, eq, Option.getD_some]
    refine ⟨⟨front, ?_, rfl, ?_⟩, cert, issued⟩
    · intro e he
      have bounds := Finset.mem_Ico.mp (issued he)
      exact ⟨bounds.1, bounds.2.le.trans cert.2⟩
    · intro x hx y hy eq
      have h := (role x).mp hx
      have k := (role y).mp hy
      exact inj x h y k (by rw [val x h, val y k]; exact eq)

/-- The caller supplies the ordinary roles in declaration order. -/
structure BindingScope (ordinary : List P) : Prop where
  active : ∀ q ∈ created step, q ∈ step.prediction.roles
  nodup : ordinary.Nodup
  roles : ∀ q, q ∈ ordinary ↔ q ∈ step.prediction.roles ∧ q ∉ created step
  declaration : admitted step.prediction step.declarationFilter
  request : admitted step.prediction step.requestFilter

variable (ordinary : List P) (provide : Predecessor S P R C → Binding P → P → List Entity)

def eligible (start finish : Entity) (b : Binding P) : Prop :=
  step.prediction.exact b ∧ (∀ q e, b q = some e → e ∈ identities) ∧
    satisfies pre b step.declarationFilter ∧ satisfies pre b step.requestFilter ∧
    allocated step pre start finish b

def offered (b : Binding P) : Prop :=
  ∀ q ∈ ordinary, ∃ e ∈ provide pre (seedOf step b) q, b q = some e

variable [DecidableEq L]

def bindings (start : Entity) : List (Entity × Binding P) :=
  if FrontierAt start pre.core then
    (frontiers start maxIdentity).flatMap fun finish =>
      (allocations step start finish).flatMap fun seed =>
        (Results.predict pre provide ordinary seed step.declarationFilter step.requestFilter).map
          fun b => (finish, b)
  else []

theorem bindings_exact (scope : BindingScope step ordinary) (start finish : Entity) (b : Binding P)
    (bounded : Certificate start finish → ∀ seed ∈ allocations step start finish,
      ∀ q ∈ ordinary, ∀ e ∈ provide pre seed q, e ∈ identities) :
    (finish, b) ∈ bindings step pre ordinary provide start ↔
      eligible step pre start finish b ∧ offered step pre ordinary provide b := by
  have mem : (finish, b) ∈ bindings step pre ordinary provide start ↔
      FrontierAt start pre.core ∧ Certificate start finish ∧
      ∃ seed ∈ allocations step start finish, fits (provide pre seed) ordinary seed b ∧
        satisfies pre b step.declarationFilter ∧ satisfies pre b step.requestFilter := by
    unfold bindings
    split
    next h =>
      have filters (seed b : Binding P) := predict_exact pre provide ordinary scope.nodup seed b
        step.prediction _ _ scope.declaration scope.request
      simp [h, mem_frontiers, Certificate, filters, and_assoc, and_comm]
    next h => simp [h]
  rw [mem]
  constructor
  · rintro ⟨front, cert, seed, hs, fit, decl, req⟩
    obtain ⟨inside, outside, _⟩ := (mem_allocations step start finish seed).mp hs
    have createdSome (q : P) (hq : q ∈ created step) : (seed q).isSome := by
      obtain ⟨e, _, he⟩ := inside q hq
      simp [he]
    have exactRoles : step.prediction.exact b := by
      apply exact_roles fit
      · intro q
        rw [scope.roles]
        by_cases h : q ∈ created step
        · simp [h, Option.isSome_iff_ne_none.mp (createdSome q h)]
        · simp [h, outside q h]
      · intro q h
        apply scope.active
        by_contra absent
        simp [outside q absent] at h
    have eq : seedOf step b = seed := by
      funext q
      unfold seedOf
      split
      next h => exact fit.2 q fun mem => ((scope.roles q).mp mem).2 h
      next h => exact (outside q h).symm
    refine ⟨⟨exactRoles, ?_, decl, req, (allocation_iff step pre scope.active exactRoles).mpr
      ⟨front, cert, eq.symm ▸ hs⟩⟩, ?_⟩
    · intro q e he
      by_cases h : q ∈ ordinary
      · obtain ⟨v, hv, eqv⟩ := fit.1 q h
        rw [Option.some.inj (he.symm.trans eqv)]
        exact bounded cert seed hs q h v hv
      · rw [fit.2 q h] at he
        by_cases hc : q ∈ created step
        · obtain ⟨v, hv, eqv⟩ := inside q hc
          rw [Option.some.inj (he.symm.trans eqv)]
          exact Finset.mem_Icc.mpr ⟨Nat.zero_le _, (Finset.mem_Ico.mp hv).2.le.trans cert.2⟩
        · simp [outside q hc] at he
    · unfold offered
      rw [eq]
      exact fit.1
  · rintro ⟨⟨exactRoles, _, decl, req, alloc⟩, domain⟩
    obtain ⟨front, cert, hs⟩ := (allocation_iff step pre scope.active exactRoles).mp alloc
    refine ⟨front, cert, seedOf step b, hs, ⟨domain, ?_⟩, decl, req⟩
    intro q h
    unfold seedOf
    split
    · rfl
    next hc =>
      have absent : q ∉ step.prediction.roles := fun active => h ((scope.roles q).mpr ⟨active, hc⟩)
      exact Option.not_isSome_iff_eq_none.mp fun yes => absent ((exactRoles q).mp yes)

theorem bindings_full (scope : BindingScope step ordinary) (start finish : Entity) (b : Binding P) :
    (finish, b) ∈ bindings step pre ordinary (fun _ _ _ => frontiers 0 maxIdentity) start ↔
      eligible step pre start finish b := by
  rw [bindings_exact step pre ordinary _ scope start finish b (by
    intro _ _ _ _ _ e he
    exact Finset.mem_Icc.mpr (mem_frontiers.mp he))]
  refine and_iff_left_of_imp fun h q hq => ?_
  obtain ⟨e, he, _⟩ := Part.bound h.1 ((scope.roles q).mp hq).1
  exact ⟨e, mem_frontiers.mpr (Finset.mem_Icc.mp (h.2.1 q e he)), he⟩

end Planning.Transition

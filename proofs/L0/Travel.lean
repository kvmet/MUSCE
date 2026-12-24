import L0.Plan

/-! Travel counts levels. Execution counts the individual labels, including
each movement, so result references use the expanded bound. -/
namespace L0

theorem expanded_length {α : Type} {levels : List (List α)} {H rooms : Nat}
    (h : levels.length ≤ H) (hs : ∀ l ∈ levels, l.length ≤ rooms + 1) :
    levels.flatten.length ≤ H * (rooms + 1) := by
  refine le_trans ?_ (Nat.mul_le_mul_right (rooms + 1) h)
  clear h
  induction levels with
  | nil => simp
  | cons l ls ih =>
    have hl := hs l (by simp)
    have ht := ih (fun x hx => hs x (List.mem_cons_of_mem l hx))
    rw [List.flatten_cons, List.length_append, List.length_cons, Nat.succ_mul]
    omega

section
variable {R C Prm L A Au : Type}

/-- Use the first dispatch read as the root. Perception at the terminal
read selects goal witnesses. Every guard reads the full live domain. -/
def PlanQuery.travelExecution (Q : PlanQuery R C Prm L A Au) (rooms : Nat)
    (perceived : Finset Entity) (O : Observation R C) (F : Entity) :
    PlanQuery R C Prm L A Au :=
  { Q with
    init := O
    initF := F
    H := Q.H * (rooms + 1)
    goalMask := some perceived
    schemas := fun a => { Q.schemas a with
      guardMasks := (Q.schemas a).guardMasks.map fun _ => none } }

theorem PlanQuery.travelExecution_guard_domain (Q : PlanQuery R C Prm L A Au)
    (rooms : Nat) (perceived : Finset Entity) (O : Observation R C) (F : Entity)
    (a : A) (read : Observation R C) :
    ∀ m ∈ ((Q.travelExecution rooms perceived O F).schemas a).guardMasks,
      maskDom read m = read.live := by
  intro m hm
  obtain ⟨_, _, rfl⟩ := List.mem_map.mp hm
  rfl

variable [Fintype R] [Fintype Prm] [Fintype A]
  [DecidableEq R] [DecidableEq C] [DecidableEq Prm] [DecidableEq L]
  {Q : PlanQuery R C Prm L A Au}

theorem PlanQuery.Admitted.travelExecution (h : Q.Admitted) (rooms : Nat)
    (perceived : Finset Entity) (O : Observation R C) (F : Entity) :
    (Q.travelExecution rooms perceived O F).Admitted := by
  simp only [PlanQuery.Admitted, PlanQuery.admitConds, PlanQuery.travelExecution,
    Query.validConds, Schema.admitConds, List.length_map] at h ⊢
  exact h

variable [Fintype C] [DecidableEq A]

/-- T6.1 for an executed prefix of a travel plan. T4.9 supplies the level
bounds and scoped labels. The cost is for the prefix that actually ran. -/
theorem c1_travel (hA : Q.Admitted) {rooms : Nat}
    {levels : List (List (PlannedAction A Prm))} (h : levels.length ≤ Q.H)
    (hs : ∀ l ∈ levels, l.length ≤ rooms + 1)
    (hsc : ∀ a ∈ levels.flatten,
      ({ Q with H := Q.H * (rooms + 1) } : PlanQuery R C Prm L A Au).labelScope a)
    {c : Nat} (hcost : labelCost Q.weight [] levels.flatten = c)
    {w : World Au (PlanState R C Prm) (PlannedAction A Prm) (RawCommit R C) BlockReason
      PlanErr}
    (hw : ∀ j s, (w.read j s).2.2 = s.2.2)
    {t : PlanState R C Prm} {ys : List (PNode R C Prm A)}
    (perceived : Finset Entity) (O : Observation R C) (F : Entity) :
    let E := Q.travelExecution rooms perceived O F
    let as := levels.flatten
    execute E.validator w 0 (E.validator.st []) [] as = .observedSuccess t ys →
    formulaTrue Q.native.containment Q.native.marker t.1 Q.goalEnv Q.goal
      (t.1.live ∩ perceived) ∧
      (RRoute E.model (rebaseAt E.validator w) 0 [] (witnessTrace as ys) ∧
        (witnessTrace as ys).length ≤ Q.H * (rooms + 1) ∧
        E.model.goal (rendOf (rebaseAt E.validator w) 0 [] (witnessTrace as ys)) ∧
        (witnessTrace as ys).map Prod.fst = as ∧
        rcost E.model (rebaseAt E.validator w) 0 [] (witnessTrace as ys) = c) ∧
      Chain E.validator w 0 [] as ys := by
  intro E as hexec
  exact c1_route (hA.travelExecution rooms perceived O F) hw hsc
    (expanded_length h hs) hcost hexec

end
end L0

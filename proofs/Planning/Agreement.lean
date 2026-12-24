import Planning.Preservation
import Planning.Routes

/-! On embedded core queries the price depends only on the planned prefix and label. -/

namespace Planning.Core
open L0 Transition

variable {R C P L A Au : Type} [DecidableEq P] [DecidableEq R] [DecidableEq C]
    [DecidableEq A] [Fintype P] [Fintype A] [Fintype R] [Fintype C] [DecidableEq L]
    (Q : PlanQuery R C P L A Au)

noncomputable def projected : Guided.Model (Scene R C P A) (PlannedAction A P) where
  edge := edge Q
  goal s := truth Q.native.containment Q.native.marker s.node.core
    (readings (model Q.native) s.node) Q.goalEnv ⟨Q.goal.locals, Q.goal.atoms.map Test.core⟩
    (maskDom s.node.core Q.goalMask)
  weight s a _ := Q.weight (s.trace.map Prod.fst) a

theorem route_projected (s : Scene R C P A) (t : Trace (Scene R C P A) (PlannedAction A P)) :
    Guided.route (projected Q) s t ↔ route Q s t := by
  induction t generalizing s with
  | nil => rfl
  | cons e t ih => exact and_congr_right' (ih e.2)

def projectPath (p : Trace (PNode R C P A) (PlannedAction A P)) :=
  p.map fun e => (e.1, embed Q e.2)

theorem projection (x : PNode R C P A) (p : Trace (PNode R C P A) (PlannedAction A P)) :
    endOf (embed Q x) (projectPath Q p) = embed Q (endOf x p) ∧
    Guided.cost (projected Q) (embed Q x) (projectPath Q p) = cost Q.model x p := by
  induction p generalizing x with
  | nil => exact ⟨rfl, rfl⟩
  | cons e p ih =>
    refine ⟨(ih e.2).1, congrArg₂ Nat.add ?_ (ih e.2).2⟩
    simp [projected, embed, PlanQuery.model, labelsOf, Function.comp_def]

theorem price_iff (valid : Q.toQuery.Valid) (c : Nat) :
    (∃ t, Guided.success (projected Q) (embed Q []) Q.H (t, c)) ↔
      ∃ p, Succ Q.model Q.H [] p ∧ cost Q.model [] p = c := by
  have goal (x : PNode R C P A) : (projected Q).goal (embed Q x) ↔ Q.model.goal x :=
    core_truth _ _ _ _ _ _ _
  have facts (p : Trace (PNode R C P A) (PlannedAction A P)) :
      (projectPath Q p).length ≤ Q.H ∧
        (projected Q).goal (endOf (embed Q []) (projectPath Q p)) ∧
        Guided.cost (projected Q) (embed Q []) (projectPath Q p) = c ↔
      (p.length ≤ Q.H ∧ Q.model.goal (endOf [] p)) ∧ cost Q.model [] p = c := by
    rw [(projection Q [] p).1, (projection Q [] p).2, goal]
    simp [projectPath, and_assoc]
  constructor
  · rintro ⟨t, hr, rest⟩
    obtain ⟨p, path, rfl⟩ := (x1_t2_2 Q valid [] t).mp ((route_projected Q _ _).mp hr)
    exact ⟨p, (and_assoc.symm.mp ⟨path, (facts p).mp rest⟩)⟩
  · rintro ⟨p, ⟨hr, rest⟩, hc⟩
    exact ⟨projectPath Q p, (route_projected Q _ _).mpr
      ((x1_t2_2 Q valid [] _).mpr ⟨p, hr, rfl⟩), (facts p).mpr ⟨rest, hc⟩⟩

theorem existence_iff (valid : Q.toQuery.Valid) :
    (∃ w, Guided.success (projected Q) (embed Q []) Q.H w) ↔
      ∃ p, Succ Q.model Q.H [] p := by
  constructor
  · rintro ⟨⟨t, c⟩, hw⟩
    obtain ⟨p, hp, _⟩ := (price_iff Q valid c).mp ⟨t, hw⟩
    exact ⟨p, hp⟩
  · rintro ⟨p, hp⟩
    obtain ⟨t, ht⟩ := (price_iff Q valid _).mpr ⟨p, hp, rfl⟩
    exact ⟨_, ht⟩

theorem minimum_iff (valid : Q.toQuery.Valid) (c : Nat) :
    Guided.minimum (projected Q) (embed Q []) Q.H c ↔
      (∃ p, Succ Q.model Q.H [] p ∧ cost Q.model [] p = c) ∧
      ∀ p, Succ Q.model Q.H [] p → c ≤ cost Q.model [] p := by
  simp only [Guided.minimum, price_iff Q valid]
  exact and_congr_right' ⟨fun h p hp => h _ ⟨p, hp, rfl⟩, by
    rintro h _ ⟨p, hp, rfl⟩
    exact h p hp⟩

end Planning.Core

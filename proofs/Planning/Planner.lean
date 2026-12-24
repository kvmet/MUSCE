import Planning.Work
import Planning.Guarantees

/-! X1-T2.3 for the exact X1 enumeration, at the query's fixed snapshot. -/

namespace Planning.Search

variable {G R C A P L : Type} {V F : C → Type} {S : G → Scale}
    [DecidableEq C] [DecidableEq P] [DecidableEq L] [DecidableEq A] [DecidableEq R]
    [Fintype P] [Fintype C] [Fintype R] [LinearOrder G] (q : Query A P L R V F S)
    (reg : Registered q) (price : Price R A P F S)
    (estimate : Guided.Entry (Point q) (Label A P) → Nat)

noncomputable def search (reg : Registered q) (ok : validate q) (price : Price R A P F S)
    (estimate : Guided.Entry (Point q) (Label A P) → Nat) :
    Guided.Search (Point q) (Label A P) where
  model := model q price
  root := point q q.root reg.root false
  horizon := q.horizon
  children := edges q reg ok
  goal p := reached q (Point.scene q p) p.incoming
  estimate := estimate
  validationWork := validationWork q
  goalWork p := goalWork q (Point.scene q p)
  expansionWork p := expansionWork q (Point.scene q p)

def config (improve : Nat) : Guided.Config := ⟨q.cap, improve, q.defaultCost⟩

variable (improve : Nat) (lim : Guided.Limits)

inductive Diagnostic where
  | invalid
  | failure (reason : String)

variable (fault : Guided.Fault Diagnostic)

noncomputable def plan (reg : Registered q) (price : Price R A P F S)
    (estimate : Guided.Entry (Point q) (Label A P) → Nat)
    (improve : Nat) (lim : Guided.Limits) (fault : Guided.Fault Diagnostic) :
    Guided.Report (Point q) (Label A P) Diagnostic :=
  let cfg := config q improve
  if ok : validate q then
    Guided.run cfg lim fault {} (Guided.program cfg (search q reg ok price estimate))
  else
    let check := Guided.charge .validate (validationWork q) (.stop .empty)
    let r := Guided.run cfg lim fault {} check
    match r.2 with
    | .ok .empty => (r.1, .error .invalid)
    | _ => r

theorem invalid (bad : validate q = false) :
    let out := Guided.answer (plan q reg price estimate improve lim fault)
    out = .exhausted .engine ∨ out = .exhausted .search ∨ ∃ e, out = .error e := by
  have checks := Guided.validate_only (N := Point q) (L := Label A P)
    (config q improve) lim fault {} (validationWork q) rfl
  simp only [plan, bad, Bool.false_eq_true, dite_false]
  obtain ⟨empty, h | h | h | ⟨e, h⟩⟩ := checks <;> simp [h, Guided.answer, empty]

theorem invalid_detected (bad : validate q = false)
    (engine : validationWork q ≤ lim.engine) (budget : validationWork q ≤ lim.search)
    (clean : ∀ i < validationWork q, fault i .validate = none) :
    Guided.answer (plan q reg price estimate improve lim fault) = .error .invalid := by
  have paid := Guided.validation_paid (N := Point q) (L := Label A P)
    (config q improve) lim fault {} (validationWork q) rfl
    (by simpa [Guided.used] using engine) (by simpa using budget)
    (by simpa [Guided.used] using clean)
  simp [plan, bad, paid, Guided.answer]

theorem x1_t2_3 (ok : validate q) :
    let cfg := config q improve
    let s := search q reg ok price estimate
    Guided.correct cfg s lim (plan q reg price estimate improve lim fault) ∧
      (Guided.Enough cfg lim {} (Guided.program cfg s) →
        Guided.Complete cfg s (plan q reg price estimate improve lim Guided.reliable)) := by
  have hs : Guided.Exact (search q reg ok price estimate) := ⟨edges_exact q reg ok, fun p =>
    reached_iff q (Point.scene q p) ok p.incoming⟩
  simpa only [plan, ok, dite_true] using Guided.guarantees (config q improve) lim hs fault

end Planning.Search

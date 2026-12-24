import Planning.Work
import Planning.Guarantees

/-! X1-T2.3 for the exact X1 enumeration, at the query's fixed snapshot. -/

namespace Planning.Search

variable {G R C A P L : Type} {V F : C → Type} {S : G → Scale}
    [DecidableEq C] [DecidableEq P] [DecidableEq L] [DecidableEq A] [DecidableEq R]
    [Fintype P] [Fintype C] [Fintype R] [LinearOrder G] (q : Query A P L R V F S)
    (reg : Registered q) (price : Price R A P F S)
    (estimate : Guided.Entry (Point q) (Label A P) → Nat)

noncomputable def search (reg : Registered q) (price : Price R A P F S)
    (estimate : Guided.Entry (Point q) (Label A P) → Nat) :
    Guided.Search (Point q) (Label A P) where
  model := model q price
  root := point q q.root reg.root false
  horizon := q.horizon
  children := edges q reg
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
  if validate q then
    Guided.run cfg lim fault {} (Guided.program cfg (search q reg price estimate))
  else
    let check := Guided.charge .validate (validationWork q + 1) (.stop .empty)
    let r := Guided.run cfg lim fault {} check
    match r.2 with
    | .ok .empty => (r.1, .error .invalid)
    | _ => r

theorem invalid (bad : validate q = false) :
    let out := Guided.answer (plan q reg price estimate improve lim fault)
    out = .exhausted .engine ∨ out = .exhausted .search ∨ ∃ e, out = .error e := by
  have checks := Guided.validate_only (N := Point q) (L := Label A P)
    (config q improve) lim fault {} (validationWork q + 1) rfl
  simp only [plan, bad, Bool.false_eq_true, ite_false]
  obtain ⟨empty, h | h | h | ⟨e, h⟩⟩ := checks <;> simp [h, Guided.answer, empty]

theorem x1_t2_3 (valid : validate q) :
    let cfg := config q improve
    let s := search q reg price estimate
    Guided.correct cfg s lim (plan q reg price estimate improve lim fault) ∧
      (Guided.Enough cfg lim {} (Guided.program cfg s) →
        Guided.Complete cfg s (plan q reg price estimate improve lim Guided.reliable)) := by
  have hs : Guided.Exact (search q reg price estimate) := ⟨edges_exact q reg valid, fun p =>
    reached_iff q (Point.scene q p) valid p.incoming⟩
  simpa only [plan, valid, ite_true] using Guided.guarantees (config q improve) lim hs fault

end Planning.Search

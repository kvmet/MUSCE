import Planning.Planner
import Planning.Canonical

/-! X1-T2.5. The same restricted query supplies the search and both allocation models. -/

namespace Planning.Search

variable {G R C A P L : Type} {V F : C → Type} {S : G → Scale}
    [DecidableEq C] [DecidableEq P] [DecidableEq L] [DecidableEq A] [DecidableEq R]
    [Fintype P] [Fintype C] [Fintype R] [LinearOrder G]

theorem x1_t2_5 (q : Query A P L R V F S) (reg : Registered q) (price : Price R A P F S)
    (estimate : Guided.Entry (Point q) (Label A P) → Nat)
    (improve : Nat) (lim : Guided.Limits) (fault : Guided.Fault Diagnostic) (ok : validate q) :
    let cfg := config q improve
    let s := search q reg ok price estimate
    Guided.correct cfg s lim (plan q reg price estimate improve lim fault) ∧
    (Guided.Enough cfg lim {} (Guided.program cfg s) →
      Guided.Complete cfg s (plan q reg price estimate improve lim Guided.reliable)) ∧
    (Transport.Invariant q price → ∀ labels cost,
      let root := point q q.root reg.root false
      (∃ xs, Guided.success (model q price) root q.horizon (xs,cost) ∧ xs.map Prod.fst = labels) ↔
      (∃ xs, Guided.success (Transport.compactModel q price) root q.horizon (xs,cost) ∧
        xs.map Prod.fst = labels)) := by
  obtain ⟨correct, complete⟩ := x1_t2_3 q reg price estimate improve lim fault ok
  exact ⟨correct, complete, fun inv => Transport.x1_t2_4 reg inv⟩

end Planning.Search

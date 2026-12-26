import Planning.GuardBinding

/-! X1 E2. Test each structural condition at the first proper prefix that
resolves its terms. Complete tuples still go through admission. -/

namespace Planning.Search.Prefix
open L0 GuardBinding

variable {G R C A P L : Type} {V F : C → Type} {S : G → Scale}
  [DecidableEq P]

def ready (inputs : List P) (k : Nat) : Term P L → Bool
  | .actor | .constant _ => true
  | .input i => decide (inputs.idxOf i < k)
  | .local _ | .result _ => false

def due (inputs : List P) (k : Nat) (a : Atom P L R C) : Bool :=
  a.terms.all (ready inputs k) && (k == 0 || !a.terms.all (ready inputs (k - 1)))

def passes (cont : R) (mark : C) (o : Observation R C) (inputs : List P) (k : Nat)
    (η : Env P) : Test S P L R C → Bool
  | .core a => !due inputs k a || decide (atomTrue cont mark o η (fun _ => η.actor) a)
  | _ => true

noncomputable section

variable (q : Query A P L R V F S) (s : Scene R A P F S)

def allows (a : A) (pre : List (PlanArgument P)) : Bool :=
  let η := env q a (pre.map (value s))
  ((q.schemas a).guards.takeWhile gaugeFree).all fun c =>
    c.formula.atoms.all (passes q.model.native.containment q.model.native.marker
      s.node.core (q.schemas a).inputs pre.length η)

theorem resolve_ready (a : A) (pre rest : List (PlanArgument P)) (ρ : L → Entity)
    (t : Term P L) (h : ready (q.schemas a).inputs pre.length t) :
    resolve t (env q a (pre.map (value s))) (fun _ => q.actor) =
      resolve t (env q a ((pre ++ rest).map (value s))) ρ := by
  cases t with
  | input i =>
    have lt : (q.schemas a).inputs.idxOf i < pre.length := of_decide_eq_true h
    simp only [resolve, env, List.getD_eq_getElem?_getD, List.getElem?_map,
      List.getElem?_append_left lt]
  | _ => first | rfl | contradiction

variable [DecidableEq L] [DecidableEq A] [DecidableEq R] [DecidableEq C] [Fintype P]

theorem necessary (ok : validate q) (a : A) (vs : List Payload)
    (pre rest : List (PlanArgument P)) (y : Label A P × Action A)
    (h : emit q s a vs (pre ++ rest) = some y) : allows q s a pre := by
  obtain ⟨ys, res, hit⟩ := Option.bind_eq_some_iff.mp h
  dsimp only at hit
  split at hit
  next accepted =>
    rw [values_eq s a vs _ _ res] at accepted
    simp only [accepts, Bool.and_eq_true, List.all_eq_true] at accepted
    apply List.all_eq_true.mpr
    intro c hc
    have mem := (List.takeWhile_sublist gaugeFree).subset hc
    have valid := ((validated q ok).2.2 a).1 c mem
    obtain ⟨ρ, _, sat⟩ := (test_iff q s valid).mp (accepted.1.1.2 c mem)
    apply List.all_eq_true.mpr
    intro atom ha
    cases atom with
    | core b =>
      simp only [passes, Bool.or_eq_true, Bool.not_eq_true', decide_eq_true_eq]
      by_cases d : due (q.schemas a).inputs pre.length b
      · right
        have all := List.all_eq_true.mp (Bool.and_eq_true_iff.mp d).1
        exact (atomTrue_congr (a := b) (fun t ht =>
          resolve_ready q s a pre rest ρ t (all t ht))).mpr (sat _ ha)
      · exact .inl (by simpa using d)
    | _ => rfl
  next => contradiction

theorem e2 (ok : validate q) (a : A) (vs : List Payload) (pre rest : List (PlanArgument P))
    (cut : allows q s a pre = false) : emit q s a vs (pre ++ rest) = none := by
  cases h : emit q s a vs (pre ++ rest) with
  | none => rfl
  | some y => exact absurd (necessary q s ok a vs pre rest y h) (by simp [cut])

def applicableWithCuts :=
  q.order.flatMap fun a => (payloads q a).flatMap fun vs =>
    (enumerate (fun pre x => allows q s a pre && keep q s a pre x) []
      (choices q s a)).filterMap (emit q s a vs)

theorem applicable_eq (ok : validate q) : applicableWithCuts q s = applicable q s := by
  unfold applicableWithCuts applicable candidates
  simp only [List.filterMap_flatMap, List.filterMap_map]
  apply List.flatMap_congr
  intro a _
  apply List.flatMap_congr
  intro vs _
  rw [ordered]
  · rfl
  · intro pre x tail y h
    exact Bool.and_eq_true_iff.mpr ⟨necessary q s ok a vs pre (x :: tail) y h,
      survives q s ok a vs pre x tail y h⟩

end
end Planning.Search.Prefix

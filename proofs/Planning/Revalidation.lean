import Planning.FixedLabel

/-! X1-D2.9. The committed trace and the current observation need no predicted path between them. -/

noncomputable section
namespace Planning.Search.Revalidation
open L0 Transition Replay Transport
open scoped Classical
set_option linter.unusedSectionVars false

variable {G R C A P L N : Type} {V F : C → Type} {S : G → Scale}
  [DecidableEq C] [DecidableEq P] [DecidableEq R] [DecidableEq A] [DecidableEq L]
  [Fintype R] [Fintype C] [Fintype P] [LinearOrder G] (q : Query A P L R V F S)

def scopedArg (prior : List A) (a : A) (arg : PlanArgument P) (slot : P) : Prop :=
  match arg with
  | .known e => e ∈ q.known a slot
  | .resultRef i p => ∃ producer, prior[i]? = some producer ∧
      p ∈ (q.schemas producer).prediction.roles

def labels : List A → List (Label A P) → Prop
  | _, [] => True
  | prior, l :: ls =>
    let a := l.affordance.1
    l.affordance.2 ∈ payloads q a ∧ (l.affordance.2 ≠ [] → ls = []) ∧
    List.Forall₂ (scopedArg q prior a) l.inputs (q.schemas a).inputs ∧
    labels (prior ++ [a]) ls

variable [DecidableEq N] (decl : A → Declaration P (Clause S P L R C) N)

def actual (frontier : Entity) (entry : Label A P × Results.Binding P)
    (info : Option N × Entity) : Prop :=
  let d := decl entry.1.affordance.1
  d.prediction = (q.schemas entry.1.affordance.1).prediction ∧
    (∃ part, d.resolution info.1 = some part ∧ part.exact entry.2) ∧
    (1 ≤ info.2 ∧ info.2 ≤ frontier) ∧ ∀ p e, entry.2 p = some e → e < info.2

theorem effect_mismatch {E : Type} (shared : List E) (x y : E) (xs ys : List E) (h : x ≠ y) :
    pairs Eq (fun _ _ => 0) (shared ++ x :: xs) (shared ++ y :: ys) =
      (shared.length + 1, false) := by
  unfold pairs
  induction shared with
  | nil => simp [pairChecks, allC, h]
  | cons a shared ih => simp [pairChecks, allC, ih, Nat.add_comm]

def actualChecks (frontier : Entity) (entry : Label A P × Results.Binding P)
    (info : Option N × Entity) :=
  let d := decl entry.1.affordance.1
  let expected := (q.schemas entry.1.affordance.1).prediction
  allC [(Fintype.card P, decide (d.prediction.roles = expected.roles)),
    pairs Eq (fun _ _ => 0) d.prediction.effects expected.effects,
    (1 + d.outcomes.length + Fintype.card P,
      decide (∃ part, d.resolution info.1 = some part ∧ part.exact entry.2)),
    (1, decide (1 ≤ info.2 ∧ info.2 ≤ frontier)),
    (Fintype.card P, decide (∀ p e, entry.2 p = some e → e < info.2))]

theorem actualChecks_iff (frontier : Entity) (entry : Label A P × Results.Binding P)
    (info : Option N × Entity) :
    (actualChecks q decl frontier entry info).2 ↔ actual q decl frontier entry info := by
  have same {E : Type} (x y : Part P E) :
      x = y ↔ x.roles = y.roles ∧ x.effects = y.effects := by
    cases x
    cases y
    simp
  simp only [actualChecks, actual, allC_snd, List.all_cons, List.all_nil, Bool.and_eq_true,
    and_true, decide_eq_true_eq, pairs_iff, List.forall₂_eq_eq_eq, same, and_assoc]

theorem absent {f entry info} (h : actual q decl f entry info) {part}
    (row : (decl entry.1.affordance.1).resolution info.1 = some part) (p : P) :
    entry.2 p = none ↔ p ∉ part.roles := by
  obtain ⟨_, ⟨part', selected, bound⟩, _⟩ := h
  rw [row, Option.some.injEq] at selected
  subst part'
  rw [← bound p]
  cases entry.2 p <;> simp

variable (root : Point q) (info : List (Option N × Entity)) (ls : List (Label A P))

structure Valid : Prop where
  query : validate q
  floor : q.root.frontier ≤ front q root
  horizon : (scene q root).trace.length + ls.length ≤ q.horizon
  scopes : labels q [] (((scene q root).trace.map Prod.fst) ++ ls)
  ordered : info.Pairwise (fun a b => a.2 ≤ b.2)
  outcomes : List.Forall₂ (actual q decl (front q root)) (scene q root).trace info

theorem below (valid : Valid q decl root info ls) :
    ∀ entry ∈ (scene q root).trace, ∀ p e, entry.2 p = some e → e < front q root := by
  have h := valid.outcomes
  generalize (scene q root).trace = xs at h ⊢
  clear valid
  induction h with
  | nil => simp
  | cons ha _ ih =>
    intro entry mem p e eq
    rcases List.mem_cons.mp mem with rfl | tail
    · exact (ha.2.2.2 p e eq).trans_le ha.2.2.1.2
    · exact ih entry tail p e eq

def labelChecks : List A → List (Label A P) → Nat × Bool
  | _, [] => (0, true)
  | prior, l :: rest =>
    let a := l.affordance.1
    allC [(1 + l.affordance.2.length, decide (l.affordance.2 ∈ payloads q a)),
      (1, decide (l.affordance.2 ≠ [] → rest = [])),
      pairs (scopedArg q prior a) (argWork q a) l.inputs (q.schemas a).inputs,
      labelChecks (prior ++ [a]) rest]

theorem labelChecks_iff (prior : List A) :
    (labelChecks q prior ls).2 ↔ labels q prior ls := by
  induction ls generalizing prior <;>
    simp only [labelChecks, labels, allC_snd, List.all_cons, List.all_nil, Bool.and_eq_true,
      and_true, decide_eq_true_eq, pairs_iff, *, iff_self]

def orderedChecks : List (Option N × Entity) → Nat × Bool
  | [] => (0, true)
  | x :: xs => allC [checks xs (fun y => (1, decide (x.2 ≤ y.2))), orderedChecks xs]

theorem orderedChecks_iff :
    (orderedChecks info).2 ↔ info.Pairwise (fun a b => a.2 ≤ b.2) := by
  induction info <;> simp [orderedChecks, allC_snd, checks_pass, *]

def validationChecks :=
  let trace := (scene q root).trace
  allC [(1, true), validation q, (1, decide (q.root.frontier ≤ front q root)),
    (1, decide (trace.length + ls.length ≤ q.horizon)),
    labelChecks q [] (trace.map Prod.fst ++ ls), orderedChecks info,
    pairChecks (actualChecks q decl (front q root)) trace info]

theorem validation_iff :
    (validationChecks q decl root info ls).2 ↔ Valid q decl root info ls := by
  simp only [validationChecks, allC_snd, List.all_cons, List.all_nil, Bool.and_eq_true,
    true_and, and_true, decide_eq_true_eq, labelChecks_iff, orderedChecks_iff,
    pairChecks_iff _ _ (actualChecks_iff q decl (front q root))]
  exact ⟨fun h => ⟨h.1, h.2.1, h.2.2.1, h.2.2.2.1, h.2.2.2.2.1, h.2.2.2.2.2⟩,
    fun h => ⟨h.query, h.floor, h.horizon, h.scopes, h.ordered, h.outcomes⟩⟩

def validationCost := (validationChecks q decl root info ls).1

def check (reg : Registered q) (root : Point q) (info : List (Option N × Entity))
    (ls : List (Label A P)) (engine allowance : Nat) (fault : Option Nat)
    (trial : validate q → Trial (Trace (Point q) (Label A P)) :=
      fun ok => visit (traversal q reg ok) ls root) :
    Answer (Trace (Point q) (Label A P)) :=
  let cost := validationCost q decl root info ls
  if valid : Valid q decl root info ls then
    let out := trial valid.query
    run engine allowance fault ⟨cost + out.work, out.result⟩
  else
    match run engine allowance fault (⟨cost, none⟩ : Trial Unit) with
    | .engine => .engine
    | .allowance => .allowance
    | _ => .error

theorem invalid (reg : Registered q) (bad : ¬ Valid q decl root info ls)
    (engine allowance : Nat) (fault : Option Nat)
    (trial : validate q → Trial (Trace (Point q) (Label A P)) :=
      fun ok => visit (traversal q reg ok) ls root) :
    let out := check q decl reg root info ls engine allowance fault trial
    out = .engine ∨ out = .allowance ∨ out = .error := by
  simp only [check, dite_eq_right bad]
  split <;> simp

theorem paid_invalid (reg : Registered q) (bad : ¬ Valid q decl root info ls)
    (engine allowance : Nat) (paid : validationCost q decl root info ls ≤ min engine allowance) :
    check q decl reg root info ls engine allowance none = .error := by
  simp [check, bad, Replay.run, Nat.not_lt.mpr paid]

theorem query_error (reg : Registered q) (bad : ¬ validate q)
    (engine allowance : Nat) (paid : 1 + validationWork q ≤ min engine allowance) :
    check q decl reg root info ls engine allowance none = .error := by
  apply paid_invalid q decl root info ls reg (fun h => bad h.query)
  have fail : (validation q).2 = false := Bool.eq_false_iff.mpr bad
  simpa [validationCost, validationChecks, allC, fail, validationWork] using paid

theorem x1_t2_6 (reg : Registered q) (valid : Valid q decl root info ls)
    (engine allowance : Nat) (fault : Option Nat) :
    correct (model q free) root ls (check q decl reg root info ls engine allowance fault) := by
  simp only [check, dite_eq_left valid]
  exact Replay.checked _ _ (exactTraversal q reg valid.query) root ls
    (validationCost q decl root info ls) engine allowance fault

theorem complete (reg : Registered q) (valid : Valid q decl root info ls)
    (engine allowance : Nat)
    (paid : validationCost q decl root info ls + (visit (traversal q reg valid.query) ls root).work ≤
      min engine allowance) :
    let out := check q decl reg root info ls engine allowance none
    (∃ xs, out = .witness xs ∧ supports (model q free) root ls xs ∧ earliest (model q free) xs) ∨
      (out = .unsupported ∧ ∀ xs, ¬ supports (model q free) root ls xs) := by
  let t := traversal q reg valid.query
  have exactT := exactTraversal q reg valid.query
  have done := Replay.completes engine allowance
    ⟨validationCost q decl root info ls + (visit t ls root).work, (visit t ls root).result⟩ paid
  have eq : check q decl reg root info ls engine allowance none =
      (match (visit t ls root).result with
       | none => .unsupported | some xs => .witness xs) := by
    simp only [check, dite_eq_left valid]
    refine done.trans ?_
    cases (visit t ls root).result <;> simp
  dsimp only
  rw [eq]
  cases h : (visit t ls root).result with
  | none => exact .inr ⟨rfl, Replay.negative _ _ exactT ls root h⟩
  | some xs => exact .inl ⟨xs, rfl, Replay.sound _ _ exactT ls root xs h⟩

def invariant : Prop :=
  ∀ σ : Entity ≃ Entity, (∀ e, e < front q root ∨ maxIdentity ≤ e → σ e = e) →
    ∃ field, Laws q σ field ∧ Renaming q σ field (scene q root).node (scene q root).node

theorem canonical_iff (reg : Registered q) (valid : Valid q decl root info ls)
    (inv : invariant q root) :
    (∃ xs, supports (model q free) root ls xs) ↔
    (∃ xs, supports (compactModel q free) root ls xs) := by
  constructor
  · rintro ⟨xs, ne, ⟨rest, key⟩, path, hit⟩
    obtain ⟨ids, unique, span, move⟩ := collect reg root xs (price := free) path hit
    have cap : front q root + ids.length ≤ maxIdentity := by
      apply Nat.add_le_of_le_sub' root.represented.choose_spec.1.frontier.2.1
      rw [← List.toFinset_card_of_nodup unique, ← Nat.card_Ico]
      exact Finset.card_le_card fun i hi => Finset.mem_Ico.mpr (span i (List.mem_toFinset.mp hi))
    obtain ⟨σ, order, outside⟩ := exists_equiv_map_eq ids (List.range' (front q root) ids.length)
      unique List.nodup_range' (by simp)
    have fixed : ∀ e, e < front q root ∨ maxIdentity ≤ e → σ e = e := by
      intro e he
      apply outside
      · intro mem
        exact he.elim (span e mem).1.not_gt (span e mem).2.not_ge
      · intro mem
        obtain ⟨lo, hi⟩ := List.mem_range'_1.mp mem
        exact he.elim lo.not_gt (hi.trans_le cap).not_ge
    obtain ⟨field, laws, node⟩ := inv σ fixed
    have related : Related q σ field root root := by
      refine ⟨node, ?_, rfl, le_rfl, valid.floor⟩
      unfold history
      symm
      refine Eq.trans ?_ (List.map_id _)
      apply List.map_congr_left
      intro entry mem
      apply Prod.ext
      · rfl
      funext p
      change (entry.2 p).map σ = entry.2 p
      cases eq : entry.2 p with
      | none => rfl
      | some e => exact congrArg some (fixed e (.inl (below q decl root info ls valid entry mem p e eq)))
    have stable : Stable q free σ field := fun _ _ _ _ _ _ _ _ _ => rfl
    obtain ⟨ys, route, same, goal, _⟩ := move σ field laws stable root related order
    refine ⟨ys, ?_, ⟨rest, by rw [same, key]⟩, route, goal⟩
    intro nil
    simp [nil, ne] at same
  · rintro ⟨xs, ne, key, path, hit⟩
    exact ⟨xs, ne, key, (exact_route (price := free) root xs path).1, hit⟩

end Planning.Search.Revalidation

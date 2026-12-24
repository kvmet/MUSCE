import Planning.Query

/-! State goals read the current node. Perform and guards share the resolved predecessor. -/

namespace Planning.Search
open L0 Transition

variable {G R C A P L : Type} {V F : C → Type} {S : G → Scale}
    [DecidableEq C] [DecidableEq P] [DecidableEq L] [DecidableEq A] [DecidableEq R]
    [Fintype P] (q : Query A P L R V F S) (s : Scene R A P F S)

def satisfies (η : Env P) (c : Condition S P L R C) :=
  truth q.model.native.containment q.model.native.marker s.node.core
    (readings q.model s.node) η c.formula (maskDom s.node.core c.mask)

def achieved (hit : Bool) : Prop :=
  match q.goal with
  | .state bindings _ c => satisfies q s ⟨q.actor, bindings, fun _ => q.actor⟩ c
  | .perform .. => hit

def requested (x : Action A) : Prop :=
  match q.goal with
  | .state .. => False
  | .perform a fixed payload c =>
    let η := env q x.schema x.values
    a = x.schema ∧ payload = x.payload ∧ (∀ pe ∈ fixed, η.inputVal pe.1 = pe.2) ∧
      satisfies q s η c

def eligible (a : A) (arg : PlanArgument P) (slot : P) : Prop :=
  match arg with
  | .known e => e ∈ q.known a slot
  | .resultRef i p => i < s.trace.length ∧ (Core.store s.trace i p).isSome

omit [DecidableEq P] [DecidableEq L] [DecidableEq A] [DecidableEq R] [DecidableEq C] in
theorem choices_iff (a : A) (args : List (PlanArgument P)) :
    List.Forall₂ (· ∈ ·) args (choices q s a) ↔
      List.Forall₂ (eligible q s a) args (q.schemas a).inputs := by
  rw [choices, List.forall₂_map_right_iff]
  have arg (v : PlanArgument P) (p : P) :
      v ∈ (q.known a p).map PlanArgument.known ++ references s ↔ eligible q s a v p := by
    cases v with
    | known e =>
      have no : PlanArgument.known e ∉ references s := by
        simp [references, List.mem_filterMap, ite_eq_iff]
      simp [eligible, no]
    | resultRef i k => simp [eligible, reference_iff]
  simp only [arg]

def allowed (l : Label A P) (x : Action A) : Prop :=
  let α := q.schemas x.schema
  l.affordance.2 ∈ payloads q l.affordance.1 ∧
    List.Forall₂ (eligible q s l.affordance.1) l.inputs (q.schemas l.affordance.1).inputs ∧
    resolveAction l (Core.store s.trace) = some x.values ∧
    x.schema = l.affordance.1 ∧ x.payload = l.affordance.2 ∧
    α.mode ≠ .opaque ∧ α.mode ∈ q.policy ∧ q.actor ∈ s.node.core.live ∧
    (∀ e ∈ x.values, e ∈ s.node.core.live) ∧ q.gate q.actor x ∧ x ∉ q.excluded ∧
    (∀ c ∈ α.guards, satisfies q s (env q x.schema x.values) c) ∧
    (α.payload = [] ∨ requested q s x)

omit [DecidableEq A] in
theorem reached_iff (ok : validate q) (hit : Bool) :
    reached q s hit ↔ achieved q s hit := by
  simp only [validate, Bool.and_eq_true] at ok
  have goal := ok.1.1.2
  cases hg : q.goal <;> simp only [validGoal, hg, reached, achieved] at goal ⊢
  · exact test_iff q s goal

theorem request_iff (ok : validate q) (x : Action A) :
    matchesRequest q s x ↔ requested q s x := by
  simp only [validate, Bool.and_eq_true] at ok
  have goal := ok.1.1.2
  cases hg : q.goal with
  | state => simp [hg, matchesRequest, requested]
  | perform a fixed payload c =>
    simp only [validGoal, hg, Bool.and_eq_true] at goal
    simp only [matchesRequest, requested, hg, Bool.and_eq_true, decide_eq_true_iff,
      List.all_eq_true, test_iff q s goal.2, satisfies, and_assoc]

theorem allowed_iff (ok : validate q) (l : Label A P) (x : Action A) :
    (l, x) ∈ applicable q s ↔ allowed q s l x := by
  have checks := ok
  simp only [validate, Bool.and_eq_true, List.all_eq_true] at checks
  have guard := (checks.1.2 x.schema (q.covers _)).2
  have same : (q.schemas x.schema).guards.all (test q s (env q x.schema x.values)) ↔
      ∀ c ∈ (q.schemas x.schema).guards, satisfies q s (env q x.schema x.values) c := by
    rw [List.all_eq_true]
    exact forall_congr' fun c => forall_congr' fun hc => test_iff q s (guard c hc)
  obtain ⟨⟨a, vs⟩, args⟩ := l
  rw [applicable_iff, candidate_iff, choices_iff]
  simp only [allowed, accepts, Bool.and_eq_true, Bool.or_eq_true, List.isEmpty_iff,
    decide_eq_true_eq, same, request_iff q s ok, and_assoc]
  simp

omit [DecidableEq P] [DecidableEq L] [DecidableEq R] [DecidableEq C] in
theorem resolves (l : Label A P) (h : l ∈ candidates q s) :
    ∃ vs, resolveAction l (Core.store s.trace) = some vs := by
  obtain ⟨⟨a, values⟩, args⟩ := l
  have slots := ((candidate_iff q s a values args).mp h).2
  rw [choices, List.forall₂_map_right_iff] at slots
  clear h
  generalize (q.schemas a).inputs = inputs at slots
  induction slots with
  | nil => exact ⟨[], rfl⟩
  | @cons arg p args ps mem _ ih =>
    obtain ⟨vs, hv⟩ := ih
    have found : ∃ e, resolveArg (Core.store s.trace) arg = .value e := by
      cases arg with
      | known v => exact ⟨v, rfl⟩
      | resultRef i k =>
        have ref := (reference_iff s i k).mp ((List.mem_append.mp mem).resolve_left (by simp))
        obtain ⟨e, he⟩ := Option.isSome_iff_exists.mp ref.2
        exact ⟨e, by simp [resolveArg, he]⟩
    obtain ⟨e, he⟩ := found
    unfold resolveAction at hv ⊢
    exact ⟨e :: vs, by simp only [List.foldr_cons, he, hv]⟩

end Planning.Search

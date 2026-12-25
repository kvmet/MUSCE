import Planning.Replay
import Planning.Canonical
import Planning.Work

/-! X1-D2.9. Fixed labels admit a direct check without the candidate product. -/

noncomputable section
namespace Planning.Search.Revalidation
open L0 Transition Replay Transport
open scoped Classical
set_option linter.unusedSectionVars false

variable {G R C A P L N : Type} {V F : C → Type} {S : G → Scale}
  [DecidableEq C] [DecidableEq P] [DecidableEq R] [DecidableEq A] [DecidableEq L]
  [Fintype R] [Fintype C] [Fintype P] [LinearOrder G] (q : Query A P L R V F S)

def free : Price R A P F S := fun _ _ _ _ _ => 0

def action (p : Point q) (l : Label A P) : Action A :=
  ⟨l.affordance.1, (resolveAction l (Core.store (scene q p).trace)).getD [], l.affordance.2⟩

def pairChecks {α β : Type} (test : α → β → Nat × Bool) :
    List α → List β → Nat × Bool
  | [], [] => (1, true)
  | x :: xs, y :: ys => allC [(1, true), test x y, pairChecks test xs ys]
  | _, _ => (1, false)

theorem pairChecks_iff {α β : Type} (test : α → β → Nat × Bool) (r : α → β → Prop)
    (spec : ∀ x y, (test x y).2 ↔ r x y) (xs : List α) (ys : List β) :
    (pairChecks test xs ys).2 ↔ List.Forall₂ r xs ys := by
  induction xs generalizing ys with
  | nil => cases ys <;> simp [pairChecks]
  | cons x xs ih => cases ys <;> simp [pairChecks, allC_snd, spec, ih]

def pairs {α β : Type} (r : α → β → Prop) (price : α → β → Nat) :=
  pairChecks fun x y => (price x y, decide (r x y))

theorem pairs_iff {α β : Type} (r : α → β → Prop) (price : α → β → Nat)
    (xs : List α) (ys : List β) :
    (pairs r price xs ys).2 ↔ List.Forall₂ r xs ys := by
  unfold pairs
  apply pairChecks_iff
  intro x y
  simp

def argWork (a : A) (arg : PlanArgument P) (slot : P) :=
  match arg with
  | .known _ => (q.known a slot).length
  | .resultRef i _ => i + 1

def direct (p : Point q) (l : Label A P) :=
  let s := scene q p
  let a := l.affordance.1
  let x := action q p l
  allC [(1 + s.trace.length, s.trace.all fun e => e.1.affordance.2.isEmpty),
    (1 + l.affordance.2.length, decide (l.affordance.2 ∈ payloads q a)),
    pairs (eligible q s a) (argWork q a) l.inputs (q.schemas a).inputs,
    (1 + candidateWork q s l, (resolveAction l (Core.store s.trace)).isSome && accepts q s x),
    (1, pinTable q a)]

theorem direct_iff (p : Point q) (l : Label A P) :
    (direct q p l).2 ↔ (l, action q p l) ∈ admitted q (scene q p) := by
  have mem (x : Action A) : (l, x) ∈ admitted q (scene q p) ↔
      ((scene q p).trace.all fun e => e.1.affordance.2.isEmpty) ∧
      (l, x) ∈ applicable q (scene q p) ∧ pinTable q x.schema := by
    unfold admitted
    split <;> rename_i h <;> simp [h]
  rw [mem, applicable_iff]
  obtain ⟨⟨a, vs⟩, args⟩ := l
  rw [candidate_iff, choices_iff]
  simp only [direct, allC_snd, List.all_cons, List.all_nil, Bool.and_eq_true, and_true,
    decide_eq_true_eq, pairs_iff, action, and_assoc, true_and]
  cases h : resolveAction (⟨(a, vs), args⟩ : Label A P) (Core.store (scene q p).trace) <;>
    simp

variable (reg : Registered q) (ok : validate q)

def children (reg : Registered q) (ok : validate q) (p : Point q) (l : Label A P) :=
  let x := action q p l
  if h : (direct q p l).2 then
    (post q p l x).attach.map fun t =>
      point q t.val (frame q p l x t.property reg ok ((direct_iff q p l).mp h)) (matchesRequest q (scene q p) x)
  else []

theorem children_iff (p : Point q) (l : Label A P) (r : Point q) :
    r ∈ children q reg ok p l ↔ edge q p l r := by
  rw [← edges_exact q reg ok, edges, List.mem_flatMap]
  constructor
  · intro mem
    simp only [children] at mem
    split at mem
    next h =>
      obtain ⟨t, ht, eq⟩ := List.mem_map.mp mem
      exact ⟨⟨(l, action q p l), (direct_iff q p l).mp h⟩, List.mem_attach _ _, List.mem_map.mpr ⟨t, ht, Prod.ext rfl eq⟩⟩
    next => contradiction
  · rintro ⟨⟨⟨a, x⟩, ha⟩, _, mem⟩
    obtain ⟨t, ht, eq⟩ := List.mem_map.mp mem
    obtain ⟨rfl, same⟩ := Prod.mk.inj eq
    have valid : (a, x) ∈ applicable q (scene q p) := by
      unfold admitted at ha
      split at ha
      · exact (List.mem_filter.mp ha).1
      · contradiction
    obtain ⟨_, res, schema, payload, _⟩ := (applicable_iff q _ _ _).mp valid
    have hx : action q p a = x := by
      simp only [action, res, Option.getD_some, ← schema, ← payload]
    subst x
    simp only [children, dite_eq_left ((direct_iff q p a).mpr ha)]
    exact List.mem_map.mpr ⟨t, ht, same⟩

def traversal (reg : Registered q) (ok : validate q) : Traversal (Point q) (Label A P) where
  children := children q reg ok
  hit p := reached q (scene q p) p.incoming
  check p := goalWork q (scene q p)
  expand p l :=
    let s := scene q p
    let x := action q p l
    let gate := direct q p l
    gate.1 + if gate.2 then
      bindingWork q s (step q l x) (q.schemas x.schema) else 0

theorem exactTraversal (reg : Registered q) (ok : validate q) :
    Exact (traversal q reg ok) (model q free) :=
  ⟨children_iff q reg ok, fun p => reached_iff q (scene q p) ok p.incoming⟩

end Planning.Search.Revalidation

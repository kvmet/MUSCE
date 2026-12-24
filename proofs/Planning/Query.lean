import Planning.Preservation

/-! X1-D2.5. Registered schemas have separate Entity and payload slots in declaration order. -/

noncomputable section
namespace Planning.Search
open L0 Transition

inductive PayloadSort where
  | text | symbol
  deriving DecidableEq

abbrev Payload := PayloadSort × String
abbrev Label (A P : Type) := PlannedAction (A × List Payload) P
abbrev Scene (R A P : Type) (F : C → Type) (S : G → Scale) := State R (A × List Payload) P F S

variable {G R C A P L : Type} {V F : C → Type} {S : G → Scale}

structure Condition (S : G → Scale) (P L R C : Type) where
  formula : Planning.Formula S P L R C
  mask : Option (Finset Entity)

inductive Goal (S : G → Scale) (A P L R C : Type) where
  | state (bindings : P → Entity) (context : Finset P) (test : Condition S P L R C)
  | perform (schema : A) (fixed : List (P × Entity)) (payload : List Payload)
      (test : Condition S P L R C)

structure Action (A : Type) where
  schema : A
  values : List Entity
  payload : List Payload
  deriving DecidableEq

structure Schema (P L R : Type) (V : C → Type) (S : G → Scale) where
  inputs : List P
  payload : List PayloadSort
  mode : ResolutionMode
  guards : List (Condition S P L R C)
  prediction : Part P (Clause S P L R C)
  templates : P → Option (Template R V S)
  ordinary : List P
  witnesses : Finset Entity
  known : Finset Entity
  declarationFilter : Planning.Formula S P L R C
  requestFilter : Planning.Formula S P L R C
  provide : Results.Predecessor S P R C → Results.Binding P → P → List Entity

structure Query (A P L R : Type) (V F : C → Type) (S : G → Scale) where
  model : Model R V F S
  vocab : Vocabulary R C
  schemas : A → Schema P L R V S
  order : List A
  covers : ∀ a, a ∈ order
  policy : Finset ResolutionMode
  actor : Entity
  gate : Entity → Action A → Bool
  excluded : List (Action A)
  known : A → P → List Entity
  goal : Goal S A P L R C
  root : Scene R A P F S
  horizon : Nat
  cap : Option Nat
  defaultCost : Nat

variable [DecidableEq P] [DecidableEq L] [DecidableEq A] [DecidableEq R] [DecidableEq C]
    (q : Query A P L R V F S)

def env (a : A) (vs : List Entity) : Env P :=
  ⟨q.actor, fun p => vs.getD ((q.schemas a).inputs.idxOf p) 0, fun _ => q.actor⟩

def validTest (inputs : Finset P) (η : Env P) (c : Condition S P L R C) : Bool :=
  valid η ⟨inputs, ∅, q.vocab.relations.toFinset, q.vocab.components.toFinset, identities⟩ c.formula &&
    c.mask.all fun es => decide (es ⊆ identities)

def shape (a : A) (payload : List Payload) : Bool :=
  decide (payload.map Prod.fst = (q.schemas a).payload)

def validGoal : Bool :=
  match q.goal with
  | .state bindings ctx c => validTest q ctx ⟨q.actor, bindings, fun _ => q.actor⟩ c
  | .perform a fixed payload c =>
    let slots := (q.schemas a).inputs
    shape q a payload && decide (fixed.map Prod.fst).Nodup &&
      fixed.all (fun (p, e) => decide (p ∈ slots ∧ e ∈ identities)) &&
      validTest q slots.toFinset (env q a []) c

variable [Fintype P]

/-- Registration and coherent snapshot certificates are fixed before query validation. -/
def validate : Bool :=
  decide (q.actor ∈ identities ∧ .opaque ∉ q.policy) && q.cap.all (fun n => decide (0 < n)) && validGoal q &&
    q.order.all (fun a =>
      let slots := (q.schemas a).inputs
      decide slots.Nodup &&
      (Finset.univ : Finset P).toList.all (fun p =>
        (q.known a p).all fun e => decide (p ∈ slots ∧ e ∈ identities)) &&
      (q.schemas a).guards.all (validTest q slots.toFinset (env q a []))) &&
    q.excluded.all (fun x => shape q x.schema x.payload &&
      decide (x.values.length = (q.schemas x.schema).inputs.length) &&
      x.values.all fun e => decide (e ∈ identities))

variable (s : Scene R A P F S)

def test (η : Env P) (c : Condition S P L R C) : Bool :=
  evaluate q.model.native.containment q.model.native.marker s.node.core (readings q.model s.node)
    η (maskDom s.node.core c.mask) c.formula.atoms c.formula.locals (fun _ => 0)

omit [DecidableEq A] [Fintype P] in
theorem test_iff {ctx : Finset P} {η η' : Env P} {c : Condition S P L R C}
    (h : validTest q ctx η' c) :
    test q s η c ↔ truth q.model.native.containment q.model.native.marker s.node.core
      (readings q.model s.node) η c.formula (maskDom s.node.core c.mask) := by
  simp only [validTest, valid, Bool.and_eq_true, decide_eq_true_iff, List.all_eq_true] at h
  apply x1_t1_2 _ _ _ _ _ _ _ h.1.1.2.2
  intro a ha t ht x eq
  subst t
  simpa [Term.scopedIn] using ((h.1.2 a ha).2 _ ht).1

def reached (incoming : Bool) : Bool :=
  match q.goal with
  | .state bindings _ c => test q s ⟨q.actor, bindings, fun _ => q.actor⟩ c
  | .perform .. => incoming

def matchesRequest (x : Action A) : Bool :=
  match q.goal with
  | .state .. => false
  | .perform a fixed payload c =>
    let η := env q x.schema x.values
    decide (a = x.schema ∧ payload = x.payload) &&
      fixed.all (fun (p, e) => decide (η.inputVal p = e)) && test q s η c

def accepts (x : Action A) : Bool :=
  let α := q.schemas x.schema
  decide (α.mode ≠ .opaque ∧ α.mode ∈ q.policy ∧ q.actor ∈ s.node.core.live) &&
    x.values.all (fun e => decide (e ∈ s.node.core.live)) && q.gate q.actor x &&
    decide (x ∉ q.excluded) && α.guards.all (test q s (env q x.schema x.values)) &&
    (α.payload.isEmpty || matchesRequest q s x)

def references : List (PlanArgument P) :=
  (List.range s.trace.length).flatMap fun i =>
    (Finset.univ : Finset P).toList.filterMap fun p =>
      if (Core.store s.trace i p).isSome then some (.resultRef i p) else none

omit [DecidableEq P] [DecidableEq A] [DecidableEq R] [DecidableEq C] in
theorem reference_iff (i : Nat) (p : P) :
    .resultRef i p ∈ references s ↔ i < s.trace.length ∧ (Core.store s.trace i p).isSome := by
  simp [references, List.mem_flatMap, List.mem_filterMap]

def choices (a : A) : List (List (PlanArgument P)) :=
  (q.schemas a).inputs.map fun p => (q.known a p).map PlanArgument.known ++ references s

def payloads (a : A) : List (List Payload) :=
  if (q.schemas a).payload.isEmpty then [[]]
  else match q.goal with
    | .state .. => []
    | .perform b _ values _ => if a = b then [values] else []

def candidates : List (Label A P) :=
  q.order.flatMap fun a => (payloads q a).flatMap fun vs =>
    (tuplesOf (choices q s a)).map fun args => ⟨(a, vs), args⟩

omit [DecidableEq P] [DecidableEq L] [DecidableEq R] [DecidableEq C] in
theorem candidate_iff (a : A) (vs : List Payload) (args : List (PlanArgument P)) :
    (⟨(a, vs), args⟩ : Label A P) ∈ candidates q s ↔
      vs ∈ payloads q a ∧ List.Forall₂ (· ∈ ·) args (choices q s a) := by
  simp [candidates, List.mem_flatMap, mem_tuplesOf, q.covers]

def applicable : List (Label A P × Action A) :=
  (candidates q s).filterMap fun l => do
    let vs ← resolveAction l (Core.store s.trace)
    let x : Action A := ⟨l.affordance.1, vs, l.affordance.2⟩
    if accepts q s x then some (l, x) else none

omit [DecidableEq R] in
theorem applicable_iff (l : Label A P) (x : Action A) :
    (l, x) ∈ applicable q s ↔ l ∈ candidates q s ∧
      resolveAction l (Core.store s.trace) = some x.values ∧
      x.schema = l.affordance.1 ∧ x.payload = l.affordance.2 ∧ accepts q s x := by
  rw [applicable, List.mem_filterMap]
  constructor
  · rintro ⟨a, mem, eq⟩
    obtain ⟨vs, hv, ok⟩ := Option.bind_eq_some_iff.mp eq
    dsimp only at ok
    split at ok
    next h =>
      cases ok
      exact ⟨mem, hv, rfl, rfl, h⟩
    next => contradiction
  · cases x
    rintro ⟨mem, hv, rfl, rfl, ok⟩
    exact ⟨l, mem, Option.bind_eq_some_iff.mpr ⟨_, hv, ite_eq_left ok⟩⟩

end Planning.Search

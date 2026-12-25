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

/-- Payload indices refer to the schema's payload slots. Omitted slots are wildcards. -/
structure Rule (S : G → Scale) (A P L R C : Type) where
  schema : A
  fixed : List (P × Entity) := []
  payload : List (Nat × Payload) := []
  condition : Condition S P L R C := ⟨⟨[], []⟩, none⟩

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
  excluded : List (Entity × Action A)
  rules : List (Rule S A P L R C) := []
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

def checks {α : Type} (xs : List α) (f : α → Nat × Bool) := allC (xs.map f)

theorem checks_pass {α : Type} (xs : List α) (f : α → Nat × Bool) :
    (checks xs f).2 ↔ ∀ x ∈ xs, (f x).2 := by
  simp [checks, allC_snd]

def unique {α : Type} [DecidableEq α] : List α → Nat × Bool
  | [] => (0, true)
  | x :: xs => allC [(1, decide (x ∉ xs)), unique xs]

theorem unique_pass {α : Type} [DecidableEq α] (xs : List α) :
    (unique xs).2 ↔ xs.Nodup := by
  induction xs <;> simp_all [unique, allC_snd]

def context (inputs results : Finset P) : Context R C P :=
  ⟨inputs, results, q.vocab.relations.toFinset, q.vocab.components.toFinset, identities⟩

/-- Only joint filters bind results. The remaining terms use formula scope. -/
def formulaChecks (inputs results : Finset P) (f : Planning.Formula S P L R C) :=
  let Γ := context q inputs results
  allC [unique f.locals, checks f.atoms fun a =>
    allC [(1, registered Γ a), checks a.terms fun t =>
      (1, match t with
        | .result p => decide (p ∈ results)
        | .constant e => decide (e ≤ maxIdentity)
        | _ => t.scopedIn f.locals && decide (t.AdmittedAt Γ .formula))]]

omit [DecidableEq A] in
theorem filter_admitted {E : Type} (part : Part P E) (inputs : Finset P)
    (f : Planning.Formula S P L R C) (h : (formulaChecks q inputs part.roles f).2) :
    Results.admitted part f := by
  simp only [formulaChecks, allC_snd, List.all_cons, Bool.and_eq_true, List.all_nil,
    and_true, checks_pass, unique_pass] at h
  refine ⟨h.1, ?_, ?_⟩
  · rintro a ha t ht x rfl
    have localOk := (h.2 a ha).2 _ ht
    simp only [Term.scopedIn, Bool.and_eq_true, decide_eq_true_eq] at localOk
    exact localOk.1
  · rintro a ha t ht x rfl
    simpa using (h.2 a ha).2 _ ht

def ids (xs : Finset Entity) := checks xs.toList fun e => (1, decide (e ≤ maxIdentity))

def conditionChecks (inputs : Finset P) (c : Condition S P L R C) :=
  allC [formulaChecks q inputs ∅ c.formula, ids (c.mask.getD ∅)]

def payloadChecks (a : A) (payload : List Payload) :=
  allC [(1, decide (payload.length = (q.schemas a).payload.length)),
    checks (payload.zip (q.schemas a).payload) fun v => (1, decide (v.1.1 = v.2))]

def ruleChecks (r : Rule S A P L R C) :=
  let α := q.schemas r.schema
  allC [(1, true), unique (r.fixed.map Prod.fst),
    checks r.fixed (fun (p, e) => (1, decide (p ∈ α.inputs ∧ e ≤ maxIdentity))),
    unique (r.payload.map Prod.fst),
    checks r.payload (fun (i, v) => (1, decide (α.payload[i]? = some v.1))),
    conditionChecks q α.inputs.toFinset r.condition]

def goalChecks :=
  match q.goal with
  | .state bindings ctx c =>
    allC [checks ctx.toList (fun p => (1, decide (bindings p ≤ maxIdentity))),
      conditionChecks q ctx c]
  | .perform a fixed payload c =>
    let slots := (q.schemas a).inputs
    allC [payloadChecks q a payload, unique (fixed.map Prod.fst),
      checks fixed (fun (p, e) => (1, decide (p ∈ slots ∧ e ≤ maxIdentity))),
      conditionChecks q slots.toFinset c]

variable [Fintype P]

def schemaChecks (a : A) :=
  let α := q.schemas a
  let slots := α.inputs.toFinset
  allC [unique α.inputs,
    checks (Finset.univ : Finset P).toList (fun p =>
      allC [(1, true), checks (q.known a p) fun e => (1, decide (p ∈ slots ∧ e ≤ maxIdentity))]),
    ids α.known, ids α.witnesses,
    checks α.guards (fun c => allC [(1, true), conditionChecks q slots c]),
    formulaChecks q slots α.prediction.roles α.requestFilter]

def exclusionChecks (pair : Entity × Action A) :=
  let x := pair.2
  allC [(1, decide (pair.1 ≤ maxIdentity)), payloadChecks q x.schema x.payload,
    (1, decide (x.values.length = (q.schemas x.schema).inputs.length)),
    checks x.values fun e => (1, decide (e ≤ maxIdentity))]

/-- The failing check consumes its charge. No later check contributes work. -/
def validation :=
  allC [(1, decide (q.actor ≤ maxIdentity)), (1, decide (.opaque ∉ q.policy)),
    (1, q.cap.all (fun n => decide (0 < n))), goalChecks q,
    checks q.order (fun a => allC [(1, true), schemaChecks q a]),
    checks q.excluded (exclusionChecks q), checks q.rules (ruleChecks q)]

def validate := (validation q).2
def validationWork := (validation q).1

omit [DecidableEq A] in
theorem validated (h : validate q) :
    (q.cap.all (fun n => decide (0 < n))) ∧ (goalChecks q).2 ∧ ∀ a,
      (∀ c ∈ (q.schemas a).guards, (conditionChecks q (q.schemas a).inputs.toFinset c).2) ∧
      (formulaChecks q (q.schemas a).inputs.toFinset (q.schemas a).prediction.roles
        (q.schemas a).requestFilter).2 := by
  simp only [validate, validation, schemaChecks, allC_snd, List.all_cons, Bool.and_eq_true,
    List.all_nil, and_true, true_and, checks_pass] at h
  refine ⟨h.2.2.1, h.2.2.2.1, fun a => ?_⟩
  exact (h.2.2.2.2.1 a (q.covers a)).2.2.2.2

omit [DecidableEq A] in
theorem rules_valid (h : validate q) : ∀ r ∈ q.rules, (ruleChecks q r).2 := by
  simp only [validate, validation, allC_snd, List.all_cons, Bool.and_eq_true,
    List.all_nil, and_true, checks_pass] at h
  exact h.2.2.2.2.2.2

variable (s : Scene R A P F S)

def test (η : Env P) (c : Condition S P L R C) : Bool :=
  evaluate q.model.native.containment q.model.native.marker s.node.core (readings q.model s.node)
    η (maskDom s.node.core c.mask) c.formula.atoms c.formula.locals (fun _ => 0)

omit [DecidableEq A] [Fintype P] in
theorem test_iff {ctx : Finset P} {η : Env P} {c : Condition S P L R C}
    (h : (conditionChecks q ctx c).2) :
    test q s η c ↔ truth q.model.native.containment q.model.native.marker s.node.core
      (readings q.model s.node) η c.formula (maskDom s.node.core c.mask) := by
  have ok : (formulaChecks q ctx ∅ c.formula).2 := by
    simp only [conditionChecks, allC_snd, List.all_cons, Bool.and_eq_true] at h
    exact h.1
  have scope := filter_admitted q (Part.mk (E := Unit) ∅ []) ctx c.formula ok
  exact x1_t1_2 _ _ _ _ _ _ _ scope.1 scope.2.1 (fun _ => 0)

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

def ruleInputs (x : Action A) (r : Rule S A P L R C) :=
  let η := env q x.schema x.values
  allC [(1, decide (r.schema = x.schema)),
    checks r.fixed (fun (p, e) => (1, decide (η.inputVal p = e))),
    checks r.payload (fun (i, v) => (1, decide (x.payload[i]? = some v)))]

def matchesRule (x : Action A) (r : Rule S A P L R C) : Bool :=
  (ruleInputs q x r).2 && test q s (env q x.schema x.values) r.condition

def accepts (x : Action A) : Bool :=
  let α := q.schemas x.schema
  decide (α.mode ≠ .opaque ∧ α.mode ∈ q.policy ∧ q.actor ∈ s.node.core.live) &&
    x.values.all (fun e => decide (e ∈ s.node.core.live)) && q.gate q.actor x &&
    decide ((q.actor, x) ∉ q.excluded) && α.guards.all (test q s (env q x.schema x.values)) &&
    !q.rules.any (matchesRule q s x) &&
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

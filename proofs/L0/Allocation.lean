/-
  Layer 0 Section 3: planned arguments, the binding store, and the numeric
  allocator.

  A disagreement between these definitions and
  `docs/proofs/affordance-planning/03-arguments-and-allocation.md` or
  `03-representation-proof.md` is a bug in this file; the specification is
  ground truth.
-/
import L0.Nominal

/-! # Occurrences, planned arguments, and the binding store
      (C-D3.1, C-D3.2, C-T3.1) -/

namespace L0

/-- C-D3.1: planned arguments. `Known` holds an Entity value; `ResultRef`
names a declared result at an earlier occurrence. Labels and affordance reuse
never identify a producer; only `(StepId, ParameterId)` does. -/
inductive PlanArgument (P : Type) where
  | known (v : Entity)
  | resultRef (i : Nat) (p : P)
  deriving DecidableEq

/-- C-D3.1: an action occurrence within a query: its affordance identifier and
one argument per declared input parameter. The occurrence identifier is the
position in the plan prefix, the query actor is fixed, and the horizon `H`
bounds the prefix length. -/
structure PlannedAction (A P : Type) where
  affordance : A
  inputs : List (PlanArgument P)
  deriving DecidableEq

/-- C-D3.2: the result tuple of a completed occurrence: exactly the declared
results, each an Entity (the only value sort, C-D1.1). A malformed outcome
never extends the store, so a tuple in the prefix has already passed the exact
arity check. -/
structure Occurrence (P : Type) where
  results : List (P × Entity)

section Store

variable {P : Type} [DecidableEq P]

/-- The declared result key-values of a complete prefix: each occurrence
contributes its slots at its own index (C-D3.2). -/
def prefixKeysAux : List (Occurrence P) → Nat → List (Nat × P × Entity)
  | [], _ => []
  | o :: os, i =>
      (o.results.map fun ⟨p, v⟩ => (i, p, v)) ++ prefixKeysAux os (i + 1)

def prefixKeys (occ : List (Occurrence P)) : List (Nat × P × Entity) :=
  prefixKeysAux occ 0

/-- C-D3.2: the binding store `Bnd`. -/
def Bnd (P : Type) : Type := Nat → P → Option Entity

/-- The complete prefix store of C-D3.2. `find?` selects the first record
carrying the key, so a prefix that declares each key at most once resolves it
to exactly its value. -/
def storeOf (occ : List (Occurrence P)) : Bnd P :=
  fun i p =>
    ((prefixKeys occ).find? fun ⟨j, q, _⟩ => j = i && q = p).map
      fun (_, _, v) => v

/-- The key `(i, p)` names a declared result of some completed occurrence of
the prefix. -/
def declared (occ : List (Occurrence P)) (i : Nat) (p : P) : Prop :=
  ∃ v, (i, p, v) ∈ prefixKeys occ

/-- C-D3.1: a `ResultRef` at occurrence `j` names a declared result of an
earlier occurrence. All references are validated before resolution. -/
def ValidRef (occ : List (Occurrence P)) (j i : Nat) (p : P) : Prop :=
  i < j ∧ declared occ i p

/-- C-T3.1 (completeness): every declared result of a complete prefix store is
present in the store. -/
theorem storeOf_declared {occ : List (Occurrence P)} {i p}
    (h : declared occ i p) : ∃ v, storeOf occ i p = some v := by
  obtain ⟨v, hm⟩ := h
  rcases h' : ((prefixKeys occ).find? fun ⟨j, q, _⟩ => j = i && q = p) with _|t
  · exfalso
    rw [List.find?_eq_none] at h'
    exact absurd (h' _ hm) (by simp)
  · exact ⟨t.2.2, by unfold storeOf; rw [h']; rfl⟩

/-- The keys of a prefix store (C-D3.2): each declared result `(i, p)` of each
completed occurrence, in occurrence order and declaration order. -/
def storeKeys (occ : List (Occurrence P)) : List (Nat × P) :=
  (prefixKeys occ).map fun k => (k.1, k.2.1)

/-- A store holds a value at exactly its keys. -/
theorem storeOf_isSome_iff {occ : List (Occurrence P)} {i : Nat} {p : P} :
    (storeOf occ i p).isSome = true ↔ (i, p) ∈ storeKeys occ := by
  unfold storeOf storeKeys
  rw [Option.isSome_map, List.find?_isSome, List.mem_map]
  constructor
  · rintro ⟨⟨j, q, v⟩, hm, h⟩
    simp only [Bool.and_eq_true, decide_eq_true_eq] at h
    obtain ⟨rfl, rfl⟩ := h
    exact ⟨_, hm, rfl⟩
  · rintro ⟨⟨j, q, v⟩, hm, h⟩
    simp only [Prod.mk.injEq] at h
    obtain ⟨rfl, rfl⟩ := h
    exact ⟨_, hm, by simp⟩

/-- C-T3.1 (uniqueness): a store resolves a key to exactly one value, so a
complete plan resolves to exactly one typed tuple. Distinct keys may hold
equal values; nothing here asserts otherwise. -/
theorem cT3_1_unique {occ : List (Occurrence P)} {i p v1 v2}
    (h1 : storeOf occ i p = some v1) (h2 : storeOf occ i p = some v2) :
    v1 = v2 :=
  Option.some_inj.mp (h1.symm.trans h2)

/-- C-D3.2 / C-T3.1: extension adds new keys and never changes an earlier
binding: the new occurrence's entries all carry its own (fresh) index. -/
theorem prefixKeysAux_append : ∀ (occ : List (Occurrence P)) (o : Occurrence P)
    (i : Nat),
      prefixKeysAux (occ ++ [o]) i =
        prefixKeysAux occ i ++ o.results.map fun ⟨p, v⟩ =>
          (i + occ.length, p, v) := by
  intro occ
  induction occ with
  | nil => intro o i; simp [prefixKeysAux]
  | cons a os ih =>
      intro o i
      show a.results.map (fun ⟨p, v⟩ => (i, p, v)) ++
            prefixKeysAux (os ++ [o]) (i + 1)
          = (a.results.map (fun ⟨p, v⟩ => (i, p, v)) ++ prefixKeysAux os (i + 1))
              ++ o.results.map fun ⟨p, v⟩ => (i + (os.length + 1), p, v)
      rw [ih o (i + 1)]
      rw [← List.append_assoc]
      congr 1
      congr 1
      funext q
      cases q with
      | mk _ _ => simp; omega

theorem prefixKeys_append (occ : List (Occurrence P)) (o : Occurrence P) :
    prefixKeys (occ ++ [o]) =
      prefixKeys occ ++ o.results.map fun ⟨p, v⟩ => (occ.length, p, v) := by
  unfold prefixKeys
  rw [prefixKeysAux_append occ o 0, Nat.zero_add]

theorem storeOf_extend {occ : List (Occurrence P)} (o : Occurrence P) {i p}
    (hi : i < occ.length) :
    storeOf (occ ++ [o]) i p = storeOf occ i p := by
  show ((prefixKeys (occ ++ [o])).find? fun ⟨j, q, _⟩ => j = i && q = p).map
      (fun (_, _, v) => v) =
    ((prefixKeys occ).find? fun ⟨j, q, _⟩ => j = i && q = p).map
      (fun (_, _, v) => v)
  rw [prefixKeys_append, List.find?_append]
  have hnone : (o.results.map fun ⟨p, v⟩ => (occ.length, p, v)).find?
      (fun ⟨j, q, _⟩ => j = i && q = p) = none := by
    rw [List.find?_eq_none]
    intro x hx
    obtain ⟨p', v', hm, rfl⟩ := List.mem_map.mp hx
    have hne : occ.length ≠ i := by omega
    simp [hne]
  rcases h : ((prefixKeys occ).find? fun ⟨j, q, _⟩ => j = i && q = p) with _|t
  · rw [h, hnone, Option.or_none]
  · rw [h, hnone, Option.or_none]

omit [DecidableEq P] in
/-- Every key of `prefixKeysAux occ k` carries an index in `[k, k + |occ|)`. -/
theorem prefixKeysAux_index : ∀ (occ : List (Occurrence P)) (k : Nat) {j : Nat}
    {p : P} {v : Entity}, (j, p, v) ∈ prefixKeysAux occ k → k ≤ j ∧ j < k + occ.length
  | [], _, _, _, _, h => by simp [prefixKeysAux] at h
  | o :: os, k, j, p, v, h => by
      simp only [prefixKeysAux, List.mem_append, List.mem_map] at h
      rcases h with ⟨⟨p', v'⟩, _, he⟩ | h
      · simp only [Prod.mk.injEq] at he
        obtain ⟨rfl, -, -⟩ := he
        simp
      · have := prefixKeysAux_index os (k + 1) h
        simp only [List.length_cons]
        omega

/-- A complete prefix store has no key at or past the prefix length. -/
theorem storeOf_ge {occ : List (Occurrence P)} {i : Nat} (p : P)
    (hi : occ.length ≤ i) : storeOf occ i p = none := by
  unfold storeOf
  rw [Option.map_eq_none_iff, List.find?_eq_none]
  rintro ⟨j, q, v⟩ hm
  have := (prefixKeysAux_index occ 0 hm).2
  have hne : j ≠ i := by omega
  simp [hne]

/-- Extending equal stores of equal length by one occurrence gives equal
stores: the new keys depend only on the occurrence and its index. -/
theorem storeOf_snoc_congr {l₁ l₂ : List (Occurrence P)}
    (h : storeOf l₁ = storeOf l₂) (hl : l₁.length = l₂.length)
    (o : Occurrence P) : storeOf (l₁ ++ [o]) = storeOf (l₂ ++ [o]) := by
  funext i p
  by_cases hi : i < l₁.length
  · rw [storeOf_extend o hi, storeOf_extend o (by omega), h]
  · have h₁ := storeOf_ge (occ := l₁) (i := i) p (by omega)
    have h₂ := storeOf_ge (occ := l₂) (i := i) p (by omega)
    unfold storeOf at h₁ h₂ ⊢
    rw [Option.map_eq_none_iff] at h₁ h₂
    rw [prefixKeys_append, prefixKeys_append, List.find?_append,
      List.find?_append, h₁, h₂, hl]
/-- The resolution result of C-D3.2: a value, or the named missing producer
key. -/
inductive Resolved (P : Type) where
  | value (v : Entity)
  | missing (i : Nat) (p : P)

/-- C-D3.2: `resolve`. A stored result does not prove current liveness; that
test belongs to applicability in the modeled state. -/
def resolveArg (bnd : Bnd P) : PlanArgument P → Resolved P
  | .known v => .value v
  | .resultRef i p =>
      match bnd i p with
      | some v => .value v
      | none => .missing i p

/-- The ordinary GroundAction input tuple of a planned action: `none` exactly
when some input is missing. -/
def resolveAction {A : Type} (act : PlannedAction A P) (bnd : Bnd P) :
    Option (List Entity) :=
  act.inputs.foldr
    (fun a r =>
      match resolveArg bnd a with
      | .value v => match r with | some vs => some (v :: vs) | none => none
      | .missing _ _ => none)
    (some [])

/-- The D4.5 work of resolving an input list (`resolveAction`): one unit per
input resolved, a `ResultRef` input by one read of the binding store, in
order up to the first missing key. -/
def resolveWork (bnd : Bnd P) : List (PlanArgument P) → Nat
  | [] => 0
  | a :: as =>
      match resolveArg bnd a with
      | .value _ => 1 + resolveWork bnd as
      | .missing _ _ => 1

/-- C-T3.1: a validated reference resolves to exactly one value. -/
theorem cT3_1_valid_resolves {occ : List (Occurrence P)} {j i p}
    (h : ValidRef occ j i p) :
    ∃ v, resolveArg (storeOf occ) (.resultRef i p) = .value v := by
  obtain ⟨v, hv⟩ := storeOf_declared h.2
  exact ⟨v, by rw [resolveArg, hv]⟩

/-- C-D3.1: a planned action at occurrence `j` is validated against a prefix
when each of its `ResultRef` inputs names a declared result of an earlier
occurrence. -/
def ValidAction {A : Type} (occ : List (Occurrence P)) (j : Nat)
    (act : PlannedAction A P) : Prop :=
  ∀ i p, PlanArgument.resultRef i p ∈ act.inputs → ValidRef occ j i p

omit [DecidableEq P] in
/-- `resolveAction` returns exactly the tuple of per-input resolutions, in
input order. -/
theorem resolveAction_eq_some {A : Type} {act : PlannedAction A P}
    {bnd : Bnd P} {vs : List Entity} :
    resolveAction act bnd = some vs ↔
      List.Forall₂ (fun a v => resolveArg bnd a = .value v) act.inputs vs := by
  unfold resolveAction
  generalize act.inputs = l
  induction l generalizing vs with
  | nil => simp [eq_comm]
  | cons a l ih =>
      rw [List.foldr_cons, List.forall₂_cons_left_iff]
      split
      next v hv =>
        split
        next ws hr =>
          simp only [Option.some.injEq]
          constructor
          · rintro rfl
            exact ⟨v, ws, hv, ih.mp hr, rfl⟩
          · rintro ⟨v', ws', hv', hl, rfl⟩
            rw [hv] at hv'
            cases hv'
            rw [ih.mpr hl] at hr
            cases hr
            rfl
        next hr =>
          simp only [reduceCtorEq, false_iff, not_exists, not_and]
          intro v' ws' _ hl _
          rw [ih.mpr hl] at hr
          cases hr
      next i q hm =>
        simp only [reduceCtorEq, false_iff, not_exists, not_and]
        intro v' ws' hv'
        rw [hm] at hv'
        cases hv'

omit [DecidableEq P] in
/-- Every `ResultRef` input of a resolved action names a key of the store. -/
theorem resolveAction_ref {A : Type} {act : PlannedAction A P} {bnd : Bnd P}
    {vs : List Entity} (h : resolveAction act bnd = some vs) {i : Nat} {p : P}
    (hm : PlanArgument.resultRef i p ∈ act.inputs) : (bnd i p).isSome = true := by
  have key : ∀ (l : List (PlanArgument P)) (ws : List Entity),
      List.Forall₂ (fun a v => resolveArg bnd a = .value v) l ws →
        ∀ a ∈ l, ∃ v, resolveArg bnd a = .value v := by
    intro l ws hf
    induction hf with
    | nil => intro a ha; cases ha
    | cons hab _ ih =>
        intro a ha
        rcases List.mem_cons.mp ha with rfl | ha
        · exact ⟨_, hab⟩
        · exact ih a ha
  obtain ⟨v, hv⟩ := key _ _ (resolveAction_eq_some.mp h) _ hm
  simp only [resolveArg] at hv
  cases hb : bnd i p
  · rw [hb] at hv
    cases hv
  · rfl

theorem forall₂_of_forall_exists {α β : Type} {R : α → β → Prop} :
    ∀ {l : List α}, (∀ a ∈ l, ∃ b, R a b) → ∃ l', List.Forall₂ R l l'
  | [], _ => ⟨[], .nil⟩
  | a :: l, h => by
      obtain ⟨b, hb⟩ := h a List.mem_cons_self
      obtain ⟨l', hl⟩ :=
        forall₂_of_forall_exists fun x hx => h x (List.mem_cons_of_mem a hx)
      exact ⟨b :: l', .cons hb hl⟩

theorem forall₂_exists_of_mem {α β : Type} {R : α → β → Prop} :
    ∀ {l : List α} {u : List β}, List.Forall₂ R l u → ∀ {a}, a ∈ l → ∃ b, R a b
  | _, _, .nil, _, h => absurd h List.not_mem_nil
  | _, _, .cons hab hl, _, h => by
      rcases List.mem_cons.mp h with rfl | h
      · exact ⟨_, hab⟩
      · exact forall₂_exists_of_mem hl h

omit [DecidableEq P] in
/-- C-T3.1 (partial store): resolution of a planned action fails exactly when
some input names a missing producer key; otherwise it returns the tuple. -/
theorem cT3_1_partial {A : Type} (act : PlannedAction A P) (bnd : Bnd P) :
    resolveAction act bnd = none ↔
      ∃ a ∈ act.inputs, ∃ i p, resolveArg bnd a = .missing i p := by
  constructor
  · intro hn
    by_contra h
    have hv : ∀ a ∈ act.inputs, ∃ v, resolveArg bnd a = .value v := by
      intro a ha
      rcases hr : resolveArg bnd a with v | ⟨i, p⟩
      · exact ⟨v, rfl⟩
      · exact absurd ⟨a, ha, i, p, hr⟩ h
    obtain ⟨vs, hvs⟩ := forall₂_of_forall_exists hv
    rw [resolveAction_eq_some.mpr hvs] at hn
    cases hn
  · rintro ⟨a, ha, i, p, hm⟩
    rcases h : resolveAction act bnd with _ | vs
    · rfl
    · obtain ⟨v, hav⟩ := forall₂_exists_of_mem (resolveAction_eq_some.mp h) ha
      rw [hm] at hav
      cases hav

omit [DecidableEq P] in
/-- A declared key indexes a completed occurrence. -/
theorem declared_lt {occ : List (Occurrence P)} {i : Nat} {p : P}
    (h : declared occ i p) : i < occ.length := by
  obtain ⟨v, hv⟩ := h
  have := (prefixKeysAux_index occ 0 hv).2
  omega

/-- C-T3.1 (action level): a planned action validated against a complete
prefix store resolves to a value tuple; `resolveAction_eq_some` makes that
tuple the per-input resolutions, so it is unique. -/
theorem cT3_1_action_resolves {A : Type} {occ : List (Occurrence P)} {j : Nat}
    {act : PlannedAction A P} (h : ValidAction occ j act) :
    ∃ vs, resolveAction act (storeOf occ) = some vs := by
  rcases h' : resolveAction act (storeOf occ) with _ | vs
  · obtain ⟨a, ha, i, p, hm⟩ := (cT3_1_partial act (storeOf occ)).mp h'
    cases a with
    | known v => cases hm
    | resultRef i' p' =>
        obtain ⟨v, hv⟩ := cT3_1_valid_resolves (h i' p' ha)
        rw [hv] at hm
        cases hm
  · exact ⟨vs, rfl⟩

omit [DecidableEq P] in
/-- Resolution reads the store only at the action's `ResultRef` keys. -/
theorem resolveAction_congr {A : Type} {act : PlannedAction A P} {b₁ b₂ : Bnd P}
    (h : ∀ i p, PlanArgument.resultRef i p ∈ act.inputs → b₁ i p = b₂ i p) :
    resolveAction act b₁ = resolveAction act b₂ := by
  unfold resolveAction
  have key : ∀ a ∈ act.inputs, resolveArg b₁ a = resolveArg b₂ a := by
    intro a ha
    cases a with
    | known v => rfl
    | resultRef i p => simp only [resolveArg, h i p ha]
  generalize act.inputs = l at key
  induction l with
  | nil => rfl
  | cons a l ih =>
      rw [List.foldr_cons, List.foldr_cons, key a List.mem_cons_self,
        ih fun x hx => key x (List.mem_cons_of_mem a hx)]

/-- C-D3.2: extending a complete prefix store by any later occurrences keeps
every earlier key's binding. -/
theorem storeOf_append {occ : List (Occurrence P)} :
    ∀ (more : List (Occurrence P)) {i : Nat} (p : P), i < occ.length →
      storeOf (occ ++ more) i p = storeOf occ i p := by
  intro more
  induction more using List.reverseRecOn with
  | nil => intro i p _; rw [List.append_nil]
  | append_singleton ms o ih =>
      intro i p hi
      rw [← List.append_assoc, storeOf_extend o (by simp; omega), ih p hi]

/-- C-T3.1 (stable provenance, action level): extending the store with later
results leaves a validated action's resolution unchanged. -/
theorem cT3_1_action_extend {A : Type} {occ : List (Occurrence P)} {j : Nat}
    {act : PlannedAction A P} (h : ValidAction occ j act)
    (more : List (Occurrence P)) :
    resolveAction act (storeOf (occ ++ more)) = resolveAction act (storeOf occ) :=
  resolveAction_congr fun i p hm =>
    storeOf_append more p (declared_lt (h i p hm).2)

end Store

/-! # Substitution across action occurrences (C-T3.2) -/

section Substitution

variable {R C P L Prm : Type}
variable {cont : R} {mark : C}

/-- Each planned input or outcome term is replaced by the constant holding its
environment value; the actor and locals are untouched, so local scope and
aliasing keep their meaning (C-T1.2's discipline). -/
def bindTerms (η : Env P) : Term P L → Term P L
  | .input p => .constant (η.inputVal p)
  | .result p => .constant (η.resultVal p)
  | t => t

theorem resolve_bindTerms (t : Term P L) (η : Env P) (ρ : L → Entity) :
    resolve (bindTerms η t) η ρ = resolve t η ρ := by
  cases t <;> rfl

/-- C-T3.2 (guards): resolving a planned input and using its value as the
corresponding binding preserves the meaning of every validated formula
(guards included), in the same observation and domain. -/
theorem cT3_2_guard (O : Observation R C) (η : Env P) (F : Formula P L R C)
    (D : Finset Entity) :
    formulaTrue cont mark O η (F.reterms (bindTerms η)) D ↔ formulaTrue cont mark O η F D :=
  cT1_2 (bindTerms η) F D fun _ _ _ => resolve_bindTerms _ _ _

/-- Apply a term substitution throughout an effect. -/
def Effect.mapTerms (σ : Term P L → Term P L) :
    Effect P L R C Prm → Effect P L R C Prm
  | .setRelation e r t => .setRelation (σ e) r (σ t)
  | .clearRelation e r => .clearRelation (σ e) r
  | .setComponent e c => .setComponent (σ e) c
  | .removeComponent e c => .removeComponent (σ e) c
  | .setLocus e t => .setLocus (σ e) (σ t)
  | .clearLocus e => .clearLocus (σ e)
  | .create p => .create p
  | .destroy e => .destroy (σ e)

/-- C-T3.2 (effects): after binding the current outcome (and the planned
inputs), resolving effect terms yields exactly the effect built from the
values, so the resolved effect, its C-D2.3 clauses, and the construction it
feeds are unchanged. -/
theorem resolveEffect_bindTerms (η : Env P) (ρ : L → Entity)
    (ef : Effect P L R C Prm) :
    resolveEffect η ρ (Effect.mapTerms (bindTerms η) ef) =
      resolveEffect η ρ ef := by
  cases ef
  all_goals simp only [Effect.mapTerms, resolveEffect, resolve_bindTerms]

end Substitution

/-! # Numeric identity, frontier, and the allocator (C-D3.4, C-D3.5, C-T3.3) -/

section Allocator

/-- The allocation operation of C-D3.4: identity `F` and next frontier
`F + 1`, or exhausted at the maximum `M` (`M` is not allocatable). -/
def allocate (F : Entity) : Option (Entity × Entity) :=
  if F = maxIdentity then none else some (F, F + 1)

theorem allocate_exhausted : allocate maxIdentity = none := if_pos rfl

/-- `M` is never an allocated identity: `allocate` issues `F` only when `F < M`,
so `M` can appear only as a constant, a `Known` value, or an ordinary result
(C-D3.4). It is a valid ordinary value that cannot be allocated. -/
theorem maxIdentity_not_allocated {F v : Entity} :
    allocate F ≠ some (maxIdentity, v) := by
  classical
  intro h
  by_cases hc : F = maxIdentity
  · rw [hc, allocate_exhausted] at h
    exact absurd h (by simp)
  · have h2 : allocate F = some (F, F + 1) := by
      show (if F = maxIdentity then none else some (F, F + 1)) = some (F, F + 1)
      exact if_neg hc
    rw [h2] at h
    exact hc (congrArg Prod.fst (Option.some.inj h))

theorem allocate_lt {F : Entity} (hF : F < maxIdentity) :
    allocate F = some (F, F + 1) := by
  unfold allocate
  simp only [if_neg (Nat.ne_of_lt hF)]

/-- The frontier after one successful allocation; at `M` no allocation
succeeds, so the frontier stands still. -/
def allocStep (F : Entity) : Entity := (allocate F).map Prod.snd |>.getD F

@[simp]
theorem allocStep_eq (F : Entity) :
    allocStep F = if F = maxIdentity then F else F + 1 := by
  by_cases hF : F = maxIdentity <;> simp [allocStep, allocate, hF]

/-- Destruction never restores capacity and the frontier never decreases: a
successive occurrence starts at or above the previous frontier. -/
theorem allocStep_le (F : Entity) : F ≤ allocStep F := by
  rw [allocStep_eq]
  by_cases hF : F = maxIdentity <;> simp [hF]

/-- C-D3.5: the identities allocated while the frontier moves `F` to `F'`:
exactly `{F, ..., F'-1}`. -/
def Issued (F F' : Entity) : Finset Entity := Finset.Ico F F'

/-- C-D3.5: an allocation certificate for an occurrence that advances the
frontier from `F` to `F'`. -/
def Certificate (F F' : Entity) : Prop := F ≤ F' ∧ F' ≤ maxIdentity

/-- C-T3.3 (forward): by induction on the number of successful allocations,
`k` allocations from frontier `F` end at `F + k`, permitted exactly while
`F + k <= M`. -/
theorem cT3_3_iterate : ∀ (k F : Entity), F + k ≤ maxIdentity →
    Nat.iterate allocStep k F = F + k := by
  intro k
  induction k with
  | zero => intro F _; rfl
  | succ k ih =>
      intro F hF
      have hF' : F + k + 1 ≤ maxIdentity := by
        rw [Nat.add_assoc]
        exact hF
      rw [iterate_succ_apply]
      rw [ih F (Nat.le_of_succ_le hF')]
      rw [allocStep_eq, if_neg (Nat.ne_of_lt (Nat.lt_of_succ_le hF'))]
      exact (Nat.add_assoc F k 1).symm

/-- C-T3.3: the offsets `F + i` for `i < k` are exactly the certificate
interval `Issued F (F + k)`; `cT3_3_run` ties this interval to the
allocator. -/
theorem cT3_3_issued (F k : Entity) :
    (Finset.range k).image (fun i => F + i) = Issued F (F + k) := by
  ext a
  unfold Issued
  simp only [Finset.mem_image, Finset.mem_range, Finset.mem_Ico]
  constructor
  · rintro ⟨i, hi, rfl⟩
    exact ⟨Nat.le_add_right F i, Nat.add_lt_add_left hi F⟩
  · rintro ⟨h1, h2⟩
    obtain ⟨d, rfl⟩ : ∃ d, a = F + d :=
      ⟨a - F, (Nat.add_sub_of_le h1).symm⟩
    exact ⟨d, Nat.lt_of_add_lt_add_left h2, rfl⟩

/-- C-T3.3 (converse): given a certificate, perform `F' - F` allocations to
reach exactly `F'`. -/
theorem cT3_3_realize {F F' : Entity} (hc : Certificate F F') :
    Nat.iterate allocStep (F' - F) F = F' := by
  obtain ⟨h1, h2⟩ := hc
  have hsum : F + (F' - F) = F' := Nat.add_sub_of_le h1
  exact (cT3_3_iterate (F' - F) F (by rw [hsum]; exact h2)).trans hsum

/-- C-T3.3 (exactness): certificates represent exactly the allocator advances
possible for the sequential C-D3.4 allocator. -/
theorem cT3_3_advance_iff {F F' : Entity} :
    (∃ k, F + k ≤ maxIdentity ∧ F' = F + k) ↔ Certificate F F' := by
  constructor
  · rintro ⟨k, hk, rfl⟩
    exact ⟨Nat.le_add_right F k, hk⟩
  · rintro ⟨h1, h2⟩
    have hsum : F + (F' - F) = F' := Nat.add_sub_of_le h1
    exact ⟨F' - F, by rw [hsum]; exact h2, hsum.symm⟩

/-- C-D3.4: `k` successive calls of `allocate` from frontier `F`: the issued
identities in order and the final frontier, or `none` when the allocator
exhausts first. -/
def allocRun : Nat → Entity → Option (List Entity × Entity)
  | 0, F => some ([], F)
  | k + 1, F => (allocate F).bind fun r =>
      (allocRun k r.2).map fun t => (r.1 :: t.1, t.2)

/-- C-T3.3 (forward, by induction on `k`): from a frontier in the identity
space, `k` allocations succeed exactly when `F + k <= M`; they issue
`F, ..., F+k-1` in order and end at `F + k`. -/
theorem allocRun_eq_some : ∀ (k : Nat) {F : Entity} {l : List Entity} {F' : Entity},
    F ≤ maxIdentity →
      (allocRun k F = some (l, F') ↔
        F + k ≤ maxIdentity ∧ l = List.range' F k ∧ F' = F + k)
  | 0, F, l, F', hF => by
      simp only [allocRun, Option.some.injEq, Prod.mk.injEq, List.range'_zero,
        Nat.add_zero]
      exact ⟨fun ⟨h1, h2⟩ => ⟨hF, h1.symm, h2.symm⟩,
        fun ⟨_, h1, h2⟩ => ⟨h1.symm, h2.symm⟩⟩
  | k + 1, F, l, F', hF => by
      by_cases hM : F = maxIdentity
      · subst hM
        simp only [allocRun, allocate_exhausted, Option.bind_none, reduceCtorEq,
          false_iff, not_and]
        intro h
        simp only [Entity] at *
        omega
      · have hlt : F < maxIdentity := Nat.lt_of_le_of_ne hF hM
        simp only [allocRun, allocate_lt hlt, Option.bind_some]
        constructor
        · intro h
          obtain ⟨⟨l₀, F₀⟩, h₀, he⟩ := Option.map_eq_some_iff.mp h
          simp only [Prod.mk.injEq] at he
          obtain ⟨rfl, rfl⟩ := he
          obtain ⟨h1, h2, h3⟩ := (allocRun_eq_some k (Nat.succ_le_of_lt hlt)).mp h₀
          refine ⟨by simp only [Entity] at *; omega, ?_,
            by simp only [Entity] at *; omega⟩
          rw [h2, List.range'_succ]
        · rintro ⟨h1, rfl, rfl⟩
          rw [List.range'_succ]
          have := (allocRun_eq_some k (F := F + 1) (l := List.range' (F + 1) k)
            (F' := F + 1 + k) (Nat.succ_le_of_lt hlt)).mpr
            ⟨by simp only [Entity] at *; omega, rfl, rfl⟩
          rw [this]
          simp only [Option.map_some, Option.some.injEq, Prod.mk.injEq, true_and]
          simp only [Entity] at *
          omega

/-- The identities an occurrence advancing the frontier from `F` to `F'`
issues, in allocation order. -/
def issuedList (F F' : Entity) : List Entity := List.range' F (F' - F)

theorem mem_issuedList {F F' a : Entity} :
    a ∈ issuedList F F' ↔ a ∈ Issued F F' := by
  unfold issuedList Issued
  rw [List.mem_range'_1, Finset.mem_Ico]
  simp only [Entity] at *
  constructor
  · rintro ⟨h1, h2⟩
    exact ⟨h1, by omega⟩
  · rintro ⟨h1, h2⟩
    exact ⟨h1, by omega⟩

/-- C-T3.3 (forward): a successful run of allocations from a frontier in the
identity space certifies its advance and issues exactly the certificate
interval, each identity once. -/
theorem cT3_3_run {k : Nat} {F F' : Entity} {l : List Entity}
    (hF : F ≤ maxIdentity) (h : allocRun k F = some (l, F')) :
    Certificate F F' ∧ l = issuedList F F' ∧ l.Nodup ∧
      l.toFinset = Issued F F' := by
  obtain ⟨h1, rfl, rfl⟩ := (allocRun_eq_some k hF).mp h
  have hl : List.range' F k = issuedList F (F + k) := by
    unfold issuedList
    rw [Nat.add_sub_cancel_left]
  refine ⟨⟨Nat.le_add_right F k, h1⟩, hl, List.nodup_range', ?_⟩
  ext a
  rw [List.mem_toFinset, hl, mem_issuedList]

/-- C-T3.3 (converse): a certificate is realized by `F' - F` allocations,
which issue exactly its interval. -/
theorem cT3_3_run_realize {F F' : Entity} (hc : Certificate F F') :
    allocRun (F' - F) F = some (issuedList F F', F') :=
  (allocRun_eq_some (F' - F) (Nat.le_trans hc.1 hc.2)).mpr
    ⟨by have := hc.1; have := hc.2; simp only [Entity] at *; omega, rfl,
      by have := hc.1; simp only [Entity] at *; omega⟩

/-- C-T3.3 (exactness with the Create set): a certificate with its Create
set inside the issued interval is exactly an allocator run that issues every
Create identity. -/
theorem cT3_3_certificate_iff {F F' : Entity} {B : Finset Entity}
    (hF : F ≤ maxIdentity) :
    (Certificate F F' ∧ B ⊆ Issued F F') ↔
      ∃ k l, allocRun k F = some (l, F') ∧ B ⊆ l.toFinset := by
  constructor
  · rintro ⟨hc, hB⟩
    refine ⟨F' - F, issuedList F F', cT3_3_run_realize hc, fun b hb => ?_⟩
    rw [List.mem_toFinset, mem_issuedList]
    exact hB hb
  · rintro ⟨k, l, h, hB⟩
    obtain ⟨hc, -, -, hl⟩ := cT3_3_run hF h
    exact ⟨hc, hl ▸ hB⟩

/-- C-D3.4's high-water clause over an allocation history `hist`, the
identities issued so far: none lies at or above the frontier `F`. Values
below `F` need not appear in `hist`. -/
def HighWater (hist : List Entity) (F : Entity) : Prop := ∀ a ∈ hist, a < F

/-- C-D3.4 (one occurrence): a certified advance keeps the high-water clause
at the next frontier, issues no identity already in the history, and keeps a
history without repeats free of repeats. -/
theorem highWater_step {hist : List Entity} {F F' : Entity}
    (hw : HighWater hist F) (hc : Certificate F F') :
    HighWater (hist ++ issuedList F F') F' ∧
      (∀ a ∈ issuedList F F', a ∉ hist) ∧
      (hist.Nodup → (hist ++ issuedList F F').Nodup) := by
  have hfresh : ∀ a ∈ issuedList F F', a ∉ hist := by
    intro a ha hh
    have := (Finset.mem_Ico.mp (mem_issuedList.mp ha)).1
    have := hw a hh
    simp only [Entity] at *
    omega
  refine ⟨fun a ha => ?_, hfresh, fun hn => ?_⟩
  · rcases List.mem_append.mp ha with ha | ha
    · exact Nat.lt_of_lt_of_le (hw a ha) hc.1
    · exact (Finset.mem_Ico.mp (mem_issuedList.mp ha)).2
  · exact List.nodup_append.mpr ⟨hn, List.nodup_range',
      fun a ha b hb hab => hfresh b hb (hab ▸ ha)⟩

/-- Section 2's freshness eligibility (C-D2.2) follows from the certificate:
every issued identity lies at or above the frontier and inside the identity
space. -/
theorem certificate_freshAt {F F' : Entity} (hc : Certificate F F') :
    FreshAt F (Issued F F') := by
  obtain ⟨_, hM⟩ := hc
  intro b hb
  have hb' : b ∈ Finset.Ico F F' := hb
  obtain ⟨h1, h2⟩ := Finset.mem_Ico.mp hb'
  exact ⟨h1, Nat.le_trans (Nat.le_of_lt h2) hM⟩

theorem certificate_freshAt_subset {F F' : Entity} (hc : Certificate F F')
    {B : Finset Entity} (hB : B ⊆ Issued F F') : FreshAt F B :=
  fun b hb => certificate_freshAt hc b (hB hb)

end Allocator

/-! # The certified transition (C-D3.5 conjoined with C-D2.5) -/

section Certified

variable {R C Prm : Type} [Fintype R] [DecidableEq R] [DecidableEq C]
variable {cont : R} {mark : C}

/-- The allocation certificate conjoined with the Section 2 relation: the
chosen `F'` certifies the frontier advance of the occurrence, and the Create
set `B` lies in the issued interval (`U = O.L union B` keeps its Section 2
meaning unchanged). -/
def NominalCertified (idComp : C) (alias_of : R → Option C)
    (controls focus cont : R) (mark : C) (es : List (ResolvedEffect R C Prm))
    (mt : R → RelMeta) (O : Observation R C) (B : Finset Entity)
    (β : Prm → Entity) (O' : Observation R C) (F F' : Entity) : Prop :=
  Nominal idComp alias_of controls focus cont mark es mt O B β O' F ∧
    Certificate F F' ∧ B ⊆ Issued F F'

/-- C-D3.5: every allocated identity outside `B` is absent at the final
observation. These permitted temporary allocations add nothing to Nominal. -/
theorem cT3_5_temporaries_absent {idComp : C} {alias_of : R → Option C}
    {controls focus : R} {es : List (ResolvedEffect R C Prm)}
    {mt : R → RelMeta} {O : Observation R C} {B : Finset Entity}
    {β : Prm → Entity} {O' : Observation R C} {F F' : Entity}
    (hN : NominalCertified idComp alias_of controls focus cont mark es mt O B β O' F F') :
    ∀ a ∈ Issued F F' \ B, a ∉ O'.live := by
  obtain ⟨hN1, _, _⟩ := hN
  obtain ⟨hbind, _, _⟩ := hN1
  obtain ⟨⟨hfront, _⟩, _, hsub⟩ := hbind
  obtain ⟨_, _, hbelow⟩ := hfront
  simp only [Uset] at hsub
  intro a ha hlive
  have hin := hsub hlive
  rw [Finset.mem_union] at hin
  have hl := hin.resolve_right (Finset.mem_sdiff.mp ha).2
  have hle := hbelow a hl
  have hge := (Finset.mem_Ico.mp (Finset.mem_sdiff.mp ha).1).1
  exact absurd hge (Nat.not_le_of_lt hle)

/-- C-T3.3 (Create bindings): in a certified transition every Create
parameter binds a member of the issued interval, and distinct Create
parameters bind distinct members (C-D2.2). -/
theorem cT3_3_create_bindings {idComp : C} {alias_of : R → Option C}
    {controls focus : R} {es : List (ResolvedEffect R C Prm)}
    {mt : R → RelMeta} {O : Observation R C} {B : Finset Entity}
    {β : Prm → Entity} {O' : Observation R C} {F F' : Entity}
    (hN : NominalCertified idComp alias_of controls focus cont mark es mt O B β O' F F') :
    (∀ q ∈ createParams es, β q ∈ Issued F F') ∧ Set.InjOn β (createParams es) := by
  obtain ⟨⟨⟨⟨_, _, hB, hinj⟩, _, _⟩, _, _⟩, _, hsub⟩ := hN
  refine ⟨fun q hq => hsub ?_, hinj⟩
  rw [hB, List.mem_toFinset]
  exact List.mem_filterMap.mpr ⟨_, hq, rfl⟩

/-- C-D3.5: with `F = M`, only `F' = F` is possible and a nonempty Create set
has no certified successor. -/
theorem certificate_at_max {F' : Entity} (hc : Certificate maxIdentity F') :
    F' = maxIdentity := by
  obtain ⟨h1, h2⟩ := hc
  exact Nat.le_antisymm h2 h1

theorem no_certificate_at_max {F' : Entity} {B : Finset Entity}
    (hc : Certificate maxIdentity F') (hB : B ⊆ Issued maxIdentity F') :
    B = ∅ := by
  rw [show F' = maxIdentity from certificate_at_max hc] at hB
  have hempty : Issued maxIdentity maxIdentity = (∅ : Finset Entity) :=
    Finset.Ico_self _
  rw [hempty] at hB
  exact Finset.subset_empty.mp hB

end Certified

/-! # Relabeling and the C-T3.4 components (C-D3.6, C-D3.7, C-D3.8) -/

section Relabeling

variable {R C Prm A P : Type} {es : List (ResolvedEffect R C Prm)}
variable {cont : R} {mark : C}


/-- C-T3.4's per-state premise: every transported live identity stays below
the fixed frontier, so each transported state is one the C-D3.4 allocator can
reach. -/
def WFTransport (p : Entity ≃ Entity) (O : Observation R C) (F : Entity) : Prop :=
  ∀ e ∈ O.live, p e < F

/-- C-T3.4 (frontier component): the transported state satisfies C-D3.4's
frontier form whenever the relabeling keeps the live set below the frontier. -/
theorem frontierAt_map {p : Entity ≃ Entity} {O : Observation R C} {F : Entity}
    (hF : FrontierAt F O) (hw : WFTransport p O F) :
    FrontierAt F (Observation.map p O) :=
  ⟨hF.1, hF.2.1, fun a ha => by
    obtain ⟨e, he, rfl⟩ := Finset.mem_image.mp ha
    exact hw e he⟩

theorem map_id_on (f : Entity → Entity) (l : List Entity)
    (h : ∀ x ∈ l, f x = x) : l.map f = l := by
  induction l with
  | nil => rfl
  | cons a rest ih =>
      show f a :: rest.map f = a :: rest
      rw [h a (List.Mem.head _), ih (fun x hx => h x (List.Mem.tail _ hx))]



theorem createVals_comp (p : Entity ≃ Entity)
    (es : List (ResolvedEffect R C Prm)) (β : Prm → Entity) :
    createVals es (p ∘ β) = (createVals es β).map p := by
  induction es with
  | nil => rfl
  | cons ef rest ih =>
      cases ef with
      | setRelation e r t | clearRelation e r | setComponent e c
      | removeComponent e c | setLocus e t | clearLocus e | destroy e =>
          show createVals rest (p ∘ β) = (createVals rest β).map p
          exact ih
      | create q =>
          show p (β q) :: createVals rest (p ∘ β) =
            p (β q) :: (createVals rest β).map p
          rw [ih]

theorem toFinset_map (l : List Entity) (f : Entity → Entity) :
    (l.map f).toFinset = l.toFinset.image f := by
  induction l with
  | nil => rfl
  | cons a rest ih =>
      simp [List.map_cons, ih]

/-- C-T3.4 (binding component): C-D2.2's binding clause transports. `B` is
fixed (a `ResultRef` names each of its members), the frontier clause holds in
the transported state, freshness of `B` is unchanged, and `pi beta` stays
injective on the `Create` parameters because `pi` is injective. -/
theorem cT3_4_bindings {O O' : Observation R C} {B : Finset Entity}
    {β : Prm → Entity} {F : Entity} (p : Entity ≃ Entity) (hB : fixes p B)
    (hN : NominalBindings es O B β O' F) (hw : WFTransport p O F) :
    NominalBindings es (Observation.map p O) B (p ∘ β)
      (Observation.map p O') F := by
  obtain ⟨⟨hfront, hfresh, hbeq, hinj⟩, hblive, hsub⟩ := hN
  refine ⟨⟨frontierAt_map hfront hw, hfresh, ?_, ?_⟩, ?_, ?_⟩
  · rw [createVals_comp, toFinset_map, ← hbeq]
    exact (image_fix p B hB).symm
  · exact fun a ha b hb hab => hinj ha hb (p.injective hab)
  · intro b hb
    exact Finset.mem_image.mpr ⟨b, hblive b hb, hB b hb⟩
  · intro a ha
    obtain ⟨e, he, rfl⟩ := Finset.mem_image.mp ha
    have h := hsub he
    rw [Uset, Finset.mem_union] at h ⊢
    cases h with
    | inl hl => exact Or.inl (Finset.mem_image.mpr ⟨e, hl, rfl⟩)
    | inr hb => exact Or.inr (by rwa [hB e hb])



/-! C-T3.4 (formula component) is the already-machine-checked C-T1.4:
`cT1_4_canonical` gives, for each participating formula at each position, that
`formulaTrue cont mark (Observation.map p O) η F (Observation.map p O).live`
agrees with `formulaTrue cont mark O η F O.live` when the environment and the formula's constants
are fixed by `p`. No merge of any kind participates here: its criterion is
open per C-D3.7. -/

/-- C-T3.4 (provenance component). A relabeling transports a planned argument
by moving `Known` values with their identity and keeping every `ResultRef`
key: provenance is identity-free. The binding store transports with the same
renaming, and a missing reference names exactly the same producer key. -/
def mapPlanArgument (p : Entity ≃ Entity) : PlanArgument P → PlanArgument P
  | .known v => .known (p v)
  | .resultRef i q => .resultRef i q

def mapBnd (p : Entity ≃ Entity) (bnd : Bnd P) : Bnd P :=
  fun i q => (bnd i q).map p

theorem resolveArg_map (p : Entity ≃ Entity) (bnd : Bnd P) (a : PlanArgument P) :
    resolveArg (mapBnd p bnd) (mapPlanArgument p a) =
      match resolveArg bnd a with
      | .value v => .value (p v)
      | .missing i q => .missing i q := by
  cases a with
  | known v => rfl
  | resultRef i q =>
      rcases h : bnd i q with _|w
      · simp [resolveArg, mapBnd, mapPlanArgument, h]
      · simp [resolveArg, mapBnd, mapPlanArgument, h]

/-- C-D3.8: a step's weight is a deterministic function of the fixed context
(its data is held by the function itself), the planned prefix, and the
planned action. -/
def WeightFn (A P : Type) : Type :=
  List (PlannedAction A P) → PlannedAction A P → Nat

def mapPlannedAction (p : Entity ≃ Entity) (act : PlannedAction A P) :
    PlannedAction A P :=
  { act with inputs := act.inputs.map (mapPlanArgument p) }

/-- C-T3.4 (resolution transport): the transported action resolved in the
transported store gives the transported tuple, and fails exactly when the
original fails. -/
theorem resolveAction_map (p : Entity ≃ Entity) (act : PlannedAction A P)
    (bnd : Bnd P) :
    resolveAction (mapPlannedAction p act) (mapBnd p bnd) =
      (resolveAction act bnd).map (List.map p) := by
  rcases h : resolveAction act bnd with _ | vs
  · obtain ⟨a, ha, i, q, hm⟩ := (cT3_1_partial act bnd).mp h
    refine (cT3_1_partial _ _).mpr ⟨mapPlanArgument p a,
      List.mem_map_of_mem ha, i, q, ?_⟩
    rw [resolveArg_map, hm]
  · rw [Option.map_some, resolveAction_eq_some]
    show List.Forall₂ _ (act.inputs.map (mapPlanArgument p)) (vs.map p)
    rw [List.forall₂_map_left_iff, List.forall₂_map_right_iff]
    refine (resolveAction_eq_some.mp h).imp fun a v hv => ?_
    rw [resolveArg_map, hv]

theorem mapArgs_id (l : List (PlanArgument P)) (p : Entity ≃ Entity)
    (h : ∀ a ∈ l, ∀ v, a = PlanArgument.known v → p v = v) :
    l.map (mapPlanArgument p) = l := by
  induction l with
  | nil => rfl
  | cons a rest ih =>
      have ha : ∀ v, a = PlanArgument.known v → p v = v := h a (List.Mem.head _)
      have hr : ∀ x ∈ rest, ∀ v, x = PlanArgument.known v → p v = v :=
        fun x hx => h x (List.Mem.tail _ hx)
      cases a with
      | known v =>
          show PlanArgument.known (p v) :: rest.map (mapPlanArgument p) =
            PlanArgument.known v :: rest
          rw [ha v rfl, ih hr]
      | resultRef i q =>
          show PlanArgument.resultRef i q :: rest.map (mapPlanArgument p) =
            PlanArgument.resultRef i q :: rest
          rw [ih hr]

/-- C-T3.4 (weight component): the relabeling leaves every argument of the
C-D3.8 callback untouched, so the deterministic `weight` returns the same
weight for the same step. `mapArgs_id` discharges the side conditions when
the relabeling fixes the `Known` values (they lie in `N`). -/
theorem cT3_4_weight (w : WeightFn A P) (pref : List (PlannedAction A P))
    (act : PlannedAction A P) (p : Entity ≃ Entity)
    (hp : pref.map (mapPlannedAction p) = pref)
    (ha : mapPlannedAction p act = act) :
    w (pref.map (mapPlannedAction p)) (mapPlannedAction p act) = w pref act := by
  rw [hp, ha]

/-- C-D3.8: an excluded step is a resolved tuple of affordance, actor, and
Entity inputs; the Entity values in the exclusion tuples belong to the query
data set `E`. -/
def Excluded (X : Finset (A × Entity × List Entity))
    (t : A × Entity × List Entity) : Prop := t ∈ X

/-- C-T3.4 (exclusion component): a relabeling fixing the exclusion set's
Entity values maps the set to itself, so every exclusion decision is
invariant. -/
theorem excluded_map_iff {X : Finset (A × Entity × List Entity)}
    (p : Entity ≃ Entity)
    (hE : ∀ t ∈ X, ∀ v ∈ t.2.1 :: t.2.2, p v = v)
    (a : A) (actor : Entity) (vs : List Entity) :
    Excluded X (a, actor, vs.map p) ↔ Excluded X (a, actor, vs) := by
  constructor
  · intro h
    have hfix : ∀ v ∈ actor :: vs.map p, p v = v := hE (a, actor, vs.map p) h
    have hmap : vs.map p = vs := by
      refine map_id_on p vs (fun v hv => ?_)
      have hin : p v ∈ vs.map p := (List.mem_map (f := (⇑p))).mpr ⟨v, hv, rfl⟩
      -- p (p v) = p v, so applying p.symm gives p v = v.
      have h2 : p (p v) = p v := hfix (p v) (List.Mem.tail _ hin)
      have h3 := congrArg p.symm h2
      rwa [Equiv.symm_apply_apply, Equiv.symm_apply_apply] at h3
    rw [← hmap]
    exact h
  · intro h
    have hfix : ∀ v ∈ actor :: vs, p v = v := hE (a, actor, vs) h
    rw [map_id_on p vs (fun v hv => hfix v (List.Mem.tail _ hv))]
    exact h

/-- C-T3.4 (projection component): the construction-based relation transports
in both directions. -/
theorem nominalProjection_map [Fintype R] [DecidableEq R] [DecidableEq C]
    {idComp : C} {alias_of : R → Option C}
    {controls focus : R} {mt : R → RelMeta} {O O' : Observation R C}
    {B : Finset Entity} {β : Prm → Entity} (p : Entity ≃ Entity)
    (hEs : FixesEffects p es) (hB : fixes p B) :
    NominalProjection idComp alias_of controls focus cont mark es mt (Observation.map p O)
        B (p ∘ β) (Observation.map p O') ↔
      NominalProjection idComp alias_of controls focus cont mark es mt O B β O' := by
  classical
  have hfn : p.symm ∘ (p ∘ β) = β := by
    funext q
    simp only [Function.comp_apply, Equiv.symm_apply_apply]
  constructor
  · rintro ⟨candM, hc⟩
    refine ⟨Candidate.map p.symm candM, ?_⟩
    have h := ofCandidate_map idComp alias_of controls focus cont mark es mt
      (Observation.map p O) B (p ∘ β) candM p.symm hEs.symm (fixes_symm p B hB)
    rw [Observation.map_symm_map, hfn, hc, Option.map_some,
      Observation.map_symm_map] at h
    exact h
  · rintro ⟨cand, hc⟩
    exact ⟨Candidate.map p cand, by
      rw [ofCandidate_map idComp alias_of controls focus cont mark es mt O B β cand p hEs hB, hc,
        Option.map_some]⟩

/-- C-T3.4 (transition component): a relabeling fixing the effect-named
identities and `B`, and keeping both the live identities and their images
below the frontier, satisfies `Nominal(pi O, pi beta, pi O')` exactly when it
satisfies `Nominal(O, beta, O')` at the same frontier `F`. -/
theorem cT3_4_transition [Fintype R] [DecidableEq R] [DecidableEq C]
    {idComp : C} {alias_of : R → Option C}
    {controls focus : R} {mt : R → RelMeta} {O O' : Observation R C}
    {B : Finset Entity} {β : Prm → Entity} {F : Entity}
    (p : Entity ≃ Entity) (hEs : FixesEffects p es) (hB : fixes p B)
    (hw : WFTransport p O F) (hw' : WFTransport p.symm (Observation.map p O) F) :
    Nominal idComp alias_of controls focus cont mark es mt (Observation.map p O) B (p ∘ β)
        (Observation.map p O') F ↔
      Nominal idComp alias_of controls focus cont mark es mt O B β O' F := by
  classical
  have hfn : p.symm ∘ (p ∘ β) = β := by
    funext q
    simp only [Function.comp_apply, Equiv.symm_apply_apply]
  have hbindF : NominalBindings es (Observation.map p O) B (p ∘ β)
      (Observation.map p O') F →
      NominalBindings es O B β O' F := by
    intro hN
    have := cT3_4_bindings p.symm (fixes_symm p B hB) hN hw'
    rw [Observation.map_symm_map, hfn, Observation.map_symm_map] at this
    exact this
  constructor
  · intro hN
    obtain ⟨hbind, hproj, hcl⟩ := hN
    exact ⟨hbindF hbind, nominalProjection_map p hEs hB |>.mp hproj,
      by
        have := cT3_4_clauses p.symm hEs.symm hcl
        rw [Observation.map_symm_map, hfn] at this
        exact this⟩
  · intro hN
    obtain ⟨hbind, hproj, hcl⟩ := hN
    exact ⟨cT3_4_bindings p hB hbind hw,
      nominalProjection_map p hEs hB |>.mpr hproj,
      cT3_4_clauses p hEs hcl⟩

/-- C-T3.4 (certified addendum): the certificate fields are numeric and fixed
by the relabeling, so the certified relation transports with Nominal. -/
theorem cT3_4_certified [Fintype R] [DecidableEq R] [DecidableEq C]
    {idComp : C} {alias_of : R → Option C}
    {controls focus : R} {mt : R → RelMeta} {O O' : Observation R C}
    {B : Finset Entity} {β : Prm → Entity} {F F' : Entity}
    (p : Entity ≃ Entity) (hEs : FixesEffects p es) (hB : fixes p B)
    (hw : WFTransport p O F) (hw' : WFTransport p.symm (Observation.map p O) F) :
    NominalCertified idComp alias_of controls focus cont mark es mt (Observation.map p O)
        B (p ∘ β) (Observation.map p O') F F' ↔
      NominalCertified idComp alias_of controls focus cont mark es mt O B β O' F F' := by
  classical
  have hIff : Nominal idComp alias_of controls focus cont mark es mt (Observation.map p O)
      B (p ∘ β) (Observation.map p O') F ↔
      Nominal idComp alias_of controls focus cont mark es mt O B β O' F :=
    cT3_4_transition p hEs hB hw hw'
  exact ⟨fun ⟨hN, hc, hB'⟩ => ⟨hIff.mp hN, hc, hB'⟩,
    fun ⟨hN, hc, hB'⟩ => ⟨hIff.mpr hN, hc, hB'⟩⟩

/-- C-T3.6 (step component): a certified step stays certified when one
bijection moves its effects, Create set, states, and binding together, at any
new frontier pair whose certificate issues the moved Create set and whose
start lies above the moved head state. A frontier is a counter that only the
certificate and the frontier form constrain. -/
theorem nominalCertified_cov [Fintype R] [DecidableEq R] [DecidableEq C]
    {idComp : C} {alias_of : R → Option C}
    {controls focus : R} {mt : R → RelMeta} {O O' : Observation R C}
    {B : Finset Entity} {β : Prm → Entity} {F F' f f' : Entity}
    (p : Entity ≃ Entity)
    (hN : NominalCertified idComp alias_of controls focus cont mark es mt O B β O' F F')
    (hfront : FrontierAt f (Observation.map p O)) (hc : Certificate f f')
    (hiss : B.image p ⊆ Issued f f') :
    NominalCertified idComp alias_of controls focus cont mark (mapEffects p es) mt
      (Observation.map p O) (B.image p) (p ∘ β) (Observation.map p O') f f' := by
  obtain ⟨⟨⟨⟨-, -, hBeq, hinj⟩, hlive, hsub⟩, ⟨cand, hcand⟩, hcl⟩, -, -⟩ := hN
  refine ⟨⟨⟨⟨hfront, certificate_freshAt_subset hc hiss, ?_, ?_⟩, ?_, ?_⟩,
    ⟨Candidate.map p cand, ?_⟩, cT3_4_clauses_cov p hcl⟩, hc, hiss⟩
  · rw [createVals_mapEffects, createVals_comp, toFinset_map, ← hBeq]
  · rw [createParams_mapEffects]
    exact fun a ha b hb hab => hinj ha hb (p.injective hab)
  · intro b hb
    obtain ⟨b0, hb0, rfl⟩ := Finset.mem_image.mp hb
    exact Finset.mem_image.mpr ⟨b0, hlive b0 hb0, rfl⟩
  · rw [Uset_cov]
    exact Finset.image_subset_image hsub
  · rw [ofCandidate_cov, hcand]
    rfl

end Relabeling


section Enumeration

variable {R C Prm : Type} [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq C]
variable {cont : R} {mark : C}
variable {idComp : C} {alias_of : R → Option C}

/--
C-D3.9: the tabulated choice record. A relation result is `None` or an
identity of the enumeration domain `U`; every component choice is Boolean over
`V`. With finite `R`, `C`, `U`, `V` there are finitely many records (C-D3.10).
-/
structure Tabulated (R C : Type) (U V : Finset Entity) where
  relTab : R → U → Option U
  compTab : C → V → Bool

namespace Tabulated

def equivProd {R C : Type} (U V : Finset Entity) :
    Tabulated R C U V ≃ (R → U → Option U) × (C → V → Bool) where
  toFun t := (t.relTab, t.compTab)
  invFun p := ⟨p.1, p.2⟩
  left_inv _ := rfl
  right_inv _ := rfl

noncomputable instance fintype {R C : Type} [Fintype R] [Fintype C]
    (U V : Finset Entity) : Fintype (Tabulated R C U V) := by
  classical
  exact Fintype.ofEquiv _ (Tabulated.equivProd U V).symm

/-- The candidate a table encodes: relation slots outside `U` are empty
(matching `Candidate.WF.outside` with `U = Uset`), and component choices
outside `V` are empty (no component pin reaches past the effect entities). -/
def ofTab {R C : Type} (U V : Finset Entity) (t : Tabulated R C U V) :
    Candidate R C where
  relStar := fun r s => if h : s ∈ U then Option.map Subtype.val (t.relTab r ⟨s, h⟩)
    else none
  compStar := fun c s => if h : s ∈ V then t.compTab c ⟨s, h⟩ else false

end Tabulated

/-- The identities the resolved effects name directly. -/
def esEntities (es : List (ResolvedEffect R C Prm)) : Finset Entity :=
  (es.map efEntities).flatten.toFinset

/-- C-D3.9's enumeration domain: relation results are drawn from `Uset O B`
and component choices from `Uset O B` joined with the effect-named entities;
the projection never reads a component choice outside this set. -/
def Vset (O : Observation R C) (B : Finset Entity)
    (es : List (ResolvedEffect R C Prm)) : Finset Entity :=
  Uset O B ∪ esEntities es

theorem mem_esEntities_of_pinsCompTrue {es : List (ResolvedEffect R C Prm)}
    {c : C} {s : Entity} (h : pinsCompTrue es c s) : s ∈ esEntities es := by
  obtain ⟨ef, hes, he⟩ := h
  subst he
  show s ∈ (es.map efEntities).flatten.toFinset
  rw [List.mem_toFinset, List.mem_flatten]
  exact ⟨efEntities (ResolvedEffect.setComponent s c),
    List.mem_map.mpr ⟨_, hes, rfl⟩, by simp [efEntities]⟩

theorem mem_esEntities_of_pinsCompFalse {es : List (ResolvedEffect R C Prm)}
    {c : C} {s : Entity} (h : pinsCompFalse es c s) : s ∈ esEntities es := by
  obtain ⟨ef, hes, he⟩ := h
  subst he
  show s ∈ (es.map efEntities).flatten.toFinset
  rw [List.mem_toFinset, List.mem_flatten]
  exact ⟨efEntities (ResolvedEffect.removeComponent s c),
    List.mem_map.mpr ⟨_, hes, rfl⟩, by simp [efEntities]⟩

/-- The record a candidate encodes: `relStar` values inside `Uset` are there
(`wf_hP`), and `Vset` covers every component read the projection makes. -/
def tabOf (es : List (ResolvedEffect R C Prm)) (O : Observation R C)
    (B : Finset Entity) (cand : Candidate R C)
    (hw : cand.WF idComp alias_of es O (Uset O B)) :
    Tabulated R C (Uset O B) (Vset O B es) where
  relTab := fun r s => match h : cand.relStar r s with
    | none => none
    | some t => some ⟨t, wf_hP cand hw h⟩
  compTab := fun c s => cand.compStar c s

theorem tabOf_relTab_eq (es : List (ResolvedEffect R C Prm)) (O : Observation R C)
    (B : Finset Entity) (cand : Candidate R C)
    (hw : cand.WF idComp alias_of es O (Uset O B)) :
    (tabOf es O B cand hw).relTab =
      fun (r : R) (s : ↥(Uset O B)) => match h : cand.relStar r s with
        | none => none
        | some t => some ⟨t, wf_hP cand hw h⟩ := rfl

theorem tabOf_compTab_eq (es : List (ResolvedEffect R C Prm)) (O : Observation R C)
    (B : Finset Entity) (cand : Candidate R C)
    (hw : cand.WF idComp alias_of es O (Uset O B)) :
    (tabOf es O B cand hw).compTab =
      fun (c : C) (s : ↥(Vset O B es)) => cand.compStar c s := rfl

theorem ofTab_relStar_apply {R C : Type} (U V : Finset Entity)
    (t : Tabulated R C U V) (r : R) (s : Entity) (h : s ∈ U) :
    (Tabulated.ofTab U V t).relStar r s =
      Option.map Subtype.val (t.relTab r ⟨s, h⟩) := dif_pos h

theorem ofTab_relStar_notin {R C : Type} (U V : Finset Entity)
    (t : Tabulated R C U V) (r : R) (s : Entity) (h : ¬s ∈ U) :
    (Tabulated.ofTab U V t).relStar r s = none := dif_neg h

theorem ofTab_compStar_apply {R C : Type} (U V : Finset Entity)
    (t : Tabulated R C U V) (c : C) (s : Entity) (h : s ∈ V) :
    (Tabulated.ofTab U V t).compStar c s = t.compTab c ⟨s, h⟩ := dif_pos h

/-- Reading a dependent match through a coercion map returns the original. -/
theorem map_val_match {U : Finset Entity} (e : Option Entity)
    (w : ∀ t, e = some t → t ∈ U) :
    Option.map Subtype.val (match h : e with
      | none => none
      | some t => some ⟨t, w t h⟩) = e := by
  cases e <;> rfl

theorem ofTab_tabOf_relStar (es : List (ResolvedEffect R C Prm))
    (O : Observation R C) (B : Finset Entity) (cand : Candidate R C)
    (hw : cand.WF idComp alias_of es O (Uset O B)) :
    ∀ r s, (Tabulated.ofTab (Uset O B) (Vset O B es) (tabOf es O B cand hw)).relStar r s =
      cand.relStar r s := by
  intro r s
  by_cases hs : s ∈ Uset O B
  · rw [ofTab_relStar_apply (Uset O B) (Vset O B es) (tabOf es O B cand hw) r s hs,
      tabOf_relTab_eq es O B cand hw]
    dsimp only []
    exact map_val_match (cand.relStar r s) (fun t h => wf_hP cand hw h)
  · rw [ofTab_relStar_notin (Uset O B) (Vset O B es) (tabOf es O B cand hw) r s hs]
    exact (hw.outside r s hs).symm

theorem ofTab_tabOf_compStar (es : List (ResolvedEffect R C Prm))
    (O : Observation R C) (B : Finset Entity) (cand : Candidate R C)
    (hw : cand.WF idComp alias_of es O (Uset O B)) (c : C) (s : Entity)
    (hs : s ∈ Vset O B es) :
    (Tabulated.ofTab (Uset O B) (Vset O B es) (tabOf es O B cand hw)).compStar c s =
      cand.compStar c s := by
  rw [ofTab_compStar_apply (Uset O B) (Vset O B es) (tabOf es O B cand hw) c s hs,
    tabOf_compTab_eq es O B cand hw]

/-- The construction reads `relStar` through `predsOf` only. -/
theorem predsOf_congr {P Q : R → Entity → Option Entity}
    (h : ∀ r s, P r s = Q r s) (U : Finset Entity) : predsOf P U = predsOf Q U := by
  funext r s
  unfold predsOf
  rw [funext (fun a => funext fun b => h a b)]

theorem closureC_congr (mt : R → RelMeta) (idComp : C)
    (es : List (ResolvedEffect R C Prm)) (O : Observation R C) (B : Finset Entity)
    (c1 c2 : Candidate R C) (hP : ∀ r s, c1.relStar r s = c2.relStar r s) :
    closureC mt idComp es O B c1 = closureC mt idComp es O B c2 := by
  show Nat.iterate (closeStep (rsOf mt) (predsOf c1.relStar (Uset O B))
        (D0Of idComp es (Uset O B))) (Uset O B).card ∅ =
      Nat.iterate (closeStep (rsOf mt) (predsOf c2.relStar (Uset O B))
        (D0Of idComp es (Uset O B))) (Uset O B).card ∅
  rw [predsOf_congr hP (Uset O B)]

theorem liveC_congr (mt : R → RelMeta) (idComp : C)
    (es : List (ResolvedEffect R C Prm)) (O : Observation R C) (B : Finset Entity)
    (c1 c2 : Candidate R C) (hP : ∀ r s, c1.relStar r s = c2.relStar r s) :
    liveC mt idComp es O B c1 = liveC mt idComp es O B c2 := by
  show live' (Uset O B) (closureC mt idComp es O B c1) =
    live' (Uset O B) (closureC mt idComp es O B c2)
  rw [closureC_congr mt idComp es O B c1 c2 hP]

theorem repairedC_congr (mt : R → RelMeta) (idComp : C)
    (es : List (ResolvedEffect R C Prm)) (O : Observation R C) (B : Finset Entity)
    (c1 c2 : Candidate R C) (hP : ∀ r s, c1.relStar r s = c2.relStar r s) :
    repairedC mt idComp es O B c1 = repairedC mt idComp es O B c2 := by
  funext r s
  show repairTarget mt c1.relStar (closureC mt idComp es O B c1)
      (liveC mt idComp es O B c1) r s =
    repairTarget mt c2.relStar (closureC mt idComp es O B c2)
      (liveC mt idComp es O B c2) r s
  rw [closureC_congr mt idComp es O B c1 c2 hP, liveC_congr mt idComp es O B c1 c2 hP]
  exact congrArg (fun P => repairTarget mt P (closureC mt idComp es O B c2)
      (liveC mt idComp es O B c2) r s) (funext fun x => funext fun y => hP x y)

theorem gCtrlC_congr (mt : R → RelMeta) (idComp : C)
    (es : List (ResolvedEffect R C Prm)) (controls : R) (O : Observation R C)
    (B : Finset Entity) (c1 c2 : Candidate R C)
    (hP : ∀ r s, c1.relStar r s = c2.relStar r s) :
    gCtrlC mt idComp es controls O B c1 = gCtrlC mt idComp es controls O B c2 := by
  classical
  have hl : liveC mt idComp es O B c1 = liveC mt idComp es O B c2 :=
    liveC_congr mt idComp es O B c1 c2 hP
  funext s
  by_cases hs : s ∈ liveC mt idComp es O B c2
  · have h1 : s ∈ liveC mt idComp es O B c1 := by rw [hl]; exact hs
    rw [gCtrlC_live mt idComp es controls O B c1 h1,
      gCtrlC_live mt idComp es controls O B c2 hs]
    exact congrFun (congrFun (repairedC_congr mt idComp es O B c1 c2 hP) controls) s
  · have h1 : s ∉ liveC mt idComp es O B c1 := by rw [hl]; exact hs
    rw [gCtrlC_dead mt idComp es controls O B c1 h1,
      gCtrlC_dead mt idComp es controls O B c2 hs]

theorem focusSlot_congr (idComp : C) (alias_of : R → Option C) (controls focus : R)
    (es : List (ResolvedEffect R C Prm)) (mt : R → RelMeta) (O : Observation R C)
    (B : Finset Entity) (c1 c2 : Candidate R C)
    (hP : ∀ r s, c1.relStar r s = c2.relStar r s) :
    focusSlot idComp alias_of controls focus es mt O B c1 =
      focusSlot idComp alias_of controls focus es mt O B c2 := by
  funext s
  classical
  have hg : gCtrlC mt idComp es controls O B c1 = gCtrlC mt idComp es controls O B c2 :=
    gCtrlC_congr mt idComp es controls O B c1 c2 hP
  show (match repairedC mt idComp es O B c1 focus s with
      | some t =>
          if t ≠ s ∧ GraphReach (gCtrlC mt idComp es controls O B c1) t s then some t
          else none
      | none => none) =
      (match repairedC mt idComp es O B c2 focus s with
      | some t =>
          if t ≠ s ∧ GraphReach (gCtrlC mt idComp es controls O B c2) t s then some t
          else none
      | none => none)
  rw [repairedC_congr mt idComp es O B c1 c2 hP]
  simp only [hg]

theorem finalRel_congr (idComp : C) (alias_of : R → Option C) (controls focus : R)
    (es : List (ResolvedEffect R C Prm)) (mt : R → RelMeta) (O : Observation R C)
    (B : Finset Entity) (c1 c2 : Candidate R C)
    (hP : ∀ r s, c1.relStar r s = c2.relStar r s) :
    finalRel idComp alias_of controls focus es mt O B c1 =
      finalRel idComp alias_of controls focus es mt O B c2 := by
  funext r s
  show (if s ∈ liveC mt idComp es O B c1 then
        if r = focus then focusSlot idComp alias_of controls focus es mt O B c1 s
        else repairedC mt idComp es O B c1 r s
      else none : Option Entity) =
      (if s ∈ liveC mt idComp es O B c2 then
        if r = focus then focusSlot idComp alias_of controls focus es mt O B c2 s
        else repairedC mt idComp es O B c2 r s
      else none : Option Entity)
  rw [liveC_congr mt idComp es O B c1 c2 hP,
    focusSlot_congr idComp alias_of controls focus es mt O B c1 c2 hP,
    repairedC_congr mt idComp es O B c1 c2 hP]

theorem compC_congr (idComp : C) (alias_of : R → Option C) (controls focus : R)
    (es : List (ResolvedEffect R C Prm)) (mt : R → RelMeta)
    (O : Observation R C) (B : Finset Entity)
    (c1 c2 : Candidate R C) (hP : ∀ r s, c1.relStar r s = c2.relStar r s)
    (hc : ∀ c s, s ∈ liveC mt idComp es O B c2 → c1.compStar c s = c2.compStar c s) :
    compC idComp alias_of c1.compStar (liveC mt idComp es O B c1)
      (finalRel idComp alias_of controls focus es mt O B c1) =
      compC idComp alias_of c2.compStar (liveC mt idComp es O B c2)
        (finalRel idComp alias_of controls focus es mt O B c2) := by
  classical
  have hfin : ∀ r s, finalRel idComp alias_of controls focus es mt O B c1 r s =
      finalRel idComp alias_of controls focus es mt O B c2 r s :=
    fun r s => congrFun (congrFun (finalRel_congr idComp alias_of controls focus
      es mt O B c1 c2 hP) r) s
  have hl : liveC mt idComp es O B c1 = liveC mt idComp es O B c2 :=
    liveC_congr mt idComp es O B c1 c2 hP
  funext c s
  rw [compC_apply, compC_apply, hl]
  by_cases hc' : c = idComp
  · rw [if_pos hc', if_pos hc']
  · rw [if_neg hc', if_neg hc']
    by_cases hf : isForwardComp alias_of c
    · rw [if_pos hf, if_pos hf]
      exact relPresent_congr (fun r => hfin r s)
    · rw [if_neg hf, if_neg hf]
      by_cases hm : s ∈ liveC mt idComp es O B c2
      · rw [if_pos hm, if_pos hm, hc c s hm]
      · rw [if_neg hm, if_neg hm]

/-- Structure equality from field equalities. -/
theorem ObservationEq {R C : Type} {O1 O2 : Observation R C}
    (h1 : O1.live = O2.live) (h2 : O1.relTarget = O2.relTarget)
    (h3 : O1.componentRead = O2.componentRead) :
    O1 = O2 := by
  obtain ⟨l1, r1, c1⟩ := O1
  obtain ⟨l2, r2, c2⟩ := O2
  have e1 : l1 = l2 := h1
  have e2 : r1 = r2 := h2
  have e3 : c1 = c2 := h3
  subst e1 e2 e3
  rfl

/-- The construction is invariant under `relStar` equality everywhere and
`compStar` agreement on the survivor set. -/
theorem projC_congr (idComp : C) (alias_of : R → Option C) (controls focus : R)
    (es : List (ResolvedEffect R C Prm)) (mt : R → RelMeta) (O : Observation R C)
    (B : Finset Entity) (c1 c2 : Candidate R C)
    (hP : ∀ r s, c1.relStar r s = c2.relStar r s)
    (hc : ∀ c s, s ∈ liveC mt idComp es O B c2 → c1.compStar c s = c2.compStar c s) :
    projC idComp alias_of controls focus es mt O B c1 =
      projC idComp alias_of controls focus es mt O B c2 := by
  exact ObservationEq (liveC_congr mt idComp es O B c1 c2 hP)
    (finalRel_congr idComp alias_of controls focus es mt O B c1 c2 hP)
    (compC_congr idComp alias_of controls focus es mt O B c1 c2 hP hc)

/-- Tabulation loses no well-formedness: pins only name effect entities, and
the frame only reads inside `Uset`. -/
theorem tabOf_wf (es : List (ResolvedEffect R C Prm)) (O : Observation R C)
    (B : Finset Entity) (cand : Candidate R C)
    (hw : cand.WF idComp alias_of es O (Uset O B)) :
    (Tabulated.ofTab (Uset O B) (Vset O B es) (tabOf es O B cand hw)).WF
      idComp alias_of es O (Uset O B) := by
  have hP := ofTab_tabOf_relStar es O B cand hw
  have hc := ofTab_tabOf_compStar es O B cand hw
  exact ⟨fun r s hs => by rw [hP r s]; exact hw.targets r s hs,
    fun r s hs => by rw [hP r s]; exact hw.outside r s hs,
    fun r s t hp => by rw [hP r s]; exact hw.setPins r s t hp,
    fun r s hp => by rw [hP r s]; exact hw.clearPins r s hp,
    fun r s hp => by rw [hP r s]; exact hw.compSetPins r s hp,
    fun r s hp => by rw [hP r s]; exact hw.compClearPins r s hp,
    fun c s hoc hpin => by
      rw [hc c (s : Entity) (Finset.mem_union_right _ (mem_esEntities_of_pinsCompTrue hpin))]
      exact hw.compTrue c s hoc hpin,
    fun c s hoc hpin => by
      rw [hc c (s : Entity) (Finset.mem_union_right _ (mem_esEntities_of_pinsCompFalse hpin))]
      exact hw.compFalse c s hoc hpin,
    fun s hs r hcond => by rw [hP r s]; exact hw.frameRel s hs r hcond,
    fun s hs c hoc hcond => by
      rw [hc c (s : Entity) (Finset.mem_union_left _ (Finset.mem_union_left B hs))]
      exact hw.frameComp s hs c hoc hcond,
    fun s hs hn r hcond => by rw [hP r s]; exact hw.newRel s hs hn r hcond,
    fun s hs hn c hoc hcond => by
      rw [hc c (s : Entity) (Finset.mem_union_left _ hs)]
      exact hw.newComp s hs hn c hoc hcond⟩

/-- Validation transfers from a candidate to the candidate of its table. -/
theorem tabOf_valid (controls focus cont : R) (mark : C) (mt : R → RelMeta)
    (es : List (ResolvedEffect R C Prm)) (O : Observation R C) (B : Finset Entity)
    (β : Prm → Entity) (cand : Candidate R C)
    (h : validC idComp alias_of controls focus cont mark es mt O B β cand) :
    validC idComp alias_of controls focus cont mark es mt O B β
      (Tabulated.ofTab (Uset O B) (Vset O B es) (tabOf es O B cand h.1)) := by
  obtain ⟨hwf, hacy, _, hcl⟩ := h
  have hP := ofTab_tabOf_relStar es O B cand hwf
  have hw' := tabOf_wf es O B cand hwf
  refine ⟨hw', ?_, ?_, ?_⟩
  · intro r hr
    rw [finalRel_congr idComp alias_of controls focus es mt O B
      (Tabulated.ofTab (Uset O B) (Vset O B es) (tabOf es O B cand hwf)) cand hP]
    exact hacy r hr
  · intro r s t ht
    exact finalRel_some (Tabulated.ofTab (Uset O B) (Vset O B es) (tabOf es O B cand hwf))
      mt hw' ht
  · rw [← projC_congr idComp alias_of controls focus es mt O B
      (Tabulated.ofTab (Uset O B) (Vset O B es) (tabOf es O B cand hwf)) cand hP
      (fun c s hs =>
        ofTab_tabOf_compStar es O B cand hwf c (s : Entity)
          (Finset.mem_union_left _ (liveC_subset mt idComp es O B cand hs)))] at hcl
    exact hcl

/--
C-D3.9's successor set for a fixed resolved effect list: the projection of
every validated table. C-T3.5 shows this set is finite, sound, and exhaustive
over the exact unreduced representation.
-/
noncomputable def succSet (idComp : C) (alias_of : R → Option C)
    (controls focus cont : R) (mark : C)
    (es : List (ResolvedEffect R C Prm)) (mt : R → RelMeta) (O : Observation R C)
    (B : Finset Entity) (β : Prm → Entity) : Set (Observation R C) :=
  Set.range fun (t : { t : Tabulated R C (Uset O B) (Vset O B es) //
      validC idComp alias_of controls focus cont mark es mt O B β
        (Tabulated.ofTab (Uset O B) (Vset O B es) t) }) =>
    projC idComp alias_of controls focus es mt O B
      (Tabulated.ofTab (Uset O B) (Vset O B es) t.1)

/-- C-D3.10: the successor choice set is finite (the schema factor `M` of the
spec's bound ranges over `es` and the query domains outside this lemma). -/
theorem succSet_finite (idComp : C) (alias_of : R → Option C)
    (controls focus cont : R) (mark : C)
    (es : List (ResolvedEffect R C Prm)) (mt : R → RelMeta) (O : Observation R C)
    (B : Finset Entity) (β : Prm → Entity) :
    Set.Finite (succSet idComp alias_of controls focus cont mark es mt O B β) := by
  have hfin : Set.Finite (Set.range
      (fun (t : Tabulated R C (Uset O B) (Vset O B es)) =>
        projC idComp alias_of controls focus es mt O B
          (Tabulated.ofTab (Uset O B) (Vset O B es) t))) :=
    Set.finite_range _
  refine hfin.subset ?_
  · intro y hy
    obtain ⟨t, rfl⟩ := hy
    exact Set.mem_range.mpr ⟨t.1, rfl⟩

/-- The enumeration C-D3.9 emits, as a concrete finite set. -/
noncomputable def enumerated (idComp : C) (alias_of : R → Option C)
    (controls focus cont : R) (mark : C)
    (es : List (ResolvedEffect R C Prm)) (mt : R → RelMeta) (O : Observation R C)
    (B : Finset Entity) (β : Prm → Entity) : Finset (Observation R C) :=
  (succSet_finite idComp alias_of controls focus cont mark es mt O B β).toFinset

theorem enumerated_mem (idComp : C) (alias_of : R → Option C)
    (controls focus cont : R) (mark : C)
    (es : List (ResolvedEffect R C Prm)) (mt : R → RelMeta) (O : Observation R C)
    (B : Finset Entity) (β : Prm → Entity) (O' : Observation R C) :
    O' ∈ enumerated idComp alias_of controls focus cont mark es mt O B β ↔
      O' ∈ succSet idComp alias_of controls focus cont mark es mt O B β :=
  Set.Finite.mem_toFinset (succSet_finite idComp alias_of controls focus cont mark es mt O B β)

/-- C-T3.5 soundness: every enumerated successor is the projection of a
validated candidate. -/
theorem cT3_5_sound (idComp : C) (alias_of : R → Option C)
    (controls focus cont : R) (mark : C)
    (es : List (ResolvedEffect R C Prm)) (mt : R → RelMeta) (O : Observation R C)
    (B : Finset Entity) (β : Prm → Entity) (O' : Observation R C)
    (h : O' ∈ succSet idComp alias_of controls focus cont mark es mt O B β) :
    ∃ cand : Candidate R C,
      validC idComp alias_of controls focus cont mark es mt O B β cand ∧
        O' = projC idComp alias_of controls focus es mt O B cand := by
  obtain ⟨t, rfl⟩ := h
  exact ⟨Tabulated.ofTab (Uset O B) (Vset O B es) t.1, t.2, rfl⟩

/-- C-T3.5 completeness: every validated candidate's projection is enumerated. -/
theorem cT3_5_complete (idComp : C) (alias_of : R → Option C)
    (controls focus cont : R) (mark : C)
    (es : List (ResolvedEffect R C Prm)) (mt : R → RelMeta) (O : Observation R C)
    (B : Finset Entity) (β : Prm → Entity) (cand : Candidate R C)
    (h : validC idComp alias_of controls focus cont mark es mt O B β cand) :
    projC idComp alias_of controls focus es mt O B cand ∈
      succSet idComp alias_of controls focus cont mark es mt O B β := by
  have key : projC idComp alias_of controls focus es mt O B cand =
      projC idComp alias_of controls focus es mt O B
        (Tabulated.ofTab (Uset O B) (Vset O B es) (tabOf es O B cand h.1)) :=
    (projC_congr idComp alias_of controls focus es mt O B
      (Tabulated.ofTab (Uset O B) (Vset O B es) (tabOf es O B cand h.1)) cand
      (ofTab_tabOf_relStar es O B cand h.1)
      (fun c s hs =>
        ofTab_tabOf_compStar es O B cand h.1 c (s : Entity)
          (Finset.mem_union_left _ (liveC_subset mt idComp es O B cand hs)))).symm
  rw [key]
  exact Set.mem_range.mpr
    ⟨⟨tabOf es O B cand h.1,
      tabOf_valid controls focus cont mark mt es O B β cand h⟩, rfl⟩

end Enumeration

end L0

/-
  The Layer 0 language, binding semantics, and evaluation, formalizing
  C-D1.2, C-D1.4, C-D1.5 (with both domain policies as a domain parameter) and
  proving the evaluation theorems C-T1.1 through C-T1.5 of
  `docs/proofs/affordance-planning/01-evaluation-proof.md`.

  A disagreement between these definitions and the specification is a bug in
  this file; the specification is ground truth.

  - C-T1.1 `cT1_1` (unique resolution)
  - C-T1.2 `cT1_2` (substitution preserves meaning)
  - C-T1.3 `cT1_3` (evaluation agrees with the semantics; termination is
    discharged by the kernel's structural check of `evaluate`)
  - C-T1.4 `cT1_4`, `cT1_4_canonical` (renaming invariance)
  - C-T1.5 `cT1_5_sat_mono`, `cT1_5_domain_mono`,
    `cT1_5_knowledge_implies_canonical`, `cT1_5_locals_perm`,
    `cT1_5_atoms_perm`, `cT1_5_rename`
-/
import L0.Observation

/-! # The Layer 0 language and evaluation (Section 1) -/

namespace L0

section Language

variable {R C P L : Type}

/-- Terms of C-D1.2. `Result` occurs in effect scope only; the resolver is
total because validation (C-D1.6) admits a formula only under a matching
environment, so every free term it reads is bound. -/
inductive Term (P L : Type) where
  | actor
  | input (p : P)
  | result (p : P)
  | local (x : L)
  | constant (i : Entity)

/-- The binding map `eta` of C-D1.5 for a matching environment. -/
structure Env (P : Type) where
  actor : Entity
  inputVal : P → Entity
  resultVal : P → Entity

/-- Term resolution. -/
def resolve (t : Term P L) (η : Env P) (ρ : L → Entity) : Entity :=
  match t with
  | .actor => η.actor
  | .input p => η.inputVal p
  | .result p => η.resultVal p
  | .local x => ρ x
  | .constant i => i

/-- The nine atomic predicates of C-D1.4. -/
inductive Atom (P L R C : Type) where
  | relIs (e : Term P L) (r : R) (t : Term P L)
  | relUnset (e : Term P L) (r : R)
  | relIsNot (e : Term P L) (r : R) (t : Term P L)
  | component (e : Term P L) (c : C) (b : Bool)
  | locIs (e t : Term P L)
  | locUnset (e : Term P L)
  | locIsNot (e t : Term P L)
  | existsE (e : Term P L) (b : Bool)
  | distinct (u v : Term P L)

/-- The terms read by an atom. -/
def Atom.terms : Atom P L R C → List (Term P L)
  | .relIs e _ t => [e, t]
  | .relUnset e _ => [e]
  | .relIsNot e _ t => [e, t]
  | .component e _ _ => [e]
  | .locIs e t => [e, t]
  | .locUnset e => [e]
  | .locIsNot e t => [e, t]
  | .existsE e _ => [e]
  | .distinct u v => [u, v]

/-- Atomic truth, exactly the table of C-D1.4 with the derived reads of
C-D1.3; `cont` and `mark` are the native containment relation and locus marker
the `Loc` read follows and tests. -/
def atomTrue (cont : R) (mark : C) (O : Observation R C) (η : Env P) (ρ : L → Entity) :
    Atom P L R C → Prop
  | .relIs e r t => O.relTarget r (resolve e η ρ) = some (resolve t η ρ)
  | .relUnset e r => O.relTarget r (resolve e η ρ) = none
  | .relIsNot e r t => O.relTarget r (resolve e η ρ) ≠ some (resolve t η ρ)
  | .component e c b => O.componentRead c (resolve e η ρ) = b
  | .locIs e t => O.locus cont mark (resolve e η ρ) = some (resolve t η ρ)
  | .locUnset e => O.locus cont mark (resolve e η ρ) = none
  | .locIsNot e t => O.locus cont mark (resolve e η ρ) ≠ some (resolve t η ρ)
  | .existsE e b => decide (resolve e η ρ ∈ O.live) = b
  | .distinct u v => resolve u η ρ ≠ resolve v η ρ

instance (cont : R) (mark : C) (O : Observation R C) (η : Env P) (ρ : L → Entity) :
    DecidablePred (atomTrue cont mark O η ρ) := by
  intro a
  cases a
  all_goals unfold atomTrue; infer_instance

/-- A formula is `exists locals . conjunct atoms` (C-D1.2). The domain `D` of
C-D1.5 is a parameter of interpretation, one value per formula (canonical `L`,
or `L ∩ K` under a knowledge-scoped policy). -/
structure Formula (P L R C : Type) where
  locals : List L
  atoms : List (Atom P L R C)

/-- Formula truth of C-D1.5: a satisfying assignment over the domain, one
shared domain for all locals. An unused local still requires a witness; with
no locals and no atoms the formula is true; a declared local over an empty
domain makes it false. -/
def formulaTrue (cont : R) (mark : C) (O : Observation R C) (η : Env P)
    (F : Formula P L R C)
    (D : Finset Entity) : Prop :=
  ∃ ρ, (∀ x ∈ F.locals, ρ x ∈ D) ∧ ∀ a ∈ F.atoms, atomTrue cont mark O η ρ a

/-- Validation's local-scope check (C-D1.6): every local read by an atom is a
declared local of the formula. -/
def Formula.WellScoped (F : Formula P L R C) : Prop :=
  ∀ a ∈ F.atoms, ∀ t ∈ a.terms, ∀ x, t = .local x → x ∈ F.locals

/-- The terms read anywhere in a formula. -/
def Formula.terms (F : Formula P L R C) : List (Term P L) :=
  F.atoms.flatMap Atom.terms

end Language

/-! ## Congruence lemmas -/

section Congruence

variable {R C P L : Type} {cont : R} {mark : C} {O : Observation R C} {η₁ η₂ : Env P}
  {a : Atom P L R C} {ρ₁ ρ₂ : L → Entity}

/-- Atomic truth depends on the environment and assignment only through the
resolution of the terms the atom reads. -/
theorem atomTrue_congr (h : ∀ t ∈ a.terms, resolve t η₁ ρ₁ = resolve t η₂ ρ₂) :
    atomTrue cont mark O η₁ ρ₁ a ↔ atomTrue cont mark O η₂ ρ₂ a := by
  cases a with
  | relIs e r t =>
      simp [atomTrue, h e (by simp [Atom.terms]), h t (by simp [Atom.terms])]
  | relUnset e r => simp [atomTrue, h e (by simp [Atom.terms])]
  | relIsNot e r t =>
      simp [atomTrue, h e (by simp [Atom.terms]), h t (by simp [Atom.terms])]
  | component e c b => simp [atomTrue, h e (by simp [Atom.terms])]
  | locIs e t => simp [atomTrue, h e (by simp [Atom.terms]), h t (by simp [Atom.terms])]
  | locUnset e => simp [atomTrue, h e (by simp [Atom.terms])]
  | locIsNot e t =>
      simp [atomTrue, h e (by simp [Atom.terms]), h t (by simp [Atom.terms])]
  | existsE e b => simp [atomTrue, h e (by simp [Atom.terms])]
  | distinct u v => simp [atomTrue, h u (by simp [Atom.terms]), h v (by simp [Atom.terms])]

end Congruence

/-! ## C-T1.1 Unique resolution -/

/-- C-T1.1: every term, under a matching environment and local assignment,
resolves to exactly one Entity value. Validation (C-D1.6) admits exactly the
formulas whose free terms the environment binds; resolution itself is a total
function, which is the formal content of determinacy here. -/
theorem cT1_1 (t : Term P L) (η : Env P) (ρ : L → Entity) :
    ∃! v, resolve t η ρ = v := ⟨_, rfl, fun _ h => h.symm⟩

/-- C-T1.1 (completion independence): truth reads the environment only at the
formula's free terms, so environments agreeing there give the same truth. The
total `Env` completing the specification's partial binding map does not
change any formula's truth. -/
theorem cT1_1_complete {R C : Type} {cont : R} {mark : C} {O : Observation R C}
    {F : Formula P L R C}
    {η₁ η₂ : Env P} (D : Finset Entity)
    (h : ∀ a ∈ F.atoms, ∀ t ∈ a.terms, ∀ ρ : L → Entity,
      resolve t η₁ ρ = resolve t η₂ ρ) :
    formulaTrue cont mark O η₁ F D ↔ formulaTrue cont mark O η₂ F D := by
  constructor
  · rintro ⟨ρ, hD, ha⟩
    exact ⟨ρ, hD, fun a hm => (atomTrue_congr fun t ht => h a hm t ht ρ).mp (ha a hm)⟩
  · rintro ⟨ρ, hD, ha⟩
    exact ⟨ρ, hD, fun a hm => (atomTrue_congr fun t ht => h a hm t ht ρ).mpr (ha a hm)⟩

/-! ## C-T1.2 Substitution preserves meaning -/

section Substitution

variable {R C P L : Type} {cont : R} {mark : C} {O : Observation R C} {η : Env P}
  {a : Atom P L R C}

/-- Replace the terms of an atom by their images under `σ`. -/
def Atom.reterms (σ : Term P L → Term P L) : Atom P L R C → Atom P L R C
  | .relIs e r t => .relIs (σ e) r (σ t)
  | .relUnset e r => .relUnset (σ e) r
  | .relIsNot e r t => .relIsNot (σ e) r (σ t)
  | .component e c b => .component (σ e) c b
  | .locIs e t => .locIs (σ e) (σ t)
  | .locUnset e => .locUnset (σ e)
  | .locIsNot e t => .locIsNot (σ e) (σ t)
  | .existsE e b => .existsE (σ e) b
  | .distinct u v => .distinct (σ u) (σ v)

/-- Replace the terms of a formula's atoms by their images under `σ`; locals
and their declarations are untouched, so no bound local is replaced or
captured. -/
def Formula.reterms (σ : Term P L → Term P L) (F : Formula P L R C) :
    Formula P L R C :=
  { F with atoms := F.atoms.map (Atom.reterms σ) }

/-- Truth of a retermined atom: if each replaced term resolves to the value of
its original, truth is unchanged. -/
theorem atomTrue_reterms (σ : Term P L → Term P L) (ρ : L → Entity)
    (h : ∀ t ∈ a.terms, resolve (σ t) η ρ = resolve t η ρ) :
    atomTrue cont mark O η ρ (a.reterms σ) ↔ atomTrue cont mark O η ρ a := by
  cases a with
  | relIs e r t =>
      simp [atomTrue, Atom.reterms, h e (by simp [Atom.terms]), h t (by simp [Atom.terms])]
  | relUnset e r => simp [atomTrue, Atom.reterms, h e (by simp [Atom.terms])]
  | relIsNot e r t =>
      simp [atomTrue, Atom.reterms, h e (by simp [Atom.terms]), h t (by simp [Atom.terms])]
  | component e c b => simp [atomTrue, Atom.reterms, h e (by simp [Atom.terms])]
  | locIs e t =>
      simp [atomTrue, Atom.reterms, h e (by simp [Atom.terms]), h t (by simp [Atom.terms])]
  | locUnset e => simp [atomTrue, Atom.reterms, h e (by simp [Atom.terms])]
  | locIsNot e t =>
      simp [atomTrue, Atom.reterms, h e (by simp [Atom.terms]), h t (by simp [Atom.terms])]
  | existsE e b => simp [atomTrue, Atom.reterms, h e (by simp [Atom.terms])]
  | distinct u v =>
      simp [atomTrue, Atom.reterms, h u (by simp [Atom.terms]), h v (by simp [Atom.terms])]

/-- C-T1.2: replacing selected terms with terms of equal resolved value (in
particular, constants equal to their values in `eta`) leaves formula truth
unchanged in the same observation and domain. -/
theorem cT1_2 (σ : Term P L → Term P L) (F : Formula P L R C) (D : Finset Entity)
    (hval : ∀ t ∈ F.terms, ∀ ρ, resolve (σ t) η ρ = resolve t η ρ) :
    formulaTrue cont mark O η (F.reterms σ) D ↔ formulaTrue cont mark O η F D := by
  refine ⟨?_, ?_⟩
  · rintro ⟨ρ, hl, ha⟩
    refine ⟨ρ, hl, ?_⟩
    intro a' ha'
    have hm : a'.reterms σ ∈ (F.reterms σ).atoms := List.mem_map.mpr ⟨a', ha', rfl⟩
    refine (atomTrue_reterms σ ρ (fun t ht => hval t ?_ ρ)).mp (ha _ hm)
    rw [Formula.terms]
    exact List.mem_flatMap.mpr ⟨_, ha', ht⟩
  · rintro ⟨ρ, hl, ha⟩
    refine ⟨ρ, hl, ?_⟩
    intro a' ha'
    obtain ⟨a, ha0, rfl⟩ := List.mem_map.mp ha'
    refine (atomTrue_reterms σ ρ (fun t ht => hval t ?_ ρ)).mpr (ha a ha0)
    rw [Formula.terms]
    exact List.mem_flatMap.mpr ⟨_, ha0, ht⟩

end Substitution

/-! ## C-T1.3 Evaluation terminates and agrees with the semantics -/

section Evaluation

variable {R C P L : Type} [DecidableEq L] (cont : R) (mark : C) (O : Observation R C)
  (η : Env P)

/-- The relation computed by the `visit` procedure of C-T1.3. -/
inductive EvalRec (D : Finset Entity) : List L → (L → Entity) →
    List (Atom P L R C) → Prop
  | done {ρ as} (h : ∀ a ∈ as, atomTrue cont mark O η ρ a) : EvalRec D [] ρ as
  | step {x xs ρ as v} (hv : v ∈ D) (h : EvalRec D xs (Function.update ρ x v) as) :
      EvalRec D (x :: xs) ρ as

/-- The `visit` procedure of C-T1.3 itself, over a finite domain. Structural
recursion on the local list: totality, checked by the kernel, is the
termination half of C-T1.3. -/
def evaluate (D : Finset Entity) (as : List (Atom P L R C)) :
    List L → (L → Entity) → Bool
  | [], ρ => decide (∀ a ∈ as, atomTrue cont mark O η ρ a)
  | x :: xs, ρ => decide (∃ v ∈ D, evaluate D as xs (Function.update ρ x v) = true)

/-- The procedure returns true exactly where the relation holds. -/
theorem evaluate_eq_true (D : Finset Entity) (as : List (Atom P L R C)) :
    ∀ l ρ, evaluate cont mark O η D as l ρ = true ↔ EvalRec cont mark O η D l ρ as := by
  intro l
  induction l with
  | nil =>
      intro ρ
      show (decide (∀ a ∈ as, atomTrue cont mark O η ρ a) = true) ↔ EvalRec cont mark O η D [] ρ as
      rw [decide_eq_true_iff]
      exact ⟨fun h => .done h, fun h => by cases h; assumption⟩
  | cons x xs ih =>
      intro ρ
      show (decide (∃ v ∈ D, evaluate cont mark O η D as xs (Function.update ρ x v) = true) =
          true) ↔ EvalRec cont mark O η D (x :: xs) ρ as
      rw [decide_eq_true_iff]
      constructor
      · rintro ⟨v, hv, h⟩
        exact .step hv (ih _ |>.mp h)
      · rintro h
        cases h with
        | step hv hrec => exact ⟨_, hv, ih _ |>.mpr hrec⟩

/-- The assignment extending `σ` over the locals by successive updates. -/
def assign (ρ₀ : L → Entity) (l : List L) (σ : L → Entity) : L → Entity :=
  l.foldl (fun ρ x => Function.update ρ x (σ x)) ρ₀

/-- The fold agrees with `σ` at every declared local. -/
theorem assign_agree (l : List L) (σ : L → Entity) :
    ∀ (start : L → Entity) (x : L), x ∈ l →
      l.foldl (fun ρ y => Function.update ρ y (σ y)) start x = σ x := by
  induction l with
  | nil => intro start x hx; exact absurd hx (by simp)
  | cons a as ih =>
      have key : ∀ (l : List L) (s : L → Entity), s a = σ a →
          l.foldl (fun ρ y => Function.update ρ y (σ y)) s a = σ a := by
        intro l
        induction l with
        | nil => intro s hs; exact hs
        | cons b bs ihb =>
            intro s hs
            rw [List.foldl_cons]
            refine ihb _ ?_
            show Function.update s b (σ b) a = σ a
            by_cases hab : b = a
            · subst hab
              simp [Function.update]
            · rw [Function.update_of_ne (fun h => hab h.symm) (σ b) s]
              exact hs
      intro start x hx
      rw [List.foldl_cons]
      cases hx with
      | head _ =>
          exact key as (Function.update start a (σ a)) (by simp [Function.update])
      | tail _ hx => exact ih _ _ hx

/-- Forward half of C-T1.3: a run of the procedure yields a satisfying
assignment over the domain, agreeing with the base assignment elsewhere. -/
theorem evalRec_forward {D : Finset Entity} {as : List (Atom P L R C)} :
    ∀ (l : List L), l.Nodup → ∀ (ρ₀ : L → Entity), EvalRec cont mark O η D l ρ₀ as →
      ∃ ρ, (∀ x ∈ l, ρ x ∈ D) ∧ (∀ x, x ∉ l → ρ x = ρ₀ x) ∧
        ∀ a ∈ as, atomTrue cont mark O η ρ a := by
  intro l
  induction l with
  | nil =>
      intro _ ρ₀ h
      cases h with
      | done h => exact ⟨ρ₀, by simp, fun _ _ => rfl, h⟩
  | cons x xs ih =>
      intro hnd ρ₀ h
      cases hnd with
      | cons hd hndtl =>
          cases h with
          | step hv hrec =>
              obtain ⟨ρ, hD, hout, ha⟩ := ih hndtl _ hrec
              refine ⟨ρ, ?_, ?_, ha⟩
              · intro y hy
                cases hy with
                | head =>
                    have hxn : x ∉ xs := fun hbx => hd x hbx rfl
                    rw [hout x hxn]
                    simp [Function.update]
                    exact hv
                | tail _ hy => exact hD y hy
              · intro y hy
                have hyxs : y ∉ xs := fun h => hy (List.mem_cons_of_mem x h)
                have hynx : y ≠ x := fun hh => by
                  subst hh
                  exact hy (by simp)
                rw [hout y hyxs]
                simp [Function.update, hynx]

/-- Backward half of C-T1.3: a satisfying assignment drives the procedure to
true. -/
theorem evalRec_backward {D : Finset Entity} {as : List (Atom P L R C)}
    {σ : L → Entity} :
    ∀ (l : List L) (ρ₀ : L → Entity),
      (∀ a ∈ as, ∀ t ∈ a.terms, ∀ x, t = .local x → x ∈ l) →
      (∀ x ∈ l, σ x ∈ D) → (∀ a ∈ as, atomTrue cont mark O η (assign ρ₀ l σ) a) →
      EvalRec cont mark O η D l ρ₀ as := by
  have key : ∀ (l : List L) (ρ₀ : L → Entity),
      (∀ x ∈ l, σ x ∈ D) → (∀ a ∈ as, atomTrue cont mark O η (assign ρ₀ l σ) a) →
      EvalRec cont mark O η D l ρ₀ as := by
    intro l
    induction l with
    | nil => intro ρ₀ _ h; exact .done h
    | cons x xs ih =>
        intro ρ₀ hv hatoms
        refine .step (hv x (by simp)) ?_
        refine ih (Function.update ρ₀ x (σ x)) ?_ ?_
        · intro y hy
          exact hv y (List.mem_cons_of_mem x hy)
        · have hfold : assign ρ₀ (x :: xs) σ =
            assign (Function.update ρ₀ x (σ x)) xs σ := by
            unfold assign
            rw [List.foldl_cons]
          rw [← hfold]
          exact hatoms
  intro l ρ₀ _ hv hat
  exact key l ρ₀ hv hat

/-- C-T1.3: the evaluation procedure returns true exactly when the formula is
true under the semantics of C-D1.5. Termination is discharged by the
structural recursion checking `evaluate`. Validation supplies `Nodup` (unique
local declarations) and `WellScoped` (local scope) independently of this
procedure. -/
theorem cT1_3 {F : Formula P L R C} (hnd : F.locals.Nodup) (hsc : F.WellScoped)
    (D : Finset Entity) (ρ₀ : L → Entity) :
    evaluate cont mark O η D F.atoms F.locals ρ₀ = true ↔ formulaTrue cont mark O η F D := by
  rw [evaluate_eq_true]
  constructor
  · intro h
    obtain ⟨ρ, hD, _, ha⟩ := evalRec_forward cont mark O η (as := F.atoms) F.locals hnd ρ₀ h
    exact ⟨ρ, hD, ha⟩
  · intro h
    obtain ⟨σ, hD, ha⟩ := h
    refine evalRec_backward cont mark O η (as := F.atoms) F.locals ρ₀ hsc hD ?_
    intro a hat
    refine (atomTrue_congr ?_).mp (ha a hat)
    intro t ht
    cases t with
    | actor => rfl
    | input _ => rfl
    | result _ => rfl
    | «local» x =>
        exact (assign_agree F.locals σ ρ₀ x (hsc a hat (Term.local x) ht x rfl)).symm
    | constant _ => rfl

end Evaluation

/-! ### The counted evaluator (D4.5)

C-T1.3's procedure with the work D4.5 charges: one unit per local witness
attempt, and one unit per atom evaluation plus one per observation read the
atom makes. The outcome is `evaluate`'s own, so `cT1_3` applies to it as it
stands. -/

section Counted

variable {R C P L : Type}

/-- Charged checks run in order up to the first false one, as `List.all`
stops: the summed work of the checks run, and their conjunction. -/
def allC : List (Nat × Bool) → Nat × Bool
  | [] => (0, true)
  | s :: ss => if s.2 then (s.1 + (allC ss).1, (allC ss).2) else (s.1, false)

/-- Charged checks run in order up to the first true one, as `List.any`
stops: the summed work of the checks run, and their disjunction. -/
def anyC : List (Nat × Bool) → Nat × Bool
  | [] => (0, false)
  | s :: ss => if s.2 then (s.1, true) else (s.1 + (anyC ss).1, (anyC ss).2)

theorem allC_snd : ∀ l : List (Nat × Bool), (allC l).2 = l.all (·.2)
  | [] => rfl
  | s :: ss => by
      rcases s with ⟨w, _ | _⟩ <;> simp [allC, allC_snd ss]

theorem anyC_snd : ∀ l : List (Nat × Bool), (anyC l).2 = l.any (·.2)
  | [] => rfl
  | s :: ss => by
      rcases s with ⟨w, _ | _⟩ <;> simp [anyC, anyC_snd ss]

/-- The observation reads of the locus lookup `locusAt fuel e`: one container
read per visited identity and one marker read per container it finds. -/
def Observation.locusReads (O : Observation R C) (cont : R) (mark : C) :
    Nat → Entity → Nat
  | 0, _ => 0
  | fuel + 1, e =>
      match O.containerOf cont e with
      | none => 1
      | some c => if O.componentRead mark c then 2 else 2 + O.locusReads cont mark fuel c

/-- The observation reads one atom makes: one relation, component, or
liveness slot, the locus lookup's reads, and none for `Distinct`. -/
def atomReads (cont : R) (mark : C) (O : Observation R C) (η : Env P) (ρ : L → Entity) :
    Atom P L R C → Nat
  | .relIs _ _ _ | .relUnset _ _ | .relIsNot _ _ _ | .component _ _ _
  | .existsE _ _ => 1
  | .locIs e _ | .locUnset e | .locIsNot e _ => O.locusReads cont mark O.live.card (resolve e η ρ)
  | .distinct _ _ => 0

variable [DecidableEq L] (cont : R) (mark : C) (O : Observation R C) (η : Env P)

/-- The D4.5 work of `evaluate` over the domain in increasing order: each
witness attempt is one unit plus the work below it, the attempts stop at the
first success `evaluate` finds, and the atoms are evaluated in order up to the
first false one, each charging one unit plus its reads (`atomReads`). -/
def evaluateWork (D : Finset Entity) (as : List (Atom P L R C)) :
    List L → (L → Entity) → Nat
  | [], ρ => (allC (as.map fun a =>
      (1 + atomReads cont mark O η ρ a, decide (atomTrue cont mark O η ρ a)))).1
  | x :: xs, ρ => (anyC ((D.sort (· ≤ ·)).map fun v =>
      (1 + evaluateWork D as xs (Function.update ρ x v),
        evaluate cont mark O η D as xs (Function.update ρ x v)))).1

/-- C-T1.3's evaluation with its D4.5 work: the work `evaluateWork` charges,
and `evaluate`'s outcome. -/
def evaluateC (D : Finset Entity) (as : List (Atom P L R C)) (l : List L)
    (ρ : L → Entity) : Nat × Bool :=
  (evaluateWork cont mark O η D as l ρ, evaluate cont mark O η D as l ρ)

end Counted

/-! ## C-T1.4 Renaming invariance -/

section Renaming

variable {R C P L : Type} {cont : R} {mark : C} {O : Observation R C} {η : Env P}
  {p : Entity ≃ Entity} {a : Atom P L R C} {ρ' σ : L → Entity}

/-- The bijection fixes every value the environment resolves a free term to. -/
def Env.fixedBy (p : Entity ≃ Entity) (η : Env P) : Prop :=
  p η.actor = η.actor ∧ (∀ q, p (η.inputVal q) = η.inputVal q) ∧
    (∀ q, p (η.resultVal q) = η.resultVal q)

/-- The bijection fixes every `Constant` identity occurring in the formula
(C-T1.4 pins these explicitly; a moved constant would change formula truth). -/
def Formula.constsFixed (p : Entity ≃ Entity) (F : Formula P L R C) : Prop :=
  ∀ a ∈ F.atoms, ∀ t ∈ a.terms, ∀ i, t = .constant i → p i = i

/-- The bijection fixes the value of a free term or constant; a local ranges
over the domain and is not fixed. -/
def Term.fixedBy (p : Entity ≃ Entity) (η : Env P) : Term P L → Prop
  | .actor => p η.actor = η.actor
  | .input q => p (η.inputVal q) = η.inputVal q
  | .result q => p (η.resultVal q) = η.resultVal q
  | .local _ => True
  | .constant i => p i = i

/-- C-T1.4's premise: the bijection fixes the value of every free term and
every `Constant` occurring in the formula. Bindings the formula never reads
may move. -/
def Formula.freeFixed (p : Entity ≃ Entity) (η : Env P)
    (F : Formula P L R C) : Prop :=
  ∀ a ∈ F.atoms, ∀ t ∈ a.terms, t.fixedBy p η

/-- Fixing the whole environment and the formula's constants fixes its free
terms. -/
theorem Formula.freeFixed_of {F : Formula P L R C} (henv : η.fixedBy p)
    (hconst : F.constsFixed p) : F.freeFixed p η := by
  intro a ha t ht
  match t with
  | .actor => exact henv.1
  | .input q => exact henv.2.1 q
  | .result q => exact henv.2.2 q
  | .local _ => trivial
  | .constant i => exact hconst a ha _ ht i rfl

/-- Resolution is covariant under a renaming that fixes the term. -/
theorem resolve_cov {t : Term P L} (hfix : t.fixedBy p η) (σ : L → Entity) :
    resolve t η (p ∘ σ) = p (resolve t η σ) := by
  match t with
  | .actor => exact hfix.symm
  | .input _ => exact hfix.symm
  | .result _ => exact hfix.symm
  | .local _ => rfl
  | .constant _ => exact hfix.symm

/-- Transported liveliness. -/
theorem mem_map_live (p : Entity ≃ Entity) (O : Observation R C) (a) :
    (p a ∈ (O.map p).live) ↔ a ∈ O.live := by
  show (p a ∈ O.live.image p) ↔ _
  rw [Finset.mem_image]
  exact ⟨fun ⟨w, hw, hpe⟩ => (p.injective hpe) ▸ hw, fun h => ⟨_, h, rfl⟩⟩

/-- Each atomic read is covariant under transport, so atom truth is. The
transported side may read its terms under its own environment `η'`. -/
theorem atomTrue_map_env {η' : Env P}
    (hfix : ∀ t ∈ a.terms, resolve t η' ρ' = p (resolve t η σ)) :
    atomTrue cont mark (O.map p) η' ρ' a ↔ atomTrue cont mark O η σ a := by
  have hp := p.injective
  cases a with
  | relIs e r t =>
      rw [atomTrue, atomTrue, hfix e (by simp [Atom.terms]), hfix t (by simp [Atom.terms]),
        Observation.relation_map]
      rcases O.relTarget r (resolve e η σ) with _|w
      · simp
      · exact ⟨fun h => congrArg some (hp (Option.some_inj.mp h)),
          fun h => congrArg (fun x => some (p x)) (Option.some_inj.mp h)⟩
  | relUnset e r =>
      rw [atomTrue, atomTrue, hfix e (by simp [Atom.terms]), Observation.relation_map]
      rcases O.relTarget r (resolve e η σ) with _|w
      · simp
      · simp [Option.map]
  | relIsNot e r t =>
      rw [atomTrue, atomTrue, hfix e (by simp [Atom.terms]), hfix t (by simp [Atom.terms]),
        Observation.relation_map]
      rcases O.relTarget r (resolve e η σ) with _|w
      · simp
      · exact ⟨fun h h' => h (by rw [h']; simp),
          fun h hne => h (congrArg some (hp (Option.some_inj.mp hne)))⟩
  | component e c b =>
      rw [atomTrue, atomTrue, hfix e (by simp [Atom.terms]), Observation.component_map]
  | locIs e t =>
      rw [atomTrue, atomTrue, hfix e (by simp [Atom.terms]), hfix t (by simp [Atom.terms]),
        Observation.locus_map]
      rcases O.locus cont mark (resolve e η σ) with _|w
      · simp
      · exact ⟨fun h => congrArg some (hp (Option.some_inj.mp h)),
          fun h => congrArg (fun x => some (p x)) (Option.some_inj.mp h)⟩
  | locUnset e =>
      rw [atomTrue, atomTrue, hfix e (by simp [Atom.terms]), Observation.locus_map]
      rcases O.locus cont mark (resolve e η σ) with _|w
      · simp
      · simp [Option.map]
  | locIsNot e t =>
      rw [atomTrue, atomTrue, hfix e (by simp [Atom.terms]), hfix t (by simp [Atom.terms]),
        Observation.locus_map]
      rcases O.locus cont mark (resolve e η σ) with _|w
      · simp
      · exact ⟨fun h h' => h (by rw [h']; simp),
          fun h hne => h (congrArg some (hp (Option.some_inj.mp hne)))⟩
  | existsE e b =>
      cases b
      · rw [atomTrue, atomTrue, hfix e (by simp [Atom.terms]),
          decide_eq_false_iff_not, decide_eq_false_iff_not, mem_map_live]
      · rw [atomTrue, atomTrue, hfix e (by simp [Atom.terms]),
          decide_eq_true_iff, decide_eq_true_iff, mem_map_live]
  | distinct u v =>
      rw [atomTrue, atomTrue, hfix u (by simp [Atom.terms]), hfix v (by simp [Atom.terms])]
      exact ⟨fun h huv => h (congrArg p huv), fun h hpe => h (hp hpe)⟩

theorem atomTrue_map (hfix : ∀ t ∈ a.terms, resolve t η ρ' = p (resolve t η σ)) :
    atomTrue cont mark (O.map p) η ρ' a ↔ atomTrue cont mark O η σ a :=
  atomTrue_map_env hfix

/-- C-T1.4: renaming invariance. `O.map p` is exactly the observation `O'` of
the statement (`L' = p(L)`, covariant relation and component reads, covariant
derived locus). The domain `D` ranges over either policy's value for the
formula, so this covers the canonical domain (transported as `p(L)`, which is
`(O.map p).live`, see `cT1_4_canonical`) and a knowledge-scoped domain
(`D = L ∩ K`, transported as `p(L) ∩ p(K)`). -/
theorem cT1_4 (p : Entity ≃ Entity) (F : Formula P L R C) (D : Finset Entity)
    (hfree : F.freeFixed p η) :
    formulaTrue cont mark (O.map p) η F (D.image p) ↔ formulaTrue cont mark O η F D := by
  constructor
  · rintro ⟨ρ', hD, ha⟩
    refine ⟨fun x => p.symm (ρ' x), ?_, ?_⟩
    · intro x hx
      obtain ⟨d, hd, hpe⟩ := Finset.mem_image.mp (hD x hx)
      show p.symm (ρ' x) ∈ D
      rw [← hpe, Equiv.symm_apply_apply]
      exact hd
    · intro a ha'
      have hfix : ∀ t ∈ a.terms,
          resolve t η ρ' = p (resolve t η fun x => p.symm (ρ' x)) := by
        intro t ht
        have h := hfree a ha' t ht
        match t with
        | .actor => exact h.symm
        | .input _ => exact h.symm
        | .result _ => exact h.symm
        | .local _ => exact (Equiv.apply_symm_apply p _).symm
        | .constant _ => exact h.symm
      rw [← atomTrue_map hfix]
      exact ha a ha'
  · rintro ⟨σ, hD, ha⟩
    refine ⟨fun x => p (σ x), ?_, ?_⟩
    · intro x hx
      exact Finset.mem_image.mpr ⟨σ x, hD x hx, rfl⟩
    · intro a ha'
      show atomTrue cont mark (Observation.map p O) η (⇑p ∘ σ) a
      rw [atomTrue_map (σ := σ) (fun t ht => resolve_cov (hfree a ha' t ht) σ)]
      exact ha a ha'

/-- The covariant transport of an environment: every bound value moves. -/
def Env.map (p : Entity ≃ Entity) (η : Env P) : Env P :=
  ⟨p η.actor, p ∘ η.inputVal, p ∘ η.resultVal⟩

/-- Resolution is covariant when the environment and the locals move together
and the term is not a constant the bijection moves. -/
theorem resolve_envMap {t : Term P L} (hc : ∀ i, t = .constant i → p i = i)
    (ρ : L → Entity) : resolve t (η.map p) (p ∘ ρ) = p (resolve t η ρ) := by
  match t with
  | .actor => rfl
  | .input _ => rfl
  | .result _ => rfl
  | .local _ => rfl
  | .constant i => exact (hc i rfl).symm

/-- C-T1.4 with the environment transported alongside the observation: a
formula whose constants the bijection fixes has the same truth, whatever its
free terms are bound to. -/
theorem cT1_4_env (p : Entity ≃ Entity) (F : Formula P L R C) (D : Finset Entity)
    (hconst : F.constsFixed p) :
    formulaTrue cont mark (O.map p) (η.map p) F (D.image p) ↔
      formulaTrue cont mark O η F D := by
  have hfix : ∀ a ∈ F.atoms, ∀ ρ : L → Entity, ∀ t ∈ a.terms,
      resolve t (η.map p) (p ∘ ρ) = p (resolve t η ρ) :=
    fun a ha ρ t ht => resolve_envMap (hconst a ha t ht) ρ
  constructor
  · rintro ⟨ρ', hD, ha⟩
    refine ⟨fun x => p.symm (ρ' x), fun x hx => ?_, fun a ha' => ?_⟩
    · obtain ⟨d, hd, hpe⟩ := Finset.mem_image.mp (hD x hx)
      show p.symm (ρ' x) ∈ D
      rw [← hpe, Equiv.symm_apply_apply]
      exact hd
    · have hρ : (p ∘ fun x => p.symm (ρ' x)) = ρ' :=
        funext fun x => Equiv.apply_symm_apply p (ρ' x)
      rw [← atomTrue_map_env (fun t ht => hρ ▸ hfix a ha' _ t ht)]
      exact ha a ha'
  · rintro ⟨ρ, hD, ha⟩
    exact ⟨p ∘ ρ, fun x hx => Finset.mem_image.mpr ⟨ρ x, hD x hx, rfl⟩,
      fun a ha' => (atomTrue_map_env (hfix a ha' ρ)).mpr (ha a ha')⟩

/-- C-T1.4 at the canonical domain: truth in `O` over `L` equals truth in
`O.map p` over `p(L) = L'`. -/
theorem cT1_4_canonical (p : Entity ≃ Entity) (F : Formula P L R C)
    (hfree : F.freeFixed p η) :
    formulaTrue cont mark (O.map p) η F (O.map p).live ↔ formulaTrue cont mark O η F O.live := by
  have hcard : (O.map p).live = O.live.image p := rfl
  rw [hcard, ← cT1_4 p F O.live hfree]

end Renaming

/-! ## C-T1.5 Domain restriction and scope -/

section Scope

variable {R C P L : Type} {cont : R} {mark : C} {O : Observation R C} {η : Env P}

/-- A satisfying assignment of C-D1.5 over domain `D`: every declared local
takes a value in `D` and every atom holds. -/
def Formula.Sat (cont : R) (mark : C) (O : Observation R C) (η : Env P)
    (F : Formula P L R C)
    (D : Finset Entity) (ρ : L → Entity) : Prop :=
  (∀ x ∈ F.locals, ρ x ∈ D) ∧ ∀ a ∈ F.atoms, atomTrue cont mark O η ρ a

theorem formulaTrue_iff_sat {F : Formula P L R C} {D : Finset Entity} :
    formulaTrue cont mark O η F D ↔ ∃ ρ, F.Sat cont mark O η D ρ :=
  Iff.rfl

/-- C-T1.5 (domain restriction, assignment level): every satisfying
assignment over the restricted domain is a satisfying assignment over the
original domain. -/
theorem cT1_5_sat_mono {F : Formula P L R C} {D₁ D₂ : Finset Entity}
    (h : D₂ ⊆ D₁) {ρ : L → Entity} : F.Sat cont mark O η D₂ ρ → F.Sat cont mark O η D₁ ρ :=
  fun ⟨hD, ha⟩ => ⟨fun x hx => h (hD x hx), ha⟩

/-- C-T1.5 (domain restriction): restricting a formula's domain can only
remove satisfying assignments. -/
theorem cT1_5_domain_mono {F : Formula P L R C} {D₁ D₂ : Finset Entity}
    (h : D₂ ⊆ D₁) : formulaTrue cont mark O η F D₂ → formulaTrue cont mark O η F D₁ :=
  fun ⟨ρ, hρ⟩ => ⟨ρ, cT1_5_sat_mono h hρ⟩

/-- C-T1.5: knowledge-scoped truth implies canonical truth (no converse: the
only satisfying entity may be live but outside knowledge). -/
theorem cT1_5_knowledge_implies_canonical {F : Formula P L R C} (K : Finset Entity) :
    formulaTrue cont mark O η F (O.live ∩ K) → formulaTrue cont mark O η F O.live :=
  cT1_5_domain_mono (Finset.inter_subset_left)

/-- C-T1.5 (reordering local declarations). -/
theorem cT1_5_locals_perm {l₁ l₂ : List L} (hperm : List.Perm l₁ l₂)
    (as : List (Atom P L R C)) (D : Finset Entity) :
    formulaTrue cont mark O η { locals := l₁, atoms := as } D ↔
      formulaTrue cont mark O η { locals := l₂, atoms := as } D := by
  constructor
  · rintro ⟨ρ, hD, ha⟩
    exact ⟨ρ, fun x hx => by
      have h : x ∈ l₂ := hx
      exact hD x (hperm.symm.mem_iff.mp h), ha⟩
  · rintro ⟨ρ, hD, ha⟩
    exact ⟨ρ, fun x hx => by
      have h : x ∈ l₁ := hx
      exact hD x (hperm.mem_iff.mp h), ha⟩

/-- C-T1.5 (reordering conjuncts). -/
theorem cT1_5_atoms_perm (l : List L) {as₁ as₂ : List (Atom P L R C)}
    (hperm : List.Perm as₁ as₂) (D : Finset Entity) :
    formulaTrue cont mark O η { locals := l, atoms := as₁ } D ↔
      formulaTrue cont mark O η { locals := l, atoms := as₂ } D := by
  constructor
  · rintro ⟨ρ, hD, ha⟩
    exact ⟨ρ, hD, fun a' ha' => by
      have h : a' ∈ as₂ := ha'
      exact ha a' (hperm.symm.mem_iff.mp h)⟩
  · rintro ⟨ρ, hD, ha⟩
    exact ⟨ρ, hD, fun a' ha' => by
      have h : a' ∈ as₁ := ha'
      exact ha a' (hperm.mem_iff.mp h)⟩

/-- Rename the locals of a term by `g`. -/
def Term.mapLocal {L' : Type} (g : L → L') : Term P L → Term P L'
  | .actor => .actor
  | .input p => .input p
  | .result p => .result p
  | .local x => .local (g x)
  | .constant i => .constant i

/-- Rename the locals of an atom by `g`. -/
def Atom.mapLocals {L' : Type} (g : L → L') : Atom P L R C → Atom P L' R C
  | .relIs e r t => .relIs (e.mapLocal g) r (t.mapLocal g)
  | .relUnset e r => .relUnset (e.mapLocal g) r
  | .relIsNot e r t => .relIsNot (e.mapLocal g) r (t.mapLocal g)
  | .component e c b => .component (e.mapLocal g) c b
  | .locIs e t => .locIs (e.mapLocal g) (t.mapLocal g)
  | .locUnset e => .locUnset (e.mapLocal g)
  | .locIsNot e t => .locIsNot (e.mapLocal g) (t.mapLocal g)
  | .existsE e b => .existsE (e.mapLocal g) b
  | .distinct u v => .distinct (u.mapLocal g) (v.mapLocal g)

/-- Rename a formula's locals by `g`: its declarations become the image list
and every local it reads is renamed. -/
def Formula.mapLocals {L' : Type} (g : L → L') (F : Formula P L R C) :
    Formula P L' R C :=
  ⟨F.locals.map g, F.atoms.map (Atom.mapLocals g)⟩

theorem resolve_mapLocal {L' : Type} (g : L → L') (t : Term P L)
    (ρ' : L' → Entity) : resolve (t.mapLocal g) η ρ' = resolve t η (ρ' ∘ g) := by
  cases t <;> rfl

theorem atomTrue_mapLocals {L' : Type} (g : L → L') (a : Atom P L R C)
    (ρ' : L' → Entity) :
    atomTrue cont mark O η ρ' (a.mapLocals g) ↔ atomTrue cont mark O η (ρ' ∘ g) a := by
  cases a <;> simp only [Atom.mapLocals, atomTrue, resolve_mapLocal]

/-- C-T1.5 (consistent local renaming): a renaming `g : L → L'` injective on
the declared locals preserves truth. Validation's local scope makes it
capture-free: every local the formula reads is declared, so no read local
merges with another under `g`. -/
theorem cT1_5_rename {L' : Type} {g : L → L'} {F : Formula P L R C}
    (hsc : F.WellScoped) (hinj : Set.InjOn g {x | x ∈ F.locals})
    (D : Finset Entity) :
    formulaTrue cont mark O η (F.mapLocals g) D ↔ formulaTrue cont mark O η F D := by
  classical
  constructor
  · rintro ⟨ρ', hD, ha⟩
    refine ⟨ρ' ∘ g, fun x hx => hD _ (List.mem_map_of_mem hx), fun a ha' => ?_⟩
    rw [← atomTrue_mapLocals]
    exact ha _ (List.mem_map_of_mem ha')
  · rintro ⟨σ, hD, ha⟩
    let ρ' : L' → Entity := fun y =>
      if h : ∃ x ∈ F.locals, g x = y then σ h.choose else 0
    have hρ' : ∀ x ∈ F.locals, ρ' (g x) = σ x := by
      intro x hx
      have h : ∃ x' ∈ F.locals, g x' = g x := ⟨x, hx, rfl⟩
      rw [show ρ' (g x) = σ h.choose from dite_eq_left_of_eq_true (eq_true h)]
      exact congrArg σ (hinj h.choose_spec.1 hx h.choose_spec.2)
    refine ⟨ρ', fun y hy => ?_, fun a' ha' => ?_⟩
    · obtain ⟨x, hx, rfl⟩ := List.mem_map.mp hy
      rw [hρ' x hx]
      exact hD x hx
    · obtain ⟨a, hma, rfl⟩ := List.mem_map.mp ha'
      rw [atomTrue_mapLocals]
      refine (atomTrue_congr fun t ht => ?_).mpr (ha a hma)
      cases t with
      | «local» x => exact hρ' x (hsc a hma _ ht x rfl)
      | _ => rfl

end Scope

/-! ## The admitted query/context/binding boundary (C-D1.2, C-D1.6)

The boundary is checked before evaluation and without reading the observation.
It enforces the permitted term modes per position and the finite Entity universe
that constants, `Known` values, and ordinary results range over. The general
resolution helpers above stay total over `Nat`; admission is what confines the
identities a query may name to the finite identity space. This module carries
the context, term-mode, environment, and formula checks; the combined gate also
checks effects and lives in the Nominal module. -/

section Admitted

variable {R C P L : Type}

/-- The two formula/effect positions a term may occur in (C-D1.2). -/
inductive Position where
  | formula
  | effect

/-- A context `Gamma` (C-D1.2, C-D1.6): the input and result parameters it
declares, the registered relation and component identifiers, and the finite
Entity universe `U` that constants, `Known` values, and ordinary results range
over. Every Finset is finite by construction, so `U` bounds the named identities
to a finite set. -/
structure Context (R C P : Type) where
  inputs : Finset P
  results : Finset P
  rels : Finset R
  comps : Finset C
  U : Finset Entity

/-! ### Validation steps (C-D1.6, D4.5)

Each admission condition is a multiset of steps, one per instance of its
bounded quantifiers, and the condition holds when every step passes. D4.5
charges validation by the same steps, so the condition and the charged
procedure have one source. Each step is decided without `Classical` and
without reading an observation, so validation runs before evaluation and
independently of state. -/

/-- One validation step: a proposition with its decision. -/
structure Check where
  prop : Prop
  [dec : Decidable prop]

attribute [instance] Check.dec

/-- Every step passes. -/
def Check.All (cs : Multiset Check) : Prop :=
  ∀ c ∈ cs, c.prop

instance Check.All.decidable (cs : Multiset Check) : Decidable (Check.All cs) :=
  Multiset.decidableForallMultiset

theorem Check.all_add {s t : Multiset Check} :
    Check.All (s + t) ↔ Check.All s ∧ Check.All t := by
  simp only [Check.All, Multiset.mem_add, or_imp, forall_and]

theorem Check.all_cons {c : Check} {s : Multiset Check} :
    Check.All (c ::ₘ s) ↔ c.prop ∧ Check.All s :=
  Multiset.forall_mem_cons

theorem Check.all_map {α : Type} {s : Multiset α} {f : α → Check} :
    Check.All (s.map f) ↔ ∀ a ∈ s, (f a).prop :=
  Multiset.forall_mem_map_iff

theorem Check.all_bind {α : Type} {s : Multiset α} {f : α → Multiset Check} :
    Check.All (s.bind f) ↔ ∀ a ∈ s, Check.All (f a) := by
  simp only [Check.All, Multiset.mem_bind]
  exact ⟨fun h a ha c hc => h c ⟨a, ha, hc⟩, fun h c ⟨a, ha, hc⟩ => h a ha c hc⟩

/-- Every step of a condition's piece passes when every step of the condition
passes. Extraction by membership reads one piece without fixing its position
among the others. -/
theorem Check.All.mono {s t : Multiset Check} (h : Check.All s) (hts : ∀ c ∈ t, c ∈ s) :
    Check.All t :=
  fun c hc => h c (hts c hc)

theorem subset_identities_iff {U : Finset Entity} :
    U ⊆ identities ↔ ∀ x ∈ U, x ≤ maxIdentity := by
  simp [Finset.subset_iff, identities]

/-- The universe bound `U ⊆ I`, one step per member of `U`: `I` is the
interval `[0, M]`. -/
def boundConds (U : Finset Entity) : Multiset Check :=
  U.val.map fun x => ⟨x ≤ maxIdentity⟩

theorem all_boundConds {U : Finset Entity} :
    Check.All (boundConds U) ↔ U ⊆ identities := by
  rw [boundConds, Check.all_map, subset_identities_iff]
  exact Iff.rfl

/-- Declaration uniqueness, one step per declaration: it does not recur later
in the list. -/
def nodupConds {α : Type} [DecidableEq α] : List α → Multiset Check
  | [] => 0
  | x :: xs => ⟨x ∉ xs⟩ ::ₘ nodupConds xs

theorem all_nodupConds {α : Type} [DecidableEq α] :
    ∀ l : List α, Check.All (nodupConds l) ↔ l.Nodup
  | [] => by simp [nodupConds, Check.All]
  | x :: xs => by
      rw [nodupConds, Check.all_cons, all_nodupConds xs, List.nodup_cons]

/-- Context well-formedness (C-D1.2), one step per input: parameter
identifiers are unique within an affordance, so no input is also declared as
a result. -/
def Context.validConds [DecidableEq P] (Γ : Context R C P) : Multiset Check :=
  Γ.inputs.val.map fun p => ⟨p ∉ Γ.results⟩

def Context.Valid [DecidableEq P] (Γ : Context R C P) : Prop :=
  Check.All Γ.validConds

instance Context.Valid.decidable [DecidableEq P] (Γ : Context R C P) :
    Decidable Γ.Valid :=
  inferInstanceAs (Decidable (Check.All _))

/-- A term is admitted at a position (C-D1.2): `Actor` anywhere; inputs and
results only at declared parameters; locals only at a formula position (a local
cannot escape into an effect); a `Result` at no formula position; a constant only
when its identity lies in the finite universe `U`. -/
def Term.AdmittedAt (Γ : Context R C P) : Term P L → Position → Prop
  | .actor, _ => True
  | .input p, _ => p ∈ Γ.inputs
  | .result p, .effect => p ∈ Γ.results
  | .result _, .formula => False
  | .«local» _, .formula => True
  | .«local» _, .effect => False
  | .constant i, _ => i ∈ Γ.U

/-- An atom's relation and component identifiers are registered (C-D1.6). -/
def Atom.registered (Γ : Context R C P) : Atom P L R C → Prop
  | .relIs _ r _ | .relUnset _ r | .relIsNot _ r _ => r ∈ Γ.rels
  | .component _ c _ => c ∈ Γ.comps
  | .locIs _ _ | .locUnset _ | .locIsNot _ _ => True
  | .existsE _ _ | .distinct _ _ => True

instance Term.AdmittedAt.decidable [DecidableEq P] (Γ : Context R C P) :
    (t : Term P L) → (pos : Position) → Decidable (t.AdmittedAt Γ pos)
  | .actor, .formula | .actor, .effect => isTrue trivial
  | .input p, .formula | .input p, .effect => inferInstanceAs (Decidable (p ∈ Γ.inputs))
  | .result p, .effect => inferInstanceAs (Decidable (p ∈ Γ.results))
  | .result _, .formula => isFalse id
  | .«local» _, .formula => isTrue trivial
  | .«local» _, .effect => isFalse id
  | .constant i, .formula | .constant i, .effect => inferInstanceAs (Decidable (i ∈ Γ.U))

instance Atom.registered.decidable [DecidableEq R] [DecidableEq C] (Γ : Context R C P) :
    (a : Atom P L R C) → Decidable (a.registered Γ)
  | .relIs _ r _ | .relUnset _ r | .relIsNot _ r _ =>
      inferInstanceAs (Decidable (r ∈ Γ.rels))
  | .component _ c _ => inferInstanceAs (Decidable (c ∈ Γ.comps))
  | .locIs _ _ | .locUnset _ | .locIsNot _ _ | .existsE _ _ | .distinct _ _ =>
      isTrue trivial

/-- The local-scope check of one term: a local must be declared in `l`. -/
def Term.scopedIn [DecidableEq L] (l : List L) : Term P L → Bool
  | .«local» x => decide (x ∈ l)
  | _ => true

/-- The steps of a binding map's admission: the actor, each declared input,
and each declared result lies in the finite universe `U`. This is the
universe bound on `Known` values and ordinary results (C-D1.1, C-D3.2). -/
def Env.admitConds (Γ : Context R C P) (η : Env P) : Multiset Check :=
  ⟨η.actor ∈ Γ.U⟩ ::ₘ ((Γ.inputs.val.map fun p => ⟨η.inputVal p ∈ Γ.U⟩) +
    Γ.results.val.map fun p => ⟨η.resultVal p ∈ Γ.U⟩)

/-- A binding map `eta` is admitted when every identity it supplies lies in
the finite universe `U` (`Env.admitConds`). -/
def Env.Admitted (Γ : Context R C P) (η : Env P) : Prop :=
  Check.All (Env.admitConds Γ η)

instance Env.Admitted.decidable (Γ : Context R C P) (η : Env P) :
    Decidable (η.Admitted Γ) :=
  inferInstanceAs (Decidable (Check.All _))

theorem Env.Admitted.intro {Γ : Context R C P} {η : Env P} (hactor : η.actor ∈ Γ.U)
    (hin : ∀ p ∈ Γ.inputs, η.inputVal p ∈ Γ.U)
    (hres : ∀ p ∈ Γ.results, η.resultVal p ∈ Γ.U) : η.Admitted Γ :=
  Check.all_cons.mpr ⟨hactor, Check.all_add.mpr ⟨Check.all_map.mpr hin, Check.all_map.mpr hres⟩⟩

theorem Env.Admitted.actor {Γ : Context R C P} {η : Env P} (h : η.Admitted Γ) :
    η.actor ∈ Γ.U :=
  (Check.all_cons.mp h).1

theorem Env.Admitted.input {Γ : Context R C P} {η : Env P} (h : η.Admitted Γ) :
    ∀ p ∈ Γ.inputs, η.inputVal p ∈ Γ.U :=
  Check.all_map.mp (Check.all_add.mp (Check.all_cons.mp h).2).1

theorem Env.Admitted.result {Γ : Context R C P} {η : Env P} (h : η.Admitted Γ) :
    ∀ p ∈ Γ.results, η.resultVal p ∈ Γ.U :=
  Check.all_map.mp (Check.all_add.mp (Check.all_cons.mp h).2).2

/-- The local-scope steps of a formula, one per term: a local it names is
declared in the formula. They read no context. -/
def Formula.scopeConds [DecidableEq L] (F : Formula P L R C) : Multiset Check :=
  (F.atoms : Multiset (Atom P L R C)).bind fun a =>
    (a.terms : Multiset (Term P L)).map fun t => ⟨t.scopedIn F.locals = true⟩

theorem Formula.wellScoped_of_scopeConds [DecidableEq L] {F : Formula P L R C}
    (h : Check.All F.scopeConds) : F.WellScoped := by
  intro a ha t ht x hx
  have hs := Check.all_map.mp (Check.all_bind.mp h a (Multiset.mem_coe.mpr ha)) t
    (Multiset.mem_coe.mpr ht)
  subst hx
  simpa [Term.scopedIn] using hs

/-- The steps of the formula part of the validation boundary of C-D1.6,
checked without evaluating the body: the universe bound per member of `U`,
uniqueness per local declaration, the local-scope check per term, the
registered-identifier check per atom, and the term-mode check per term at the
formula position. -/
def Formula.admitConds [DecidableEq P] [DecidableEq L] [DecidableEq R] [DecidableEq C]
    (Γ : Context R C P) (F : Formula P L R C) : Multiset Check :=
  boundConds Γ.U + nodupConds F.locals + F.scopeConds +
    (F.atoms : Multiset (Atom P L R C)).map (fun a => ⟨a.registered Γ⟩) +
    (F.atoms : Multiset (Atom P L R C)).bind fun a =>
      (a.terms : Multiset (Term P L)).map fun t => ⟨t.AdmittedAt Γ .formula⟩

/-- The formula part of the validation boundary of C-D1.6
(`Formula.admitConds`). The combined schema/query boundary, which adds context
well-formedness, environment admission, and effect admission, is `Admitted` in
the Nominal module (it needs the effect vocabulary of C-D1.7). -/
def Formula.Admitted [DecidableEq P] [DecidableEq L] [DecidableEq R] [DecidableEq C]
    (Γ : Context R C P) (F : Formula P L R C) : Prop :=
  Check.All (Formula.admitConds Γ F)

/-- C-D1.6: the formula boundary is decided before evaluation. -/
instance Formula.Admitted.decidable [DecidableEq P] [DecidableEq L] [DecidableEq R]
    [DecidableEq C] (Γ : Context R C P) (F : Formula P L R C) :
    Decidable (Formula.Admitted Γ F) :=
  inferInstanceAs (Decidable (Check.All _))

section FormulaAdmitted

variable [DecidableEq P] [DecidableEq L] [DecidableEq R] [DecidableEq C]
  {Γ : Context R C P} {F : Formula P L R C}

theorem Formula.Admitted.bound (h : Formula.Admitted Γ F) : Γ.U ⊆ identities :=
  all_boundConds.mp (Check.all_add.mp (Check.all_add.mp (Check.all_add.mp
    (Check.all_add.mp h).1).1).1).1

theorem Formula.Admitted.nodup (h : Formula.Admitted Γ F) : F.locals.Nodup :=
  (all_nodupConds _).mp (Check.all_add.mp (Check.all_add.mp (Check.all_add.mp
    (Check.all_add.mp h).1).1).1).2

theorem Formula.Admitted.wellScoped (h : Formula.Admitted Γ F) : F.WellScoped :=
  Formula.wellScoped_of_scopeConds (Check.all_add.mp (Check.all_add.mp
    (Check.all_add.mp h).1).1).2

theorem Formula.Admitted.registered (h : Formula.Admitted Γ F) :
    ∀ a ∈ F.atoms, a.registered Γ := fun a ha =>
  Check.all_map.mp (Check.all_add.mp (Check.all_add.mp h).1).2 a (Multiset.mem_coe.mpr ha)

theorem Formula.Admitted.terms (h : Formula.Admitted Γ F) :
    ∀ a ∈ F.atoms, ∀ t ∈ a.terms, t.AdmittedAt Γ .formula := fun a ha t ht =>
  Check.all_map.mp (Check.all_bind.mp (Check.all_add.mp h).2 a (Multiset.mem_coe.mpr ha)) t
    (Multiset.mem_coe.mpr ht)

end FormulaAdmitted

/-- Every identity an admitted term names, under an admitted environment and an
assignment whose values lie in `U`, lies in the finite universe `U`. -/
theorem resolve_mem_universe {Γ : Context R C P} {η : Env P} {ρ : L → Entity}
    {t : Term P L} {pos : Position} (ht : t.AdmittedAt Γ pos)
    (hη : η.Admitted Γ) (hρ : ∀ x, ρ x ∈ Γ.U) : resolve t η ρ ∈ Γ.U := by
  cases t with
  | actor => exact hη.actor
  | input p => exact hη.input p ht
  | result p =>
      cases pos with
      | formula => exact absurd ht (by simp [Term.AdmittedAt])
      | effect => exact hη.result p ht
  | «local» x => exact hρ x
  | constant _ => exact ht

/-- `M` lies in the finite identity space, so a constant or ordinary value naming
it is inside any universe that covers the whole space; but `allocate` never
issues `M` (C-D3.4). `M` is a valid ordinary value, not an allocatable one. -/
theorem maxIdentity_inIdentities : maxIdentity ∈ identities := by
  simp [identities]

end Admitted

end L0

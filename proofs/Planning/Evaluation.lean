import L0.Language

/-! X1 Section 1. Evaluation at one coherent observation. -/

namespace Planning
open L0

/-- Each registered value ID occurs once. Only a measure exposes the declaration order. -/
structure Scale where
  size : Nat
  positive : 0 < size
  ordered : Bool

abbrev Scale.Value (s : Scale) := Fin s.size

variable {G R C P L : Type} {S : G → Scale}

abbrev Readings (S : G → Scale) := (g : G) → Entity → Option (S g).Value

/-- Base supplies the declared core and fixed inputs or the opaque projection. -/
structure Readers (S : G → Scale) where
  Base : G → Type
  rank : G → Nat
  deps : G → Finset G
  earlier : ∀ g d, d ∈ deps g → rank d < rank g
  Input : G → Type
  gather : (g : G) → Base g → Entity →
    ((d : {d // d ∈ deps g}) → Entity → Option (S d.val).Value) → Input g
  run : (g : G) → Entity → Input g → Option (S g).Value

namespace Readers

variable (r : Readers S) (base : (g : G) → r.Base g) (live : Finset Entity)

def read (g : G) (e : Entity) : Option (S g).Value :=
  if e ∈ live then
    r.run g e (r.gather g (base g) e (fun d => fun x => read d.val x))
  else none
termination_by r.rank g
decreasing_by exact r.earlier g _ d.property

def Agrees (v : Readings S) : Prop :=
  ∀ g e, v g e = if e ∈ live then
    r.run g e (r.gather g (base g) e (fun d => v d.val)) else none

theorem unique {v : Readings S} (h : r.Agrees base live v) (g : G) (e : Entity) :
    v g e = r.read base live g e := by
  rw [h g e, read]
  split
  · congr 2
    funext d x
    exact unique h d.val x
  · rfl
termination_by r.rank g
decreasing_by exact r.earlier g _ d.property

theorem x1_t1_1 : ∃! v, r.Agrees base live v := by
  refine ⟨r.read base live, ?_, fun _ h => funext fun g => funext (r.unique base live h g)⟩
  intro g e
  rw [read]

/-- A live subject supplies its own query members and values, even if the reading is absent. -/
def inputs (g : G) (e : Entity) : Option (r.Input g) :=
  if e ∈ live then some (r.gather g (base g) e (fun d => r.read base live d.val))
  else none

theorem read_inputs (g : G) (e : Entity) :
    r.read base live g e = (r.inputs base live g e).bind (r.run g e) := by
  rw [read, inputs]
  split <;> rfl

end Readers

inductive Comparison (s : Scale) where
  | eq | ne
  | lt (h : s.ordered = true)
  | le (h : s.ordered = true)
  | gt (h : s.ordered = true)
  | ge (h : s.ordered = true)

def Comparison.test {s : Scale} (op : Comparison s) (a b : s.Value) : Bool :=
  match op with
  | .eq => a == b
  | .ne => a != b
  | .lt _ => decide (a < b)
  | .le _ => decide (a ≤ b)
  | .gt _ => decide (a > b)
  | .ge _ => decide (a ≥ b)

inductive Unary (s : Scale) where
  | isValue (v : s.Value)
  | isNot (v : s.Value)
  | isSet | isUnset
  | atLeast (h : s.ordered = true) (v : s.Value)
  | atMost (h : s.ordered = true) (v : s.Value)

def Unary.test {s : Scale} (op : Unary s) (a : Option s.Value) : Bool :=
  match op with
  | .isValue v => a == some v
  | .isNot v => a != some v
  | .isSet => a.isSome
  | .isUnset => a.isNone
  | .atLeast _ v => a.any (fun u => decide (v ≤ u))
  | .atMost _ v => a.any (fun u => decide (u ≤ v))

inductive Test (S : G → Scale) (P L R C : Type) where
  | core (a : Atom P L R C)
  | unary (g : G) (e : Term P L) (op : Unary (S g))
  | compare (g : G) (e t : Term P L) (op : Comparison (S g))

def Test.terms : Test S P L R C → List (Term P L)
  | .core a => a.terms
  | .unary _ e _ => [e]
  | .compare _ e t _ => [e, t]

structure Formula (S : G → Scale) (P L R C : Type) where
  locals : List L
  atoms : List (Test S P L R C)

def Formula.Scoped (f : Formula S P L R C) : Prop :=
  ∀ a ∈ f.atoms, ∀ t ∈ a.terms, ∀ x, t = .local x → x ∈ f.locals

variable (cont : R) (mark : C) (O : Observation R C) (v : Readings S) (η : Env P)

def holds (ρ : L → Entity) : Test S P L R C → Prop
  | .core a => atomTrue cont mark O η ρ a
  | .unary g e op => op.test (v g (resolve e η ρ)) = true
  | .compare g e t op =>
    ((v g (resolve e η ρ)).any fun a =>
      (v g (resolve t η ρ)).any fun b => op.test a b) = true

instance (ρ : L → Entity) : DecidablePred (holds (L := L) cont mark O v η ρ) := by
  intro a
  cases a <;> unfold holds <;> infer_instance

def truth (f : Formula S P L R C) (D : Finset Entity) : Prop :=
  ∃ ρ, (∀ x ∈ f.locals, ρ x ∈ D) ∧ ∀ a ∈ f.atoms, holds cont mark O v η ρ a

theorem holds_congr {a : Test S P L R C} {ρ σ : L → Entity}
    (h : ∀ t ∈ a.terms, resolve t η ρ = resolve t η σ) :
    holds cont mark O v η ρ a ↔ holds cont mark O v η σ a := by
  cases a with
  | core _ => exact atomTrue_congr h
  | unary g e op => simp only [holds, h e (by simp [Test.terms])]
  | compare g e t op => simp only [holds, h e (by simp [Test.terms]), h t (by simp [Test.terms])]

section Evaluation
variable [DecidableEq L]

def evaluate (D : Finset Entity) (as : List (Test S P L R C)) :
    List L → (L → Entity) → Bool
  | [], ρ => decide (∀ a ∈ as, holds cont mark O v η ρ a)
  | x :: xs, ρ => decide (∃ e ∈ D, evaluate D as xs (Function.update ρ x e) = true)

theorem search_iff (D : Finset Entity) (as : List (Test S P L R C)) (xs : List L)
    (nd : xs.Nodup) (ρ : L → Entity) :
    evaluate cont mark O v η D as xs ρ = true ↔
    ∃ σ, (∀ x ∈ xs, σ x ∈ D) ∧ (∀ x ∉ xs, σ x = ρ x) ∧ ∀ a ∈ as, holds cont mark O v η σ a := by
  induction xs generalizing ρ with
  | nil =>
    rw [evaluate, decide_eq_true_iff]
    constructor
    · exact fun h => ⟨ρ, by simp, fun _ _ => rfl, h⟩
    · rintro ⟨σ, _, eq, h⟩
      have hσ : σ = ρ := funext fun x => eq x (by simp)
      exact hσ ▸ h
  | cons x xs ih =>
    obtain ⟨hx, hnd⟩ := List.nodup_cons.mp nd
    rw [evaluate, decide_eq_true_iff]
    constructor
    · rintro ⟨e, he, h⟩
      obtain ⟨σ, mem, keep, ha⟩ := (ih hnd _).mp h
      refine ⟨σ, ?_, ?_, ha⟩
      · intro y hy
        rcases List.mem_cons.mp hy with rfl | hy
        · simpa [keep _ hx] using he
        · exact mem y hy
      · intro y hy
        simp only [List.mem_cons, not_or] at hy
        rw [keep y hy.2, Function.update_of_ne hy.1]
    · rintro ⟨σ, mem, keep, ha⟩
      refine ⟨σ x, mem x (by simp), (ih hnd _).mpr ⟨σ, fun y hy => mem y (by simp [hy]), ?_, ha⟩⟩
      intro y hy
      by_cases eq : y = x
      · simp [eq]
      · rw [Function.update_of_ne eq, keep y (by simp [eq, hy])]

theorem x1_t1_2 (D : Finset Entity) (f : Formula S P L R C) (nd : f.locals.Nodup)
    (sc : f.Scoped) (ρ : L → Entity) :
    evaluate cont mark O v η D f.atoms f.locals ρ = true ↔ truth cont mark O v η f D := by
  rw [search_iff cont mark O v η D _ _ nd]
  constructor
  · rintro ⟨σ, mem, _, ha⟩
    exact ⟨σ, mem, ha⟩
  · rintro ⟨σ, mem, ha⟩
    let τ := fun x => if x ∈ f.locals then σ x else ρ x
    refine ⟨τ, fun x hx => by simpa [τ, hx] using mem x hx, fun x hx => by simp [τ, hx], ?_⟩
    intro a h
    apply (holds_congr cont mark O v η _).mpr (ha a h)
    intro t ht
    cases t with
    | «local» x => simp [resolve, τ, sc a h _ ht x rfl]
    | _ => rfl

omit [DecidableEq L] in
theorem core_truth (f : L0.Formula P L R C) (D : Finset Entity) :
    truth cont mark O v η ⟨f.locals, f.atoms.map Test.core⟩ D ↔
      formulaTrue cont mark O η f D := by
  simp [truth, formulaTrue, holds]

end Evaluation

section Transport

variable (cont : R) (mark : C) (O : Observation R C) (v : Readings S) (η : Env P)
  (f : Formula S P L R C) (D : Finset Entity)

def Test.subst (σ : Term P L → Term P L) : Test S P L R C → Test S P L R C
  | .core a => .core (a.reterms σ)
  | .unary g e op => .unary g (σ e) op
  | .compare g e t op => .compare g (σ e) (σ t) op

theorem subst_holds (σ : Term P L → Term P L) (ρ : L → Entity) (a : Test S P L R C)
    (h : ∀ t ∈ a.terms, resolve (σ t) η ρ = resolve t η ρ) :
    holds cont mark O v η ρ (a.subst σ) ↔ holds cont mark O v η ρ a := by
  cases a with
  | core a => exact atomTrue_reterms σ ρ h
  | unary g e op => simp only [Test.subst, holds, h e (by simp [Test.terms])]
  | compare g e t op =>
    simp only [Test.subst, holds, h e (by simp [Test.terms]), h t (by simp [Test.terms])]

theorem x1_t1_3_substitution (σ : Term P L → Term P L)
    (h : ∀ a ∈ f.atoms, ∀ t ∈ a.terms, ∀ ρ, resolve (σ t) η ρ = resolve t η ρ) :
    truth cont mark O v η { f with atoms := f.atoms.map (Test.subst σ) } D ↔
      truth cont mark O v η f D := by
  simp only [truth, List.forall_mem_map]
  refine exists_congr fun ρ => and_congr_right fun _ => forall_congr' fun a => ?_
  exact forall_congr' fun ha => subst_holds cont mark O v η σ ρ a (fun t ht => h a ha t ht ρ)

theorem x1_t1_3_assignment {D' : Finset Entity} (sub : D' ⊆ D) (ρ : L → Entity)
    (h : (∀ x ∈ f.locals, ρ x ∈ D') ∧ ∀ a ∈ f.atoms, holds cont mark O v η ρ a) :
    (∀ x ∈ f.locals, ρ x ∈ D) ∧ ∀ a ∈ f.atoms, holds cont mark O v η ρ a :=
  ⟨fun x hx => sub (h.1 x hx), h.2⟩

theorem x1_t1_3_domain {D' : Finset Entity} (sub : D' ⊆ D)
    (h : truth cont mark O v η f D') : truth cont mark O v η f D := by
  obtain ⟨ρ, sat⟩ := h
  exact ⟨ρ, x1_t1_3_assignment cont mark O v η f D sub ρ sat⟩

theorem x1_t1_3_perm (f' : Formula S P L R C) (hl : f'.locals.Perm f.locals)
    (ha : f'.atoms.Perm f.atoms) :
    truth cont mark O v η f' D ↔ truth cont mark O v η f D := by
  simp only [truth, hl.mem_iff, ha.mem_iff]

variable {L' : Type}

def Test.rename (g : L → L') : Test S P L R C → Test S P L' R C
  | .core a => .core (a.mapLocals g)
  | .unary id e op => .unary id (e.mapLocal g) op
  | .compare id e t op => .compare id (e.mapLocal g) (t.mapLocal g) op

theorem rename_holds (g : L → L') (ρ : L' → Entity) (a : Test S P L R C) :
    holds cont mark O v η ρ (a.rename g) ↔ holds cont mark O v η (ρ ∘ g) a := by
  cases a with
  | core a => exact atomTrue_mapLocals g a ρ
  | _ => simp only [Test.rename, holds, resolve_mapLocal]

theorem x1_t1_3_locals (g : L → L') (sc : f.Scoped) (inj : Set.InjOn g {x | x ∈ f.locals}) :
    truth cont mark O v η ⟨f.locals.map g, f.atoms.map (Test.rename g)⟩ D ↔
    truth cont mark O v η f D := by
  classical
  simp only [truth, List.forall_mem_map, rename_holds]
  constructor
  · rintro ⟨ρ, mem, ha⟩
    exact ⟨ρ ∘ g, mem, ha⟩
  · rintro ⟨σ, mem, ha⟩
    let ρ : L' → Entity := fun y => if h : ∃ x ∈ f.locals, g x = y then σ h.choose else 0
    have eq : ∀ x ∈ f.locals, ρ (g x) = σ x := by
      intro x hx
      have h : ∃ z ∈ f.locals, g z = g x := ⟨x, hx, rfl⟩
      rw [show ρ (g x) = σ h.choose from dite_eq_left_of_eq_true (eq_true h)]
      exact congrArg σ (inj h.choose_spec.1 hx h.choose_spec.2)
    refine ⟨ρ, fun x hx => by rw [eq x hx]; exact mem x hx, fun a h => ?_⟩
    refine (holds_congr cont mark O v η ?_).mpr (ha a h)
    intro t ht
    cases t with
    | «local» x => exact eq x (sc _ h _ ht x rfl)
    | _ => rfl

theorem x1_t1_3_entities (p : Entity ≃ Entity) (v' : Readings S)
    (hv : ∀ g e, v' g (p e) = v g e)
    (fix : ∀ a ∈ f.atoms, ∀ t ∈ a.terms, t.fixedBy p η) :
    truth cont mark (O.map p) v' η f (D.image p) ↔ truth cont mark O v η f D := by
  have step (ρ : L → Entity) (a) (ha : a ∈ f.atoms) :
      holds cont mark (O.map p) v' η (p ∘ ρ) a ↔ holds cont mark O v η ρ a := by
    have h : ∀ t ∈ a.terms, resolve t η (p ∘ ρ) = p (resolve t η ρ) :=
      fun t ht => resolve_cov (fix a ha t ht) ρ
    cases a with
    | core a => exact atomTrue_map h
    | unary g e op => simp only [holds, h e (by simp [Test.terms]), hv]
    | compare g e t op =>
      simp only [holds, h e (by simp [Test.terms]), h t (by simp [Test.terms]), hv]
  constructor
  · rintro ⟨ρ, mem, ha⟩
    refine ⟨p.symm ∘ ρ, fun x hx => ?_, fun a h => (step _ a h).mp ?_⟩
    · obtain ⟨e, he, eq⟩ := Finset.mem_image.mp (mem x hx)
      simpa [Function.comp, ← eq] using he
    · simpa [Function.comp_def] using ha a h
  · rintro ⟨ρ, mem, ha⟩
    exact ⟨p ∘ ρ, fun x hx => Finset.mem_image_of_mem p (mem x hx),
      fun a h => (step ρ a h).mpr (ha a h)⟩

end Transport

section Validation

variable [DecidableEq L] [DecidableEq P] [DecidableEq R] [DecidableEq C]
  (Γ : Context R C P) (f : Formula S P L R C)

/-- Scale membership and order permissions are checked by the test constructors. -/
def registered : Test S P L R C → Bool
  | .core a => decide (a.registered Γ)
  | .unary .. | .compare .. => true

def valid : Bool :=
  decide ((Γ.Valid ∧ Check.All (boundConds Γ.U)) ∧ η.Admitted Γ ∧ f.locals.Nodup) &&
    f.atoms.all fun a => registered Γ a && a.terms.all fun t =>
      t.scopedIn f.locals && decide (t.AdmittedAt Γ .formula)

def checked (D : Finset Entity) : Option Bool :=
  if valid η Γ f then some (evaluate cont mark O v η D f.atoms f.locals (fun _ => 0))
  else none

theorem checked_true (D : Finset Entity) :
    checked cont mark O v η Γ f D = some true ↔
    valid η Γ f = true ∧ truth cont mark O v η f D := by
  unfold checked
  by_cases ok : valid η Γ f = true
  · have facts := ok
    simp only [valid, Bool.and_eq_true, decide_eq_true_iff, List.all_eq_true] at facts
    have sc : f.Scoped := by
      intro a ha t ht x eq
      subst t
      simpa [Term.scopedIn] using ((facts.2 a ha).2 _ ht).1
    simp only [ok, ite_true, Option.some.injEq, true_and]
    exact x1_t1_2 cont mark O v η D f facts.1.2.2 sc _
  · simp [ok]

end Validation

namespace Inventory

def scale : Scale := ⟨3, by decide, true⟩

def emptyLoad : scale.Value := ⟨0, by decide⟩
def light : scale.Value := ⟨1, by decide⟩
def heavy : scale.Value := ⟨2, by decide⟩

def snapshot (bookOwner : Entity) : Observation Unit Unit where
  live := {1, 2, 3, 4}
  relTarget _ e := if e = 3 then some bookOwner else if e = 4 then some 1 else none
  componentRead _ e := decide (e = 3 ∨ e = 4)

/-- Actor 1 and chest 2 can carry book 3 (mass two) and coin 4 (mass one). -/
def load (o : Observation Unit Unit) : Readings (fun _ : Unit => scale) :=
  fun _ e =>
    if e = 1 ∨ e = 2 then
      let mass := [3, 4].foldl (fun n i =>
        if o.componentRead () i && o.relTarget () i == some e
        then n + (if i = 3 then 2 else 1) else n) 0
      some (if mass = 0 then emptyLoad else if mass ≤ 2 then light else heavy)
    else none

def lightAndEqual : Formula (fun _ : Unit => scale) Unit Unit Unit Unit :=
  ⟨[], [.unary () .actor (.atMost rfl light),
         .compare () .actor (.constant 2) .eq]⟩

def goal (owner : Entity) : Bool :=
  let o := snapshot owner
  evaluate () () o (load o) ⟨1, fun _ => 0, fun _ => 0⟩ ∅
    lightAndEqual.atoms lightAndEqual.locals (fun _ => 0)

theorem transfer : goal 1 = false ∧ goal 2 = true := by decide

def compareIn (input : Entity) (other : Term Unit Unit) (locals : List Unit)
    (domain : Finset Entity := {1, 2, 3, 4}) (firstFalse : Bool := false)
    (limit : Entity := 4) : Option Bool :=
  let o := snapshot 2
  let ctx : Context Unit Unit Unit := ⟨{()}, ∅, {()}, {()}, {1, 2, 3, 4, limit}⟩
  let env : Env Unit := ⟨1, fun _ => input, fun _ => 0⟩
  let f : Planning.Formula (fun _ : Unit => scale) Unit Unit Unit Unit :=
    ⟨locals, (if firstFalse then [.unary () .actor .isUnset] else []) ++
      [.compare () .actor other .eq]⟩
  checked () () o (load o) env ctx f domain

theorem validation :
    compareIn 2 (.input ()) [] = some true ∧
    compareIn 3 (.input ()) [] = some false ∧
    compareIn 5 (.constant 2) [] = none ∧
    compareIn maxIdentity (.constant 2) [] ∅ false maxIdentity = some true ∧
    compareIn 2 (.constant 2) [] ∅ false (maxIdentity + 1) = none ∧
    compareIn 2 (.local ()) [] ∅ true = none ∧
    compareIn 2 (.input ()) [] ∅ true = some false ∧
    compareIn 2 (.local ()) [()] ∅ = some false ∧
    compareIn 2 (.result ()) [()] ∅ = none ∧
    compareIn 2 (.result ()) [] = none ∧
    compareIn 2 (.local ()) [] = none ∧
    compareIn 2 (.local ()) [(), ()] = none ∧
    compareIn 2 (.local ()) [()] = some true := by decide

end Inventory

end Planning

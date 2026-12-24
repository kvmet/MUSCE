import Planning.Evaluation
import L0.Nominal

/-! X1-D2.1 and X1-D2.2. Only Entity roles enter the planning model. -/

namespace Planning

open L0

variable {P E N G L R C : Type} {S : G → Scale}

structure Part (P E : Type) where
  roles : Finset P
  effects : List E

structure Declaration (P E N : Type) where
  guarantees : Part P E
  intent : Part P E
  outcomes : List (N × Part P E)
  exhaustive : Bool

namespace Declaration

variable [DecidableEq P] [DecidableEq N] (d : Declaration P E N)

def joint (extra : Part P E) : Part P E :=
  ⟨d.guarantees.roles ∪ extra.roles, d.guarantees.effects ++ extra.effects⟩

def prediction : Part P E := d.joint d.intent

def row (name : Option N) : Option (Part P E) :=
  name.bind fun n => d.outcomes.lookup n

def resolution (name : Option N) : Option (Part P E) :=
  match d.row name with
  | some part => some (d.joint part)
  | none => if d.exhaustive then none else some d.guarantees

def valid (check : Part P E → Prop) : Prop :=
  (d.exhaustive = true → d.outcomes ≠ []) ∧
  (d.outcomes.map Prod.fst).Nodup ∧ check d.guarantees ∧ check d.prediction ∧
    ∀ row ∈ d.outcomes, check (d.joint row.2)

theorem resolution_guarantees (name : Option N) {part : Part P E}
    (h : d.resolution name = some part) :
    d.guarantees.roles ⊆ part.roles ∧ ∀ e ∈ d.guarantees.effects, e ∈ part.effects := by
  unfold resolution at h
  split at h
  · cases h
    exact ⟨Finset.subset_union_left, fun _ he => List.mem_append_left _ he⟩
  · split at h
    · contradiction
    · cases h
      exact ⟨Finset.Subset.refl _, fun _ he => he⟩

omit [DecidableEq N] in
theorem joint_holds (extra : Part P E) (holds : E → Prop) :
    (∀ e ∈ (d.joint extra).effects, holds e) ↔
    (∀ e ∈ d.guarantees.effects, holds e) ∧ ∀ e ∈ extra.effects, holds e := by
  simp [joint, or_imp, forall_and]

end Declaration

def Part.exact (part : Part P E) (bindings : P → Option Entity) : Prop :=
  ∀ p, (bindings p).isSome = true ↔ p ∈ part.roles

theorem Part.bound {part : Part P E} {bindings : P → Option Entity}
    (h : part.exact bindings) {p : P} (hp : p ∈ part.roles) :
    ∃! e, bindings p = some e := by
  obtain ⟨e, he⟩ := Option.isSome_iff_exists.mp ((h p).mpr hp)
  exact ⟨e, he, fun _ hy => Option.some.inj (hy.symm.trans he)⟩

inductive Change (s : Scale) where
  | set (value : s.Value)
  | clear
  | up (ordered : s.ordered = true)
  | down (ordered : s.ordered = true)

inductive Clause (S : G → Scale) (P L R C : Type) where
  | core (effect : L0.Effect P L R C P)
  | gauge (subject : Term P L) (g : G) (change : Change (S g))

def Clause.admitted [DecidableEq P] [DecidableEq R] [DecidableEq C]
    (ctx : Context R C P) : Clause S P L R C → Prop
  | .core e => e.Admitted ctx
  | .gauge t .. => t.AdmittedAt ctx .effect

def Part.scoped [DecidableEq P] [DecidableEq R] [DecidableEq C]
    (part : Part P (Clause S P L R C)) (ctx : Context R C P) : Prop :=
  part.roles ⊆ ctx.results ∧ ∀ e ∈ part.effects, e.admitted {ctx with results := part.roles}

namespace Change

variable {s : Scale}

def test (a b : Option s.Value) : Change s → Bool
  | .set v => b == some v
  | .clear => b.isNone
  | .up h => a.any fun x => b.any fun y => Comparison.test (.lt h) x y
  | .down h => a.any fun x => b.any fun y => Comparison.test (.gt h) x y

def allowed (born dead : Bool) (effects : List (Change s))
    (a b : Option s.Value) : Bool :=
  (!born || a.isNone) && (!dead || b.isNone) && effects.all (test a b)

def compatible (born dead : Bool) (effects : List (Change s)) : Bool :=
  decide (∃ a : Option s.Value, ∃ b : Option s.Value, allowed born dead effects a b = true)

theorem compatible_iff (born dead : Bool) (effects : List (Change s)) :
    compatible born dead effects = true ↔
      ∃ a b : Option s.Value, (born = true → a = none) ∧ (dead = true → b = none) ∧
        ∀ e ∈ effects, test a b e = true := by
  unfold compatible
  rw [decide_eq_true_iff]
  refine exists_congr fun a => exists_congr fun b => ?_
  cases born <;> cases dead <;> simp [allowed, List.all_eq_true, and_assoc]

end Change

structure Resolution (S : G → Scale) (P R C : Type) where
  actor : Entity
  inputs : P → Entity
  bindings : P → Option Entity
  final : Observation R C
  pre : Readings S
  post : Readings S

/-- Scope and exactness ensure every referenced result has a binding. -/
def Resolution.env (r : Resolution S P R C) : Env P :=
  ⟨r.actor, r.inputs, fun p => (r.bindings p).getD 0⟩

def Clause.holds [DecidableEq R] [DecidableEq C] (native : Native R C)
    (r : Resolution S P R C) : Clause S P L R C → Prop
  | .core effect =>
    L0.clause native.idComp native.alias_of native.containment native.marker
      r.final r.env.resultVal (resolveEffect r.env (fun _ => 0) effect)
  | .gauge t g change =>
    let e := resolve t r.env (fun _ => 0)
    change.test (r.pre g e) (r.post g e) = true

section Promises

variable [DecidableEq P] [DecidableEq N] [DecidableEq R] [DecidableEq C]

def Declaration.accepts (d : Declaration P (Clause S P L R C) N)
    (name : Option N) (native : Native R C) (r : Resolution S P R C) : Prop :=
  ∃ part, d.resolution name = some part ∧ part.exact r.bindings ∧
    ∀ e ∈ part.effects, e.holds native r

theorem Declaration.promised {d : Declaration P (Clause S P L R C) N}
    {name : Option N} {native : Native R C} {r : Resolution S P R C}
    (ok : d.accepts name native r) :
    (∀ p ∈ d.guarantees.roles, r.bindings p = some (r.env.resultVal p)) ∧
    ∀ e ∈ d.guarantees.effects, e.holds native r := by
  obtain ⟨part, selected, bindingsOk, effectsOk⟩ := ok
  obtain ⟨roles, effects⟩ := d.resolution_guarantees name selected
  refine ⟨?_, fun e he => effectsOk e (effects e he)⟩
  intro p hp
  obtain ⟨e, he, _⟩ := Part.bound bindingsOk (roles hp)
  simp [Resolution.env, he]

end Promises

namespace Examples

def craft : Declaration Nat Nat Nat :=
  ⟨⟨{0}, [0]⟩, ⟨{1}, [1]⟩, [(1, ⟨{1}, [1]⟩), (2, ⟨{1}, [1, 2]⟩), (3, ⟨{2}, [3]⟩)], false⟩

def roles (d : Declaration Nat Nat Nat) (n : Option Nat) :=
  (d.resolution n).map Part.roles

theorem crafting :
    craft.prediction.roles = {0, 1} ∧
    roles craft (some 1) = some {0, 1} ∧ roles craft (some 2) = some {0, 1} ∧
    roles craft (some 3) = some {0, 2} ∧ roles craft none = some {0} ∧
    roles craft (some 4) = some {0} ∧
    roles {craft with exhaustive := true} (some 4) = none ∧
    roles {craft with exhaustive := true} none = none := by decide

open Inventory Change

def returnedLoad : Declaration Unit (Clause (fun _ : Unit => scale) Unit Unit Unit Unit) Unit :=
  ⟨⟨{()}, [.gauge (.result ()) () (.set heavy)]⟩, ⟨∅, []⟩, [], false⟩

def report (result : Option Entity) : Resolution (fun _ : Unit => scale) Unit Unit Unit :=
  ⟨2, fun _ => 2, fun _ => result, snapshot 1, load (snapshot 2), load (snapshot 1)⟩

theorem reported_load (native : Native Unit Unit) :
    returnedLoad.accepts none native (report (some 1)) ∧
    ¬ returnedLoad.accepts none native (report (some 2)) ∧
    ¬ returnedLoad.accepts none native (report none) := by
  refine ⟨⟨returnedLoad.guarantees, rfl, ?_, ?_⟩, ?_, ?_⟩
  · intro p
    cases p
    exact iff_of_true rfl (Finset.mem_singleton_self ())
  · intro e he
    simp only [returnedLoad, List.mem_singleton] at he
    subst e
    rfl
  · intro h
    have bad := (Declaration.promised h).2 (.gauge (.result ()) () (.set heavy))
      (List.mem_singleton_self _)
    change false = true at bad
    contradiction
  · intro h
    have bad := (Declaration.promised h).1 () (Finset.mem_singleton_self _)
    cases bad

theorem healing :
    compatible false false [up (s := scale) rfl, set light] = true ∧
    compatible false false [up (s := scale) rfl, set emptyLoad] = false ∧
    compatible false false [down (s := scale) rfl, set emptyLoad] = true ∧
    compatible false false [up (s := scale) rfl, down rfl] = false ∧
    compatible true false [up (s := scale) rfl] = false ∧
    compatible false true [clear (s := scale)] = true := by decide

end Examples
end Planning

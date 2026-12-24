import Planning.Contracts

/-! X1-D2.3. Template defaults seed a birth before native repairs. -/

namespace Planning
open L0

variable {P L R C G T : Type} {V : C → Type} {S : G → Scale}

/-- A template holds typed components. A fixed field projects the same value used at spawn. -/
structure Template (R : Type) (V : C → Type) (S : G → Scale) where
  component : (c : C) → Option (V c)
  link : R → Option Entity
  reading : (g : G) → Option (S g).Value

namespace Template

def empty : Template R V S := ⟨fun _ => none, fun _ => none, fun _ => none⟩

def valid (t : Template R V S) (registered : Finset C) (relations : Finset R)
    (opaqueIds : Finset G) (live : Finset Entity) : Prop :=
  (∀ c, (t.component c).isSome → c ∈ registered) ∧
  (∀ r target, t.link r = some target → r ∈ relations ∧ target ∈ live) ∧
  (∀ g, (t.reading g).isSome → g ∈ opaqueIds)

def assigned (part : Part P (Clause S P L R C)) (templates : P → Option T)
    (lookup : T → Option (Template R V S)) : Prop :=
  ∀ p id, templates p = some id →
    Clause.core (.create p) ∈ part.effects ∧ (lookup id).isSome

def expand (lookup : T → Option (Template R V S)) : Option T → Option (Template R V S)
  | none => some empty
  | some id => lookup id

theorem expansion {part : Part P (Clause S P L R C)} {templates : P → Option T}
    {lookup : T → Option (Template R V S)} (h : assigned part templates lookup) (p : P) :
    (expand lookup (templates p)).isSome = true ∧
    expand lookup (templates p) = (templates p).elim (some empty) lookup ∧
    (Clause.core (.create p) ∉ part.effects → expand lookup (templates p) = some empty) := by
  cases hp : templates p with
  | none => exact ⟨rfl, rfl, fun _ => rfl⟩
  | some id =>
    obtain ⟨created, registered⟩ := h p id hp
    exact ⟨registered, rfl, fun absent => False.elim (absent created)⟩

/-- The outer option distinguishes an omitted assignment from an explicit clear. -/
def seed {α : Type} (initial : Option α) (assignment : Option (Option α)) : Option α :=
  assignment.getD initial

theorem defaults {α : Type} (initial value : Option α) :
    seed initial none = initial ∧ seed initial (some value) = value := ⟨rfl, rfl⟩

def fixed (t : Template R V S) (c : C) {α : Type} (project : V c → α) : Option α :=
  (t.component c).map project

theorem fixed_available (t : Template R V S) (c : C) {α : Type} (project : V c → α) :
    (t.fixed c project).isSome = (t.component c).isSome := by
  cases h : t.component c <;> simp [fixed, h]

/-- Only the initial target is pinned by a default. A repair can change it. -/
def linkHolds (present : Bool) (written : Option (Option Entity)) (actual : Option Entity) : Prop :=
  (present = true → actual.isSome = true) ∧ ∀ v, written = some v → actual = v

theorem detach (target : Entity) :
    seed (some target) none = some target ∧
    linkHolds false none none ∧ ¬ linkHolds true none none ∧
    ¬ linkHolds false (some (some target)) none := by
  simp [seed, linkHolds]

def install (prior : Entity → Template R V S) (born : Entity) (t : Template R V S)
    (subject : Entity) : Template R V S :=
  if subject = born then t else prior subject

theorem independent (prior : Entity → Template R V S) (a b : Entity) (h : a ≠ b)
    (t u : Template R V S) :
    install (install prior a t) b u a = t ∧ install (install prior a t) b u b = u := by
  simp [install, h]

open Inventory

def book : Template Unit (fun _ : Unit => Nat) (fun _ : Unit => scale) :=
  ⟨fun _ => some 2, fun _ => some 1, fun _ => none⟩

theorem inventory :
    book.valid {()} {()} ∅ {1} ∧ ¬ book.valid {()} {()} ∅ ∅ ∧
    book.fixed () (fun mass => mass) = some 2 ∧
    seed (book.link ()) (some (some 3)) = some 3 ∧
    seed (book.link ()) (some none) = none := by
  simp [book, valid, fixed, seed]

end Template
end Planning

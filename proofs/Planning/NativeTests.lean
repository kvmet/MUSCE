import Planning.Transition

/-! A newborn inside a chest whose parent is the room. -/

namespace Planning.NativeTests
open L0

abbrev Kind := Fin 3
abbrev values := fun _ : Kind => Unit
abbrev scales := fun _ : Unit => Inventory.scale

def native (policy : Cascade) : Native Kind Kind :=
  ⟨0, fun r => if r = 0 then some 1 else none, 1, 2, 0, 2,
    fun r => ⟨if r = 0 then policy else .detach, true⟩⟩

def world : Observation Kind Kind :=
  ⟨{1, 2}, fun r e => if r = 0 ∧ e = 2 then some 1 else none,
    fun c e => decide (c = 0 ∧ (e = 1 ∨ e = 2) ∨ c = 1 ∧ e = 2 ∨ c = 2 ∧ e = 1)⟩

def item : Template Kind values scales :=
  ⟨fun c => if c = 2 then some () else none,
    fun r => if r = 0 then some 2 else none, fun _ => none⟩

def birth (effects : List (ResolvedEffect Kind Kind Unit)) : Patch Kind Unit values scales :=
  ⟨world, .create () :: effects, fun _ => 3, {3}, fun _ => some item⟩

def targets (policy : Cascade) (effects : List (ResolvedEffect Kind Kind Unit)) :=
  ((birth effects).enumerate (native policy) [0, 1, 2] [0, 1, 2]).map fun o => o.relTarget 0 3

#guard targets .detach [] == [some 2]
#guard targets .detach [.setComponent 3 1] == [some 2]
#guard targets .detach [.clearRelation 3 0] == [none]
#guard targets .detach [.setRelation 3 0 1] == [some 1]
#guard targets .detach [.destroy 2] == [none]
#guard targets .detach [.destroy 2, .setComponent 3 1] == []
#guard targets .reparent [.destroy 2, .setComponent 3 1] == [some 1]
#guard targets .reparent [.destroy 2, .setRelation 3 0 2] == []
#guard targets .despawnSources [.destroy 2] == []

def marker (effects : List (ResolvedEffect Kind Kind Unit)) :=
  ((birth effects).enumerate (native .detach) [0, 1, 2] [0, 1, 2]).map fun o => o.componentRead 2 3

#guard marker [] == [true]
#guard marker [.removeComponent 3 2] == [false]
#guard marker [.removeComponent 3 2, .setComponent 3 2] == []

def craft (subject : Term Bool Unit) : Transition.Step Unit Bool Unit Kind values scales where
  label := ⟨(), []⟩
  actor := 1
  inputs := fun _ => 1
  known := ∅
  witnesses := ∅
  prediction := ⟨{true, false}, [.core (.create true), .core (.setComponent subject 1)]⟩
  templates q := if q then some item else none
  declarationFilter := ⟨[], []⟩
  requestFilter := ⟨[], []⟩

theorem pin_scope :
    Transition.pinned (craft (.result true)) (native .detach) ∧
    ¬ Transition.pinned (craft (.result false)) (native .detach) := by
  simp [Transition.pinned, craft, native, item]

end Planning.NativeTests

import Planning.Fixed
import Planning.ReaderTests

/-! Mass and Load after native repair. Book 4 and coin 5 start in pack 1. -/

namespace Planning.FixedTests
open L0 Modeled Transition Inventory ReaderTests

def components : List Component := [.id, .room, .pack, .item, .mass]

local instance : Fintype Component :=
  ⟨components.toFinset, by intro c; cases c <;> decide⟩

def cascading : Model (Fin 3) Fields Fields scales :=
  { model with native := { model.native with mt := fun _ => ⟨.despawnSources, true⟩ } }

abbrev Effect := ResolvedEffect (Fin 3) Component Unit

def gift (mass : Option Nat) : Template (Fin 3) Fields scales where
  component c := match c with
    | .mass => mass
    | .item => some 1
    | _ => none
  link r := if r = 0 then some 2 else none
  reading _ := none

def edit (effects : List Effect) : Patch (Fin 3) Unit Fields scales :=
  ⟨(packs 1).core, effects, fun _ => 7, ∅, fun _ => none⟩

def birth (mass : Option Nat) (effects : List Effect) : Patch (Fin 3) Unit Fields scales :=
  { edit (.create () :: effects) with births := {7}, template := fun _ => some (gift mass) }

def repaired (p : Patch (Fin 3) Unit Fields scales) :=
  p.enumerate cascading.native [0, 1, 2] components

def successors (p : Patch (Fin 3) Unit Fields scales) :=
  (repaired p).filterMap fun core =>
    (constructFixed p cascading (packs 1) core).map fun fixed => { packs 1 with core, fixed }

def rejectedByFixed (p : Patch (Fin 3) Unit Fields scales) :=
  !(repaired p).isEmpty && (successors p).isEmpty

def masses (p : Patch (Fin 3) Unit Fields scales) (e : Entity) :=
  (successors p).map fun node => node.fixed .mass e

#guard masses (edit [.setComponent 4 .mass]) 4 == [some 2]
#guard rejectedByFixed (edit [.removeComponent 4 .mass])
#guard rejectedByFixed (edit [.setComponent 5 .mass])
#guard masses (edit [.removeComponent 4 .item]) 4 == [some 2]
#guard masses (edit [.destroy 4]) 4 == [none]
#guard masses (edit [.destroy 1]) 4 == [none]
#guard masses (edit [.removeComponent 4 .mass, .destroy 1]) 4 == [none]

#guard masses (birth (some 3) []) 7 == [some 3]
#guard masses (birth (some 3) [.removeComponent 7 .mass]) 7 == [none]
#guard masses (birth none []) 7 == [none]
#guard rejectedByFixed (birth none [.setComponent 7 .mass])

#guard (successors (edit [.setRelation 4 0 2])).map (fun node =>
  (readings cascading node .load 1, readings cascading node .load 2)) == [(some light, some light)]
#guard (successors (birth (some 3) [])).map (fun node => readings cascading node .load 2) ==
  [some heavy]

end Planning.FixedTests

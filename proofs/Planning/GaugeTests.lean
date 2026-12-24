import Planning.Gauges

/-! Two levels can fall independently. Equality tests both final readings. -/

namespace Planning.GaugeTests
open L0 Modeled Transition

abbrev Gauge := Fin 3
abbrev level : Gauge := 0
abbrev heat : Gauge := 1
abbrev equal : Gauge := 2

def scales (g : Gauge) : Scale :=
  if g = equal then ⟨1, by decide, false⟩ else ⟨4, by decide, true⟩

abbrev Fields := fun _ : Bool => Unit
abbrev World := Node (Fin 3) Fields scales
abbrev Effect := Clause scales Unit Unit (Fin 3) Bool

abbrev readers : Readers scales where
  Base g := Entity → Option (scales g).Value
  rank g := g.val
  deps g := if g = equal then {level} else ∅
  earlier := by
    intro g d h
    split at h
    · simp only [Finset.mem_singleton] at h
      subst d g
      decide
    · simp at h
  Input g := if g = equal then Option (Fin 4) × Option (Fin 4) else Option (scales g).Value
  gather g base e read := by
    split
    next h =>
      let get := read ⟨level, by simp [h]⟩
      exact (get e, get 2)
    next => exact base e
  run g _ input := by
    split at input
    next h =>
      subst g
      exact if input.1 == input.2 then some (0 : Fin 1) else none
    next => exact input

abbrev model : Model (Fin 3) Fields Fields scales where
  native := ⟨false, fun _ => none, 1, 2, 0, true, fun _ => ⟨.detach, true⟩⟩
  tracked := ∅
  project _ := id
  isOpaque g := g != equal
  readers := readers
  base v := v.opaqueValues

theorem conforms : Gauges.Conforms model := by
  intro n g e op
  have ne : g ≠ equal := by simpa [model] using op
  rw [readings, Readers.read]
  by_cases live : e ∈ n.core.live <;> simp [ne, view, projection, live]

def full (g : Gauge) : Option (scales g).Value :=
  if h : g = equal then none else some ⟨3, by simp [scales, h]⟩

def world (live : Finset Entity) : World where
  core := ⟨live, fun _ _ => none, fun c e => !c && decide (e ∈ live)⟩
  fixed _ _ := none
  initial g _ := full g
  edits _ _ := none

def parent : State (Fin 3) Unit Unit Fields scales := ⟨world {1, 2}, 3, []⟩
def env : Env Unit := ⟨1, fun _ => 2, fun _ => 3⟩

def action (effects : List Effect) : Step Unit Unit Unit (Fin 3) Fields scales where
  label := ⟨(), []⟩
  actor := env.actor
  inputs := env.inputVal
  known := {1, 2}
  witnesses := ∅
  prediction := ⟨∅, effects⟩
  templates _ := none
  declarationFilter := ⟨[], []⟩
  requestFilter := ⟨[], []⟩

def run (effects : List Effect) (live : Finset Entity := {1, 2}) :=
  Gauges.enumerate (action effects) env model parent (world live)

def down (subject : Term Unit Unit) : Effect := .gauge subject level (.down rfl)

def levels (nodes : List World) : List (Option (Fin 4) × Option (Fin 4)) :=
  nodes.map fun n => (readings model n level 1, readings model n level 2)

def both := [down (.constant 2), down .actor]
def requireEqual : Effect := .gauge .actor equal (.set (0 : Fin 1))

#guard levels (run both) ==
  [(some 2, some 2), (some 2, some 1), (some 2, some 0),
   (some 1, some 2), (some 1, some 1), (some 1, some 0),
   (some 0, some 2), (some 0, some 1), (some 0, some 0)]
#guard levels (run (requireEqual :: both)) ==
  [(some 2, some 2), (some 1, some 1), (some 0, some 0)]

#guard levels (run []) == [(some 3, some 3)]
#guard levels (run [requireEqual]) == [(some 3, some 3)]
#guard (run [.gauge .actor equal .clear]).isEmpty
#guard (run [requireEqual, down .actor]).isEmpty
#guard levels (run [down .actor, down (.constant 1)]) ==
  [(some 2, some 3), (some 1, some 3), (some 0, some 3)]
#guard levels (run [down .actor, .gauge (.constant 1) level (.set (1 : Fin 4))]) ==
  [(some 1, some 3)]
#guard (run [down .actor, .gauge (.constant 1) level .clear]).isEmpty
#guard levels (run [.gauge .actor level .clear]) == [(none, some 3)]
#guard levels (run [.gauge .actor level .clear] {2}) == [(none, some 3)]
#guard (run [down .actor] {2}).isEmpty
#guard (run [requireEqual] {2}).isEmpty
#guard levels (run [.gauge .actor equal .clear] {2}) == [(none, some 3)]

def ordered : List Effect := [.gauge .actor heat (.down rfl), down .actor, down (.constant 1)]
#guard Gauges.slots (action ordered) env model == [(1, level), (1, heat)]

def continueFrom (value : Option (Fin 4)) (effects : List Effect) :=
  let edits := Function.update parent.node.edits level
    (Function.update (parent.node.edits level) 1 (some value))
  let node := { parent.node with edits }
  levels (Gauges.enumerate (action effects) env model { parent with node } parent.node)

#guard continueFrom none [] == [(none, some 3)]
#guard (continueFrom none [.gauge .actor level (.up rfl)]).isEmpty
#guard continueFrom (some 0) [.gauge .actor level (.up rfl)] ==
  [(some 1, some 3), (some 2, some 3), (some 3, some 3)]

def born (effects : List Effect) : List (Option (Fin 4)) :=
  let gift : Template (Fin 3) Fields scales := { Template.empty (S := scales) with
    reading := fun g => if h : g = level then some ⟨2, by rw [h]; decide⟩ else none }
  let step := { action effects with
    prediction := ⟨{()}, .core (.create ()) :: effects⟩
    templates := fun _ => some gift }
  (Gauges.enumerate step env model parent (world {1, 2, 3})).map fun n =>
    readings model n level 3

#guard born [] == [some 2]
#guard born [.gauge (.result ()) level .clear] == [none]
#guard born [.gauge (.constant 3) level (.set (1 : Fin 4))] == [some 1]
#guard (born [down (.result ())]).isEmpty

end Planning.GaugeTests

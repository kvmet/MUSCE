import Planning.GuardBinding

namespace Planning.Search.GuardBinding.Tests
open L0

abbrev scales := fun _ : Unit => Inventory.scale
abbrev Guard := Condition scales Unit Bool Unit Unit

def node : Observation Unit Unit :=
  ⟨{1, 2, 3, 4}, fun _ e => if e < 3 then some (e + 1) else none, fun _ e => e == 3⟩

def chain : Guard := ⟨⟨[true, false], [
    .core (.relIs (.local true) () (.local false)),
    .core (.relIs .actor () (.local true)),
    .core (.locIs (.input ()) (.local false))]⟩, some {2, 3}⟩

def mixed : Guard := ⟨⟨[], [
    .core (.relIs .actor () (.input ())),
    .compare () .actor (.input ()) .eq]⟩, none⟩

#guard ([chain, mixed, chain].takeWhile gaugeFree).length == 1
#guard permits () () node 1 (fun _ => none) () 1 chain
#guard !(permits () () node 1 (fun _ => none) () 4 chain)

def domain : List (PlanArgument Unit) :=
  [.known 2, .known 4, .known 1, .known 2, .resultRef 0 ()]

#guard enumerate (fun _ x => match x with
    | .known e => permits () () node 1 (fun _ => none) () e chain
    | .resultRef .. => true) [] [domain] ==
  [[.known 2], [.known 1], [.known 2], [.resultRef 0 ()]]

end Planning.Search.GuardBinding.Tests

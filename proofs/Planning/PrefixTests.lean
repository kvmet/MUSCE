import Planning.Prefix

namespace Planning.Search.Prefix.Tests
open L0

abbrev scales := fun _ : Unit => Inventory.scale
abbrev Check := Test scales Bool Unit Unit Unit

def node : Observation Unit Unit :=
  ⟨{1, 2, 3}, fun _ e => if e == 1 then some 2 else none, fun _ e => e == 3⟩

def check (k : Nat) (a : Check) : Bool :=
  passes () () node [true, false] k ⟨1, fun b => if b then 1 else 3, fun _ => 2⟩ a

#guard !(check 0 (.core (.distinct .actor .actor)))
#guard check 0 (.core (.distinct .actor (.input true)))
#guard !(check 1 (.core (.distinct .actor (.input true))))
#guard check 2 (.core (.distinct .actor (.input true)))
#guard check 1 (.core (.relIs (.input true) () (.input false)))
#guard !(check 2 (.core (.relIs (.input true) () (.input false))))
#guard check 1 (.core (.distinct (.local ()) (.input true)))
#guard !(ready [true, false] 1 (.result false : Term Bool Unit))

end Planning.Search.Prefix.Tests

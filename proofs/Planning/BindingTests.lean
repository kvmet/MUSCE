import Planning.Bindings

/-! Small intervals at the end of the allocator exercise every remaining frontier. -/

namespace Planning.BindingTests
open L0 Results Transition

abbrev values := fun _ : Unit => Unit
abbrev scales := fun _ : Unit => Inventory.scale
abbrev Action := Step Unit Bool Unit Unit values scales

def pre : Predecessor scales Bool Unit Unit where
  core := ⟨{1, 2}, fun _ _ => none, fun _ e => decide (e = 1 ∨ e = 2)⟩
  readings _ _ := none
  actor := 1
  inputs _ := 1
  known := {1}
  witnesses := {1}
  containment := ()
  marker := ()

def action (roles : Finset Bool) (births : List Bool) : Action where
  label := ⟨(), []⟩
  actor := pre.actor
  inputs := pre.inputs
  known := pre.known
  witnesses := pre.witnesses
  prediction := ⟨roles, births.map fun q => .core (.create q)⟩
  templates _ := none
  declarationFilter := ⟨[], []⟩
  requestFilter := ⟨[], []⟩

def lastId := maxIdentity - 1
def firstId := maxIdentity - 2

def pairs (s : Action) (roles : List Bool) (domain : Binding Bool → Bool → List Entity)
    (start : Entity) :=
  (bindings s pre roles (fun _ => domain) start).map fun (finish, b) => (finish, b true, b false)

def emptyDomain (_ : Binding Bool) (_ : Bool) : List Entity := []

#guard pairs (action ∅ []) [] emptyDomain lastId ==
  [(lastId, none, none), (maxIdentity, none, none)]
#guard pairs (action {true} [true]) [] emptyDomain maxIdentity == []
#guard pairs (action {true} [true, true]) [] emptyDomain lastId ==
  [(maxIdentity, some lastId, none)]
#guard pairs (action {true, false} [true, false]) [] emptyDomain lastId == []
#guard pairs (action {true, false} [true, false]) [] emptyDomain firstId ==
  [(maxIdentity, some firstId, some lastId), (maxIdentity, some lastId, some firstId)]
#guard pairs (action {true} [true]) [] emptyDomain firstId ==
  [(lastId, some firstId, none), (maxIdentity, some firstId, none),
   (maxIdentity, some lastId, none)]

#guard (bindings (action ∅ []) { pre with core := { pre.core with live := {maxIdentity} } }
  [] (fun _ => emptyDomain) maxIdentity).isEmpty

def mixed := action {true, false} [true]

#guard pairs mixed [false] emptyDomain lastId == []
#guard pairs mixed [false] (fun seed _ => (seed true).toList) lastId ==
  [(maxIdentity, some lastId, some lastId)]
#guard pairs (action {true, false} []) [true, false] (fun _ _ => [maxIdentity]) maxIdentity ==
  [(maxIdentity, some maxIdentity, some maxIdentity)]

#guard pairs (action {true} []) [true] (fun _ _ => [0, 1]) maxIdentity ==
  [(maxIdentity, some 0, none), (maxIdentity, some 1, none)]

def filtered : Action := { mixed with
  declarationFilter := ⟨[], [.core (.existsE (.result true) false),
    .core (.existsE (.result false) true)]⟩
  requestFilter := ⟨[], [.core (.distinct .actor (.result false))]⟩ }

#guard pairs filtered [false] (fun _ _ => [1, 2, lastId]) lastId ==
  [(maxIdentity, some lastId, some 2)]

theorem alias_exact (start finish : Entity) (b : Binding Bool) :
    let provider := fun (_ : Predecessor scales Bool Unit Unit) (seed : Binding Bool) (_ : Bool) =>
      (seed true).toList
    (finish, b) ∈ bindings mixed pre [false] provider start ↔
      eligible mixed pre start finish b ∧ offered mixed pre [false] provider b := by
  intro provider
  have scope : BindingScope mixed [false] := by
    constructor
    · intro q h
      cases q <;> simp [mixed, action]
    · simp
    · intro q
      cases q <;> simp [mixed, action, created]
    · simp [admitted, Formula.Scoped, mixed, action]
    · simp [admitted, Formula.Scoped, mixed, action]
  apply bindings_exact _ _ _ _ scope
  intro cert seed hs _ _ e he
  have inside := ((mem_allocations mixed start finish seed).mp hs).1
  obtain ⟨v, hv, eq⟩ := inside true (by simp [created, mixed, action])
  simp [provider, eq] at he
  subst e
  exact Finset.mem_Icc.mpr ⟨Nat.zero_le _, (Finset.mem_Ico.mp hv).2.le.trans cert.2⟩

end Planning.BindingTests

import Planning.Successors

/-! Create a book in a selected pack, then move the same book back. -/

namespace Planning.SuccessorTests
open L0 Modeled Transition Results Inventory

abbrev Kind := Fin 3
abbrev Fields := fun _ : Kind => Nat
abbrev scales := fun _ : Bool => scale
abbrev Action := Step Bool Bool Unit Kind Fields scales
abbrev Scene := State Kind Bool Bool Fields scales
abbrev book := true
abbrev recipient := false
abbrev mass : Kind := 1
abbrev loadGauge := true
abbrev charge := false

def vocab : Vocabulary Kind Kind :=
  ⟨[0, 1, 2], [0, 1, 2], by decide, by decide⟩

def total (v : View Kind Fields scales) (e : Entity) :=
  ((v.core.live.sort (· ≤ ·)).map fun x =>
    if v.core.relTarget 0 x == some e then (v.fixed mass x).getD 0 else 0).sum

abbrev readers : Readers scales where
  Base _ := View Kind Fields scales
  rank _ := 0
  deps _ := ∅
  earlier := by simp
  Input g := match g with
    | true => Nat
    | false => Option scale.Value
  gather
    | true, v, e, _ => total v e
    | false, v, e, _ => v.opaqueValues charge e
  run
    | true, _, m => some (if m = 0 then emptyLoad else if m ≤ 2 then light else heavy)
    | false, _, value => value

abbrev model : Model Kind Fields Fields scales where
  native := ⟨0, fun _ => none, 1, 2, 0, 2, fun _ => ⟨.detach, true⟩⟩
  tracked := {mass}
  project _ := id
  isOpaque g := !g
  readers := readers
  base v _ := v

/-- Only the last ID remains available, so the full frontier loop is small. -/
def lastId := maxIdentity - 1

def start : Scene where
  node := {
    core := ⟨{1, 2}, fun _ _ => none, fun c e => c == 0 && (e == 1 || e == 2)⟩
    fixed _ _ := none
    initial g e := if g == charge && e == 1 then some heavy else none
    edits _ _ := none }
  frontier := lastId
  trace := []

def gift (target : Entity) (weight : Nat) : Template Kind Fields scales where
  component c := if c = mass then some weight else none
  link r := if r = 0 then some target else none
  reading _ := none

def craft (target : Entity) (weight : Nat) : Action where
  label := ⟨true, []⟩
  actor := 1
  inputs _ := 1
  known := {1, 2}
  witnesses := ∅
  prediction := ⟨{book, recipient}, [.core (.create book),
    .core (.setRelation (.result book) 0 (.result recipient)),
    .gauge .actor charge (.down rfl), .gauge (.result recipient) loadGauge (.set heavy)]⟩
  templates q := if q = book then some (gift target weight) else none
  declarationFilter := ⟨[], [.unary loadGauge (.result recipient) (.isValue emptyLoad)]⟩
  requestFilter := ⟨[], [.core (.distinct .actor (.result recipient))]⟩

def run (step : Action) (candidates : List Entity) :=
  successors model step start vocab [recipient] (fun _ _ _ => candidates)

def made := run (craft 1 3) [1, 2, 3]

def history (s : Scene) :=
  s.trace.map fun (label, b) => (label.affordance, b book, b recipient)

#guard made.map history == [[(true, some lastId, some 2)], [(true, some lastId, some 2)]]
#guard made.map (fun s => readings model s.node charge 1) == [some light, some emptyLoad]
#guard made.all (fun s => s.frontier == maxIdentity && s.node.fixed mass lastId == some 3 &&
  s.node.core.relTarget 0 lastId == some 2 && readings model s.node loadGauge 2 == some heavy)
#guard (run (craft 3 3) [2]).isEmpty
#guard (run (craft 1 2) [2]).isEmpty
#guard (run (craft 1 3) []).isEmpty
#guard (run (craft 1 3) [1]).isEmpty

#guard (run { craft 1 3 with
  declarationFilter := ⟨[], [.unary loadGauge (.result recipient) (.isValue heavy)]⟩ } [2]).isEmpty

def moveBack (id : Entity) : Action where
  label := ⟨false, [.resultRef 0 book]⟩
  actor := 1
  inputs _ := id
  known := {1, 2}
  witnesses := ∅
  prediction := ⟨∅, [.core (.setRelation (.input book) 0 .actor),
    .gauge .actor loadGauge (.set heavy), .gauge (.constant 2) loadGauge (.set emptyLoad)]⟩
  templates _ := none
  declarationFilter := ⟨[], []⟩
  requestFilter := ⟨[], []⟩

def follow (action : Entity → Action) (s : Scene) :=
  match s.trace[0]?.bind (fun (_, b) => b book) with
  | none => []
  | some id => successors model (action id) s vocab [] (fun _ _ _ => [])

def returned := made.flatMap (follow moveBack)

#guard returned.map history ==
  List.replicate 2 [(true, some lastId, some 2), (false, none, none)]
#guard returned.all (fun s => s.node.fixed mass lastId == some 3 &&
  s.node.core.relTarget 0 lastId == some 1 && readings model s.node loadGauge 1 == some heavy &&
  readings model s.node loadGauge 2 == some emptyLoad)
#guard returned.map (fun s => readings model s.node charge 1) == [some light, some emptyLoad]
#guard (made.flatMap (follow fun id => { moveBack id with
  prediction := ⟨∅, [.core (.removeComponent (.input book) mass)]⟩ })).isEmpty

theorem craft_inputs : FrameInputs model start := by
  constructor
  · intro n g e op
    cases g
    · rw [readings, Readers.read]
      by_cases live : e ∈ n.core.live <;> simp [view, projection, live, charge]
    · contradiction
  · intro c hc
    simp at hc
    subst c
    exact ⟨by decide, by simp⟩
  · intro c hc e _
    simp at hc
    subst c
    simp [start, mass]

theorem craft_scope : BindingScope (craft 1 3) [recipient] := by
  constructor
  · intro q h
    cases q <;> simp [craft, book, recipient]
  · simp
  · intro q
    cases q <;> simp [craft, book, recipient, created]
  · simp [admitted, Formula.Scoped, Test.terms, craft]
  · simp [admitted, Formula.Scoped, Test.terms, Atom.terms, craft]

theorem craft_ready {s : Scene} (out : s ∈ made) :
    s.node.core.Coherent model.native ∧ FrontierAt s.frontier s.node.core ∧ FrameInputs model s := by
  have assigned : ∀ q t, (craft 1 3).templates q = some t → q ∈ created (craft 1 3) := by
    intro q t ht
    cases q <;> simp_all [craft, created, book]
  have bounded : Bounded model (craft 1 3) start [recipient] (fun _ _ _ => [1, 2, 3]) := by
    intro _ _ _ _ _ _ e he
    rw [identities, Finset.mem_Icc]
    simp only [List.mem_cons, List.not_mem_nil, or_false] at he
    rcases he with rfl | rfl | rfl <;> decide
  have h := successor_preserves model (craft 1 3) start vocab [recipient] _
    craft_scope assigned craft_inputs bounded rfl (by decide) out
  exact ⟨h.1, h.2.1, h.2.2.1⟩

end Planning.SuccessorTests

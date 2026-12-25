import Planning.Planner

/-! One label with two different successor prices, followed by a distinct plan. -/

namespace Planning.Guided.Tests

def graph : Search Nat Bool where
  model := {
    goal n := n ≠ 0
    edge n a y := n = 0 ∧ (a, y) ∈ [(true, 1), (true, 2), (false, 3)]
    weight _ _ y := if y = 1 then 9 else if y = 2 then 6 else 1 }
  children n := if n = 0 then [(true, 1), (true, 2), (false, 3)] else []
  goal n := n != 0
  root := 0
  horizon := 1
  estimate x := x.node * 10
  validationWork := 2
  goalWork _ := 1
  expansionWork _ := 1

def trial (cap : Option Nat) (improve engine : Nat) (search := 100)
    (fault : Fault String := reliable) :=
  let cfg := Config.mk cap improve 1
  run cfg ⟨engine, search⟩ fault {} (program cfg graph)

def result (cap : Option Nat) (improve engine : Nat) :=
  let r := trial cap improve engine
  match answer r with
  | .route w why => some (w.2, why, r.1.book.seen.length)
  | _ => none

#guard result none 100 100 == some (1, .empty, 0)
#guard result (some 1) 100 100 == some (9, .cap, 1)
#guard result (some 2) 100 100 == some (1, .cap, 2)
#guard result (some 2) 0 100 == some (9, .improvement, 1)
#guard result (some 2) 9 100 == some (9, .improvement, 1)
#guard result (some 2) 10 100 == some (6, .improvement, 1)
#guard result (some 2) 18 100 == some (6, .improvement, 1)
#guard result (some 2) 19 100 == some (1, .cap, 2)
#guard result (some 2) 100 36 == some (9, .engine, 1)

def fails : Fault String := fun _ op => if op == .count then some "count" else none

#guard match answer (trial (some 2) 100 35 35 fails) with
  | .exhausted .engine => true
  | _ => false
#guard match answer (trial (some 2) 100 100 35 fails) with
  | .exhausted .search => true
  | _ => false
#guard match answer (trial (some 2) 100 100 100 (fun n op =>
    if n ≥ 36 then fails n op else none)) with
  | .error "count" => true
  | _ => false

def equal : Search Nat Bool :=
  {graph with model := {graph.model with weight := fun _ _ _ => 1}, estimate := fun _ => 0}

#guard match answer (run ⟨none, 100, 1⟩ ⟨100, 100⟩ (reliable (E := String)) {}
    (program ⟨none, 100, 1⟩ equal)) with
  | .route ([(true, 1)], 1) .bound => true
  | _ => false

#guard L0.better (some ([(true, 1)], 5)) ([(false, 3)], 5) == some ([(true, 1)], 5)

end Planning.Guided.Tests

namespace Planning.Search.Tests
open L0

abbrev Kind := Fin 3
abbrev Request := Query Unit Unit Unit Kind (Core.fields Kind) (Core.fields Kind) Core.scales
def message : List Payload := [(.text, "hi")]

def tell : Request where
  model := Core.model ⟨0, fun _ => none, 1, 2, 0, 2, fun _ => ⟨.detach, true⟩⟩
  vocab := ⟨[0, 1, 2], [0, 1, 2], by decide, by decide⟩
  schemas _ := {
    inputs := [()]
    payload := [.text]
    mode := .deterministic
    guards := []
    prediction := ⟨∅, []⟩
    templates _ := none
    ordinary := []
    witnesses := ∅
    known := ∅
    declarationFilter := ⟨[], []⟩
    requestFilter := ⟨[], []⟩
    provide _ _ _ := [] }
  order := [()]
  covers := by simp
  policy := {.deterministic}
  actor := 1
  gate _ x := x.payload == message
  excluded := []
  known _ _ := [1]
  goal := .perform () [((), 2)] message
    ⟨⟨[], [.core (.distinct .actor (.input ())), .core (.existsE (.input ()) true)]⟩, none⟩
  root := {
    node := ⟨⟨{1, 2}, fun _ _ => none, fun c e => c == 0 && (e == 1 || e == 2)⟩,
      fun _ _ => none, fun _ _ => none, fun _ _ => none⟩
    frontier := 3
    trace := [] }
  horizon := 2
  cap := none
  defaultCost := 1

def action : Action Unit := ⟨(), [2], message⟩
def ref : Label Unit Unit := ⟨((), message), [.resultRef 0 ()]⟩
def literal : Label Unit Unit := ⟨((), message), [.known 2]⟩

#guard resolveAction ref (fun _ _ => some 2) == resolveAction literal (fun _ _ => none)
#guard ref != literal
#guard !reached tell tell.root false
#guard reached tell tell.root true
#guard matchesRequest tell tell.root action
#guard !matchesRequest tell tell.root {action with values := [1]}
#guard !matchesRequest tell tell.root {action with payload := [(.symbol, "hi")]}
#guard accepts tell tell.root action
#guard !accepts {tell with excluded := [(1, action)]} tell.root action
#guard !accepts {tell with policy := ∅} tell.root action
#guard accepts {tell with excluded := [(2, action)]} tell.root action

def ban : Rule Core.scales Unit Unit Unit Kind Kind := { schema := () }

#guard !accepts {tell with rules := [ban]} tell.root action
#guard accepts {tell with rules := [{ban with fixed := [((), 1)]}]} tell.root action
#guard accepts {tell with rules := [{ban with payload := [(0, .text, "bye")]}]} tell.root action

def specific : Rule Core.scales Unit Unit Unit Kind Kind :=
  {ban with
    fixed := [((), 2)]
    payload := [(0, .text, "hi")]
    condition := ⟨⟨[], [.core (.existsE (.input ()) true)]⟩, some ∅⟩}

#guard !accepts {tell with rules := [specific]} tell.root action
#guard accepts {tell with rules := [{ban with condition := ⟨⟨[()], []⟩, some ∅⟩}]} tell.root action

example : (ruleChecks tell specific).2 = true := by
  simp only [ruleChecks, specific, conditionChecks, ids, Option.getD_some, Finset.toList_empty]
  rfl

example : (ruleChecks tell {specific with
    condition := ⟨⟨[], [.core (.existsE (.result ()) true)]⟩, some ∅⟩}).2 = false := by rfl

example : (ruleChecks tell {ban with fixed := [((), 1), ((), 2)]}).2 = false := by rfl
example : (ruleChecks tell {ban with payload := [(1, .text, "hi")]}).2 = false := by rfl
example : (ruleChecks tell {ban with payload := [(0, .symbol, "hi")]}).2 = false := by rfl
example : ruleDecision {tell with rules := [ban, specific]} tell.root action = (1, true) := by rfl

#guard !(payloadChecks tell () []).2
#guard !(payloadChecks tell () [(.symbol, "hi")]).2
#guard reached {tell with goal := .state (fun _ => 1) ∅ ⟨⟨[], []⟩, none⟩} tell.root false

example (q : Request) (reg : Registered q) :
    (q.model.native.mt q.model.native.controls).acyclic = true :=
  reg.nativeKinds _ (Multiset.mem_cons_of_mem (Multiset.mem_singleton_self _))

example : (formulaChecks tell ∅ ∅
    ⟨[], [.core (.existsE (.input ()) true)]⟩).2 = false := by
  simp [formulaChecks, allC_snd, checks, Test.terms, Atom.terms, Term.AdmittedAt, context]

def outOfRange : Request :=
  {tell with schemas := fun a =>
    {tell.schemas a with requestFilter := ⟨[], [.core (.existsE (.constant (maxIdentity + 1)) true)]⟩}}

example : validate outOfRange = false := by
  apply Bool.eq_false_iff.mpr
  intro ok
  have bad := ((validated outOfRange ok).2.2 ()).2
  change (formulaChecks tell {()} ∅
    ⟨[], [.core (.existsE (.constant (maxIdentity + 1)) true)]⟩).2 = true at bad
  simp [formulaChecks, allC_snd, checks, Test.terms, Atom.terms] at bad

example : validation {tell with actor := maxIdentity + 1, excluded := [(2, action)]} =
    (1, false) := by simp [validation, allC]

#guard fixedReads {0} tell.root.node.core tell.root.node.core
  (ResolvedEffect.setComponent (Prm := Unit) 1 0) == 4
#guard fixedReads {0} tell.root.node.core tell.root.node.core
  (ResolvedEffect.removeComponent (Prm := Unit) 3 0) == 2

def up : Change Inventory.scale := .up rfl

#guard opaqueChecks true (some Inventory.light) none (some Inventory.heavy) [up] == (2, true)
#guard opaqueChecks true (some Inventory.light) none (some Inventory.heavy) [up, up] == (3, true)
#guard opaqueChecks true (some Inventory.light) none (some Inventory.light) [up, up] == (2, false)

end Planning.Search.Tests

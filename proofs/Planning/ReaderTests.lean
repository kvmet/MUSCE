import Planning.Transition

/-! Three packs in one room. The room's query selects packs by their Load reading. -/

namespace Planning.ReaderTests
open L0 Modeled Transition Inventory

inductive Component where
  | id | room | pack | item | mass
  deriving DecidableEq

inductive Gauge where
  | load | hasEmptyPack
  deriving DecidableEq

def scales : Gauge → Scale
  | .load => scale
  | .hasEmptyPack => ⟨2, by decide, false⟩

abbrev Fields := fun _ : Component => Nat
abbrev WorldView := View (Fin 3) Fields scales

def contents (v : WorldView) (e : Entity) : List Entity :=
  (v.core.live.sort (· ≤ ·)).filter fun x => v.core.relTarget 0 x == some e

def inventory (v : WorldView) (e : Entity) : Option (List (Entity × Nat)) :=
  if v.core.componentRead .pack e then
    some ((contents v e).filterMap fun x =>
      if v.core.componentRead .item x then some (x, (v.fixed .mass x).getD 1) else none)
  else none

abbrev readers : Readers scales where
  Base _ := WorldView
  rank g := match g with | .load => 0 | .hasEmptyPack => 1
  deps g := match g with | .load => ∅ | .hasEmptyPack => {.load}
  earlier := by intro g d h; cases g <;> cases d <;> simp_all
  Input g := match g with
    | .load => Option (List (Entity × Nat))
    | .hasEmptyPack => Option (List Entity)
  gather
    | .load, v, e, _ => inventory v e
    | .hasEmptyPack, v, e, read =>
      if v.core.componentRead .room e then
        some ((contents v e).filter fun x => read ⟨.load, by simp⟩ x == some emptyLoad)
      else none
  run
    | .load, _, items => items.map fun xs =>
      match (xs.map Prod.snd).sum with
      | 0 => emptyLoad
      | 1 | 2 => light
      | _ => heavy
    | .hasEmptyPack, _, packs =>
      packs.map fun xs => if xs.isEmpty then ⟨0, by decide⟩ else ⟨1, by decide⟩

abbrev model : Model (Fin 3) Fields Fields scales where
  native := ⟨.id, fun _ => none, 1, 2, 0, .room, fun _ => ⟨.detach, true⟩⟩
  tracked := {.mass}
  project _ := id
  isOpaque _ := false
  readers := readers
  base v _ := v

def packs (bookOwner : Entity) : Node (Fin 3) Fields scales where
  core := {
    live := {1, 2, 3, 4, 5, 6}
    relTarget r e := if r ≠ 0 then none else match e with
      | 1 | 2 | 3 => some 6
      | 4 => some bookOwner
      | 5 => some 1
      | _ => none
    componentRead c e := match c with
      | .id => decide (1 ≤ e ∧ e ≤ 6)
      | .room => e == 6
      | .pack => decide (1 ≤ e ∧ e ≤ 3)
      | .item => e == 4 || e == 5
      | .mass => e == 4 }
  fixed c e := if c = .mass ∧ e = 4 then some 2 else none
  initial _ _ := none
  edits _ _ := none

#guard readings model (packs 1) .load 1 == some heavy
#guard readings model (packs 2) .load 1 == some light
#guard readings model (packs 1) .load 2 == some emptyLoad
#guard readings model (packs 2) .load 2 == some light
#guard readerInputs model (packs 1) .hasEmptyPack 6 == some (some [2, 3])
#guard readerInputs model (packs 2) .hasEmptyPack 6 == some (some [3])
#guard readings model (packs 1) .hasEmptyPack 6 == some ⟨1, by decide⟩
#guard readings model (packs 2) .hasEmptyPack 6 == some ⟨1, by decide⟩
#guard readerInputs model (packs 2) .load 6 == some none
#guard readerInputs model (packs 2) .load 7 == none

theorem third_pack (a b : Entity) (ha : a ≠ 3) (hb : b ≠ 3) :
    readings model (packs a) .load 3 = readings model (packs b) .load 3 := by
  have same : contents (view model (packs a)) 3 = contents (view model (packs b)) 3 := by
    unfold contents
    apply List.filter_congr
    intro x _
    simp [view, packs]
    split <;> simp_all
  apply reading_preserved
  let inputs := fun owner =>
    if 3 ∈ (packs owner).core.live then some (inventory (view model (packs owner)) 3) else none
  change inputs a = inputs b
  dsimp only [inputs, inventory]
  rw [same]
  rfl

end Planning.ReaderTests

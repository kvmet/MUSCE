import Planning.Templates

/-! X1-D2.3. Fixed inputs and gauge readings after native repair. -/

namespace Planning.Modeled
open L0

variable {R C G : Type} {V F : C → Type} {S : G → Scale} {s : Scale}

/-- Outer absence inherits the snapshot. An inner absence clears the reading. -/
structure Node (R : Type) (F : C → Type) (S : G → Scale) where
  core : Observation R C
  fixed : (c : C) → Entity → Option (F c)
  initial : Readings S
  edits : (g : G) → Entity → Option (Option (S g).Value)

def projection (n : Node R F S) (g : G) (e : Entity) :=
  if e ∈ n.core.live then (n.edits g e).getD (n.initial g e) else none

theorem inherited (n : Node R F S) (g : G) (e : Entity)
    (live : e ∈ n.core.live) (unchanged : n.edits g e = none) :
    projection n g e = n.initial g e := by simp [projection, live, unchanged]

theorem overridden (n : Node R F S) (g : G) (e : Entity) (v : Option (S g).Value)
    (live : e ∈ n.core.live) (changed : n.edits g e = some v) :
    projection n g e = v := by simp [projection, live, changed]

/-- A belief replaces the component before the first prediction. -/
def believe {α β : Type} (project : α → β) (old : Option β)
    (update : Option (Option α)) : Option β :=
  (update.map (Option.map project)).getD old

theorem belief {α β : Type} (project : α → β) (old : Option β) (v : α) :
    believe project old none = old ∧ believe project old (some none) = none ∧
    believe project old (some (some v)) = some (project v) := ⟨rfl, rfl, rfl⟩

/-- F c contains all fixed projections of component c. -/
def fixedFrame (before after : Node R F S) (tracked : Finset C)
    (project : (c : C) → V c → F c) (birth : Entity → Template R V S) : Prop :=
  ∀ c ∈ tracked, ∀ e,
    ((after.fixed c e).isSome = after.core.componentRead c e) ∧
    after.fixed c e = if e ∉ after.core.live then none
      else if e ∈ before.core.live then before.fixed c e
      else if after.core.componentRead c e then (birth e).fixed c (project c) else none

theorem survivor {before after : Node R F S} {tracked : Finset C}
    {project : (c : C) → V c → F c} {birth : Entity → Template R V S}
    (frame : fixedFrame before after tracked project birth) {c : C} (hc : c ∈ tracked)
    {e : Entity} (old : e ∈ before.core.live) (live : e ∈ after.core.live)
    (available : (before.fixed c e).isSome = before.core.componentRead c e) :
    after.fixed c e = before.fixed c e ∧
    after.core.componentRead c e = before.core.componentRead c e := by
  obtain ⟨present, value⟩ := frame c hc e
  simp [live, old] at value
  exact ⟨value, by rw [← present, value, available]⟩

/-- A slot's initial value is inherited or taken from its birth template. -/
def accepts (live : Bool) (prior initial final : Option s.Value)
    (changes : List (Change s)) : Bool :=
  (live || final.isNone) &&
    if changes.isEmpty then final == (if live then initial else none)
    else changes.all (Change.test prior final)

def descending (changes : List (Change s)) : Bool :=
  changes.any fun change => match change with
    | .down _ => true
    | _ => false

def ranks (changes : List (Change s)) : List s.Value :=
  let values := List.finRange s.size
  if descending changes then values.reverse else values

def choices (live : Bool) (prior initial : Option s.Value) (changes : List (Change s)) :=
  (none :: (ranks changes).map some).filter fun v => accepts live prior initial v changes

theorem choices_exact (live : Bool) (prior initial final : Option s.Value)
    (changes : List (Change s)) :
    final ∈ choices live prior initial changes ↔ accepts live prior initial final changes = true := by
  have all : final ∈ none :: (ranks changes).map some := by
    cases final with
    | none => exact List.mem_cons_self
    | some v =>
      apply List.mem_cons_of_mem
      apply List.mem_map_of_mem
      unfold ranks
      split <;> simp
  exact List.mem_filter.trans (and_iff_right all)

theorem ranks_ordered (changes : List (Change s)) :
    (ranks changes).Pairwise (fun a b => if descending changes then b < a else a < b) := by
  unfold ranks
  by_cases h : descending changes = true
  · simp only [h, ite_true, List.pairwise_reverse]
    exact List.pairwise_lt_finRange _
  · simp only [h]
    exact List.pairwise_lt_finRange _

def nearer (changes : List (Change s)) : Option s.Value → Option s.Value → Prop
  | none, _ => True
  | some _, none => False
  | some a, some b => if descending changes then b < a else a < b

theorem nearest_first (live : Bool) (prior initial : Option s.Value)
    (changes : List (Change s)) :
    (choices live prior initial changes).Pairwise (nearer changes) := by
  apply List.Pairwise.filter
  apply List.pairwise_cons.mpr
  exact ⟨fun _ _ => trivial,
    List.Pairwise.map some (fun _ _ h => h) (ranks_ordered changes)⟩

theorem unchanged (live : Bool) (prior initial final : Option s.Value) :
    final ∈ choices live prior initial [] ↔ final = (if live then initial else none) := by
  rw [choices_exact]
  cases live <;> cases final <;> simp [accepts]

theorem checked (live : Bool) (prior initial final : Option s.Value)
    (changes : List (Change s)) (h : final ∈ choices live prior initial changes) :
    changes.all (Change.test prior final) = true := by
  rw [choices_exact] at h
  cases changes with
  | nil => rfl
  | cons change rest => exact (Bool.and_eq_true_iff.mp h).2

/-- Opaque choices are joint. Derived clauses only test the resulting readings. -/
def frame (before after : Node R F S) (birth : Entity → Template R V S)
    (tracked : Finset C) (project : (c : C) → V c → F c)
    (isOpaque : G → Bool) (changes : (g : G) → Entity → List (Change (S g)))
    (readers : Readers S) (inputs : Node R F S → (g : G) → readers.Base g) : Prop :=
  fixedFrame before after tracked project birth ∧ ∀ g e,
    let pre := readers.read (inputs before) before.core.live g e
    let post := readers.read (inputs after) after.core.live g e
    if isOpaque g then
      let initial := if e ∈ before.core.live then pre else (birth e).reading g
      pre = projection before g e ∧ post = projection after g e ∧
      post ∈ choices (decide (e ∈ after.core.live)) pre initial (changes g e)
    else (changes g e).all (Change.test pre post) = true

theorem frame_clauses {before after : Node R F S} {birth : Entity → Template R V S}
    {tracked : Finset C} {project : (c : C) → V c → F c}
    {isOpaque : G → Bool} {changes : (g : G) → Entity → List (Change (S g))}
    {readers : Readers S} {inputs : Node R F S → (g : G) → readers.Base g}
    (ok : frame before after birth tracked project isOpaque changes readers inputs)
    (g : G) (e : Entity) :
    (changes g e).all (Change.test (readers.read (inputs before) before.core.live g e)
      (readers.read (inputs after) after.core.live g e)) = true := by
  have h := ok.2 g e
  dsimp only at h
  split at h
  · exact checked _ _ _ _ _ h.2.2
  · exact h

open Inventory

theorem examples :
    choices true (some heavy) (some heavy) [.down rfl] = [some light, some emptyLoad] ∧
    choices true (some emptyLoad) (some emptyLoad) [.up rfl, .up rfl] = [some light, some heavy] ∧
    choices true none (some heavy) [.clear] = [none] ∧
    choices true none (some heavy) [.down rfl] = [] ∧
    choices false (some heavy) (some heavy) [] = [none] ∧
    choices true (some heavy) (some heavy) [.down rfl, .set heavy] = [] := by decide

end Planning.Modeled

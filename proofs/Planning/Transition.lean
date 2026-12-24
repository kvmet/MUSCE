import Planning.Native
import Planning.Modeled
import Planning.Results

/-! X1-D2.4 at one applicable label. Reader inputs depend on observations. -/

namespace Planning.Transition
open L0 Modeled

variable {R C P L G A : Type} {V F : C → Type} {S : G → Scale}

structure View (R : Type) (F : C → Type) (S : G → Scale) where
  core : Observation R C
  fixed : (c : C) → Entity → Option (F c)
  opaqueValues : Readings S

structure Model (R : Type) (V F : C → Type) (S : G → Scale) where
  native : Native R C
  tracked : Finset C
  project : (c : C) → V c → F c
  isOpaque : G → Bool
  readers : Readers S
  base : View R F S → (g : G) → readers.Base g

variable [DecidableEq C] (m : Model R V F S)

def view (node : Node R F S) : View R F S where
  core := node.core
  fixed c e := if c ∈ m.tracked then node.fixed c e else none
  opaqueValues g e := if m.isOpaque g then projection node g e else none

def readings (node : Node R F S) : Readings S :=
  m.readers.read (m.base (view m node)) node.core.live

def readerInputs (node : Node R F S) (g : G) (e : Entity) :=
  m.readers.inputs (m.base (view m node)) node.core.live g e

theorem reading_preserved {a b : Node R F S} {g : G} {e : Entity}
    (same : readerInputs m a g e = readerInputs m b g e) :
    readings m a g e = readings m b g e := by
  unfold readings
  rw [Readers.read_inputs, Readers.read_inputs, ← readerInputs, ← readerInputs, same]

theorem same_readings {a b : Node R F S} (same : view m a = view m b) :
    readings m a = readings m b := by
  have core : a.core = b.core := congrArg View.core same
  unfold readings
  rw [same, core]

/-- Each occurrence keeps its planned arguments together with its own result tuple. -/
structure State (R A P : Type) (F : C → Type) (S : G → Scale) where
  node : Node R F S
  frontier : Entity
  trace : List (PlannedAction A P × Results.Binding P)

def observable (s : State R A P F S) := (view m s.node, s.frontier, s.trace)

/-- The active part is the joint prediction. Templates have already passed registry lookup. -/
structure Step (A P L R : Type) (V : C → Type) (S : G → Scale) where
  label : PlannedAction A P
  actor : Entity
  inputs : P → Entity
  known : Finset Entity
  witnesses : Finset Entity
  prediction : Part P (Clause S P L R C)
  templates : P → Option (Template R V S)
  declarationFilter : Formula S P L R C
  requestFilter : Formula S P L R C

variable (step : Step A P L R V S) (before : State R A P F S)

def predecessor : Results.Predecessor S P R C where
  core := before.node.core
  readings := readings m before.node
  actor := step.actor
  inputs := step.inputs
  known := step.known
  witnesses := before.node.core.live ∩ step.witnesses
  containment := m.native.containment
  marker := m.native.marker

/-- Admission checks source terms before resolution. An incidental alias cannot supply a pin. -/
def pinned (native : Native R C) : Prop :=
  ∀ source c r, native.alias_of r = some c →
    Clause.core (.setComponent source c) ∈ step.prediction.effects →
    (∃ t, Clause.core (.setRelation source r t) ∈ step.prediction.effects) ∨
    ∃ q template target, source = .result q ∧ Clause.core (.create q) ∈ step.prediction.effects ∧
      step.templates q = some template ∧ template.link r = some target

def nativeEffects (η : Env P) :=
  step.prediction.effects.filterMap fun
    | .core ef => some (resolveEffect η (fun _ => 0) ef)
    | .gauge .. => none

def owner (β : P → Entity) (e : Entity) : ResolvedEffect R C P → Option P
  | .create q => if β q = e then some q else none
  | _ => none

def patch (η : Env P) : Patch R P V S :=
  let es := nativeEffects step η
  ⟨before.node.core, es, η.resultVal, (createVals es η.resultVal).toFinset,
    fun e => (es.findSome? (owner η.resultVal e)).bind step.templates⟩

omit [DecidableEq C] in
theorem template_owner (η : Env P) (q : P)
    (created : ResolvedEffect.create q ∈ nativeEffects step η)
    (unique : Set.InjOn η.resultVal (createParams (nativeEffects step η))) :
    (patch step before η).template (η.resultVal q) = step.templates q := by
  unfold patch
  dsimp only
  cases h : (nativeEffects step η).findSome? (owner η.resultVal (η.resultVal q)) with
  | none => simpa [owner] using List.findSome?_eq_none_iff.mp h _ created
  | some p =>
    obtain ⟨effect, mem, found⟩ := List.exists_of_findSome?_eq_some h
    cases effect <;> simp [owner] at found
    obtain ⟨same, rfl⟩ := found
    rw [unique mem created same]
    rfl

variable [DecidableEq G]

def changes (η : Env P) (g : G) (e : Entity) : List (Change (S g)) :=
  step.prediction.effects.filterMap fun
    | .core _ => none
    | .gauge t d op =>
      if h : d = g then
        if resolve t η (fun _ => 0) = e then some (h ▸ op) else none
      else none

omit [DecidableEq G] in
theorem same_frame {a b x y : Node R F S} (prev : view m a = view m b)
    (next : view m x = view m y) (birth : Entity → Template R V S)
    (edits : (g : G) → Entity → List (Change (S g))) :
    frame a x birth m.tracked m.project m.isOpaque edits m.readers (fun z => m.base (view m z)) ↔
    frame b y birth m.tracked m.project m.isOpaque edits m.readers (fun z => m.base (view m z)) := by
  have ab : a.core = b.core := congrArg View.core prev
  have xy : x.core = y.core := congrArg View.core next
  unfold frame fixedFrame
  simp only [ab, xy, prev, next]
  apply and_congr
  · refine forall_congr' fun c => forall_congr' fun hc => forall_congr' fun e => ?_
    have old := congrArg (fun v => v.fixed c e) prev
    have new := congrArg (fun v => v.fixed c e) next
    simp [view, hc] at old new
    rw [old, new]
  · refine forall_congr' fun g => forall_congr' fun e => ?_
    split
    next h =>
      have old := congrArg (fun v => v.opaqueValues g e) prev
      have new := congrArg (fun v => v.opaqueValues g e) next
      simp [view, h] at old new
      rw [old, new]
    next => rfl

variable [Fintype R] [DecidableEq R]

/-- Reference relation for a scoped prediction, valid templates and a resolved applicable label. -/
def predicts (after : State R A P F S) : Prop :=
  let pre := predecessor m step before
  ∃ b : Results.Binding P,
    let η := Results.env pre b
    let p := patch step before η
    step.prediction.exact b ∧ (∀ q e, b q = some e → e ∈ identities) ∧
    Results.satisfies pre b step.declarationFilter ∧ Results.satisfies pre b step.requestFilter ∧
    (∀ q t, step.templates q = some t → ∀ r e, t.link r = some e → e ∈ before.node.core.live) ∧
    p.certified m.native before.frontier after.frontier after.node.core ∧
    frame before.node after.node (fun e => (p.template e).getD Template.empty)
      m.tracked m.project m.isOpaque (changes step η) m.readers (fun x => m.base (view m x)) ∧
    after.trace = before.trace ++ [(step.label, b)]

theorem equivalent {a b x y : State R A P F S} (prev : observable m a = observable m b)
    (next : observable m x = observable m y) :
    predicts m step a x ↔ predicts m step b y := by
  simp only [observable, Prod.mk.injEq] at prev next
  obtain ⟨ab, af, at'⟩ := prev
  obtain ⟨xy, xf, xt⟩ := next
  have old : a.node.core = b.node.core := congrArg View.core ab
  have new : x.node.core = y.node.core := congrArg View.core xy
  simp only [predicts, predecessor, patch, old, new, af, at', xf, xt,
    same_readings m ab, same_frame m ab xy]

theorem clauses {after : State R A P F S} (h : predicts m step before after) :
    ∃ b, after.trace = before.trace ++ [(step.label, b)] ∧ step.prediction.exact b ∧
      ∀ ef ∈ step.prediction.effects, ef.holds m.native
        ⟨step.actor, step.inputs, b, after.node.core, readings m before.node, readings m after.node⟩ := by
  obtain ⟨b, exactRoles, _, _, _, _, native, gauges, trace⟩ := h
  refine ⟨b, trace, exactRoles, ?_⟩
  let η := Results.env (predecessor m step before) b
  intro ef mem
  cases ef with
  | core effect =>
    have final := Patch.final_clauses _ _ native.2.2.2
    exact final (resolveEffect η (fun _ => 0) effect)
      (List.mem_filterMap.mpr ⟨.core effect, mem, rfl⟩)
  | gauge t g change =>
    let e := resolve t η (fun _ => 0)
    have slot : change ∈ changes step η g e := by
      apply List.mem_filterMap.mpr
      exact ⟨.gauge t g change, mem, by simp [e]⟩
    exact List.all_eq_true.mp (frame_clauses gauges g e) change slot

end Planning.Transition

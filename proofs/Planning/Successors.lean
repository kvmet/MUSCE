import Planning.Bindings
import Planning.Gauges

/-! X1-T2.1. Successors of one applicable label, compared by observation and trace. -/

namespace Planning.Transition
open L0 Modeled Results

variable {R C G A P L : Type} {V F : C → Type} {S : G → Scale}

/-- Native enumeration needs complete lists, in the caller's traversal order. -/
structure Vocabulary (R C : Type) where
  relations : List R
  components : List C
  allRelations : ∀ r, r ∈ relations
  allComponents : ∀ c, c ∈ components

variable (m : Model R V F S) (step : Step A P L R V S) (before : State R A P F S)
    (vocab : Vocabulary R C)

section Templates
variable [DecidableEq P]

/-- Check even a default link that an explicit effect will replace. -/
def liveTargets : Bool :=
  (created step).all fun q => (step.templates q).all fun t =>
    vocab.relations.all fun r => (t.link r).all fun e => decide (e ∈ before.node.core.live)

theorem liveTargets_iff (assigned : ∀ q t, step.templates q = some t → q ∈ created step) :
    liveTargets step before vocab = true ↔
      ∀ q t, step.templates q = some t → ∀ r e, t.link r = some e → e ∈ before.node.core.live := by
  simp only [liveTargets, List.all_eq_true, Option.all_eq_true, decide_eq_true_eq]
  constructor
  · intro h q t ht r e he
    exact h q (assigned q t ht) t ht r (vocab.allRelations r) e he
  · exact fun h q _ t ht r _ => h q t ht r

end Templates

variable [DecidableEq C] [LinearOrder G]

structure FrameInputs : Prop where
  readers : Gauges.Conforms m
  stored : ∀ c ∈ m.tracked, ordinaryComp m.native.idComp m.native.alias_of c
  available : ∀ c ∈ m.tracked, ∀ e ∈ before.node.core.live,
    (before.node.fixed c e).isSome = before.node.core.componentRead c e

def complete (η : Env P) (core : Observation R C) : List (Node R F S) :=
  match constructFixed (patch step before η) m before.node core with
  | none => []
  | some fixed => Gauges.enumerate step η m before { before.node with core, fixed }

variable [DecidableEq R] [Fintype R]

theorem complete_exact (inputs : FrameInputs m before) (η : Env P)
    {core : Observation R C} {finish : Entity}
    (cert : (patch step before η).certified m.native before.frontier finish core)
    (after : Node R F S) :
    view m after ∈ (complete m step before η core).map (view m) ↔
      after.core = core ∧ frame before.node after (patch step before η).birthTemplate
        m.tracked m.project m.isOpaque (changes step η) m.readers (fun z => m.base (view m z)) := by
  have existsFixed := constructFixed_exists (patch step before η) m before.node core
    rfl inputs.stored inputs.available cert
  unfold complete
  split
  next h =>
    simp only [h, Option.isSome_none, Bool.false_eq_true, false_iff] at existsFixed
    exact iff_of_false (by simp) (fun bad => existsFixed ⟨after, bad.1, bad.2.1⟩)
  next f h =>
    obtain ⟨w, rfl, valid⟩ := existsFixed.mp (by simp [h])
    have eq := (constructFixed_exact (patch step before η) m before.node
      rfl inputs.stored inputs.available cert).mpr valid
    rw [h, Option.some.injEq] at eq
    apply Gauges.enumerate_exact step η m before _ inputs.readers
    intro c hc e
    simpa [eq, view, hc] using valid c hc e

variable [Fintype C]

def expand (b : Binding P) : List (Node R F S) :=
  let η := env (predecessor m step before) b
  ((patch step before η).enumerate m.native vocab.relations vocab.components).flatMap
    (complete m step before η)

theorem expand_exact (inputs : FrameInputs m before) {finish : Entity} {b : Binding P}
    (alloc : allocated step (predecessor m step before) before.frontier finish b)
    (after : Node R F S) :
    let η := env (predecessor m step before) b
    let p := patch step before η
    view m after ∈ (expand m step before vocab b).map (view m) ↔
      p.certified m.native before.frontier finish after.core ∧
      frame before.node after p.birthTemplate m.tracked m.project m.isOpaque
        (changes step η) m.readers (fun z => m.base (view m z)) := by
  intro η p
  have cert (core : Observation R C) :
      core ∈ p.enumerate m.native vocab.relations vocab.components ↔
      p.certified m.native before.frontier finish core := by
    rw [Patch.enumerate_iff _ _ vocab.allRelations vocab.allComponents]
    exact ((certified_iff step m before finish b core).trans (and_iff_right alloc)).symm
  rw [expand, List.map_flatMap, List.mem_flatMap]
  constructor
  · rintro ⟨core, mem, out⟩
    have native := (cert core).mp mem
    obtain ⟨eq, ok⟩ := (complete_exact m step before inputs η native after).mp out
    exact ⟨eq.symm ▸ native, ok⟩
  · rintro ⟨native, ok⟩
    exact ⟨after.core, (cert _).mpr native,
      (complete_exact m step before inputs η native after).mpr ⟨rfl, ok⟩⟩

variable [DecidableEq P] [DecidableEq L] (ordinary : List P)
    (provide : Predecessor S P R C → Binding P → P → List Entity)

def successors : List (State R A P F S) :=
  if liveTargets step before vocab then
    (bindings step (predecessor m step before) ordinary provide before.frontier).flatMap
      fun (finish, b) => (expand m step before vocab b).map fun node =>
        ⟨node, finish, before.trace ++ [(step.label, b)]⟩
  else []

theorem mem_successors (after : State R A P F S) :
    observable m after ∈ (successors m step before vocab ordinary provide).map (observable m) ↔
      liveTargets step before vocab = true ∧ ∃ b,
        (after.frontier, b) ∈ bindings step (predecessor m step before) ordinary provide before.frontier ∧
        view m after.node ∈ (expand m step before vocab b).map (view m) ∧
        after.trace = before.trace ++ [(step.label, b)] := by
  unfold successors
  split
  next live =>
    rw [and_iff_right live, List.mem_map]
    constructor
    · rintro ⟨s, mem, same⟩
      obtain ⟨⟨finish, b⟩, bound, found⟩ := List.mem_flatMap.mp mem
      obtain ⟨node, out, rfl⟩ := List.mem_map.mp found
      simp only [observable, Prod.mk.injEq] at same
      exact ⟨b, same.2.1 ▸ bound, List.mem_map.mpr ⟨node, out, same.1⟩, same.2.2.symm⟩
    · rintro ⟨b, bound, mem, trace⟩
      obtain ⟨node, out, same⟩ := List.mem_map.mp mem
      refine ⟨⟨node, after.frontier, before.trace ++ [(step.label, b)]⟩,
        List.mem_flatMap.mpr ⟨_, bound, List.mem_map.mpr ⟨_, out, rfl⟩⟩, ?_⟩
      simp [observable, same, trace]
  next stale => simp [stale]

/-- Providers see the predecessor and the Create bindings for this allocation. -/
def Bounded : Prop :=
  ∀ finish, Certificate before.frontier finish →
    ∀ seed ∈ allocations step before.frontier finish, ∀ q ∈ ordinary,
      ∀ e ∈ provide (predecessor m step before) seed q, e ∈ identities

variable (scope : BindingScope step ordinary)
    (assigned : ∀ q t, step.templates q = some t → q ∈ created step)
    (inputs : FrameInputs m before)

include scope assigned inputs in
theorem successors_exact (bounded : Bounded m step before ordinary provide)
    (after : State R A P F S) :
    observable m after ∈ (successors m step before vocab ordinary provide).map (observable m) ↔
      predicts m step before after ∧ ∃ b, after.trace = before.trace ++ [(step.label, b)] ∧
        offered step (predecessor m step before) ordinary provide b := by
  rw [mem_successors, liveTargets_iff _ _ _ assigned]
  have bound (b : Binding P) := bindings_exact step (predecessor m step before) ordinary provide
    scope before.frontier after.frontier b (bounded after.frontier)
  constructor
  · rintro ⟨live, b, mem, out, trace⟩
    obtain ⟨⟨roles, ids, decl, req, alloc⟩, domain⟩ := (bound b).mp mem
    obtain ⟨native, frame⟩ := (expand_exact m step before vocab inputs alloc after.node).mp out
    exact ⟨⟨b, roles, ids, decl, req, live, native, frame, trace⟩, b, trace, domain⟩
  · rintro ⟨⟨b, roles, ids, decl, req, live, native, frame, trace⟩, b', trace', domain⟩
    have same : b = b' := by simpa using List.append_cancel_left (trace.symm.trans trace')
    subst b'
    have alloc := ((certified_iff step m before after.frontier b after.node.core).mp native).1
    exact ⟨live, b, (bound b).mpr ⟨⟨roles, ids, decl, req, alloc⟩, domain⟩,
      (expand_exact m step before vocab inputs alloc after.node).mpr ⟨native, frame⟩, trace⟩

include scope assigned inputs in
theorem x1_t2_1 (after : State R A P F S) :
    observable m after ∈ (successors m step before vocab ordinary
      (fun _ _ _ => frontiers 0 maxIdentity)).map (observable m) ↔ predicts m step before after := by
  rw [successors_exact m step before vocab ordinary _ scope assigned inputs (by
    intro _ _ _ _ _ _ e he
    exact Finset.mem_Icc.mpr (mem_frontiers.mp he))]
  apply and_iff_left_of_imp
  rintro ⟨b, roles, ids, _, _, _, _, _, trace⟩
  refine ⟨b, trace, ?_⟩
  intro q hq
  obtain ⟨e, he, _⟩ := Part.bound roles ((scope.roles q).mp hq).1
  exact ⟨e, mem_frontiers.mpr (Finset.mem_Icc.mp (ids q e he)), he⟩

include scope assigned inputs in
theorem successor_preserves (bounded : Bounded m step before ordinary provide)
    (acyclic : (m.native.mt m.native.containment).acyclic = true)
    (aliases : AliasesWF m.native.idComp m.native.alias_of)
    {after : State R A P F S} (emitted : after ∈ successors m step before vocab ordinary provide) :
    after.node.core.Coherent m.native ∧ FrontierAt after.frontier after.node.core ∧
    FrameInputs m after ∧
    (∀ g e, readerInputs m before.node g e = readerInputs m after.node g e →
      readings m before.node g e = readings m after.node g e) ∧
    ∃ b, after.trace = before.trace ++ [(step.label, b)] ∧ step.prediction.exact b ∧
      ∀ ef ∈ step.prediction.effects, ef.holds m.native
        ⟨step.actor, step.inputs, b, after.node.core, readings m before.node, readings m after.node⟩ := by
  have predictsAfter := ((successors_exact m step before vocab ordinary provide scope assigned inputs
    bounded after).mp (List.mem_map_of_mem emitted)).1
  have effects := clauses m step before predictsAfter
  obtain ⟨_, _, _, _, _, _, cert, valid, _⟩ := predictsAfter
  exact ⟨Patch.coherent _ _ cert acyclic aliases, (Patch.live _ _ cert).2.2,
    ⟨inputs.readers, inputs.stored, fun c hc e _ => (valid.1 c hc e).1⟩,
    fun _ _ h => reading_preserved m h, effects⟩

end Planning.Transition

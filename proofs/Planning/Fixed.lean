import Planning.Transition

/-! X1-D2.4. Fixed inputs after native repair. -/

namespace Planning
open L0 Modeled

variable {R C P G : Type} {V F : C → Type} {S : G → Scale}
variable [DecidableEq C] (p : Patch R P V S)

def Patch.birthTemplate (e : Entity) := (p.template e).getD Template.empty

namespace Transition

variable (m : Model R V F S) (before : Node R F S) (core : Observation R C)

def fixedValues (c : C) (e : Entity) : Option (F c) :=
  if c ∉ m.tracked ∨ e ∉ core.live then none
  else if e ∈ before.core.live then before.fixed c e
  else if core.componentRead c e then (p.birthTemplate e).fixed c (m.project c) else none

def fixedEdit : ResolvedEffect R C P → Bool
  | .setComponent e c | .removeComponent e c =>
    if c ∈ m.tracked then (fixedValues p m before core c e).isSome == core.componentRead c e
    else true
  | _ => true

/-- Only explicit writes can disagree with the inherited or initial component presence. -/
def constructFixed : Option ((c : C) → Entity → Option (F c)) :=
  if p.effects.all (fixedEdit p m before core) then some (fixedValues p m before core)
  else none

theorem fixed_values_eq {after : Node R F S}
    (frame : fixedFrame before after m.tracked m.project p.birthTemplate) :
    fixedValues p m before after.core = (view m after).fixed := by
  funext c e
  by_cases hc : c ∈ m.tracked
  · simp only [view, ite_eq_left hc]
    rw [(frame c hc e).2]
    simp [fixedValues, hc]
  · simp [view, fixedValues, hc]

theorem fixed_unique {a b : Node R F S} (same : a.core = b.core)
    (ha : fixedFrame before a m.tracked m.project p.birthTemplate)
    (hb : fixedFrame before b m.tracked m.project p.birthTemplate) :
    (view m a).fixed = (view m b).fixed := by
  rw [← fixed_values_eq p m before ha, ← fixed_values_eq p m before hb, same]

variable [Fintype R] [DecidableEq R] {start finish : Entity}

theorem untouched (cert : p.certified m.native start finish core) {c : C} {e : Entity}
    (stored : ordinaryComp m.native.idComp m.native.alias_of c)
    (unset : ¬ pinsCompTrue p.effects c e) (kept : ¬ pinsCompFalse p.effects c e) :
    core.componentRead c e =
      if e ∉ core.live then false
      else if e ∈ p.before.live then p.before.componentRead c e
      else ((p.birthTemplate e).component c).isSome := by
  have domain := (p.live m.native cert).2.1
  obtain ⟨⟨⟨_, _, old⟩, fresh, _⟩, _, _, cand, _, ok⟩ := cert
  obtain ⟨valid, rfl⟩ := (ofCandidate_eq_some _ _ _ _ _ _ _ _ _ _ _ _ _).mp ok
  split
  next dead =>
    simp only [projC] at dead ⊢
    rw [compC_ordinary _ stored, ite_eq_right dead]
  next alive =>
    have live := not_not.mp alive
    have frame (hs : e ∈ p.seed.live) :=
      cT2_3_frame_comp cand valid stored hs (Finset.mem_sdiff.mp live).2 unset kept
    split
    next prev =>
      have hn : e ∉ p.births := fun h => (old e prev).not_ge (fresh e h).1
      rw [frame (Finset.mem_union_left _ prev)]
      simp [Patch.seed, hn]
    next new =>
      have born := (Finset.mem_union.mp (domain live)).resolve_left new
      cases h : p.template e with
      | none =>
        have absent : e ∉ p.seed.live := by simp [Patch.seed, new, h]
        rw [cT2_3_birth_comp cand valid stored born absent unset kept]
        simp [Patch.birthTemplate, h, Template.empty]
      | some t =>
        have init := p.installed born h m.native.containment c
        rw [frame init.1, init.2.2]
        simp [Patch.birthTemplate, h]

variable (aligned : p.before = before.core)
    (stored : ∀ c ∈ m.tracked, ordinaryComp m.native.idComp m.native.alias_of c)
    (available : ∀ c ∈ m.tracked, ∀ e ∈ before.core.live,
      (before.fixed c e).isSome = before.core.componentRead c e)

include aligned stored available in
theorem fixed_presence (cert : p.certified m.native start finish core) :
    p.effects.all (fixedEdit p m before core) = true ↔
      ∀ c ∈ m.tracked, ∀ e, (fixedValues p m before core c e).isSome = core.componentRead c e := by
  rw [List.all_eq_true]
  constructor
  · intro checks c hc e
    by_cases set : pinsCompTrue p.effects c e
    · obtain ⟨_, mem, rfl⟩ := set
      simpa [fixedEdit, hc] using checks _ mem
    by_cases removed : pinsCompFalse p.effects c e
    · obtain ⟨_, mem, rfl⟩ := removed
      simpa [fixedEdit, hc] using checks _ mem
    have same := untouched p m core cert (stored c hc) set removed
    rw [aligned] at same
    by_cases live : e ∈ core.live
    · by_cases old : e ∈ before.core.live
      · simp [fixedValues, live, hc, old, available c hc e old, same]
      · cases h : (p.birthTemplate e).component c <;>
          simp [fixedValues, live, hc, old, same, Template.fixed, h]
    · simp [fixedValues, live, same]
  · intro ok ef _
    cases ef <;> simp [fixedEdit] <;> exact not_or_of_imp fun h => ok _ h _

omit [Fintype R] [DecidableEq R] in
theorem fixed_frame_iff {after : Node R F S} :
    fixedFrame before after m.tracked m.project p.birthTemplate ↔
      fixedValues p m before after.core = (view m after).fixed ∧
      ∀ c ∈ m.tracked, ∀ e,
        (fixedValues p m before after.core c e).isSome = after.core.componentRead c e := by
  constructor
  · intro frame
    have eq := fixed_values_eq p m before frame
    refine ⟨eq, fun c hc e => ?_⟩
    rw [eq]
    simpa [view, hc] using (frame c hc e).1
  · rintro ⟨eq, ok⟩ c hc e
    have val := congrFun (congrFun eq c) e
    simp only [view, ite_eq_left hc] at val
    rw [← val]
    exact ⟨ok c hc e, by simp [fixedValues, hc]⟩

include aligned stored available in
theorem constructFixed_exact {after : Node R F S}
    (cert : p.certified m.native start finish after.core) :
    constructFixed p m before after.core = some (view m after).fixed ↔
      fixedFrame before after m.tracked m.project p.birthTemplate := by
  rw [fixed_frame_iff, ← fixed_presence p m before after.core aligned stored available cert]
  unfold constructFixed
  split <;> simp_all only [Option.some.injEq, reduceCtorEq, and_true, and_false]

include aligned stored available in
theorem constructFixed_exists (cert : p.certified m.native start finish core) :
    (constructFixed p m before core).isSome = true ↔
      ∃ after : Node R F S, after.core = core ∧ fixedFrame before after m.tracked m.project p.birthTemplate := by
  constructor
  · intro success
    refine ⟨{ before with core, fixed := fixedValues p m before core }, rfl, ?_⟩
    rw [fixed_frame_iff]
    refine ⟨?_, (fixed_presence p m before core aligned stored available cert).mp ?_⟩
    · funext c e
      by_cases h : c ∈ m.tracked <;> simp [view, h, fixedValues]
    · simpa [constructFixed] using success
  · rintro ⟨after, rfl, frame⟩
    rw [(constructFixed_exact p m before aligned stored available cert).mpr frame]
    rfl

end Transition
end Planning

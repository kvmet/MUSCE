import L0.Enumeration
import Planning.Templates

/-! X1-D2.3. Templates supply initial slots. Only explicit clauses constrain repairs. -/

namespace Planning
open L0

variable {R C P G : Type} {V : C → Type} {S : G → Scale}

structure Patch (R P : Type) (V : C → Type) (S : G → Scale) where
  before : Observation R C
  effects : List (ResolvedEffect R C P)
  results : P → Entity
  births : Finset Entity
  template : Entity → Option (Template R V S)

namespace Patch

variable (p : Patch R P V S)

/-- The seed supplies the old-slot frame to L0. Freshness uses the original observation. -/
def seed : Observation R C where
  live := p.before.live ∪ p.births.filter fun e => (p.template e).isSome
  relTarget r e := if e ∈ p.births then
    (p.template e).elim (p.before.relTarget r e) (fun t => t.link r)
    else p.before.relTarget r e
  componentRead c e := if e ∈ p.births then
    (p.template e).elim (p.before.componentRead c e) (fun t => (t.component c).isSome)
    else p.before.componentRead c e

theorem seed_domain : Uset p.seed p.births = Uset p.before p.births := by
  ext e
  simp only [Uset, seed, Finset.mem_union, Finset.mem_filter]
  tauto

theorem installed {e : Entity} {t : Template R V S} (new : e ∈ p.births)
    (given : p.template e = some t) (r : R) (c : C) :
    e ∈ p.seed.live ∧ p.seed.relTarget r e = t.link r ∧
    p.seed.componentRead c e = (t.component c).isSome := by
  simp [seed, new, given]

variable [DecidableEq R] [DecidableEq C] (n : Native R C)

/-- A forward-component presence clause leaves a concrete template target in place. -/
def pin (r : R) (e : Entity) : Option Entity :=
  if e ∈ p.births ∧ (p.effects.findSome? (exactPin n.alias_of r e)).isNone then
    (p.template e).bind fun t => t.link r
  else none

def honors (cand : Candidate R C) : Prop :=
  ∀ r, ∀ e ∈ Uset p.seed p.births, ∀ t, p.pin n r e = some t → cand.relStar r e = some t

variable [Fintype R]

def projects (after : Observation R C) : Prop :=
  ∃ cand, p.honors n cand ∧
    ofCandidate n.idComp n.alias_of n.controls n.focus n.containment n.marker
      p.effects n.mt p.seed p.births p.results cand = some after

def certified (start finish : Entity) (after : Observation R C) : Prop :=
  NominalInputs p.effects p.before p.births p.results start ∧ Certificate start finish ∧
    p.births ⊆ Issued start finish ∧ p.projects n after

theorem final_clauses {after : Observation R C} (h : p.projects n after) :
    finalClausesC n.idComp n.alias_of n.containment n.marker p.effects after p.results := by
  obtain ⟨cand, _, ok⟩ := h
  obtain ⟨valid, rfl⟩ := (ofCandidate_eq_some _ _ _ _ _ _ _ _ _ _ _ _ _).mp ok
  exact valid.2.2.2

theorem coherent {start finish : Entity} {after : Observation R C}
    (h : p.certified n start finish after) (acyclic : (n.mt n.containment).acyclic = true)
    (aliases : AliasesWF n.idComp n.alias_of) : after.Coherent n := by
  obtain ⟨⟨⟨_, bound, old⟩, fresh, _⟩, _, _, cand, _, ok⟩ := h
  have hb : p.births ⊆ identities := fun e he =>
    Finset.mem_Icc.mpr ⟨Nat.zero_le _, (fresh e he).2⟩
  have hl : p.seed.live ⊆ identities := by
    apply Finset.union_subset
    · exact fun e he => Finset.mem_Icc.mpr ⟨Nat.zero_le _, (old e he).le.trans bound⟩
    · exact (Finset.filter_subset _ _).trans hb
  exact cT2_3_coherent cand acyclic aliases hl hb ok

theorem live {after : Observation R C} {start finish : Entity}
    (h : p.certified n start finish after) :
    p.births ⊆ after.live ∧ after.live ⊆ Uset p.before p.births ∧ FrontierAt finish after := by
  obtain ⟨⟨⟨lo, _, old⟩, _, eq, _⟩, ⟨le, hi⟩, issued, cand, _, ok⟩ := h
  obtain ⟨valid, rfl⟩ := (ofCandidate_eq_some _ _ _ _ _ _ _ _ _ _ _ _ _).mp ok
  have sub := liveC_subset n.mt n.idComp p.effects p.seed p.births cand
  rw [p.seed_domain] at sub
  refine ⟨?_, sub, lo.trans le, hi, ?_⟩
  · intro e he
    rw [eq, List.mem_toFinset] at he
    obtain ⟨q, hq, rfl⟩ := mem_createVals he
    exact valid.2.2.2 _ hq
  · intro e he
    rcases Finset.mem_union.mp (sub he) with prev | born
    · exact (old e prev).trans_le le
    · exact (Finset.mem_Ico.mp (issued born)).2

theorem empty_iff (empty : ∀ e, p.template e = none) (start finish : Entity)
    (after : Observation R C) :
    p.certified n start finish after ↔
      NominalCertified n.idComp n.alias_of n.controls n.focus n.containment n.marker
        p.effects n.mt p.before p.births p.results after start finish := by
  have base : p.seed = p.before := by
    apply ObservationEq
    · simp [seed, empty]
    · funext r e
      simp [seed, empty]
    · funext c e
      simp [seed, empty]
  simp only [certified, projects, honors, pin, empty, base, NominalCertified, cT2_4_acceptIff]
  simp [and_assoc, and_left_comm, and_comm]

section Enumeration

variable [Fintype C]

def targets (r : R) (e : ↥(Uset p.seed p.births)) :=
  match p.pin n r e with
  | some t => optIn (Uset p.seed p.births) (some t)
  | none => relVals n.alias_of p.effects p.seed (Uset p.seed p.births) r e

def enumerate (rels : List R) (comps : List C) : List (Observation R C) :=
  let U := Uset p.seed p.births
  let W := Vset p.seed p.births p.effects
  (tabsGen rels comps U W (p.targets n)
    (fun c e => compVals n.idComp n.alias_of p.effects p.seed U c e)).filterMap
    fun t =>
      let cand := Tabulated.ofTab U W t
      if validTab n.idComp n.alias_of n.controls n.focus n.containment n.marker
          p.effects n.mt p.seed p.births p.results cand then
        some (projC n.idComp n.alias_of n.controls n.focus p.effects n.mt p.seed p.births cand)
      else none

theorem enumerate_iff {rels : List R} {comps : List C} (hr : ∀ r, r ∈ rels)
    (hc : ∀ c, c ∈ comps) (after : Observation R C) :
    after ∈ p.enumerate n rels comps ↔ p.projects n after := by
  unfold enumerate
  dsimp only
  rw [List.mem_filterMap]
  constructor
  · rintro ⟨t, hm, ok⟩
    split_ifs at ok with hv
    cases ok
    refine ⟨Tabulated.ofTab _ _ t, ?_, (ofCandidate_eq_some _ _ _ _ _ _ _ _ _ _ _ _ _).mpr
      ⟨(validTab_iff _ _ _ _ _ _ _ _ _ _ _ t).mp hv, rfl⟩⟩
    intro r e he target pin
    have h := ((mem_tabsGen hr hc t).mp hm).1 r ⟨e, he⟩
    simp only [targets, pin] at h
    rw [ofTab_relStar_apply _ _ _ r e he]
    exact mem_optIn.mp h
  · rintro ⟨cand, keep, ok⟩
    obtain ⟨hv, rfl⟩ := (ofCandidate_eq_some _ _ _ _ _ _ _ _ _ _ _ _ _).mp ok
    let raw := tabOf p.effects p.seed p.births cand hv.1
    let t := raw.normalize n.idComp n.alias_of p.effects
    have valid := validTab_normalize n.idComp n.alias_of n.controls n.focus n.containment
      n.marker n.mt p.effects p.seed p.births p.results raw
      ((validTab_iff _ _ _ _ _ _ _ _ _ _ _ raw).mpr
        (tabOf_valid n.controls n.focus n.containment n.marker n.mt p.effects p.seed
          p.births p.results cand hv))
    refine ⟨t, (mem_tabsGen hr hc t).mpr ⟨?_, compTab_mem_compVals _ _ valid.1
      (normalize_normal _ _ raw)⟩, ?_⟩
    · intro r e
      unfold targets
      split
      next target h =>
        apply mem_optIn.mpr
        rw [← ofTab_relStar_apply _ _ t r e.val e.property]
        exact (ofTab_tabOf_relStar p.effects p.seed p.births cand hv.1 r e).trans
          (keep r e e.property target h)
      next => exact relTab_mem_relVals _ _ valid.1 r e
    · rw [ite_eq_left valid, projC_normalize]
      refine congrArg some (projC_congr _ _ _ _ _ _ _ _ _ cand
        (ofTab_tabOf_relStar _ _ _ cand hv.1) fun c e he => ?_)
      exact ofTab_tabOf_compStar _ _ _ cand hv.1 c e
        (Finset.mem_union_left _ (liveC_subset _ _ _ _ _ cand he))

end Enumeration
end Patch
end Planning

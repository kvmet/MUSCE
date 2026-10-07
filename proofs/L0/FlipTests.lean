/-
  T5.4(2) over the Layer 0 model (`docs/proofs/affordance-planning/
  05-execution-proof.md`, T5.4 and Evidence (c)): for each of the five
  variable read coordinates of the bounded model, a valid planning query, a
  root step whose `Post_Q` is one node, and a legal pair differing only at
  that coordinate whose D5.3 support verdicts differ (`flip_live₁` to
  `flip_rel`). `t5_4_frontier` is the negative clause: `L(M)` is false in
  every state with a safe frontier.

  The bounded model: identities 1 and 2, the relation `rel` read at 1 with
  target `None | 1 | 2`, and the ordinary component `flag` read at 1 and 2.
  `obs l₁ l₂ c₁ c₂ t` has liveness `l₁`, `l₂`, flag reads `c₁`, `c₂`, and
  target `t`; containment, Controls, and Focus are empty and the Id read is
  liveness (C-D1.3). The frontier is `M`, so `M` is the only frontier choice
  (C-D3.5) and an effect-free label has exactly one successor.
-/
import L0.Plan

set_option linter.unusedSectionVars false

namespace L0.FlipTests

/-! ## An effect-free step keeps the observation (C-D2.6 to C-D2.10) -/

section EffectFree

variable {R C Prm : Type} [Fintype R] [DecidableEq R] [DecidableEq C]
  {idComp : C} {alias_of : R → Option C} {controls focus : R} {mt : R → RelMeta}
  {O : Observation R C} {es : List (ResolvedEffect R C Prm)} {B : Finset Entity}

theorem graphAcyclic_none : GraphAcyclic (fun _ : Entity => (none : Option Entity)) := by
  have h : ∀ a b, GraphReach (fun _ : Entity => (none : Option Entity)) a b → False := by
    intro a b h
    induction h with
    | edge h => cases h
    | trans _ _ ih _ => exact ih
  exact fun e => h e e

theorem traceBOf_nil (β : Prm → Entity) :
    traceBOf ([] : List (ResolvedEffect R C Prm)) β = ∅ := by
  simp [traceBOf, createVals]

theorem closureC_effectFree (hes : es = []) (hB : B = ∅)
    (cand : Candidate R C) : closureC mt idComp es O B cand = ∅ := by
  subst hes hB
  unfold closureC
  refine Function.iterate_fixed ?_ _
  simp [closeStep, D0Of]

theorem liveC_effectFree (hes : es = []) (hB : B = ∅) (cand : Candidate R C) :
    liveC mt idComp es O B cand = O.live := by
  rw [liveC, closureC_effectFree hes hB, hB]
  simp [live', Uset]

theorem relStar_effectFree (hes : es = []) (hB : B = ∅) (hS : O.Supported)
    {cand : Candidate R C} (hw : cand.WF idComp alias_of es O (Uset O B)) (r : R)
    (s : Entity) : cand.relStar r s = O.relTarget r s := by
  subst hes hB
  by_cases hs : s ∈ O.live
  · exact hw.frameRel s hs r ⟨by simp [pinsRelSet], by simp [pinsRelClear],
      by simp [relByCompSet], by simp [relByCompClear]⟩
  · rw [hw.outside r s (by simpa [Uset] using hs), hS.1 r s hs]

/-- With no effects and no fresh identity, every well-formed candidate's
final relation reads are the predecessor's, given an empty Focus relation. -/
theorem finalRel_effectFree (hes : es = []) (hB : B = ∅) (hO : O.Valid)
    (hfocus : ∀ s, O.relTarget focus s = none) {cand : Candidate R C}
    (hw : cand.WF idComp alias_of es O (Uset O B)) :
    finalRel idComp alias_of controls focus es mt O B cand = O.relTarget := by
  have hrep : ∀ r s, repairedC mt idComp es O B cand r s = O.relTarget r s := by
    intro r s
    unfold repairedC repairTarget
    rw [closureC_effectFree hes hB, liveC_effectFree hes hB,
      relStar_effectFree hes hB hO.supported hw r s]
    rcases h : O.relTarget r s with _ | t
    · rfl
    · exact ite_eq_left (hO.liveTargets r s t h)
  funext r s
  unfold finalRel
  rw [liveC_effectFree hes hB]
  by_cases hs : s ∈ O.live
  · rw [ite_eq_left hs]
    by_cases hr : r = focus
    · subst hr
      rw [ite_eq_left rfl]
      unfold focusSlot
      rw [hrep, hfocus]
    · rw [ite_eq_right hr, hrep]
  · rw [ite_eq_right hs, hO.deadSource r s hs]

/-- With no effects and no fresh identity, a well-formed candidate projects to
the predecessor itself when it is coherent with an empty Focus relation. -/
theorem projC_effectFree (hes : es = []) (hB : B = ∅) (hO : O.Coherent idComp alias_of)
    (hfocus : ∀ s, O.relTarget focus s = none) {cand : Candidate R C}
    (hw : cand.WF idComp alias_of es O (Uset O B)) :
    projC idComp alias_of controls focus es mt O B cand = O := by
  have hL := liveC_effectFree (mt := mt) (idComp := idComp) (O := O) hes hB cand
  have hR := finalRel_effectFree (controls := controls) (mt := mt) hes hB hO.valid
    hfocus hw
  refine Observation.ext hL hR ?_ rfl rfl
  show compC idComp alias_of cand.compStar (liveC mt idComp es O B cand)
    (finalRel idComp alias_of controls focus es mt O B cand) = O.componentRead
  rw [hL, hR]
  funext c s
  rw [compC_apply]
  by_cases hid : c = idComp
  · subst hid
    rw [ite_eq_left rfl, hO.idRead s]
  · rw [ite_eq_right hid]
    by_cases hf : isForwardComp alias_of c = true
    · rw [ite_eq_left hf, Bool.eq_iff_iff]
      obtain ⟨r, hr⟩ := isForwardComp_eq_true.mp hf
      constructor
      · intro h
        obtain ⟨r', hr', t, ht⟩ := relPresent_true_imp h
        rw [hO.forwardRead r' c s hr', ht]
        rfl
      · intro h
        rw [hO.forwardRead r c s hr] at h
        exact relPresent_true_of_target hr (Option.isSome_iff_exists.mp h)
    · rw [ite_eq_right hf]
      by_cases hs : s ∈ O.live
      · rw [ite_eq_left hs]
        subst hes
        exact hw.frameComp s hs c ⟨hid, fun r hr => hf (isForwardComp_eq_true.mpr ⟨r, hr⟩)⟩
          ⟨by simp [pinsCompTrue], by simp [pinsCompFalse]⟩
      · rw [ite_eq_right hs]
        cases h : O.componentRead c s
        · rfl
        · exact absurd h (hO.valid.deadComponent c s hs)

/-- The candidate that keeps every primitive read. -/
def keepCand (O : Observation R C) : Candidate R C := ⟨O.relTarget, O.componentRead⟩

theorem keepCand_wf (hes : es = []) (hB : B = ∅) (hO : O.Valid) :
    (keepCand O).WF idComp alias_of es O (Uset O B) := by
  subst hes hB
  refine ⟨fun r s _ => ?_, fun r s hs => hO.deadSource r s (by simpa [Uset] using hs),
    ?_, ?_, ?_, ?_, ?_, ?_, fun _ _ _ _ => rfl, fun _ _ _ _ _ => rfl⟩
  · rcases h : O.relTarget r s with _ | t
    · exact Or.inl h
    · exact Or.inr ⟨t, by simpa [Uset] using hO.liveTargets r s t h, h⟩
  · rintro _ _ _ ⟨_, hef, _⟩
    cases hef
  · rintro _ _ ⟨_, hef, _⟩
    cases hef
  · rintro _ _ ⟨_, hef, _⟩
    cases hef
  · rintro _ _ ⟨_, hef, _⟩
    cases hef
  · rintro _ _ _ ⟨_, hef, _⟩
    cases hef
  · rintro _ _ _ ⟨_, hef, _⟩
    cases hef

/-- The kept candidate validates (C-D2.9) at an effect-free step. -/
theorem keepCand_valid (hes : es = []) (hB : B = ∅) (hO : O.Coherent idComp alias_of)
    (hfocus : ∀ s, O.relTarget focus s = none)
    (hacyc : ∀ r, (mt r).acyclic = true → GraphAcyclic (O.relTarget r))
    (β : Prm → Entity) :
    validC idComp alias_of controls focus es mt O B β (keepCand O) := by
  have hw := keepCand_wf (idComp := idComp) (alias_of := alias_of) hes hB hO.valid
  have hR := finalRel_effectFree (controls := controls) (mt := mt) hes hB hO.valid
    hfocus hw
  refine ⟨hw, fun r hr => ?_, fun r s t h => ?_, ?_⟩
  · rw [hR]
    exact hacyc r hr
  · rw [hR] at h
    rw [liveC_effectFree hes hB]
    exact hO.valid.liveTargets r s t h
  · subst hes
    intro ef hef
    cases hef

end EffectFree

/-! ## The bounded model -/

inductive XRel | containment | controls | focus | rel deriving DecidableEq

instance : Fintype XRel :=
  ⟨({XRel.containment, XRel.controls, XRel.focus, XRel.rel} : Finset XRel), by
    intro x; cases x <;> decide⟩

inductive XComp | id | marker | flag deriving DecidableEq

instance : Fintype XComp :=
  ⟨({XComp.id, XComp.marker, XComp.flag} : Finset XComp), by
    intro x; cases x <;> decide⟩

inductive XA | noop deriving DecidableEq

instance : Fintype XA := ⟨({XA.noop} : Finset XA), by intro x; cases x; decide⟩

def noAlias : XRel → Option XComp := fun _ => none

/-- Only containment is registered acyclic; `rel` admits the self-target `1`. -/
def mtX (r : XRel) : RelMeta := ⟨Cascade.detach, decide (r = XRel.containment)⟩

/-- The bounded model's state: liveness `l₁`, `l₂` of identities 1 and 2,
`flag` at 1 and 2, and the target `t` of `rel` at 1. -/
def obs (l₁ l₂ c₁ c₂ : Bool) (t : Option Entity) : Observation XRel XComp where
  live := (if l₁ then {1} else ∅) ∪ (if l₂ then {2} else ∅)
  relTarget r e := if r = XRel.rel ∧ e = 1 then t else none
  componentRead c e :=
    match c with
    | XComp.id => decide (e = 1 ∧ l₁ = true ∨ e = 2 ∧ l₂ = true)
    | XComp.marker => false
    | XComp.flag => decide (e = 1 ∧ c₁ = true ∨ e = 2 ∧ c₂ = true)
  containment := XRel.containment
  marker := XComp.marker

/-- The guardless, effect-free affordance, enabled for the live actor 1. -/
def αNoop : Schema XRel XComp Empty Empty where
  ctx := { inputs := ∅, results := ∅, rels := ∅, comps := ∅, U := {1, 2} }
  inputOrder := []
  resultOrder := []
  mode := ResolutionMode.deterministic
  auth := fun _ => true
  guards := []
  guardMasks := []
  guardReasons := []
  effectList := []

/-- The planning query from initial state `o` at frontier `M`. -/
def qOf (o : Observation XRel XComp) : PlanQuery XRel XComp Empty Empty XA where
  actor := 1
  policy := {ResolutionMode.deterministic}
  schemas := fun _ => αNoop
  known := fun _ _ => ∅
  H := 1
  X := ∅
  M := maxIdentity
  native := ⟨XComp.id, noAlias, XRel.controls, XRel.focus, mtX⟩
  goalCtx := { inputs := ∅, results := ∅, rels := ∅, comps := ∅, U := {1, 2} }
  goal := ⟨[], []⟩
  goalInputs := fun p => nomatch p
  goalMask := none
  weight := fun _ _ => 1
  init := o
  initF := maxIdentity

def noopAct : PlannedAction XA Empty := ⟨XA.noop, []⟩

def β₀ : Empty → Entity := fun p => nomatch p

/-- The single successor node of the root under `noopAct`. -/
def yOf (o : Observation XRel XComp) : PNode XRel XComp Empty XA :=
  [⟨noopAct, [], β₀, o, o, maxIdentity, maxIdentity⟩]

/-- Structural validation reads no state, so one initial state decides it for
all. -/
theorem admitted_qOf (o : Observation XRel XComp) : (qOf o).Admitted := by
  have h : (qOf (obs false false false false none)).Admitted := by decide
  exact h

theorem nil_mem_candidateArgs :
    ([] : List (PlanArgument Empty)) ∈
      candidateArgs (fun (_ : XA) (_ : Empty) => (∅ : Finset Entity)) XA.noop [] 1 := by
  unfold candidateArgs
  decide

theorem noop_mem_acts (o : Observation XRel XComp) : noopAct ∈ (qOf o).scope.acts :=
  mem_queryScope_acts (Q := (qOf o).toQuery) XA.noop (Finset.mem_singleton_self _) []
    nil_mem_candidateArgs

/-- The root's `Post_Q` under `noopAct` is the single node `yOf o`. -/
theorem post_noop {o : Observation XRel XComp} (hO : o.Coherent XComp.id noAlias)
    (hfocus : ∀ s, o.relTarget XRel.focus s = none)
    (hacyc : ∀ r, (mtX r).acyclic = true → GraphAcyclic (o.relTarget r))
    (hactor : (1 : Entity) ∈ o.live) (hF : FrontierAt maxIdentity o) :
    ∀ z, z ∈ (qOf o).validator.post [] noopAct ↔ z = yOf o := by
  have hB₀ : traceBOf ([] : List (ResolvedEffect XRel XComp Empty)) β₀ = ∅ := traceBOf_nil β₀
  intro z
  show z ∈ (qOf o).postList [] noopAct ↔ _
  rw [PlanQuery.mem_postList (noop_mem_acts o)]
  constructor
  · rintro ⟨_, ⟨⟨⟨es, _⟩, ⟨act, _⟩, ⟨β, _⟩, ⟨F', hF'⟩, tab⟩, hem, rfl⟩, hact, rfl⟩
    obtain ⟨⟨vs, -, hesEq, -, -⟩, -, -, -, hv⟩ := hem
    change act = noopAct at hact
    subst hact
    have hes : es = [] := hesEq
    subst hes
    obtain rfl : β = β₀ := funext fun p => nomatch p
    obtain rfl : F' = maxIdentity := le_antisymm hF'.2 hF'.1
    show [(qOf o).stepOf [] ([], noopAct, β₀, projC XComp.id noAlias XRel.controls
      XRel.focus [] mtX o (traceBOf [] β₀) _, maxIdentity)] = yOf o
    rw [projC_effectFree rfl hB₀ hO hfocus hv.1]
    rfl
  · rintro rfl
    have hw : (keepCand o).WF XComp.id noAlias ([] : List (ResolvedEffect XRel XComp Empty))
        o (Uset o (traceBOf [] β₀)) := keepCand_wf rfl hB₀ hO.valid
    have hv := tabOf_valid XRel.controls XRel.focus mtX [] o _ β₀ (keepCand o)
      (keepCand_valid rfl hB₀ hO hfocus hacyc β₀)
    let c : SuccChoiceT (qOf o).scope ((qOf o).curO []) ((qOf o).curF []) :=
      ⟨⟨[], mem_queryScope_schemas (Q := (qOf o).toQuery) XA.noop
          (Finset.mem_singleton_self _) [] β₀ (fun _ h => by cases h) rfl
          fun p => nomatch p⟩,
        ⟨noopAct, noop_mem_acts o⟩, ⟨β₀, fun p => nomatch p⟩,
        ⟨maxIdentity, le_refl _, le_refl _⟩, tabOf [] o (traceBOf [] β₀) (keepCand o) hw⟩
    have hin : NominalInputs ([] : List (ResolvedEffect XRel XComp Empty)) o
        (traceBOf [] β₀) β₀ maxIdentity :=
      ⟨hF, fun b hb => by rw [hB₀] at hb; exact absurd hb (Finset.notMem_empty b), rfl,
        fun p => nomatch p⟩
    have hIss : traceBOf ([] : List (ResolvedEffect XRel XComp Empty)) β₀ ⊆
        Issued maxIdentity maxIdentity := by
      rw [hB₀]
      exact Finset.empty_subset _
    have hmode : (qOf o).reg.modeAdmitted XA.noop = true := by
      simp [PlanQuery.reg, registryOf, qOf, αNoop]
    have hem : emits (qOf o).reg (qOf o).scope XComp.id noAlias XRel.controls XRel.focus
        mtX ((qOf o).curO []) ((qOf o).curF []) ((qOf o).bnd []) c :=
      ⟨⟨[], rfl, rfl, ⟨hactor, (fun _ h => by cases h), rfl, rfl⟩,
          Finset.notMem_empty _⟩, hmode, hin, hIss, hv⟩
    refine ⟨_, ⟨c, hem, rfl⟩, rfl, ?_⟩
    show yOf o = [(qOf o).stepOf [] ([], noopAct, β₀, projC XComp.id noAlias XRel.controls
      XRel.focus [] mtX o (traceBOf [] β₀) (Tabulated.ofTab (Uset o (traceBOf [] β₀))
        (Vset o (traceBOf [] β₀) []) (tabOf [] o (traceBOf [] β₀) (keepCand o) hw)),
      maxIdentity)]
    rw [projC_effectFree rfl hB₀ hO hfocus hv.1]
    rfl

/-! ## T5.4(2): one flipping pair per coordinate -/

/-- T5.4(2) at one coordinate: `o₁` and `o₂` are legal (C-D1.3 coherent with
safe frontier `M`), and a valid query has a root step whose `Post_Q` is the
single node `y`. With equal store, frontier, witness node, and query data,
the D5.3 support test accepts `o₁` with witness `y` and rejects `o₂`. -/
def FlipsAt (o₁ o₂ : Observation XRel XComp) : Prop :=
  o₁.Coherent XComp.id noAlias ∧ o₂.Coherent XComp.id noAlias ∧
    FrontierAt maxIdentity o₁ ∧ FrontierAt maxIdentity o₂ ∧
    ∃ (Q : PlanQuery XRel XComp Empty Empty XA) (a : PlannedAction XA Empty)
      (y : PNode XRel XComp Empty XA),
      Q.Valid ∧ (∀ z, z ∈ Q.validator.post [] a ↔ z = y) ∧
        Q.validator.st y = (o₁, maxIdentity, Q.bnd y) ∧
        Q.validator.support (o₁, maxIdentity, Q.bnd y) [] a = some y ∧
        Q.validator.support (o₂, maxIdentity, Q.bnd y) [] a = none

theorem flipsAt_of {o₁ o₂ : Observation XRel XComp} (h₁ : o₁.Coherent XComp.id noAlias)
    (h₂ : o₂.Coherent XComp.id noAlias) (hF₁ : FrontierAt maxIdentity o₁)
    (hF₂ : FrontierAt maxIdentity o₂) (hfocus : ∀ s, o₁.relTarget XRel.focus s = none)
    (hacyc : ∀ r, (mtX r).acyclic = true → GraphAcyclic (o₁.relTarget r))
    (hactor : (1 : Entity) ∈ o₁.live) (hne : o₂ ≠ o₁) : FlipsAt o₁ o₂ := by
  have hpost := post_noop h₁ hfocus hacyc hactor hF₁
  obtain ⟨hs, hn⟩ := t5_4_flip (qOf o₁).validator hpost
  exact ⟨h₁, h₂, hF₁, hF₂, qOf o₁, noopAct, yOf o₁, ⟨admitted_qOf o₁, h₁, hF₁⟩, hpost,
    rfl, hs, hn _ fun h => hne (congrArg Prod.fst h)⟩

theorem obs_focus (l₁ l₂ c₁ c₂ : Bool) (t : Option Entity) :
    ∀ s, (obs l₁ l₂ c₁ c₂ t).relTarget XRel.focus s = none := by
  intro s
  simp [obs]

theorem obs_acyclic (l₁ l₂ c₁ c₂ : Bool) (t : Option Entity) :
    ∀ r, (mtX r).acyclic = true → GraphAcyclic ((obs l₁ l₂ c₁ c₂ t).relTarget r) := by
  intro r hr
  obtain rfl : r = XRel.containment := by simpa [mtX] using hr
  have h : (obs l₁ l₂ c₁ c₂ t).relTarget XRel.containment = fun _ => none := by
    funext e
    simp [obs]
  rw [h]
  exact graphAcyclic_none

theorem obs_frontier (l₁ l₂ c₁ c₂ : Bool) (t : Option Entity) :
    FrontierAt maxIdentity (obs l₁ l₂ c₁ c₂ t) := by
  refine ⟨by decide, le_refl _, fun e he => ?_⟩
  have : e = 1 ∨ e = 2 := by
    simp only [obs, Finset.mem_union] at he
    split at he <;> split at he <;> simp_all
  rcases this with rfl | rfl <;> decide

/-- Legality (C-D1.3): the checks over the live set, given that a flag or a
target needs a live subject (the dead reads of `Observation.Supported`). -/
theorem obs_coherent {l₁ l₂ c₁ c₂ : Bool} {t : Option Entity}
    (hc₁ : c₁ = true → l₁ = true) (hc₂ : c₂ = true → l₂ = true)
    (ht : t ≠ none → l₁ = true)
    (hlive : (obs l₁ l₂ c₁ c₂ t).CoherentOnLive XComp.id noAlias) :
    (obs l₁ l₂ c₁ c₂ t).Coherent XComp.id noAlias := by
  refine (Observation.coherentOnLive_iff ⟨fun r e he => ?_, fun c e he => ?_⟩).mp hlive
  · simp only [obs, Finset.mem_union] at he ⊢
    split_ifs with h
    · obtain ⟨-, rfl⟩ := h
      by_contra hn
      exact he (Or.inl (by rw [ht hn]; simp))
    · rfl
  · simp only [obs, Finset.mem_union] at he ⊢
    cases c <;> simp only [decide_eq_true_eq, not_or, not_and, Bool.false_eq_true,
      not_false_eq_true]
    · refine ⟨fun h1 hl => he (Or.inl ?_), fun h2 hl => he (Or.inr ?_)⟩ <;> simp_all
    · refine ⟨fun h1 hc => he (Or.inl ?_), fun h2 hc => he (Or.inr ?_)⟩ <;> simp_all

theorem flip_live₁ : FlipsAt (obs true true false false none) (obs false true false false none) :=
  flipsAt_of (obs_coherent (by decide) (by decide) (by decide) (by decide))
    (obs_coherent (by decide) (by decide) (by decide) (by decide))
    (obs_frontier ..) (obs_frontier ..) (obs_focus _ _ _ _ _) (obs_acyclic _ _ _ _ _) (by decide)
    fun h => absurd (congrArg Observation.live h) (by decide)

theorem flip_live₂ : FlipsAt (obs true true false false none) (obs true false false false none) :=
  flipsAt_of (obs_coherent (by decide) (by decide) (by decide) (by decide))
    (obs_coherent (by decide) (by decide) (by decide) (by decide))
    (obs_frontier ..) (obs_frontier ..) (obs_focus _ _ _ _ _) (obs_acyclic _ _ _ _ _) (by decide)
    fun h => absurd (congrArg Observation.live h) (by decide)

theorem flip_flag₁ :
    FlipsAt (obs true true true true (some 1)) (obs true true false true (some 1)) :=
  flipsAt_of (obs_coherent (by decide) (by decide) (by decide) (by decide))
    (obs_coherent (by decide) (by decide) (by decide) (by decide))
    (obs_frontier ..) (obs_frontier ..) (obs_focus _ _ _ _ _) (obs_acyclic _ _ _ _ _) (by decide)
    fun h => absurd (congrFun (congrFun (congrArg Observation.componentRead h) XComp.flag) 1)
      (by decide)

theorem flip_flag₂ :
    FlipsAt (obs true true true true (some 1)) (obs true true true false (some 1)) :=
  flipsAt_of (obs_coherent (by decide) (by decide) (by decide) (by decide))
    (obs_coherent (by decide) (by decide) (by decide) (by decide))
    (obs_frontier ..) (obs_frontier ..) (obs_focus _ _ _ _ _) (obs_acyclic _ _ _ _ _) (by decide)
    fun h => absurd (congrFun (congrFun (congrArg Observation.componentRead h) XComp.flag) 2)
      (by decide)

theorem flip_rel :
    FlipsAt (obs true true true true (some 1)) (obs true true true true none) :=
  flipsAt_of (obs_coherent (by decide) (by decide) (by decide) (by decide))
    (obs_coherent (by decide) (by decide) (by decide) (by decide))
    (obs_frontier ..) (obs_frontier ..) (obs_focus _ _ _ _ _) (obs_acyclic _ _ _ _ _) (by decide)
    fun h => absurd (congrFun (congrFun (congrArg Observation.relTarget h) XRel.rel) 1)
      (by decide)

end L0.FlipTests

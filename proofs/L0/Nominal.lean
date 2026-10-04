/-
  The successful transition relation of Layer 0 Section 2.

  A disagreement between these definitions and
  `docs/proofs/affordance-planning/` is a bug in this file; the specification
  is ground truth.
-/
import L0.Observation
import L0.Transitions
import L0.Language

/-! # Effects (C-D1.7), the candidate construction (C-D2.6 to C-D2.9),
    and the combined relation `Nominal` (C-D2.5) -/

namespace L0

section Effects

variable {R C P L Prm : Type}

/--
The complete effect vocabulary of C-D1.7. `e` and `t` are Entity terms in
effect scope, `r` and `c` are registered identifiers, and `p` declares an
Entity result. There is no Stay clause: preservation is part of the
transition relation.
-/
inductive Effect (P L R C Prm : Type) where
  | setRelation (e : Term P L) (r : R) (t : Term P L)
  | clearRelation (e : Term P L) (r : R)
  | setComponent (e : Term P L) (c : C)
  | removeComponent (e : Term P L) (c : C)
  | setLocus (e : Term P L) (t : Term P L)
  | clearLocus (e : Term P L)
  | create (p : Prm)
  | destroy (e : Term P L)

/-- An effect whose Entity terms have been resolved (C-D2.1, via C-T1.1). -/
inductive ResolvedEffect (R C Prm : Type) where
  | setRelation (e : Entity) (r : R) (t : Entity)
  | clearRelation (e : Entity) (r : R)
  | setComponent (e : Entity) (c : C)
  | removeComponent (e : Entity) (c : C)
  | setLocus (e : Entity) (t : Entity)
  | clearLocus (e : Entity)
  | create (p : Prm)
  | destroy (e : Entity)

/-- Resolve every effect term with the resolver of C-T1.1. -/
def resolveEffect (η : Env P) (ρ : L → Entity) :
    Effect P L R C Prm → ResolvedEffect R C Prm
  | .setRelation e r t => .setRelation (resolve e η ρ) r (resolve t η ρ)
  | .clearRelation e r => .clearRelation (resolve e η ρ) r
  | .setComponent e c => .setComponent (resolve e η ρ) c
  | .removeComponent e c => .removeComponent (resolve e η ρ) c
  | .setLocus e t => .setLocus (resolve e η ρ) (resolve t η ρ)
  | .clearLocus e => .clearLocus (resolve e η ρ)
  | .create p => .create p
  | .destroy e => .destroy (resolve e η ρ)

end Effects

/-! ## The admitted schema/query boundary (C-D1.2, C-D1.6, C-D1.7)

The combined gate over a context, an environment, a guard formula, and the
effect list. It checks context well-formedness, the formula boundary,
environment admission, and effect admission together, without reading the
observation; planner proofs assume it. -/

section Admitted

variable {R C P L Prm : Type}

/-- The Entity terms an effect reads. -/
def Effect.terms : Effect P L R C Prm → List (Term P L)
  | .setRelation e _ t => [e, t]
  | .clearRelation e _ => [e]
  | .setComponent e _ => [e]
  | .removeComponent e _ => [e]
  | .setLocus e t => [e, t]
  | .clearLocus e => [e]
  | .create _ => []
  | .destroy e => [e]

/-- Effect admission (C-D1.7): Entity terms are admitted in effect scope (no
locals), relation and component identifiers are registered, and `Create` names
a declared Entity result. -/
def Effect.Admitted (Γ : Context R C P) : Effect P L R C P → Prop
  | .setRelation e r t =>
      r ∈ Γ.rels ∧ e.AdmittedAt Γ .effect ∧ t.AdmittedAt Γ .effect
  | .clearRelation e r => r ∈ Γ.rels ∧ e.AdmittedAt Γ .effect
  | .setComponent e c => c ∈ Γ.comps ∧ e.AdmittedAt Γ .effect
  | .removeComponent e c => c ∈ Γ.comps ∧ e.AdmittedAt Γ .effect
  | .setLocus e t => e.AdmittedAt Γ .effect ∧ t.AdmittedAt Γ .effect
  | .clearLocus e => e.AdmittedAt Γ .effect
  | .create p => p ∈ Γ.results
  | .destroy e => e.AdmittedAt Γ .effect

/-- An effect's resolved Entity identities all lie in `U`. -/
def ResolvedEffect.Mem (U : Finset Entity) : ResolvedEffect R C P → Prop
  | .setRelation e _ t => e ∈ U ∧ t ∈ U
  | .clearRelation e _ => e ∈ U
  | .setComponent e _ => e ∈ U
  | .removeComponent e _ => e ∈ U
  | .setLocus e t => e ∈ U ∧ t ∈ U
  | .clearLocus e => e ∈ U
  | .create _ => True
  | .destroy e => e ∈ U

/-- The admitted schema/query boundary: a well-formed context (parameter
identifiers unique across the affordance), the formula boundary of C-D1.6, an
environment whose supplied identities lie in the finite universe, and every
effect admitted. Checked before evaluation and without reading the state; the
premises planner proofs assume. -/
def Admitted (Γ : Context R C P) (η : Env P) (F : Formula P L R C)
    (es : List (Effect P L R C P)) : Prop :=
  Γ.Valid ∧ Formula.Admitted Γ F ∧ η.Admitted Γ ∧
    ∀ ef ∈ es, Effect.Admitted Γ ef

/-- Every identity resolved from an admitted effect lies in the finite
universe `U`. -/
theorem resolveEffect_mem_universe {Γ : Context R C P} {η : Env P}
    {ρ : L → Entity} (hη : η.Admitted Γ) (hρ : ∀ x, ρ x ∈ Γ.U)
    {ef : Effect P L R C P} (had : Effect.Admitted Γ ef) :
    ResolvedEffect.Mem Γ.U (resolveEffect η ρ ef) := by
  cases ef with
  | setRelation e r t =>
      obtain ⟨_, he, ht⟩ := had
      exact ⟨resolve_mem_universe he hη hρ, resolve_mem_universe ht hη hρ⟩
  | clearRelation e r =>
      obtain ⟨_, he⟩ := had
      exact resolve_mem_universe he hη hρ
  | setComponent e c =>
      obtain ⟨_, he⟩ := had
      exact resolve_mem_universe he hη hρ
  | removeComponent e c =>
      obtain ⟨_, he⟩ := had
      exact resolve_mem_universe he hη hρ
  | setLocus e t =>
      obtain ⟨he, ht⟩ := had
      exact ⟨resolve_mem_universe he hη hρ, resolve_mem_universe ht hη hρ⟩
  | clearLocus e =>
      exact resolve_mem_universe had hη hρ
  | create _ => trivial
  | destroy e => exact resolve_mem_universe had hη hρ

end Admitted

/--
`FreshAt F B` is freshness *eligibility* only: every candidate is at or above
the frontier and inside the identity space. The allocation certificate,
distinctness, and final liveness are Section 3 obligations (C-D2.2, C-D3.4).
-/
def FreshAt (F : Entity) (B : Finset Entity) : Prop :=
  ∀ b ∈ B, F ≤ b ∧ b ≤ maxIdentity

/-- The frontier form of C-D3.4: `1 <= F <= M` and every live identity is
below `F`. -/
def FrontierAt {R C : Type} (F : Entity) (O : Observation R C) : Prop :=
  1 ≤ F ∧ F ≤ maxIdentity ∧ ∀ e ∈ O.live, e < F

section Normalization

variable {R C Prm : Type} [Fintype R]

/-- The despawn-source kinds, enumerated exactly (C-D2.7). -/
def rsOf (mt : R → RelMeta) : Finset R :=
  Finset.filter (fun r => decide ((mt r).cascade = Cascade.despawnSources))
    Finset.univ

theorem mem_rsOf {mt : R → RelMeta} {r : R} : r ∈ rsOf mt ↔ despawnRel mt r := by
  simp [rsOf, despawnRel]

/-- Exact predecessor enumeration on `U` in the patched graph (C-D2.7). -/
def predsOf (P : R → Entity → Option Entity) (U : Finset Entity) (r : R)
    (t : Entity) : Finset Entity :=
  U.filter (fun s => P r s = some t)

theorem mem_predsOf {P : R → Entity → Option Entity} {U : Finset Entity} {r t s} :
    s ∈ predsOf P U r t ↔ s ∈ U ∧ P r s = some t := by
  simp [predsOf, Finset.mem_filter]

/-- An exact relation-target pin (C-D2.4 normalization to the native slot). -/
def pinsRelSet (es : List (ResolvedEffect R C Prm)) (r : R) (s t : Entity) : Prop :=
  ∃ ef ∈ es, ef = ResolvedEffect.setRelation s r t

def pinsRelClear (es : List (ResolvedEffect R C Prm)) (r : R) (s : Entity) : Prop :=
  ∃ ef ∈ es, ef = ResolvedEffect.clearRelation s r

/-- A component effect on a relation forward-component constrains that
relation slot instead (C-D2.4; C-D2.2 "native component aliases"). Effects
that differ only by an alias constrain the single function
`Candidate.relStar`, so slot agreement is enforced per native slot. -/
def relByCompSet (alias_of : R → Option C) (es : List (ResolvedEffect R C Prm))
    (r : R) (s : Entity) : Prop :=
  ∃ ef ∈ es, ∃ c, ef = ResolvedEffect.setComponent s c ∧ alias_of r = some c

def relByCompClear (alias_of : R → Option C) (es : List (ResolvedEffect R C Prm))
    (r : R) (s : Entity) : Prop :=
  ∃ ef ∈ es, ∃ c, ef = ResolvedEffect.removeComponent s c ∧ alias_of r = some c

/-- An ordinary component excludes `Id` and registered forward-components
(C-D2.6). -/
def ordinaryComp (idComp : C) (alias_of : R → Option C) (c : C) : Prop :=
  c ≠ idComp ∧ ∀ r, alias_of r ≠ some c

def pinsCompTrue (es : List (ResolvedEffect R C Prm)) (c : C) (s : Entity) : Prop :=
  ∃ ef ∈ es, ef = ResolvedEffect.setComponent s c

def pinsCompFalse (es : List (ResolvedEffect R C Prm)) (c : C) (s : Entity) : Prop :=
  ∃ ef ∈ es, ef = ResolvedEffect.removeComponent s c

end Normalization

section Candidate

variable {R C Prm : Type}

/--
The candidate patch of C-D2.6: total choices for the relation targets `P*` and
ordinary-component presence `C*`. Values outside `U` are never read by the
construction, so well-formedness keeps them empty without loss of successors.
-/
structure Candidate (R C : Type) where
  relStar : R → Entity → Option Entity
  compStar : C → Entity → Bool

/-- Well-formedness of a candidate (C-D2.6): target ranges, simultaneous pin
agreement (C-D2.4), the negative frame on unmentioned old slots, and the
vacuity of out-of-range assignments. Conflicting pins on one slot make this
unsatisfiable, so an impossible conjunction has no successor (C-D2.5). -/
structure Candidate.WF {R C Prm : Type} (idComp : C) (alias_of : R → Option C)
    (es : List (ResolvedEffect R C Prm)) (O : Observation R C)
    (U : Finset Entity) (cand : Candidate R C) : Prop where
  targets : ∀ r s, s ∈ U → cand.relStar r s = none ∨ ∃ t ∈ U, cand.relStar r s = some t
  outside : ∀ r s, s ∉ U → cand.relStar r s = none
  setPins : ∀ r s t, pinsRelSet es r s t → cand.relStar r s = some t
  clearPins : ∀ r s, pinsRelClear es r s → cand.relStar r s = none
  compSetPins : ∀ r s, relByCompSet alias_of es r s → ∃ t ∈ U, cand.relStar r s = some t
  compClearPins : ∀ r s,
    relByCompClear alias_of es r s → cand.relStar r s = none
  compTrue : ∀ c s, ordinaryComp idComp alias_of c →
    pinsCompTrue es c s → cand.compStar c s = true
  compFalse : ∀ c s, ordinaryComp idComp alias_of c →
    pinsCompFalse es c s → cand.compStar c s = false
  frameRel : ∀ s ∈ O.live, ∀ r,
    (¬ ∃ t, pinsRelSet es r s t) ∧ ¬ pinsRelClear es r s ∧
      ¬ relByCompSet alias_of es r s ∧ ¬ relByCompClear alias_of es r s →
    cand.relStar r s = O.relTarget r s
  frameComp : ∀ s ∈ O.live, ∀ c, ordinaryComp idComp alias_of c →
    (¬ pinsCompTrue es c s) ∧ (¬ pinsCompFalse es c s) →
    cand.compStar c s = O.componentRead c s

/-- Every patched target lies in `U` (C-T2.1's assumption, discharged by the
`targets` and `outside` clauses). -/
theorem wf_hP {R C Prm : Type} {idComp : C} {alias_of : R → Option C}
    {es : List (ResolvedEffect R C Prm)} {O : Observation R C} {U : Finset Entity}
    (cand : Candidate R C) (hw : cand.WF idComp alias_of es O U)
    {r : R} {x y : Entity} (h : cand.relStar r x = some y) : y ∈ U := by
  by_cases hx : x ∈ U
  · rcases hw.targets r x hx with hn | ⟨t, htU, h2⟩
    · exact absurd h (by rw [hn]; simp)
    · have hty : t = y := Option.some_inj.mp (h2.symm.trans h)
      rw [← hty]
      exact htU
  · have hno := hw.outside r x hx
    rw [hno] at h
    exact absurd h (by simp)

end Candidate

section Construction

variable {R C Prm : Type} [Fintype R] [DecidableEq R] [DecidableEq C]

/-- `U = O.L ∪ B` (C-D2.2). -/
def Uset (O : Observation R C) (B : Finset Entity) : Finset Entity :=
  O.live ∪ B

/-- The roots `D0` of C-D2.7: the identities in `U` named by `Destroy` or
`RemoveComponent (Id)`. -/
def D0Of (idComp : C) (es : List (ResolvedEffect R C Prm)) (U : Finset Entity) :
    Finset Entity :=
  U.filter (fun s =>
    (es.any fun ef => match ef with | .destroy e => decide (e = s) | _ => false) ||
      (es.any fun ef => match ef with
        | .removeComponent e c => decide (e = s) && decide (c = idComp)
        | _ => false))

/--
The death closure of C-D2.7 as the bounded iteration of `closeStep` over the
exact predecessor enumeration of the patched graph (agreement with the
worklist and reachability: `cT2_1_reach`, `cT2_1_least`; termination:
`cT2_1_fix`).
-/
def closureC (mt : R → RelMeta) (idComp : C)
    (es : List (ResolvedEffect R C Prm))
    (O : Observation R C) (B : Finset Entity) (cand : Candidate R C) :
    Finset Entity :=
  Nat.iterate (closeStep (rsOf mt)
    (predsOf cand.relStar (Uset O B))
    (D0Of idComp es (Uset O B))) (Uset O B).card ∅

/-- `L' = U minus D` (C-D2.7). -/
def liveC (mt : R → RelMeta) (idComp : C)
    (es : List (ResolvedEffect R C Prm))
    (O : Observation R C) (B : Finset Entity) (cand : Candidate R C) :
    Finset Entity :=
  live' (Uset O B) (closureC mt idComp es O B cand)

/-- The per-slot repair of C-D2.8 on the patched graph. -/
noncomputable def repairedC (mt : R → RelMeta) (idComp : C)
    (es : List (ResolvedEffect R C Prm))
    (O : Observation R C) (B : Finset Entity) (cand : Candidate R C)
    (r : R) : Entity → Option Entity :=
  repairTarget mt cand.relStar (closureC mt idComp es O B cand)
    (liveC mt idComp es O B cand) r

/-- The repaired Controls graph, over which Focus validity is decided
(C-D2.9). C-D2.8 removes the outgoing relation edges of dead subjects, so
`gCtrlC` keeps a repaired Controls target only for a live source: a dead
subject has no Controls edge. This makes every Controls walk start at a live
identity, so a Focus edge kept by C-D2.9 has a live target (C-D1.3: a relation
read has type `I -> Option L`). -/
noncomputable def gCtrlC (mt : R → RelMeta) (idComp : C)
    (es : List (ResolvedEffect R C Prm))
    (controls : R) (O : Observation R C) (B : Finset Entity)
    (cand : Candidate R C) : Entity → Option Entity :=
  fun s => if s ∈ liveC mt idComp es O B cand then
    repairedC mt idComp es O B cand controls s else none

/-- A live source's Controls edge is its repaired Controls target. -/
theorem gCtrlC_live (mt : R → RelMeta) (idComp : C)
    (es : List (ResolvedEffect R C Prm)) (controls : R) (O : Observation R C)
    (B : Finset Entity) (cand : Candidate R C) {s}
    (hs : s ∈ liveC mt idComp es O B cand) :
    gCtrlC mt idComp es controls O B cand s =
      repairedC mt idComp es O B cand controls s :=
  if_pos hs

/-- A dead source has no Controls edge (C-D2.8). -/
theorem gCtrlC_dead (mt : R → RelMeta) (idComp : C)
    (es : List (ResolvedEffect R C Prm)) (controls : R) (O : Observation R C)
    (B : Finset Entity) (cand : Candidate R C) {s}
    (hs : s ∉ liveC mt idComp es O B cand) :
    gCtrlC mt idComp es controls O B cand s = none :=
  if_neg hs

/-- Focus retention (C-D2.9): a Focus edge `s -> t` is kept exactly when its
target `t` is a proper Controls descendant of its source `s`, that is, when
`t ≠ s` and following the repaired Controls graph `G_ctl` from `t` reaches `s`
along a nonempty path. For example, `G_ctl(t) = Some(s)` permits `Focus(s) =
Some(t)`. A nonempty walk starts at a live identity (`gCtrlC_reach_srcLive`), so
the kept target is live. -/
noncomputable def focusSlot (idComp : C) (alias_of : R → Option C)
    (controls focus : R)
    (es : List (ResolvedEffect R C Prm))
    (mt : R → RelMeta) (O : Observation R C) (B : Finset Entity)
    (cand : Candidate R C) : Entity → Option Entity := by
  classical
  exact fun s => match cand.relStar focus s with
    | some t =>
        if t ≠ s ∧ GraphReach (gCtrlC mt idComp es controls O B cand) t s then
          some t
        else none
    | none => none

/--
The final relation slots: survivors take the repaired target, with the Focus
slot decided by C-D2.9 validity; dead subjects lose every outgoing relation
(the first sentence of C-D2.8).
-/
noncomputable def finalRel (idComp : C) (alias_of : R → Option C) (controls focus : R)
    (es : List (ResolvedEffect R C Prm)) (mt : R → RelMeta)
    (O : Observation R C) (B : Finset Entity) (cand : Candidate R C) :
    R → Entity → Option Entity := by
  classical
  exact fun r s =>
    if s ∈ liveC mt idComp es O B cand then
      if r = focus then
        focusSlot idComp alias_of controls focus es mt O B cand s
      else repairedC mt idComp es O B cand r s
    else none


/-- A live survivor's Focus-slot value is the guarded focus slot. -/
theorem finalRel_focus_live (idComp : C) (alias_of : R → Option C)
    (controls focus : R) (es : List (ResolvedEffect R C Prm))
    (mt : R → RelMeta) (O : Observation R C) (B : Finset Entity)
    (cand : Candidate R C) {r : R} {s : Entity} (hrf : r = focus)
    (hs : s ∈ liveC mt idComp es O B cand) :
    finalRel idComp alias_of controls focus es mt O B cand r s =
      focusSlot idComp alias_of controls focus es mt O B cand s := by
  classical
  show (if s ∈ liveC mt idComp es O B cand then
      (if r = focus then focusSlot idComp alias_of controls focus es mt O B cand s
        else repairedC mt idComp es O B cand r s) else none : Option Entity) =
      focusSlot idComp alias_of controls focus es mt O B cand s
  rw [if_pos hs]
  exact if_pos hrf

/-- A live survivor's ordinary slot is the repaired target. -/
theorem finalRel_other (idComp : C) (alias_of : R → Option C)
    (controls focus : R) (es : List (ResolvedEffect R C Prm))
    (mt : R → RelMeta) (O : Observation R C) (B : Finset Entity)
    (cand : Candidate R C) {r : R} {s : Entity} (hcf : r ≠ focus)
    (hs : s ∈ liveC mt idComp es O B cand) :
    finalRel idComp alias_of controls focus es mt O B cand r s =
      repairedC mt idComp es O B cand r s := by
  classical
  show (if s ∈ liveC mt idComp es O B cand then
      (if r = focus then focusSlot idComp alias_of controls focus es mt O B cand s
        else repairedC mt idComp es O B cand r s) else none : Option Entity) =
      repairedC mt idComp es O B cand r s
  rw [if_pos hs]
  exact if_neg hcf

/-- A dead source has no final relation target. -/
theorem finalRel_dead (idComp : C) (alias_of : R → Option C)
    (controls focus : R) (es : List (ResolvedEffect R C Prm))
    (mt : R → RelMeta) (O : Observation R C) (B : Finset Entity)
    (cand : Candidate R C) {r : R} {s : Entity}
    (hs : s ∉ liveC mt idComp es O B cand) :
    finalRel idComp alias_of controls focus es mt O B cand r s = none := by
  classical
  show (if s ∈ liveC mt idComp es O B cand then
      (if r = focus then focusSlot idComp alias_of controls focus es mt O B cand s
        else repairedC mt idComp es O B cand r s) else none : Option Entity) = none
  exact if_neg hs

/-- The guarded focus slot inverts exactly to a live candidate edge whose target
is a proper Controls descendant. -/
theorem focusSlot_eq_some_iff (idComp : C) (alias_of : R → Option C)
    (controls focus : R) (es : List (ResolvedEffect R C Prm))
    (mt : R → RelMeta) (O : Observation R C) (B : Finset Entity)
    (cand : Candidate R C) (s t : Entity) :
    focusSlot idComp alias_of controls focus es mt O B cand s = some t ↔
      cand.relStar focus s = some t ∧ t ≠ s ∧
        GraphReach (gCtrlC mt idComp es controls O B cand) t s := by
  classical
  constructor
  · intro h
    rcases hst : cand.relStar focus s with _|u
    · rw [show focusSlot idComp alias_of controls focus es mt O B cand s = none
          from by unfold focusSlot; rw [hst]] at h
      exact absurd h (by simp)
    · rw [show focusSlot idComp alias_of controls focus es mt O B cand s =
            (if u ≠ s ∧ GraphReach (gCtrlC mt idComp es controls O B cand) u s
              then some u else none)
          from by unfold focusSlot; rw [hst]] at h
      rcases Classical.em (u ≠ s ∧ GraphReach (gCtrlC mt idComp es controls O B cand) u s)
          with hcond | hcond
      · rw [if_pos hcond] at h
        have hut : u = t := Option.some_inj.mp h
        subst hut
        exact ⟨rfl, hcond.1, hcond.2⟩
      · rw [if_neg hcond] at h
        exact absurd h (by simp)
  · rintro ⟨hst, hne, hgr⟩
    rw [show focusSlot idComp alias_of controls focus es mt O B cand s =
          (if t ≠ s ∧ GraphReach (gCtrlC mt idComp es controls O B cand) t s
            then some t else none)
        from by unfold focusSlot; rw [hst]]
    rw [if_pos ⟨hne, hgr⟩]

/-- A Controls edge exists only out of a live source (C-D2.8 dead-source edge
removal). -/
theorem gCtrlC_edge_srcLive (mt : R → RelMeta) (idComp : C)
    (es : List (ResolvedEffect R C Prm)) (controls : R) (O : Observation R C)
    (B : Finset Entity) (cand : Candidate R C) {a b}
    (hab : gCtrlC mt idComp es controls O B cand a = some b) :
    a ∈ liveC mt idComp es O B cand := by
  classical
  by_cases hs : a ∈ liveC mt idComp es O B cand
  · exact hs
  · rw [gCtrlC_dead mt idComp es controls O B cand hs] at hab
    exact absurd hab (by simp)

/-- Every Controls walk starts at a live identity: a positive-length walk uses a
first edge, which `gCtrlC` gives only to a live source. -/
theorem gCtrlC_reach_srcLive (mt : R → RelMeta) (idComp : C)
    (es : List (ResolvedEffect R C Prm)) (controls : R) (O : Observation R C)
    (B : Finset Entity) (cand : Candidate R C) :
    ∀ {a b}, GraphReach (gCtrlC mt idComp es controls O B cand) a b →
      a ∈ liveC mt idComp es O B cand := by
  intro a b hr
  induction hr with
  | edge hab => exact gCtrlC_edge_srcLive mt idComp es controls O B cand hab
  | trans hab _ ih1 _ => exact ih1

/-- `c` names the forward-component of some registered relation (C-D2.4). -/
def isForwardComp (alias_of : R → Option C) (c : C) : Bool :=
  decide (∃ r : R, alias_of r = some c)

theorem isForwardComp_eq_true {alias_of : R → Option C} {c : C} :
    isForwardComp alias_of c = true ↔ ∃ r, alias_of r = some c :=
  decide_eq_true_iff

theorem isForwardComp_false_of_forall {alias_of : R → Option C} {c : C}
    (h : ∀ r, alias_of r ≠ some c) : isForwardComp alias_of c = false :=
  decide_eq_false_iff_not.mpr (not_exists.mpr h)

/-- A relation forward-component is present at `s` exactly when one of its
registered relations has a final target at `s` (C-D1.3: a relation
forward-component read equals whether its corresponding `R_r(i)` is set). -/
def relPresent (alias_of : R → Option C)
    (rel : R → Entity → Option Entity) (c : C) (s : Entity) : Bool :=
  decide (∃ r : R, decide (alias_of r = some c) && (rel r s).isSome = true)

theorem relPresent_true_of_target {alias_of : R → Option C}
    {rel : R → Entity → Option Entity} {r : R} {c : C} {s : Entity}
    (hr : alias_of r = some c) (ht : ∃ t, rel r s = some t) :
    relPresent alias_of rel c s = true := by
  obtain ⟨t, ht⟩ := ht
  exact decide_eq_true_iff.mpr ⟨r, by simp [hr, ht]⟩

theorem relPresent_true_imp {alias_of : R → Option C}
    {rel : R → Entity → Option Entity} {c : C} {s : Entity}
    (h : relPresent alias_of rel c s = true) :
    ∃ r, alias_of r = some c ∧ ∃ t, rel r s = some t := by
  obtain ⟨r, h⟩ := decide_eq_true_iff.mp h
  rw [Bool.and_eq_true] at h
  obtain ⟨h1, h2⟩ := h
  refine ⟨r, decide_eq_true_iff.mp h1, ?_⟩
  cases hrel : rel r s with
  | some t => exact ⟨t, rfl⟩
  | none => exact absurd h2 (by simp [hrel])

theorem relPresent_false_of_dead {alias_of : R → Option C}
    {rel : R → Entity → Option Entity} {c : C} {s : Entity}
    (hdead : ∀ r, rel r s = none) : relPresent alias_of rel c s = false := by
  rw [relPresent, decide_eq_false_iff_not]
  intro ⟨r, h⟩
  rw [Bool.and_eq_true] at h
  obtain ⟨_, h2⟩ := h
  exact absurd h2 (by rw [hdead r]; simp)

/-- Pointwise agreement of the relation reads at `s` transports to `relPresent`. -/
theorem relPresent_congr {alias_of : R → Option C}
    {rel₁ rel₂ : R → Entity → Option Entity} {c : C} {s : Entity}
    (h : ∀ r, rel₁ r s = rel₂ r s) :
    relPresent alias_of rel₁ c s = relPresent alias_of rel₂ c s := by
  classical
  have key : (∃ r : R, decide (alias_of r = some c) && (rel₁ r s).isSome = true) ↔
      (∃ r : R, decide (alias_of r = some c) && (rel₂ r s).isSome = true) :=
    ⟨fun ⟨r, hr⟩ => ⟨r, by rw [← h r]; exact hr⟩,
     fun ⟨r, hr⟩ => ⟨r, by rw [h r]; exact hr⟩⟩
  by_cases hp : ∃ r : R, decide (alias_of r = some c) && (rel₁ r s).isSome = true
  · rw [relPresent, relPresent, decide_eq_true_iff.mpr hp,
      decide_eq_true_iff.mpr (key.mp hp)]
  · have hnq : ¬ ∃ r : R, decide (alias_of r = some c) && (rel₂ r s).isSome = true :=
      fun hq => hp (key.mpr hq)
    rw [relPresent, relPresent, decide_eq_false_iff_not.mpr hp,
      decide_eq_false_iff_not.mpr hnq]

/-- The derived component read of C-D1.3 and C-D2.9, computed from the primitive
reads rather than read as an independent slot: `Id` presence is liveness, a
relation forward-component's presence is the final relation target being set, and
an ordinary component takes its chosen value `comp` (`C*`) on a survivor and
`false` otherwise. `live` is the survivor set `L'` and `rel` the final relation
reads. -/
def compC (idComp : C) (alias_of : R → Option C)
    (comp : C → Entity → Bool) (live : Finset Entity)
    (rel : R → Entity → Option Entity) : C → Entity → Bool :=
  fun c s =>
    if c = idComp then decide (s ∈ live) else
    if isForwardComp alias_of c then relPresent alias_of rel c s else
    if s ∈ live then comp c s else false

/-- Surviving subjects take their chosen components; nonlive subjects have
none (C-D2.9). -/
theorem compC_apply (idComp : C) (alias_of : R → Option C)
    (comp : C → Entity → Bool) (live : Finset Entity)
    (rel : R → Entity → Option Entity) (c : C) (s : Entity) :
    compC idComp alias_of comp live rel c s =
      if c = idComp then decide (s ∈ live) else
      if isForwardComp alias_of c then relPresent alias_of rel c s else
      if s ∈ live then comp c s else false := rfl

/-- `Id` presence follows final liveness (C-D1.3: `C_Id(i)` equals membership
in `L`; C-D2.9: derive Id presence from `L'`). -/
theorem compC_idComp (idComp : C) (alias_of : R → Option C)
    (comp : C → Entity → Bool) (live : Finset Entity)
    (rel : R → Entity → Option Entity) (s : Entity) :
    compC idComp alias_of comp live rel idComp s = true ↔ s ∈ live := by
  classical
  rw [compC_apply, if_pos rfl, decide_eq_true_iff]

theorem compC_idComp_false (idComp : C) (alias_of : R → Option C)
    (comp : C → Entity → Bool) (live : Finset Entity)
    (rel : R → Entity → Option Entity) {s : Entity} (hs : s ∉ live) :
    compC idComp alias_of comp live rel idComp s = false := by
  classical
  rw [compC_apply, if_pos rfl, decide_eq_false_iff_not.mpr hs]

/-- A relation forward-component is present when its relation's final target is
set (C-D1.3; C-D2.9: derive relation-component presence from repaired targets). -/
theorem compC_forward_true (idComp : C) {alias_of : R → Option C}
    {comp : C → Entity → Bool} {live : Finset Entity}
    {rel : R → Entity → Option Entity} {r : R} {c : C} {s : Entity}
    (hc : c ≠ idComp) (hr : alias_of r = some c) (ht : ∃ t, rel r s = some t) :
    compC idComp alias_of comp live rel c s = true := by
  classical
  rw [compC_apply, if_neg hc, if_pos (isForwardComp_eq_true.mpr ⟨r, hr⟩),
    relPresent_true_of_target hr ht]

/-- Relation-component coherence under unique aliasing: the forward-component
read equals whether its corresponding final relation slot is set (C-D1.3). -/
theorem compC_forward_iff (idComp : C) {alias_of : R → Option C}
    {comp : C → Entity → Bool} {live : Finset Entity}
    {rel : R → Entity → Option Entity} {r : R} {c : C} {s : Entity}
    (hc : c ≠ idComp) (hr : alias_of r = some c)
    (hun : ∀ r', alias_of r' = some c → r' = r) :
    compC idComp alias_of comp live rel c s = true ↔ ∃ t, rel r s = some t := by
  classical
  constructor
  · intro h
    rw [compC_apply, if_neg hc, if_pos (isForwardComp_eq_true.mpr ⟨r, hr⟩)] at h
    obtain ⟨r', halias, ht⟩ := relPresent_true_imp h
    rw [hun r' halias] at ht
    exact ht
  · intro h
    exact compC_forward_true idComp hc hr h

/-- An ordinary component reads its chosen value on a survivor and `false` off
it (unchanged from the candidate slot). -/
theorem compC_ordinary {alias_of : R → Option C}
    {comp : C → Entity → Bool} {live : Finset Entity}
    {rel : R → Entity → Option Entity} {c : C} {s : Entity}
    (idComp : C) (ho : ordinaryComp idComp alias_of c) :
    compC idComp alias_of comp live rel c s =
      if s ∈ live then comp c s else false := by
  classical
  rw [compC_apply, if_neg ho.1]
  by_cases hf : isForwardComp alias_of c
  · exfalso
    obtain ⟨r, hr⟩ := isForwardComp_eq_true.mp hf
    exact ho.2 r hr
  · rw [if_neg hf]

/-- A nonlive subject has no component of any kind (C-D2.9). -/
theorem compC_dead (idComp : C) {alias_of : R → Option C}
    (comp : C → Entity → Bool) {live : Finset Entity}
    {rel : R → Entity → Option Entity} {s : Entity} (hs : s ∉ live)
    (hdead : ∀ r, rel r s = none) (c : C) :
    compC idComp alias_of comp live rel c s = false := by
  classical
  rw [compC_apply]
  by_cases hc : c = idComp
  · rw [if_pos hc, decide_eq_false_iff_not.mpr hs]
  · rw [if_neg hc]
    by_cases hf : isForwardComp alias_of c
    · rw [if_pos hf, relPresent_false_of_dead hdead]
    · rw [if_neg hf, if_neg hs]

/-- The structural projection of a candidate: the observation whose relation
reads are the repaired relations, whose component reads are the chosen ones
over the survivor set, and whose vocabulary is unchanged. Locus is derived by
C-D1.3; `Id` and relation-component presence stay derived by their
consumers (C-D2.9). -/
noncomputable def projC (idComp : C) (alias_of : R → Option C) (controls focus : R)
    (es : List (ResolvedEffect R C Prm)) (mt : R → RelMeta)
    (O : Observation R C) (B : Finset Entity) (cand : Candidate R C) :
    Observation R C where
  live := liveC mt idComp es O B cand
  relTarget := finalRel idComp alias_of controls focus es mt O B cand
  componentRead := compC idComp alias_of cand.compStar
    (liveC mt idComp es O B cand) (finalRel idComp alias_of controls focus es mt O B cand)
  containment := O.containment
  marker := O.marker

/--
The C-D2.3 final clause of one resolved effect against the final observation.
`Id` presence is liveness; a forward-component clause is a relation
constraint; ordinary components read the component slot. Locus clauses range
over the boundary-aware area.
-/
def clause (idComp : C) (alias_of : R → Option C) (O' : Observation R C)
    (β : Prm → Entity) (ef : ResolvedEffect R C Prm) : Prop :=
  match ef with
  | .setRelation e r t => O'.relTarget r e = some t
  | .clearRelation e r => O'.relTarget r e = none
  | .setComponent e c =>
      (c = idComp → e ∈ O'.live) ∧
      (∀ r, alias_of r = some c → ∃ t, O'.relTarget r e = some t) ∧
      (ordinaryComp idComp alias_of c → O'.componentRead c e)
  | .removeComponent e c =>
      (c = idComp → e ∉ O'.live) ∧
      (∀ r, alias_of r = some c → O'.relTarget r e = none) ∧
      (ordinaryComp idComp alias_of c → ¬ O'.componentRead c e)
  | .setLocus e t => ∀ x, InArea O' e x → O'.locus x = some t
  | .clearLocus e => ∀ x, InArea O' e x → O'.locus x = none
  | .create p => β p ∈ O'.live
  | .destroy e => e ∉ O'.live

/-- Every final effect clause in C-D2.3. -/
def finalClausesC (idComp : C) (alias_of : R → Option C)
    (es : List (ResolvedEffect R C Prm)) (O' : Observation R C)
    (β : Prm → Entity) : Prop :=
  ∀ ef ∈ es, clause idComp alias_of O' β ef

/-- Final validation: candidate well-formedness, registered acyclicity on the
final graphs (C-D2.8, C-D2.9), the live-endpoint native invariant on the final
relation reads (C-D2.9 "validate all remaining native invariants, including ...
live endpoints"; C-D1.3 types a relation read as `I -> Option L`), and every
final clause rechecked after all repairs (C-D2.9: a repair cannot silently
weaken an advertised effect). -/
def validC (idComp : C) (alias_of : R → Option C) (controls focus : R)
    (es : List (ResolvedEffect R C Prm)) (mt : R → RelMeta)
    (O : Observation R C) (B : Finset Entity) (β : Prm → Entity)
    (cand : Candidate R C) : Prop :=
  cand.WF idComp alias_of es O (Uset O B) ∧
    (∀ r, (mt r).acyclic = true →
      GraphAcyclic (finalRel idComp alias_of controls focus es mt O B cand r)) ∧
    (∀ r s t, finalRel idComp alias_of controls focus es mt O B cand r s = some t →
      t ∈ liveC mt idComp es O B cand) ∧
    finalClausesC idComp alias_of es
      (projC idComp alias_of controls focus es mt O B cand) β

/--
The native construction with validation (C-D2.4 to C-D2.9): the candidate's
structural projection when validation accepts, `none` when it rejects. A
rejected candidate yields no successor rather than an incoherent one
(C-D2.5).
-/
noncomputable def ofCandidate (idComp : C) (alias_of : R → Option C) (controls focus : R)
    (es : List (ResolvedEffect R C Prm)) (mt : R → RelMeta)
    (O : Observation R C) (B : Finset Entity) (β : Prm → Entity)
    (cand : Candidate R C) : Option (Observation R C) := by
  classical
  exact if h : validC idComp alias_of controls focus es mt O B β cand then
    some (projC idComp alias_of controls focus es mt O B cand)
  else none

theorem ofCandidate_eq_some (idComp : C) (alias_of : R → Option C)
    (controls focus : R) (es : List (ResolvedEffect R C Prm))
    (mt : R → RelMeta) (O : Observation R C) (B : Finset Entity)
    (β : Prm → Entity) (cand : Candidate R C) (O' : Observation R C) :
    ofCandidate idComp alias_of controls focus es mt O B β cand = some O' ↔
      validC idComp alias_of controls focus es mt O B β cand ∧
        O' = projC idComp alias_of controls focus es mt O B cand := by
  classical
  constructor
  · intro h
    by_cases hv : validC idComp alias_of controls focus es mt O B β cand
    · unfold ofCandidate at h
      rw [dif_pos hv] at h
      exact ⟨hv, (Option.some.inj h).symm⟩
    · unfold ofCandidate at h
      rw [dif_neg hv] at h
      exact absurd h (by simp)
  · rintro ⟨hv, rfl⟩
    exact dif_pos hv

/-- Reachability steps preserve a live-closed predicate. -/
theorem GraphReach.live_closed {g : Entity → Option Entity} {S : Entity → Prop}
    (hedge : ∀ {a b}, g a = some b → S a → S b) :
    ∀ {a b}, GraphReach g a b → S a → S b := by
  intro a b hr ha
  induction hr with
  | edge hab => exact hedge hab ha
  | trans hab hbc ih1 ih2 => exact ih2 (ih1 ha)

/-- Repaired targets of survivors are live (C-D2.8 via C-T2.2). -/
theorem repaired_some_live {idComp : C} {alias_of : R → Option C}
    {es : List (ResolvedEffect R C Prm)} {O : Observation R C} {B : Finset Entity}
    (cand : Candidate R C) (mt : R → RelMeta)
    (hw : cand.WF idComp alias_of es O (Uset O B)) {r s v}
    (h : repairedC mt idComp es O B cand r s = some v) :
    v ∈ liveC mt idComp es O B cand := by
  have hP : ∀ x y, cand.relStar r x = some y → y ∈ Uset O B :=
    fun x y => wf_hP cand hw
  exact cT2_2_endpoint mt r cand.relStar (Uset O B) (closureC mt idComp es O B cand)
    hP s v h

/-- Every final target is live (C-T2.3's endpoint safety). -/
theorem finalRel_some {idComp : C} {alias_of : R → Option C} {controls focus : R}
    {es : List (ResolvedEffect R C Prm)} {O : Observation R C} {B : Finset Entity}
    (cand : Candidate R C) (mt : R → RelMeta)
    (hw : cand.WF idComp alias_of es O (Uset O B)) {r s v}
    (h : finalRel idComp alias_of controls focus es mt O B cand r s = some v) :
    v ∈ liveC mt idComp es O B cand := by
  classical
  by_cases hs : s ∈ liveC mt idComp es O B cand
  · rcases eq_or_ne r focus with hcf | hcf
    · rw [finalRel_focus_live idComp alias_of controls focus es mt O B cand hcf hs] at h
      obtain ⟨_, _, hgr⟩ := (focusSlot_eq_some_iff idComp alias_of controls focus es mt O B cand s v).mp h
      exact gCtrlC_reach_srcLive mt idComp es controls O B cand hgr
    · rw [finalRel_other idComp alias_of controls focus es mt O B cand hcf hs] at h
      exact repaired_some_live cand mt hw h
  · rw [finalRel_dead idComp alias_of controls focus es mt O B cand hs] at h
    exact absurd h (by simp)

/-- A final Focus edge is exactly a kept, proper Controls-descendant edge of
the repaired Controls graph, with both endpoints live (C-D2.9). -/
theorem focusEdge {idComp : C} {alias_of : R → Option C} {controls focus : R}
    {es : List (ResolvedEffect R C Prm)} {mt : R → RelMeta}
    {O : Observation R C} {B : Finset Entity} (cand : Candidate R C) {s t}
    (h : finalRel idComp alias_of controls focus es mt O B cand focus s = some t) :
    s ∈ liveC mt idComp es O B cand ∧ t ∈ liveC mt idComp es O B cand ∧ t ≠ s ∧
      GraphReach (gCtrlC mt idComp es controls O B cand) t s := by
  classical
  by_cases hs : s ∈ liveC mt idComp es O B cand
  · obtain ⟨_, hne, hgr⟩ :=
      (focusSlot_eq_some_iff idComp alias_of controls focus es mt O B cand s t).mp
        (finalRel_focus_live idComp alias_of controls focus es mt O B cand
          (r := focus) rfl hs ▸ h)
    exact ⟨hs, gCtrlC_reach_srcLive mt idComp es controls O B cand hgr, hne, hgr⟩
  · rw [finalRel_dead idComp alias_of controls focus es mt O B cand hs] at h
    exact absurd h (by simp)

/-- A Focus edge's target is live (the C-D2.9 live-endpoint invariant for Focus,
restored by the dead-source edge removal in `gCtrlC`). -/
theorem focusEdge_targetLive {idComp : C} {alias_of : R → Option C}
    {controls focus : R} {es : List (ResolvedEffect R C Prm)} {mt : R → RelMeta}
    {O : Observation R C} {B : Finset Entity} (cand : Candidate R C) {s t}
    (h : finalRel idComp alias_of controls focus es mt O B cand focus s = some t) :
    t ∈ liveC mt idComp es O B cand := (focusEdge cand h).2.1

/-- Retention of valid Focus edges (C-D2.9: "Retain each valid Focus edge"). -/
theorem focusRetain {idComp : C} {alias_of : R → Option C} {controls focus : R}
    {es : List (ResolvedEffect R C Prm)} {mt : R → RelMeta}
    {O : Observation R C} {B : Finset Entity} (cand : Candidate R C) {s t}
    (hf : cand.relStar focus s = some t) (hs : s ∈ liveC mt idComp es O B cand)
    (hne : t ≠ s) (hgr : GraphReach (gCtrlC mt idComp es controls O B cand) t s) :
    finalRel idComp alias_of controls focus es mt O B cand focus s = some t := by
  classical
  rw [finalRel_focus_live idComp alias_of controls focus es mt O B cand (r := focus) rfl hs]
  exact (focusSlot_eq_some_iff idComp alias_of controls focus es mt O B cand s t).mpr
    ⟨hf, hne, hgr⟩

/-- Pointwise agreement of two graphs on a live-closed set transports
reachability inside that set. -/
theorem GraphReach.congr_closed {f g : Entity → Option Entity} {S : Entity → Prop}
    (hag : ∀ {a b}, S a → f a = some b → g a = some b)
    (hf : ∀ {a b}, f a = some b → S a → S b) :
    ∀ {a b}, GraphReach f a b → S a → GraphReach g a b ∧ S b := by
  intro a b hr
  induction hr with
  | edge hab =>
      exact fun ha => ⟨GraphReach.edge (hag ha hab), hf hab ha⟩
  | trans hab hbc ih1 ih2 =>
      exact fun ha =>
        have h1 := ih1 ha
        have h2 := ih2 h1.2
        ⟨GraphReach.trans h1.1 h2.1, h2.2⟩

/-- The source of any Focus walk is live. -/
theorem focusReach_srcLive {idComp : C} {alias_of : R → Option C} {controls focus : R}
    {es : List (ResolvedEffect R C Prm)} {mt : R → RelMeta}
    {O : Observation R C} {B : Finset Entity} (cand : Candidate R C) :
    ∀ {a b},
      GraphReach (finalRel idComp alias_of controls focus es mt O B cand focus) a b →
        a ∈ liveC mt idComp es O B cand := by
  intro a b hr
  induction hr with
  | edge hab => exact (focusEdge cand hab).1
  | trans hab _ ih1 _ => exact ih1

/-- Reversing a Focus walk: each retained Focus edge `s -> t` witnesses a
Controls walk `t -> s`, so a Focus walk from `a` to `b` reverses to a Controls
walk from `b` to `a`. -/
theorem focusReach_flip {idComp : C} {alias_of : R → Option C} {controls focus : R}
    {es : List (ResolvedEffect R C Prm)} {mt : R → RelMeta}
    {O : Observation R C} {B : Finset Entity} (cand : Candidate R C) :
    ∀ {a b},
      GraphReach (finalRel idComp alias_of controls focus es mt O B cand focus) a b →
        GraphReach (gCtrlC mt idComp es controls O B cand) b a := by
  intro a b hr
  induction hr with
  | edge hab => exact (focusEdge cand hab).2.2.2
  | trans hab _ ih1 ih2 => exact GraphReach.trans ih2 ih1

/-- The repaired Controls graph is the final Controls slot when Controls is not
Focus: both keep the repaired target of a live source and clear a dead one. -/
theorem gCtrlC_eq_finalRel_controls (idComp : C) (alias_of : R → Option C)
    (controls focus : R) (es : List (ResolvedEffect R C Prm)) (mt : R → RelMeta)
    (O : Observation R C) (B : Finset Entity) (cand : Candidate R C)
    (hCF : controls ≠ focus) :
    gCtrlC mt idComp es controls O B cand =
      finalRel idComp alias_of controls focus es mt O B cand controls := by
  funext s
  classical
  by_cases hs : s ∈ liveC mt idComp es O B cand
  · rw [gCtrlC_live mt idComp es controls O B cand hs,
        finalRel_other idComp alias_of controls focus es mt O B cand hCF hs]
  · rw [gCtrlC_dead mt idComp es controls O B cand hs,
        finalRel_dead idComp alias_of controls focus es mt O B cand hs]

/--
C-D2.9 (Focus cleanup cannot create a Focus cycle): each retained Focus edge
`a -> b` reverses to a Controls walk `b -> a`, so a Focus self-reach reverses to
a Controls self-reach, and Controls is registered acyclic.
-/
theorem cT2_3_focusAcyclic {idComp : C} {alias_of : R → Option C} {controls focus : R}
    {es : List (ResolvedEffect R C Prm)} {mt : R → RelMeta}
    {O : Observation R C} {B : Finset Entity} {β : Prm → Entity}
    (cand : Candidate R C)
    (hv : validC idComp alias_of controls focus es mt O B β cand)
    (hCtl : (mt controls).acyclic = true) (hCF : controls ≠ focus) :
    GraphAcyclic (finalRel idComp alias_of controls focus es mt O B cand focus) := by
  obtain ⟨_, hacy, _, _⟩ := hv
  intro e hr
  have hgc : GraphAcyclic (finalRel idComp alias_of controls focus es mt O B cand controls) :=
    hacy controls hCtl
  have hflip : GraphReach (gCtrlC mt idComp es controls O B cand) e e :=
    focusReach_flip cand hr
  have hfinal :
      GraphReach (finalRel idComp alias_of controls focus es mt O B cand controls) e e := by
    rw [← gCtrlC_eq_finalRel_controls idComp alias_of controls focus es mt O B cand hCF]
    exact hflip
  exact hgc e hfinal

/-- `ContReach` and functional reachability along the containment slot
coincide. -/
theorem contReach_iff {O : Observation R C} {a b} :
    ContReach O a b ↔ GraphReach O.containerOf a b := by
  constructor
  · intro h
    induction h with
    | edge hab => exact GraphReach.edge hab
    | trans _ _ ih1 ih2 => exact GraphReach.trans ih1 ih2
  · intro h
    induction h with
    | edge hab => exact ContReach.edge hab
    | trans _ _ ih1 ih2 => exact ContReach.trans ih1 ih2

/-- C-T2.3 (coherence): every accepted candidate has a coherent observation
satisfying C-D1.3's read assumptions. The construction validates the native
invariants and computes every derived read from validated primitives, which
discharges the account C-D1.3 owes (C-D2.5). -/
theorem cT2_3_valid {idComp : C} {alias_of : R → Option C} {controls focus : R}
    {es : List (ResolvedEffect R C Prm)} {mt : R → RelMeta}
    {O : Observation R C} {B : Finset Entity} {β : Prm → Entity}
    (cand : Candidate R C) (hReg : (mt O.containment).acyclic = true)
    {O' : Observation R C}
    (h : ofCandidate idComp alias_of controls focus es mt O B β cand = some O') :
    O'.Valid := by
  obtain ⟨hv, rfl⟩ :=
    (ofCandidate_eq_some idComp alias_of controls focus es mt O B β cand O').mp h
  obtain ⟨hwf, hacy, _, _⟩ := hv
  classical
  refine ⟨?_, ?_, ?_, ?_⟩
  · intro r e t ht
    exact finalRel_some cand mt hwf ht
  · intro r e he
    exact if_neg he
  · intro c e he
    have key : (projC idComp alias_of controls focus es mt O B cand).componentRead
        c e = false := by
      show compC idComp alias_of cand.compStar (liveC mt idComp es O B cand)
          (finalRel idComp alias_of controls focus es mt O B cand) c e = false
      exact compC_dead idComp cand.compStar he
        (fun r => finalRel_dead idComp alias_of controls focus es mt O B cand he) c
    rw [key]
    simp
  · intro e h
    exact hacy O.containment hReg e (contReach_iff.mp h)

/-- C-T2.1's role in the frame: an old identity's liveness changes exactly
through the death closure. -/
theorem cT2_3_frame_live (mt : R → RelMeta) {idComp : C}
    {es : List (ResolvedEffect R C Prm)}
    {O : Observation R C} {B : Finset Entity} (cand : Candidate R C) {s}
    (hs : s ∈ O.live) :
    s ∈ liveC mt idComp es O B cand ↔ s ∉ closureC mt idComp es O B cand := by
  have hU : s ∈ Uset O B := Finset.mem_union_left B hs
  refine ⟨fun h => (Finset.mem_sdiff.mp h).2, fun hd => Finset.mem_sdiff.mpr ⟨hU, hd⟩⟩

/-- C-D2.10 (relation frame): an unmentioned old relation slot of a survivor
whose target also survives keeps its original value; the remaining causes of
change (pin, death, target cascade, Focus cleanup) are the table's exceptions. -/
theorem cT2_3_frame_rel {idComp : C} {alias_of : R → Option C} {controls focus : R}
    {es : List (ResolvedEffect R C Prm)} {mt : R → RelMeta}
    {O : Observation R C} {B : Finset Entity} {β : Prm → Entity}
    (cand : Candidate R C)
    (hv : validC idComp alias_of controls focus es mt O B β cand)
    {r s} (hcf : r ≠ focus) (hs : s ∈ O.live)
    (hd : s ∉ closureC mt idComp es O B cand)
    (hp : (¬ ∃ t, pinsRelSet es r s t) ∧ ¬ pinsRelClear es r s ∧
      ¬ relByCompSet alias_of es r s ∧ ¬ relByCompClear alias_of es r s)
    (hlive : ∀ t, O.relTarget r s = some t → t ∈ liveC mt idComp es O B cand) :
    (projC idComp alias_of controls focus es mt O B cand).relTarget r s =
      O.relTarget r s := by
  obtain ⟨hwf, _, _, _⟩ := hv
  classical
  have hl : s ∈ liveC mt idComp es O B cand :=
    (cT2_3_frame_live mt cand hs).mpr hd
  have hframe : cand.relStar r s = O.relTarget r s := hwf.frameRel s hs r hp
  show finalRel idComp alias_of controls focus es mt O B cand r s = O.relTarget r s
  rw [finalRel_other idComp alias_of controls focus es mt O B cand hcf hl]
  show repairedC mt idComp es O B cand r s = O.relTarget r s
  unfold repairedC repairTarget
  rw [hframe]
  rcases ht : O.relTarget r s with _|t
  · rfl
  · exact ite_pos' (hlive t ht)

/-- C-D2.10 (component frame): an unmentioned old ordinary component of a
survivor keeps its value. -/
theorem cT2_3_frame_comp {idComp : C} {alias_of : R → Option C} {controls focus : R}
    {es : List (ResolvedEffect R C Prm)} {mt : R → RelMeta}
    {O : Observation R C} {B : Finset Entity} {β : Prm → Entity}
    (cand : Candidate R C)
    (hv : validC idComp alias_of controls focus es mt O B β cand)
    {c s} (ho : ordinaryComp idComp alias_of c) (hs : s ∈ O.live)
    (hd : s ∉ closureC mt idComp es O B cand)
    (hn : ¬ pinsCompTrue es c s) (hn2 : ¬ pinsCompFalse es c s) :
    (projC idComp alias_of controls focus es mt O B cand).componentRead c s =
      O.componentRead c s := by
  obtain ⟨hwf, _, _, _⟩ := hv
  classical
  show compC idComp alias_of cand.compStar (liveC mt idComp es O B cand)
      (finalRel idComp alias_of controls focus es mt O B cand) c s = O.componentRead c s
  rw [compC_ordinary idComp ho]
  rw [if_pos ((cT2_3_frame_live mt cand hs).mpr hd)]
  exact hwf.frameComp s hs c ho ⟨hn, hn2⟩

/-- Ancestor chains agree when containment targets agree. -/
theorem ancestor_congr {O₁ O₂ : Observation R C}
    (hc : ∀ e, O₁.containerOf e = O₂.containerOf e) :
    ∀ n e, O₁.ancestor n e = O₂.ancestor n e := by
  intro n
  induction n with
  | zero => intro e; rfl
  | succ n ih =>
      intro e
      rw [Observation.ancestor_succ_eq, Observation.ancestor_succ_eq, ih]
      exact congrArg (Option.bind (O₂.ancestor n e)) (funext hc)

/-- The first marked ancestor transfers between observations that agree on
the reads the lookup uses (C-D2.10: "Preserving those reads preserves
locus"). -/
theorem IFMA_congr {O₁ O₂ : Observation R C}
    (hc : ∀ e, O₁.containerOf e = O₂.containerOf e)
    (hm : ∀ e, O₁.componentRead O₁.marker e = O₂.componentRead O₂.marker e) :
    ∀ {e t}, IsFirstMarkedAncestor O₁ e t → IsFirstMarkedAncestor O₂ e t := by
  intro e t h
  obtain ⟨han, hmt, hb⟩ := h
  exact ⟨ancestor_congr hc _ _ ▸ han, hm t ▸ hmt,
    fun u m hm1 hu h2 => hb u m hm1 ((ancestor_congr hc _ _).symm ▸ hu)
      ((hm u).symm ▸ h2)⟩

/--
C-D2.10 (locus frame): if the final observation agrees with the predecessor
on the primitive reads the locus lookup uses, the derived locus is unchanged;
a locus change therefore requires one of those reads to change.
-/
theorem cT2_3_frame_locus {idComp : C} {alias_of : R → Option C} {controls focus : R}
    {es : List (ResolvedEffect R C Prm)} {mt : R → RelMeta}
    {O : Observation R C} (hO : O.Valid) {B : Finset Entity} {β : Prm → Entity}
    (cand : Candidate R C) (hReg : (mt O.containment).acyclic = true)
    (h : ofCandidate idComp alias_of controls focus es mt O B β cand =
      some (projC idComp alias_of controls focus es mt O B cand))
    (hc : ∀ e, (projC idComp alias_of controls focus es mt O B cand).containerOf e =
      O.containerOf e)
    (hm : ∀ e, (projC idComp alias_of controls focus es mt O B cand).componentRead
      O.marker e = O.componentRead O.marker e) :
    ∀ e, (projC idComp alias_of controls focus es mt O B cand).locus e = O.locus e := by
  have v2 : (projC idComp alias_of controls focus es mt O B cand).Valid :=
    cT2_3_valid cand hReg h
  intro e
  rcases hl : O.locus e with _|t
  · rcases hp : (projC idComp alias_of controls focus es mt O B cand).locus e with _|t'
    · rfl
    · exfalso
      have h2 : O.locus e = some t' :=
        (locus_correct O hO e t').mpr
          (IFMA_congr hc hm ((locus_correct _ v2 e t').mp hp))
      exact absurd h2 (by rw [hl]; simp)
  · apply (locus_correct _ v2 e t).mpr
    exact IFMA_congr (fun e => (hc e).symm) (fun e => (hm e).symm)
      ((locus_correct O hO e t).mp hl)

/-- The identities `beta` binds to the `Create` results of `es`, in
declaration order. -/
def createVals (es : List (ResolvedEffect R C Prm)) (β : Prm → Entity) :
    List Entity :=
  es.filterMap fun ef => match ef with | .create p => some (β p) | _ => none

/-- C-D2.1 and C-D2.2: the bindings, the certified fresh results, and the
live-set condition. `B` is the image of the `Create` results under `beta`,
pairwise distinct, each eligible (`FreshAt`) at a frontier of `O`
(`FrontierAt`), and live in the successor; new live identities lie in `B`. -/
def NominalBindings (es : List (ResolvedEffect R C Prm))
    (O : Observation R C) (B : Finset Entity) (β : Prm → Entity)
    (O' : Observation R C) (F : Entity) : Prop :=
  FrontierAt F O ∧ FreshAt F B ∧ B = (createVals es β).toFinset ∧
    (createVals es β).Nodup ∧
    (∀ b ∈ B, b ∈ O'.live) ∧ O'.live ⊆ Uset O B

/-- C-D2.5(2): some structural candidate produces `O'` by the native
construction. -/
def NominalProjection (idComp : C) (alias_of : R → Option C) (controls focus : R)
    (es : List (ResolvedEffect R C Prm)) (mt : R → RelMeta)
    (O : Observation R C) (B : Finset Entity) (β : Prm → Entity)
    (O' : Observation R C) : Prop :=
  ∃ cand, ofCandidate idComp alias_of controls focus es mt O B β cand = some O'

/-- C-D2.5(3): every final effect clause in C-D2.3. -/
def NominalClauses (idComp : C) (alias_of : R → Option C)
    (es : List (ResolvedEffect R C Prm)) (O' : Observation R C)
    (β : Prm → Entity) : Prop :=
  finalClausesC idComp alias_of es O' β

/--
The combined relation `Nominal(O, beta, O')` of C-D2.5. Applicability is an
additional precondition owned by the planning and execution sections
(C-D2.1). Exhaustive successor enumeration is C-T3.5.
-/
def Nominal (idComp : C) (alias_of : R → Option C) (controls focus : R)
    (es : List (ResolvedEffect R C Prm)) (mt : R → RelMeta)
    (O : Observation R C) (B : Finset Entity) (β : Prm → Entity)
    (O' : Observation R C) (F : Entity) : Prop :=
  NominalBindings es O B β O' F ∧ NominalProjection idComp alias_of controls focus es mt O B β O' ∧
    NominalClauses idComp alias_of es O' β

/-- C-T2.4 (acceptance equivalence, per 02-transition-proof.md): for the
construction-based definition of C-D2.5, construction followed by final
validation accepts exactly the nominal successors; final validation adds no
restriction beyond its listed clauses. Completeness of the choice
enumeration is C-T3.5, not this theorem. -/
theorem cT2_4_acceptIff {idComp : C} {alias_of : R → Option C} {controls focus : R}
    {es : List (ResolvedEffect R C Prm)} {mt : R → RelMeta}
    {O : Observation R C} {B : Finset Entity} {β : Prm → Entity}
    (O' : Observation R C) (F : Entity) :
    Nominal idComp alias_of controls focus es mt O B β O' F ↔
      NominalBindings es O B β O' F ∧
        NominalProjection idComp alias_of controls focus es mt O B β O' ∧
        NominalClauses idComp alias_of es O' β :=
  Iff.rfl

/-- C-D2.5: every `O'` related by Nominal satisfies C-D1.3's read
assumptions; a rejected candidate yields no successor rather than an
incoherent one. -/
theorem nominal_successor_valid {idComp : C} {alias_of : R → Option C} {controls focus : R}
    {es : List (ResolvedEffect R C Prm)} {mt : R → RelMeta}
    {O : Observation R C} {B : Finset Entity} {β : Prm → Entity} {O' : Observation R C}
    {F : Entity} (hN : Nominal idComp alias_of controls focus es mt O B β O' F)
    (hReg : (mt O.containment).acyclic = true) : O'.Valid := by
  obtain ⟨_, hproj, _⟩ := hN
  obtain ⟨cand, hc⟩ := hproj
  exact cT2_3_valid cand hReg hc

end Construction

end L0

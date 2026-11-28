/-
  Layer 0 C-D3.9 enumeration procedure: the successor enumeration of
  `docs/proofs/affordance-planning/03-finite-representation.md` as a total
  function written against the D4.5 operations of `L0/Search.lean`, its exact
  correspondence with `succSetL` (C-T3.5 termination), and its meter.

  A disagreement between these definitions and the specification is a bug in
  this file; the specification is ground truth.

  - decidable tests: `NominalInputs.decidable`, `validTab` (`validTab_iff`)
  - the procedure: `enumLabel`, `enumSucc`, run by `runOps` to `labelOut`,
    `succOut` (`enumLabel_out`, `enumSucc_out`), generating result bindings
    and tables one charged slot choice at a time (`Ops.funsM`, `Ops.betaM`,
    `Ops.slotsM`, `Ops.tabsM`; `betaM_out`, `tabsM_out`); input labels generated one
    charged input choice at a time (`Ops.tuplesM`, `Ops.labelsM`;
    `tuplesM_out`, `labelsM_out`)
  - correspondence: `mem_labelOut`, `mem_succOut`, given that the scope's
    schemas cover its labels (`Scope.SchemasCover`)
  - the open slots of a table: each slot's values once its pins and frame
    are applied (`relVals`, `compVals`, counted as `relValsC`, `compValsC`),
    the tables over them (`openTabs`), and their agreement with the
    structural choices passing `wfB` and `validTab` (`mem_openTabs_valid`)
  - C-D2.5 at supplied bindings: `nominalStep` (`nominalStep_error`,
    `nominalStep_ok`, `nominalStep_nil`), reached only at certified bindings
    (`betaOut_nominalStep`)
  - the meter: `meterOf_enumLabel`, `enumLabel_atomic`; walks and scans
    charged per visited identity and inspected effect, the death closure as
    C-D2.7's worklist (`closureWork`, `closureWL_snd`, `repairWork`,
    `validTabChecks`, `certChecks`), each bounded walk test charged every
    read of every prefix walk it makes (`nthReads`, `cycleChecks`, `cycleReads`,
    `reachReads`, `areaReads`), and step by step (`allC_atomic`,
    `anyC_atomic`, `repairTarget_atomic`, `closureWL_atomic`)
-/
import L0.Traces
import L0.Search

namespace L0

/-! ## Decidable tests

Every test of `emits` and `validC` has a decision without `Classical`: a
`Decidable` instance, or a Boolean form with an iff lemma where the
proposition quantifies over all identities. -/

section Tests

variable {R C Prm A : Type} [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq C]
  [DecidableEq Prm] {cont : R} {mark : C}

instance applicable.decidable (reg : Registry R C Prm A) (O : Observation R C)
    (actor : Entity) (act : PlannedAction A Prm) (vs : List Entity) :
    Decidable (applicable reg O actor act vs) :=
  inferInstanceAs (Decidable (actor ∈ O.live ∧ (∀ v ∈ vs, v ∈ O.live) ∧
    reg.authority act.affordance vs = true ∧ reg.guards act.affordance O vs = true))

instance Excluded.decidable [DecidableEq A] (X : Finset (A × Entity × List Entity))
    (t : A × Entity × List Entity) : Decidable (Excluded X t) :=
  inferInstanceAs (Decidable (t ∈ X))

instance FrontierAt.decidable (F : Entity) (O : Observation R C) :
    Decidable (FrontierAt F O) :=
  inferInstanceAs (Decidable (1 ≤ F ∧ F ≤ maxIdentity ∧ ∀ e ∈ O.live, e < F))

instance FreshAt.decidable (F : Entity) (B : Finset Entity) : Decidable (FreshAt F B) :=
  inferInstanceAs (Decidable (∀ b ∈ B, F ≤ b ∧ b ≤ maxIdentity))

instance ordinaryComp.decidable (idComp : C) (alias_of : R → Option C) (c : C) :
    Decidable (ordinaryComp idComp alias_of c) :=
  inferInstanceAs (Decidable (c ≠ idComp ∧ ∀ r, alias_of r ≠ some c))

/-- C-D2.2's injectivity on one pair of effects: two `Create` parameters
bound to one identity are one parameter. -/
def createPair (β : Prm → Entity) :
    ResolvedEffect R C Prm → ResolvedEffect R C Prm → Bool
  | .create p, .create q => !decide (β p = β q) || decide (p = q)
  | _, _ => true

omit [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq C] in
theorem injOn_iff_createPair (es : List (ResolvedEffect R C Prm)) (β : Prm → Entity) :
    Set.InjOn β (createParams es) ↔
      ∀ ef ∈ es, ∀ ef' ∈ es, createPair β ef ef' = true := by
  constructor
  · intro h ef hef ef' hef'
    cases ef <;> cases ef' <;> try rfl
    rename_i p q
    by_cases hpq : β p = β q
    · simp [createPair, h hef hef' hpq]
    · simp [createPair, hpq]
  · intro h p hp q hq hpq
    have := h _ hp _ hq
    simpa [createPair, hpq] using this

instance NominalInputs.decidable (es : List (ResolvedEffect R C Prm))
    (O : Observation R C) (B : Finset Entity) (β : Prm → Entity) (F : Entity) :
    Decidable (NominalInputs es O B β F) :=
  decidable_of_iff (FrontierAt F O ∧ FreshAt F B ∧ B = (createVals es β).toFinset ∧
      ∀ ef ∈ es, ∀ ef' ∈ es, createPair β ef ef' = true)
    (by unfold NominalInputs; rw [injOn_iff_createPair])

variable (idComp : C) (alias_of : R → Option C)

/-- The pins one effect places on a candidate (C-D2.4, C-D2.6). -/
def pinOkB (U : Finset Entity) (cand : Candidate R C) :
    ResolvedEffect R C Prm → Bool
  | .setRelation s r t => decide (cand.relStar r s = some t)
  | .clearRelation s r => decide (cand.relStar r s = none)
  | .setComponent s c => decide
      ((∀ r, alias_of r = some c → ∃ t ∈ U, cand.relStar r s = some t) ∧
        (ordinaryComp idComp alias_of c → cand.compStar c s = true))
  | .removeComponent s c => decide
      ((∀ r, alias_of r = some c → cand.relStar r s = none) ∧
        (ordinaryComp idComp alias_of c → cand.compStar c s = false))
  | _ => true

/-- The effect names relation slot `(r, s)`, directly or through a
forward-component alias (C-D2.4). -/
def mentionsRel (r : R) (s : Entity) : ResolvedEffect R C Prm → Bool
  | .setRelation s' r' _ => decide (s' = s ∧ r' = r)
  | .clearRelation s' r' => decide (s' = s ∧ r' = r)
  | .setComponent s' c => decide (s' = s ∧ alias_of r = some c)
  | .removeComponent s' c => decide (s' = s ∧ alias_of r = some c)
  | _ => false

/-- The effect names component slot `(c, s)`. -/
def mentionsComp (c : C) (s : Entity) : ResolvedEffect R C Prm → Bool
  | .setComponent s' c' => decide (s' = s ∧ c' = c)
  | .removeComponent s' c' => decide (s' = s ∧ c' = c)
  | _ => false

omit [Fintype R] [Fintype C] [DecidableEq Prm] in
theorem any_mentionsRel_false (es : List (ResolvedEffect R C Prm)) (r : R)
    (s : Entity) :
    es.any (mentionsRel alias_of r s) = false ↔
      (¬∃ t, pinsRelSet es r s t) ∧ ¬pinsRelClear es r s ∧
        ¬relByCompSet alias_of es r s ∧ ¬relByCompClear alias_of es r s := by
  rw [List.any_eq_false]
  constructor
  · intro h
    refine ⟨?_, ?_, ?_, ?_⟩
    · rintro ⟨t, ef, hef, rfl⟩
      exact h _ hef (by simp [mentionsRel])
    · rintro ⟨ef, hef, rfl⟩
      exact h _ hef (by simp [mentionsRel])
    · rintro ⟨ef, hef, c, rfl, hc⟩
      exact h _ hef (by simp [mentionsRel, hc])
    · rintro ⟨ef, hef, c, rfl, hc⟩
      exact h _ hef (by simp [mentionsRel, hc])
  · rintro ⟨h1, h2, h3, h4⟩ ef hef hm
    cases ef with
    | setRelation s' r' t =>
        obtain ⟨rfl, rfl⟩ := of_decide_eq_true hm
        exact h1 ⟨t, _, hef, rfl⟩
    | clearRelation s' r' =>
        obtain ⟨rfl, rfl⟩ := of_decide_eq_true hm
        exact h2 ⟨_, hef, rfl⟩
    | setComponent s' c =>
        obtain ⟨rfl, hc⟩ := of_decide_eq_true hm
        exact h3 ⟨_, hef, c, rfl, hc⟩
    | removeComponent s' c =>
        obtain ⟨rfl, hc⟩ := of_decide_eq_true hm
        exact h4 ⟨_, hef, c, rfl, hc⟩
    | setLocus _ _ => exact absurd hm (by simp [mentionsRel])
    | clearLocus _ => exact absurd hm (by simp [mentionsRel])
    | create _ => exact absurd hm (by simp [mentionsRel])
    | destroy _ => exact absurd hm (by simp [mentionsRel])

omit [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq Prm] in
theorem any_mentionsComp_false (es : List (ResolvedEffect R C Prm)) (c : C)
    (s : Entity) :
    es.any (mentionsComp c s) = false ↔
      ¬pinsCompTrue es c s ∧ ¬pinsCompFalse es c s := by
  rw [List.any_eq_false]
  constructor
  · intro h
    refine ⟨?_, ?_⟩
    · rintro ⟨ef, hef, rfl⟩
      exact h _ hef (by simp [mentionsComp])
    · rintro ⟨ef, hef, rfl⟩
      exact h _ hef (by simp [mentionsComp])
  · rintro ⟨h1, h2⟩ ef hef hm
    cases ef with
    | setComponent s' c' =>
        obtain ⟨rfl, rfl⟩ := of_decide_eq_true hm
        exact h1 ⟨_, hef, rfl⟩
    | removeComponent s' c' =>
        obtain ⟨rfl, rfl⟩ := of_decide_eq_true hm
        exact h2 ⟨_, hef, rfl⟩
    | setRelation _ _ _ => exact absurd hm (by simp [mentionsComp])
    | clearRelation _ _ => exact absurd hm (by simp [mentionsComp])
    | setLocus _ _ => exact absurd hm (by simp [mentionsComp])
    | clearLocus _ => exact absurd hm (by simp [mentionsComp])
    | create _ => exact absurd hm (by simp [mentionsComp])
    | destroy _ => exact absurd hm (by simp [mentionsComp])

/-- A frame check's mention test of relation slot `(r, s)` with its D4.5
work: one unit per effect inspected, stopping at the first that names the
slot. -/
def mentionsRelC (es : List (ResolvedEffect R C Prm)) (r : R) (s : Entity) : Nat × Bool :=
  ((anyC (es.map fun ef => (1, mentionsRel alias_of r s ef))).1,
    es.any (mentionsRel alias_of r s))

/-- A frame check's mention test of component slot `(c, s)` with its D4.5
work: one unit per effect inspected, stopping at the first that names the
slot. -/
def mentionsCompC (es : List (ResolvedEffect R C Prm)) (c : C) (s : Entity) : Nat × Bool :=
  ((anyC (es.map fun ef => (1, mentionsComp c s ef))).1, es.any (mentionsComp c s))

/-- The ordinary-component test of `c` with its D4.5 work: one unit for the
`Id` comparison, then one per relation of `rels` inspected for an alias of
`c`, stopping at the first failure. -/
def ordinaryCompC (rels : List R) (c : C) : Nat × Bool :=
  ((allC ((1, decide (c ≠ idComp)) :: rels.map fun r => (1, decide (alias_of r ≠ some c)))).1,
    decide (ordinaryComp idComp alias_of c))

/-- A pin check with its D4.5 work: one read of the candidate for a relation
or other effect; for a component effect, one unit per relation of `rels`
inspected for an alias of `c` with its pin, stopping at the first failure,
then the ordinary-component test (`ordinaryCompC`) and, for an ordinary
component, one read. Its outcome is `pinOkB`'s. -/
def pinC (rels : List R) (U : Finset Entity) (cand : Candidate R C) :
    ResolvedEffect R C Prm → Nat × Bool
  | ef@(.setComponent s c) => ((allC (rels.map (fun r =>
        (1, decide (alias_of r = some c → ∃ t ∈ U, cand.relStar r s = some t))) ++
      [((ordinaryCompC idComp alias_of rels c).1 +
          (if (ordinaryCompC idComp alias_of rels c).2 then 1 else 0),
        decide (ordinaryComp idComp alias_of c → cand.compStar c s = true))])).1,
      pinOkB idComp alias_of U cand ef)
  | ef@(.removeComponent s c) => ((allC (rels.map (fun r =>
        (1, decide (alias_of r = some c → cand.relStar r s = none))) ++
      [((ordinaryCompC idComp alias_of rels c).1 +
          (if (ordinaryCompC idComp alias_of rels c).2 then 1 else 0),
        decide (ordinaryComp idComp alias_of c → cand.compStar c s = false))])).1,
      pinOkB idComp alias_of U cand ef)
  | ef => (1, pinOkB idComp alias_of U cand ef)

/-- `Candidate.WF` of a tabulated candidate read off the effect list and the
finite sets `O.live` and `U`: every effect's pins, the frame of every
unmentioned live slot, and the empty value of every unmentioned slot of a new
subject. The range conditions hold of every table (`wfB_iff`). -/
abbrev wfB (es : List (ResolvedEffect R C Prm)) (O : Observation R C)
    (U : Finset Entity) (cand : Candidate R C) : Prop :=
  (∀ ef ∈ es, pinOkB idComp alias_of U cand ef = true) ∧
    (∀ s ∈ O.live, ∀ r, es.any (mentionsRel alias_of r s) = false →
      cand.relStar r s = O.relTarget r s) ∧
    (∀ s ∈ O.live, ∀ c, ordinaryComp idComp alias_of c →
      es.any (mentionsComp c s) = false → cand.compStar c s = O.componentRead c s) ∧
    (∀ s ∈ U \ O.live, ∀ r, es.any (mentionsRel alias_of r s) = false →
      cand.relStar r s = none) ∧
    (∀ s ∈ U \ O.live, ∀ c, ordinaryComp idComp alias_of c →
      es.any (mentionsComp c s) = false → cand.compStar c s = false)

omit [Fintype C] [DecidableEq Prm] in
theorem wfB_iff (es : List (ResolvedEffect R C Prm)) (O : Observation R C)
    (U V : Finset Entity) (t : Tabulated R C U V) :
    wfB idComp alias_of es O U (Tabulated.ofTab U V t) ↔
      (Tabulated.ofTab U V t).WF idComp alias_of es O U := by
  constructor
  · rintro ⟨hpin, hfr, hfc, hnr, hnc⟩
    refine ⟨fun r s hs => ?_, fun r s hs => ofTab_relStar_notin U V t r s hs,
      ?_, ?_, ?_, ?_, ?_, ?_,
      fun s hs r hn => hfr s hs r ((any_mentionsRel_false alias_of es r s).mpr hn),
      fun s hs c ho hn => hfc s hs c ho ((any_mentionsComp_false es c s).mpr hn),
      fun s hs hl r hn => hnr s (Finset.mem_sdiff.mpr ⟨hs, hl⟩) r
        ((any_mentionsRel_false alias_of es r s).mpr hn),
      fun s hs hl c ho hn => hnc s (Finset.mem_sdiff.mpr ⟨hs, hl⟩) c ho
        ((any_mentionsComp_false es c s).mpr hn)⟩
    · rw [ofTab_relStar_apply U V t r s hs]
      cases t.relTab r ⟨s, hs⟩ with
      | none => exact Or.inl rfl
      | some u => exact Or.inr ⟨u.1, u.2, rfl⟩
    · rintro r s t' ⟨ef, hef, rfl⟩
      exact of_decide_eq_true (hpin _ hef)
    · rintro r s ⟨ef, hef, rfl⟩
      exact of_decide_eq_true (hpin _ hef)
    · rintro r s ⟨ef, hef, c, rfl, hc⟩
      exact (of_decide_eq_true (hpin _ hef)).1 r hc
    · rintro r s ⟨ef, hef, c, rfl, hc⟩
      exact (of_decide_eq_true (hpin _ hef)).1 r hc
    · rintro c s ho ⟨ef, hef, rfl⟩
      exact (of_decide_eq_true (hpin _ hef)).2 ho
    · rintro c s ho ⟨ef, hef, rfl⟩
      exact (of_decide_eq_true (hpin _ hef)).2 ho
  · intro hw
    refine ⟨fun ef hef => ?_,
      fun s hs r h => hw.frameRel s hs r ((any_mentionsRel_false alias_of es r s).mp h),
      fun s hs c ho h => hw.frameComp s hs c ho ((any_mentionsComp_false es c s).mp h),
      fun s hs r h => hw.newRel s (Finset.mem_sdiff.mp hs).1 (Finset.mem_sdiff.mp hs).2 r
        ((any_mentionsRel_false alias_of es r s).mp h),
      fun s hs c ho h => hw.newComp s (Finset.mem_sdiff.mp hs).1 (Finset.mem_sdiff.mp hs).2 c ho
        ((any_mentionsComp_false es c s).mp h)⟩
    cases ef with
    | setRelation s r t' => exact decide_eq_true (hw.setPins r s t' ⟨_, hef, rfl⟩)
    | clearRelation s r => exact decide_eq_true (hw.clearPins r s ⟨_, hef, rfl⟩)
    | setComponent s c =>
        exact decide_eq_true ⟨fun r hc => hw.compSetPins r s ⟨_, hef, c, rfl, hc⟩,
          fun ho => hw.compTrue c s ho ⟨_, hef, rfl⟩⟩
    | removeComponent s c =>
        exact decide_eq_true ⟨fun r hc => hw.compClearPins r s ⟨_, hef, c, rfl, hc⟩,
          fun ho => hw.compFalse c s ho ⟨_, hef, rfl⟩⟩
    | setLocus _ _ => rfl
    | clearLocus _ => rfl
    | create _ => rfl
    | destroy _ => rfl

omit [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq C] in
/-- The ancestor read is the walk of the container read. -/
theorem ancestor_eq_nth (O : Observation R C) :
    ∀ n e, O.ancestor cont n e = nth (O.containerOf cont) n e
  | 0, _ => rfl
  | n + 1, e => by
      rw [Observation.ancestor_succ_eq, nth_succ, ancestor_eq_nth O n e]

omit [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq C] in
/-- C-D2.3's `Area` as an ancestor chain: `x` is in `Area(O, e)` exactly when
`e` is an ancestor of `x` and every ancestor of `x` up to `e`, `e` included
when it is a strict ancestor, is unmarked. -/
theorem inArea_iff_chain (O : Observation R C) (e x : Entity) :
    InArea cont mark O e x ↔ ∃ n, O.ancestor cont n x = some e ∧
      ∀ k u, 0 < k → k ≤ n → O.ancestor cont k x = some u →
        O.componentRead mark u = false := by
  constructor
  · intro h
    induction h with
    | root => exact ⟨0, rfl, fun k _ hk hkn _ => absurd hk (by omega)⟩
    | @descend c t _ hct hmark ih =>
        obtain ⟨n, hn, hk⟩ := ih
        refine ⟨n + 1, ?_, fun k u hk0 hkn hu => ?_⟩
        · rw [ancestor_eq_nth] at hn ⊢
          rw [nth_step hct]
          exact hn
        · rcases Nat.lt_or_ge 1 k with h1 | h1
          · have hu' : O.ancestor cont (k - 1) c = some u := by
              rw [ancestor_eq_nth] at hu ⊢
              rw [← nth_step hct, Nat.sub_add_cancel (by omega)]
              exact hu
            exact hk (k - 1) u (by omega) (by omega) hu'
          · have hk1 : k = 1 := by omega
            subst hk1
            rw [ancestor_eq_nth] at hu
            have huc : u = c := Option.some_inj.mp (hu.symm.trans hct)
            subst huc
            simpa using hmark
  · rintro ⟨n, hn, hk⟩
    induction n generalizing x with
    | zero =>
        have hx : x = e := Option.some_inj.mp hn
        subst hx
        exact InArea.root O x
    | succ m ih =>
        rw [ancestor_eq_nth] at hn
        obtain ⟨c, hc⟩ := nth_some_of_le hn 1 (by omega)
        have hct : O.containerOf cont x = some c := hc
        have hm : O.ancestor cont m c = some e := by
          rw [ancestor_eq_nth, ← nth_step hct]
          exact hn
        refine InArea.descend (ih c hm fun k u hk0 hkn hu => ?_) hct ?_
        · refine hk (k + 1) u (by omega) (by omega) ?_
          rw [ancestor_eq_nth] at hu ⊢
          rw [nth_step hct]
          exact hu
        · have := hk 1 c (by omega) (by omega) (by rw [ancestor_eq_nth]; exact hc)
          simp [this]

/-- `InArea` on a finite domain: an ancestor chain of at most `S.card` steps
from `x` to `e` through unmarked stops (`inAreaB_iff`). -/
def inAreaB (cont : R) (mark : C) (O : Observation R C) (S : Finset Entity) (e x : Entity) : Bool :=
  (List.range (S.card + 1)).any fun n => decide (O.ancestor cont n x = some e) &&
    (List.range' 1 n).all fun k =>
      (O.ancestor cont k x).all fun u => !O.componentRead mark u

omit [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq C] in
theorem inAreaB_iff {O : Observation R C} {S : Finset Entity}
    (hS : ∀ s, s ∉ S → O.containerOf cont s = none) (e x : Entity) :
    inAreaB cont mark O S e x = true ↔ InArea cont mark O e x := by
  rw [inArea_iff_chain]
  simp only [inAreaB, List.any_eq_true, List.mem_range, Bool.and_eq_true,
    decide_eq_true_eq, List.all_eq_true, List.mem_range'_1]
  constructor
  · rintro ⟨n, _, hn, hk⟩
    refine ⟨n, hn, fun k u hk0 hkn hu => ?_⟩
    have := hk k ⟨hk0, by omega⟩
    rw [hu] at this
    simpa using this
  · rintro ⟨n, hn, hk⟩
    rw [ancestor_eq_nth] at hn
    obtain ⟨n', h1, -, h3, h4⟩ := nth_shortcut hS
      (fun u => O.componentRead mark u = false) n x e hn
      (fun k u hk0 hkn hu => hk k u hk0 hkn (by rw [ancestor_eq_nth]; exact hu))
    refine ⟨n', by omega, by rw [ancestor_eq_nth]; exact h3, fun k hk => ?_⟩
    rcases hu : O.ancestor cont k x with _ | u
    · rfl
    · rw [ancestor_eq_nth] at hu
      simp [h4 k u (by omega) (by omega) hu]

omit [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq C] in
/-- A statement about every member of `Area(O, e)` needs checking only on
`e` and the finite domain `S` that the container read leaves. -/
theorem area_forall_iff {O : Observation R C} {S : Finset Entity}
    (hS : ∀ s, s ∉ S → O.containerOf cont s = none) (e : Entity) (P : Entity → Prop) :
    (∀ x, InArea cont mark O e x → P x) ↔
      ∀ x ∈ insert e S, inAreaB cont mark O S e x = true → P x := by
  constructor
  · intro h x _ hb
    exact h x ((inAreaB_iff hS e x).mp hb)
  · intro h x hx
    refine h x ?_ ((inAreaB_iff hS e x).mpr hx)
    cases hx with
    | root => exact Finset.mem_insert_self _ _
    | descend _ hct _ =>
        refine Finset.mem_insert_of_mem ?_
        by_contra hxS
        rw [hS _ hxS] at hct
        exact absurd hct (by simp)

/-- The C-D2.3 final clause of one effect, decided on a finite domain `S`
that the container read of `O'` leaves (`clauseB_iff`). -/
def clauseB (cont : R) (mark : C) (O' : Observation R C) (S : Finset Entity) (β : Prm → Entity) :
    ResolvedEffect R C Prm → Bool
  | .setRelation e r t => decide (O'.relTarget r e = some t)
  | .clearRelation e r => decide (O'.relTarget r e = none)
  | .setComponent e c => decide ((c = idComp → e ∈ O'.live) ∧
      (∀ r, alias_of r = some c → (O'.relTarget r e).isSome = true) ∧
      (ordinaryComp idComp alias_of c → O'.componentRead c e = true))
  | .removeComponent e c => decide ((c = idComp → e ∉ O'.live) ∧
      (∀ r, alias_of r = some c → O'.relTarget r e = none) ∧
      (ordinaryComp idComp alias_of c → O'.componentRead c e = false))
  | .setLocus e t => decide (∀ x ∈ insert e S, inAreaB cont mark O' S e x = true →
      O'.locus cont mark x = some t)
  | .clearLocus e => decide (∀ x ∈ insert e S, inAreaB cont mark O' S e x = true →
      O'.locus cont mark x = none)
  | .create p => decide (β p ∈ O'.live)
  | .destroy e => decide (e ∉ O'.live)

omit [DecidableEq Prm] [Fintype C] [DecidableEq R] in
theorem clauseB_iff {O' : Observation R C} {S : Finset Entity} (β : Prm → Entity)
    (hS : ∀ s, s ∉ S → O'.containerOf cont s = none) (ef : ResolvedEffect R C Prm) :
    clauseB idComp alias_of cont mark O' S β ef = true ↔
      clause idComp alias_of cont mark O' β ef := by
  cases ef with
  | setRelation e r t => simp [clauseB, clause]
  | clearRelation e r => simp [clauseB, clause]
  | setComponent e c =>
      simp only [clauseB, clause, decide_eq_true_eq, Option.isSome_iff_exists]
  | removeComponent e c =>
      simp only [clauseB, clause, decide_eq_true_eq, Bool.not_eq_true]
  | setLocus e t =>
      simp only [clauseB, clause, decide_eq_true_eq]
      exact (area_forall_iff hS e _).symm
  | clearLocus e =>
      simp only [clauseB, clause, decide_eq_true_eq]
      exact (area_forall_iff hS e _).symm
  | create p => simp [clauseB, clause]
  | destroy e => simp [clauseB, clause]

/-- C-D2.6 through C-D2.10 validation of a candidate, with every quantifier
bounded by the effect list, the vocabularies, or the finite survivor set
(`validTab_iff`). -/
abbrev validTab (controls focus cont : R) (mark : C) (es : List (ResolvedEffect R C Prm))
    (mt : R → RelMeta) (O : Observation R C) (B : Finset Entity) (β : Prm → Entity)
    (cand : Candidate R C) : Prop :=
  wfB idComp alias_of es O (Uset O B) cand ∧
    (∀ r, (mt r).acyclic = true → ∀ e ∈ liveC mt idComp es O B cand,
      ∀ n ∈ Finset.Icc 1 (liveC mt idComp es O B cand).card,
        nth (finalRel idComp alias_of controls focus es mt O B cand r) n e ≠ some e) ∧
    (∀ r, ∀ s ∈ liveC mt idComp es O B cand,
      (finalRel idComp alias_of controls focus es mt O B cand r s).all
        (fun t => decide (t ∈ liveC mt idComp es O B cand)) = true) ∧
    ∀ ef ∈ es, clauseB idComp alias_of cont mark
      (projC idComp alias_of controls focus es mt O B cand)
      (liveC mt idComp es O B cand) β ef = true

omit [DecidableEq Prm] [Fintype C] in
theorem validTab_iff (controls focus cont : R) (mark : C) (es : List (ResolvedEffect R C Prm))
    (mt : R → RelMeta) (O : Observation R C) (B : Finset Entity) (β : Prm → Entity)
    (t : Tabulated R C (Uset O B) (Vset O B es)) :
    validTab idComp alias_of controls focus cont mark es mt O B β
        (Tabulated.ofTab (Uset O B) (Vset O B es) t) ↔
      validC idComp alias_of controls focus cont mark es mt O B β
        (Tabulated.ofTab (Uset O B) (Vset O B es) t) := by
  set cand := Tabulated.ofTab (Uset O B) (Vset O B es) t
  have hdead : ∀ r s, s ∉ liveC mt idComp es O B cand →
      finalRel idComp alias_of controls focus es mt O B cand r s = none :=
    fun r s hs => finalRel_dead idComp alias_of controls focus es mt O B cand hs
  refine and_congr (wfB_iff idComp alias_of es O _ _ t)
    (and_congr ?_ (and_congr ?_ ?_))
  · refine forall_congr' fun r => imp_congr_right fun _ => ?_
    exact (graphAcyclic_iff_bounded fun s hs => hdead r s hs).symm
  · constructor
    · intro h r s t' hst
      by_cases hs : s ∈ liveC mt idComp es O B cand
      · have := h r s hs
        rw [hst] at this
        simpa using this
      · rw [hdead r s hs] at hst
        exact absurd hst (by simp)
    · intro h r s _
      rcases hst : finalRel idComp alias_of controls focus es mt O B cand r s with _ | t'
      · rfl
      · simp [h r s t' hst]
  · refine forall₂_congr fun ef _ => clauseB_iff idComp alias_of β ?_ ef
    intro s hs
    exact hdead _ s hs

/-! ### The charged work of the tests (D4.5)

Each counted test is the uncounted test paired with its work, so its outcome
is the uncounted test by definition. The work of a test that stops at its
first failure or success is `allC` or `anyC` over its steps, each step
decided by the piece of the uncounted test at that instance. -/

/-- Modeled applicability and exclusion with their D4.5 work, in test order up
to the first failure: one read per liveness test of the actor and of each
input, one unit for the gate, the registry's guard work, and one unit for the
exclusion comparison. -/
def appC {A : Type} [DecidableEq A] (reg : Registry R C Prm A) (O : Observation R C)
    (actor : Entity) (act : PlannedAction A Prm) (vs : List Entity)
    (X : Finset (A × Entity × List Entity)) : Nat × Bool :=
  ((allC ((1, decide (actor ∈ O.live)) :: vs.map (fun v => (1, decide (v ∈ O.live))) ++
    [(1, reg.authority act.affordance vs),
      (reg.guardWork act.affordance O vs, reg.guards act.affordance O vs),
      (1, decide (¬Excluded X (act.affordance, actor, vs)))])).1,
    decide (applicable reg O actor act vs ∧ ¬Excluded X (act.affordance, actor, vs)))

/-- The C-D2.7 root test of `s` with its D4.5 work: one unit per effect
inspected, stopping at the first that names `s` as a root (`namesRoot`). -/
def rootC (es : List (ResolvedEffect R C Prm)) (s : Entity) : Nat × Bool :=
  ((anyC (es.map fun ef => (1, namesRoot idComp s ef))).1, es.any (namesRoot idComp s))

/-- C-D2.7's predecessor candidates of `t`: for each DespawnSources relation
of `rels`, the identities of `us` whose `P*` target is `t`. -/
def predCands (rels : List R) (mt : R → RelMeta) (P : R → Entity → Option Entity)
    (us : List Entity) (t : Entity) : List Entity :=
  rels.flatMap fun r =>
    if (mt r).cascade = Cascade.despawnSources then us.filter fun s => P r s = some t else []

/-- The roots of C-D2.7 over the identities `us` as the worklist's initial
state: the identities named as roots (`namesRoot`), each pushed once in
order. -/
def rootsOf (es : List (ResolvedEffect R C Prm)) (us : List Entity) :
    Finset Entity × List Entity :=
  ((us.filter fun s => es.any (namesRoot idComp s)).toFinset,
    (us.filter fun s => es.any (namesRoot idComp s)).reverse)

/-- The D4.5 work of C-D2.7's predecessor scan for target `t` along one
relation from state `st`: one read of `P s` per identity of `us`, and for each
predecessor one membership test in `D` and, when it is new, one push
(`pushNew`). -/
def predScanWork (P : Entity → Option Entity) (t : Entity) :
    List Entity → Finset Entity × List Entity → Nat
  | [], _ => 0
  | s :: ss, st =>
      if P s = some t then
        if s ∈ st.1 then 2 + predScanWork P t ss st
        else 3 + predScanWork P t ss (pushNew st s)
      else 1 + predScanWork P t ss st

/-- The D4.5 work of the scan of one popped target `t`: one unit per relation
of `rels` tested for DespawnSources, and the predecessor scan of each
DespawnSources relation (`predScanWork`), each from the state the earlier
scans pushed to. -/
def relScanWork (mt : R → RelMeta) (P : R → Entity → Option Entity) (us : List Entity)
    (t : Entity) : List R → Finset Entity × List Entity → Nat
  | [], _ => 0
  | r :: rs, st =>
      if (mt r).cascade = Cascade.despawnSources then
        1 + predScanWork (P r) t us st +
          relScanWork mt P us t rs ((us.filter fun s => P r s = some t).foldl pushNew st)
      else 1 + relScanWork mt P us t rs st

/-- The D4.5 work of C-D2.7's worklist loop (`worklist`): one unit per pop and
the scan of the popped target (`relScanWork`), until the pending list is
empty or the fuel runs out. -/
def closeLoopWork (rels : List R) (mt : R → RelMeta) (P : R → Entity → Option Entity)
    (us : List Entity) : Nat → Finset Entity × List Entity → Nat
  | 0, _ => 0
  | _ + 1, (_, []) => 0
  | n + 1, (D, t :: pend) =>
      1 + relScanWork mt P us t rels (D, pend) +
        closeLoopWork rels mt P us n ((predCands rels mt P us t).foldl pushNew (D, pend))

/-- The D4.5 work of the roots of C-D2.7: for each identity of `us`, one unit
and its root scan of the effect list (`rootC`), and one push for a root. -/
def rootsWork (es : List (ResolvedEffect R C Prm)) : List Entity → Nat
  | [] => 0
  | s :: ss =>
      (if (rootC idComp es s).2 then 2 else 1) + (rootC idComp es s).1 + rootsWork es ss

/-- C-D2.7's worklist over the identities `us` with its D4.5 work: the roots
(`rootsOf`, `rootsWork`), then the loop (`worklist`, `closeLoopWork`) with
one pop per identity of `us` as fuel. Over `U` in increasing order its result
is the closure (`closureWL_snd`). -/
def closureWL (rels : List R) (mt : R → RelMeta) (es : List (ResolvedEffect R C Prm))
    (us : List Entity) (P : R → Entity → Option Entity) : Nat × Finset Entity :=
  (rootsWork idComp es us + closeLoopWork rels mt P us us.length (rootsOf idComp es us),
    worklist (predCands rels mt P us) us.length (rootsOf idComp es us))

omit [Fintype C] [DecidableEq R] [DecidableEq Prm] in
/-- C-T2.1: the worklist over `U` in increasing order returns exactly the
death closure. -/
theorem closureWL_snd {rels : List R} (hr : ∀ r, r ∈ rels) (mt : R → RelMeta)
    (es : List (ResolvedEffect R C Prm)) (O : Observation R C) (B : Finset Entity)
    (cand : Candidate R C) :
    (closureWL idComp rels mt es ((Uset O B).sort (· ≤ ·)) cand.relStar).2 =
      closureC mt idComp es O B cand := by
  set us := (Uset O B).sort (· ≤ ·) with hus
  have hmem : ∀ x, x ∈ us ↔ x ∈ Uset O B := fun x => Finset.mem_sort _
  have hroot : ∀ x, x ∈ us.filter (fun s => es.any (namesRoot idComp s)) ↔
      x ∈ D0Of idComp es (Uset O B) := by
    intro x
    rw [List.mem_filter, hmem, D0Of, Finset.mem_filter]
  have hD0 : (us.filter fun s => es.any (namesRoot idComp s)).toFinset =
      D0Of idComp es (Uset O B) := by
    ext x; rw [List.mem_toFinset]; exact hroot x
  have hst : rootsOf idComp es us = (D0Of idComp es (Uset O B),
      (us.filter fun s => es.any (namesRoot idComp s)).reverse) := by
    rw [rootsOf, hD0]
  rw [closureWL, hst]
  refine cT2_1_worklist (rsOf mt) cand.relStar (predsOf cand.relStar (Uset O B)) (Uset O B)
    (fun _ _ _ => mem_predsOf) _ (Finset.filter_subset _ _) _ ?_ _
    (List.nodup_reverse.mpr (List.Nodup.filter _ (Finset.sort_nodup _ _)))
    (fun x => by rw [List.mem_reverse]; exact hroot x) (n := us.length)
    (by rw [hus, Finset.length_sort])
  intro t s
  simp only [predCands, List.mem_flatMap, mem_rsOf, mem_predsOf, despawnRel]
  constructor
  · rintro ⟨r, _, hs⟩
    by_cases hd : (mt r).cascade = Cascade.despawnSources
    · rw [ite_eq_left hd, List.mem_filter, hmem, decide_eq_true_iff] at hs
      exact ⟨r, hd, hs⟩
    · rw [ite_eq_right hd] at hs
      exact absurd hs List.not_mem_nil
  · rintro ⟨r, hd, hs⟩
    refine ⟨r, hr r, ?_⟩
    rw [ite_eq_left hd, List.mem_filter, hmem, decide_eq_true_iff]
    exact hs

/-- C-D2.7's death closure with its D4.5 work: the worklist over `U` in
increasing order (`closureWL`), whose result is the closure
(`closureWL_snd`). -/
def closureWork (rels : List R) (mt : R → RelMeta) (es : List (ResolvedEffect R C Prm))
    (O : Observation R C) (B : Finset Entity) (cand : Candidate R C) : Nat :=
  (closureWL idComp rels mt es ((Uset O B).sort (· ≤ ·)) cand.relStar).1

/-- The reads `nth f n e` makes: one read of `f` per step taken from an
identity, and none once the walk has ended (`nth_succ`). -/
def nthReads (f : Entity → Option Entity) : Nat → Entity → Nat
  | 0, _ => 0
  | n + 1, e => nthReads f n e + if (nth f n e).isSome then 1 else 0

/-- The reads of the bounded acyclicity test of `e` as it is stated,
`nth f n e ≠ some e` for each `1 ≤ n ≤ k`: every prefix walk read anew
(`nthReads`). -/
def cycleReads (f : Entity → Option Entity) (k : Nat) (e : Entity) : Nat :=
  ((List.range' 1 k).map fun n => nthReads f n e).sum

/-- The bounded acyclicity test of `e` as charged checks: for each
`1 ≤ n ≤ k`, one unit and the reads of the prefix walk (`nthReads`), decided
by `nth f n e ≠ some e`. -/
def cycleChecks (f : Entity → Option Entity) (k : Nat) (e : Entity) : List (Nat × Bool) :=
  (List.range' 1 k).map fun n => (1 + nthReads f n e, decide (nth f n e ≠ some e))

/-- The reads of the bounded reachability test as it is stated,
`∃ n ∈ Icc 1 k, nth f n a = some b`: every prefix walk read anew
(`nthReads`), in increasing `n` up to the first that reaches `b`. -/
def reachReads (f : Entity → Option Entity) (k : Nat) (a b : Entity) : Nat :=
  (anyC ((List.range' 1 k).map fun n => (nthReads f n a, decide (nth f n a = some b)))).1

/-- The D4.5 reads of the Focus slot of C-D2.9 (`focusSlot`): a repaired
Focus edge `s -> t` with `t ≠ s` is kept by the reachability test from `t` to
`s` in the repaired Controls graph, decided on walks of at most `|L'|` steps
(`gCtrlC_reach_decidable`), with the reads of each walk (`reachReads`). -/
def focusSlotWork (controls focus : R) (es : List (ResolvedEffect R C Prm))
    (mt : R → RelMeta) (O : Observation R C) (B : Finset Entity) (cand : Candidate R C)
    (s : Entity) : Nat :=
  match repairedC mt idComp es O B cand focus s with
  | some t => if t = s then 0 else
      reachReads (gCtrlC mt idComp es controls O B cand) (liveC mt idComp es O B cand).card t s
  | none => 0

/-- The D4.5 work of the C-D2.8 Reparent walk (`reparentWalk`): one unit per
identity it visits, for its membership test in `D`, and one read of `f` at
each dead identity. A walk through `k` dead identities costs `2k + 1` when it
ends at a survivor and `2k` when a target is missing. -/
def reparentWork (f : Entity → Option Entity) (D : Finset Entity) : Nat → Entity → Nat
  | 0, _ => 0
  | n + 1, t =>
      if t ∈ D then
        match f t with
        | none => 2
        | some t' => 2 + reparentWork f D n t'
      else 1

/-- The C-D2.8 repair of slot `(r, s)` (`repairTarget`) with its D4.5 work:
one read of `P r s`, one survival test of a target, and the Reparent walk of a
dead target (`reparentWork`). -/
def repairTargetC (mt : R → RelMeta) (P : R → Entity → Option Entity)
    (D L' : Finset Entity) (r : R) (s : Entity) : Nat × Option Entity :=
  (match P r s with
    | none => 1
    | some t =>
        if t ∈ L' then 2
        else if reparentRel mt r then 2 + reparentWork (P r) D (D.card + 1) t
        else 2,
    repairTarget mt P D L' r s)

/-- C-D2.8's repair operations with their D4.5 work: for each survivor, one
unit per relation of `rels` it iterates and that slot's counted repair
(`repairTargetC`), whose Reparent walk charges each dead identity it visits;
and the reads of each survivor's Focus reachability test (`focusSlotWork`). -/
def repairWork (rels : List R) (controls focus : R) (es : List (ResolvedEffect R C Prm))
    (mt : R → RelMeta) (O : Observation R C) (B : Finset Entity) (cand : Candidate R C) :
    Nat :=
  ∑ s ∈ liveC mt idComp es O B cand,
    ((rels.map fun r => 1 + (repairTargetC mt cand.relStar (closureC mt idComp es O B cand)
        (liveC mt idComp es O B cand) r s).1).sum +
      focusSlotWork idComp controls focus es mt O B cand s)

/-- The D4.5 reads of the area test `inAreaB` as it is stated: for each chain
length `n` in increasing order up to the first that succeeds, the container
reads of the walk to the `n`-th ancestor of `x` (`nthReads`,
`ancestor_eq_nth`) and, when that ancestor is `e`, for each `1 ≤ k ≤ n` up to
the first marked stop, the container reads of the walk to the `k`-th ancestor
and its marker read. -/
def areaReads (cont : R) (mark : C) (O : Observation R C) (S : Finset Entity) (e x : Entity) :
    Nat :=
  (anyC ((List.range (S.card + 1)).map fun n =>
    (nthReads (O.containerOf cont) n x +
        if O.ancestor cont n x = some e then
          (allC ((List.range' 1 n).map fun k =>
            (nthReads (O.containerOf cont) k x + if (O.ancestor cont k x).isSome then 1 else 0,
              (O.ancestor cont k x).all fun u => !O.componentRead mark u))).1
        else 0,
      decide (O.ancestor cont n x = some e) && (List.range' 1 n).all fun k =>
        (O.ancestor cont k x).all fun u => !O.componentRead mark u))).1

/-- The D4.5 work of a locus clause's scan of `insert e S` in increasing
order, up to the first failure: one unit per member visited, its area test's
reads (`areaReads`), and, for a member in the area (`inAreaB`), the reads of
its locus lookup (`Observation.locusReads`), whose result `p` tests. -/
def locusScanWork (cont : R) (mark : C) (O' : Observation R C) (S : Finset Entity) (e : Entity)
    (p : Option Entity → Bool) : Nat :=
  (allC (((insert e S).sort (· ≤ ·)).map fun x =>
    if inAreaB cont mark O' S e x then
      (1 + areaReads cont mark O' S e x + O'.locusReads cont mark O'.live.card x,
        p (O'.locus cont mark x))
    else (1 + areaReads cont mark O' S e x, true))).1

/-- The C-D2.3 final clause of one effect (`clauseB`) with its D4.5 work: one
unit for the check and one per read of `O'` it makes. A relation, Create, or
Destroy clause reads one slot; a component clause runs its parts up to the
first failure: the liveness read for `Id`, one unit per relation of `rels`
inspected for an alias of `c` with one read of each alias's slot, and the
ordinary-component test (`ordinaryCompC`) with the component slot read of an
ordinary component; a locus clause charges its scan's work
(`locusScanWork`). -/
def clauseC (cont : R) (mark : C) (rels : List R) (O' : Observation R C) (S : Finset Entity)
    (β : Prm → Entity) :
    ResolvedEffect R C Prm → Nat × Bool
  | .setComponent e c =>
      (1 + (allC ((if c = idComp then 1 else 0, decide (c = idComp → e ∈ O'.live)) ::
          rels.map (fun r => (1 + (if alias_of r = some c then 1 else 0),
            decide (alias_of r = some c → (O'.relTarget r e).isSome = true))) ++
          [((ordinaryCompC idComp alias_of rels c).1 +
              (if (ordinaryCompC idComp alias_of rels c).2 then 1 else 0),
            decide (ordinaryComp idComp alias_of c → O'.componentRead c e = true))])).1,
        clauseB idComp alias_of cont mark O' S β (.setComponent e c))
  | .removeComponent e c =>
      (1 + (allC ((if c = idComp then 1 else 0, decide (c = idComp → e ∉ O'.live)) ::
          rels.map (fun r => (1 + (if alias_of r = some c then 1 else 0),
            decide (alias_of r = some c → O'.relTarget r e = none))) ++
          [((ordinaryCompC idComp alias_of rels c).1 +
              (if (ordinaryCompC idComp alias_of rels c).2 then 1 else 0),
            decide (ordinaryComp idComp alias_of c → O'.componentRead c e = false))])).1,
        clauseB idComp alias_of cont mark O' S β (.removeComponent e c))
  | .setLocus e t =>
      (1 + locusScanWork cont mark O' S e (fun l => decide (l = some t)),
        clauseB idComp alias_of cont mark O' S β (.setLocus e t))
  | .clearLocus e =>
      (1 + locusScanWork cont mark O' S e (fun l => decide (l = none)),
        clauseB idComp alias_of cont mark O' S β (.clearLocus e))
  | ef => (2, clauseB idComp alias_of cont mark O' S β ef)

/-- The checks of `validTab` with their D4.5 work, one per instance of its
bounded quantifiers over the listed vocabularies, each decided by the piece of
`validTab` at that instance: each effect's pins at their counted work
(`pinC`); each frame slot of a live subject, one unit for the slot and its
read of `O` plus its mention test, which charges each effect it inspects
(`mentionsRelC`, `mentionsCompC`), after the ordinary-component test of a
component slot (`ordinaryCompC`); each slot of a new subject the same way,
its one unit paying for the slot, which takes the empty value; one unit for
each prefix length of the acyclicity test from each survivor in each acyclic
relation, with each read of that prefix walk (`cycleChecks`); one unit for
each survivor's targets in each relation; and each effect's final clause at
its counted work (`clauseC`).
`tabStep` charges them up to the first failure. -/
def validTabChecks (rels : List R) (comps : List C) (controls focus cont : R) (mark : C)
    (es : List (ResolvedEffect R C Prm)) (mt : R → RelMeta) (O : Observation R C)
    (B : Finset Entity) (β : Prm → Entity) (cand : Candidate R C) : List (Nat × Bool) :=
  es.map (pinC idComp alias_of rels (Uset O B) cand) ++
    (O.live.sort (· ≤ ·)).flatMap (fun s =>
      rels.map (fun r => (1 + (mentionsRelC alias_of es r s).1,
        decide (es.any (mentionsRel alias_of r s) = false →
          cand.relStar r s = O.relTarget r s))) ++
      comps.map (fun c => (1 + (ordinaryCompC idComp alias_of rels c).1 +
          (if (ordinaryCompC idComp alias_of rels c).2 then (mentionsCompC es c s).1 else 0),
        decide (ordinaryComp idComp alias_of c →
          es.any (mentionsComp c s) = false → cand.compStar c s = O.componentRead c s)))) ++
    ((Uset O B \ O.live).sort (· ≤ ·)).flatMap (fun s =>
      rels.map (fun r => (1 + (mentionsRelC alias_of es r s).1,
        decide (es.any (mentionsRel alias_of r s) = false → cand.relStar r s = none))) ++
      comps.map (fun c => (1 + (ordinaryCompC idComp alias_of rels c).1 +
          (if (ordinaryCompC idComp alias_of rels c).2 then (mentionsCompC es c s).1 else 0),
        decide (ordinaryComp idComp alias_of c →
          es.any (mentionsComp c s) = false → cand.compStar c s = false)))) ++
    (rels.filter fun r => (mt r).acyclic).flatMap (fun r =>
      ((liveC mt idComp es O B cand).sort (· ≤ ·)).flatMap fun e =>
        cycleChecks (finalRel idComp alias_of controls focus es mt O B cand r)
          (liveC mt idComp es O B cand).card e) ++
    rels.flatMap (fun r => ((liveC mt idComp es O B cand).sort (· ≤ ·)).map fun s =>
      (1, (finalRel idComp alias_of controls focus es mt O B cand r s).all
        fun t => decide (t ∈ liveC mt idComp es O B cand))) ++
    es.map (clauseC idComp alias_of cont mark rels
      (projC idComp alias_of controls focus es mt O B cand) (liveC mt idComp es O B cand) β)

end Tests

/-! ## Finite lists for the enumeration's loops -/

section Lists

/-- Every function from the listed domain into the listed codomain, `d` off
the domain. -/
def funsOn {α β : Type} [DecidableEq α] (d : β) (cod : List β) :
    List α → List (α → β)
  | [] => [fun _ => d]
  | a :: as => cod.flatMap fun b =>
      (funsOn d cod as).map fun f x => if x = a then b else f x

theorem funsOn_mem_cod {α β : Type} [DecidableEq α] {d : β} {cod : List β} :
    ∀ {dom : List α} {f : α → β}, f ∈ funsOn d cod dom → ∀ x ∈ dom, f x ∈ cod
  | [], _, _, x, hx => absurd hx (by simp)
  | a :: as, f, hf, x, hx => by
      obtain ⟨b, hb, hf⟩ := List.mem_flatMap.mp hf
      obtain ⟨g, hg, rfl⟩ := List.mem_map.mp hf
      by_cases hxa : x = a
      · simp [hxa, hb]
      · simp only [hxa, ite_false]
        exact funsOn_mem_cod hg x ((List.mem_cons.mp hx).resolve_left hxa)

theorem funsOn_off {α β : Type} [DecidableEq α] {d : β} {cod : List β} :
    ∀ {dom : List α} {f : α → β}, f ∈ funsOn d cod dom → ∀ x, x ∉ dom → f x = d
  | [], _, hf, _, _ => by rw [List.mem_singleton.mp hf]
  | a :: as, f, hf, x, hx => by
      obtain ⟨b, -, hf⟩ := List.mem_flatMap.mp hf
      obtain ⟨g, hg, rfl⟩ := List.mem_map.mp hf
      have hxa : x ≠ a := fun h => hx (h ▸ List.mem_cons_self)
      simp only [hxa, ite_false]
      exact funsOn_off hg x fun h => hx (List.mem_cons_of_mem a h)

theorem funsOn_complete {α β : Type} [DecidableEq α] {d : β} {cod : List β} :
    ∀ (dom : List α) (g : α → β), (∀ x ∈ dom, g x ∈ cod) →
      ∃ f ∈ funsOn d cod dom, ∀ x ∈ dom, f x = g x
  | [], _, _ => ⟨fun _ => d, List.mem_singleton_self _,
      fun x hx => absurd hx (by simp)⟩
  | a :: as, g, hg => by
      obtain ⟨f, hf, hfg⟩ :=
        funsOn_complete as g (fun x hx => hg x (List.mem_cons_of_mem a hx))
      refine ⟨fun x => if x = a then g a else f x,
        List.mem_flatMap.mpr ⟨g a, hg a List.mem_cons_self,
          List.mem_map.mpr ⟨f, hf, rfl⟩⟩, fun x hx => ?_⟩
      by_cases hxa : x = a
      · subst hxa
        simp
      · simp only [hxa, ite_false]
        exact hfg x ((List.mem_cons.mp hx).resolve_left hxa)

/-- Over a domain list that holds every value, every function into the
codomain is listed. -/
theorem mem_funsOn {α β : Type} [DecidableEq α] {d : β} {cod : List β}
    {dom : List α} (hdom : ∀ x, x ∈ dom) {g : α → β} (hg : ∀ x, g x ∈ cod) :
    g ∈ funsOn d cod dom := by
  obtain ⟨f, hf, hfg⟩ := funsOn_complete (d := d) dom g (fun x _ => hg x)
  have hfg' : f = g := funext fun x => hfg x (hdom x)
  exact hfg' ▸ hf

/-- The members of a finite identity set, in increasing order. -/
def finList (U : Finset Entity) : List U :=
  (U.sort (· ≤ ·)).attach.map fun x => ⟨x.1, (Finset.mem_sort _).mp x.2⟩

theorem mem_finList (U : Finset Entity) (x : U) : x ∈ finList U :=
  List.mem_map.mpr ⟨⟨x.1, (Finset.mem_sort _).mpr x.2⟩, List.mem_attach _ _, rfl⟩

/-- The structural choices of C-D3.9 over `U` and `V`: every relation table
with results `None` or in `U`, with every Boolean component table. The
procedure enumerates only the open slots (`openTabs`, `mem_openTabs_valid`). -/
def tabsOn {R C : Type} [DecidableEq R] [DecidableEq C] (rels : List R)
    (comps : List C) (U V : Finset Entity) : List (Tabulated R C U V) :=
  (funsOn none (none :: (finList U).map some)
      (rels.flatMap fun r => (finList U).map fun s => (r, s))).flatMap fun g =>
    (funsOn false [false, true]
        (comps.flatMap fun c => (finList V).map fun s => (c, s))).map fun h =>
      ⟨fun r s => g (r, s), fun c s => h (c, s)⟩

theorem mem_tabsOn {R C : Type} [DecidableEq R] [DecidableEq C] {rels : List R}
    {comps : List C} (hr : ∀ r, r ∈ rels) (hc : ∀ c, c ∈ comps)
    {U V : Finset Entity} (t : Tabulated R C U V) : t ∈ tabsOn rels comps U V := by
  have hg : (fun p : R × U => t.relTab p.1 p.2) ∈
      funsOn none (none :: (finList U).map some)
        (rels.flatMap fun r => (finList U).map fun s => (r, s)) := by
    refine mem_funsOn (fun (p : R × U) => List.mem_flatMap.mpr
      ⟨p.1, hr p.1, List.mem_map.mpr ⟨p.2, mem_finList U p.2, rfl⟩⟩) fun (p : R × U) => ?_
    cases t.relTab p.1 p.2 with
    | none => exact List.mem_cons_self
    | some u => exact List.mem_cons_of_mem _ (List.mem_map.mpr ⟨u, mem_finList U u, rfl⟩)
  have hh : (fun p : C × V => t.compTab p.1 p.2) ∈
      funsOn false [false, true]
        (comps.flatMap fun c => (finList V).map fun s => (c, s)) := by
    refine mem_funsOn (fun (p : C × V) => List.mem_flatMap.mpr
      ⟨p.1, hc p.1, List.mem_map.mpr ⟨p.2, mem_finList V p.2, rfl⟩⟩) fun (p : C × V) => ?_
    cases t.compTab p.1 p.2 <;> simp
  exact List.mem_flatMap.mpr ⟨_, hg, List.mem_map.mpr ⟨_, hh, rfl⟩⟩

/-- Every function that takes a value of `vals a` at each member `a` of the
listed domain, and `d` off the domain. -/
def slotFuns {α β : Type} [DecidableEq α] (d : β) (vals : α → List β) :
    List α → List (α → β)
  | [] => [fun _ => d]
  | a :: as => (vals a).flatMap fun b =>
      (slotFuns d vals as).map fun f x => if x = a then b else f x

theorem slotFuns_mem_vals {α β : Type} [DecidableEq α] {d : β} {vals : α → List β} :
    ∀ {dom : List α} {f : α → β}, f ∈ slotFuns d vals dom → ∀ x ∈ dom, f x ∈ vals x
  | [], _, _, x, hx => absurd hx (by simp)
  | a :: as, f, hf, x, hx => by
      obtain ⟨b, hb, hf⟩ := List.mem_flatMap.mp hf
      obtain ⟨g, hg, rfl⟩ := List.mem_map.mp hf
      by_cases hxa : x = a
      · subst hxa
        simpa using hb
      · simp only [hxa, ite_false]
        exact slotFuns_mem_vals hg x ((List.mem_cons.mp hx).resolve_left hxa)

theorem slotFuns_complete {α β : Type} [DecidableEq α] {d : β} {vals : α → List β} :
    ∀ (dom : List α) (g : α → β), (∀ x ∈ dom, g x ∈ vals x) →
      ∃ f ∈ slotFuns d vals dom, ∀ x ∈ dom, f x = g x
  | [], _, _ => ⟨fun _ => d, List.mem_singleton_self _,
      fun x hx => absurd hx (by simp)⟩
  | a :: as, g, hg => by
      obtain ⟨f, hf, hfg⟩ :=
        slotFuns_complete as g (fun x hx => hg x (List.mem_cons_of_mem a hx))
      refine ⟨fun x => if x = a then g a else f x,
        List.mem_flatMap.mpr ⟨g a, hg a List.mem_cons_self,
          List.mem_map.mpr ⟨f, hf, rfl⟩⟩, fun x hx => ?_⟩
      by_cases hxa : x = a
      · subst hxa
        simp
      · simp only [hxa, ite_false]
        exact hfg x ((List.mem_cons.mp hx).resolve_left hxa)

/-- Over a domain list that holds every value, a function is listed exactly
when each of its values is a listed value at its point. -/
theorem mem_slotFuns {α β : Type} [DecidableEq α] {d : β} {vals : α → List β}
    {dom : List α} (hdom : ∀ x, x ∈ dom) {g : α → β} :
    g ∈ slotFuns d vals dom ↔ ∀ x, g x ∈ vals x := by
  refine ⟨fun h x => slotFuns_mem_vals h x (hdom x), fun hg => ?_⟩
  obtain ⟨f, hf, hfg⟩ := slotFuns_complete (d := d) dom g (fun x _ => hg x)
  have hfg' : f = g := funext fun x => hfg x (hdom x)
  exact hfg' ▸ hf

/-- The tables that take a value of `rv r s` at each relation slot and of
`cv c s` at each component slot. -/
def tabsGen {R C : Type} [DecidableEq R] [DecidableEq C] (rels : List R) (comps : List C)
    (U V : Finset Entity) (rv : R → U → List (Option U)) (cv : C → V → List Bool) :
    List (Tabulated R C U V) :=
  (slotFuns none (fun p : R × U => rv p.1 p.2)
      (rels.flatMap fun r => (finList U).map fun s => (r, s))).flatMap fun g =>
    (slotFuns false (fun p : C × V => cv p.1 p.2)
        (comps.flatMap fun c => (finList V).map fun s => (c, s))).map fun h =>
      ⟨fun r s => g (r, s), fun c s => h (c, s)⟩

theorem mem_tabsGen {R C : Type} [DecidableEq R] [DecidableEq C] {rels : List R}
    {comps : List C} (hr : ∀ r, r ∈ rels) (hc : ∀ c, c ∈ comps) {U V : Finset Entity}
    {rv : R → U → List (Option U)} {cv : C → V → List Bool} (t : Tabulated R C U V) :
    t ∈ tabsGen rels comps U V rv cv ↔
      (∀ r s, t.relTab r s ∈ rv r s) ∧ ∀ c s, t.compTab c s ∈ cv c s := by
  have hdr : ∀ p : R × U, p ∈ rels.flatMap fun r => (finList U).map fun s => (r, s) :=
    fun p => List.mem_flatMap.mpr ⟨p.1, hr p.1, List.mem_map.mpr ⟨p.2, mem_finList U p.2, rfl⟩⟩
  have hdc : ∀ p : C × V, p ∈ comps.flatMap fun c => (finList V).map fun s => (c, s) :=
    fun p => List.mem_flatMap.mpr ⟨p.1, hc p.1, List.mem_map.mpr ⟨p.2, mem_finList V p.2, rfl⟩⟩
  constructor
  · intro h
    obtain ⟨g, hg, h⟩ := List.mem_flatMap.mp h
    obtain ⟨f, hf, rfl⟩ := List.mem_map.mp h
    exact ⟨fun r s => (mem_slotFuns hdr).mp hg (r, s),
      fun c s => (mem_slotFuns hdc).mp hf (c, s)⟩
  · rintro ⟨hrel, hcomp⟩
    refine List.mem_flatMap.mpr ⟨fun p => t.relTab p.1 p.2,
      (mem_slotFuns hdr).mpr fun p => hrel p.1 p.2,
      List.mem_map.mpr ⟨fun p => t.compTab p.1 p.2,
        (mem_slotFuns hdc).mpr fun p => hcomp p.1 p.2, rfl⟩⟩

/-- The frontier choices `F ≤ F' ≤ M` of C-D3.9. -/
def frontiers (F M : Nat) : List Nat := List.range' F (M + 1 - F)

theorem mem_frontiers {F M F' : Nat} : F' ∈ frontiers F M ↔ F ≤ F' ∧ F' ≤ M := by
  rw [frontiers, List.mem_range'_1]
  constructor <;> intro h <;> omega

/-- Every tuple whose `i`-th coordinate is a member of the `i`-th list, the
last coordinate varying fastest. -/
def tuplesOf {β : Type} : List (List β) → List (List β)
  | [] => [[]]
  | cs :: css => cs.flatMap fun b => (tuplesOf css).map (b :: ·)

theorem mem_tuplesOf {β : Type} :
    ∀ {css : List (List β)} {t : List β}, t ∈ tuplesOf css ↔ List.Forall₂ (· ∈ ·) t css
  | [], t => by cases t <;> simp [tuplesOf]
  | cs :: css, t => by
      cases t with
      | nil => simp [tuplesOf]
      | cons b t => simp [tuplesOf, mem_tuplesOf]

end Lists

/-! ## The open slots of a table (C-D3.9)

C-D3.9 enumerates the targets of relation-presence choices. Every other
slot is pinned by an effect (C-D2.4, C-D2.6), by the frame of an unmentioned
live slot, or by the empty value of an unmentioned slot of a new subject, or
no read of the validation or the projection reaches it, and it takes its one
value without a choice. -/

section OpenSlots

variable {R C Prm : Type} [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq C]
  [DecidableEq Prm] (idComp : C) (alias_of : R → Option C)

/-- The value an exact pin of `ef` demands at relation slot `(r, s)`:
`SetRelation(s, r, t)` demands `t`; `ClearRelation(s, r)` and a
`RemoveComponent` of a forward-component of `r` at `s` demand none (C-D2.4). -/
def exactPin (r : R) (s : Entity) : ResolvedEffect R C Prm → Option (Option Entity)
  | .setRelation s' r' t => if s' = s ∧ r' = r then some (some t) else none
  | .clearRelation s' r' => if s' = s ∧ r' = r then some none else none
  | .removeComponent s' c => if s' = s ∧ alias_of r = some c then some none else none
  | _ => none

/-- `ef` sets a forward-component of `r` at `s`, which demands some target in
`U` at relation slot `(r, s)` (C-D2.4). -/
def presencePin (r : R) (s : Entity) : ResolvedEffect R C Prm → Bool
  | .setComponent s' c => decide (s' = s ∧ alias_of r = some c)
  | _ => false

/-- The value a pin of `ef` demands at component slot `(c, s)` (C-D2.6). -/
def compPin (c : C) (s : Entity) : ResolvedEffect R C Prm → Option Bool
  | .setComponent s' c' => if s' = s ∧ c' = c then some true else none
  | .removeComponent s' c' => if s' = s ∧ c' = c then some false else none
  | _ => none

/-- A relation target as a table value: none, or an identity of `U`. A target
outside `U` is no table value. -/
def optIn (U : Finset Entity) : Option Entity → List (Option U)
  | none => [none]
  | some t => if h : t ∈ U then [some ⟨t, h⟩] else []

/-- The values C-D3.9 enumerates at relation slot `(r, s)`: the value the
first exact pin demands (`exactPin`); every identity of `U` under presence
pins alone (`presencePin`); the frame value at an unmentioned live subject;
and none at an unmentioned new subject. -/
def relVals (es : List (ResolvedEffect R C Prm)) (O : Observation R C) (U : Finset Entity)
    (r : R) (s : U) : List (Option U) :=
  match es.findSome? (exactPin alias_of r s) with
  | some v => optIn U v
  | none =>
      if es.any (presencePin alias_of r s) then (finList U).map some
      else if s.1 ∈ O.live then optIn U (O.relTarget r s)
      else [none]

/-- A component slot that no pin or frame constrains and no ordinary-component
read reaches: a component that is not ordinary, or a subject outside `U` that
no effect pins. Its table value is fixed at `false`. -/
def compFixed (es : List (ResolvedEffect R C Prm)) (U : Finset Entity) (c : C)
    (s : Entity) : Bool :=
  !decide (ordinaryComp idComp alias_of c) ||
    (decide (s ∉ U) && (es.findSome? (compPin c s)).isNone)

/-- The values C-D3.9 enumerates at component slot `(c, s)`: `false` at a
fixed slot (`compFixed`); the value the first pin demands (`compPin`); the
frame value at an unmentioned live subject; and `false` at an unmentioned new
subject. -/
def compVals (es : List (ResolvedEffect R C Prm)) (O : Observation R C) (U : Finset Entity)
    (c : C) (s : Entity) : List Bool :=
  if compFixed idComp alias_of es U c s then [false]
  else match es.findSome? (compPin c s) with
    | some b => [b]
    | none => if s ∈ O.live then [O.componentRead c s] else [false]

/-- `relVals` with its D4.5 work: one unit for the slot, one per effect
scanned for its pins, and one read of `O` at a slot the frame pins. -/
def relValsC (es : List (ResolvedEffect R C Prm)) (O : Observation R C) (U : Finset Entity)
    (r : R) (s : U) : Nat × List (Option U) :=
  (1 + es.length +
      (if (es.findSome? (exactPin alias_of r s)).isNone && !es.any (presencePin alias_of r s) &&
          decide (s.1 ∈ O.live) then 1 else 0),
    relVals alias_of es O U r s)

/-- `compVals` with its D4.5 work: the ordinary-component test
(`ordinaryCompC`), and for an ordinary component one unit for the slot, one
per effect scanned for its pins, and one read of `O` at a slot the frame
pins. -/
def compValsC (rels : List R) (es : List (ResolvedEffect R C Prm)) (O : Observation R C)
    (U : Finset Entity) (c : C) (s : Entity) : Nat × List Bool :=
  ((ordinaryCompC idComp alias_of rels c).1 +
      (if (ordinaryCompC idComp alias_of rels c).2 then
        1 + es.length +
          (if (es.findSome? (compPin c s)).isNone && decide (s ∈ O.live) then 1 else 0)
      else 0),
    compVals idComp alias_of es O U c s)

/-- C-D3.9's tables over `U` and `V` at the effect list `es`: each slot takes
each of its values (`relVals`, `compVals`). -/
def openTabs (rels : List R) (comps : List C) (es : List (ResolvedEffect R C Prm))
    (O : Observation R C) (U V : Finset Entity) : List (Tabulated R C U V) :=
  tabsGen rels comps U V (relVals alias_of es O U) fun c s => compVals idComp alias_of es O U c s

/-- The fixed component slots (`compFixed`) of the table hold `false`. -/
def Tabulated.Normal {U V : Finset Entity} (es : List (ResolvedEffect R C Prm))
    (t : Tabulated R C U V) : Prop :=
  ∀ c (s : V), compFixed idComp alias_of es U c s = true → t.compTab c s = false

/-- The table with its fixed component slots (`compFixed`) set to `false`. -/
def Tabulated.normalize {U V : Finset Entity} (es : List (ResolvedEffect R C Prm))
    (t : Tabulated R C U V) : Tabulated R C U V :=
  ⟨t.relTab, fun c s => if compFixed idComp alias_of es U c s then false else t.compTab c s⟩

theorem mem_optIn {U : Finset Entity} {w : Option Entity} {v : Option U} :
    v ∈ optIn U w ↔ v.map Subtype.val = w := by
  cases w with
  | none => cases v <;> simp [optIn]
  | some t =>
      by_cases h : t ∈ U
      · cases v with
        | none => simp [optIn, h]
        | some u =>
            simp only [optIn, h, dite_true, List.mem_singleton, Option.some.injEq,
              Option.map_some]
            exact ⟨fun hu => hu ▸ rfl, fun hu => Subtype.ext hu⟩
      · cases v with
        | none => simp [optIn, h]
        | some u =>
            simp only [optIn, h, dite_false, List.not_mem_nil, false_iff, Option.map_some,
              Option.some.injEq]
            exact fun hu => h (hu ▸ u.2)

omit [Fintype R] [Fintype C] [DecidableEq Prm] in
theorem mentionsRel_pin {r : R} {s : Entity} (ef : ResolvedEffect R C Prm)
    (h : mentionsRel alias_of r s ef = true) :
    (exactPin alias_of r s ef).isSome = true ∨ presencePin alias_of r s ef = true := by
  cases ef <;> simp_all [mentionsRel, exactPin, presencePin]

omit [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq Prm] in
theorem mentionsComp_pin {c : C} {s : Entity} (ef : ResolvedEffect R C Prm)
    (h : mentionsComp c s ef = true) : (compPin c s ef).isSome = true := by
  cases ef <;> simp_all [mentionsComp, compPin]

omit [Fintype C] [DecidableEq Prm] in
/-- A table that passes the pin and frame checks (`wfB`) takes one of
`relVals` at every relation slot. -/
theorem relTab_mem_relVals {es : List (ResolvedEffect R C Prm)} {O : Observation R C}
    {U V : Finset Entity} {t : Tabulated R C U V}
    (hw : wfB idComp alias_of es O U (Tabulated.ofTab U V t)) (r : R) (s : U) :
    t.relTab r s ∈ relVals alias_of es O U r s := by
  have hrel : (Tabulated.ofTab U V t).relStar r s = (t.relTab r s).map Subtype.val :=
    ofTab_relStar_apply U V t r s s.2
  unfold relVals
  rcases hx : es.findSome? (exactPin alias_of r s) with _ | v
  · by_cases hp : es.any (presencePin alias_of r s) = true
    · rw [ite_eq_left hp]
      obtain ⟨ef, hef, hpe⟩ := List.any_eq_true.mp hp
      cases ef with
      | setComponent s' c =>
          obtain ⟨rfl, hc⟩ := of_decide_eq_true hpe
          obtain ⟨u, hu, hst⟩ := (of_decide_eq_true (hw.1 _ hef)).1 r hc
          rw [hrel] at hst
          rcases htab : t.relTab r s with _ | u'
          · rw [htab] at hst; exact absurd hst (by simp)
          · exact List.mem_map.mpr ⟨u', mem_finList U u', rfl⟩
      | _ => simp [presencePin] at hpe
    · rw [ite_eq_right hp]
      have hn : es.any (mentionsRel alias_of r s) = false :=
        List.any_eq_false.mpr fun ef hef hm => by
          rcases mentionsRel_pin alias_of ef hm with he | he
          · rw [List.findSome?_eq_none_iff.mp hx ef hef] at he
            exact absurd he (by simp)
          · exact hp (List.any_eq_true.mpr ⟨ef, hef, he⟩)
      by_cases hl : s.1 ∈ O.live
      · rw [ite_eq_left hl]
        exact mem_optIn.mpr (hrel ▸ hw.2.1 s hl r hn)
      · have hnone := hw.2.2.2.1 s (Finset.mem_sdiff.mpr ⟨s.2, hl⟩) r hn
        rw [hrel] at hnone
        rw [ite_eq_right hl, List.mem_singleton]
        simpa using hnone
  · obtain ⟨ef, hef, hv⟩ := List.exists_of_findSome?_eq_some hx
    refine mem_optIn.mpr (hrel ▸ ?_)
    have hpin := hw.1 ef hef
    cases ef with
    | setRelation s' r' t' =>
        simp only [exactPin] at hv
        split_ifs at hv with h
        obtain ⟨rfl, rfl⟩ := h
        cases hv
        exact of_decide_eq_true hpin
    | clearRelation s' r' =>
        simp only [exactPin] at hv
        split_ifs at hv with h
        obtain ⟨rfl, rfl⟩ := h
        cases hv
        exact of_decide_eq_true hpin
    | removeComponent s' c =>
        simp only [exactPin] at hv
        split_ifs at hv with h
        obtain ⟨rfl, hc⟩ := h
        cases hv
        exact (of_decide_eq_true hpin).1 r hc
    | _ => simp [exactPin] at hv

omit [Fintype C] [DecidableEq Prm] in
/-- A normal table that passes the pin and frame checks (`wfB`) takes one of
`compVals` at every component slot. -/
theorem compTab_mem_compVals {es : List (ResolvedEffect R C Prm)} {O : Observation R C}
    {U V : Finset Entity} {t : Tabulated R C U V}
    (hw : wfB idComp alias_of es O U (Tabulated.ofTab U V t))
    (hn : t.Normal idComp alias_of es) (c : C) (s : V) :
    t.compTab c s ∈ compVals idComp alias_of es O U c s := by
  have hcomp : (Tabulated.ofTab U V t).compStar c s = t.compTab c s :=
    ofTab_compStar_apply U V t c s s.2
  unfold compVals
  by_cases hf : compFixed idComp alias_of es U c s = true
  · rw [ite_eq_left hf, hn c s hf]
    exact List.mem_singleton_self _
  rw [ite_eq_right hf]
  have hord : ordinaryComp idComp alias_of c := by
    by_contra ho
    exact hf (by simp [compFixed, ho])
  rcases hx : es.findSome? (compPin c s) with _ | b
  · have hn : es.any (mentionsComp c s) = false :=
      List.any_eq_false.mpr fun ef hef hm => by
        have := mentionsComp_pin ef hm
        rw [List.findSome?_eq_none_iff.mp hx ef hef] at this
        exact absurd this (by simp)
    by_cases hl : s.1 ∈ O.live
    · rw [ite_eq_left hl, ← hcomp, hw.2.2.1 s hl c hord hn]
      exact List.mem_singleton_self _
    · have hU : s.1 ∈ U := by
        by_contra hU
        exact hf (by simp [compFixed, hU, hx])
      rw [ite_eq_right hl, ← hcomp, hw.2.2.2.2 s (Finset.mem_sdiff.mpr ⟨hU, hl⟩) c hord hn]
      exact List.mem_singleton_self _
  · obtain ⟨ef, hef, hb⟩ := List.exists_of_findSome?_eq_some hx
    have hpin := hw.1 ef hef
    rw [← hcomp]
    cases ef with
    | setComponent s' c' =>
        simp only [compPin] at hb
        split_ifs at hb with h
        obtain ⟨rfl, rfl⟩ := h
        cases hb
        rw [(of_decide_eq_true hpin).2 hord]
        exact List.mem_singleton_self _
    | removeComponent s' c' =>
        simp only [compPin] at hb
        split_ifs at hb with h
        obtain ⟨rfl, rfl⟩ := h
        cases hb
        rw [(of_decide_eq_true hpin).2 hord]
        exact List.mem_singleton_self _
    | _ => simp [compPin] at hb

omit [Fintype C] [DecidableEq Prm] in
theorem mem_openTabs {rels : List R} {comps : List C} (hr : ∀ r, r ∈ rels)
    (hc : ∀ c, c ∈ comps) {es : List (ResolvedEffect R C Prm)} {O : Observation R C}
    {U V : Finset Entity} (t : Tabulated R C U V) :
    t ∈ openTabs idComp alias_of rels comps es O U V ↔
      (∀ r s, t.relTab r s ∈ relVals alias_of es O U r s) ∧
        ∀ c (s : V), t.compTab c s ∈ compVals idComp alias_of es O U c s :=
  mem_tabsGen hr hc t

omit [Fintype C] [DecidableEq Prm] in
/-- Every table C-D3.9 enumerates is normal. -/
theorem openTabs_normal {rels : List R} {comps : List C} (hr : ∀ r, r ∈ rels)
    (hc : ∀ c, c ∈ comps) {es : List (ResolvedEffect R C Prm)} {O : Observation R C}
    {U V : Finset Entity} {t : Tabulated R C U V}
    (h : t ∈ openTabs idComp alias_of rels comps es O U V) : t.Normal idComp alias_of es := by
  intro c s hf
  have := ((mem_openTabs idComp alias_of hr hc t).mp h).2 c s
  rw [compVals, ite_eq_left hf] at this
  exact List.mem_singleton.mp this

omit [Fintype C] [DecidableEq R] [DecidableEq Prm] in
theorem normalize_normal {es : List (ResolvedEffect R C Prm)} {U V : Finset Entity}
    (t : Tabulated R C U V) : (t.normalize idComp alias_of es).Normal idComp alias_of es :=
  fun _ _ hf => ite_eq_left hf

omit [Fintype C] [DecidableEq R] [DecidableEq Prm] in
/-- Normalizing keeps every component read at a slot that is not fixed. -/
theorem compStar_normalize {es : List (ResolvedEffect R C Prm)} {U V : Finset Entity}
    (t : Tabulated R C U V) {c : C} {s : Entity}
    (hf : compFixed idComp alias_of es U c s = false) :
    (Tabulated.ofTab U V (t.normalize idComp alias_of es)).compStar c s =
      (Tabulated.ofTab U V t).compStar c s := by
  by_cases hs : s ∈ V
  · rw [ofTab_compStar_apply U V _ c s hs, ofTab_compStar_apply U V t c s hs]
    show (if compFixed idComp alias_of es U c s then false else t.compTab c ⟨s, hs⟩) = _
    rw [hf]
    rfl
  · simp [Tabulated.ofTab, hs]

omit [Fintype C] [DecidableEq R] [DecidableEq Prm] in
theorem compFixed_false {es : List (ResolvedEffect R C Prm)} {U : Finset Entity} {c : C}
    {s : Entity} (hord : ordinaryComp idComp alias_of c)
    (h : s ∈ U ∨ (es.findSome? (compPin c s)).isSome = true) :
    compFixed idComp alias_of es U c s = false := by
  rcases h with h | h
  · simp [compFixed, hord, h]
  · simp only [compFixed, hord, decide_true, Bool.not_true, Bool.false_or, Bool.and_eq_false_iff]
    right
    simpa [Option.isNone_iff_eq_none, Option.isSome_iff_ne_none] using h

omit [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq Prm] in
theorem findSome_compPin_isSome {es : List (ResolvedEffect R C Prm)} {c : C} {s : Entity}
    {ef : ResolvedEffect R C Prm} (hef : ef ∈ es) (h : (compPin c s ef).isSome = true) :
    (es.findSome? (compPin c s)).isSome = true := by
  rcases hx : es.findSome? (compPin c s) with _ | b
  · rw [List.findSome?_eq_none_iff.mp hx ef hef] at h
    exact absurd h (by simp)
  · rfl

variable (controls focus cont : R) (mark : C) (mt : R → RelMeta)

omit [DecidableEq Prm] in
/-- Normalizing changes no read of the projection: an ordinary-component read
at a survivor reaches no fixed slot. -/
theorem projC_normalize (es : List (ResolvedEffect R C Prm)) (O : Observation R C)
    (B : Finset Entity) (t : Tabulated R C (Uset O B) (Vset O B es)) :
    projC idComp alias_of controls focus es mt O B
        (Tabulated.ofTab _ _ (t.normalize idComp alias_of es)) =
      projC idComp alias_of controls focus es mt O B (Tabulated.ofTab _ _ t) := by
  set c1 := Tabulated.ofTab _ _ (t.normalize idComp alias_of es)
  set c2 := Tabulated.ofTab (Uset O B) (Vset O B es) t
  have hP : ∀ r s, c1.relStar r s = c2.relStar r s := fun _ _ => rfl
  have hl := liveC_congr mt idComp es O B c1 c2 hP
  have hfin := finalRel_congr idComp alias_of controls focus es mt O B c1 c2 hP
  refine ObservationEq hl hfin ?_
  show compC idComp alias_of c1.compStar _ _ = compC idComp alias_of c2.compStar _ _
  funext c s
  rw [compC_apply, compC_apply, hl, hfin]
  by_cases hc : c = idComp
  · rw [ite_eq_left hc, ite_eq_left hc]
  · rw [ite_eq_right hc, ite_eq_right hc]
    by_cases hfw : isForwardComp alias_of c = true
    · rw [ite_eq_left hfw, ite_eq_left hfw]
    · rw [ite_eq_right hfw, ite_eq_right hfw]
      by_cases hs : s ∈ liveC mt idComp es O B c2
      · rw [ite_eq_left hs, ite_eq_left hs]
        have hord : ordinaryComp idComp alias_of c :=
          ⟨hc, fun r hr => hfw (isForwardComp_eq_true.mpr ⟨r, hr⟩)⟩
        exact compStar_normalize idComp alias_of t
          (compFixed_false idComp alias_of hord (Or.inl (liveC_subset mt idComp es O B c2 hs)))
      · rw [ite_eq_right hs, ite_eq_right hs]

omit [DecidableEq Prm] in
/-- Normalizing keeps validation: no pin, frame, or projection read reaches
a fixed slot. -/
theorem validTab_normalize (es : List (ResolvedEffect R C Prm)) (O : Observation R C)
    (B : Finset Entity) (β : Prm → Entity) (t : Tabulated R C (Uset O B) (Vset O B es))
    (h : validTab idComp alias_of controls focus cont mark es mt O B β (Tabulated.ofTab _ _ t)) :
    validTab idComp alias_of controls focus cont mark es mt O B β
      (Tabulated.ofTab _ _ (t.normalize idComp alias_of es)) := by
  set c1 := Tabulated.ofTab _ _ (t.normalize idComp alias_of es)
  set c2 := Tabulated.ofTab (Uset O B) (Vset O B es) t
  have hP : ∀ r s, c1.relStar r s = c2.relStar r s := fun _ _ => rfl
  have hl := liveC_congr mt idComp es O B c1 c2 hP
  have hfin := finalRel_congr idComp alias_of controls focus es mt O B c1 c2 hP
  have hpr := projC_normalize idComp alias_of controls focus mt es O B t
  obtain ⟨hw, hacy, htgt, hcl⟩ := h
  have hwf := (wfB_iff idComp alias_of es O _ _ t).mp hw
  have hw' : c1.WF idComp alias_of es O (Uset O B) :=
    { targets := hwf.targets
      outside := hwf.outside
      setPins := hwf.setPins
      clearPins := hwf.clearPins
      compSetPins := hwf.compSetPins
      compClearPins := hwf.compClearPins
      compTrue := fun c s ho hp => by
        obtain ⟨ef, hef, rfl⟩ := hp
        rw [compStar_normalize idComp alias_of t (compFixed_false idComp alias_of ho
          (Or.inr (findSome_compPin_isSome hef (by simp [compPin]))))]
        exact hwf.compTrue c s ho ⟨_, hef, rfl⟩
      compFalse := fun c s ho hp => by
        obtain ⟨ef, hef, rfl⟩ := hp
        rw [compStar_normalize idComp alias_of t (compFixed_false idComp alias_of ho
          (Or.inr (findSome_compPin_isSome hef (by simp [compPin]))))]
        exact hwf.compFalse c s ho ⟨_, hef, rfl⟩
      frameRel := hwf.frameRel
      frameComp := fun s hs c ho hn => by
        rw [compStar_normalize idComp alias_of t (compFixed_false idComp alias_of ho
          (Or.inl (Finset.mem_union_left _ hs)))]
        exact hwf.frameComp s hs c ho hn
      newRel := hwf.newRel
      newComp := fun s hs hl c ho hn => by
        rw [compStar_normalize idComp alias_of t (compFixed_false idComp alias_of ho (Or.inl hs))]
        exact hwf.newComp s hs hl c ho hn }
  refine ⟨(wfB_iff idComp alias_of es O _ _ _).mpr hw', ?_, ?_, ?_⟩
  · rw [hl, hfin]
    exact hacy
  · rw [hl, hfin]
    exact htgt
  · rw [hl, hpr]
    exact hcl

omit [Fintype C] [DecidableEq Prm] in
/-- C-D3.9's tables (`openTabs`) that validate are exactly the normal tables
of `tabsOn` that validate. The fixed slots are read by no check and no
projection (`validTab_normalize`, `projC_normalize`), so every validating
table projects as a normal one. -/
theorem mem_openTabs_valid {rels : List R} {comps : List C} (hr : ∀ r, r ∈ rels)
    (hc : ∀ c, c ∈ comps) (es : List (ResolvedEffect R C Prm)) (O : Observation R C)
    (B : Finset Entity) (β : Prm → Entity) (t : Tabulated R C (Uset O B) (Vset O B es)) :
    (t ∈ openTabs idComp alias_of rels comps es O (Uset O B) (Vset O B es) ∧
        validTab idComp alias_of controls focus cont mark es mt O B β (Tabulated.ofTab _ _ t)) ↔
      t ∈ tabsOn rels comps (Uset O B) (Vset O B es) ∧
        validTab idComp alias_of controls focus cont mark es mt O B β (Tabulated.ofTab _ _ t) ∧
        t.Normal idComp alias_of es := by
  constructor
  · rintro ⟨hm, hv⟩
    exact ⟨mem_tabsOn hr hc t, hv, openTabs_normal idComp alias_of hr hc hm⟩
  · rintro ⟨-, hv, hn⟩
    exact ⟨(mem_openTabs idComp alias_of hr hc t).mpr
      ⟨relTab_mem_relVals idComp alias_of hv.1, compTab_mem_compVals idComp alias_of hv.1 hn⟩,
      hv⟩

end OpenSlots

/-! ## C-D2.5 at supplied bindings

Malformed bindings are a validation error, distinct from the empty successor
list of an impossible conjunction (C-D2.5). -/

section Checked

variable {R C Prm : Type} [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq C]
  [DecidableEq Prm]
  (rels : List R) (comps : List C) (idComp : C) (alias_of : R → Option C)
  (controls focus cont : R) (mark : C) (mt : R → RelMeta) (O : Observation R C) (F : Entity)

/-- The error C-D2.5 reports instead of a successor list. -/
inductive NomErr where
  /-- The supplied `B`, `β`, and frontier fail C-D2.1 and C-D2.2
  (`NominalInputs`). -/
  | malformedBindings

/-- `Nominal` at supplied bindings `B`, `β` and frontier `F` (C-D2.5): a
validation error when the bindings are malformed, and otherwise the
observations every validating structural choice over `U` and `V`
(`openTabs`) projects to. -/
def nominalStep (es : List (ResolvedEffect R C Prm)) (B : Finset Entity)
    (β : Prm → Entity) : Except NomErr (List (Observation R C)) :=
  if NominalInputs es O B β F then
    .ok ((openTabs idComp alias_of rels comps es O (Uset O B) (Vset O B es)).filterMap fun t =>
      if validTab idComp alias_of controls focus cont mark es mt O B β
          (Tabulated.ofTab (Uset O B) (Vset O B es) t) then
        some (projC idComp alias_of controls focus es mt O B
          (Tabulated.ofTab (Uset O B) (Vset O B es) t))
      else none)
  else .error .malformedBindings

variable {rels comps idComp alias_of controls focus cont mark mt O F}

/-- C-D2.5: malformed bindings, and only they, are reported as an error. -/
theorem nominalStep_error {es : List (ResolvedEffect R C Prm)} {B : Finset Entity}
    {β : Prm → Entity} {e : NomErr} :
    nominalStep rels comps idComp alias_of controls focus cont mark mt O F es B β = .error e ↔
      ¬NominalInputs es O B β F := by
  unfold nominalStep
  by_cases h : NominalInputs es O B β F
  · simp [h]
  · cases e
    simp [h]

/-- C-D2.5 and C-T2.4 at supplied bindings: on well-formed bindings the list
holds exactly the nominal successors, given orders that list every relation
and component. -/
theorem nominalStep_ok (hr : ∀ r, r ∈ rels) (hc : ∀ c, c ∈ comps)
    {es : List (ResolvedEffect R C Prm)} {B : Finset Entity} {β : Prm → Entity}
    {l : List (Observation R C)}
    (h : nominalStep rels comps idComp alias_of controls focus cont mark mt O F es B β = .ok l)
    (O' : Observation R C) :
    O' ∈ l ↔ Nominal idComp alias_of controls focus cont mark es mt O B β O' F := by
  unfold nominalStep at h
  split_ifs at h with hin
  cases h
  rw [List.mem_filterMap, cT2_4_acceptIff]
  constructor
  · rintro ⟨t, -, ht⟩
    split_ifs at ht with hv
    cases ht
    exact ⟨hin, _,
      (ofCandidate_eq_some idComp alias_of controls focus cont mark es mt O B β _ _).mpr
      ⟨(validTab_iff idComp alias_of controls focus cont mark es mt O B β t).mp hv, rfl⟩⟩
  · rintro ⟨-, cand, hc0⟩
    obtain ⟨hv, rfl⟩ :=
      (ofCandidate_eq_some idComp alias_of controls focus cont mark es mt O B β cand _).mp hc0
    have hv' := validTab_normalize idComp alias_of controls focus cont mark mt es O B β _
      ((validTab_iff idComp alias_of controls focus cont mark es mt O B β _).mpr
        (tabOf_valid controls focus cont mark mt es O B β cand hv))
    refine ⟨_, ((mem_openTabs_valid idComp alias_of controls focus cont mark mt hr hc es O B β
      _).mpr ⟨mem_tabsOn hr hc _, hv', normalize_normal idComp alias_of _⟩).1, ?_⟩
    rw [ite_eq_left hv', projC_normalize]
    refine congrArg some (projC_congr idComp alias_of controls focus es mt O B _ cand
      (ofTab_tabOf_relStar es O B cand hv.1) fun c s hs => ?_)
    exact ofTab_tabOf_compStar es O B cand hv.1 c s
      (Finset.mem_union_left _ (liveC_subset mt idComp es O B cand hs))

/-- C-D2.5: the empty successor list is exactly an impossible conjunction
at well-formed bindings, never a malformed binding. -/
theorem nominalStep_nil (hr : ∀ r, r ∈ rels) (hc : ∀ c, c ∈ comps)
    {es : List (ResolvedEffect R C Prm)} {B : Finset Entity} {β : Prm → Entity} :
    nominalStep rels comps idComp alias_of controls focus cont mark mt O F es B β = .ok [] ↔
      NominalInputs es O B β F ∧
        ∀ O', ¬Nominal idComp alias_of controls focus cont mark es mt O B β O' F := by
  constructor
  · intro h
    refine ⟨by_contra fun hin => ?_, fun O' hN => ?_⟩
    · have := (nominalStep_error (rels := rels) (comps := comps) (idComp := idComp)
        (alias_of := alias_of) (controls := controls) (focus := focus) (cont := cont)
        (mark := mark) (mt := mt)
        (e := .malformedBindings)).mpr hin
      rw [h] at this
      cases this
    · exact absurd ((nominalStep_ok hr hc h O').mpr hN) (List.not_mem_nil)
  · rintro ⟨hin, hno⟩
    obtain ⟨l, h⟩ : ∃ l, nominalStep rels comps idComp alias_of controls focus cont mark mt O F
        es B β = .ok l := by
      unfold nominalStep
      exact ⟨_, ite_eq_left hin⟩
    rw [h, List.eq_nil_iff_forall_not_mem.mpr fun O' hO' =>
      hno O' ((nominalStep_ok hr hc h O').mp hO')]

end Checked

/-! ## The procedure (C-D3.9) -/

section Procedure

variable {R C Prm A : Type} [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq C]
  [DecidableEq Prm] [DecidableEq A]

/-- The orders the procedure iterates in: the relation and component
vocabularies and the query's labels. Result bindings iterate a label's
declared result slots in the registry's declaration order. -/
structure Order (R C Prm A : Type) where
  rels : List R
  comps : List C
  acts : List (PlannedAction A Prm)

/-- The orders list every relation and component, and exactly the scope's
labels. -/
def Order.Covers (ord : Order R C Prm A) (sc : Scope R C Prm A) : Prop :=
  (∀ r, r ∈ ord.rels) ∧ (∀ c, c ∈ ord.comps) ∧
    ∀ a, a ∈ ord.acts ↔ a ∈ sc.acts

/-- The scope's schemas hold the schema of each of its labels whose mode is
admitted, at every resolution of its inputs into `I` and every result binding
of its declared result slots: a participating affordance's schema is its own
(C-D3.9), so the procedure tests no schema membership. The procedure reaches
a binding only at live inputs below a frontier at most `M` (`applicable`,
`FrontierAt`). -/
def Scope.SchemasCover (reg : Registry R C Prm A) (sc : Scope R C Prm A) : Prop :=
  ∀ act ∈ sc.acts, reg.modeAdmitted act.affordance = true →
    ∀ (bnd : Bnd Prm) (vs : List Entity), resolveAction act bnd = some vs →
      (∀ v ∈ vs, v ≤ maxIdentity) → ∀ β, SlotBinding sc (reg.resultSig act.affordance) β →
        reg.effects act.affordance β vs ∈ sc.schemas

/-- An emitted successor: schema, label, result binding, state, frontier. -/
abbrev SuccTuple (R C Prm A : Type) :=
  List (ResolvedEffect R C Prm) × PlannedAction A Prm × (Prm → Entity) ×
    Observation R C × Entity

/-- The joint result bindings of the declared result slots `sig`: every
assignment of the scope's result domain to `sig`, extended by `canonVal`
(`canonExt`). An empty `sig` gives exactly one binding. -/
def betaList (sc : Scope R C Prm A) (sig : List Prm) : List (Prm → Entity) :=
  funsOn canonVal (sc.resultDom.sort (· ≤ ·)) sig

omit [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq C] [DecidableEq A] in
theorem mem_betaList {sc : Scope R C Prm A} {sig : List Prm} (β : Prm → Entity) :
    β ∈ betaList sc sig ↔ SlotBinding sc sig β := by
  constructor
  · intro h
    refine ⟨fun q hq => (Finset.mem_sort _).mp (funsOn_mem_cod h q hq), funext fun q => ?_⟩
    by_cases hq : q ∈ sig
    · exact canonExt_of_mem hq
    · simp only [canonExt, hq, ite_false]
      exact (funsOn_off h q hq).symm
  · rintro ⟨hdom, hcan⟩
    obtain ⟨f, hf, hfg⟩ := funsOn_complete (d := canonVal)
      (cod := sc.resultDom.sort (· ≤ ·)) sig β
      fun q hq => (Finset.mem_sort _).mpr (hdom q hq)
    have hfβ : f = β := funext fun q => by
      by_cases hq : q ∈ sig
      · exact hfg q hq
      · rw [funsOn_off hf q hq, ← hcan]
        simp [canonExt, hq]
    exact hfβ ▸ hf

variable (reg : Registry R C Prm A) (sc : Scope R C Prm A) (ord : Order R C Prm A)
  (idComp : C) (alias_of : R → Option C) (controls focus cont : R) (mark : C) (mt : R → RelMeta)
  (O : Observation R C) (F : Entity) (bnd : Bnd Prm)

/-! ### The emitted lists -/

/-- The successors one table emits: its tuple when it validates. -/
def tabOut (es : List (ResolvedEffect R C Prm)) (act : PlannedAction A Prm)
    (β : Prm → Entity) (F' : Entity)
    (t : Tabulated R C (Uset O (traceBOf es β)) (Vset O (traceBOf es β) es)) :
    List (SuccTuple R C Prm A) :=
  if validTab idComp alias_of controls focus cont mark es mt O (traceBOf es β) β
      (Tabulated.ofTab _ _ t) then
    [(es, act, β, projC idComp alias_of controls focus es mt O (traceBOf es β)
      (Tabulated.ofTab _ _ t), F')]
  else []

/-- The successors one result binding emits at frontier choice `F'`: its
bindings and Create certificate hold, and then every validating table of
`openTabs`. -/
def betaOut (act : PlannedAction A Prm) (vs : List Entity) (F' : Entity)
    (β : Prm → Entity) : List (SuccTuple R C Prm A) :=
  if NominalInputs (reg.effects act.affordance β vs) O
        (traceBOf (reg.effects act.affordance β vs) β) β F ∧
      traceBOf (reg.effects act.affordance β vs) β ⊆ Issued F F' then
    (openTabs idComp alias_of ord.rels ord.comps (reg.effects act.affordance β vs) O
        (Uset O (traceBOf (reg.effects act.affordance β vs) β))
        (Vset O (traceBOf (reg.effects act.affordance β vs) β)
          (reg.effects act.affordance β vs))).flatMap
      (tabOut idComp alias_of controls focus cont mark mt O (reg.effects act.affordance β vs)
        act β F')
  else []

/-- The successors a label emits when its mode is admitted, it resolves to
inputs `vs`, and it is applicable and not excluded at `vs`: `inner vs`. -/
def labelGate {γ : Type} (act : PlannedAction A Prm) (inner : List Entity → List γ) :
    List γ :=
  if reg.modeAdmitted act.affordance = true then
    (resolveAction act bnd).elim [] fun vs =>
      if applicable reg O sc.actor act vs ∧ ¬Excluded sc.X (act.affordance, sc.actor, vs)
      then inner vs
      else []
  else []

/-- The successors one label emits: its gate (`labelGate`) and then every
frontier choice and result binding. -/
def labelOut (act : PlannedAction A Prm) : List (SuccTuple R C Prm A) :=
  labelGate reg sc O bnd act fun vs =>
    (frontiers F sc.M).flatMap fun F' =>
      (betaList sc (reg.resultSig act.affordance)).flatMap
        (betaOut reg ord idComp alias_of controls focus cont mark mt O F act vs F')

/-- The successors of every label, in the order's label order. -/
def succOut : List (SuccTuple R C Prm A) :=
  ord.acts.flatMap (labelOut reg sc ord idComp alias_of controls focus cont mark mt O F bnd)

omit [DecidableEq A] in
/-- C-D3.9 applies C-D2.5 only at bindings that pass its binding and Create
certificate tests: there `nominalStep` returns a list, never an error, and
the binding emits exactly that list's successors. -/
theorem betaOut_nominalStep (act : PlannedAction A Prm) (vs : List Entity) (F' : Entity)
    (β : Prm → Entity)
    (h : NominalInputs (reg.effects act.affordance β vs) O
        (traceBOf (reg.effects act.affordance β vs) β) β F ∧
      traceBOf (reg.effects act.affordance β vs) β ⊆ Issued F F') :
    ∃ l, nominalStep ord.rels ord.comps idComp alias_of controls focus cont mark mt O F
        (reg.effects act.affordance β vs) (traceBOf (reg.effects act.affordance β vs) β)
        β = .ok l ∧
      betaOut reg ord idComp alias_of controls focus cont mark mt O F act vs F' β =
        l.map fun O' => (reg.effects act.affordance β vs, act, β, O', F') := by
  refine ⟨_, ite_eq_left h.1, ?_⟩
  unfold betaOut
  rw [ite_eq_left h]
  generalize openTabs idComp alias_of ord.rels ord.comps _ O _ _ = ts
  induction ts with
  | nil => rfl
  | cons t ts ih =>
      rw [List.flatMap_cons, List.filterMap_cons, ih]
      unfold tabOut
      split_ifs <;> rfl

/-! ### The charged procedure -/

variable {E V : Type} {m : Type → Type}

/-- One charged operation with its outcome (D4.5). -/
def Call.unit {α : Type} (a : α) : Call E α := ⟨1, .ok a⟩

/-- The functions of `funsOn d cod dom` generated one member of `dom` at a
time: one charged loop iteration (`Ops.foldM`) before each choice of a value
from `cod`, so a prefix that is later abandoned or cut off is charged, and at
each complete function `f` the consumer `k` receives `pre f`, where `pre`
holds the choices made so far (`funsM_out`). -/
def Ops.funsM (o : Ops E V m) {α β γ : Type} [DecidableEq α] (d : β) (cod : List β)
    (k : γ → (α → β) → m γ) : List α → ((α → β) → α → β) → γ → m γ
  | [], pre, acc => k acc (pre fun _ => d)
  | a :: as, pre, acc => o.foldM (fun acc b =>
      Ops.funsM o d cod k as (fun f => pre fun x => if x = a then b else f x) acc) cod acc

/-- C-D3.9's result bindings generated slot by slot (`betaList`): one charged
iteration before each declared result slot's value, and the consumer at each
complete binding (`betaM_out`). -/
def Ops.betaM (o : Ops E V m) {γ : Type} (sig : List Prm) (k : γ → (Prm → Entity) → m γ)
    (acc : γ) : m γ :=
  o.funsM canonVal (sc.resultDom.sort (· ≤ ·)) k sig id acc

/-- One slot's choice: one charged loop iteration (`Ops.foldM`) before each
of two or more values, and the one value of a pinned slot taken without a
choice (`choiceM_out`). -/
def Ops.choiceM (o : Ops E V m) {β γ : Type} (f : γ → β → m γ) : List β → γ → m γ
  | [], acc => o.ret acc
  | [b], acc => f acc b
  | b :: b' :: bs, acc => o.foldM f (b :: b' :: bs) acc

/-- The functions of `slotFuns d vals dom` generated one member of `dom` at a
time, each member's value chosen by `Ops.choiceM`, and at each complete
function `f` the consumer `k` receives `pre f`, where `pre` holds the choices
made so far (`slotsM_out`). -/
def Ops.slotsM (o : Ops E V m) {α β γ : Type} [DecidableEq α] (d : β) (vals : α → List β)
    (k : γ → (α → β) → m γ) : List α → ((α → β) → α → β) → γ → m γ
  | [], pre, acc => k acc (pre fun _ => d)
  | a :: as, pre, acc => o.choiceM (fun acc b =>
      Ops.slotsM o d vals k as (fun f => pre fun x => if x = a then b else f x) acc) (vals a) acc

/-- C-D3.9's tables generated slot by slot (`tabsGen`): one charged call for
the work of every slot's values (`rv`, `cv`, such as `relValsC` and
`compValsC`), then each relation slot and each component slot chosen in turn
(`Ops.slotsM`), with the consumer at each complete table (`tabsM_out`). -/
def Ops.tabsM (o : Ops E V m) {γ : Type} (rels : List R) (comps : List C)
    (U W : Finset Entity) (rv : R → U → Nat × List (Option U)) (cv : C → W → Nat × List Bool)
    (k : γ → Tabulated R C U W → m γ) (acc : γ) : m γ :=
  o.bind (o.call ⟨(rels.flatMap fun r => (finList U).map fun s => (rv r s).1).sum +
      (comps.flatMap fun c => (finList W).map fun s => (cv c s).1).sum, .ok ()⟩) fun _ =>
    o.slotsM none (fun p : R × U => (rv p.1 p.2).2)
      (fun acc g => o.slotsM false (fun p : C × W => (cv p.1 p.2).2)
        (fun acc h => k acc ⟨fun r s => g (r, s), fun c s => h (c, s)⟩)
        (comps.flatMap fun c => (finList W).map fun s => (c, s)) id acc)
      (rels.flatMap fun r => (finList U).map fun s => (r, s)) id acc

/-- The tuples of `tuplesOf css` generated one coordinate at a time: one
charged loop iteration (`Ops.foldM`) before each choice from the next
coordinate's list, so a tuple that is later rejected or cut off is charged,
and at each complete tuple the consumer `k` receives `pre` extended by the
choices (`tuplesM_out`). -/
def Ops.tuplesM (o : Ops E V m) {β γ : Type} (k : γ → List β → m γ) :
    List (List β) → List β → γ → m γ
  | [], pre, acc => k acc pre
  | cs :: css, pre, acc =>
      o.foldM (fun acc b => Ops.tuplesM o k css (pre ++ [b]) acc) cs acc

/-- C-D3.9's input labels generated one charged choice at a time: one charged
iteration (`Ops.foldM`) per affordance of `affs` and one unit for its mode
test (`admitted`), then for an admitted affordance its input tuples built
position by position over the choices of each declared input
(`Ops.tuplesM`), with the consumer `leaf` at each complete label
(`labelsM_out`). -/
def Ops.labelsM (o : Ops E V m) {γ : Type} (affs : List A) (admitted : A → Bool)
    (choices : A → List (List (PlanArgument Prm))) (leaf : γ → PlannedAction A Prm → m γ)
    (acc : γ) : m γ :=
  o.foldM (fun acc a =>
    o.bind (o.call (Call.unit (admitted a))) fun ok =>
      if ok = true then o.tuplesM (fun acc args => leaf acc ⟨a, args⟩) (choices a) [] acc
      else o.ret acc) affs acc

/-- A table: charge its validation, which is the death closure's worklist
(`closureWork`), each repair operation and each identity a Reparent walk
visits (`repairWork`), and then its checks with their reads and scans up to
the first failure (`validTabChecks`), then charge one unit for its
projection, which reuses that closure and repair, and emit it when it
validates. The validation is errorless, so its one call meters as those
operations charged one at a time (`meterOps_call_add`, `closureWL_atomic`,
`repairTarget_atomic`, `allC_atomic`, `anyC_atomic`). -/
def tabStep (o : Ops E V m) (es : List (ResolvedEffect R C Prm))
    (act : PlannedAction A Prm) (β : Prm → Entity) (F' : Entity)
    (acc : List (SuccTuple R C Prm A))
    (t : Tabulated R C (Uset O (traceBOf es β)) (Vset O (traceBOf es β) es)) :
    m (List (SuccTuple R C Prm A)) :=
  o.bind (o.call ⟨closureWork idComp ord.rels mt es O (traceBOf es β) (Tabulated.ofTab _ _ t) +
      repairWork idComp ord.rels controls focus es mt O (traceBOf es β)
        (Tabulated.ofTab _ _ t) +
      (allC (validTabChecks idComp alias_of ord.rels ord.comps controls focus cont mark es mt O
        (traceBOf es β) β (Tabulated.ofTab _ _ t))).1,
      .ok (decide (validTab idComp alias_of controls focus cont mark es mt O
        (traceBOf es β) β (Tabulated.ofTab _ _ t)))⟩) fun ok =>
    if ok = true then
      o.bind (o.call (Call.unit (es, act, β, projC idComp alias_of controls focus es mt O
          (traceBOf es β) (Tabulated.ofTab _ _ t), F'))) fun y =>
        o.ret (acc ++ [y])
    else o.ret acc

/-- The binding and certificate test of a result binding with its D4.5 work,
in test order up to the first failure: one unit for the frontier's range; one
per live identity compared with the frontier and per member of `B` tested
fresh; one per effect scanned to collect the `Create` values that form `B`;
one per pair of effects tested for injectivity (`createPair`); and one per
member of `B` tested against the issued range. Each step is decided by the
piece of `NominalInputs` or of the certificate at that instance. -/
def certChecks (es : List (ResolvedEffect R C Prm)) (β : Prm → Entity) (F' : Entity) :
    List (Nat × Bool) :=
  (1, decide (1 ≤ F ∧ F ≤ maxIdentity)) ::
    (O.live.sort (· ≤ ·)).map (fun e => (1, decide (e < F))) ++
    ((traceBOf es β).sort (· ≤ ·)).map (fun b => (1, decide (F ≤ b ∧ b ≤ maxIdentity))) ++
    [(es.length, decide (traceBOf es β = (createVals es β).toFinset))] ++
    es.flatMap (fun ef => es.map fun ef' => (1, createPair β ef ef')) ++
    ((traceBOf es β).sort (· ≤ ·)).map (fun b => (1, decide (b ∈ Issued F F')))

/-- A result binding: charge its binding and certificate test at its counted
work (`certChecks`), then generate its tables slot by slot (`Ops.tabsM`) over
the slot values and work of `relValsC` and `compValsC`. -/
def betaStep (o : Ops E V m) (act : PlannedAction A Prm) (vs : List Entity)
    (F' : Entity) (acc : List (SuccTuple R C Prm A)) (β : Prm → Entity) :
    m (List (SuccTuple R C Prm A)) :=
  o.bind (o.call ⟨(allC (certChecks O F (reg.effects act.affordance β vs) β F')).1,
      .ok (decide (NominalInputs (reg.effects act.affordance β vs) O
          (traceBOf (reg.effects act.affordance β vs) β) β F ∧
        traceBOf (reg.effects act.affordance β vs) β ⊆ Issued F F'))⟩) fun ok =>
    if ok = true then
      o.tabsM ord.rels ord.comps
        (Uset O (traceBOf (reg.effects act.affordance β vs) β))
        (Vset O (traceBOf (reg.effects act.affordance β vs) β)
          (reg.effects act.affordance β vs))
        (relValsC alias_of (reg.effects act.affordance β vs) O
          (Uset O (traceBOf (reg.effects act.affordance β vs) β)))
        (fun c s => compValsC idComp alias_of ord.rels (reg.effects act.affordance β vs) O
          (Uset O (traceBOf (reg.effects act.affordance β vs) β)) c s)
        (tabStep ord idComp alias_of controls focus cont mark mt O o
          (reg.effects act.affordance β vs) act β F') acc
    else o.ret acc

/-- C-D3.9's gate at one label (`labelGate`): charge the mode test, the
resolution at one unit per input (`resolveWork`), and the applicability and
exclusion test at its counted work (`appC`), then run `choose` at the
resolved inputs. -/
def labelM (o : Ops E V m) {γ : Type} (choose : List Entity → γ → m γ) (acc : γ)
    (act : PlannedAction A Prm) : m γ :=
  o.bind (o.call (Call.unit (reg.modeAdmitted act.affordance))) fun ok =>
    if ok = true then
      o.bind (o.call ⟨resolveWork bnd act.inputs, .ok (resolveAction act bnd)⟩)
          fun r =>
        r.elim (o.ret acc) fun vs =>
          o.bind (o.call ⟨(appC reg O sc.actor act vs sc.X).1,
              .ok (decide (applicable reg O sc.actor act vs ∧
                ¬Excluded sc.X (act.affordance, sc.actor, vs)))⟩) fun ok' =>
            if ok' = true then choose vs acc else o.ret acc
    else o.ret acc

/-- C-D3.9's frontier choices `F..M` (`frontiers`), each followed by the
result bindings of `sig` (`Ops.betaM`), with the consumer `k F'` at each
binding. -/
def Ops.frontierBetaM (o : Ops E V m) {γ : Type} (sig : List Prm)
    (k : Entity → γ → (Prm → Entity) → m γ) (acc : γ) : m γ :=
  o.foldM (fun acc F' => o.betaM sc sig (k F') acc) (frontiers F sc.M) acc

/-- C-D3.9 at one label: its gate (`labelM`), then every frontier choice and
result binding (`Ops.frontierBetaM`). Every loop iteration and every
coordinate choice of a binding or table is charged by `Ops.foldM` before it
is made, so no candidate is built or rejected without a charge. -/
def enumLabel (o : Ops E V m) (acc : List (SuccTuple R C Prm A))
    (act : PlannedAction A Prm) : m (List (SuccTuple R C Prm A)) :=
  labelM reg sc O bnd o (fun vs acc =>
    o.frontierBetaM sc F (reg.resultSig act.affordance)
      (betaStep reg ord idComp alias_of controls focus cont mark mt O F o act vs) acc) acc act

/-- C-D3.9 at one state: every label in the order's label order. -/
def enumSucc (o : Ops E V m) : m (List (SuccTuple R C Prm A)) :=
  o.foldM (enumLabel reg sc ord idComp alias_of controls focus cont mark mt O F bnd o) ord.acts []

/-! ### The uncut run emits the lists -/

theorem out_bind_unit {α β : Type} (a : α) (f : α → Run E V β) :
    ((runOps : Ops E V (Run E V)).bind (runOps.call (Call.unit a)) f).out = (f a).out :=
  rfl

theorem out_bind_ok {α β : Type} (w : Nat) (a : α) (f : α → Run E V β) :
    ((runOps : Ops E V (Run E V)).bind (runOps.call ⟨w, .ok a⟩) f).out = (f a).out :=
  rfl

theorem foldM_out_append {α β : Type} (f : List β → α → Run E V (List β))
    (h : α → List β) (hf : ∀ acc a, (f acc a).out = .ok (acc ++ h a)) :
    ∀ (l : List α) (acc : List β),
      ((runOps : Ops E V (Run E V)).foldM f l acc).out = .ok (acc ++ l.flatMap h)
  | [], acc => by simp [Ops.foldM, runOps]
  | a :: as, acc => by
      rw [Ops.foldM, runOps_bind, runOps_call, runBind_call_ok (c := Call.tick) rfl]
      show (runBind (f acc a) fun b' => runOps.foldM f as b').out = _
      rw [runBind_of_ok (hf acc a), foldM_out_append f h hf as, List.flatMap_cons,
        List.append_assoc]

/-- The generator emits what its consumer emits at each function of
`funsOn`, in `funsOn`'s order. -/
theorem funsM_out {α β γ : Type} [DecidableEq α] (d : β) (cod : List β)
    (k : List γ → (α → β) → Run E V (List γ)) (h : (α → β) → List γ)
    (hk : ∀ acc f, (k acc f).out = .ok (acc ++ h f)) :
    ∀ (dom : List α) (pre : (α → β) → α → β) (acc : List γ),
      ((runOps : Ops E V (Run E V)).funsM d cod k dom pre acc).out =
        .ok (acc ++ (funsOn d cod dom).flatMap fun f => h (pre f))
  | [], pre, acc => by simp [Ops.funsM, funsOn, hk]
  | a :: as, pre, acc => by
      rw [Ops.funsM, foldM_out_append _ _ (fun acc b => funsM_out d cod k h hk as _ acc),
        funsOn, List.flatMap_assoc]
      simp [List.flatMap_map]

omit [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq C] [DecidableEq A] in
/-- C-D3.9: the result-binding generator emits what its consumer emits at
each binding of `betaList`, in order. -/
theorem betaM_out {γ : Type} (sig : List Prm)
    (k : List γ → (Prm → Entity) → Run E V (List γ)) (h : (Prm → Entity) → List γ) (hk : ∀ acc β, (k acc β).out = .ok (acc ++ h β))
    (acc : List γ) :
    ((runOps : Ops E V (Run E V)).betaM sc sig k acc).out =
      .ok (acc ++ (betaList sc sig).flatMap h) :=
  funsM_out _ _ k h hk sig id acc

/-- The tuple generator emits what its consumer emits at each tuple of
`tuplesOf`, in `tuplesOf`'s order. -/
theorem tuplesM_out {β γ : Type} (k : List γ → List β → Run E V (List γ)) (h : List β → List γ)
    (hk : ∀ acc t, (k acc t).out = .ok (acc ++ h t)) :
    ∀ (css : List (List β)) (pre : List β) (acc : List γ),
      ((runOps : Ops E V (Run E V)).tuplesM k css pre acc).out =
        .ok (acc ++ (tuplesOf css).flatMap fun t => h (pre ++ t))
  | [], pre, acc => by simp [Ops.tuplesM, tuplesOf, hk]
  | cs :: css, pre, acc => by
      rw [Ops.tuplesM, foldM_out_append _ _ (fun acc b => tuplesM_out k h hk css (pre ++ [b]) acc),
        tuplesOf, List.flatMap_assoc]
      simp [List.flatMap_map]

omit [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq C] [DecidableEq Prm]
  [DecidableEq A] in
/-- C-D3.9: the label generator emits what its leaf emits at each input
tuple of each admitted affordance, in order. -/
theorem labelsM_out {γ : Type} (affs : List A) (admitted : A → Bool)
    (choices : A → List (List (PlanArgument Prm)))
    (leaf : List γ → PlannedAction A Prm → Run E V (List γ)) (h : PlannedAction A Prm → List γ)
    (hk : ∀ acc a, (leaf acc a).out = .ok (acc ++ h a)) (acc : List γ) :
    ((runOps : Ops E V (Run E V)).labelsM affs admitted choices leaf acc).out =
      .ok (acc ++ affs.flatMap fun a =>
        if admitted a = true then (tuplesOf (choices a)).flatMap fun args => h ⟨a, args⟩
        else []) := by
  refine foldM_out_append _ _ (fun acc a => ?_) affs acc
  show (if admitted a = true then
      (runOps : Ops E V (Run E V)).tuplesM (fun acc args => leaf acc ⟨a, args⟩) (choices a) [] acc
    else (runOps : Ops E V (Run E V)).ret acc).out = _
  cases admitted a
  · simp [runOps]
  · simpa using tuplesM_out _ _ (fun acc args => hk acc ⟨a, args⟩) (choices a) [] acc

/-- A slot's choice emits what its consumer emits at each of its values, in
order. -/
theorem choiceM_out {β γ : Type} (f : List γ → β → Run E V (List γ)) (h : β → List γ)
    (hf : ∀ acc b, (f acc b).out = .ok (acc ++ h b)) :
    ∀ (bs : List β) (acc : List γ),
      ((runOps : Ops E V (Run E V)).choiceM f bs acc).out = .ok (acc ++ bs.flatMap h)
  | [], acc => by simp [Ops.choiceM, runOps]
  | [b], acc => by simp [Ops.choiceM, hf]
  | b :: b' :: bs, acc => foldM_out_append f h hf _ acc

/-- The generator emits what its consumer emits at each function of
`slotFuns`, in `slotFuns`'s order. -/
theorem slotsM_out {α β γ : Type} [DecidableEq α] (d : β) (vals : α → List β)
    (k : List γ → (α → β) → Run E V (List γ)) (h : (α → β) → List γ)
    (hk : ∀ acc f, (k acc f).out = .ok (acc ++ h f)) :
    ∀ (dom : List α) (pre : (α → β) → α → β) (acc : List γ),
      ((runOps : Ops E V (Run E V)).slotsM d vals k dom pre acc).out =
        .ok (acc ++ (slotFuns d vals dom).flatMap fun f => h (pre f))
  | [], pre, acc => by simp [Ops.slotsM, slotFuns, hk]
  | a :: as, pre, acc => by
      rw [Ops.slotsM, choiceM_out _ _ (fun acc b => slotsM_out d vals k h hk as _ acc),
        slotFuns, List.flatMap_assoc]
      simp [List.flatMap_map]

omit [Fintype R] [Fintype C] in
/-- C-D3.9: the table generator emits what its consumer emits at each table
of `tabsGen` over the slot values of `rv` and `cv`, in order. -/
theorem tabsM_out {γ : Type} (rels : List R) (comps : List C) (U W : Finset Entity)
    (rv : R → U → Nat × List (Option U)) (cv : C → W → Nat × List Bool)
    (k : List γ → Tabulated R C U W → Run E V (List γ)) (h : Tabulated R C U W → List γ)
    (hk : ∀ acc t, (k acc t).out = .ok (acc ++ h t)) (acc : List γ) :
    ((runOps : Ops E V (Run E V)).tabsM rels comps U W rv cv k acc).out =
      .ok (acc ++ (tabsGen rels comps U W (fun r s => (rv r s).2)
        (fun c s => (cv c s).2)).flatMap h) := by
  rw [Ops.tabsM, out_bind_ok, slotsM_out _ _ _
      (fun g => (slotFuns false (fun p : C × W => (cv p.1 p.2).2)
        (comps.flatMap fun c => (finList W).map fun s => (c, s))).flatMap fun f =>
          h ⟨fun r s => g (r, s), fun c s => f (c, s)⟩)
      (fun acc g => slotsM_out _ _ _ (fun f => h ⟨fun r s => g (r, s), fun c s => f (c, s)⟩)
        (fun acc f => hk acc _) _ id acc),
    tabsGen, List.flatMap_assoc]
  simp [List.flatMap_map]

omit [DecidableEq Prm] [DecidableEq A] in
theorem tabStep_out (es : List (ResolvedEffect R C Prm)) (act : PlannedAction A Prm)
    (β : Prm → Entity) (F' : Entity) (acc : List (SuccTuple R C Prm A))
    (t : Tabulated R C (Uset O (traceBOf es β)) (Vset O (traceBOf es β) es)) :
    (tabStep ord idComp alias_of controls focus cont mark mt O (runOps : Ops E V (Run E V)) es act β
      F' acc t).out =
      .ok (acc ++ tabOut idComp alias_of controls focus cont mark mt O es act β F' t) := by
  unfold tabStep tabOut
  rw [out_bind_ok]
  by_cases hv : validTab idComp alias_of controls focus cont mark es mt O (traceBOf es β) β
      (Tabulated.ofTab _ _ t)
  · rw [ite_eq_left (decide_eq_true hv), ite_eq_left hv, out_bind_unit]
    rfl
  · rw [ite_eq_right (by simpa using hv), ite_eq_right hv, List.append_nil]
    rfl

omit [DecidableEq A] in
theorem betaStep_out (act : PlannedAction A Prm) (vs : List Entity) (F' : Entity)
    (acc : List (SuccTuple R C Prm A)) (β : Prm → Entity) :
    (betaStep reg ord idComp alias_of controls focus cont mark mt O F
      (runOps : Ops E V (Run E V)) act vs F' acc β).out =
      .ok (acc ++
        betaOut reg ord idComp alias_of controls focus cont mark mt O F act vs F' β) := by
  unfold betaStep betaOut
  rw [out_bind_ok]
  by_cases hv : NominalInputs (reg.effects act.affordance β vs) O
        (traceBOf (reg.effects act.affordance β vs) β) β F ∧
      traceBOf (reg.effects act.affordance β vs) β ⊆ Issued F F'
  · rw [ite_eq_left (decide_eq_true hv), ite_eq_left hv]
    exact tabsM_out _ _ _ _ _ _ _ _
      (tabStep_out ord idComp alias_of controls focus cont mark mt O _ act β F') acc
  · rw [ite_eq_right (by simpa using hv), ite_eq_right hv, List.append_nil]
    rfl

omit [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq C] [DecidableEq Prm] in
/-- C-D3.9: the label gate emits what `choose` emits at the resolved inputs
when the label passes the gate, and nothing otherwise. -/
theorem labelM_out {γ : Type} (choose : List Entity → List γ → Run E V (List γ))
    (inner : List Entity → List γ) (hk : ∀ vs acc, (choose vs acc).out = .ok (acc ++ inner vs))
    (acc : List γ) (act : PlannedAction A Prm) :
    (labelM reg sc O bnd (runOps : Ops E V (Run E V)) choose acc act).out =
      .ok (acc ++ labelGate reg sc O bnd act inner) := by
  unfold labelM labelGate
  rw [out_bind_unit]
  cases hm : reg.modeAdmitted act.affordance
  · rw [ite_eq_right (by simp), ite_eq_right (by simp), List.append_nil]
    rfl
  · rw [ite_eq_left rfl, ite_eq_left rfl, out_bind_ok]
    cases resolveAction act bnd with
    | none => simp [Option.elim, runOps]
    | some vs =>
        simp only [Option.elim]
        rw [out_bind_ok]
        by_cases ha : applicable reg O sc.actor act vs ∧
            ¬Excluded sc.X (act.affordance, sc.actor, vs)
        · rw [ite_eq_left (decide_eq_true ha), ite_eq_left ha]
          exact hk vs acc
        · rw [ite_eq_right (by simpa using ha), ite_eq_right ha, List.append_nil]
          rfl

omit [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq C] [DecidableEq A] in
/-- C-D3.9: the frontier and binding generator emits what its consumer emits
at each frontier choice and each binding of `betaList`, in order. -/
theorem frontierBetaM_out {γ : Type} (sig : List Prm)
    (k : Entity → List γ → (Prm → Entity) → Run E V (List γ))
    (h : Entity → (Prm → Entity) → List γ) (hk : ∀ F' acc β, (k F' acc β).out = .ok (acc ++ h F' β))
    (acc : List γ) :
    ((runOps : Ops E V (Run E V)).frontierBetaM sc F sig k acc).out =
      .ok (acc ++ (frontiers F sc.M).flatMap fun F' => (betaList sc sig).flatMap (h F')) :=
  foldM_out_append _ _ (fun acc F' => betaM_out sc sig _ _ (hk F') acc) _ acc

theorem enumLabel_out (acc : List (SuccTuple R C Prm A)) (act : PlannedAction A Prm) :
    (enumLabel reg sc ord idComp alias_of controls focus cont mark mt O F bnd
      (runOps : Ops E V (Run E V)) acc act).out =
      .ok (acc ++ labelOut reg sc ord idComp alias_of controls focus cont mark mt O F bnd act) :=
  labelM_out reg sc O bnd _ _ (fun vs acc => frontierBetaM_out sc F _ _ _
    (betaStep_out reg ord idComp alias_of controls focus cont mark mt O F act vs) acc) acc act

theorem enumSucc_out :
    (enumSucc reg sc ord idComp alias_of controls focus cont mark mt O F bnd
      (runOps : Ops E V (Run E V))).out =
      .ok (succOut reg sc ord idComp alias_of controls focus cont mark mt O F bnd) := by
  unfold enumSucc succOut
  rw [foldM_out_append _ _
    (enumLabel_out reg sc ord idComp alias_of controls focus cont mark mt O F bnd), List.nil_append]

/-! ### The emitted lists are exactly the C-D3.9 successor set -/

/-- C-D3.9 at one label: for a label of the scope, the procedure's output is
exactly the label's part of the enumerated successor set. An emitted schema
is a participating one by `Scope.SchemasCover`: a binding is reached only at
inputs that are live in `O` and so lie below the tested frontier. -/
theorem mem_labelOut (hcov : ord.Covers sc) (hsc : sc.SchemasCover reg)
    {act : PlannedAction A Prm}
    (hact : act ∈ sc.acts) (y : SuccTuple R C Prm A) :
    y ∈ labelOut reg sc ord idComp alias_of controls focus cont mark mt O F bnd act ↔
      y ∈ succSetL reg sc idComp alias_of controls focus cont mark mt O F bnd ∧ y.2.1 = act := by
  obtain ⟨hr, hc, _⟩ := hcov
  constructor
  · intro hy
    unfold labelOut labelGate at hy
    split_ifs at hy with hm
    swap
    · exact absurd hy (by simp)
    cases hres : resolveAction act bnd with
    | none => rw [hres] at hy; exact absurd hy (by simp)
    | some vs =>
        rw [hres] at hy
        simp only [Option.elim] at hy
        split_ifs at hy with happ
        swap
        · exact absurd hy (by simp)
        obtain ⟨F', hF', hy⟩ := List.mem_flatMap.mp hy
        obtain ⟨β, hβ, hy⟩ := List.mem_flatMap.mp hy
        unfold betaOut at hy
        split_ifs at hy with hb
        swap
        · exact absurd hy (by simp)
        obtain ⟨t, -, hy⟩ := List.mem_flatMap.mp hy
        unfold tabOut at hy
        split_ifs at hy with hv
        swap
        · exact absurd hy (by simp)
        rw [List.mem_singleton] at hy
        subst hy
        have hes : reg.effects act.affordance β vs ∈ sc.schemas :=
          hsc act hact hm bnd vs hres
            (fun v hv => ((hb.1.1.2.2 v (happ.1.2.1 v hv)).le).trans hb.1.1.2.1)
            β ((mem_betaList β).mp hβ)
        refine ⟨⟨⟨⟨reg.effects act.affordance β vs, hes⟩, ⟨act, hact⟩,
          ⟨β, (mem_betaList β).mp hβ⟩, ⟨F', mem_frontiers.mp hF'⟩, t⟩,
          ⟨⟨vs, hres, rfl, happ.1, happ.2⟩, hm, hb.1, hb.2,
            (validTab_iff idComp alias_of controls focus cont mark _ mt O _ β t).mp hv⟩, rfl⟩, rfl⟩
  · rintro ⟨⟨c, hem, rfl⟩, hact⟩
    rcases c with ⟨⟨es, _⟩, ⟨act', hact'⟩, b, ⟨F', hF'⟩, t⟩
    change act' = act at hact
    subst hact
    obtain ⟨⟨vs, hres, hesEq, happ, hex⟩, hm, hin, hB, hv⟩ := hem
    obtain ⟨β, hβ⟩ := b
    dsimp only at hesEq hres happ hex hm hin hB hv
    subst hesEq
    unfold labelOut labelGate
    rw [ite_eq_left hm, hres]
    simp only [Option.elim]
    rw [ite_eq_left ⟨happ, hex⟩]
    refine List.mem_flatMap.mpr ⟨F', mem_frontiers.mpr hF', List.mem_flatMap.mpr
      ⟨β, (mem_betaList β).mpr hβ, ?_⟩⟩
    unfold betaOut
    rw [ite_eq_left ⟨hin, hB⟩]
    have hv' := validTab_normalize idComp alias_of controls focus cont mark mt _ O _ β t
      ((validTab_iff idComp alias_of controls focus cont mark _ mt O _ β t).mpr hv)
    refine List.mem_flatMap.mpr ⟨_, ((mem_openTabs_valid idComp alias_of controls focus cont mark
      mt hr hc _ O _ β _).mpr ⟨mem_tabsOn hr hc _, hv', normalize_normal idComp alias_of _⟩).1, ?_⟩
    unfold tabOut
    rw [ite_eq_left hv', projC_normalize]
    exact List.mem_singleton_self _

/-- C-D3.9 and C-T3.5 (termination and exactness): the procedure's output,
as a set, is the enumerated successor set. Termination is the totality of
`enumSucc`, a structural fold over finite lists. -/
theorem mem_succOut (hcov : ord.Covers sc) (hsc : sc.SchemasCover reg)
    (y : SuccTuple R C Prm A) :
    y ∈ succOut reg sc ord idComp alias_of controls focus cont mark mt O F bnd ↔
      y ∈ succSetL reg sc idComp alias_of controls focus cont mark mt O F bnd := by
  unfold succOut
  rw [List.mem_flatMap]
  constructor
  · rintro ⟨act, hact, hy⟩
    exact ((mem_labelOut reg sc ord idComp alias_of controls focus cont mark mt O F bnd hcov hsc
      ((hcov.2.2 act).mp hact) y).mp hy).1
  · rintro ⟨c, hc, rfl⟩
    exact ⟨c.2.1.1, (hcov.2.2 _).mpr c.2.1.2,
      (mem_labelOut reg sc ord idComp alias_of controls focus cont mark mt O F bnd hcov hsc
        c.2.1.2 _).mpr
        ⟨⟨c, hc, rfl⟩, rfl⟩⟩

/-! ### The meter (D4.5) -/

theorem meterOf_optionElim {α β : Type} (r : Option α) (p : Run E V β)
    (q : α → Run E V β) :
    meterOf (r.elim p q) = r.elim (meterOf p) fun a => meterOf (q a) := by
  cases r <;> rfl

theorem meterOf_funsM {α β γ : Type} [DecidableEq α] (d : β) (cod : List β)
    (k : γ → (α → β) → Run E V γ) :
    ∀ (dom : List α) (pre : (α → β) → α → β) (acc : γ),
      meterOf ((runOps : Ops E V (Run E V)).funsM d cod k dom pre acc) =
        (meterOps : Ops E V (Meter E)).funsM d cod (fun acc f => meterOf (k acc f)) dom pre acc
  | [], _, _ => rfl
  | a :: as, pre, acc => by
      simp only [Ops.funsM, meterOf_foldM, meterOf_funsM d cod k as]

theorem meterOf_choiceM {β γ : Type} (f : γ → β → Run E V γ) :
    ∀ (bs : List β) (acc : γ),
      meterOf ((runOps : Ops E V (Run E V)).choiceM f bs acc) =
        (meterOps : Ops E V (Meter E)).choiceM (fun acc b => meterOf (f acc b)) bs acc
  | [], acc => meterOf_ret acc
  | [_], _ => rfl
  | _ :: _ :: _, _ => meterOf_foldM f _ _

theorem meterOf_slotsM {α β γ : Type} [DecidableEq α] (d : β) (vals : α → List β)
    (k : γ → (α → β) → Run E V γ) :
    ∀ (dom : List α) (pre : (α → β) → α → β) (acc : γ),
      meterOf ((runOps : Ops E V (Run E V)).slotsM d vals k dom pre acc) =
        (meterOps : Ops E V (Meter E)).slotsM d vals (fun acc f => meterOf (k acc f)) dom pre acc
  | [], _, _ => rfl
  | a :: as, pre, acc => by
      simp only [Ops.slotsM, meterOf_choiceM, meterOf_slotsM d vals k as]

theorem meterOf_tuplesM {β γ : Type} (k : γ → List β → Run E V γ) :
    ∀ (css : List (List β)) (pre : List β) (acc : γ),
      meterOf ((runOps : Ops E V (Run E V)).tuplesM k css pre acc) =
        (meterOps : Ops E V (Meter E)).tuplesM (fun acc t => meterOf (k acc t)) css pre acc
  | [], _, _ => rfl
  | cs :: css, pre, acc => by
      simp only [Ops.tuplesM, meterOf_foldM, meterOf_tuplesM k css]

omit [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq C] [DecidableEq Prm]
  [DecidableEq A] in
theorem meterOf_labelsM {γ : Type} (affs : List A) (admitted : A → Bool)
    (choices : A → List (List (PlanArgument Prm))) (leaf : γ → PlannedAction A Prm → Run E V γ)
    (acc : γ) :
    meterOf ((runOps : Ops E V (Run E V)).labelsM affs admitted choices leaf acc) =
      (meterOps : Ops E V (Meter E)).labelsM affs admitted choices
        (fun acc a => meterOf (leaf acc a)) acc := by
  simp only [Ops.labelsM, meterOf_foldM, meterOf_bind, meterOf_call, meterOf_ite, meterOf_ret,
    meterOf_tuplesM]

omit [DecidableEq Prm] [DecidableEq A] in
theorem meterOf_tabStep (es : List (ResolvedEffect R C Prm)) (act : PlannedAction A Prm)
    (β : Prm → Entity) (F' : Entity) (acc : List (SuccTuple R C Prm A))
    (t : Tabulated R C (Uset O (traceBOf es β)) (Vset O (traceBOf es β) es)) :
    meterOf (tabStep ord idComp alias_of controls focus cont mark mt O (runOps : Ops E V (Run E V))
      es act β F' acc t) =
      tabStep ord idComp alias_of controls focus cont mark mt O (meterOps : Ops E V (Meter E))
        es act β F' acc t := by
  simp only [tabStep, meterOf_bind, meterOf_call, meterOf_ite, meterOf_ret]

omit [DecidableEq A] in
theorem meterOf_betaStep (act : PlannedAction A Prm) (vs : List Entity) (F' : Entity)
    (acc : List (SuccTuple R C Prm A)) (β : Prm → Entity) :
    meterOf (betaStep reg ord idComp alias_of controls focus cont mark mt O F
      (runOps : Ops E V (Run E V)) act vs F' acc β) =
      betaStep reg ord idComp alias_of controls focus cont mark mt O F
        (meterOps : Ops E V (Meter E)) act vs F' acc β := by
  simp only [betaStep, Ops.tabsM, meterOf_bind, meterOf_call, meterOf_ite, meterOf_ret,
    meterOf_slotsM, meterOf_tabStep]

omit [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq C] [DecidableEq Prm] in
theorem meterOf_labelM {γ : Type} (choose : List Entity → γ → Run E V γ) (acc : γ)
    (act : PlannedAction A Prm) :
    meterOf (labelM reg sc O bnd (runOps : Ops E V (Run E V)) choose acc act) =
      labelM reg sc O bnd (meterOps : Ops E V (Meter E)) (fun vs acc => meterOf (choose vs acc))
        acc act := by
  simp only [labelM, meterOf_bind, meterOf_call, meterOf_ite, meterOf_ret, meterOf_optionElim]

omit [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq C] [DecidableEq A] in
theorem meterOf_frontierBetaM {γ : Type} (sig : List Prm)
    (k : Entity → γ → (Prm → Entity) → Run E V γ) (acc : γ) :
    meterOf ((runOps : Ops E V (Run E V)).frontierBetaM sc F sig k acc) =
      (meterOps : Ops E V (Meter E)).frontierBetaM sc F sig
        (fun F' acc β => meterOf (k F' acc β)) acc := by
  simp only [Ops.frontierBetaM, Ops.betaM, meterOf_foldM, meterOf_funsM]

theorem meterOf_enumLabel (acc : List (SuccTuple R C Prm A)) (act : PlannedAction A Prm) :
    meterOf (enumLabel reg sc ord idComp alias_of controls focus cont mark mt O F bnd
      (runOps : Ops E V (Run E V)) acc act) =
      enumLabel reg sc ord idComp alias_of controls focus cont mark mt O F bnd
        (meterOps : Ops E V (Meter E)) acc act := by
  simp only [enumLabel, meterOf_labelM, meterOf_frontierBetaM, meterOf_betaStep]

theorem meterOf_enumSucc :
    meterOf (enumSucc reg sc ord idComp alias_of controls focus cont mark mt O F bnd
      (runOps : Ops E V (Run E V))) =
      enumSucc reg sc ord idComp alias_of controls focus cont mark mt O F bnd
        (meterOps : Ops E V (Meter E)) := by
  simp only [enumSucc, meterOf_foldM, meterOf_enumLabel]

/-- D4.5 (atomic call): one call that charges the procedure's counted work
and then yields its outcome meters exactly as the procedure charging each
operation in turn. A budget below the count is exhausted, and a budget at or
above it gives the run's outcome, error or list. -/
theorem enumLabel_atomic (acc : List (SuccTuple R C Prm A)) (act : PlannedAction A Prm) :
    (meterOps : Ops E V (Meter E)).call
        ⟨(enumLabel reg sc ord idComp alias_of controls focus cont mark mt O F bnd
            (runOps : Ops E V (Run E V)) acc act).work,
          (enumLabel reg sc ord idComp alias_of controls focus cont mark mt O F bnd
            (runOps : Ops E V (Run E V)) acc act).out⟩ =
      enumLabel reg sc ord idComp alias_of controls focus cont mark mt O F bnd
        (meterOps : Ops E V (Meter E)) acc act := by
  rw [meterOps_call_run, meterOf_enumLabel]

end Procedure

/-! ## Stepwise charging of walks and scans (D4.5)

`tabStep` charges a table's validation as one call whose work sums counted
walks and scans. Each counted walk or scan is also a procedure that charges
each step before it runs, and the one call charging its count meters exactly
as that procedure at every budget, so a budget that runs out partway through
the walk or scan is exhausted (`allC_atomic`, `anyC_atomic`,
`repairTarget_atomic`, `closureWL_atomic`). With `meterOps_call_add`, the one validation call
meters as its parts charged in sequence. -/

section Stepwise

variable {E V : Type} {m : Type → Type}

/-- Charged checks run one call at a time up to the first false one: each
check charges its work before its test (`allC_atomic`). -/
def Ops.allM (o : Ops E V m) : List (Nat × Bool) → m Bool
  | [] => o.ret true
  | s :: ss => o.bind (o.call ⟨s.1, .ok s.2⟩) fun b =>
      if b = true then o.allM ss else o.ret false

/-- Charged checks run one call at a time up to the first true one: each
check charges its work before its test (`anyC_atomic`). -/
def Ops.anyM (o : Ops E V m) : List (Nat × Bool) → m Bool
  | [] => o.ret false
  | s :: ss => o.bind (o.call ⟨s.1, .ok s.2⟩) fun b =>
      if b = true then o.ret true else o.anyM ss

theorem allM_run : ∀ l : List (Nat × Bool),
    (runOps : Ops E V (Run E V)).allM l = ⟨(allC l).1, [], .ok (allC l).2⟩
  | [] => rfl
  | ⟨w, false⟩ :: ss => by
      simp [Ops.allM, runOps_bind, runOps_call, runOps_ret, runBind, allC]
  | ⟨w, true⟩ :: ss => by
      simp [Ops.allM, runOps_bind, runOps_call, runBind, allC, allM_run ss]

theorem anyM_run : ∀ l : List (Nat × Bool),
    (runOps : Ops E V (Run E V)).anyM l = ⟨(anyC l).1, [], .ok (anyC l).2⟩
  | [] => rfl
  | ⟨w, true⟩ :: ss => by
      simp [Ops.anyM, runOps_bind, runOps_call, runOps_ret, runBind, anyC]
  | ⟨w, false⟩ :: ss => by
      simp [Ops.anyM, runOps_bind, runOps_call, runBind, anyC, anyM_run ss]

theorem meterOf_allM : ∀ l : List (Nat × Bool),
    meterOf ((runOps : Ops E V (Run E V)).allM l) = (meterOps : Ops E V (Meter E)).allM l
  | [] => meterOf_ret true
  | s :: ss => by
      simp only [Ops.allM, meterOf_bind, meterOf_call, meterOf_ite, meterOf_ret,
        meterOf_allM ss]

theorem meterOf_anyM : ∀ l : List (Nat × Bool),
    meterOf ((runOps : Ops E V (Run E V)).anyM l) = (meterOps : Ops E V (Meter E)).anyM l
  | [] => meterOf_ret false
  | s :: ss => by
      simp only [Ops.anyM, meterOf_bind, meterOf_call, meterOf_ite, meterOf_ret,
        meterOf_anyM ss]

/-- D4.5 at a scan up to the first failure: one call charging the counted
work meters exactly as the checks charged one at a time. -/
theorem allC_atomic (l : List (Nat × Bool)) :
    (meterOps : Ops E V (Meter E)).call ⟨(allC l).1, .ok (allC l).2⟩ =
      (meterOps : Ops E V (Meter E)).allM l := by
  rw [← meterOf_allM, ← meterOps_call_run, allM_run]

/-- D4.5 at a scan up to the first success, such as a mention test
(`mentionsRelC`): one call charging the counted work meters exactly as the
effects inspected one at a time. -/
theorem anyC_atomic (l : List (Nat × Bool)) :
    (meterOps : Ops E V (Meter E)).call ⟨(anyC l).1, .ok (anyC l).2⟩ =
      (meterOps : Ops E V (Meter E)).anyM l := by
  rw [← meterOf_anyM, ← meterOps_call_run, anyM_run]

/-- The C-D2.8 Reparent walk charging each step before it runs: one unit for
each visited identity's membership test in `D`, and one for each read of `f`
at a dead identity (`reparentWalkM_run`). -/
def reparentWalkM (o : Ops E V m) (f : Entity → Option Entity) (D : Finset Entity) :
    Nat → Entity → m (Option Entity)
  | 0, _ => o.ret none
  | n + 1, t => o.bind (o.call ⟨1, .ok (decide (t ∈ D))⟩) fun dead =>
      if dead = true then
        o.bind (o.call ⟨1, .ok (f t)⟩) fun r => r.elim (o.ret none) (reparentWalkM o f D n)
      else o.ret (some t)

theorem reparentWalkM_run (f : Entity → Option Entity) (D : Finset Entity) :
    ∀ n t, reparentWalkM (runOps : Ops E V (Run E V)) f D n t =
      ⟨reparentWork f D n t, [], .ok (reparentWalk f D n t)⟩
  | 0, _ => rfl
  | n + 1, t => by
      rw [reparentWalk_succ]
      by_cases ht : t ∈ D
      · rcases hf : f t with _ | t'
        · simp [reparentWalkM, runOps_bind, runOps_call, runOps_ret, runBind,
            reparentWork, ht, hf]
        · simp [reparentWalkM, runOps_bind, runOps_call, runBind, reparentWork, ht, hf,
            reparentWalkM_run f D n t']
          omega
      · simp [reparentWalkM, runOps_bind, runOps_call, runOps_ret, runBind, reparentWork, ht]

theorem meterOf_reparentWalkM (f : Entity → Option Entity) (D : Finset Entity) :
    ∀ n t, meterOf (reparentWalkM (runOps : Ops E V (Run E V)) f D n t) =
      reparentWalkM (meterOps : Ops E V (Meter E)) f D n t
  | 0, _ => meterOf_ret none
  | n + 1, t => by
      simp only [reparentWalkM, meterOf_bind, meterOf_call, meterOf_ite, meterOf_ret,
        meterOf_optionElim, meterOf_reparentWalkM f D n]

variable {R : Type}

/-- The C-D2.8 repair of slot `(r, s)` charging each step before it runs: the
read of `P r s`, the survival test of a target, and the Reparent walk of a
dead target (`repairTargetM_run`). -/
def repairTargetM (o : Ops E V m) (mt : R → RelMeta) (P : R → Entity → Option Entity)
    (D L' : Finset Entity) (r : R) (s : Entity) : m (Option Entity) :=
  o.bind (o.call ⟨1, .ok (P r s)⟩) fun p => p.elim (o.ret none) fun t =>
    o.bind (o.call ⟨1, .ok (decide (t ∈ L'))⟩) fun live =>
      if live = true then o.ret (some t)
      else if decide (reparentRel mt r) = true then reparentWalkM o (P r) D (D.card + 1) t
      else o.ret none

theorem repairTargetM_run (mt : R → RelMeta) (P : R → Entity → Option Entity)
    (D L' : Finset Entity) (r : R) (s : Entity) :
    repairTargetM (runOps : Ops E V (Run E V)) mt P D L' r s =
      ⟨(repairTargetC mt P D L' r s).1, [], .ok (repairTargetC mt P D L' r s).2⟩ := by
  unfold repairTargetM repairTargetC repairTarget
  rcases hp : P r s with _ | t
  · rfl
  · by_cases hL : t ∈ L'
    · simp [runOps_bind, runOps_call, runOps_ret, runBind, hL]
    · by_cases hr : reparentRel mt r
      · simp [runOps_bind, runOps_call, runBind, hL, hr, reparentWalkM_run]
        omega
      · simp [runOps_bind, runOps_call, runOps_ret, runBind, hL, hr]

theorem meterOf_repairTargetM (mt : R → RelMeta) (P : R → Entity → Option Entity)
    (D L' : Finset Entity) (r : R) (s : Entity) :
    meterOf (repairTargetM (runOps : Ops E V (Run E V)) mt P D L' r s) =
      repairTargetM (meterOps : Ops E V (Meter E)) mt P D L' r s := by
  simp only [repairTargetM, meterOf_bind, meterOf_call, meterOf_ite, meterOf_ret,
    meterOf_optionElim, meterOf_reparentWalkM]

/-- D4.5 at a slot repair: one call charging the counted repair, Reparent
walk included, meters exactly as the repair charging each read, test, and
visited identity before it runs. A budget that covers the reads before the
walk and part of the walk is exhausted, whatever the rest of the walk would
read. -/
theorem repairTarget_atomic (mt : R → RelMeta) (P : R → Entity → Option Entity)
    (D L' : Finset Entity) (r : R) (s : Entity) :
    (meterOps : Ops E V (Meter E)).call
        ⟨(repairTargetC mt P D L' r s).1, .ok (repairTargetC mt P D L' r s).2⟩ =
      repairTargetM (meterOps : Ops E V (Meter E)) mt P D L' r s := by
  rw [← meterOf_repairTargetM, ← meterOps_call_run, repairTargetM_run]

/-- C-D2.7's predecessor scan charging each step before it runs: the read of
`P s` for each identity, the membership test of each predecessor, and the
push of each new one (`predScanM_run`). -/
def predScanM (o : Ops E V m) (P : Entity → Option Entity) (t : Entity) :
    List Entity → Finset Entity × List Entity → m (Finset Entity × List Entity)
  | [], st => o.ret st
  | s :: ss, st => o.bind (o.call ⟨1, .ok (decide (P s = some t))⟩) fun pred =>
      if pred = true then
        o.bind (o.call ⟨1, .ok (decide (s ∈ st.1))⟩) fun dead =>
          if dead = true then predScanM o P t ss st
          else o.bind (o.call Call.tick) fun _ => predScanM o P t ss (insert s st.1, s :: st.2)
      else predScanM o P t ss st

theorem predScanM_run (P : Entity → Option Entity) (t : Entity) :
    ∀ us st, predScanM (runOps : Ops E V (Run E V)) P t us st =
      ⟨predScanWork P t us st, [], .ok ((us.filter fun s => P s = some t).foldl pushNew st)⟩
  | [], _ => rfl
  | s :: ss, st => by
      by_cases hp : P s = some t
      · rw [List.filter_cons_of_pos (by simpa using hp), List.foldl_cons]
        by_cases hs : s ∈ st.1
        · simp [predScanM, runOps_bind, runOps_call, runBind, predScanWork, pushNew, hp, hs,
            predScanM_run P t ss]
          omega
        · simp [predScanM, runOps_bind, runOps_call, runBind, predScanWork, pushNew, hp, hs,
            Call.tick, predScanM_run P t ss]
          omega
      · rw [List.filter_cons_of_neg (by simpa using hp)]
        simp [predScanM, runOps_bind, runOps_call, runBind, predScanWork, hp,
          predScanM_run P t ss]

theorem meterOf_predScanM (P : Entity → Option Entity) (t : Entity) :
    ∀ us st, meterOf (predScanM (runOps : Ops E V (Run E V)) P t us st) =
      predScanM (meterOps : Ops E V (Meter E)) P t us st
  | [], st => meterOf_ret st
  | s :: ss, st => by
      simp only [predScanM, meterOf_bind, meterOf_call, meterOf_ite, meterOf_predScanM P t ss]

/-- The scan of one popped target charging each step before it runs: the
DespawnSources test of each relation, then the predecessor scan of each
DespawnSources relation (`relScanM_run`). -/
def relScanM (o : Ops E V m) (mt : R → RelMeta) (P : R → Entity → Option Entity)
    (us : List Entity) (t : Entity) :
    List R → Finset Entity × List Entity → m (Finset Entity × List Entity)
  | [], st => o.ret st
  | r :: rs, st =>
      o.bind (o.call ⟨1, .ok (decide ((mt r).cascade = Cascade.despawnSources))⟩) fun ds =>
        if ds = true then o.bind (predScanM o (P r) t us st) (relScanM o mt P us t rs)
        else relScanM o mt P us t rs st

theorem relScanM_run (mt : R → RelMeta) (P : R → Entity → Option Entity)
    (us : List Entity) (t : Entity) :
    ∀ rels st, relScanM (runOps : Ops E V (Run E V)) mt P us t rels st =
      ⟨relScanWork mt P us t rels st, [], .ok ((predCands rels mt P us t).foldl pushNew st)⟩
  | [], _ => rfl
  | r :: rs, st => by
      rw [predCands, List.flatMap_cons, List.foldl_append, ← predCands]
      by_cases hr : (mt r).cascade = Cascade.despawnSources
      · simp [relScanM, runOps_bind, runOps_call, runBind, relScanWork, hr, predScanM_run,
          relScanM_run mt P us t rs]
        omega
      · simp [relScanM, runOps_bind, runOps_call, runBind, relScanWork, hr,
          relScanM_run mt P us t rs]

theorem meterOf_relScanM (mt : R → RelMeta) (P : R → Entity → Option Entity)
    (us : List Entity) (t : Entity) :
    ∀ rels st, meterOf (relScanM (runOps : Ops E V (Run E V)) mt P us t rels st) =
      relScanM (meterOps : Ops E V (Meter E)) mt P us t rels st
  | [], st => meterOf_ret st
  | r :: rs, st => by
      simp only [relScanM, meterOf_bind, meterOf_call, meterOf_ite, meterOf_predScanM,
        meterOf_relScanM mt P us t rs]

/-- C-D2.7's worklist loop charging each pop before the scan of the popped
target (`closeLoopM_run`). -/
def closeLoopM (o : Ops E V m) (rels : List R) (mt : R → RelMeta)
    (P : R → Entity → Option Entity) (us : List Entity) :
    Nat → Finset Entity × List Entity → m (Finset Entity)
  | 0, st => o.ret st.1
  | _ + 1, (D, []) => o.ret D
  | n + 1, (D, t :: pend) => o.bind (o.call Call.tick) fun _ =>
      o.bind (relScanM o mt P us t rels (D, pend)) (closeLoopM o rels mt P us n)

theorem closeLoopM_run (rels : List R) (mt : R → RelMeta) (P : R → Entity → Option Entity)
    (us : List Entity) : ∀ n st, closeLoopM (runOps : Ops E V (Run E V)) rels mt P us n st =
      ⟨closeLoopWork rels mt P us n st, [], .ok (worklist (predCands rels mt P us) n st)⟩
  | 0, _ => rfl
  | _ + 1, (_, []) => rfl
  | n + 1, (D, t :: pend) => by
      simp [closeLoopM, runOps_bind, runOps_call, runBind, closeLoopWork, worklist, Call.tick,
        relScanM_run, closeLoopM_run rels mt P us n]
      omega

theorem meterOf_closeLoopM (rels : List R) (mt : R → RelMeta)
    (P : R → Entity → Option Entity) (us : List Entity) :
    ∀ n st, meterOf (closeLoopM (runOps : Ops E V (Run E V)) rels mt P us n st) =
      closeLoopM (meterOps : Ops E V (Meter E)) rels mt P us n st
  | 0, st => meterOf_ret st.1
  | _ + 1, (D, []) => meterOf_ret D
  | n + 1, (D, t :: pend) => by
      simp only [closeLoopM, meterOf_bind, meterOf_call, meterOf_relScanM,
        meterOf_closeLoopM rels mt P us n]

variable {C Prm : Type} [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq C]
  [DecidableEq Prm]

/-- The roots of C-D2.7 charging each step before it runs: one unit per
identity, its root scan one effect at a time (`Ops.anyM`), and the push of a
root (`rootsM_run`). -/
def rootsM (o : Ops E V m) (idComp : C) (es : List (ResolvedEffect R C Prm)) :
    List Entity → Finset Entity × List Entity → m (Finset Entity × List Entity)
  | [], st => o.ret st
  | s :: ss, st => o.bind (o.call Call.tick) fun _ =>
      o.bind (o.anyM (es.map fun ef => (1, namesRoot idComp s ef))) fun root =>
        if root = true then
          o.bind (o.call Call.tick) fun _ => rootsM o idComp es ss (insert s st.1, s :: st.2)
        else rootsM o idComp es ss st

omit [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq Prm] in
theorem rootsM_run (idComp : C) (es : List (ResolvedEffect R C Prm)) :
    ∀ (us : List Entity) (D : Finset Entity) (l : List Entity),
      rootsM (runOps : Ops E V (Run E V)) idComp es us (D, l) =
        ⟨rootsWork idComp es us, [],
          .ok (D ∪ (us.filter fun s => es.any (namesRoot idComp s)).toFinset,
            (us.filter fun s => es.any (namesRoot idComp s)).reverse ++ l)⟩
  | [], D, l => by simp [rootsM, rootsWork, runOps_ret]
  | s :: ss, D, l => by
      have ho : (anyC (es.map fun ef => (1, namesRoot idComp s ef))).2 =
          es.any (namesRoot idComp s) := by
        rw [anyC_snd, List.any_map]
        rfl
      have hw : (rootC idComp es s).1 = (anyC (es.map fun ef => (1, namesRoot idComp s ef))).1 :=
        rfl
      rw [List.filter_cons]
      by_cases hs : es.any (namesRoot idComp s) = true
      · have hr : (rootC idComp es s).2 = true := hs
        simp only [rootsM, runOps_bind, runOps_call, runBind, Call.tick, anyM_run, ho, hs,
          ite_true, rootsM_run idComp es ss, rootsWork, hr, hw, List.toFinset_cons,
          List.reverse_cons, List.append_assoc, List.cons_append, List.nil_append,
          Finset.union_insert, Finset.insert_union]
        congr 1
        omega
      · have hr : (rootC idComp es s).2 = false := Bool.eq_false_iff.mpr hs
        simp only [rootsM, runOps_bind, runOps_call, runBind, Call.tick, anyM_run, ho, hs,
          rootsM_run idComp es ss, rootsWork, hr, hw, Bool.false_eq_true, ↓reduceIte,
          List.nil_append]
        congr 1
        omega

omit [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq Prm] in
theorem meterOf_rootsM (idComp : C) (es : List (ResolvedEffect R C Prm)) :
    ∀ us st, meterOf (rootsM (runOps : Ops E V (Run E V)) idComp es us st) =
      rootsM (meterOps : Ops E V (Meter E)) idComp es us st
  | [], st => meterOf_ret st
  | s :: ss, st => by
      simp only [rootsM, meterOf_bind, meterOf_call, meterOf_ite, meterOf_anyM,
        meterOf_rootsM idComp es ss]

/-- C-D2.7's worklist charging each step before it runs: the roots, then the
loop with one pop per identity of `us` as fuel (`closureWLM_run`). -/
def closureWLM (o : Ops E V m) (idComp : C) (rels : List R) (mt : R → RelMeta)
    (es : List (ResolvedEffect R C Prm)) (us : List Entity) (P : R → Entity → Option Entity) :
    m (Finset Entity) :=
  o.bind (rootsM o idComp es us (∅, [])) (closeLoopM o rels mt P us us.length)

omit [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq Prm] in
theorem closureWLM_run (idComp : C) (rels : List R) (mt : R → RelMeta)
    (es : List (ResolvedEffect R C Prm)) (us : List Entity) (P : R → Entity → Option Entity) :
    closureWLM (runOps : Ops E V (Run E V)) idComp rels mt es us P =
      ⟨(closureWL idComp rels mt es us P).1, [], .ok (closureWL idComp rels mt es us P).2⟩ := by
  have hr : rootsM (runOps : Ops E V (Run E V)) idComp es us (∅, []) =
      ⟨rootsWork idComp es us, [], .ok (rootsOf idComp es us)⟩ := by
    rw [rootsM_run, Finset.empty_union, List.append_nil]
    rfl
  rw [closureWLM, runOps_bind, hr]
  simp [runBind, closeLoopM_run, closureWL]

omit [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq Prm] in
theorem meterOf_closureWLM (idComp : C) (rels : List R) (mt : R → RelMeta)
    (es : List (ResolvedEffect R C Prm)) (us : List Entity) (P : R → Entity → Option Entity) :
    meterOf (closureWLM (runOps : Ops E V (Run E V)) idComp rels mt es us P) =
      closureWLM (meterOps : Ops E V (Meter E)) idComp rels mt es us P := by
  simp only [closureWLM, meterOf_bind, meterOf_rootsM, meterOf_closeLoopM]

omit [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq Prm] in
/-- D4.5 at the death closure: one call charging the worklist's counted work
meters exactly as the worklist charging each pop, relation test, read,
membership test, and push before it runs. A budget that runs out partway
through the worklist is exhausted. -/
theorem closureWL_atomic (idComp : C) (rels : List R) (mt : R → RelMeta)
    (es : List (ResolvedEffect R C Prm)) (us : List Entity) (P : R → Entity → Option Entity) :
    (meterOps : Ops E V (Meter E)).call
        ⟨(closureWL idComp rels mt es us P).1, .ok (closureWL idComp rels mt es us P).2⟩ =
      closureWLM (meterOps : Ops E V (Meter E)) idComp rels mt es us P := by
  rw [← meterOf_closureWLM, ← meterOps_call_run, closureWLM_run]

end Stepwise

end L0

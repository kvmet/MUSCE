/-
  Layer 0 C-D3.9 enumeration procedure: the successor enumeration of
  `docs/proofs/affordance-planning/03-finite-representation.md` as a total
  function written against the D4.5 operations of `L0/Search.lean`, its exact
  correspondence with `succSetL` (C-T3.5 termination), and its meter.

  A disagreement between these definitions and the specification is a bug in
  this file; the specification is ground truth.

  - decidable tests: `NominalInputs.decidable`, `validTab` (`validTab_iff`)
  - the procedure: `enumLabel`, `enumSucc`, run by `runOps` to `labelOut`,
    `succOut` (`enumLabel_out`, `enumSucc_out`)
  - correspondence: `mem_labelOut`, `mem_succOut`
  - C-D2.5 at supplied bindings: `nominalStep` (`nominalStep_error`,
    `nominalStep_ok`, `nominalStep_nil`), reached only at certified bindings
    (`betaOut_nominalStep`)
  - the meter: `meterOf_enumLabel`, `enumLabel_atomic`; walks and scans
    charged per visited identity and inspected effect, the death closure as
    C-D2.7's worklist (`closureWork`, `closureWL_snd`, `repairWork`,
    `validTabChecks`, `certChecks`), and step by step (`allC_atomic`,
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
  [DecidableEq Prm]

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
work: one unit per effect inspected, stopping at the first that names the slot
(`mentionsRelC_snd`). -/
def mentionsRelC (es : List (ResolvedEffect R C Prm)) (r : R) (s : Entity) : Nat × Bool :=
  anyC (es.map fun ef => (1, mentionsRel alias_of r s ef))

omit [Fintype R] [Fintype C] [DecidableEq Prm] in
theorem mentionsRelC_snd (es : List (ResolvedEffect R C Prm)) (r : R) (s : Entity) :
    (mentionsRelC alias_of es r s).2 = es.any (mentionsRel alias_of r s) := by
  rw [mentionsRelC, anyC_snd, List.any_map]
  rfl

/-- A frame check's mention test of component slot `(c, s)` with its D4.5
work: one unit per effect inspected, stopping at the first that names the slot
(`mentionsCompC_snd`). -/
def mentionsCompC (es : List (ResolvedEffect R C Prm)) (c : C) (s : Entity) : Nat × Bool :=
  anyC (es.map fun ef => (1, mentionsComp c s ef))

omit [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq Prm] in
theorem mentionsCompC_snd (es : List (ResolvedEffect R C Prm)) (c : C) (s : Entity) :
    (mentionsCompC es c s).2 = es.any (mentionsComp c s) := by
  rw [mentionsCompC, anyC_snd, List.any_map]
  rfl

/-- The ordinary-component test of `c` with its D4.5 work: one unit for the
`Id` comparison, then one per relation of `rels` inspected for an alias of
`c`, stopping at the first failure (`ordinaryCompC_snd`). -/
def ordinaryCompC (rels : List R) (c : C) : Nat × Bool :=
  allC ((1, decide (c ≠ idComp)) :: rels.map fun r => (1, decide (alias_of r ≠ some c)))

omit [Fintype C] [DecidableEq R] [DecidableEq Prm] in
theorem ordinaryCompC_snd {rels : List R} (hr : ∀ r, r ∈ rels) (c : C) :
    (ordinaryCompC idComp alias_of rels c).2 = decide (ordinaryComp idComp alias_of c) := by
  rw [ordinaryCompC, allC_snd, Bool.eq_iff_iff, decide_eq_true_iff]
  simp only [List.all_cons, List.all_map, Bool.and_eq_true, decide_eq_true_eq,
    List.all_eq_true, Function.comp_apply, ordinaryComp]
  exact and_congr_right fun _ => ⟨fun h r => h r (hr r), fun h r _ => h r⟩

/-- A pin check with its D4.5 work: one read of the candidate for a relation
or other effect; for a component effect, one unit per relation of `rels`
inspected for an alias of `c` with its pin, stopping at the first failure,
then the ordinary-component test (`ordinaryCompC`) and, for an ordinary
component, one read (`pinC_snd`). -/
def pinC (rels : List R) (U : Finset Entity) (cand : Candidate R C) :
    ResolvedEffect R C Prm → Nat × Bool
  | .setComponent s c => allC (rels.map (fun r =>
        (1, decide (alias_of r = some c → ∃ t ∈ U, cand.relStar r s = some t))) ++
      [((ordinaryCompC idComp alias_of rels c).1 +
          (if (ordinaryCompC idComp alias_of rels c).2 then 1 else 0),
        decide (ordinaryComp idComp alias_of c → cand.compStar c s = true))])
  | .removeComponent s c => allC (rels.map (fun r =>
        (1, decide (alias_of r = some c → cand.relStar r s = none))) ++
      [((ordinaryCompC idComp alias_of rels c).1 +
          (if (ordinaryCompC idComp alias_of rels c).2 then 1 else 0),
        decide (ordinaryComp idComp alias_of c → cand.compStar c s = false))])
  | ef => (1, pinOkB idComp alias_of U cand ef)

omit [Fintype C] [DecidableEq R] [DecidableEq Prm] in
theorem pinC_snd {rels : List R} (hr : ∀ r, r ∈ rels) (U : Finset Entity)
    (cand : Candidate R C) (ef : ResolvedEffect R C Prm) :
    (pinC idComp alias_of rels U cand ef).2 = pinOkB idComp alias_of U cand ef := by
  cases ef with
  | setComponent s c =>
      rw [pinC, allC_snd, pinOkB, Bool.eq_iff_iff, decide_eq_true_iff]
      simp only [List.all_append, List.all_map, List.all_cons, List.all_nil,
        Bool.and_true, Bool.and_eq_true, List.all_eq_true, Function.comp_apply,
        decide_eq_true_eq]
      exact and_congr_left fun _ => ⟨fun h r => h r (hr r), fun h r _ => h r⟩
  | removeComponent s c =>
      rw [pinC, allC_snd, pinOkB, Bool.eq_iff_iff, decide_eq_true_iff]
      simp only [List.all_append, List.all_map, List.all_cons, List.all_nil,
        Bool.and_true, Bool.and_eq_true, List.all_eq_true, Function.comp_apply,
        decide_eq_true_eq]
      exact and_congr_left fun _ => ⟨fun h r => h r (hr r), fun h r _ => h r⟩
  | setRelation _ _ _ => rfl
  | clearRelation _ _ => rfl
  | setLocus _ _ => rfl
  | clearLocus _ => rfl
  | create _ => rfl
  | destroy _ => rfl

/-- `Candidate.WF` of a tabulated candidate read off the effect list and the
finite live set: every effect's pins, and the frame of every unmentioned
live slot. The range conditions hold of every table (`wfB_iff`). -/
abbrev wfB (es : List (ResolvedEffect R C Prm)) (O : Observation R C)
    (U : Finset Entity) (cand : Candidate R C) : Prop :=
  (∀ ef ∈ es, pinOkB idComp alias_of U cand ef = true) ∧
    (∀ s ∈ O.live, ∀ r, es.any (mentionsRel alias_of r s) = false →
      cand.relStar r s = O.relTarget r s) ∧
    (∀ s ∈ O.live, ∀ c, ordinaryComp idComp alias_of c →
      es.any (mentionsComp c s) = false → cand.compStar c s = O.componentRead c s)

omit [Fintype C] [DecidableEq Prm] in
theorem wfB_iff (es : List (ResolvedEffect R C Prm)) (O : Observation R C)
    (U V : Finset Entity) (t : Tabulated R C U V) :
    wfB idComp alias_of es O U (Tabulated.ofTab U V t) ↔
      (Tabulated.ofTab U V t).WF idComp alias_of es O U := by
  constructor
  · rintro ⟨hpin, hfr, hfc⟩
    refine ⟨fun r s hs => ?_, fun r s hs => ofTab_relStar_notin U V t r s hs,
      ?_, ?_, ?_, ?_, ?_, ?_,
      fun s hs r hn => hfr s hs r ((any_mentionsRel_false alias_of es r s).mpr hn),
      fun s hs c ho hn => hfc s hs c ho ((any_mentionsComp_false es c s).mpr hn)⟩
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
      fun s hs c ho h => hw.frameComp s hs c ho ((any_mentionsComp_false es c s).mp h)⟩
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
    ∀ n e, O.ancestor n e = nth O.containerOf n e
  | 0, _ => rfl
  | n + 1, e => by
      rw [Observation.ancestor_succ_eq, nth_succ, ancestor_eq_nth O n e]

omit [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq C] in
/-- C-D2.3's `Area` as an ancestor chain: `x` is in `Area(O, e)` exactly when
`e` is an ancestor of `x` and every ancestor of `x` up to `e`, `e` included
when it is a strict ancestor, is unmarked. -/
theorem inArea_iff_chain (O : Observation R C) (e x : Entity) :
    InArea O e x ↔ ∃ n, O.ancestor n x = some e ∧
      ∀ k u, 0 < k → k ≤ n → O.ancestor k x = some u →
        O.componentRead O.marker u = false := by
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
          · have hu' : O.ancestor (k - 1) c = some u := by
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
        have hct : O.containerOf x = some c := hc
        have hm : O.ancestor m c = some e := by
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
def inAreaB (O : Observation R C) (S : Finset Entity) (e x : Entity) : Bool :=
  (List.range (S.card + 1)).any fun n => decide (O.ancestor n x = some e) &&
    (List.range' 1 n).all fun k =>
      (O.ancestor k x).all fun u => !O.componentRead O.marker u

omit [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq C] in
theorem inAreaB_iff {O : Observation R C} {S : Finset Entity}
    (hS : ∀ s, s ∉ S → O.containerOf s = none) (e x : Entity) :
    inAreaB O S e x = true ↔ InArea O e x := by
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
      (fun u => O.componentRead O.marker u = false) n x e hn
      (fun k u hk0 hkn hu => hk k u hk0 hkn (by rw [ancestor_eq_nth]; exact hu))
    refine ⟨n', by omega, by rw [ancestor_eq_nth]; exact h3, fun k hk => ?_⟩
    rcases hu : O.ancestor k x with _ | u
    · rfl
    · rw [ancestor_eq_nth] at hu
      simp [h4 k u (by omega) (by omega) hu]

omit [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq C] in
/-- A statement about every member of `Area(O, e)` needs checking only on
`e` and the finite domain `S` that the container read leaves. -/
theorem area_forall_iff {O : Observation R C} {S : Finset Entity}
    (hS : ∀ s, s ∉ S → O.containerOf s = none) (e : Entity) (P : Entity → Prop) :
    (∀ x, InArea O e x → P x) ↔
      ∀ x ∈ insert e S, inAreaB O S e x = true → P x := by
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
def clauseB (O' : Observation R C) (S : Finset Entity) (β : Prm → Entity) :
    ResolvedEffect R C Prm → Bool
  | .setRelation e r t => decide (O'.relTarget r e = some t)
  | .clearRelation e r => decide (O'.relTarget r e = none)
  | .setComponent e c => decide ((c = idComp → e ∈ O'.live) ∧
      (∀ r, alias_of r = some c → (O'.relTarget r e).isSome = true) ∧
      (ordinaryComp idComp alias_of c → O'.componentRead c e = true))
  | .removeComponent e c => decide ((c = idComp → e ∉ O'.live) ∧
      (∀ r, alias_of r = some c → O'.relTarget r e = none) ∧
      (ordinaryComp idComp alias_of c → O'.componentRead c e = false))
  | .setLocus e t => decide (∀ x ∈ insert e S, inAreaB O' S e x = true →
      O'.locus x = some t)
  | .clearLocus e => decide (∀ x ∈ insert e S, inAreaB O' S e x = true →
      O'.locus x = none)
  | .create p => decide (β p ∈ O'.live)
  | .destroy e => decide (e ∉ O'.live)

omit [DecidableEq Prm] [Fintype C] [DecidableEq R] in
theorem clauseB_iff {O' : Observation R C} {S : Finset Entity} (β : Prm → Entity)
    (hS : ∀ s, s ∉ S → O'.containerOf s = none) (ef : ResolvedEffect R C Prm) :
    clauseB idComp alias_of O' S β ef = true ↔ clause idComp alias_of O' β ef := by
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
abbrev validTab (controls focus : R) (es : List (ResolvedEffect R C Prm))
    (mt : R → RelMeta) (O : Observation R C) (B : Finset Entity) (β : Prm → Entity)
    (cand : Candidate R C) : Prop :=
  wfB idComp alias_of es O (Uset O B) cand ∧
    (∀ r, (mt r).acyclic = true → ∀ e ∈ liveC mt idComp es O B cand,
      ∀ n ∈ Finset.Icc 1 (liveC mt idComp es O B cand).card,
        nth (finalRel idComp alias_of controls focus es mt O B cand r) n e ≠ some e) ∧
    (∀ r, ∀ s ∈ liveC mt idComp es O B cand,
      (finalRel idComp alias_of controls focus es mt O B cand r s).all
        (fun t => decide (t ∈ liveC mt idComp es O B cand)) = true) ∧
    ∀ ef ∈ es, clauseB idComp alias_of
      (projC idComp alias_of controls focus es mt O B cand)
      (liveC mt idComp es O B cand) β ef = true

omit [DecidableEq Prm] [Fintype C] in
theorem validTab_iff (controls focus : R) (es : List (ResolvedEffect R C Prm))
    (mt : R → RelMeta) (O : Observation R C) (B : Finset Entity) (β : Prm → Entity)
    (t : Tabulated R C (Uset O B) (Vset O B es)) :
    validTab idComp alias_of controls focus es mt O B β
        (Tabulated.ofTab (Uset O B) (Vset O B es) t) ↔
      validC idComp alias_of controls focus es mt O B β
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

/-! ### The charged work of the tests (D4.5) -/

/-- Modeled applicability and exclusion with their D4.5 work, in test order up
to the first failure: one read per liveness test of the actor and of each
input, one unit for the gate, the registry's guard work, and one unit for the
exclusion comparison (`appC_snd`). -/
def appC {A : Type} [DecidableEq A] (reg : Registry R C Prm A) (O : Observation R C)
    (actor : Entity) (act : PlannedAction A Prm) (vs : List Entity)
    (X : Finset (A × Entity × List Entity)) : Nat × Bool :=
  allC ((1, decide (actor ∈ O.live)) :: vs.map (fun v => (1, decide (v ∈ O.live))) ++
    [(1, reg.authority act.affordance vs),
      (reg.guardWork act.affordance O vs, reg.guards act.affordance O vs),
      (1, decide (¬Excluded X (act.affordance, actor, vs)))])

omit [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq C] [DecidableEq Prm] in
theorem appC_snd {A : Type} [DecidableEq A] (reg : Registry R C Prm A)
    (O : Observation R C) (actor : Entity) (act : PlannedAction A Prm) (vs : List Entity)
    (X : Finset (A × Entity × List Entity)) :
    (appC reg O actor act vs X).2 =
      decide (applicable reg O actor act vs ∧ ¬Excluded X (act.affordance, actor, vs)) := by
  rw [appC, allC_snd, Bool.eq_iff_iff]
  simp [applicable, and_assoc]

/-- Whether `ef` names `s` as a root of C-D2.7: `Destroy(s)` or
`RemoveComponent(s, Id)`. -/
def namesRoot (s : Entity) : ResolvedEffect R C Prm → Bool
  | .destroy e => decide (e = s)
  | .removeComponent e c => decide (e = s) && decide (c = idComp)
  | _ => false

/-- The C-D2.7 root test of `s` with its D4.5 work: one unit per effect
inspected, stopping at the first that names `s` as a root (`rootC_snd`). -/
def rootC (es : List (ResolvedEffect R C Prm)) (s : Entity) : Nat × Bool :=
  anyC (es.map fun ef => (1, namesRoot idComp s ef))

omit [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq Prm] in
theorem rootC_snd (es : List (ResolvedEffect R C Prm)) (U : Finset Entity) {s : Entity}
    (hs : s ∈ U) : (rootC idComp es s).2 = decide (s ∈ D0Of idComp es U) := by
  rw [rootC, anyC_snd, Bool.eq_iff_iff, decide_eq_true_iff, D0Of, Finset.mem_filter,
    List.any_map]
  simp only [hs, true_and, Bool.or_eq_true, List.any_eq_true, Function.comp_apply]
  constructor
  · rintro ⟨ef, hef, h⟩
    cases ef with
    | destroy e => exact Or.inl ⟨_, hef, h⟩
    | removeComponent e c => exact Or.inr ⟨_, hef, h⟩
    | _ => exact absurd h (by simp [namesRoot])
  · rintro (⟨ef, hef, h⟩ | ⟨ef, hef, h⟩)
    · cases ef with
      | destroy e => exact ⟨_, hef, h⟩
      | _ => exact absurd h (by simp)
    · cases ef with
      | removeComponent e c => exact ⟨_, hef, h⟩
      | _ => exact absurd h (by simp)

/-- C-D2.7's predecessor scan for target `t` along one relation with its
D4.5 work: one read of `P s` per identity of `us`, and for each predecessor
one membership test in `D` and, when it is new, one push (`predScanC_snd`). -/
def predScanC (P : Entity → Option Entity) (t : Entity) :
    List Entity → Finset Entity × List Entity → Nat × (Finset Entity × List Entity)
  | [], st => (0, st)
  | s :: ss, st =>
      if P s = some t then
        if s ∈ st.1 then Prod.map (2 + ·) id (predScanC P t ss st)
        else Prod.map (3 + ·) id (predScanC P t ss (insert s st.1, s :: st.2))
      else Prod.map (1 + ·) id (predScanC P t ss st)

/-- C-D2.7's predecessor candidates of `t`: for each DespawnSources relation
of `rels`, the identities of `us` whose `P*` target is `t`. -/
def predCands (rels : List R) (mt : R → RelMeta) (P : R → Entity → Option Entity)
    (us : List Entity) (t : Entity) : List Entity :=
  rels.flatMap fun r =>
    if (mt r).cascade = Cascade.despawnSources then us.filter fun s => P r s = some t else []

/-- The scan of one popped target `t` with its D4.5 work: one unit per
relation of `rels` tested for DespawnSources, and the predecessor scan of each
DespawnSources relation (`predScanC`, `relScanC_snd`). -/
def relScanC (mt : R → RelMeta) (P : R → Entity → Option Entity) (us : List Entity)
    (t : Entity) : List R → Finset Entity × List Entity → Nat × (Finset Entity × List Entity)
  | [], st => (0, st)
  | r :: rs, st =>
      if (mt r).cascade = Cascade.despawnSources then
        Prod.map (1 + (predScanC (P r) t us st).1 + ·) id
          (relScanC mt P us t rs (predScanC (P r) t us st).2)
      else Prod.map (1 + ·) id (relScanC mt P us t rs st)

/-- The worklist loop of C-D2.7 with its D4.5 work: one unit per pop and the
scan of the popped target (`relScanC`), until the pending list is empty or
the fuel runs out (`closeLoopC_snd`). -/
def closeLoopC (rels : List R) (mt : R → RelMeta) (P : R → Entity → Option Entity)
    (us : List Entity) : Nat → Finset Entity × List Entity → Nat × Finset Entity
  | 0, st => (0, st.1)
  | _ + 1, (D, []) => (0, D)
  | n + 1, (D, t :: pend) =>
      Prod.map (1 + (relScanC mt P us t rels (D, pend)).1 + ·) id
        (closeLoopC rels mt P us n (relScanC mt P us t rels (D, pend)).2)

/-- The roots of C-D2.7 with their D4.5 work: for each identity of `us`, one
unit and its root scan of the effect list (`rootC`), and one push for a root
(`rootsC_snd`). -/
def rootsC (es : List (ResolvedEffect R C Prm)) :
    List Entity → Finset Entity × List Entity → Nat × (Finset Entity × List Entity)
  | [], st => (0, st)
  | s :: ss, st =>
      if (rootC idComp es s).2 then
        Prod.map (2 + (rootC idComp es s).1 + ·) id (rootsC es ss (insert s st.1, s :: st.2))
      else Prod.map (1 + (rootC idComp es s).1 + ·) id (rootsC es ss st)

/-- C-D2.7's worklist over the identities `us` with its D4.5 work: the roots
(`rootsC`), then the loop (`closeLoopC`) with one pop per identity of `us` as
fuel. Over `U` in increasing order its result is the closure
(`closureWL_snd`). -/
def closureWL (rels : List R) (mt : R → RelMeta) (es : List (ResolvedEffect R C Prm))
    (us : List Entity) (P : R → Entity → Option Entity) : Nat × Finset Entity :=
  Prod.map ((rootsC idComp es us (∅, [])).1 + ·) id
    (closeLoopC rels mt P us us.length (rootsC idComp es us (∅, [])).2)

theorem predScanC_snd (P : Entity → Option Entity) (t : Entity) :
    ∀ (us : List Entity) (st : Finset Entity × List Entity),
      (predScanC P t us st).2 = (us.filter fun s => P s = some t).foldl pushNew st
  | [], _ => rfl
  | s :: ss, st => by
      by_cases hp : P s = some t
      · rw [List.filter_cons_of_pos (by simpa using hp), List.foldl_cons, pushNew]
        by_cases hs : s ∈ st.1
        · simp only [predScanC, hp, hs, ite_true, Prod.map_snd, id, predScanC_snd P t ss st]
        · simp only [predScanC, hp, hs, ite_true, ite_false, Prod.map_snd, id,
            predScanC_snd P t ss]
      · rw [List.filter_cons_of_neg (by simpa using hp)]
        simp only [predScanC, hp, ite_false, Prod.map_snd, id, predScanC_snd P t ss st]

omit [Fintype R] [DecidableEq R] in
theorem relScanC_snd (mt : R → RelMeta) (P : R → Entity → Option Entity) (us : List Entity)
    (t : Entity) : ∀ (rels : List R) (st : Finset Entity × List Entity),
      (relScanC mt P us t rels st).2 = (predCands rels mt P us t).foldl pushNew st
  | [], _ => rfl
  | r :: rs, st => by
      rw [predCands, List.flatMap_cons, List.foldl_append, ← predCands]
      by_cases hr : (mt r).cascade = Cascade.despawnSources
      · simp only [relScanC, hr, ite_true, Prod.map_snd, id, relScanC_snd mt P us t rs,
          predScanC_snd]
      · simp only [relScanC, hr, ite_false, Prod.map_snd, id, relScanC_snd mt P us t rs,
          List.foldl_nil]

omit [Fintype R] [DecidableEq R] in
theorem closeLoopC_snd (rels : List R) (mt : R → RelMeta) (P : R → Entity → Option Entity)
    (us : List Entity) : ∀ (n : Nat) (st : Finset Entity × List Entity),
      (closeLoopC rels mt P us n st).2 = worklist (predCands rels mt P us) n st
  | 0, _ => rfl
  | _ + 1, (_, []) => rfl
  | n + 1, (D, t :: pend) => by
      simp only [closeLoopC, Prod.map_snd, id, closeLoopC_snd rels mt P us n, relScanC_snd]
      rfl

omit [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq Prm] in
theorem rootsC_snd (es : List (ResolvedEffect R C Prm)) :
    ∀ (us : List Entity) (D : Finset Entity) (l : List Entity),
      (rootsC idComp es us (D, l)).2 =
        (D ∪ (us.filter fun s => (rootC idComp es s).2).toFinset,
          (us.filter fun s => (rootC idComp es s).2).reverse ++ l)
  | [], D, l => by simp [rootsC]
  | s :: ss, D, l => by
      rw [List.filter_cons]
      by_cases hs : (rootC idComp es s).2 = true
      · simp only [rootsC, hs, ite_true, Prod.map_snd, id, rootsC_snd es ss,
          List.toFinset_cons, List.reverse_cons, List.append_assoc, List.cons_append,
          List.nil_append, Prod.mk.injEq, and_true]
        ext x
        simp only [Finset.mem_union, Finset.mem_insert]
        tauto
      · simp only [rootsC, hs, Bool.false_eq_true, ite_false, Prod.map_snd, id,
          rootsC_snd es ss]

omit [Fintype C] [DecidableEq R] [DecidableEq Prm] in
/-- C-D2.7: the worklist over `U` in increasing order returns exactly the
death closure. -/
theorem closureWL_snd {rels : List R} (hr : ∀ r, r ∈ rels) (mt : R → RelMeta)
    (es : List (ResolvedEffect R C Prm)) (O : Observation R C) (B : Finset Entity)
    (cand : Candidate R C) :
    (closureWL idComp rels mt es ((Uset O B).sort (· ≤ ·)) cand.relStar).2 =
      closureC mt idComp es O B cand := by
  set us := (Uset O B).sort (· ≤ ·) with hus
  have hmem : ∀ x, x ∈ us ↔ x ∈ Uset O B := fun x => Finset.mem_sort _
  have hroot : ∀ x, x ∈ us.filter (fun s => (rootC idComp es s).2) ↔
      x ∈ D0Of idComp es (Uset O B) := by
    intro x
    rw [List.mem_filter, hmem]
    constructor
    · rintro ⟨hx, h⟩
      rwa [rootC_snd idComp es _ hx, decide_eq_true_iff] at h
    · intro h
      have hx := Finset.mem_of_subset (Finset.filter_subset _ _) h
      exact ⟨hx, by rw [rootC_snd idComp es _ hx, decide_eq_true_iff]; exact h⟩
  rw [closureWL, Prod.map_snd, rootsC_snd, Finset.empty_union, List.append_nil,
    closeLoopC_snd]
  have hD0 : (us.filter fun s => (rootC idComp es s).2).toFinset =
      D0Of idComp es (Uset O B) := by
    ext x; rw [List.mem_toFinset]; exact hroot x
  rw [hD0]
  refine cT2_1_worklist (rsOf mt) cand.relStar (predsOf cand.relStar (Uset O B)) (Uset O B)
    (fun _ _ _ => mem_predsOf) _ (Finset.filter_subset _ _) _ ?_ _
    (List.nodup_reverse.mpr (List.Nodup.filter _ (Finset.sort_nodup _ _)))
    (fun x => by rw [List.mem_reverse]; exact hroot x)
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

/-- The test that `g` steps from `u` to `s` within `fuel` steps, with its
D4.5 reads: one relation-target read per step, stopping at `s` or at a missing
edge (`reachC_true`). -/
def reachC (g : Entity → Option Entity) (s : Entity) : Nat → Entity → Nat × Bool
  | 0, _ => (0, false)
  | fuel + 1, u =>
      match g u with
      | none => (1, false)
      | some v => if v = s then (1, true) else
          (1 + (reachC g s fuel v).1, (reachC g s fuel v).2)

omit [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq C] [DecidableEq Prm] in
theorem reachC_true (g : Entity → Option Entity) (s : Entity) :
    ∀ fuel u, (reachC g s fuel u).2 = true ↔
      ∃ n, 1 ≤ n ∧ n ≤ fuel ∧ nth g n u = some s
  | 0, u => by
      simp only [reachC, Bool.false_eq_true, false_iff, not_exists, not_and]
      intro n h1 h2
      omega
  | fuel + 1, u => by
      rcases hg : g u with _ | v
      · simp only [reachC, hg, Bool.false_eq_true, false_iff, not_exists, not_and]
        intro n h1 _ h
        obtain ⟨m, rfl⟩ : ∃ m, n = 1 + m := ⟨n - 1, by omega⟩
        rw [nth_add] at h
        simp [nth, hg] at h
      · by_cases hvs : v = s
        · simp only [reachC, hg, hvs, ite_true, true_iff]
          exact ⟨1, le_refl 1, by omega, by simp [nth, hg, hvs]⟩
        · simp only [reachC, hg, hvs, ite_false]
          rw [reachC_true g s fuel v]
          constructor
          · rintro ⟨n, h1, h2, h⟩
            exact ⟨n + 1, by omega, by omega, by rw [nth_step hg]; exact h⟩
          · rintro ⟨n, h1, h2, h⟩
            obtain ⟨m, rfl⟩ : ∃ m, n = m + 1 := ⟨n - 1, by omega⟩
            rw [nth_step hg] at h
            rcases Nat.eq_zero_or_pos m with hm | hm
            · subst hm
              exact absurd (Option.some_inj.mp h) hvs
            · exact ⟨m, hm, by omega, h⟩

/-- The Focus slot of C-D2.9 with its D4.5 reads: the reachability test of a
repaired Focus edge `s -> t` with `t ≠ s` walks the repaired Controls graph
from `t` for at most `|L'|` steps (`reachC`), the bound
`graphReach_iff_bounded` gives (`focusSlotC_snd`). -/
def focusSlotC (controls focus : R) (es : List (ResolvedEffect R C Prm))
    (mt : R → RelMeta) (O : Observation R C) (B : Finset Entity) (cand : Candidate R C)
    (s : Entity) : Nat × Option Entity :=
  match repairedC mt idComp es O B cand focus s with
  | some t => if t = s then (0, none) else
      ((reachC (gCtrlC mt idComp es controls O B cand) s
          (liveC mt idComp es O B cand).card t).1,
        if (reachC (gCtrlC mt idComp es controls O B cand) s
          (liveC mt idComp es O B cand).card t).2 then some t else none)
  | none => (0, none)

omit [Fintype C] [DecidableEq Prm] in
theorem focusSlotC_snd (controls focus : R) (es : List (ResolvedEffect R C Prm))
    (mt : R → RelMeta) (O : Observation R C) (B : Finset Entity) (cand : Candidate R C)
    (s : Entity) :
    (focusSlotC idComp controls focus es mt O B cand s).2 =
      focusSlot idComp alias_of controls focus es mt O B cand s := by
  unfold focusSlotC focusSlot
  rcases repairedC mt idComp es O B cand focus s with _ | t
  · rfl
  · have hr : (reachC (gCtrlC mt idComp es controls O B cand) s
        (liveC mt idComp es O B cand).card t).2 = true ↔
        GraphReach (gCtrlC mt idComp es controls O B cand) t s := by
      rw [reachC_true, graphReach_iff_bounded
        (fun _ hs => gCtrlC_dead mt idComp es controls O B cand hs)]
      simp only [Finset.mem_Icc]
      constructor
      · rintro ⟨n, h1, h2, h⟩
        exact ⟨n, ⟨h1, h2⟩, h⟩
      · rintro ⟨n, ⟨h1, h2⟩, h⟩
        exact ⟨n, h1, h2, h⟩
    by_cases hts : t = s
    · simp [hts]
    · by_cases hg : GraphReach (gCtrlC mt idComp es controls O B cand) t s
      · simp [hts, hg, hr.mpr hg]
      · simp [hts, hg, Bool.eq_false_iff.mpr fun h => hg (hr.mp h)]

/-- The C-D2.8 Reparent walk with its D4.5 work: one unit per identity it
visits, for its membership test in `D`, and one read of `f` at each dead
identity. A walk through `k` dead identities costs `2k + 1` when it ends at a
survivor and `2k` when a target is missing (`reparentWalkC_snd`). -/
def reparentWalkC (f : Entity → Option Entity) (D : Finset Entity) :
    Nat → Entity → Nat × Option Entity
  | 0, _ => (0, none)
  | n + 1, t =>
      if t ∈ D then
        match f t with
        | none => (2, none)
        | some t' => (2 + (reparentWalkC f D n t').1, (reparentWalkC f D n t').2)
      else (1, some t)

theorem reparentWalkC_snd (f : Entity → Option Entity) (D : Finset Entity) :
    ∀ n t, (reparentWalkC f D n t).2 = reparentWalk f D n t
  | 0, _ => rfl
  | n + 1, t => by
      rw [reparentWalk_succ]
      by_cases ht : t ∈ D
      · simp only [reparentWalkC, ht, ite_true, not_true_eq_false, ite_false]
        cases f t with
        | none => rfl
        | some t' => exact reparentWalkC_snd f D n t'
      · simp only [reparentWalkC, ht, ite_false, not_false_eq_true, ite_true]

/-- The C-D2.8 repair of slot `(r, s)` with its D4.5 work: one read of
`P r s`, one survival test of a target, and the Reparent walk of a dead
target (`reparentWalkC`) (`repairTargetC_snd`). -/
def repairTargetC (mt : R → RelMeta) (P : R → Entity → Option Entity)
    (D L' : Finset Entity) (r : R) (s : Entity) : Nat × Option Entity :=
  match P r s with
  | none => (1, none)
  | some t =>
      if t ∈ L' then (2, some t)
      else if reparentRel mt r then
        (2 + (reparentWalkC (P r) D (D.card + 1) t).1,
          (reparentWalkC (P r) D (D.card + 1) t).2)
      else (2, none)

omit [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq C] [DecidableEq Prm] in
theorem repairTargetC_snd (mt : R → RelMeta) (P : R → Entity → Option Entity)
    (D L' : Finset Entity) (r : R) (s : Entity) :
    (repairTargetC mt P D L' r s).2 = repairTarget mt P D L' r s := by
  unfold repairTargetC repairTarget
  rcases P r s with _ | t
  · rfl
  · simp only
    split_ifs
    · rfl
    · exact reparentWalkC_snd _ _ _ _
    · rfl

/-- C-D2.8's repair operations with their D4.5 work: for each survivor, one
unit per relation of `rels` it iterates and that slot's counted repair
(`repairTargetC`), whose Reparent walk charges each dead identity it visits;
and the reads of each survivor's Focus reachability test (`focusSlotC`). -/
def repairWork (rels : List R) (controls focus : R) (es : List (ResolvedEffect R C Prm))
    (mt : R → RelMeta) (O : Observation R C) (B : Finset Entity) (cand : Candidate R C) :
    Nat :=
  ∑ s ∈ liveC mt idComp es O B cand,
    ((rels.map fun r => 1 + (repairTargetC mt cand.relStar (closureC mt idComp es O B cand)
        (liveC mt idComp es O B cand) r s).1).sum +
      (focusSlotC idComp controls focus es mt O B cand s).1)

/-- The area test `inAreaB` as a walk up the containment chain of `O` from
`x`, with its D4.5 reads: one container read per visited identity other than
`e`, and one marker read per container found (`areaC_snd`). -/
def areaC (O : Observation R C) (e : Entity) : Nat → Entity → Nat × Bool
  | 0, _ => (0, false)
  | fuel + 1, x =>
      if x = e then (0, true) else
        match O.containerOf x with
        | none => (1, false)
        | some c => if O.componentRead O.marker c then (2, false) else
            (2 + (areaC O e fuel c).1, (areaC O e fuel c).2)

omit [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq C] in
theorem ancestor_succ_of_container {O : Observation R C} {x c : Entity}
    (hc : O.containerOf x = some c) (m : Nat) : O.ancestor (m + 1) x = O.ancestor m c := by
  rw [ancestor_eq_nth, ancestor_eq_nth, nth_step hc]

omit [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq C] in
theorem areaC_true (O : Observation R C) (e : Entity) :
    ∀ fuel x, (areaC O e fuel x).2 = true ↔
      ∃ n, n < fuel ∧ O.ancestor n x = some e ∧ ∀ k, 1 ≤ k → k ≤ n →
        (O.ancestor k x).all (fun u => !O.componentRead O.marker u) = true
  | 0, x => by simp [areaC]
  | fuel + 1, x => by
      by_cases hx : x = e
      · simp only [areaC, hx, ite_true, true_iff]
        exact ⟨0, by omega, rfl, fun k h1 h2 => absurd h2 (by omega)⟩
      · have h0 : ∀ n, O.ancestor n x = some e → 0 < n := fun n h => by
          rcases Nat.eq_zero_or_pos n with hn | hn
          · subst hn
            exact absurd (Option.some_inj.mp h) hx
          · exact hn
        rcases hc : O.containerOf x with _ | c
        · simp only [areaC, hx, hc, ite_false, Bool.false_eq_true, false_iff, not_exists,
            not_and]
          intro n _ h
          rw [O.ancestor_pos_eq_none hc (h0 n h)] at h
          exact absurd h (by simp)
        · by_cases hm : O.componentRead O.marker c = true
          · simp only [areaC, hx, hc, hm, ite_false, ite_true, Bool.false_eq_true, false_iff,
              not_exists, not_and]
            intro n _ h hall
            have := hall 1 (le_refl 1) (h0 n h)
            rw [ancestor_succ_of_container hc 0] at this
            simp [Observation.ancestor, hm] at this
          · simp only [areaC, hx, hc, hm, ite_false, Bool.false_eq_true]
            rw [areaC_true O e fuel c]
            constructor
            · rintro ⟨n, hn, h, hall⟩
              refine ⟨n + 1, by omega, by rw [ancestor_succ_of_container hc]; exact h,
                fun k h1 h2 => ?_⟩
              obtain ⟨j, rfl⟩ : ∃ j, k = j + 1 := ⟨k - 1, by omega⟩
              rw [ancestor_succ_of_container hc]
              rcases Nat.eq_zero_or_pos j with hj | hj
              · subst hj
                simp [Observation.ancestor, hm]
              · exact hall j hj (by omega)
            · rintro ⟨n, hn, h, hall⟩
              obtain ⟨m, rfl⟩ : ∃ m, n = m + 1 := ⟨n - 1, by have := h0 n h; omega⟩
              refine ⟨m, by omega, by rw [← ancestor_succ_of_container hc]; exact h,
                fun j h1 h2 => ?_⟩
              rw [← ancestor_succ_of_container hc]
              exact hall (j + 1) (by omega) (by omega)

omit [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq C] in
/-- The counted area walk with fuel `|S| + 1` decides `inAreaB`. -/
theorem areaC_snd (O : Observation R C) (S : Finset Entity) (e x : Entity) :
    (areaC O e (S.card + 1) x).2 = inAreaB O S e x := by
  rw [Bool.eq_iff_iff, areaC_true]
  simp only [inAreaB, List.any_eq_true, List.mem_range, Bool.and_eq_true,
    decide_eq_true_eq, List.all_eq_true, List.mem_range'_1]
  constructor
  · rintro ⟨n, hn, h, hall⟩
    exact ⟨n, hn, h, fun k hk => hall k hk.1 (by omega)⟩
  · rintro ⟨n, hn, h, hall⟩
    exact ⟨n, hn, h, fun k h1 h2 => hall k ⟨h1, by omega⟩⟩

/-- A locus clause's scan of `insert e S` in increasing order with its D4.5
work, up to the first failure: one unit per member visited, its area walk's
reads (`areaC`), and, for a member in the area, the reads of its locus lookup
(`Observation.locusReads`), whose result `p` tests (`locusScanC_snd`). -/
def locusScanC (O' : Observation R C) (S : Finset Entity) (e : Entity)
    (p : Option Entity → Bool) : Nat × Bool :=
  allC (((insert e S).sort (· ≤ ·)).map fun x =>
    if (areaC O' e (S.card + 1) x).2 then
      (1 + (areaC O' e (S.card + 1) x).1 + O'.locusReads O'.live.card x, p (O'.locus x))
    else (1 + (areaC O' e (S.card + 1) x).1, true))

omit [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq C] in
theorem locusScanC_snd (O' : Observation R C) (S : Finset Entity) (e : Entity)
    (p : Option Entity → Bool) :
    (locusScanC O' S e p).2 =
      decide (∀ x ∈ insert e S, inAreaB O' S e x = true → p (O'.locus x) = true) := by
  rw [locusScanC, allC_snd, Bool.eq_iff_iff, decide_eq_true_iff, List.all_map,
    List.all_eq_true]
  simp only [Finset.mem_sort, Function.comp_apply]
  refine forall₂_congr fun x _ => ?_
  rw [← areaC_snd]
  split <;> simp_all

/-- The C-D2.3 final clause of one effect with its D4.5 work: one unit for
the check and one per read of `O'` it makes. A relation, Create, or Destroy
clause reads one slot; a component clause runs its parts up to the first
failure: the liveness read for `Id`, one unit per relation of `rels`
inspected for an alias of `c` with one read of each alias's slot, and the
ordinary-component test (`ordinaryCompC`) with the component slot read of an
ordinary component; a locus clause charges its scan's work (`locusScanC`).
Its outcome is `clauseB`'s (`clauseC_snd`). -/
def clauseC (rels : List R) (O' : Observation R C) (S : Finset Entity) (β : Prm → Entity) :
    ResolvedEffect R C Prm → Nat × Bool
  | .setComponent e c =>
      (1 + (allC ((if c = idComp then 1 else 0, decide (c = idComp → e ∈ O'.live)) ::
          rels.map (fun r => (1 + (if alias_of r = some c then 1 else 0),
            decide (alias_of r = some c → (O'.relTarget r e).isSome = true))) ++
          [((ordinaryCompC idComp alias_of rels c).1 +
              (if (ordinaryCompC idComp alias_of rels c).2 then 1 else 0),
            decide (ordinaryComp idComp alias_of c → O'.componentRead c e = true))])).1,
        clauseB idComp alias_of O' S β (.setComponent e c))
  | .removeComponent e c =>
      (1 + (allC ((if c = idComp then 1 else 0, decide (c = idComp → e ∉ O'.live)) ::
          rels.map (fun r => (1 + (if alias_of r = some c then 1 else 0),
            decide (alias_of r = some c → O'.relTarget r e = none))) ++
          [((ordinaryCompC idComp alias_of rels c).1 +
              (if (ordinaryCompC idComp alias_of rels c).2 then 1 else 0),
            decide (ordinaryComp idComp alias_of c → O'.componentRead c e = false))])).1,
        clauseB idComp alias_of O' S β (.removeComponent e c))
  | .setLocus e t =>
      (1 + (locusScanC O' S e fun l => decide (l = some t)).1,
        (locusScanC O' S e fun l => decide (l = some t)).2)
  | .clearLocus e =>
      (1 + (locusScanC O' S e fun l => decide (l = none)).1,
        (locusScanC O' S e fun l => decide (l = none)).2)
  | ef => (2, clauseB idComp alias_of O' S β ef)

omit [Fintype C] [DecidableEq R] [DecidableEq Prm] in
theorem clauseC_snd (rels : List R) (O' : Observation R C) (S : Finset Entity)
    (β : Prm → Entity) (ef : ResolvedEffect R C Prm) :
    (clauseC idComp alias_of rels O' S β ef).2 = clauseB idComp alias_of O' S β ef := by
  cases ef with
  | setLocus e t => simp [clauseC, clauseB, locusScanC_snd]
  | clearLocus e => simp [clauseC, clauseB, locusScanC_snd]
  | _ => rfl

/-- The checks of `validTab` with their D4.5 work, one per instance of its
bounded quantifiers over the listed vocabularies: each effect's pins at their
counted work (`pinC`); each frame slot of a live subject, one unit for the
slot and its read of `O` plus its mention test, which charges each effect it
inspects (`mentionsRelC`, `mentionsCompC`), after the ordinary-component test
of a component slot (`ordinaryCompC`); one unit for each step of the
acyclicity walk from each survivor in each acyclic relation, and for each
survivor's targets in each relation; and each effect's final clause at its
counted work (`clauseC`). -/
def validTabChecks (rels : List R) (comps : List C) (controls focus : R)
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
    (rels.filter fun r => (mt r).acyclic).flatMap (fun r =>
      ((liveC mt idComp es O B cand).sort (· ≤ ·)).flatMap fun e =>
        (List.range' 1 (liveC mt idComp es O B cand).card).map fun n =>
          (1, decide (nth (finalRel idComp alias_of controls focus es mt O B cand r) n e ≠
            some e))) ++
    rels.flatMap (fun r => ((liveC mt idComp es O B cand).sort (· ≤ ·)).map fun s =>
      (1, (finalRel idComp alias_of controls focus es mt O B cand r s).all
        fun t => decide (t ∈ liveC mt idComp es O B cand))) ++
    es.map (clauseC idComp alias_of rels
      (projC idComp alias_of controls focus es mt O B cand) (liveC mt idComp es O B cand) β)

omit [DecidableEq Prm] in
/-- The checks, run in order up to the first failure, decide `validTab`,
given lists holding every relation and component. -/
theorem validTabChecks_all {rels : List R} {comps : List C} (hr : ∀ r, r ∈ rels)
    (hc : ∀ c, c ∈ comps) (controls focus : R) (es : List (ResolvedEffect R C Prm))
    (mt : R → RelMeta) (O : Observation R C) (B : Finset Entity) (β : Prm → Entity)
    (cand : Candidate R C) :
    (allC (validTabChecks idComp alias_of rels comps controls focus es mt O B β cand)).2 =
      decide (validTab idComp alias_of controls focus es mt O B β cand) := by
  rw [allC_snd, Bool.eq_iff_iff, decide_eq_true_iff]
  simp only [validTabChecks, List.all_append, List.all_map, List.all_flatMap,
    Bool.and_eq_true, List.all_eq_true, Function.comp_apply, clauseC_snd, pinC_snd idComp alias_of hr,
    decide_eq_true_eq, Finset.mem_sort, List.mem_filter, List.mem_range'_1]
  constructor
  · rintro ⟨⟨⟨⟨hpin, hframe⟩, hacy⟩, htgt⟩, hcl⟩
    refine ⟨⟨hpin, fun s hs r h => (hframe s hs).1 r (hr r) h,
      fun s hs c ho h => (hframe s hs).2 c (hc c) ho h⟩,
      fun r hra e he n hn => hacy r ⟨hr r, hra⟩ e he n
        (by have := Finset.mem_Icc.mp hn; omega),
      fun r s hs => htgt r (hr r) s hs, hcl⟩
  · rintro ⟨⟨hpin, hfr, hfc⟩, hacy, htgt, hcl⟩
    exact ⟨⟨⟨⟨hpin, fun s hs => ⟨fun r _ h => hfr s hs r h,
      fun c _ ho h => hfc s hs c ho h⟩⟩,
      fun r hr' e he n hn => hacy r hr'.2 e he n (Finset.mem_Icc.mpr (by omega))⟩,
      fun r _ s hs => htgt r s hs⟩, hcl⟩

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

/-- The C-D3.9 structural choices over `U` and `V`: every relation table
with results `None` or in `U`, with every Boolean component table. -/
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

/-- The frontier choices `F ≤ F' ≤ M` of C-D3.9. -/
def frontiers (F M : Nat) : List Nat := List.range' F (M + 1 - F)

theorem mem_frontiers {F M F' : Nat} : F' ∈ frontiers F M ↔ F ≤ F' ∧ F' ≤ M := by
  rw [frontiers, List.mem_range'_1]
  constructor <;> intro h <;> omega

end Lists

/-! ## C-D2.5 at supplied bindings

Malformed bindings are a validation error, distinct from the empty successor
list of an impossible conjunction (C-D2.5). -/

section Checked

variable {R C Prm : Type} [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq C]
  [DecidableEq Prm]
  (rels : List R) (comps : List C) (idComp : C) (alias_of : R → Option C)
  (controls focus : R) (mt : R → RelMeta) (O : Observation R C) (F : Entity)

/-- The error C-D2.5 reports instead of a successor list. -/
inductive NomErr where
  /-- The supplied `B`, `β`, and frontier fail C-D2.1 and C-D2.2
  (`NominalInputs`). -/
  | malformedBindings

/-- `Nominal` at supplied bindings `B`, `β` and frontier `F` (C-D2.5): a
validation error when the bindings are malformed, and otherwise the
observations every validating structural choice over `U` and `V` projects
to. -/
def nominalStep (es : List (ResolvedEffect R C Prm)) (B : Finset Entity)
    (β : Prm → Entity) : Except NomErr (List (Observation R C)) :=
  if NominalInputs es O B β F then
    .ok ((tabsOn rels comps (Uset O B) (Vset O B es)).filterMap fun t =>
      if validTab idComp alias_of controls focus es mt O B β
          (Tabulated.ofTab (Uset O B) (Vset O B es) t) then
        some (projC idComp alias_of controls focus es mt O B
          (Tabulated.ofTab (Uset O B) (Vset O B es) t))
      else none)
  else .error .malformedBindings

variable {rels comps idComp alias_of controls focus mt O F}

/-- C-D2.5: malformed bindings, and only they, are reported as an error. -/
theorem nominalStep_error {es : List (ResolvedEffect R C Prm)} {B : Finset Entity}
    {β : Prm → Entity} {e : NomErr} :
    nominalStep rels comps idComp alias_of controls focus mt O F es B β = .error e ↔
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
    (h : nominalStep rels comps idComp alias_of controls focus mt O F es B β = .ok l)
    (O' : Observation R C) :
    O' ∈ l ↔ Nominal idComp alias_of controls focus es mt O B β O' F := by
  unfold nominalStep at h
  split_ifs at h with hin
  cases h
  rw [List.mem_filterMap, cT2_4_acceptIff]
  constructor
  · rintro ⟨t, -, ht⟩
    split_ifs at ht with hv
    cases ht
    exact ⟨hin, _, (ofCandidate_eq_some idComp alias_of controls focus es mt O B β _ _).mpr
      ⟨(validTab_iff idComp alias_of controls focus es mt O B β t).mp hv, rfl⟩⟩
  · rintro ⟨-, cand, hc0⟩
    obtain ⟨hv, rfl⟩ :=
      (ofCandidate_eq_some idComp alias_of controls focus es mt O B β cand _).mp hc0
    refine ⟨tabOf es O B cand hv.1, mem_tabsOn hr hc _, ?_⟩
    rw [ite_eq_left ((validTab_iff idComp alias_of controls focus es mt O B β _).mpr
      (tabOf_valid controls focus mt es O B β cand hv))]
    refine congrArg some (projC_congr idComp alias_of controls focus es mt O B _ cand
      (ofTab_tabOf_relStar es O B cand hv.1) fun c s hs => ?_)
    exact ofTab_tabOf_compStar es O B cand hv.1 c s
      (Finset.mem_union_left _ (liveC_subset mt idComp es O B cand hs))

/-- C-D2.5: the empty successor list is exactly an impossible conjunction
at well-formed bindings, never a malformed binding. -/
theorem nominalStep_nil (hr : ∀ r, r ∈ rels) (hc : ∀ c, c ∈ comps)
    {es : List (ResolvedEffect R C Prm)} {B : Finset Entity} {β : Prm → Entity} :
    nominalStep rels comps idComp alias_of controls focus mt O F es B β = .ok [] ↔
      NominalInputs es O B β F ∧
        ∀ O', ¬Nominal idComp alias_of controls focus es mt O B β O' F := by
  constructor
  · intro h
    refine ⟨by_contra fun hin => ?_, fun O' hN => ?_⟩
    · have := (nominalStep_error (rels := rels) (comps := comps) (idComp := idComp)
        (alias_of := alias_of) (controls := controls) (focus := focus) (mt := mt)
        (e := .malformedBindings)).mpr hin
      rw [h] at this
      cases this
    · exact absurd ((nominalStep_ok hr hc h O').mpr hN) (List.not_mem_nil)
  · rintro ⟨hin, hno⟩
    obtain ⟨l, h⟩ : ∃ l, nominalStep rels comps idComp alias_of controls focus mt O F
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

/-- The orders the procedure iterates in: the relation, component, and
parameter vocabularies, and the query's labels. -/
structure Order (R C Prm A : Type) where
  rels : List R
  comps : List C
  prms : List Prm
  acts : List (PlannedAction A Prm)

/-- The orders list every relation, component, and parameter, and exactly
the scope's labels. -/
def Order.Covers (ord : Order R C Prm A) (sc : Scope R C Prm A) : Prop :=
  (∀ r, r ∈ ord.rels) ∧ (∀ c, c ∈ ord.comps) ∧ (∀ q, q ∈ ord.prms) ∧
    ∀ a, a ∈ ord.acts ↔ a ∈ sc.acts

/-- An emitted successor: schema, label, result binding, state, frontier. -/
abbrev SuccTuple (R C Prm A : Type) :=
  List (ResolvedEffect R C Prm) × PlannedAction A Prm × (Prm → Entity) ×
    Observation R C × Entity

/-- Every joint result binding into the scope's result domain. -/
def betaList (sc : Scope R C Prm A) (ord : Order R C Prm A) : List (Prm → Entity) :=
  funsOn 0 (sc.resultDom.sort (· ≤ ·)) ord.prms

omit [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq C] [DecidableEq A] in
theorem mem_betaList {sc : Scope R C Prm A} {ord : Order R C Prm A}
    (hq : ∀ q, q ∈ ord.prms) (β : Prm → Entity) :
    β ∈ betaList sc ord ↔ ∀ q, β q ∈ sc.resultDom := by
  constructor
  · intro h q
    exact (Finset.mem_sort _).mp (funsOn_mem_cod h q (hq q))
  · intro h
    exact mem_funsOn hq fun q => (Finset.mem_sort _).mpr (h q)

variable (reg : Registry R C Prm A) (sc : Scope R C Prm A) (ord : Order R C Prm A)
  (idComp : C) (alias_of : R → Option C) (controls focus : R) (mt : R → RelMeta)
  (O : Observation R C) (F : Entity) (bnd : Bnd Prm)

/-! ### The emitted lists -/

/-- The successors one table emits: its tuple when it validates. -/
def tabOut (es : List (ResolvedEffect R C Prm)) (act : PlannedAction A Prm)
    (β : Prm → Entity) (F' : Entity)
    (t : Tabulated R C (Uset O (traceBOf es β)) (Vset O (traceBOf es β) es)) :
    List (SuccTuple R C Prm A) :=
  if validTab idComp alias_of controls focus es mt O (traceBOf es β) β
      (Tabulated.ofTab _ _ t) then
    [(es, act, β, projC idComp alias_of controls focus es mt O (traceBOf es β)
      (Tabulated.ofTab _ _ t), F')]
  else []

/-- The successors one result binding emits at frontier choice `F'`: its
schema lies in the scope, its bindings and Create certificate hold, and then
every validating table. -/
def betaOut (act : PlannedAction A Prm) (vs : List Entity) (F' : Entity)
    (β : Prm → Entity) : List (SuccTuple R C Prm A) :=
  if reg.effects act.affordance β vs ∈ sc.schemas ∧
      NominalInputs (reg.effects act.affordance β vs) O
        (traceBOf (reg.effects act.affordance β vs) β) β F ∧
      traceBOf (reg.effects act.affordance β vs) β ⊆ Issued F F' then
    (tabsOn ord.rels ord.comps
        (Uset O (traceBOf (reg.effects act.affordance β vs) β))
        (Vset O (traceBOf (reg.effects act.affordance β vs) β)
          (reg.effects act.affordance β vs))).flatMap
      (tabOut idComp alias_of controls focus mt O (reg.effects act.affordance β vs)
        act β F')
  else []

/-- The successors one label emits: its mode is admitted, it resolves, it
is applicable and not excluded, and then every frontier choice and result
binding. -/
def labelOut (act : PlannedAction A Prm) : List (SuccTuple R C Prm A) :=
  if reg.modeAdmitted act.affordance = true then
    (resolveAction act bnd).elim [] fun vs =>
      if applicable reg O sc.actor act vs ∧ ¬Excluded sc.X (act.affordance, sc.actor, vs)
      then
        (frontiers F sc.M).flatMap fun F' =>
          (betaList sc ord).flatMap
            (betaOut reg sc ord idComp alias_of controls focus mt O F act vs F')
      else []
  else []

/-- The successors of every label, in the order's label order. -/
def succOut : List (SuccTuple R C Prm A) :=
  ord.acts.flatMap (labelOut reg sc ord idComp alias_of controls focus mt O F bnd)

omit [DecidableEq A] in
/-- C-D3.9 applies C-D2.5 only at bindings that pass its schema and Create
certificate tests: there `nominalStep` returns a list, never an error, and
the binding emits exactly that list's successors. -/
theorem betaOut_nominalStep (act : PlannedAction A Prm) (vs : List Entity) (F' : Entity)
    (β : Prm → Entity)
    (h : reg.effects act.affordance β vs ∈ sc.schemas ∧
      NominalInputs (reg.effects act.affordance β vs) O
        (traceBOf (reg.effects act.affordance β vs) β) β F ∧
      traceBOf (reg.effects act.affordance β vs) β ⊆ Issued F F') :
    ∃ l, nominalStep ord.rels ord.comps idComp alias_of controls focus mt O F
        (reg.effects act.affordance β vs) (traceBOf (reg.effects act.affordance β vs) β)
        β = .ok l ∧
      betaOut reg sc ord idComp alias_of controls focus mt O F act vs F' β =
        l.map fun O' => (reg.effects act.affordance β vs, act, β, O', F') := by
  refine ⟨_, ite_eq_left h.2.1, ?_⟩
  unfold betaOut
  rw [ite_eq_left h]
  generalize tabsOn ord.rels ord.comps _ _ = ts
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

/-- A table: charge its validation, which is the death closure's worklist
(`closureWork`), each repair operation and each identity a Reparent walk
visits (`repairWork`), and then its checks with their reads and scans up to
the first failure (`validTabChecks_all`), then charge one unit for its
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
      (allC (validTabChecks idComp alias_of ord.rels ord.comps controls focus es mt O
        (traceBOf es β) β (Tabulated.ofTab _ _ t))).1,
      .ok (decide (validTab idComp alias_of controls focus es mt O
        (traceBOf es β) β (Tabulated.ofTab _ _ t)))⟩) fun ok =>
    if ok = true then
      o.bind (o.call (Call.unit (es, act, β, projC idComp alias_of controls focus es mt O
          (traceBOf es β) (Tabulated.ofTab _ _ t), F'))) fun y =>
        o.ret (acc ++ [y])
    else o.ret acc

/-- The schema, binding, and certificate test of a result binding with its
D4.5 work, in test order up to the first failure: one unit for the schema
lookup and one for the frontier's range; one per live identity compared with
the frontier and per member of `B` tested fresh; one per effect scanned to
collect the `Create` values that form `B`; one per pair of effects tested for
injectivity (`createPair`); and one per member of `B` tested against the
issued range (`certChecks_all`). -/
def certChecks (es : List (ResolvedEffect R C Prm)) (β : Prm → Entity) (F' : Entity)
    (inSchemas : Bool) : List (Nat × Bool) :=
  (1, inSchemas) :: (1, decide (1 ≤ F ∧ F ≤ maxIdentity)) ::
    (O.live.sort (· ≤ ·)).map (fun e => (1, decide (e < F))) ++
    ((traceBOf es β).sort (· ≤ ·)).map (fun b => (1, decide (F ≤ b ∧ b ≤ maxIdentity))) ++
    [(es.length, decide (traceBOf es β = (createVals es β).toFinset))] ++
    es.flatMap (fun ef => es.map fun ef' => (1, createPair β ef ef')) ++
    ((traceBOf es β).sort (· ≤ ·)).map (fun b => (1, decide (b ∈ Issued F F')))

omit [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq C] [DecidableEq A] in
theorem certChecks_all (es : List (ResolvedEffect R C Prm)) (β : Prm → Entity)
    (F' : Entity) (inSchemas : Bool) :
    (allC (certChecks O F es β F' inSchemas)).2 =
      decide (inSchemas = true ∧ NominalInputs es O (traceBOf es β) β F ∧
        traceBOf es β ⊆ Issued F F') := by
  rw [allC_snd, Bool.eq_iff_iff, decide_eq_true_iff]
  simp only [certChecks, List.all_cons, List.all_append, List.all_map, List.all_flatMap,
    Bool.and_eq_true, List.all_eq_true, Function.comp_apply, decide_eq_true_eq,
    Finset.mem_sort, List.all_nil, Bool.and_true]
  rw [NominalInputs, injOn_iff_createPair, FrontierAt, FreshAt, Finset.subset_iff]
  constructor
  · rintro ⟨⟨⟨⟨⟨hs, hf, hl⟩, hb⟩, hB⟩, hp⟩, hi⟩
    exact ⟨hs, ⟨⟨hf.1, hf.2, hl⟩, hb, hB, hp⟩, fun x hx => hi x hx⟩
  · rintro ⟨hs, ⟨⟨hf1, hf2, hl⟩, hb, hB, hp⟩, hi⟩
    exact ⟨⟨⟨⟨⟨hs, ⟨hf1, hf2⟩, hl⟩, hb⟩, hB⟩, hp⟩, fun x hx => hi hx⟩

/-- A result binding: charge its schema, binding, and certificate test at its
counted work (`certChecks`), then walk its tables. -/
def betaStep (o : Ops E V m) (act : PlannedAction A Prm) (vs : List Entity)
    (F' : Entity) (acc : List (SuccTuple R C Prm A)) (β : Prm → Entity) :
    m (List (SuccTuple R C Prm A)) :=
  o.bind (o.call ⟨(allC (certChecks O F (reg.effects act.affordance β vs) β F'
        (decide (reg.effects act.affordance β vs ∈ sc.schemas)))).1,
      .ok (decide (reg.effects act.affordance β vs ∈ sc.schemas ∧
        NominalInputs (reg.effects act.affordance β vs) O
          (traceBOf (reg.effects act.affordance β vs) β) β F ∧
        traceBOf (reg.effects act.affordance β vs) β ⊆ Issued F F'))⟩) fun ok =>
    if ok = true then
      o.foldM (tabStep ord idComp alias_of controls focus mt O o
          (reg.effects act.affordance β vs) act β F')
        (tabsOn ord.rels ord.comps
          (Uset O (traceBOf (reg.effects act.affordance β vs) β))
          (Vset O (traceBOf (reg.effects act.affordance β vs) β)
            (reg.effects act.affordance β vs))) acc
    else o.ret acc

/-- C-D3.9 at one label: charge the mode test, the resolution at one unit
per input (`resolveArgsC`), and the applicability and exclusion test at its
counted work (`appC`), then walk the
frontier choices and the result bindings. Every loop iteration is charged by
`Ops.foldM`, so no rejected candidate is scanned without a charge. -/
def enumLabel (o : Ops E V m) (acc : List (SuccTuple R C Prm A))
    (act : PlannedAction A Prm) : m (List (SuccTuple R C Prm A)) :=
  o.bind (o.call (Call.unit (reg.modeAdmitted act.affordance))) fun ok =>
    if ok = true then
      o.bind (o.call ⟨(resolveArgsC bnd act.inputs).1, .ok (resolveAction act bnd)⟩)
          fun r =>
        r.elim (o.ret acc) fun vs =>
          o.bind (o.call ⟨(appC reg O sc.actor act vs sc.X).1,
              .ok (decide (applicable reg O sc.actor act vs ∧
                ¬Excluded sc.X (act.affordance, sc.actor, vs)))⟩) fun ok' =>
            if ok' = true then
              o.foldM (fun acc F' =>
                  o.foldM (betaStep reg sc ord idComp alias_of controls focus mt O F o
                    act vs F') (betaList sc ord) acc)
                (frontiers F sc.M) acc
            else o.ret acc
    else o.ret acc

/-- C-D3.9 at one state: every label in the order's label order. -/
def enumSucc (o : Ops E V m) : m (List (SuccTuple R C Prm A)) :=
  o.foldM (enumLabel reg sc ord idComp alias_of controls focus mt O F bnd o) ord.acts []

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

omit [DecidableEq Prm] [DecidableEq A] in
theorem tabStep_out (es : List (ResolvedEffect R C Prm)) (act : PlannedAction A Prm)
    (β : Prm → Entity) (F' : Entity) (acc : List (SuccTuple R C Prm A))
    (t : Tabulated R C (Uset O (traceBOf es β)) (Vset O (traceBOf es β) es)) :
    (tabStep ord idComp alias_of controls focus mt O (runOps : Ops E V (Run E V)) es act β
      F' acc t).out = .ok (acc ++ tabOut idComp alias_of controls focus mt O es act β F' t) := by
  unfold tabStep tabOut
  rw [out_bind_ok]
  by_cases hv : validTab idComp alias_of controls focus es mt O (traceBOf es β) β
      (Tabulated.ofTab _ _ t)
  · rw [ite_eq_left (decide_eq_true hv), ite_eq_left hv, out_bind_unit]
    rfl
  · rw [ite_eq_right (by simpa using hv), ite_eq_right hv, List.append_nil]
    rfl

omit [DecidableEq A] in
theorem betaStep_out (act : PlannedAction A Prm) (vs : List Entity) (F' : Entity)
    (acc : List (SuccTuple R C Prm A)) (β : Prm → Entity) :
    (betaStep reg sc ord idComp alias_of controls focus mt O F
      (runOps : Ops E V (Run E V)) act vs F' acc β).out =
      .ok (acc ++ betaOut reg sc ord idComp alias_of controls focus mt O F act vs F' β) := by
  unfold betaStep betaOut
  rw [out_bind_ok]
  by_cases hv : reg.effects act.affordance β vs ∈ sc.schemas ∧
      NominalInputs (reg.effects act.affordance β vs) O
        (traceBOf (reg.effects act.affordance β vs) β) β F ∧
      traceBOf (reg.effects act.affordance β vs) β ⊆ Issued F F'
  · rw [ite_eq_left (decide_eq_true hv), ite_eq_left hv]
    exact foldM_out_append _ _ (tabStep_out ord idComp alias_of controls focus mt O _ act β F')
      _ acc
  · rw [ite_eq_right (by simpa using hv), ite_eq_right hv, List.append_nil]
    rfl

theorem enumLabel_out (acc : List (SuccTuple R C Prm A)) (act : PlannedAction A Prm) :
    (enumLabel reg sc ord idComp alias_of controls focus mt O F bnd
      (runOps : Ops E V (Run E V)) acc act).out =
      .ok (acc ++ labelOut reg sc ord idComp alias_of controls focus mt O F bnd act) := by
  unfold enumLabel labelOut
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
          refine foldM_out_append _ _ (fun acc F' => ?_) _ acc
          exact foldM_out_append _ _
            (betaStep_out reg sc ord idComp alias_of controls focus mt O F act vs F') _ acc
        · rw [ite_eq_right (by simpa using ha), ite_eq_right ha, List.append_nil]
          rfl

theorem enumSucc_out :
    (enumSucc reg sc ord idComp alias_of controls focus mt O F bnd
      (runOps : Ops E V (Run E V))).out =
      .ok (succOut reg sc ord idComp alias_of controls focus mt O F bnd) := by
  unfold enumSucc succOut
  rw [foldM_out_append _ _
    (enumLabel_out reg sc ord idComp alias_of controls focus mt O F bnd), List.nil_append]

/-! ### The emitted lists are exactly the C-D3.9 successor set -/

/-- C-D3.9 at one label: for a label of the scope, the procedure's output is
exactly the label's part of the enumerated successor set. -/
theorem mem_labelOut (hcov : ord.Covers sc) {act : PlannedAction A Prm}
    (hact : act ∈ sc.acts) (y : SuccTuple R C Prm A) :
    y ∈ labelOut reg sc ord idComp alias_of controls focus mt O F bnd act ↔
      y ∈ succSetL reg sc idComp alias_of controls focus mt O F bnd ∧ y.2.1 = act := by
  obtain ⟨hr, hc, hq, _⟩ := hcov
  constructor
  · intro hy
    unfold labelOut at hy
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
        refine ⟨⟨⟨⟨reg.effects act.affordance β vs, hb.1⟩, ⟨act, hact⟩,
          ⟨β, (mem_betaList hq β).mp hβ⟩, ⟨F', mem_frontiers.mp hF'⟩, t⟩,
          ⟨⟨vs, hres, rfl, happ.1, happ.2⟩, hm, hb.2.1, hb.2.2,
            (validTab_iff idComp alias_of controls focus _ mt O _ β t).mp hv⟩, rfl⟩, rfl⟩
  · rintro ⟨⟨c, hem, rfl⟩, hact⟩
    rcases c with ⟨⟨es, hes⟩, ⟨act', hact'⟩, b, ⟨F', hF'⟩, t⟩
    change act' = act at hact
    subst hact
    obtain ⟨⟨vs, hres, hesEq, happ, hex⟩, hm, hin, hB, hv⟩ := hem
    obtain ⟨β, hβ⟩ := b
    dsimp only at hesEq hres happ hex hm hin hB hv
    subst hesEq
    unfold labelOut
    rw [ite_eq_left hm, hres]
    simp only [Option.elim]
    rw [ite_eq_left ⟨happ, hex⟩]
    refine List.mem_flatMap.mpr ⟨F', mem_frontiers.mpr hF', List.mem_flatMap.mpr
      ⟨β, (mem_betaList hq β).mpr hβ, ?_⟩⟩
    unfold betaOut
    rw [ite_eq_left ⟨hes, hin, hB⟩]
    refine List.mem_flatMap.mpr ⟨t, mem_tabsOn hr hc t, ?_⟩
    unfold tabOut
    rw [ite_eq_left ((validTab_iff idComp alias_of controls focus _ mt O _ β t).mpr hv)]
    exact List.mem_singleton_self _

/-- C-D3.9 and C-T3.5 (termination and exactness): the procedure's output,
as a set, is the enumerated successor set. Termination is the totality of
`enumSucc`, a structural fold over finite lists. -/
theorem mem_succOut (hcov : ord.Covers sc) (y : SuccTuple R C Prm A) :
    y ∈ succOut reg sc ord idComp alias_of controls focus mt O F bnd ↔
      y ∈ succSetL reg sc idComp alias_of controls focus mt O F bnd := by
  unfold succOut
  rw [List.mem_flatMap]
  constructor
  · rintro ⟨act, hact, hy⟩
    exact ((mem_labelOut reg sc ord idComp alias_of controls focus mt O F bnd hcov
      ((hcov.2.2.2 act).mp hact) y).mp hy).1
  · rintro ⟨c, hc, rfl⟩
    exact ⟨c.2.1.1, (hcov.2.2.2 _).mpr c.2.1.2,
      (mem_labelOut reg sc ord idComp alias_of controls focus mt O F bnd hcov c.2.1.2 _).mpr
        ⟨⟨c, hc, rfl⟩, rfl⟩⟩

/-! ### The meter (D4.5) -/

theorem meterOf_optionElim {α β : Type} (r : Option α) (p : Run E V β)
    (q : α → Run E V β) :
    meterOf (r.elim p q) = r.elim (meterOf p) fun a => meterOf (q a) := by
  cases r <;> rfl

omit [DecidableEq Prm] [DecidableEq A] in
theorem meterOf_tabStep (es : List (ResolvedEffect R C Prm)) (act : PlannedAction A Prm)
    (β : Prm → Entity) (F' : Entity) (acc : List (SuccTuple R C Prm A))
    (t : Tabulated R C (Uset O (traceBOf es β)) (Vset O (traceBOf es β) es)) :
    meterOf (tabStep ord idComp alias_of controls focus mt O (runOps : Ops E V (Run E V))
      es act β F' acc t) =
      tabStep ord idComp alias_of controls focus mt O (meterOps : Ops E V (Meter E))
        es act β F' acc t := by
  simp only [tabStep, meterOf_bind, meterOf_call, meterOf_ite, meterOf_ret]

omit [DecidableEq A] in
theorem meterOf_betaStep (act : PlannedAction A Prm) (vs : List Entity) (F' : Entity)
    (acc : List (SuccTuple R C Prm A)) (β : Prm → Entity) :
    meterOf (betaStep reg sc ord idComp alias_of controls focus mt O F
      (runOps : Ops E V (Run E V)) act vs F' acc β) =
      betaStep reg sc ord idComp alias_of controls focus mt O F
        (meterOps : Ops E V (Meter E)) act vs F' acc β := by
  simp only [betaStep, meterOf_bind, meterOf_call, meterOf_ite, meterOf_ret,
    meterOf_foldM, meterOf_tabStep]

theorem meterOf_enumLabel (acc : List (SuccTuple R C Prm A)) (act : PlannedAction A Prm) :
    meterOf (enumLabel reg sc ord idComp alias_of controls focus mt O F bnd
      (runOps : Ops E V (Run E V)) acc act) =
      enumLabel reg sc ord idComp alias_of controls focus mt O F bnd
        (meterOps : Ops E V (Meter E)) acc act := by
  simp only [enumLabel, meterOf_bind, meterOf_call, meterOf_ite, meterOf_ret,
    meterOf_optionElim, meterOf_foldM, meterOf_betaStep]

theorem meterOf_enumSucc :
    meterOf (enumSucc reg sc ord idComp alias_of controls focus mt O F bnd
      (runOps : Ops E V (Run E V))) =
      enumSucc reg sc ord idComp alias_of controls focus mt O F bnd
        (meterOps : Ops E V (Meter E)) := by
  simp only [enumSucc, meterOf_foldM, meterOf_enumLabel]

/-- D4.5 (atomic call): one call that charges the procedure's counted work
and then yields its outcome meters exactly as the procedure charging each
operation in turn. A budget below the count is exhausted, and a budget at or
above it gives the run's outcome, error or list. -/
theorem enumLabel_atomic (acc : List (SuccTuple R C Prm A)) (act : PlannedAction A Prm) :
    (meterOps : Ops E V (Meter E)).call
        ⟨(enumLabel reg sc ord idComp alias_of controls focus mt O F bnd
            (runOps : Ops E V (Run E V)) acc act).work,
          (enumLabel reg sc ord idComp alias_of controls focus mt O F bnd
            (runOps : Ops E V (Run E V)) acc act).out⟩ =
      enumLabel reg sc ord idComp alias_of controls focus mt O F bnd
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
      ⟨(reparentWalkC f D n t).1, [], .ok (reparentWalkC f D n t).2⟩
  | 0, _ => rfl
  | n + 1, t => by
      by_cases ht : t ∈ D
      · rcases hf : f t with _ | t'
        · simp [reparentWalkM, runOps_bind, runOps_call, runOps_ret, runBind,
            reparentWalkC, ht, hf]
        · simp [reparentWalkM, runOps_bind, runOps_call, runBind, reparentWalkC, ht, hf,
            reparentWalkM_run f D n t']
          omega
      · simp [reparentWalkM, runOps_bind, runOps_call, runOps_ret, runBind, reparentWalkC, ht]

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
  unfold repairTargetM repairTargetC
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
      ⟨(predScanC P t us st).1, [], .ok (predScanC P t us st).2⟩
  | [], _ => rfl
  | s :: ss, st => by
      by_cases hp : P s = some t
      · by_cases hs : s ∈ st.1
        · simp [predScanM, runOps_bind, runOps_call, runBind, predScanC, hp, hs,
            predScanM_run P t ss]
          omega
        · simp [predScanM, runOps_bind, runOps_call, runBind, predScanC, hp, hs, Call.tick,
            predScanM_run P t ss]
          omega
      · simp [predScanM, runOps_bind, runOps_call, runBind, predScanC, hp,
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
      ⟨(relScanC mt P us t rels st).1, [], .ok (relScanC mt P us t rels st).2⟩
  | [], _ => rfl
  | r :: rs, st => by
      by_cases hr : (mt r).cascade = Cascade.despawnSources
      · simp [relScanM, runOps_bind, runOps_call, runBind, relScanC, hr, predScanM_run,
          relScanM_run mt P us t rs]
        omega
      · simp [relScanM, runOps_bind, runOps_call, runBind, relScanC, hr,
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
      ⟨(closeLoopC rels mt P us n st).1, [], .ok (closeLoopC rels mt P us n st).2⟩
  | 0, _ => rfl
  | _ + 1, (_, []) => rfl
  | n + 1, (D, t :: pend) => by
      simp [closeLoopM, runOps_bind, runOps_call, runBind, closeLoopC, Call.tick,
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
    ∀ us st, rootsM (runOps : Ops E V (Run E V)) idComp es us st =
      ⟨(rootsC idComp es us st).1, [], .ok (rootsC idComp es us st).2⟩
  | [], _ => rfl
  | s :: ss, st => by
      by_cases hs : (rootC idComp es s).2 = true
      · have hs' := hs
        rw [rootC] at hs'
        simp [rootsM, runOps_bind, runOps_call, runBind, rootsC, Call.tick, anyM_run, hs, hs',
          rootsM_run idComp es ss]
        rw [rootC]
        omega
      · have hs' := hs
        rw [rootC] at hs'
        simp [rootsM, runOps_bind, runOps_call, runBind, rootsC, Call.tick, anyM_run, hs, hs',
          rootsM_run idComp es ss]
        rw [rootC]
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
  simp [closureWLM, closureWL, runOps_bind, runBind, rootsM_run, closeLoopM_run]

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

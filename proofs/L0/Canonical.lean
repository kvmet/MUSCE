/-
  Layer 0 allocation canonicalization: C-T3.6 of
  `docs/proofs/affordance-planning/03-representation-proof.md`, the restricted
  form of D4.7 obligation 1. A modeled route from the root that reaches the
  goal has a route with the same length, labels, and cost whose every step
  allocates no temporaries and gives its Create results the next identities.

  A disagreement between these definitions and the specification is a bug in
  this file; the specification is ground truth.

  - C-T3.6 `createSlots`, `TraceStep.Canonical`, `PlanQuery.NamedBelow`,
    `PlanQuery.GateBlind`, `cT3_6_canonical`
  - the whole-trace transport: `exists_equiv_map_eq`, `relocStep`, `relocate`,
    `relocate_certified`, `storeOfSteps_relocate`, `lastO_relocate`
  - the schema boundary under a moved environment: `schemaEnv_map`,
    `resolveEffects_cov`, `schemaGuards_cov`
-/
import L0.Plan

set_option linter.unusedSectionVars false

namespace L0

section Canonical

variable {R C Prm L A Au : Type} [Fintype R] [Fintype C] [Fintype Prm] [Fintype A]
  [DecidableEq R] [DecidableEq C] [DecidableEq Prm] [DecidableEq L] [DecidableEq A]
  {cont : R} {mark : C}

/-! ## Canonical steps -/

/-- The identities a step's Create results take, each once, in the order of
their last Create effect. When no Create parameter repeats, this list is
`createVals` itself. -/
def createSlots (s : TraceStep R C Prm A) : List Entity :=
  (createVals s.es s.β).dedup

/-- C-T3.6: a canonical step allocates no temporaries and gives its Create
results the next identities: `F' = F + |B|`, and its Create values are
`F, F + 1, ..., F' - 1` in order. -/
def TraceStep.Canonical (s : TraceStep R C Prm A) : Prop :=
  s.F' = s.F + (createSlots s).length ∧
    createSlots s = List.range' s.F (createSlots s).length

/-- A Create value of a certified step lies in the step's issued interval. -/
theorem mem_issued_of_mem_createSlots {idComp : C} {alias_of : R → Option C}
    {controls focus : R} {mt : R → RelMeta} {s : TraceStep R C Prm A}
    (hs : stepOk idComp alias_of controls focus cont mark mt s) {x : Entity}
    (hx : x ∈ createSlots s) : x ∈ Issued s.F s.F' :=
  hs.2.2 (List.mem_toFinset.mpr (List.mem_dedup.mp hx))

/-- A certified step issues at least as many identities as it has Create
values. -/
theorem length_createSlots_le {idComp : C} {alias_of : R → Option C}
    {controls focus : R} {mt : R → RelMeta} {s : TraceStep R C Prm A}
    (hs : stepOk idComp alias_of controls focus cont mark mt s) :
    (createSlots s).length ≤ s.F' - s.F := by
  show (createVals s.es s.β).dedup.length ≤ _
  rw [← List.toFinset_card_of_nodup (List.nodup_dedup _), ← Nat.card_Ico]
  exact Finset.card_le_card fun x hx =>
    mem_issued_of_mem_createSlots hs (List.mem_toFinset.mp hx)

/-! ## One bijection for a whole trace -/

/-- Two duplicate-free lists of equal length are related by a bijection that
maps the first onto the second in order and fixes every identity in
neither. -/
theorem exists_equiv_map_eq : ∀ (l t : List Entity), l.Nodup → t.Nodup →
    l.length = t.length →
    ∃ σ : Entity ≃ Entity, l.map σ = t ∧ ∀ x, x ∉ l → x ∉ t → σ x = x
  | [], [], _, _, _ => ⟨Equiv.refl _, rfl, fun _ _ _ => rfl⟩
  | [], _ :: _, _, _, h => absurd h (by simp)
  | _ :: _, [], _, _, h => absurd h (by simp)
  | a :: l, b :: t, hl, ht, hlen => by
      obtain ⟨σ, hmap, hfix⟩ := exists_equiv_map_eq l t (List.nodup_cons.mp hl).2
        (List.nodup_cons.mp ht).2 (by simpa using hlen)
      have ha : a ∉ l := (List.nodup_cons.mp hl).1
      have hb : b ∉ t := (List.nodup_cons.mp ht).1
      refine ⟨σ.trans (Equiv.swap (σ a) b), ?_, fun x hxl hxt => ?_⟩
      · rw [List.map_cons, Equiv.trans_apply, Equiv.swap_apply_left, ← hmap]
        refine congrArg (b :: ·) (List.map_congr_left fun x hx => ?_)
        have hxa : x ≠ a := fun hxa => ha (hxa ▸ hx)
        have hxt : σ x ∈ t := by
          rw [← hmap]
          exact List.mem_map_of_mem hx
        rw [Equiv.trans_apply, Equiv.swap_apply_of_ne_of_ne
          (fun h => hxa (σ.injective h)) (fun h => hb (by rw [← h]; exact hxt))]
      · have hx : σ x = x := hfix x (fun h => hxl (List.mem_cons_of_mem a h))
          (fun h => hxt (List.mem_cons_of_mem b h))
        have h1 : x ≠ σ a := fun h => hxl (by
          have hxa : σ x = σ a := by rw [hx]; exact h
          rw [σ.injective hxa]
          exact List.mem_cons_self)
        have h2 : x ≠ b := fun h => hxt (by rw [h]; exact List.mem_cons_self)
        rw [Equiv.trans_apply, hx, Equiv.swap_apply_of_ne_of_ne h1 h2]

/-- A bijection that fixes every identity at or above `maxIdentity` keeps the
identity space `I`. -/
theorem mem_identities_map {σ : Entity ≃ Entity}
    (hσ : ∀ e, maxIdentity ≤ e → σ e = e) {x : Entity} (hx : x ∈ identities) :
    σ x ∈ identities := by
  simp only [identities, Finset.mem_Icc] at hx ⊢
  refine ⟨Nat.zero_le _, Nat.le_of_not_lt fun hlt => ?_⟩
  have h := hσ (σ x) (Nat.le_of_lt hlt)
  have hxx : σ x = x := σ.injective h
  rw [hxx] at hlt
  exact absurd hx.2 (Nat.not_le_of_lt hlt)

/-- An observation whose live identities a bijection fixes is its own
transport, when it is supported and its relation targets are live. -/
theorem Observation.map_eq_of_fixes_live {O : Observation R C} {σ : Entity ≃ Entity}
    (hS : O.Supported) (hT : O.liveTargets) (hfix : ∀ e ∈ O.live, σ e = e) :
    Observation.map σ O = O := by
  have hsym : ∀ e ∈ O.live, σ.symm e = e := fun e he => fixes_symm σ O.live hfix e he
  have hnot : ∀ j, j ∉ O.live → σ.symm j ∉ O.live := fun j hj h => hj (by
    have hj' := hfix _ h
    rw [Equiv.apply_symm_apply] at hj'
    rw [hj']
    exact h)
  apply Observation.ext
  · exact image_fix σ O.live hfix
  · funext r j
    show (O.relTarget r (σ.symm j)).map σ = O.relTarget r j
    by_cases hj : j ∈ O.live
    · rw [hsym j hj]
      rcases ht : O.relTarget r j with _ | t
      · rfl
      · rw [Option.map_some, hfix t (hT r j t ht)]
    · rw [hS.1 r _ (hnot j hj), hS.1 r j hj, Option.map_none]
  · funext c j
    show O.componentRead c (σ.symm j) = O.componentRead c j
    by_cases hj : j ∈ O.live
    · rw [hsym j hj]
    · rw [Bool.eq_false_iff.mpr (hS.2 c _ (hnot j hj)), Bool.eq_false_iff.mpr (hS.2 c j hj)]

/-! ## The relocated trace

Every step moves by one bijection `σ`: its effects, binding, and states. Its
frontiers are replaced by the canonical ones, so each step advances the
frontier by exactly its Create values. -/

/-- One step moved by `σ` and placed at frontier `f`. -/
def relocStep (σ : Entity ≃ Entity) (f : Entity) (s : TraceStep R C Prm A) :
    TraceStep R C Prm A :=
  { act := s.act
    es := mapEffects σ s.es
    β := σ ∘ s.β
    O := Observation.map σ s.O
    O' := Observation.map σ s.O'
    F := f
    F' := f + (createSlots s).length }

/-- A trace moved by `σ` from frontier `f`. -/
def relocate (σ : Entity ≃ Entity) : Entity → List (TraceStep R C Prm A) →
    List (TraceStep R C Prm A)
  | _, [] => []
  | f, s :: rest => relocStep σ f s :: relocate σ (f + (createSlots s).length) rest

theorem createSlots_relocStep (σ : Entity ≃ Entity) (f : Entity) (s : TraceStep R C Prm A) :
    createSlots (relocStep σ f s) = (createSlots s).map σ := by
  show (createVals (mapEffects σ s.es) (σ ∘ s.β)).dedup = (createVals s.es s.β).dedup.map σ
  rw [createVals_mapEffects, createVals_comp, List.dedup_map_of_injective σ.injective]

theorem traceBOf_relocStep (σ : Entity ≃ Entity) (f : Entity) (s : TraceStep R C Prm A) :
    traceBOf (relocStep σ f s).es (relocStep σ f s).β = (traceBOf s.es s.β).image σ := by
  show (createVals (mapEffects σ s.es) (σ ∘ s.β)).toFinset = _
  rw [createVals_mapEffects, createVals_comp, toFinset_map]
  rfl

theorem length_relocate (σ : Entity ≃ Entity) :
    ∀ (f : Entity) (steps : List (TraceStep R C Prm A)),
      (relocate σ f steps).length = steps.length
  | _, [] => rfl
  | _, _ :: rest => congrArg (· + 1) (length_relocate σ _ rest)

theorem mem_relocate (σ : Entity ≃ Entity) :
    ∀ (f : Entity) (steps : List (TraceStep R C Prm A)) (t : TraceStep R C Prm A),
      t ∈ relocate σ f steps → ∃ s ∈ steps, ∃ g, t = relocStep σ g s
  | _, [], _, h => absurd h List.not_mem_nil
  | f, s :: rest, t, h => by
      rcases List.mem_cons.mp h with rfl | h
      · exact ⟨s, List.mem_cons_self, f, rfl⟩
      · obtain ⟨s', hs', g, rfl⟩ := mem_relocate σ _ rest t h
        exact ⟨s', List.mem_cons_of_mem s hs', g, rfl⟩

theorem getLt_relocate (σ : Entity ≃ Entity) :
    ∀ (steps : List (TraceStep R C Prm A)) (f : Entity) (i : Nat)
      (h : i < (relocate σ f steps).length) (h' : i < steps.length),
      ∃ g, getLt (relocate σ f steps) i h = relocStep σ g (getLt steps i h')
  | [], _, _, _, h' => absurd h' (Nat.not_lt_zero _)
  | _ :: _, f, 0, _, _ => ⟨f, rfl⟩
  | _ :: rest, _, i + 1, h, h' =>
      getLt_relocate σ rest _ i (by simpa [relocate] using h) (by simpa using h')

theorem take_relocate (σ : Entity ≃ Entity) :
    ∀ (n : Nat) (f : Entity) (steps : List (TraceStep R C Prm A)),
      (relocate σ f steps).take n = relocate σ f (steps.take n)
  | 0, _, _ => rfl
  | _ + 1, _, [] => rfl
  | n + 1, f, s :: rest =>
      congrArg (relocStep σ f s :: ·) (take_relocate σ n _ rest)

theorem relocate_occ (reg : Registry R C Prm A) (σ : Entity ≃ Entity) :
    ∀ (f : Entity) (steps : List (TraceStep R C Prm A)),
      (relocate σ f steps).map (fun t => occOf (reg.resultSig t.act.affordance) t.β) =
        (steps.map fun t => occOf (reg.resultSig t.act.affordance) t.β).map
          (mapOccurrence σ)
  | _, [] => rfl
  | _, s :: rest =>
      congrArg₂ List.cons (mapOccurrence_occOf σ (reg.resultSig s.act.affordance) s.β).symm
        (relocate_occ reg σ _ rest)

/-- The relocated trace's prefix stores are the original stores moved by
`σ`: a store reads only labels and bindings. -/
theorem storeOfSteps_relocate (reg : Registry R C Prm A) (σ : Entity ≃ Entity) (f : Entity)
    (steps : List (TraceStep R C Prm A)) (n : Nat) :
    storeOfSteps reg (relocate σ f steps) n = mapBnd σ (storeOfSteps reg steps n) := by
  unfold storeOfSteps
  rw [take_relocate, relocate_occ, storeOf_map']

theorem lastO_relocate (σ : Entity ≃ Entity) :
    ∀ (O : Observation R C) (f : Entity) (steps : List (TraceStep R C Prm A)),
      lastO (Observation.map σ O) (relocate σ f steps) = Observation.map σ (lastO O steps)
  | _, _, [] => rfl
  | _, _, s :: rest => lastO_relocate σ s.O' _ rest

theorem labelsOf_relocate (σ : Entity ≃ Entity) :
    ∀ (f : Entity) (steps : List (TraceStep R C Prm A)),
      labelsOf (relocate σ f steps) = labelsOf steps
  | _, [] => rfl
  | _, s :: rest => congrArg (s.act :: ·) (labelsOf_relocate σ _ rest)

/-- C-T3.6 (transition component): a chained trace of certified steps,
relocated by a bijection that keeps each moved head state below the new
frontier and maps the trace's Create values in order onto consecutive slots
from `f`, is a chained trace of certified canonical steps from the moved
initial state at frontier `f`. -/
theorem relocate_certified (idComp : C) (alias_of : R → Option C) (controls focus : R)
    (mt : R → RelMeta) (σ : Entity ≃ Entity) :
    ∀ (steps : List (TraceStep R C Prm A)) (O : Observation R C) (F f : Entity),
      chain O F steps → (∀ s ∈ steps, stepOk idComp alias_of controls focus cont mark mt s) →
      1 ≤ f → f ≤ F → (∀ e ∈ O.live, σ e < f) →
      (steps.flatMap createSlots).map σ =
        List.range' f (steps.flatMap createSlots).length →
      chain (Observation.map σ O) f (relocate σ f steps) ∧
        ∀ t ∈ relocate σ f steps,
          stepOk idComp alias_of controls focus cont mark mt t ∧ t.Canonical
  | [], _, _, _, _, _, _, _, _, _ => ⟨trivial, fun _ h => absurd h List.not_mem_nil⟩
  | s :: rest, O, F, f, hc, hok, hf1, hfF, hlive, hslots => by
      obtain ⟨hO, hF, hc'⟩ := hc
      have hs := hok s List.mem_cons_self
      have hfront := hs.1.1.1.1
      have hcert := hs.2.1
      rw [List.flatMap_cons, List.map_append, List.length_append,
        ← List.range'_append] at hslots
      obtain ⟨hhead, htail⟩ := List.append_inj hslots (by simp)
      have hn := length_createSlots_le hs
      have hslot : ∀ x ∈ createSlots s, f ≤ σ x ∧ σ x < f + (createSlots s).length :=
        fun x hx => List.mem_range'_1.mp (hhead ▸ List.mem_map_of_mem hx)
      have hle : f + (createSlots s).length ≤ s.F' := by
        have := hcert.1
        rw [hF] at this hn
        simp only [Entity] at *
        omega
      have hok0 : stepOk idComp alias_of controls focus cont mark mt (relocStep σ f s) := by
        show NominalCertified idComp alias_of controls focus cont mark (mapEffects σ s.es) mt
          (Observation.map σ s.O) (traceBOf (relocStep σ f s).es (relocStep σ f s).β)
          (σ ∘ s.β) (Observation.map σ s.O') f (f + (createSlots s).length)
        rw [traceBOf_relocStep]
        refine nominalCertified_cov σ hs ⟨hf1, ?_, ?_⟩ ⟨Nat.le_add_right _ _, ?_⟩ ?_
        · rw [hF] at hfront
          exact Nat.le_trans hfF hfront.2.1
        · intro e he
          obtain ⟨e0, he0, rfl⟩ := Finset.mem_image.mp he
          exact hlive e0 (hO ▸ he0)
        · exact Nat.le_trans hle hcert.2
        · intro y hy
          obtain ⟨x, hx, rfl⟩ := Finset.mem_image.mp hy
          exact Finset.mem_Ico.mpr
            (hslot x (List.mem_dedup.mpr (List.mem_toFinset.mp hx)))
      have hcan0 : (relocStep σ f s).Canonical := by
        unfold TraceStep.Canonical
        rw [createSlots_relocStep, List.length_map]
        exact ⟨rfl, hhead⟩
      have hlive' : ∀ e ∈ s.O'.live, σ e < f + (createSlots s).length := by
        intro e he
        rcases Finset.mem_union.mp (hs.1.1.2.2 he) with hl | hb
        · exact Nat.lt_of_lt_of_le (hlive e (hO ▸ hl)) (Nat.le_add_right _ _)
        · exact (hslot e (List.mem_dedup.mpr (List.mem_toFinset.mp hb))).2
      rw [Nat.one_mul] at htail
      obtain ⟨hchain, hrest⟩ := relocate_certified idComp alias_of controls focus mt σ rest
        s.O' s.F' (f + (createSlots s).length) hc'
        (fun x hx => hok x (List.mem_cons_of_mem s hx)) (Nat.le_trans hf1 (Nat.le_add_right _ _))
        hle hlive' htail
      refine ⟨⟨by show Observation.map σ s.O = _; rw [hO], rfl, hchain⟩, fun t ht => ?_⟩
      rcases List.mem_cons.mp ht with rfl | ht
      · exact ⟨hok0, hcan0⟩
      · exact hrest t ht

/-- Each step of a relocated trace has a final frontier at most that of an
original step, when relocation starts at or below the original frontier: a
certified step issues at least as many identities as it has Create values. -/
theorem relocate_frontier_le (idComp : C) (alias_of : R → Option C) (controls focus : R)
    (mt : R → RelMeta) (σ : Entity ≃ Entity) :
    ∀ (steps : List (TraceStep R C Prm A)) (O : Observation R C) (F f : Entity),
      chain O F steps → (∀ s ∈ steps, stepOk idComp alias_of controls focus cont mark mt s) →
      f ≤ F → ∀ t ∈ relocate σ f steps, ∃ s ∈ steps, t.F' ≤ s.F'
  | [], _, _, _, _, _, _, _, h => absurd h List.not_mem_nil
  | s :: rest, _, F, f, hc, hok, hfF, t, ht => by
      obtain ⟨-, hF, hc'⟩ := hc
      have hs := hok s List.mem_cons_self
      have hn := length_createSlots_le hs
      have hle : f + (createSlots s).length ≤ s.F' := by
        have := hs.2.1.1
        rw [hF] at this hn
        simp only [Entity] at *
        omega
      rcases List.mem_cons.mp ht with rfl | ht
      · exact ⟨s, List.mem_cons_self, hle⟩
      · obtain ⟨x, hx, hxle⟩ := relocate_frontier_le idComp alias_of controls focus mt σ rest
          s.O' s.F' _ hc' (fun x hx => hok x (List.mem_cons_of_mem s hx)) hle t ht
        exact ⟨x, List.mem_cons_of_mem s hx, hxle⟩

/-- The Create values of a chained trace of certified steps are pairwise
distinct and lie between the initial frontier and `maxIdentity`. -/
theorem createSlots_trace (idComp : C) (alias_of : R → Option C) (controls focus : R)
    (mt : R → RelMeta) :
    ∀ (steps : List (TraceStep R C Prm A)) (O : Observation R C) (F : Entity),
      chain O F steps → (∀ s ∈ steps, stepOk idComp alias_of controls focus cont mark mt s) →
      (steps.flatMap createSlots).Nodup ∧
        ∀ x ∈ steps.flatMap createSlots, F ≤ x ∧ x < maxIdentity
  | [], _, _, _, _ => ⟨List.nodup_nil, fun _ h => absurd h List.not_mem_nil⟩
  | s :: rest, _, F, hc, hok => by
      obtain ⟨-, hF, hc'⟩ := hc
      have hs := hok s List.mem_cons_self
      obtain ⟨hnd, hbd⟩ := createSlots_trace idComp alias_of controls focus mt rest s.O' s.F'
        hc' fun x hx => hok x (List.mem_cons_of_mem s hx)
      have hhead : ∀ x ∈ createSlots s, F ≤ x ∧ x < s.F' := fun x hx => by
        have := Finset.mem_Ico.mp (mem_issued_of_mem_createSlots hs hx)
        rw [hF] at this
        exact this
      have hcert := hs.2.1
      rw [List.flatMap_cons]
      refine ⟨List.nodup_append.mpr ⟨List.nodup_dedup _, hnd, fun a ha b hb hab => ?_⟩,
        fun x hx => ?_⟩
      · have h1 := (hhead a ha).2
        have h2 := (hbd b hb).1
        simp only [Entity] at *
        omega
      · rcases List.mem_append.mp hx with hx | hx
        · exact ⟨(hhead x hx).1, Nat.lt_of_lt_of_le (hhead x hx).2 hcert.2⟩
        · have h1 := (hbd x hx).1
          have h2 := hcert.1
          rw [hF] at h2
          exact ⟨Nat.le_trans h2 h1, (hbd x hx).2⟩

/-! ## The schema boundary under a moved environment -/

theorem getD_map_zero {σ : Entity ≃ Entity} (h0 : σ 0 = 0) (l : List Entity) (n : Nat) :
    (l.map σ).getD n 0 = σ (l.getD n 0) := by
  conv_lhs => rw [← h0]
  exact List.getD_map l 0 σ

/-- An occurrence environment with its actor, inputs, and results moved by `σ`
is the moved environment, when `σ` fixes the default input value. -/
theorem schemaEnv_map {α : Schema R C Prm L Au} {actor : Entity} {vs : List Entity}
    {β : Prm → Entity} (σ : Entity ≃ Entity) (h0 : σ 0 = 0) :
    schemaEnv α (σ actor) (vs.map σ) (σ ∘ β) = (schemaEnv α actor vs β).map σ := by
  show (⟨σ actor, fun q => (vs.map σ).getD (List.idxOf q α.inputOrder) 0, σ ∘ β⟩ : Env Prm) =
    ⟨σ actor, σ ∘ fun q => vs.getD (List.idxOf q α.inputOrder) 0, σ ∘ β⟩
  congr 1
  funext q
  exact getD_map_zero h0 vs _

/-- Resolving an effect under the moved environment and locals gives the moved
resolved effect, when `σ` fixes the effect's constants. -/
theorem resolveEffect_envMap {η : Env Prm} {ρ : L → Entity} (σ : Entity ≃ Entity)
    {ef : Effect Prm L R C Prm} (hc : ∀ t ∈ ef.terms, ∀ i, t = .constant i → σ i = i) :
    (resolveEffect η ρ ef).map σ = resolveEffect (η.map σ) (σ ∘ ρ) ef := by
  have h : ∀ t ∈ ef.terms, resolve t (η.map σ) (σ ∘ ρ) = σ (resolve t η ρ) :=
    fun t ht => resolve_envMap (hc t ht) ρ
  cases ef with
  | setRelation e r t =>
      show ResolvedEffect.setRelation (σ (resolve e η ρ)) r (σ (resolve t η ρ)) =
        .setRelation (resolve e (η.map σ) (σ ∘ ρ)) r (resolve t (η.map σ) (σ ∘ ρ))
      rw [h e (by simp [Effect.terms]), h t (by simp [Effect.terms])]
  | clearRelation e r =>
      show ResolvedEffect.clearRelation (σ (resolve e η ρ)) r =
        .clearRelation (resolve e (η.map σ) (σ ∘ ρ)) r
      rw [h e (by simp [Effect.terms])]
  | setComponent e c =>
      show ResolvedEffect.setComponent (σ (resolve e η ρ)) c =
        .setComponent (resolve e (η.map σ) (σ ∘ ρ)) c
      rw [h e (by simp [Effect.terms])]
  | removeComponent e c =>
      show ResolvedEffect.removeComponent (σ (resolve e η ρ)) c =
        .removeComponent (resolve e (η.map σ) (σ ∘ ρ)) c
      rw [h e (by simp [Effect.terms])]
  | setLocus e t =>
      show ResolvedEffect.setLocus (σ (resolve e η ρ)) (σ (resolve t η ρ)) =
        .setLocus (resolve e (η.map σ) (σ ∘ ρ)) (resolve t (η.map σ) (σ ∘ ρ))
      rw [h e (by simp [Effect.terms]), h t (by simp [Effect.terms])]
  | clearLocus e =>
      show ResolvedEffect.clearLocus (σ (resolve e η ρ)) =
        .clearLocus (resolve e (η.map σ) (σ ∘ ρ))
      rw [h e (by simp [Effect.terms])]
  | create q => rfl
  | destroy e =>
      show ResolvedEffect.destroy (σ (resolve e η ρ)) = .destroy (resolve e (η.map σ) (σ ∘ ρ))
      rw [h e (by simp [Effect.terms])]

/-- A schema's resolved effects at moved inputs and results are its resolved
effects moved by `σ`, when `σ` fixes the actor, the schema's constants, and
the default input value. -/
theorem resolveEffects_cov {α : Schema R C Prm L Au} {actor : Entity} {vs : List Entity}
    {β : Prm → Entity} (σ : Entity ≃ Entity) (h0 : σ 0 = 0) (hact : σ actor = actor)
    (hc : ∀ i ∈ α.constants, σ i = i) :
    mapEffects σ (resolveEffects α actor vs β) =
      resolveEffects α actor (vs.map σ) (σ ∘ β) := by
  have henv := schemaEnv_map (α := α) (actor := actor) (vs := vs) (β := β) σ h0
  rw [hact] at henv
  have hρ : (σ ∘ fun _ : L => actor) = fun _ => actor := funext fun _ => hact
  unfold resolveEffects
  rw [mapEffects, List.map_map, henv]
  refine List.map_congr_left fun ef hef => ?_
  have hcef : ∀ t ∈ ef.terms, ∀ i, t = .constant i → σ i = i := by
    rintro t ht i rfl
    exact hc i (mem_constants_of (List.mem_append_right _ (List.mem_flatMap.mpr ⟨ef, hef, ht⟩)))
  rw [Function.comp_apply, resolveEffect_envMap σ hcef, hρ]

/-- The guard decision at a moved state and moved inputs is the original
decision, when `σ` fixes the actor, the schema's constants and mask members,
and the default input value. -/
theorem schemaGuards_cov {α : Schema R C Prm L Au} {actor : Entity} {vs : List Entity}
    {O : Observation R C} (σ : Entity ≃ Entity) (h0 : σ 0 = 0) (hact : σ actor = actor)
    (hc : ∀ i ∈ α.constants, σ i = i) (hm : ∀ i ∈ α.maskMembers, σ i = i) :
    schemaGuards cont mark α actor (Observation.map σ O) (vs.map σ) =
      schemaGuards cont mark α actor O vs := by
  have henv : schemaEnv α actor (vs.map σ) (fun _ => actor) =
      (schemaEnv α actor vs fun _ => actor).map σ := by
    have h := schemaEnv_map (α := α) (actor := actor) (vs := vs) (β := fun _ => actor) σ h0
    rwa [hact, show (σ ∘ fun _ : Prm => actor) = fun _ => actor from
      funext fun _ => hact] at h
  unfold schemaGuards
  refine Bool.eq_iff_iff.mpr ?_
  simp only [List.all_eq_true, decide_eq_true_eq]
  refine forall₂_congr fun g hg => ?_
  have hF := List.of_mem_zip hg
  rw [henv, maskDom_map σ O g.2 (fun x hx => hm x (mem_schema_maskMembers hF.2 hx))]
  refine cT1_4_env σ g.1 _ fun a ha t ht i hti => hc i ?_
  subst hti
  exact mem_constants_of (List.mem_append_left _
    (List.mem_flatMap.mpr ⟨g.1, hF.1, List.mem_flatMap.mpr ⟨a, ha, ht⟩⟩))

/-! ## Labels of the query scope -/

theorem candidateArgs_of_mem_acts {Q : Query R C Prm L A Au} {act : PlannedAction A Prm}
    (h : act ∈ (queryScope Q).acts) :
    act.inputs ∈ candidateArgs Q.known act.affordance
      (Q.schemas act.affordance).inputOrder Q.H := by
  unfold queryScope at h
  obtain ⟨⟨a, ha⟩, -, hm⟩ := Finset.mem_biUnion.mp h
  obtain ⟨tuple, ht, rfl⟩ := Finset.mem_image.mp hm
  exact ht

theorem length_of_mem_candidateArgs {known : A → Prm → Finset Entity} {a : A}
    {order : List Prm} {j : Nat} {t : List (PlanArgument Prm)}
    (h : t ∈ candidateArgs known a order j) : t.length = order.length := by
  unfold candidateArgs at h
  obtain ⟨f, -, rfl⟩ := Finset.mem_image.mp h
  exact List.length_ofFn

/-- A canonical step stays canonical under its canonical extension: the
extension changes the binding only off the declared result slots, and every
Create parameter is declared. -/
theorem canonical_canonStep (reg : Registry R C Prm A) {t : TraceStep R C Prm A}
    (hcr : ∀ q, ResolvedEffect.create q ∈ t.es → q ∈ reg.resultSig t.act.affordance)
    (h : t.Canonical) : (canonStep reg t).Canonical := by
  have hs : createSlots (canonStep reg t) = createSlots t := by
    show (createVals t.es (canonExt (reg.resultSig t.act.affordance) t.β)).dedup =
      (createVals t.es t.β).dedup
    rw [createVals_congr fun q hq => canonExt_of_mem (hcr q hq)]
  unfold TraceStep.Canonical
  rw [hs]
  exact h

/-! ## C-T3.6: allocation canonicalization -/

variable (Q : PlanQuery R C Prm L A Au)

/-- C-T3.6 premise 1, one step per piece: each member of `N` (the actor, the
constants of the goal and of each participating schema, the knowledge-mask
members, and every `Known` value), each member of the exclusion data `E`, and
the fixed binding of each goal term lies below the root frontier. D4.9
decides these steps after D4.1's validation. -/
def PlanQuery.namedBelowConds : Multiset Check :=
  Q.N.val.map (fun e => ⟨e < Q.initF⟩) + Q.E.val.map (fun e => ⟨e < Q.initF⟩) +
    (Q.goal.terms : Multiset (Term Prm L)).map fun t =>
      ⟨∀ v ∈ t.freeVal Q.goalEnv, v < Q.initF⟩

/-- C-T3.6 premise 1: every identity the query names lies below the root
frontier (`namedBelowConds`). -/
def PlanQuery.NamedBelow : Prop :=
  Check.All Q.namedBelowConds

instance PlanQuery.NamedBelow.decidable : Decidable Q.NamedBelow :=
  inferInstanceAs (Decidable (Check.All _))

theorem PlanQuery.namedBelow_iff : Q.NamedBelow ↔
    (∀ e ∈ Q.N, e < Q.initF) ∧ (∀ e ∈ Q.E, e < Q.initF) ∧
      ∀ t ∈ Q.goal.terms, ∀ v, t.freeVal Q.goalEnv = some v → v < Q.initF := by
  simp only [PlanQuery.NamedBelow, PlanQuery.namedBelowConds, Check.all_add, Check.all_map,
    Finset.mem_val, Multiset.mem_coe, Option.mem_def, and_assoc]

theorem PlanQuery.NamedBelow.named {Q : PlanQuery R C Prm L A Au} (h : Q.NamedBelow) :
    ∀ e ∈ Q.N, e < Q.initF :=
  (Q.namedBelow_iff.mp h).1

theorem PlanQuery.NamedBelow.data {Q : PlanQuery R C Prm L A Au} (h : Q.NamedBelow) :
    ∀ e ∈ Q.E, e < Q.initF :=
  (Q.namedBelow_iff.mp h).2.1

theorem PlanQuery.NamedBelow.goalFree {Q : PlanQuery R C Prm L A Au} (h : Q.NamedBelow) :
    ∀ t ∈ Q.goal.terms, ∀ v, t.freeVal Q.goalEnv = some v → v < Q.initF :=
  (Q.namedBelow_iff.mp h).2.2

/-- C-T3.6 premise 2: every participating gate gives the same verdict at the
actor and inputs moved by any bijection that fixes each identity below the
root frontier and each identity at or above `maxIdentity`. -/
def PlanQuery.GateBlind : Prop :=
  ∀ σ : Entity ≃ Entity, (∀ e, e < Q.initF ∨ maxIdentity ≤ e → σ e = e) →
    ∀ a ∈ Q.part, ∀ vs : List Entity,
      (Q.schemas a).gate Q.auth (σ Q.actor) (vs.map σ) =
        (Q.schemas a).gate Q.auth Q.actor vs

variable {Q}

/-- C-T3.6 (allocation canonicalization): under a valid query whose named
identities lie below the root frontier and whose gates are blind to unnamed
identities, every route from the root that reaches the goal within the
horizon has a route with the same labels, length, and cost that also reaches
the goal and whose every step is canonical. Only Create values are
canonicalized: a non-Create result value keeps its original range. The proof
moves the whole completed trace by one bijection, so a stored result value and
its later uses move together. -/
theorem cT3_6_canonical (hQ : Q.Valid) (hN : Q.NamedBelow) (hG : Q.GateBlind)
    {s : Trace (PNode R C Prm A) (PlannedAction A Prm)} (hs : Succ Q.model Q.H [] s) :
    ∃ s', Succ Q.model Q.H [] s' ∧ s'.map Prod.fst = s.map Prod.fst ∧
      s'.length = s.length ∧ cost Q.model [] s' = cost Q.model [] s ∧
      ∀ t ∈ endOf [] s', t.Canonical := by
  obtain ⟨hr, hH, hgoal⟩ := hs
  obtain ⟨hrep, hlab⟩ := t4_1_route_rep (Q := Q) (x := [])
    ⟨trivial, fun i h => absurd h (Nat.not_lt_zero _)⟩ hr
  have hlab' : labelsOf (endOf [] s) = s.map Prod.fst := by simpa [labelsOf] using hlab
  obtain ⟨htr, hsc⟩ := cT3_5_trace_sound (hM_le hQ.1.query) _ _ _ _ _ _ _ hrep
  generalize endOf [] s = steps at htr hsc hlab' hgoal
  have hfront : FrontierAt Q.initF Q.init := hQ.2.2
  -- The bijection: the trace's Create values, in order, onto the slots from `initF`.
  obtain ⟨hnd, hbd⟩ := createSlots_trace (cont := Q.native.containment) (mark := Q.native.marker) _ _ _ _ _ steps Q.init
    Q.initF htr.1 (forall_mem_of_getLt htr.2)
  have hlenL : (steps.flatMap createSlots).length ≤ maxIdentity - Q.initF := by
    rw [← List.toFinset_card_of_nodup hnd, ← Nat.card_Ico]
    exact Finset.card_le_card fun x hx => Finset.mem_Ico.mpr (hbd x (List.mem_toFinset.mp hx))
  obtain ⟨σ, hmap, hfix⟩ := exists_equiv_map_eq (steps.flatMap createSlots)
    (List.range' Q.initF (steps.flatMap createSlots).length) hnd List.nodup_range'
    List.length_range'.symm
  have hlow : ∀ e, e < Q.initF ∨ maxIdentity ≤ e → σ e = e := by
    intro e he
    refine hfix e (fun h => ?_) (fun h => ?_)
    · have := hbd e h
      simp only [Entity] at he this
      omega
    · have := List.mem_range'_1.mp h
      simp only [Entity] at he this hlenL
      omega
  have hfixN : ∀ e ∈ Q.N, σ e = e := fun e he => hlow e (Or.inl (hN.named e he))
  have hactor : σ Q.actor = Q.actor := hfixN _ (Finset.mem_insert_self _ _)
  have h0 : σ 0 = 0 := hlow 0 (Or.inl (Nat.lt_of_lt_of_le Nat.zero_lt_one hfront.1))
  have hinit : Observation.map σ Q.init = Q.init :=
    Observation.map_eq_of_fixes_live hQ.2.1.supported hQ.2.1.valid.liveTargets
      fun e he => hlow e (Or.inl (hfront.2.2 e he))
  -- The relocated trace.
  obtain ⟨hchain', hok'⟩ := relocate_certified (cont := Q.native.containment) (mark := Q.native.marker)
    Q.native.idComp Q.native.alias_of Q.native.controls Q.native.focus Q.native.mt σ
    steps Q.init Q.initF Q.initF htr.1 (forall_mem_of_getLt htr.2) hfront.1 le_rfl
    (fun e he => by rw [hlow e (Or.inl (hfront.2.2 e he))]; exact hfront.2.2 e he) hmap
  rw [hinit] at hchain'
  set steps' := relocate σ Q.initF steps with hsteps'
  have hlen' : steps'.length = steps.length := length_relocate σ _ _
  obtain ⟨hσsc, hactsc, hβsc, hFsc, happ, hmodesc⟩ := hsc
  have hpart : ∀ x ∈ steps, x.act.affordance ∈ Q.part := fun x hx =>
    (known_of_mem_acts (hactsc x hx)).1
  have hactFix : ∀ x ∈ steps, mapPlannedAction σ x.act = x.act := by
    intro x hx
    obtain ⟨-, hk⟩ := known_of_mem_acts (hactsc x hx)
    show { x.act with inputs := x.act.inputs.map (mapPlanArgument σ) } = x.act
    rw [mapArgs_id x.act.inputs σ fun a ha v hv => by
      subst hv
      obtain ⟨q, hq⟩ := hk v ha
      exact hfixN v ((Q.sub_N (hpart x hx)).2.2 q hq)]
  have hmem' : ∀ {P : TraceStep R C Prm A → Prop},
      (∀ x ∈ steps, ∀ g, P (relocStep σ g x)) → ∀ t ∈ steps', P t := by
    intro P h t ht
    obtain ⟨x, hx, g, rfl⟩ := mem_relocate σ _ _ t ht
    exact h x hx g
  -- Position by position, the relocated label resolves to the moved tuple and
  -- passes every applicability test the original passes.
  have hpos : ∀ i (hi' : i < steps'.length) (hi : i < steps.length), ∃ vs,
      resolveAction (getLt steps i hi).act (storeOfSteps Q.reg steps i) = some vs ∧
      resolveAction (getLt steps' i hi').act (storeOfSteps Q.reg steps' i) =
        some (vs.map σ) ∧
      (getLt steps' i hi').es =
        Q.reg.effects (getLt steps' i hi').act.affordance (getLt steps' i hi').β
          (vs.map σ) ∧
      applicable Q.reg (getLt steps' i hi').O Q.actor (getLt steps' i hi').act (vs.map σ) ∧
      ¬Excluded Q.X ((getLt steps' i hi').act.affordance, Q.actor, vs.map σ) ∧
      ∀ v ∈ vs, v ∈ (getLt steps i hi).O.live := by
    intro i hi' hi
    obtain ⟨g, hg⟩ := getLt_relocate σ steps Q.initF i hi' hi
    obtain ⟨vs, hres, hes, ⟨hla, hlv, hauth, hguard⟩, hex⟩ := happ i hi
    have hx := getLt_mem steps i hi
    have ha := hpart _ hx
    have hconst : ∀ j ∈ (Q.schemas (getLt steps i hi).act.affordance).constants, σ j = j :=
      fun j hj => hfixN j ((Q.sub_N ha).1 hj)
    rw [hg, storeOfSteps_relocate]
    refine ⟨vs, hres, ?_, ?_, ⟨?_, ?_, ?_, ?_⟩, ?_, hlv⟩
    · have h := resolveAction_map σ (getLt steps i hi).act (storeOfSteps Q.reg steps i)
      rw [hactFix _ hx, hres] at h
      exact h
    · show mapEffects σ (getLt steps i hi).es =
        resolveEffects _ Q.actor (vs.map σ) (σ ∘ (getLt steps i hi).β)
      rw [hes]
      exact resolveEffects_cov σ h0 hactor hconst
    · have h := (mem_map_live σ (getLt steps i hi).O Q.actor).mpr hla
      rwa [hactor] at h
    · intro v hv
      obtain ⟨w, hw, rfl⟩ := List.mem_map.mp hv
      exact (mem_map_live σ _ w).mpr (hlv w hw)
    · show (Q.schemas (getLt steps i hi).act.affordance).gate Q.auth Q.actor (vs.map σ) = true
      rw [← hactor, hG σ hlow _ ha vs]
      exact hauth
    · show schemaGuards _ _ (Q.schemas (getLt steps i hi).act.affordance) Q.actor
        (Observation.map σ (getLt steps i hi).O) (vs.map σ) = true
      rw [schemaGuards_cov σ h0 hactor hconst
        fun j hj => hfixN j ((Q.sub_N ha).2.1 hj)]
      exact hguard
    · show ¬Excluded Q.X ((getLt steps i hi).act.affordance, Q.actor, vs.map σ)
      rw [excluded_map_iff σ (fun t ht v hv => hlow v (Or.inl (hN.data v
        (Finset.mem_biUnion.mpr ⟨t, ht, List.mem_toFinset.mpr hv⟩))))]
      exact hex
  -- The relocated trace is covered by a route from the root.
  have hlenOf : ∀ i, i < steps'.length → i < steps.length := fun i h => hlen' ▸ h
  obtain ⟨s', hr', -, hend, -, hlab''⟩ := t4_1_cover hQ (steps := steps')
    (by rw [hlen', ← List.length_map (f := TraceStep.act), ← labelsOf, hlab',
      List.length_map]; exact hH)
    ⟨hchain', fun i hi => (hok' _ (getLt_mem steps' i hi)).1⟩
    (hmem' fun x hx _ => of_decide_eq_true (hmodesc x hx))
    (hmem' fun x hx _ q hq => mem_identities_map (fun e he => hlow e (Or.inr he))
      ((hβsc x hx).1 q hq))
    (fun t ht => by
      obtain ⟨x, hx, hle⟩ := relocate_frontier_le (cont := Q.native.containment)
        (mark := Q.native.marker) Q.native.idComp Q.native.alias_of Q.native.controls
        Q.native.focus Q.native.mt σ steps Q.init Q.initF Q.initF htr.1
        (forall_mem_of_getLt htr.2) le_rfl t ht
      exact hle.trans (hFsc x hx))
    (hmem' fun x hx _ => length_of_mem_candidateArgs (candidateArgs_of_mem_acts (hactsc x hx)))
    (hmem' fun x hx _ => candidateArgs_of_mem_acts (hactsc x hx))
    (fun i hi vs' hres' v hv => by
      obtain ⟨vs, hres, hres2, -, -, -, hlv⟩ := hpos i hi (hlenOf i hi)
      rw [hres2] at hres'
      cases hres'
      obtain ⟨w, hw, rfl⟩ := List.mem_map.mp hv
      have hF := (htr.2 i (hlenOf i hi)).1.1.1.1
      refine mem_identities_map (fun e he => hlow e (Or.inr he)) ?_
      exact Finset.mem_Icc.mpr ⟨Nat.zero_le _,
        Nat.le_of_lt (Nat.lt_of_lt_of_le (hF.2.2 w (hlv w hw)) hF.2.1)⟩)
    (fun i hi => by
      obtain ⟨vs, -, hres2, hes2, happ2, hex2, -⟩ := hpos i hi (hlenOf i hi)
      exact ⟨vs.map σ, hres2, hes2, happ2, hex2⟩)
  -- Labels, cost, goal, and canonicity.
  have hlabels : s'.map Prod.fst = s.map Prod.fst := by
    rw [hlab'', labelsOf_relocate, hlab']
  refine ⟨s', ⟨hr', ?_, ?_⟩, hlabels, ?_, ?_, ?_⟩
  · have := congrArg List.length hlabels
    simp only [List.length_map] at this
    rw [this]
    exact hH
  · show Q.goalAt (lastO Q.init (endOf [] s'))
    have hlast := lastO_relocate σ Q.init Q.initF steps
    rw [hinit] at hlast
    rw [hend, lastO_canon, hsteps', hlast]
    refine (PlanQuery.cT3_4_goal hfixN ?_ _).mpr hgoal
    exact Formula.freeFixed_of_fixes (fun i hi => Finset.mem_insert_of_mem
      (Finset.mem_union_left _ (Finset.mem_union_left _ (mem_constants_of hi))))
      hfixN fun t ht v hv => hlow v (Or.inl (hN.goalFree t ht v hv))
  · have := congrArg List.length hlabels
    simp only [List.length_map] at this
    exact this
  · rw [cost_eq_labelCost Q.prefixWeights [] s' hr', cost_eq_labelCost Q.prefixWeights [] s hr,
      hlabels]
  · intro t ht
    rw [hend] at ht
    obtain ⟨t0, ht0, rfl⟩ := List.mem_map.mp ht
    refine canonical_canonStep Q.reg (fun q hq => ?_) (hok' t0 ht0).2
    obtain ⟨x, hx, g, rfl⟩ := mem_relocate σ _ _ t0 ht0
    obtain ⟨⟨i, hi⟩, hget⟩ := List.mem_iff_get.mp hx
    obtain rfl : getLt steps i hi = x := hget
    obtain ⟨vs, -, hes, -⟩ := happ i hi
    have hq' : ResolvedEffect.create q ∈ (getLt steps i hi).es :=
      (mem_mapEffects σ (ef := .create q)).mp hq
    rw [hes] at hq'
    exact registryOf_sigCovers hQ.1.query.schemas _ _ _ q hq'

end Canonical

end L0

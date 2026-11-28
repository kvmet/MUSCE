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
  deriving DecidableEq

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

/-- The identities an effect names directly: they lie in `N` under C-D3.7, so
a relabeling fixes them. -/
def efEntities {R C Prm : Type} (ef : ResolvedEffect R C Prm) : List Entity :=
  match ef with
  | .setRelation e _ t => [e, t]
  | .clearRelation e _ => [e]
  | .setComponent e _ => [e]
  | .removeComponent e _ => [e]
  | .setLocus e t => [e, t]
  | .clearLocus e => [e]
  | .create _ => []
  | .destroy e => [e]

/-- The covariant transport of a resolved effect: every identity it names
moves with `p`. A `Create` names a result parameter, not an identity. -/
def ResolvedEffect.map (p : Entity ≃ Entity) : ResolvedEffect R C Prm → ResolvedEffect R C Prm
  | .setRelation e r t => .setRelation (p e) r (p t)
  | .clearRelation e r => .clearRelation (p e) r
  | .setComponent e c => .setComponent (p e) c
  | .removeComponent e c => .removeComponent (p e) c
  | .setLocus e t => .setLocus (p e) (p t)
  | .clearLocus e => .clearLocus (p e)
  | .create q => .create q
  | .destroy e => .destroy (p e)

theorem ResolvedEffect.map_symm_map (p : Entity ≃ Entity) (ef : ResolvedEffect R C Prm) :
    (ef.map p).map p.symm = ef := by
  cases ef <;> simp [ResolvedEffect.map]

theorem ResolvedEffect.map_injective (p : Entity ≃ Entity) :
    Function.Injective (ResolvedEffect.map (R := R) (C := C) (Prm := Prm) p) :=
  Function.LeftInverse.injective (ResolvedEffect.map_symm_map p)

theorem ResolvedEffect.map_of_fixes {p : Entity ≃ Entity} {ef : ResolvedEffect R C Prm}
    (h : ∀ v ∈ efEntities ef, p v = v) : ef.map p = ef := by
  cases ef <;> simp_all [ResolvedEffect.map, efEntities]

/-- An effect list with every named identity moved by `p`. -/
abbrev mapEffects (p : Entity ≃ Entity) (es : List (ResolvedEffect R C Prm)) :
    List (ResolvedEffect R C Prm) :=
  es.map (ResolvedEffect.map p)

theorem mem_mapEffects (p : Entity ≃ Entity) {es : List (ResolvedEffect R C Prm)}
    {ef : ResolvedEffect R C Prm} : ef.map p ∈ mapEffects p es ↔ ef ∈ es :=
  List.mem_map_of_injective (ResolvedEffect.map_injective p)

theorem mapEffects_symm (p : Entity ≃ Entity) (es : List (ResolvedEffect R C Prm)) :
    mapEffects p.symm (mapEffects p es) = es := by
  simp [List.map_map, Function.comp_def, ResolvedEffect.map_symm_map]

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

/-- The steps of effect admission (C-D1.7): the registered-identifier check
of its relation or component, the declaration check of a `Create` result, and
the term-mode check of each Entity term in effect scope (no locals). -/
def Effect.admitConds [DecidableEq R] [DecidableEq C] [DecidableEq P]
    (Γ : Context R C P) : Effect P L R C P → Multiset Check
  | .setRelation e r t =>
      {⟨r ∈ Γ.rels⟩, ⟨e.AdmittedAt Γ .effect⟩, ⟨t.AdmittedAt Γ .effect⟩}
  | .clearRelation e r => {⟨r ∈ Γ.rels⟩, ⟨e.AdmittedAt Γ .effect⟩}
  | .setComponent e c => {⟨c ∈ Γ.comps⟩, ⟨e.AdmittedAt Γ .effect⟩}
  | .removeComponent e c => {⟨c ∈ Γ.comps⟩, ⟨e.AdmittedAt Γ .effect⟩}
  | .setLocus e t => {⟨e.AdmittedAt Γ .effect⟩, ⟨t.AdmittedAt Γ .effect⟩}
  | .clearLocus e => {⟨e.AdmittedAt Γ .effect⟩}
  | .create p => {⟨p ∈ Γ.results⟩}
  | .destroy e => {⟨e.AdmittedAt Γ .effect⟩}

/-- Effect admission (C-D1.7): every step of `Effect.admitConds` passes. -/
def Effect.Admitted [DecidableEq R] [DecidableEq C] [DecidableEq P]
    (Γ : Context R C P) (ef : Effect P L R C P) : Prop :=
  Check.All (Effect.admitConds Γ ef)

instance Effect.Admitted.decidable [DecidableEq R] [DecidableEq C] [DecidableEq P]
    (Γ : Context R C P) (ef : Effect P L R C P) : Decidable (Effect.Admitted Γ ef) :=
  inferInstanceAs (Decidable (Check.All _))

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
def Admitted [DecidableEq R] [DecidableEq C] [DecidableEq P] [DecidableEq L]
    (Γ : Context R C P) (η : Env P) (F : Formula P L R C)
    (es : List (Effect P L R C P)) : Prop :=
  Γ.Valid ∧ Formula.Admitted Γ F ∧ η.Admitted Γ ∧
    ∀ ef ∈ es, Effect.Admitted Γ ef

/-- Every identity resolved from an admitted effect lies in the finite
universe `U`. -/
theorem resolveEffect_mem_universe [DecidableEq R] [DecidableEq C] [DecidableEq P]
    {Γ : Context R C P} {η : Env P}
    {ρ : L → Entity} (hη : η.Admitted Γ) (hρ : ∀ x, ρ x ∈ Γ.U)
    {ef : Effect P L R C P} (had : Effect.Admitted Γ ef) :
    ResolvedEffect.Mem Γ.U (resolveEffect η ρ ef) := by
  cases ef <;>
    simp only [Effect.Admitted, Check.All, Effect.admitConds, Multiset.insert_eq_cons,
      Multiset.forall_mem_cons, Multiset.mem_singleton, forall_eq] at had
  case setRelation e r t =>
    exact ⟨resolve_mem_universe had.2.1 hη hρ, resolve_mem_universe had.2.2 hη hρ⟩
  case clearRelation e r => exact resolve_mem_universe had.2 hη hρ
  case setComponent e c => exact resolve_mem_universe had.2 hη hρ
  case removeComponent e c => exact resolve_mem_universe had.2 hη hρ
  case setLocus e t =>
    exact ⟨resolve_mem_universe had.1 hη hρ, resolve_mem_universe had.2 hη hρ⟩
  case clearLocus e => exact resolve_mem_universe had hη hρ
  case create _ => trivial
  case destroy e => exact resolve_mem_universe had hη hρ

end Admitted

/-! ## The declared schema (C-D1.7, C-D3.3)

The authoritative affordance-definition model: a validated context, the
declaration orders, the resolution mode, the authority gate, guards with their
knowledge masks, and the effect list. `Admitted` is the per-
occurrence gate above; `Schema.Admitted` is its schema-level counterpart,
checked once at registration. -/

section Schema

variable {R C Prm L Au : Type} [DecidableEq Prm]

open scoped Classical

/-- The resolution mode a query planning policy admits (C-D3.3). -/
inductive ResolutionMode where
  | deterministic | contested | opaque
  deriving DecidableEq

/-- An affordance schema (C-D1.7, C-D3.3): its validation context, the
declaration orders of its input and result parameters, its resolution mode,
its authority gate, its ordered validated guards with each guard's witness
domain mask (`none` is the canonical live domain, `some K` the
knowledge-scoped `live ∩ K`) and refusal reason, and its effect list. A
refusal reason is opaque data: no applicability, dispatch, or transition rule
reads it.

The gate is C-D1.7's `gate(auth, actor, GroundAction)`: it takes an authority
context of the app's opaque type `Au`, the actor, and the resolved inputs (the
GroundAction is this schema's affordance with those inputs). The model never
inspects an `Au` value. A Lean function is total and deterministic, so the gate
terminates and is stable, and it takes no observation, store, or frontier, so
it reads no state. -/
structure Schema (R C Prm L Au : Type) where
  ctx : Context R C Prm
  inputOrder : List Prm
  resultOrder : List Prm
  mode : ResolutionMode
  gate : Au → Entity → List Entity → Bool
  guards : List (Formula Prm L R C)
  guardMasks : List (Option (Finset Entity))
  guardReasons : List String
  effectList : List (Effect Prm L R C Prm)

/-- The actor/input/result environment of an occurrence (C-D1.7). Inputs are
valued by position in the declaration order; the value at an undeclared
parameter is never read, because admission confines every guard and effect
term to declared parameters. -/
def schemaEnv (α : Schema R C Prm L Au) (actor : Entity) (vs : List Entity)
    (β : Prm → Entity) : Env Prm :=
  { actor := actor
    inputVal := fun q => vs.getD (List.idxOf q α.inputOrder) 0
    resultVal := β }

/-- The occurrence environment of an admitted schema is admitted (C-D1.1,
C-D3.2) when the actor, the values at the declared input positions, and the
declared result values lie in the schema's universe. -/
theorem schemaEnv_admitted {α : Schema R C Prm L Au} {actor : Entity}
    {vs : List Entity} {β : Prm → Entity} (hactor : actor ∈ α.ctx.U)
    (hvs : ∀ q ∈ α.ctx.inputs, vs.getD (List.idxOf q α.inputOrder) 0 ∈ α.ctx.U)
    (hβ : ∀ q ∈ α.ctx.results, β q ∈ α.ctx.U) :
    Env.Admitted α.ctx (schemaEnv α actor vs β) :=
  Env.Admitted.intro hactor hvs hβ

/-- The schema's effect list resolved under the occurrence environment
(C-D2.1). -/
def resolveEffects (α : Schema R C Prm L Au) (actor : Entity) (vs : List Entity)
    (β : Prm → Entity) : List (ResolvedEffect R C Prm) :=
  α.effectList.map (resolveEffect (schemaEnv α actor vs β) fun _ => actor)

/-- A selected witness domain (C-D3.3): the live set, cut to the mask when
one is given. Guards and goals both read their domains through it. -/
def maskDom (O : Observation R C) : Option (Finset Entity) → Finset Entity
  | none => O.live
  | some K => O.live ∩ K

/-- Modeled applicability's guard component (C-D3.3, D4.2): every validated
guard holds over its live witness domain recomputed in this state
(`maskDom`). Result terms are read at the actor (guards admit no `Result`
terms, so the result binding is vacuous here). -/
noncomputable def schemaGuards (cont : R) (mark : C) (α : Schema R C Prm L Au)
    (actor : Entity) (O : Observation R C) (vs : List Entity) : Bool :=
  (α.guards.zip α.guardMasks).all fun p =>
    decide (formulaTrue cont mark O (schemaEnv α actor vs fun _ => actor) p.1 (maskDom O p.2))

/-- The D4.5 work of the guard decision: C-T1.3's counted evaluation of the
guards in order up to the first false one, each over its witness domain
(`maskDom`). -/
noncomputable def schemaGuardWork (cont : R) (mark : C) (α : Schema R C Prm L Au)
    (actor : Entity) (O : Observation R C) (vs : List Entity) : Nat :=
  (allC ((α.guards.zip α.guardMasks).map fun p =>
    evaluateC cont mark O (schemaEnv α actor vs fun _ => actor) (maskDom O p.2) p.1.atoms p.1.locals
      fun _ => 0)).1

/-- A `Create` in a schema's resolved effects comes from an admitted effect
of the schema. -/
theorem create_mem_resolveEffects {α : Schema R C Prm L Au} {actor : Entity}
    {vs : List Entity} {β : Prm → Entity} {q : Prm}
    (h : ResolvedEffect.create q ∈ resolveEffects α actor vs β) :
    ∃ ef, ef ∈ α.effectList ∧ ef = Effect.create q := by
  unfold resolveEffects at h
  obtain ⟨ef, hef, hfe⟩ := List.mem_map.mp h
  refine ⟨ef, hef, ?_⟩
  cases ef <;> simp_all [resolveEffect]

end Schema

section SchemaAdmitted

variable {R C Prm L Au : Type} [DecidableEq R] [DecidableEq C] [DecidableEq Prm]
  [DecidableEq L]

/-- The steps of schema admission (C-D3.3), one per instance of its bounded
quantifiers: context well-formedness per input, the universe bound per member
of `U`, uniqueness per declaration in each order, each declared parameter in
its order and each listed parameter declared, each guard's formula steps, one
mask and one refusal reason per guard (C-D1.7), and each effect's steps. -/
def Schema.admitConds (α : Schema R C Prm L Au) : Multiset Check :=
  α.ctx.validConds + boundConds α.ctx.U +
    nodupConds α.inputOrder + nodupConds α.resultOrder +
    α.ctx.inputs.val.map (fun p => ⟨p ∈ α.inputOrder⟩) +
    (α.inputOrder : Multiset Prm).map (fun p => ⟨p ∈ α.ctx.inputs⟩) +
    α.ctx.results.val.map (fun p => ⟨p ∈ α.resultOrder⟩) +
    (α.resultOrder : Multiset Prm).map (fun p => ⟨p ∈ α.ctx.results⟩) +
    (α.guards : Multiset (Formula Prm L R C)).bind (Formula.admitConds α.ctx) +
    (⟨α.guards.length = α.guardMasks.length⟩ ::ₘ
      ⟨α.guards.length = α.guardReasons.length⟩ ::ₘ
      (α.effectList : Multiset (Effect Prm L R C Prm)).bind (Effect.admitConds α.ctx))

/-- Schema admission (C-D3.3): a well-formed context whose universe lies in
the identity space, nodup input and result orders exactly covering the
context's declared parameters, admitted guards, one mask and one refusal
reason per guard (C-D1.7), and admitted effects (`Schema.admitConds`). -/
def Schema.Admitted (α : Schema R C Prm L Au) : Prop :=
  Check.All α.admitConds

/-- Schema admission is decided without `Classical`, before any state is
read (C-D1.6, D4.1). -/
instance Schema.Admitted.decidable (α : Schema R C Prm L Au) : Decidable α.Admitted :=
  inferInstanceAs (Decidable (Check.All _))

variable {α : Schema R C Prm L Au}

theorem Schema.Admitted.guards (h : α.Admitted) :
    ∀ F ∈ α.guards, Formula.Admitted α.ctx F := fun F hF =>
  Check.all_bind.mp (Check.all_add.mp (Check.all_add.mp h).1).2 F (Multiset.mem_coe.mpr hF)

theorem Schema.Admitted.results (h : α.Admitted) :
    ∀ p ∈ α.ctx.results, p ∈ α.resultOrder :=
  Check.all_map.mp (Check.all_add.mp (Check.all_add.mp (Check.all_add.mp
    (Check.all_add.mp h).1).1).1).2

theorem Schema.Admitted.effects (h : α.Admitted) :
    ∀ ef ∈ α.effectList, Effect.Admitted α.ctx ef := fun ef hef =>
  Check.all_bind.mp (Check.all_cons.mp (Check.all_cons.mp (Check.all_add.mp h).2).2).2 ef
    (Multiset.mem_coe.mpr hef)

/-- C-D1.7 (`Create` names a declared result): every `Create` identity the
schema resolves is in its declared result signature. -/
theorem schema_sig_covers (h : Schema.Admitted α) :
    ∀ (actor : Entity) (vs : List Entity) (β : Prm → Entity) (q : Prm),
      ResolvedEffect.create q ∈ resolveEffects α actor vs β →
        q ∈ α.resultOrder := by
  intro actor vs β q hq
  obtain ⟨ef, hef, rfl⟩ := create_mem_resolveEffects hq
  have hqa : q ∈ α.ctx.results := by
    simpa [Effect.Admitted, Effect.admitConds, Check.All] using h.effects _ hef
  exact h.results q hqa

end SchemaAdmitted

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
agreement (C-D2.4), the negative frame on unmentioned old slots, the empty
value at unmentioned slots of new subjects, and the vacuity of out-of-range
assignments. Conflicting pins on one slot make this unsatisfiable, so an
impossible conjunction has no successor (C-D2.5). -/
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
  newRel : ∀ s ∈ U, s ∉ O.live → ∀ r,
    (¬ ∃ t, pinsRelSet es r s t) ∧ ¬ pinsRelClear es r s ∧
      ¬ relByCompSet alias_of es r s ∧ ¬ relByCompClear alias_of es r s →
    cand.relStar r s = none
  newComp : ∀ s ∈ U, s ∉ O.live → ∀ c, ordinaryComp idComp alias_of c →
    (¬ pinsCompTrue es c s) ∧ (¬ pinsCompFalse es c s) →
    cand.compStar c s = false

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
variable {cont : R} {mark : C}

/-- `U = O.L ∪ B` (C-D2.2). -/
def Uset (O : Observation R C) (B : Finset Entity) : Finset Entity :=
  O.live ∪ B

/-- Whether `ef` names `s` as a root of C-D2.7: `Destroy(s)` or
`RemoveComponent(s, Id)`. -/
def namesRoot (idComp : C) (s : Entity) : ResolvedEffect R C Prm → Bool
  | .destroy e => decide (e = s)
  | .removeComponent e c => decide (e = s) && decide (c = idComp)
  | _ => false

/-- The roots `D0` of C-D2.7: the identities in `U` named by `Destroy` or
`RemoveComponent (Id)`. -/
def D0Of (idComp : C) (es : List (ResolvedEffect R C Prm)) (U : Finset Entity) :
    Finset Entity :=
  U.filter fun s => es.any (namesRoot idComp s)

/--
The death closure of C-D2.7 as the bounded iteration of `closeStep` over the
exact predecessor enumeration of the patched graph (reachability and
leastness: `cT2_1_reach`, `cT2_1_least`; termination: `cT2_1_fix`). The
worklist that the enumeration runs and charges returns this set
(`cT2_1_worklist`, `closureWL_snd`).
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

theorem liveC_subset (mt : R → RelMeta) (idComp : C)
    (es : List (ResolvedEffect R C Prm)) (O : Observation R C) (B : Finset Entity)
    (cand : Candidate R C) : liveC mt idComp es O B cand ⊆ Uset O B := by
  show Uset O B \ closureC mt idComp es O B cand ⊆ Uset O B
  exact Finset.sdiff_subset

/-- The per-slot repair of C-D2.8 on the patched graph. -/
def repairedC (mt : R → RelMeta) (idComp : C)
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
def gCtrlC (mt : R → RelMeta) (idComp : C)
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

/-- Controls reachability is decided on the finite survivor set: `gCtrlC`
steps only out of a survivor (`gCtrlC_dead`), so a walk exists exactly when
one of at most `card` steps does (`graphReach_iff_bounded`). -/
instance gCtrlC_reach_decidable (mt : R → RelMeta) (idComp : C)
    (es : List (ResolvedEffect R C Prm)) (controls : R) (O : Observation R C)
    (B : Finset Entity) (cand : Candidate R C) (a b : Entity) :
    Decidable (GraphReach (gCtrlC mt idComp es controls O B cand) a b) :=
  decidable_of_iff _ (graphReach_iff_bounded
    (fun _ hs => gCtrlC_dead mt idComp es controls O B cand hs)).symm

set_option linter.unusedVariables false in
/-- Focus retention (C-D2.9): the Focus target is first repaired by C-D2.8 like
every other relation, so a Reparent Focus through dead identities is judged at
its first survivor. The repaired edge `s -> t` is kept exactly when its target
`t` is a proper Controls descendant of its source `s`, that is, when `t ≠ s`
and following the repaired Controls graph `G_ctl` from `t` reaches `s` along a
nonempty path. For example, `G_ctl(t) = Some(s)` permits `Focus(s) = Some(t)`.
A nonempty walk starts at a live identity (`gCtrlC_reach_srcLive`), so the kept
target is live. -/
def focusSlot (idComp : C) (alias_of : R → Option C)
    (controls focus : R)
    (es : List (ResolvedEffect R C Prm))
    (mt : R → RelMeta) (O : Observation R C) (B : Finset Entity)
    (cand : Candidate R C) : Entity → Option Entity :=
  fun s => match repairedC mt idComp es O B cand focus s with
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
def finalRel (idComp : C) (alias_of : R → Option C) (controls focus : R)
    (es : List (ResolvedEffect R C Prm)) (mt : R → RelMeta)
    (O : Observation R C) (B : Finset Entity) (cand : Candidate R C) :
    R → Entity → Option Entity :=
  fun r s =>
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

/-- The guarded focus slot inverts exactly to a repaired Focus edge whose target
is a proper Controls descendant. -/
theorem focusSlot_eq_some_iff (idComp : C) (alias_of : R → Option C)
    (controls focus : R) (es : List (ResolvedEffect R C Prm))
    (mt : R → RelMeta) (O : Observation R C) (B : Finset Entity)
    (cand : Candidate R C) (s t : Entity) :
    focusSlot idComp alias_of controls focus es mt O B cand s = some t ↔
      repairedC mt idComp es O B cand focus s = some t ∧ t ≠ s ∧
        GraphReach (gCtrlC mt idComp es controls O B cand) t s := by
  classical
  constructor
  · intro h
    rcases hst : repairedC mt idComp es O B cand focus s with _|u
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
def projC (idComp : C) (alias_of : R → Option C) (controls focus : R)
    (es : List (ResolvedEffect R C Prm)) (mt : R → RelMeta)
    (O : Observation R C) (B : Finset Entity) (cand : Candidate R C) :
    Observation R C where
  live := liveC mt idComp es O B cand
  relTarget := finalRel idComp alias_of controls focus es mt O B cand
  componentRead := compC idComp alias_of cand.compStar
    (liveC mt idComp es O B cand) (finalRel idComp alias_of controls focus es mt O B cand)

/--
The C-D2.3 final clause of one resolved effect against the final observation.
`Id` presence is liveness; a forward-component clause is a relation
constraint; ordinary components read the component slot. Locus clauses range
over the boundary-aware area.
-/
def clause (idComp : C) (alias_of : R → Option C) (cont : R) (mark : C) (O' : Observation R C)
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
  | .setLocus e t => ∀ x, InArea cont mark O' e x → O'.locus cont mark x = some t
  | .clearLocus e => ∀ x, InArea cont mark O' e x → O'.locus cont mark x = none
  | .create p => β p ∈ O'.live
  | .destroy e => e ∉ O'.live

/-- Every final effect clause in C-D2.3. -/
def finalClausesC (idComp : C) (alias_of : R → Option C) (cont : R) (mark : C)
    (es : List (ResolvedEffect R C Prm)) (O' : Observation R C)
    (β : Prm → Entity) : Prop :=
  ∀ ef ∈ es, clause idComp alias_of cont mark O' β ef

/-- Final validation: candidate well-formedness, registered acyclicity on the
final graphs (C-D2.8, C-D2.9), the live-endpoint native invariant on the final
relation reads (C-D2.9 "validate all remaining native invariants, including ...
live endpoints"; C-D1.3 types a relation read as `I -> Option L`), and every
final clause rechecked after all repairs (C-D2.9: a repair cannot silently
weaken an advertised effect). -/
def validC (idComp : C) (alias_of : R → Option C) (controls focus cont : R) (mark : C)
    (es : List (ResolvedEffect R C Prm)) (mt : R → RelMeta)
    (O : Observation R C) (B : Finset Entity) (β : Prm → Entity)
    (cand : Candidate R C) : Prop :=
  cand.WF idComp alias_of es O (Uset O B) ∧
    (∀ r, (mt r).acyclic = true →
      GraphAcyclic (finalRel idComp alias_of controls focus es mt O B cand r)) ∧
    (∀ r s t, finalRel idComp alias_of controls focus es mt O B cand r s = some t →
      t ∈ liveC mt idComp es O B cand) ∧
    finalClausesC idComp alias_of cont mark es
      (projC idComp alias_of controls focus es mt O B cand) β

/--
The native construction with validation (C-D2.4 to C-D2.9): the candidate's
structural projection when validation accepts, `none` when it rejects. A
rejected candidate yields no successor rather than an incoherent one
(C-D2.5).
-/
noncomputable def ofCandidate (idComp : C) (alias_of : R → Option C)
    (controls focus cont : R) (mark : C)
    (es : List (ResolvedEffect R C Prm)) (mt : R → RelMeta)
    (O : Observation R C) (B : Finset Entity) (β : Prm → Entity)
    (cand : Candidate R C) : Option (Observation R C) := by
  classical
  exact if h : validC idComp alias_of controls focus cont mark es mt O B β cand then
    some (projC idComp alias_of controls focus es mt O B cand)
  else none

theorem ofCandidate_eq_some (idComp : C) (alias_of : R → Option C)
    (controls focus cont : R) (mark : C) (es : List (ResolvedEffect R C Prm))
    (mt : R → RelMeta) (O : Observation R C) (B : Finset Entity)
    (β : Prm → Entity) (cand : Candidate R C) (O' : Observation R C) :
    ofCandidate idComp alias_of controls focus cont mark es mt O B β cand = some O' ↔
      validC idComp alias_of controls focus cont mark es mt O B β cand ∧
        O' = projC idComp alias_of controls focus es mt O B cand := by
  classical
  constructor
  · intro h
    by_cases hv : validC idComp alias_of controls focus cont mark es mt O B β cand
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

/-- C-T2.2 (DespawnSources survivor): a source outside the death closure whose
patched DespawnSources target is set has a target outside the closure, since
the closure is a fixed point of C-D2.7's operator and would otherwise contain
the source. The repair therefore keeps that target, and it is live. -/
theorem cT2_2_despawn_survivor {idComp : C} {alias_of : R → Option C}
    {es : List (ResolvedEffect R C Prm)} {O : Observation R C} {B : Finset Entity}
    (cand : Candidate R C) (mt : R → RelMeta)
    (hw : cand.WF idComp alias_of es O (Uset O B)) {r s t}
    (hr : despawnRel mt r) (ht : cand.relStar r s = some t)
    (hs : s ∉ closureC mt idComp es O B cand) :
    t ∈ liveC mt idComp es O B cand ∧ repairedC mt idComp es O B cand r s = some t := by
  classical
  have hsU : s ∈ Uset O B := by
    by_contra h
    rw [hw.outside r s h] at ht
    exact absurd ht (by simp)
  have htD : t ∉ closureC mt idComp es O B cand := by
    intro htD
    apply hs
    unfold closureC at htD ⊢
    rw [cT2_1_fix (rsOf mt) cand.relStar (predsOf cand.relStar (Uset O B)) (Uset O B)
      (fun _ _ _ => mem_predsOf) (D0Of idComp es (Uset O B)) (Finset.filter_subset _ _)]
    exact mem_closeStep.mpr
      (Or.inr (Or.inr ⟨t, htD, r, mem_rsOf.mpr hr, mem_predsOf.mpr ⟨hsU, ht⟩⟩))
  have htL : t ∈ liveC mt idComp es O B cand :=
    Finset.mem_sdiff.mpr ⟨wf_hP cand hw ht, htD⟩
  refine ⟨htL, ?_⟩
  unfold repairedC repairTarget
  rw [ht]
  exact ite_pos' htL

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

/-- Retention of valid Focus edges (C-D2.9: "Retain each valid Focus edge"),
read on the C-D2.8 repaired Focus target. -/
theorem focusRetain {idComp : C} {alias_of : R → Option C} {controls focus : R}
    {es : List (ResolvedEffect R C Prm)} {mt : R → RelMeta}
    {O : Observation R C} {B : Finset Entity} (cand : Candidate R C) {s t}
    (hf : repairedC mt idComp es O B cand focus s = some t)
    (hs : s ∈ liveC mt idComp es O B cand)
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
a Controls self-reach, and Controls is registered acyclic. When Controls and
Focus are one relation, the final Focus graph is the validated Controls graph.
-/
theorem cT2_3_focusAcyclic {idComp : C} {alias_of : R → Option C} {controls focus : R}
    {es : List (ResolvedEffect R C Prm)} {mt : R → RelMeta}
    {O : Observation R C} {B : Finset Entity} {β : Prm → Entity}
    (cand : Candidate R C)
    (hv : validC idComp alias_of controls focus cont mark es mt O B β cand)
    (hCtl : (mt controls).acyclic = true) :
    GraphAcyclic (finalRel idComp alias_of controls focus es mt O B cand focus) := by
  obtain ⟨_, hacy, _, _⟩ := hv
  have hgc : GraphAcyclic (finalRel idComp alias_of controls focus es mt O B cand controls) :=
    hacy controls hCtl
  by_cases hCF : controls = focus
  · subst hCF
    exact hgc
  intro e hr
  have hflip : GraphReach (gCtrlC mt idComp es controls O B cand) e e :=
    focusReach_flip cand hr
  have hfinal :
      GraphReach (finalRel idComp alias_of controls focus es mt O B cand controls) e e := by
    rw [← gCtrlC_eq_finalRel_controls idComp alias_of controls focus es mt O B cand hCF]
    exact hflip
  exact hgc e hfinal

/-- C-T2.3 (coherence): every accepted candidate has a coherent observation
satisfying C-D1.3's read assumptions. The construction validates the native
invariants and computes every derived read from validated primitives, which
discharges the account C-D1.3 owes (C-D2.5). -/
theorem cT2_3_valid {idComp : C} {alias_of : R → Option C} {controls focus : R}
    {es : List (ResolvedEffect R C Prm)} {mt : R → RelMeta}
    {O : Observation R C} {B : Finset Entity} {β : Prm → Entity}
    (cand : Candidate R C) (hReg : (mt cont).acyclic = true)
    {O' : Observation R C}
    (h : ofCandidate idComp alias_of controls focus cont mark es mt O B β cand = some O') :
    O'.Valid cont := by
  obtain ⟨hv, rfl⟩ :=
    (ofCandidate_eq_some idComp alias_of controls focus cont mark es mt O B β cand O').mp h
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
  · exact hacy cont hReg

/-- The steps of alias admission (C-D1.3): per relation, its alias against
`Id`, and per pair of relations, their aliases' distinctness. -/
def aliasConds (idComp : C) (alias_of : R → Option C) : Multiset Check :=
  (Finset.univ : Finset R).val.map (fun r => ⟨alias_of r ≠ some idComp⟩) +
    (Finset.univ : Finset R).val.bind fun r => (Finset.univ : Finset R).val.map fun r' =>
      ⟨(alias_of r).isSome = true → alias_of r' = alias_of r → r' = r⟩

/-- Alias well-formedness of the native descriptors (C-D1.3,
`aliasConds`): no relation aliases `Id`, and one forward-component names one
relation. Without the first, `C_Id(i)` and the alias read of an unset relation
at a live `i` must disagree; without the second, one forward-component read
cannot equal the set-ness of two relations that differ at `i`. -/
def AliasesWF (idComp : C) (alias_of : R → Option C) : Prop :=
  Check.All (aliasConds idComp alias_of)

/-- Alias well-formedness is decided over the finite relation vocabulary,
without `Classical`. -/
instance AliasesWF.decidable (idComp : C) (alias_of : R → Option C) :
    Decidable (AliasesWF idComp alias_of) :=
  inferInstanceAs (Decidable (Check.All _))

theorem AliasesWF.notId {idComp : C} {alias_of : R → Option C}
    (h : AliasesWF idComp alias_of) : ∀ r, alias_of r ≠ some idComp := fun r =>
  Check.all_map.mp (Check.all_add.mp h).1 r (Finset.mem_univ r)

theorem AliasesWF.unique {idComp : C} {alias_of : R → Option C}
    (h : AliasesWF idComp alias_of) :
    ∀ r r' c, alias_of r = some c → alias_of r' = some c → r' = r := fun r r' c hr hr' =>
  Check.all_map.mp (Check.all_bind.mp (Check.all_add.mp h).2 r (Finset.mem_univ r)) r'
    (Finset.mem_univ r') (by simp [hr]) (hr'.trans hr.symm)

theorem AliasesWF.intro {idComp : C} {alias_of : R → Option C}
    (notId : ∀ r, alias_of r ≠ some idComp)
    (unique : ∀ r r' c, alias_of r = some c → alias_of r' = some c → r' = r) :
    AliasesWF idComp alias_of :=
  Check.all_add.mpr ⟨Check.all_map.mpr fun r _ => notId r,
    Check.all_bind.mpr fun r _ => Check.all_map.mpr fun r' _ hs he => by
      obtain ⟨c, hc⟩ := Option.isSome_iff_exists.mp hs
      exact unique r r' c hc (he.trans hc)⟩

/-- The native kind admission steps (C-D1.3 native invariant 4, C-D2.8):
Containment and Controls are registered acyclic kinds, so the registry
declares containment acyclic and Controls acyclic, one step each. The
successor theorems take `(mt cont).acyclic = true` and
`(mt controls).acyclic = true` as premises; registry admission supplies them. -/
def nativeKindConds (mt : R → RelMeta) (cont controls : R) : Multiset Check :=
  ⟨(mt cont).acyclic = true⟩ ::ₘ
    {⟨(mt controls).acyclic = true⟩}

/-- The structural projection reads `Id` as final liveness (C-D2.9). -/
theorem projC_idCoherent (idComp : C) (alias_of : R → Option C)
    (controls focus : R) (es : List (ResolvedEffect R C Prm)) (mt : R → RelMeta)
    (O : Observation R C) (B : Finset Entity) (cand : Candidate R C) :
    (projC idComp alias_of controls focus es mt O B cand).idCoherent idComp := by
  intro i
  show compC idComp alias_of cand.compStar (liveC mt idComp es O B cand)
      (finalRel idComp alias_of controls focus es mt O B cand) idComp i = _
  rw [compC_apply]
  exact ite_eq_left rfl

/-- The structural projection reads each forward-component as the set-ness of
its final relation slot (C-D2.9), given alias well-formedness. -/
theorem projC_aliasCoherent (idComp : C) {alias_of : R → Option C}
    (controls focus : R) (es : List (ResolvedEffect R C Prm)) (mt : R → RelMeta)
    (O : Observation R C) (B : Finset Entity) (cand : Candidate R C)
    (hA : AliasesWF idComp alias_of) :
    (projC idComp alias_of controls focus es mt O B cand).aliasCoherent alias_of := by
  intro r c i hr
  have hc : c ≠ idComp := fun h => hA.notId r (h ▸ hr)
  show compC idComp alias_of cand.compStar (liveC mt idComp es O B cand)
      (finalRel idComp alias_of controls focus es mt O B cand) c i =
    (finalRel idComp alias_of controls focus es mt O B cand r i).isSome
  rw [Bool.eq_iff_iff, compC_forward_iff idComp hc hr
    (fun r' hr' => hA.unique r r' c hr hr'), Option.isSome_iff_exists]

/-- C-D2.9 Focus validity of the final slots: each final Focus edge `s -> t`
has `t ≠ s` and a final Controls walk from `t` to `s`. When Controls is not
Focus, the final Controls slot is the repaired Controls graph. When they are
one relation, every edge of the repaired walk from `t` to `s` lies on the cycle
that `s -> t` closes, so Focus cleanup keeps it. -/
theorem finalRel_focusValid {idComp : C} {alias_of : R → Option C} {controls focus : R}
    {es : List (ResolvedEffect R C Prm)} {mt : R → RelMeta}
    {O : Observation R C} {B : Finset Entity} (cand : Candidate R C) {s t}
    (h : finalRel idComp alias_of controls focus es mt O B cand focus s = some t) :
    t ≠ s ∧ GraphReach (finalRel idComp alias_of controls focus es mt O B cand controls) t s := by
  classical
  obtain ⟨hs, -, hne, hgr⟩ := focusEdge cand h
  refine ⟨hne, ?_⟩
  by_cases hCF : controls = focus
  · subst hCF
    set g := gCtrlC mt idComp es controls O B cand
    have hrep : ∀ {a b}, g a = some b →
        a ∈ liveC mt idComp es O B cand ∧ repairedC mt idComp es O B cand controls a = some b :=
      fun {a b} hab =>
        have ha := gCtrlC_edge_srcLive mt idComp es controls O B cand hab
        ⟨ha, (gCtrlC_live mt idComp es controls O B cand ha).symm.trans hab⟩
    have hst : g s = some t := by
      refine (gCtrlC_live mt idComp es controls O B cand hs).trans ?_
      exact ((focusSlot_eq_some_iff idComp alias_of controls controls es mt O B cand s t).mp
        (finalRel_focus_live idComp alias_of controls controls es mt O B cand rfl hs ▸ h)).1
    -- The walk's stops: each reaches `s` (or is `s`) and is reached from `s`.
    let S : Entity → Prop := fun a => (GraphReach g a s ∨ a = s) ∧ GraphReach g s a
    have hnext : ∀ {a b}, g a = some b → S a → (GraphReach g b s ∨ b = s) := by
      rintro a b hab ⟨ha | rfl, -⟩
      · rcases ha.step_inv hab with rfl | hb
        · exact Or.inr rfl
        · exact Or.inl hb
      · obtain rfl : b = t := Option.some_inj.mp (hab.symm.trans hst)
        exact Or.inl hgr
    have hS : ∀ {a b}, g a = some b → S a → S b := fun hab ha =>
      ⟨hnext hab ha, GraphReach.trans ha.2 (GraphReach.edge hab)⟩
    have hkeep : ∀ {a b}, S a → g a = some b →
        finalRel idComp alias_of controls controls es mt O B cand controls a = some b := by
      intro a b ha hab
      obtain ⟨hal, hra⟩ := hrep hab
      have hba : GraphReach g b a := by
        rcases hnext hab ha with hb | rfl
        · exact hb.trans ha.2
        · exact ha.2
      have hne' : b ≠ a := by
        intro hba
        rw [hba] at hab
        have has : a = s := by
          rcases ha.1 with has | has
          · exact (GraphReach.eq_of_fixed hab has).symm
          · exact has
        subst has
        exact hne (Option.some_inj.mp (hst.symm.trans hab))
      rw [finalRel_focus_live idComp alias_of controls controls es mt O B cand rfl hal]
      exact (focusSlot_eq_some_iff idComp alias_of controls controls es mt O B cand a b).mpr
        ⟨hra, hne', hba⟩
    exact (GraphReach.congr_closed (S := S) hkeep hS hgr
      ⟨Or.inl hgr, GraphReach.edge hst⟩).1
  · rw [← gCtrlC_eq_finalRel_controls idComp alias_of controls focus es mt O B cand hCF]
    exact hgr

/-- C-T2.3 (coherence) and C-D2.5 (read assumptions of `O'`): an accepted
candidate over a predecessor whose live set and fresh identities lie in `I`
yields an observation coherent for its native descriptors (C-D1.3): the five
native invariants hold, with Id and forward-component reads by construction,
registered acyclicity by final validation, and Focus validity by Focus
cleanup. The live set lies in `U`. -/
theorem cT2_3_coherent {idComp : C} {alias_of : R → Option C} {controls focus : R}
    {es : List (ResolvedEffect R C Prm)} {mt : R → RelMeta}
    {O : Observation R C} {B : Finset Entity} {β : Prm → Entity}
    (cand : Candidate R C) (hReg : (mt cont).acyclic = true)
    (hA : AliasesWF idComp alias_of) (hL : O.live ⊆ identities)
    (hB : B ⊆ identities) {O' : Observation R C}
    (h : ofCandidate idComp alias_of controls focus cont mark es mt O B β cand = some O') :
    O'.Coherent ⟨idComp, alias_of, controls, focus, cont, mark, mt⟩ := by
  have hvalid := cT2_3_valid cand hReg h
  obtain ⟨hv, rfl⟩ :=
    (ofCandidate_eq_some idComp alias_of controls focus cont mark es mt O B β cand O').mp h
  exact ⟨hvalid, (liveC_subset mt idComp es O B cand).trans (Finset.union_subset hL hB),
    projC_idCoherent idComp alias_of controls focus es mt O B cand,
    projC_aliasCoherent idComp controls focus es mt O B cand hA,
    fun r hr _ => hv.2.1 r hr, fun _ _ hf => finalRel_focusValid cand hf⟩

/-- C-D2.10 (Id row): the successor's Id read of an identity changes only
when its liveness changes. -/
theorem cT2_3_frame_id {idComp : C} {alias_of : R → Option C} {controls focus : R}
    {es : List (ResolvedEffect R C Prm)} {mt : R → RelMeta}
    {O : Observation R C} {B : Finset Entity} (hO : O.idCoherent idComp)
    (cand : Candidate R C) (i : Entity) :
    (projC idComp alias_of controls focus es mt O B cand).componentRead idComp i =
        O.componentRead idComp i ↔
      (i ∈ (projC idComp alias_of controls focus es mt O B cand).live ↔ i ∈ O.live) :=
  Observation.idRead_frame hO
    (projC_idCoherent idComp alias_of controls focus es mt O B cand) i

/-- C-D2.10 (relation-component row): the successor's forward-component read
of `alias_of r = some c` changes only when the set-ness of `R_r` changes. -/
theorem cT2_3_frame_alias {idComp : C} {alias_of : R → Option C} {controls focus : R}
    {es : List (ResolvedEffect R C Prm)} {mt : R → RelMeta}
    {O : Observation R C} {B : Finset Entity} (hO : O.aliasCoherent alias_of)
    (hA : AliasesWF idComp alias_of) (cand : Candidate R C)
    {r : R} {c : C} (hr : alias_of r = some c) (i : Entity) :
    (projC idComp alias_of controls focus es mt O B cand).componentRead c i =
        O.componentRead c i ↔
      ((projC idComp alias_of controls focus es mt O B cand).relTarget r i).isSome =
        (O.relTarget r i).isSome :=
  Observation.forwardRead_frame hO
    (projC_aliasCoherent idComp controls focus es mt O B cand hA) hr i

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
    (hv : validC idComp alias_of controls focus cont mark es mt O B β cand)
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

/-- C-D2.10 (relation frame, Focus row): an unmentioned old Focus slot of a
survivor keeps its original value unless its original target dies (target
cascade repair, excluded by `hlive`) or its repaired edge fails C-D2.9
validity (invalid Focus cleanup, excluded by `hvalid`). -/
theorem cT2_3_frame_focus {idComp : C} {alias_of : R → Option C} {controls focus : R}
    {es : List (ResolvedEffect R C Prm)} {mt : R → RelMeta}
    {O : Observation R C} {B : Finset Entity} {β : Prm → Entity}
    (cand : Candidate R C)
    (hv : validC idComp alias_of controls focus cont mark es mt O B β cand)
    {s} (hs : s ∈ O.live)
    (hd : s ∉ closureC mt idComp es O B cand)
    (hp : (¬ ∃ t, pinsRelSet es focus s t) ∧ ¬ pinsRelClear es focus s ∧
      ¬ relByCompSet alias_of es focus s ∧ ¬ relByCompClear alias_of es focus s)
    (hlive : ∀ t, O.relTarget focus s = some t → t ∈ liveC mt idComp es O B cand)
    (hvalid : ∀ t, repairedC mt idComp es O B cand focus s = some t →
      t ≠ s ∧ GraphReach (gCtrlC mt idComp es controls O B cand) t s) :
    (projC idComp alias_of controls focus es mt O B cand).relTarget focus s =
      O.relTarget focus s := by
  obtain ⟨hwf, _, _, _⟩ := hv
  classical
  have hl : s ∈ liveC mt idComp es O B cand :=
    (cT2_3_frame_live mt cand hs).mpr hd
  have hframe : cand.relStar focus s = O.relTarget focus s := hwf.frameRel s hs focus hp
  have hrep : repairedC mt idComp es O B cand focus s = O.relTarget focus s := by
    unfold repairedC repairTarget
    rw [hframe]
    rcases ht : O.relTarget focus s with _|t
    · rfl
    · exact ite_pos' (hlive t ht)
  show finalRel idComp alias_of controls focus es mt O B cand focus s = O.relTarget focus s
  rcases ht : O.relTarget focus s with _|t
  · rcases hf : finalRel idComp alias_of controls focus es mt O B cand focus s with _|u
    · rfl
    · rw [finalRel_focus_live idComp alias_of controls focus es mt O B cand
        (r := focus) rfl hl] at hf
      obtain ⟨hru, _⟩ :=
        (focusSlot_eq_some_iff idComp alias_of controls focus es mt O B cand s u).mp hf
      rw [hrep, ht] at hru
      exact absurd hru (by simp)
  · have hrt : repairedC mt idComp es O B cand focus s = some t := hrep.trans ht
    obtain ⟨hne, hgr⟩ := hvalid t hrt
    exact focusRetain cand hrt hl hne hgr

/-- C-D2.10 (component frame): an unmentioned old ordinary component of a
survivor keeps its value. -/
theorem cT2_3_frame_comp {idComp : C} {alias_of : R → Option C} {controls focus : R}
    {es : List (ResolvedEffect R C Prm)} {mt : R → RelMeta}
    {O : Observation R C} {B : Finset Entity} {β : Prm → Entity}
    (cand : Candidate R C)
    (hv : validC idComp alias_of controls focus cont mark es mt O B β cand)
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

/-- C-D2.10 (birth, relation targets): an unmentioned relation slot of a new
subject is empty in the successor. -/
theorem cT2_3_birth_rel {idComp : C} {alias_of : R → Option C} {controls focus : R}
    {es : List (ResolvedEffect R C Prm)} {mt : R → RelMeta}
    {O : Observation R C} {B : Finset Entity} {β : Prm → Entity}
    (cand : Candidate R C)
    (hv : validC idComp alias_of controls focus cont mark es mt O B β cand)
    {r s} (hs : s ∈ B) (hn : s ∉ O.live)
    (hp : (¬ ∃ t, pinsRelSet es r s t) ∧ ¬ pinsRelClear es r s ∧
      ¬ relByCompSet alias_of es r s ∧ ¬ relByCompClear alias_of es r s) :
    (projC idComp alias_of controls focus es mt O B cand).relTarget r s = none := by
  obtain ⟨hwf, _, _, _⟩ := hv
  classical
  have hrep : ∀ r', cand.relStar r' s = none → repairedC mt idComp es O B cand r' s = none :=
    fun r' h => by unfold repairedC repairTarget; rw [h]
  have hnone := hwf.newRel s (Finset.mem_union_right _ hs) hn r hp
  show finalRel idComp alias_of controls focus es mt O B cand r s = none
  by_cases hl : s ∈ liveC mt idComp es O B cand
  · by_cases hf : r = focus
    · rw [finalRel_focus_live idComp alias_of controls focus es mt O B cand hf hl]
      subst hf
      unfold focusSlot
      rw [hrep r hnone]
    · rw [finalRel_other idComp alias_of controls focus es mt O B cand hf hl, hrep r hnone]
  · exact finalRel_dead idComp alias_of controls focus es mt O B cand hl

/-- C-D2.10 (birth, components): an unmentioned ordinary component of a new
subject is absent in the successor. -/
theorem cT2_3_birth_comp {idComp : C} {alias_of : R → Option C} {controls focus : R}
    {es : List (ResolvedEffect R C Prm)} {mt : R → RelMeta}
    {O : Observation R C} {B : Finset Entity} {β : Prm → Entity}
    (cand : Candidate R C)
    (hv : validC idComp alias_of controls focus cont mark es mt O B β cand)
    {c s} (ho : ordinaryComp idComp alias_of c) (hs : s ∈ B) (hn : s ∉ O.live)
    (hp : ¬ pinsCompTrue es c s) (hp2 : ¬ pinsCompFalse es c s) :
    (projC idComp alias_of controls focus es mt O B cand).componentRead c s = false := by
  obtain ⟨hwf, _, _, _⟩ := hv
  classical
  show compC idComp alias_of cand.compStar (liveC mt idComp es O B cand)
      (finalRel idComp alias_of controls focus es mt O B cand) c s = false
  rw [compC_ordinary idComp ho]
  split_ifs
  · exact hwf.newComp s (Finset.mem_union_right _ hs) hn c ho ⟨hp, hp2⟩
  · rfl

/-- C-D2.10 (locus frame): if the final observation agrees with the predecessor
on the primitive reads the original locus lookup traverses from `e`, up to its
first marker, the derived locus of `e` is unchanged. -/
theorem cT2_3_frame_locus_sparse {idComp : C} {alias_of : R → Option C}
    {controls focus : R} {es : List (ResolvedEffect R C Prm)} {mt : R → RelMeta}
    {O : Observation R C} (hO : O.Valid cont) {B : Finset Entity} {β : Prm → Entity}
    (cand : Candidate R C) (hReg : (mt cont).acyclic = true)
    (h : ofCandidate idComp alias_of controls focus cont mark es mt O B β cand =
      some (projC idComp alias_of controls focus es mt O B cand))
    {e : Entity} (hwalk : O.lookupAgrees cont mark
      (projC idComp alias_of controls focus es mt O B cand) e) :
    (projC idComp alias_of controls focus es mt O B cand).locus cont mark e =
      O.locus cont mark e :=
  locus_frame_sparse O (projC idComp alias_of controls focus es mt O B cand)
    hO (cT2_3_valid cand hReg h) hwalk

/-- C-T2.3 (locus clause): a locus change in the final observation requires a
change of a primitive read the original lookup traverses before it stops at
its first marker. -/
theorem cT2_3_locus_change_read_change {idComp : C} {alias_of : R → Option C}
    {controls focus : R} {es : List (ResolvedEffect R C Prm)} {mt : R → RelMeta}
    {O : Observation R C} (hO : O.Valid cont) {B : Finset Entity} {β : Prm → Entity}
    (cand : Candidate R C) (hReg : (mt cont).acyclic = true)
    (h : ofCandidate idComp alias_of controls focus cont mark es mt O B β cand =
      some (projC idComp alias_of controls focus es mt O B cand))
    {e : Entity}
    (hdiff : (projC idComp alias_of controls focus es mt O B cand).locus cont mark e ≠
      O.locus cont mark e) :
    (∃ k v, O.ancestor cont k e = some v ∧ O.unmarkedUpTo cont mark e k ∧
        (projC idComp alias_of controls focus es mt O B cand).containerOf cont v ≠
          O.containerOf cont v) ∨
      ∃ k v, O.ancestor cont (k + 1) e = some v ∧ O.unmarkedUpTo cont mark e k ∧
        (projC idComp alias_of controls focus es mt O B cand).componentRead
          mark v ≠ O.componentRead mark v :=
  locus_change_read_change O (projC idComp alias_of controls focus es mt O B cand)
    hO (cT2_3_valid cand hReg h) hdiff

/-- The identities `beta` binds to the `Create` results of `es`, in
declaration order. -/
def createVals (es : List (ResolvedEffect R C Prm)) (β : Prm → Entity) :
    List Entity :=
  es.filterMap fun ef => match ef with | .create p => some (β p) | _ => none

/-- The `Create` result parameters `es` declares. A parameter repeated in `es`
is one parameter and binds one identity. -/
def createParams (es : List (ResolvedEffect R C Prm)) : Set Prm :=
  {p | ResolvedEffect.create p ∈ es}

omit [Fintype R] [DecidableEq R] [DecidableEq C] in
theorem mem_createVals {es : List (ResolvedEffect R C Prm)} {β : Prm → Entity}
    {b : Entity} (h : b ∈ createVals es β) :
    ∃ p, ResolvedEffect.create p ∈ es ∧ β p = b := by
  obtain ⟨ef, hef, hb⟩ := List.mem_filterMap.mp h
  cases ef <;> simp at hb
  exact ⟨_, hef, hb⟩

/-- C-D2.1 and C-D2.2, the conditions on the supplied bindings alone: `B` is
the image of the `Create` results under `beta`, distinct `Create` parameters
bind pairwise distinct identities, and each member of `B` is eligible
(`FreshAt`) at a frontier of `O` (`FrontierAt`). -/
def NominalInputs (es : List (ResolvedEffect R C Prm))
    (O : Observation R C) (B : Finset Entity) (β : Prm → Entity)
    (F : Entity) : Prop :=
  FrontierAt F O ∧ FreshAt F B ∧ B = (createVals es β).toFinset ∧
    Set.InjOn β (createParams es)

/-- C-D2.1 and C-D2.2: the supplied bindings, and the live-set condition on
the successor. Every member of `B` is live in `O'`, and new live identities
lie in `B`. -/
def NominalBindings (es : List (ResolvedEffect R C Prm))
    (O : Observation R C) (B : Finset Entity) (β : Prm → Entity)
    (O' : Observation R C) (F : Entity) : Prop :=
  NominalInputs es O B β F ∧ (∀ b ∈ B, b ∈ O'.live) ∧ O'.live ⊆ Uset O B

/-- C-D2.5(2): some structural candidate produces `O'` by the native
construction. -/
def NominalProjection (idComp : C) (alias_of : R → Option C) (controls focus cont : R)
    (mark : C)
    (es : List (ResolvedEffect R C Prm)) (mt : R → RelMeta)
    (O : Observation R C) (B : Finset Entity) (β : Prm → Entity)
    (O' : Observation R C) : Prop :=
  ∃ cand, ofCandidate idComp alias_of controls focus cont mark es mt O B β cand = some O'

/-- C-D2.5(3): every final effect clause in C-D2.3. -/
def NominalClauses (idComp : C) (alias_of : R → Option C) (cont : R) (mark : C)
    (es : List (ResolvedEffect R C Prm)) (O' : Observation R C)
    (β : Prm → Entity) : Prop :=
  finalClausesC idComp alias_of cont mark es O' β

/--
The combined relation `Nominal(O, beta, O')` of C-D2.5. Applicability is an
additional precondition owned by the planning and execution sections
(C-D2.1). Exhaustive successor enumeration is C-T3.5.
-/
def Nominal (idComp : C) (alias_of : R → Option C) (controls focus cont : R) (mark : C)
    (es : List (ResolvedEffect R C Prm)) (mt : R → RelMeta)
    (O : Observation R C) (B : Finset Entity) (β : Prm → Entity)
    (O' : Observation R C) (F : Entity) : Prop :=
  NominalBindings es O B β O' F ∧
    NominalProjection idComp alias_of controls focus cont mark es mt O B β O' ∧
    NominalClauses idComp alias_of cont mark es O' β

/-- C-T2.4 (soundness): construction followed by final validation, on
supplied in-domain bindings, yields a nominal successor. The successor-side
binding conditions follow from the construction: the final live set is
`U` minus the death closure, and each member of `B` is `beta p` for a
`Create(p)` whose final clause validation rechecks. -/
theorem cT2_4_sound {idComp : C} {alias_of : R → Option C} {controls focus : R}
    {es : List (ResolvedEffect R C Prm)} {mt : R → RelMeta}
    {O : Observation R C} {B : Finset Entity} {β : Prm → Entity}
    {O' : Observation R C} {F : Entity} {cand : Candidate R C}
    (hin : NominalInputs es O B β F)
    (h : ofCandidate idComp alias_of controls focus cont mark es mt O B β cand = some O') :
    Nominal idComp alias_of controls focus cont mark es mt O B β O' F := by
  obtain ⟨hv, rfl⟩ :=
    (ofCandidate_eq_some idComp alias_of controls focus cont mark es mt O B β cand _).mp h
  have hcl := hv.2.2.2
  refine ⟨⟨hin, fun b hb => ?_, liveC_subset mt idComp es O B cand⟩, ⟨cand, h⟩, hcl⟩
  rw [hin.2.2.1, List.mem_toFinset] at hb
  obtain ⟨p, hp, rfl⟩ := mem_createVals hb
  exact hcl _ hp

/-- C-T2.4 (acceptance equivalence): an `O'` is a nominal successor exactly
when the supplied bindings meet their domains and some candidate passes
construction and final validation to produce `O'`. Final validation adds no
restriction beyond its listed clauses. Completeness of the choice
enumeration is C-T3.5, not this theorem. -/
theorem cT2_4_acceptIff {idComp : C} {alias_of : R → Option C} {controls focus : R}
    {es : List (ResolvedEffect R C Prm)} {mt : R → RelMeta}
    {O : Observation R C} {B : Finset Entity} {β : Prm → Entity}
    (O' : Observation R C) (F : Entity) :
    Nominal idComp alias_of controls focus cont mark es mt O B β O' F ↔
      NominalInputs es O B β F ∧
        ∃ cand, ofCandidate idComp alias_of controls focus cont mark es mt O B β cand = some O' :=
  ⟨fun ⟨hb, hp, _⟩ => ⟨hb.1, hp⟩, fun ⟨hin, _, hc⟩ => cT2_4_sound hin hc⟩

/-- C-D2.5: every `O'` related by Nominal satisfies C-D1.3's read
assumptions; a rejected candidate yields no successor rather than an
incoherent one. -/
theorem nominal_successor_valid {idComp : C} {alias_of : R → Option C} {controls focus : R}
    {es : List (ResolvedEffect R C Prm)} {mt : R → RelMeta}
    {O : Observation R C} {B : Finset Entity} {β : Prm → Entity} {O' : Observation R C}
    {F : Entity} (hN : Nominal idComp alias_of controls focus cont mark es mt O B β O' F)
    (hReg : (mt cont).acyclic = true) : O'.Valid cont := by
  obtain ⟨_, hproj, _⟩ := hN
  obtain ⟨cand, hc⟩ := hproj
  exact cT2_3_valid cand hReg hc

/-- C-D2.5 (read assumptions of `O'`): every `O'` related by Nominal is
coherent (C-D1.3) for its native descriptors. The frontier of `NominalInputs`
puts the predecessor's live set in `I`, and freshness eligibility puts `B`
there. -/
theorem nominal_successor_coherent {idComp : C} {alias_of : R → Option C}
    {controls focus : R} {es : List (ResolvedEffect R C Prm)} {mt : R → RelMeta}
    {O : Observation R C} {B : Finset Entity} {β : Prm → Entity} {O' : Observation R C}
    {F : Entity} (hN : Nominal idComp alias_of controls focus cont mark es mt O B β O' F)
    (hReg : (mt cont).acyclic = true) (hA : AliasesWF idComp alias_of) :
    O'.Coherent ⟨idComp, alias_of, controls, focus, cont, mark, mt⟩ := by
  obtain ⟨⟨⟨⟨_, hFM, hFL⟩, hFresh, _⟩, _⟩, ⟨cand, hc⟩, _⟩ := hN
  have hL : O.live ⊆ identities := fun e he =>
    Finset.mem_Icc.mpr ⟨Nat.zero_le e, (hFL e he).le.trans hFM⟩
  have hB : B ⊆ identities := fun b hb =>
    Finset.mem_Icc.mpr ⟨Nat.zero_le b, (hFresh b hb).2⟩
  exact cT2_3_coherent cand hReg hA hL hB hc

end Construction

/-! # Covariance of the construction under relabeling (C-T3.4)

C-T3.4's transition component: a relabeling `pi` (a bijection fixing the
effect-named identities and `B`) transports the whole C-D2.6 to C-D2.9
construction: the construction on `pi O` with the transported candidate `pi`
of the candidate is `pi` of the construction on `O`. Every step of the
chain (closure, repair, Controls, Focus, final slots, derived reads,
validation) commutes with the covariant transport. -/

section Covariance

variable {R C Prm : Type} [Fintype R] [DecidableEq R] [DecidableEq C]
variable {cont : R} {mark : C}

/-- The effect-named identities are fixed by the relabeling. -/
abbrev FixesEffects (p : Entity ≃ Entity)
    (es : List (ResolvedEffect R C Prm)) : Prop :=
  ∀ ef ∈ es, ∀ v ∈ efEntities ef, p v = v

/-- The fixed-point property transfers to the inverse renaming. -/
theorem FixesEffects.symm {p : Entity ≃ Entity}
    {es : List (ResolvedEffect R C Prm)} (h : FixesEffects p es) :
    FixesEffects p.symm es := by
  intro ef hef v hv
  have hpv : p v = v := h ef hef v hv
  have h1 : v = p.symm v := by
    have h2 : p.symm (p v) = p.symm v := congrArg (⇑p.symm) hpv
    rwa [Equiv.symm_apply_apply] at h2
  exact h1.symm

theorem image_fix (p : Entity ≃ Entity) (S : Finset Entity) (h : fixes p S) :
    S.image p = S := by
  apply Finset.ext
  intro a
  rw [Finset.mem_image]
  constructor
  · rintro ⟨s, hs, rfl⟩
    exact (h s hs).symm ▸ hs
  · intro ha
    exact ⟨a, ha, h a ha⟩

/-- C-T3.4 (covariance of the transport itself): the renaming `p.symm` is a
two-sided inverse of `Observation.map p`. -/
theorem Observation.map_symm_map (p : Entity ≃ Entity) (O : Observation R C) :
    Observation.map p.symm (Observation.map p O) = O := by
  cases O
  simp only [Observation.map]
  congr
  · simp [Finset.image_image]
  · funext r j
    simp
  · funext c j
    simp

/-- Liveness and the derived containment structure transport with `pi`. -/
theorem InArea.map (p : Entity ≃ Entity) {O : Observation R C} {e x}
    (h : InArea cont mark O e x) : InArea cont mark (Observation.map p O) (p e) (p x) := by
  induction h with
  | root => exact InArea.root ..
  | descend hc hct hmark ih =>
      exact InArea.descend ih
        (by rw [Observation.containerOf_map, hct]; rfl)
        (by rwa [Observation.component_map])

theorem InArea.map_inv (p : Entity ≃ Entity) {O : Observation R C} {e x}
    (h : InArea cont mark (Observation.map p O) (p e) (p x)) : InArea cont mark O e x := by
  have := InArea.map p.symm h
  rwa [Observation.map_symm_map, Equiv.symm_apply_apply, Equiv.symm_apply_apply] at this

/-- Fixing every named identity leaves the effect list unchanged. -/
theorem mapEffects_of_fixes {p : Entity ≃ Entity} {es : List (ResolvedEffect R C Prm)}
    (h : FixesEffects p es) : mapEffects p es = es :=
  (List.map_congr_left fun ef hef => ResolvedEffect.map_of_fixes (h ef hef)).trans
    (List.map_id es)

/-- C-T3.4 (clause component, covariant form): every C-D2.3 final clause of
`es` that holds of `(O', beta)` holds of `(pi O', pi beta)` for the effects
moved by `pi`. Each clause reads its named identities and the live set, and
both move together. -/
theorem cT3_4_clauses_cov {idComp : C} {alias_of : R → Option C}
    {es : List (ResolvedEffect R C Prm)}
    {O' : Observation R C} {β : Prm → Entity} (p : Entity ≃ Entity)
    (hC : finalClausesC idComp alias_of cont mark es O' β) :
    finalClausesC idComp alias_of cont mark (mapEffects p es) (Observation.map p O')
      (p ∘ β) := by
  intro ef' hef'
  obtain ⟨ef, hef, rfl⟩ := List.mem_map.mp hef'
  have hCef := hC ef hef
  cases ef with
  | setRelation e r t =>
      show (Observation.map p O').relTarget r (p e) = some (p t)
      rw [Observation.relation_map, hCef]
      rfl
  | clearRelation e r =>
      show (Observation.map p O').relTarget r (p e) = none
      rw [Observation.relation_map, hCef]
      rfl
  | setComponent e c =>
      show (c = idComp → p e ∈ (Observation.map p O').live) ∧
          (∀ r, alias_of r = some c → ∃ t, (Observation.map p O').relTarget r (p e) = some t) ∧
          (ordinaryComp idComp alias_of c → (Observation.map p O').componentRead c (p e))
      obtain ⟨h1, h2, h3⟩ := hCef
      refine ⟨fun hc => (mem_map_live p O' e).mpr (h1 hc), fun r har => ?_,
        fun hoc => by rw [Observation.component_map]; exact h3 hoc⟩
      obtain ⟨t, ht⟩ := h2 r har
      exact ⟨p t, by rw [Observation.relation_map, ht]; rfl⟩
  | removeComponent e c =>
      show (c = idComp → p e ∉ (Observation.map p O').live) ∧
          (∀ r, alias_of r = some c → (Observation.map p O').relTarget r (p e) = none) ∧
          (ordinaryComp idComp alias_of c → ¬ (Observation.map p O').componentRead c (p e))
      obtain ⟨h1, h2, h3⟩ := hCef
      refine ⟨fun hc hmem => h1 hc ((mem_map_live p O' e).mp hmem), fun r har => ?_,
        fun hoc => by rw [Observation.component_map]; exact h3 hoc⟩
      rw [Observation.relation_map, h2 r har]
      rfl
  | setLocus e t =>
      show ∀ x, InArea cont mark (Observation.map p O') (p e) x →
        (Observation.map p O').locus cont mark x = some (p t)
      intro x hx
      obtain ⟨y, rfl⟩ := p.surjective x
      rw [Observation.locus_map, hCef y (InArea.map_inv p hx)]
      rfl
  | clearLocus e =>
      show ∀ x, InArea cont mark (Observation.map p O') (p e) x →
        (Observation.map p O').locus cont mark x = none
      intro x hx
      obtain ⟨y, rfl⟩ := p.surjective x
      rw [Observation.locus_map, hCef y (InArea.map_inv p hx)]
      rfl
  | create q =>
      exact Finset.mem_image.mpr ⟨β q, hCef, rfl⟩
  | destroy e =>
      show p e ∉ (Observation.map p O').live
      exact fun h => hCef ((mem_map_live p O' e).mp h)

/-- C-T3.4 (clause component): every C-D2.3 final clause holds of
`(pi O', pi beta)` exactly when it holds of `(O', beta)`. The fixed effects
name only identities in `N`, and the liveness clauses transport by covariance
of the live set. -/
theorem cT3_4_clauses {idComp : C} {alias_of : R → Option C}
    {es : List (ResolvedEffect R C Prm)}
    {O' : Observation R C} {β : Prm → Entity} (p : Entity ≃ Entity)
    (hEs : FixesEffects p es)
    (hC : finalClausesC idComp alias_of cont mark es O' β) :
    finalClausesC idComp alias_of cont mark es (Observation.map p O') (p ∘ β) := by
  have h := cT3_4_clauses_cov p hC
  rwa [mapEffects_of_fixes hEs] at h

/-- Membership along an image transport. -/
theorem mem_image_map (p : Entity ≃ Entity) (S : Finset Entity) (x : Entity) :
    p x ∈ S.image p ↔ x ∈ S := by
  rw [Finset.mem_image]
  constructor
  · rintro ⟨y, hy, h⟩
    exact (p.injective h) ▸ hy
  · intro hx
    exact ⟨x, hx, rfl⟩

theorem mem_image_map' (p : Entity ≃ Entity) (S : Finset Entity) (y : Entity) :
    y ∈ S.image p ↔ p.symm y ∈ S := by
  rw [Finset.mem_image]
  constructor
  · rintro ⟨x, hx, rfl⟩
    rw [Equiv.symm_apply_apply]
    exact hx
  · intro hy
    exact ⟨p.symm y, hy, Equiv.apply_symm_apply p y⟩

/-- Covariant transport of a functional target map (C-T3.4): the relabeling
moves both endpoints of every edge. -/
def GraphMap (p : Entity ≃ Entity) (g : Entity → Option Entity) :
    Entity → Option Entity :=
  fun j => (g (p.symm j)).map p

theorem GraphMap_apply (p : Entity ≃ Entity) (g : Entity → Option Entity) (x) :
    GraphMap p g (p x) = (g x).map p := by
  simp [GraphMap]

theorem GraphMap_none (p : Entity ≃ Entity) (g : Entity → Option Entity) (x)
    (h : g x = none) : GraphMap p g (p x) = none := by
  rw [GraphMap_apply, h]
  rfl

theorem GraphMap_some (p : Entity ≃ Entity) (g : Entity → Option Entity) (x y)
    (h : g x = some y) : GraphMap p g (p x) = some (p y) := by
  rw [GraphMap_apply, h]
  rfl

/-- The covariant transport of a candidate patch (C-T3.4): both arguments of
the relation and component tables move with `pi`. -/
def Candidate.map (p : Entity ≃ Entity) (cand : Candidate R C) : Candidate R C where
  relStar := fun r j => (cand.relStar r (p.symm j)).map p
  compStar := fun c j => cand.compStar c (p.symm j)

theorem Candidate.relStar_map (p : Entity ≃ Entity) (cand : Candidate R C)
    (r : R) (x : Entity) :
    (Candidate.map p cand).relStar r (p x) = (cand.relStar r x).map p := by
  show (cand.relStar r (p.symm (p x))).map p = (cand.relStar r x).map p
  rw [Equiv.symm_apply_apply]

theorem Candidate.compStar_map (p : Entity ≃ Entity) (cand : Candidate R C)
    (c : C) (x : Entity) :
    (Candidate.map p cand).compStar c (p x) = cand.compStar c x := by
  show cand.compStar c (p.symm (p x)) = cand.compStar c x
  rw [Equiv.symm_apply_apply]

theorem Candidate.relStar_map' (p : Entity ≃ Entity) (cand : Candidate R C)
    (r : R) (j : Entity) :
    (Candidate.map p cand).relStar r j = (cand.relStar r (p.symm j)).map p := rfl

theorem Candidate.compStar_map' (p : Entity ≃ Entity) (cand : Candidate R C)
    (c : C) (j : Entity) :
    (Candidate.map p cand).compStar c j = cand.compStar c (p.symm j) := rfl

/-- The candidate transport is a two-sided inverse. -/
theorem Candidate.map_symm (p : Entity ≃ Entity) (cand : Candidate R C) :
    Candidate.map p.symm (Candidate.map p cand) = cand := by
  cases cand with | mk rs cs =>
  rw [Candidate.mk.injEq]
  constructor
  · funext r j
    show Option.map (⇑p.symm) (Option.map (⇑p) (rs r (p.symm (p j)))) = rs r j
    rw [Equiv.symm_apply_apply p j]
    rcases h : rs r j with _|y
    · rfl
    · rw [Option.map_some, Option.map_some, Equiv.symm_apply_apply]
  · funext c j
    show cs c (p.symm (p j)) = cs c j
    rw [Equiv.symm_apply_apply p j]

/-- `U = O.L ∪ B` transports when `B` moves with the live set. -/
theorem Uset_cov (p : Entity ≃ Entity) (O : Observation R C) (B : Finset Entity) :
    Uset (Observation.map p O) (B.image p) = (Uset O B).image p :=
  (Finset.image_union (f := ⇑p) O.live B).symm

/-- `U = O.L ∪ B` transports: the relabeling fixes `B`. -/
theorem Uset_map (p : Entity ≃ Entity) (O : Observation R C) (B : Finset Entity)
    (hB : fixes p B) :
    Uset (Observation.map p O) B = (Uset O B).image p := by
  have h := Uset_cov p O B
  rwa [image_fix p B hB] at h

/-- Pointwise `Bool` agreement gives `any` agreement. -/
theorem any_congr_prop {α : Type} {l : List α} {p q : α → Bool}
    (h : ∀ a ∈ l, p a = q a) : l.any p = l.any q := by
  induction l with
  | nil => rfl
  | cons a l ih =>
      rw [List.any_cons, List.any_cons, h a List.mem_cons_self,
        ih (fun b hb => h b (by rw [List.mem_cons]; exact Or.inr hb))]

/-- A moved effect names the moved point as a root exactly when the original
names the original point. -/
theorem namesRoot_map (p : Entity ≃ Entity) (idComp : C) (v : Entity)
    (ef : ResolvedEffect R C Prm) :
    namesRoot idComp (p v) (ef.map p) = namesRoot idComp v ef := by
  cases ef <;> simp [namesRoot, ResolvedEffect.map]

/-- Reading a `Destroy`/`RemoveComponent (Id)` test of the moved effects
through `p v` equals reading the original effects through `v`. -/
theorem d0Test_cov (p : Entity ≃ Entity) (es : List (ResolvedEffect R C Prm))
    (idComp : C) (v : Entity) :
    (mapEffects p es).any (namesRoot idComp (p v)) = es.any (namesRoot idComp v) := by
  rw [mapEffects, List.any_map]
  exact any_congr_prop fun ef _ => namesRoot_map p idComp v ef

/-- Reading a `Destroy`/`RemoveComponent (Id)` test through the point `p v`
equals reading it through `v`: the named identities are fixed. -/
theorem d0Test_congr (p : Entity ≃ Entity) {es : List (ResolvedEffect R C Prm)}
    (hEs : FixesEffects p es) (idComp : C) (v : Entity) :
    es.any (namesRoot idComp (p v)) = es.any (namesRoot idComp v) := by
  have h := d0Test_cov p es idComp v
  rwa [mapEffects_of_fixes hEs] at h

/-- The closure roots transport with the moved effects. -/
theorem D0Of_cov (p : Entity ≃ Entity) (es : List (ResolvedEffect R C Prm))
    (idComp : C) (U : Finset Entity) :
    D0Of idComp (mapEffects p es) (U.image p) = (D0Of idComp es U).image p := by
  apply Finset.ext
  intro s
  simp only [D0Of, Finset.mem_filter, Finset.mem_image]
  constructor
  · rintro ⟨⟨u, hu, rfl⟩, hd⟩
    exact ⟨u, ⟨hu, by rw [← d0Test_cov p es idComp u]; exact hd⟩, rfl⟩
  · rintro ⟨u, ⟨hu, hd⟩, rfl⟩
    exact ⟨⟨u, hu, rfl⟩, by rw [d0Test_cov p es idComp u]; exact hd⟩

/-- The closure roots transport: effects are fixed by `hEs`. -/
theorem D0Of_map (p : Entity ≃ Entity) {es : List (ResolvedEffect R C Prm)}
    (hEs : FixesEffects p es) (idComp : C) (U : Finset Entity) :
    D0Of idComp es (U.image p) = (D0Of idComp es U).image p := by
  have h := D0Of_cov p es idComp U
  rwa [mapEffects_of_fixes hEs] at h

/-- Exact predecessor enumeration transports along the walk. -/
theorem predsOf_map (p : Entity ≃ Entity) (P : R → Entity → Option Entity)
    (U : Finset Entity) (r : R) (t : Entity) :
    predsOf (fun r' => GraphMap p (P r')) (U.image p) r (p t) =
      (predsOf P U r t).image p := by
  apply Finset.ext
  intro s
  simp only [mem_predsOf, Finset.mem_image]
  constructor
  · rintro ⟨⟨u, hu, rfl⟩, h⟩
    rcases hP : P r u with _|w
    · rw [GraphMap_none p (P r) u hP] at h
      exact absurd h (by simp)
    · rw [GraphMap_some p (P r) u w hP] at h
      have hw : w = t := p.injective (Option.some_inj.mp h)
      exact ⟨u, ⟨hu, hP.trans (congrArg some hw)⟩, rfl⟩
  · rintro ⟨u, ⟨hu, hP⟩, rfl⟩
    exact ⟨⟨u, hu, rfl⟩, by rw [GraphMap_apply, hP]; rfl⟩

/-- One closure step transports. -/
theorem closeStep_image (p : Entity ≃ Entity) (rs : Finset R)
    (preds preds' : R → Entity → Finset Entity) (D0 D : Finset Entity)
    (hpr : ∀ r t, preds' r (p t) = (preds r t).image p) :
    closeStep rs preds' (D0.image p) (D.image p) =
      (closeStep rs preds D0 D).image p := by
  apply Finset.ext
  intro x
  simp only [mem_closeStep, Finset.mem_image]
  constructor
  · rintro (⟨u, hu, rfl⟩ | ⟨u, hu, rfl⟩ | ⟨t, ⟨u, hu, rfl⟩, r, hr, hx⟩)
    · exact ⟨u, Or.inl hu, rfl⟩
    · exact ⟨u, Or.inr (Or.inl hu), rfl⟩
    · rw [hpr r u] at hx
      obtain ⟨w, hw, rfl⟩ := Finset.mem_image.mp hx
      exact ⟨w, Or.inr (Or.inr ⟨u, hu, r, hr, hw⟩), rfl⟩
  · rintro ⟨v, h, rfl⟩
    rcases h with hv | hv | ⟨t, ht, r, hr, hs⟩
    · exact Or.inl ⟨v, hv, rfl⟩
    · exact Or.inr (Or.inl ⟨v, hv, rfl⟩)
    · refine Or.inr (Or.inr ⟨p t, ⟨⟨t, ht, rfl⟩, r, hr, ?_⟩⟩)
      rw [hpr]
      exact Finset.mem_image.mpr ⟨v, hs, rfl⟩

/-- A conjugated operator commutes with the bounded iteration. -/
theorem iterate_image_of_commute (p : Entity ≃ Entity)
    (f g : Finset Entity → Finset Entity)
    (hcomm : ∀ D, g (D.image p) = (f D).image p) :
    ∀ (n : Nat) (S : Finset Entity),
      Nat.iterate g n (S.image p) = (Nat.iterate f n S).image p := by
  intro n
  induction n with
  | zero => intro S; rfl
  | succ n ih =>
      intro S
      have h1 : Nat.iterate g (n + 1) (S.image p) = g (Nat.iterate g n (S.image p)) :=
        Function.iterate_succ_apply' g n (S.image p)
      have h2 : Nat.iterate f (n + 1) S = f (Nat.iterate f n S) :=
        Function.iterate_succ_apply' f n S
      rw [h1, ih S, hcomm, ← h2]

/-- The death closure transports with the moved effects and Create set. -/
theorem closureC_cov (p : Entity ≃ Entity) (es : List (ResolvedEffect R C Prm))
    (idComp : C) (mt : R → RelMeta)
    (O : Observation R C) (B : Finset Entity) (cand : Candidate R C) :
    closureC mt idComp (mapEffects p es) (Observation.map p O) (B.image p)
        (Candidate.map p cand) =
      (closureC mt idComp es O B cand).image p := by
  classical
  unfold closureC
  rw [show (Candidate.map p cand).relStar = fun r' => GraphMap p (cand.relStar r') from
    funext fun r' => rfl]
  rw [Uset_cov p O B]
  have hcard : ((Uset O B).image p).card = (Uset O B).card :=
    Finset.card_image_of_injective _ p.injective
  rw [hcard]
  have hD0 : D0Of idComp (mapEffects p es) ((Uset O B).image p) =
      (D0Of idComp es (Uset O B)).image p := D0Of_cov p es idComp (Uset O B)
  have hpr : ∀ r t, predsOf (fun r' => GraphMap p (cand.relStar r'))
      ((Uset O B).image p) r (p t) =
      (predsOf (cand.relStar) (Uset O B) r t).image p :=
    fun r t => predsOf_map p cand.relStar (Uset O B) r t
  have hcomm : ∀ D,
      closeStep (rsOf mt)
        (predsOf (fun r' => GraphMap p (cand.relStar r')) ((Uset O B).image p))
        (D0Of idComp (mapEffects p es) ((Uset O B).image p)) (D.image p)
        = (closeStep (rsOf mt) (predsOf cand.relStar (Uset O B))
            (D0Of idComp es (Uset O B)) D).image p := by
    intro D
    rw [hD0]
    exact closeStep_image p (rsOf mt)
      (predsOf cand.relStar (Uset O B))
      (predsOf (fun r' => GraphMap p (cand.relStar r')) ((Uset O B).image p))
      (D0Of idComp es (Uset O B)) D hpr
  have h0 : (∅ : Finset Entity).image p = ∅ := by simp
  rw [← h0, iterate_image_of_commute p
    (fun D => closeStep (rsOf mt) (predsOf cand.relStar (Uset O B))
      (D0Of idComp es (Uset O B)) D)
    (fun D => closeStep (rsOf mt)
      (predsOf (fun r' => GraphMap p (cand.relStar r')) ((Uset O B).image p))
      (D0Of idComp (mapEffects p es) ((Uset O B).image p)) D) hcomm]
  rfl

/-- The death closure transports. -/
theorem closureC_map (p : Entity ≃ Entity) {es : List (ResolvedEffect R C Prm)}
    (hEs : FixesEffects p es) (idComp : C) (mt : R → RelMeta)
    (O : Observation R C) (B : Finset Entity) (cand : Candidate R C)
    (hB : fixes p B) :
    closureC mt idComp es (Observation.map p O) B (Candidate.map p cand) =
      (closureC mt idComp es O B cand).image p := by
  have h := closureC_cov p es idComp mt O B cand
  rwa [mapEffects_of_fixes hEs, image_fix p B hB] at h

/-- The survivor set transports with the moved effects and Create set. -/
theorem liveC_cov (p : Entity ≃ Entity) (es : List (ResolvedEffect R C Prm))
    (idComp : C) (mt : R → RelMeta)
    (O : Observation R C) (B : Finset Entity) (cand : Candidate R C) :
    liveC mt idComp (mapEffects p es) (Observation.map p O) (B.image p)
        (Candidate.map p cand) =
      (liveC mt idComp es O B cand).image p := by
  unfold liveC
  rw [closureC_cov p es idComp mt O B cand, Uset_cov p O B]
  exact (Finset.image_sdiff (f := ⇑p) (Uset O B)
    (closureC mt idComp es O B cand) p.injective).symm

/-- The survivor set transports. -/
theorem liveC_map (p : Entity ≃ Entity) {es : List (ResolvedEffect R C Prm)}
    (hEs : FixesEffects p es) (idComp : C) (mt : R → RelMeta)
    (O : Observation R C) (B : Finset Entity) (cand : Candidate R C)
    (hB : fixes p B) :
    liveC mt idComp es (Observation.map p O) B (Candidate.map p cand) =
      (liveC mt idComp es O B cand).image p := by
  have h := liveC_cov p es idComp mt O B cand
  rwa [mapEffects_of_fixes hEs, image_fix p B hB] at h

/-- The reparent walk transports step by step. -/
theorem reparentWalk_map (p : Entity ≃ Entity) (f : Entity → Option Entity)
    (D : Finset Entity) :
    ∀ n t, reparentWalk (GraphMap p f) (D.image p) n (p t) =
      (reparentWalk f D n t).map p := by
  intro n
  induction n with
  | zero => intro t; rfl
  | succ n ih =>
      intro t
      rw [reparentWalk_succ, reparentWalk_succ]
      by_cases hd : t ∈ D
      · rw [if_neg (fun h => h ((mem_image_map p D t).mpr hd)), if_neg (fun h => h hd),
          GraphMap_apply]
        rcases hf : f t with _|t'
        · rfl
        · exact ih t'
      · rw [if_pos (fun hm => hd ((mem_image_map p D t).mp hm)), if_pos hd]
        rfl

/-- The per-slot repair transports. -/
theorem repairTarget_map (p : Entity ≃ Entity) (mt : R → RelMeta)
    (P : R → Entity → Option Entity) (D L' : Finset Entity) (r : R)
    (s : Entity) :
    repairTarget mt (fun r' => GraphMap p (P r')) (D.image p) (L'.image p) r (p s) =
      (repairTarget mt P D L' r s).map p := by
  classical
  unfold repairTarget
  dsimp only
  rcases hP : P r s with _|t
  · rw [GraphMap_apply, hP]
    rfl
  · rw [GraphMap_apply, hP, Option.map_some]
    dsimp only
    by_cases hL : t ∈ L'
    · rw [if_pos ((mem_image_map p L' t).mpr hL), if_pos hL, Option.map_some]
    · rw [if_neg (fun h => hL ((mem_image_map p L' t).mp h)), if_neg hL]
      by_cases hrr : reparentRel mt r
      · rw [if_pos hrr, if_pos hrr, Finset.card_image_of_injective _ p.injective,
          reparentWalk_map]
      · rw [if_neg hrr, if_neg hrr, Option.map_none]

/-- The repaired graph transports with the moved effects and Create set. -/
theorem repairedC_cov (p : Entity ≃ Entity) (es : List (ResolvedEffect R C Prm))
    (idComp : C) (mt : R → RelMeta)
    (O : Observation R C) (B : Finset Entity) (cand : Candidate R C) (r : R) (s : Entity) :
    repairedC mt idComp (mapEffects p es) (Observation.map p O) (B.image p)
        (Candidate.map p cand) r (p s) =
      (repairedC mt idComp es O B cand r s).map p := by
  classical
  unfold repairedC
  have hrel : (Candidate.map p cand).relStar = fun r' => GraphMap p (cand.relStar r') :=
    funext fun r' => rfl
  rw [hrel, closureC_cov p es idComp mt O B cand,
    liveC_cov p es idComp mt O B cand,
    repairTarget_map p mt (cand.relStar) (closureC mt idComp es O B cand)
      (liveC mt idComp es O B cand) r s]

/-- The repaired graph transports. -/
theorem repairedC_map (p : Entity ≃ Entity) {es : List (ResolvedEffect R C Prm)}
    (hEs : FixesEffects p es) (idComp : C) (mt : R → RelMeta)
    (O : Observation R C) (B : Finset Entity) (cand : Candidate R C)
    (hB : fixes p B) (r : R) (s : Entity) :
    repairedC mt idComp es (Observation.map p O) B (Candidate.map p cand) r (p s) =
      (repairedC mt idComp es O B cand r s).map p := by
  have h := repairedC_cov p es idComp mt O B cand r s
  rwa [mapEffects_of_fixes hEs, image_fix p B hB] at h

/-- The repaired Controls graph transports with the moved effects and Create
set. -/
theorem gCtrlC_cov (p : Entity ≃ Entity) (es : List (ResolvedEffect R C Prm))
    (idComp : C) (mt : R → RelMeta) (controls : R)
    (O : Observation R C) (B : Finset Entity) (cand : Candidate R C) (s : Entity) :
    gCtrlC mt idComp (mapEffects p es) controls (Observation.map p O) (B.image p)
        (Candidate.map p cand) (p s) =
      (gCtrlC mt idComp es controls O B cand s).map p := by
  classical
  unfold gCtrlC
  rw [liveC_cov p es idComp mt O B cand,
    repairedC_cov p es idComp mt O B cand controls s]
  by_cases hs : s ∈ liveC mt idComp es O B cand
  · rw [if_pos ((mem_image_map p _ s).mpr hs), if_pos hs]
  · rw [if_neg (fun h => hs ((mem_image_map p _ s).mp h)), if_neg hs]
    rfl

/-- The repaired Controls graph transports. -/
theorem gCtrlC_map (p : Entity ≃ Entity) {es : List (ResolvedEffect R C Prm)}
    (hEs : FixesEffects p es) (idComp : C) (mt : R → RelMeta) (controls : R)
    (O : Observation R C) (B : Finset Entity) (cand : Candidate R C)
    (hB : fixes p B) (s : Entity) :
    gCtrlC mt idComp es controls (Observation.map p O) B (Candidate.map p cand) (p s) =
      (gCtrlC mt idComp es controls O B cand s).map p := by
  have h := gCtrlC_cov p es idComp mt controls O B cand s
  rwa [mapEffects_of_fixes hEs, image_fix p B hB] at h

/-- Walks transport along the renaming. -/
theorem GraphReach.fmap (p : Entity ≃ Entity) {f : Entity → Option Entity} :
    ∀ {a b}, GraphReach f a b → GraphReach (GraphMap p f) (p a) (p b)
  | a, b, GraphReach.edge h => GraphReach.edge (GraphMap_some p f a b h)
  | _, _, GraphReach.trans h1 h2 => GraphReach.trans (fmap p h1) (fmap p h2)

theorem GraphReach.fmap_inv (p : Entity ≃ Entity) {f : Entity → Option Entity} :
    ∀ {x y}, GraphReach (GraphMap p f) x y → GraphReach f (p.symm x) (p.symm y)
  | x, y, GraphReach.edge h => by
      have h1 : (f (p.symm x)).map p = some y := h
      rcases hb : f (p.symm x) with _|b
      · rw [hb, Option.map_none] at h1
        exact absurd h1 (by simp)
      · rw [hb, Option.map_some] at h1
        have hby : p b = y := Option.some.inj h1
        subst hby
        exact GraphReach.edge
          (hb.trans (congrArg Option.some (Equiv.symm_apply_apply p b)).symm)
  | _, _, GraphReach.trans h1 h2 => GraphReach.trans (fmap_inv p h1) (fmap_inv p h2)

/-- Graph acyclicity transports. -/
theorem GraphAcyclic.fmap (p : Entity ≃ Entity) {f : Entity → Option Entity}
    (h : GraphAcyclic f) : GraphAcyclic (GraphMap p f) := by
  intro e hr
  exact h _ (GraphReach.fmap_inv p hr)

/-- Acyclicity reflects back from the transported graph. -/
theorem GraphAcyclic.fmap_inv (p : Entity ≃ Entity) {f : Entity → Option Entity}
    (h : GraphAcyclic (GraphMap p f)) : GraphAcyclic f := by
  intro e hr
  exact h (p e) (GraphReach.fmap p hr)

/-- Pointwise form of the Controls-graph transport. -/
theorem gCtrlC_eq_GraphMap_cov (p : Entity ≃ Entity) (es : List (ResolvedEffect R C Prm))
    (idComp : C) (mt : R → RelMeta) (controls : R)
    (O : Observation R C) (B : Finset Entity) (cand : Candidate R C) :
    gCtrlC mt idComp (mapEffects p es) controls (Observation.map p O) (B.image p)
        (Candidate.map p cand) =
      GraphMap p (gCtrlC mt idComp es controls O B cand) := by
  funext j
  rw [← Equiv.apply_symm_apply p j,
    gCtrlC_cov p es idComp mt controls O B cand (p.symm j),
    GraphMap_apply]

/-- Pointwise form of the Controls-graph transport. -/
theorem gCtrlC_eq_GraphMap (p : Entity ≃ Entity) {es : List (ResolvedEffect R C Prm)}
    (hEs : FixesEffects p es) (idComp : C) (mt : R → RelMeta) (controls : R)
    (O : Observation R C) (B : Finset Entity) (cand : Candidate R C)
    (hB : fixes p B) :
    gCtrlC mt idComp es controls (Observation.map p O) B (Candidate.map p cand) =
      GraphMap p (gCtrlC mt idComp es controls O B cand) := by
  have h := gCtrlC_eq_GraphMap_cov p es idComp mt controls O B cand
  rwa [mapEffects_of_fixes hEs, image_fix p B hB] at h

/-- The Focus slot transports with the moved effects and Create set. -/
theorem focusSlot_cov (idComp : C) (alias_of : R → Option C) (controls focus : R)
    (es : List (ResolvedEffect R C Prm)) (mt : R → RelMeta)
    (O : Observation R C) (B : Finset Entity) (cand : Candidate R C)
    (p : Entity ≃ Entity) (s : Entity) :
    focusSlot idComp alias_of controls focus (mapEffects p es) mt (Observation.map p O)
        (B.image p) (Candidate.map p cand) (p s)
      = (focusSlot idComp alias_of controls focus es mt O B cand s).map p := by
  classical
  have hgr : ∀ {a b}, GraphReach
      (gCtrlC mt idComp (mapEffects p es) controls (Observation.map p O) (B.image p)
        (Candidate.map p cand))
      (p a) (p b) ↔ GraphReach (gCtrlC mt idComp es controls O B cand) a b := by
    intro a b
    constructor
    · intro h
      rw [gCtrlC_eq_GraphMap_cov p es idComp mt controls O B cand] at h
      simpa [Equiv.apply_symm_apply] using GraphReach.fmap_inv p h
    · intro h
      rw [gCtrlC_eq_GraphMap_cov p es idComp mt controls O B cand]
      exact GraphReach.fmap p h
  rcases hst : repairedC mt idComp es O B cand focus s with _|t
  · rw [show focusSlot idComp alias_of controls focus (mapEffects p es) mt
        (Observation.map p O) (B.image p)
        (Candidate.map p cand) (p s) = none from by
        unfold focusSlot; rw [repairedC_cov p es idComp mt O B cand focus s, hst]; rfl,
      show focusSlot idComp alias_of controls focus es mt O B cand s = none from by
        unfold focusSlot; rw [hst]]
    rfl
  · rw [show focusSlot idComp alias_of controls focus (mapEffects p es) mt
        (Observation.map p O) (B.image p)
        (Candidate.map p cand) (p s) =
        (if p t ≠ p s ∧ GraphReach (gCtrlC mt idComp (mapEffects p es) controls
          (Observation.map p O) (B.image p) (Candidate.map p cand)) (p t) (p s)
          then some (p t) else none) from by
        unfold focusSlot; rw [repairedC_cov p es idComp mt O B cand focus s, hst]; rfl,
      show focusSlot idComp alias_of controls focus es mt O B cand s =
        (if t ≠ s ∧ GraphReach (gCtrlC mt idComp es controls O B cand) t s
          then some t else none) from by unfold focusSlot; rw [hst]]
    by_cases hcond : t ≠ s ∧ GraphReach (gCtrlC mt idComp es controls O B cand) t s
    · rw [if_pos hcond,
        if_pos ⟨fun h => hcond.1 (p.injective h), hgr.mpr hcond.2⟩]
      rfl
    · rw [if_neg hcond,
        if_neg (fun hqr => hcond ⟨fun he => hqr.1 (congrArg p he), hgr.1 hqr.2⟩)]
      rfl

/-- The Focus slot transports. -/
theorem focusSlot_map (idComp : C) (alias_of : R → Option C) (controls focus : R)
    (es : List (ResolvedEffect R C Prm)) (mt : R → RelMeta)
    (O : Observation R C) (B : Finset Entity) (cand : Candidate R C)
    (p : Entity ≃ Entity) (hEs : FixesEffects p es) (hB : fixes p B)
    (s : Entity) :
    focusSlot idComp alias_of controls focus es mt (Observation.map p O) B
        (Candidate.map p cand) (p s)
      = (focusSlot idComp alias_of controls focus es mt O B cand s).map p := by
  have h := focusSlot_cov idComp alias_of controls focus es mt O B cand p s
  rwa [mapEffects_of_fixes hEs, image_fix p B hB] at h

/-- The final relation slots transport with the moved effects and Create
set. -/
theorem finalRel_cov (idComp : C) (alias_of : R → Option C) (controls focus : R)
    (es : List (ResolvedEffect R C Prm)) (mt : R → RelMeta)
    (O : Observation R C) (B : Finset Entity) (cand : Candidate R C)
    (p : Entity ≃ Entity) (r : R) (s : Entity) :
    finalRel idComp alias_of controls focus (mapEffects p es) mt (Observation.map p O)
        (B.image p) (Candidate.map p cand) r (p s)
      = (finalRel idComp alias_of controls focus es mt O B cand r s).map p := by
  classical
  by_cases hs : s ∈ liveC mt idComp es O B cand
  · have hs' : p s ∈ liveC mt idComp (mapEffects p es) (Observation.map p O) (B.image p)
        (Candidate.map p cand) := by
      rw [liveC_cov p es idComp mt O B cand]
      exact (mem_image_map p _ s).mpr hs
    rcases eq_or_ne r focus with hrf | hrf
    · rw [finalRel_focus_live idComp alias_of controls focus (mapEffects p es) mt
        (Observation.map p O) (B.image p) (Candidate.map p cand) hrf hs',
        finalRel_focus_live idComp alias_of controls focus es mt O B cand hrf hs,
        focusSlot_cov idComp alias_of controls focus es mt O B cand p s]
    · rw [finalRel_other idComp alias_of controls focus (mapEffects p es) mt
        (Observation.map p O) (B.image p) (Candidate.map p cand) hrf hs',
        finalRel_other idComp alias_of controls focus es mt O B cand hrf hs,
        repairedC_cov p es idComp mt O B cand r s]
  · have hns' : p s ∉ liveC mt idComp (mapEffects p es) (Observation.map p O) (B.image p)
        (Candidate.map p cand) := by
      rw [liveC_cov p es idComp mt O B cand]
      exact fun h => hs ((mem_image_map p _ s).mp h)
    rw [finalRel_dead idComp alias_of controls focus (mapEffects p es) mt
      (Observation.map p O) (B.image p) (Candidate.map p cand) hns',
      finalRel_dead idComp alias_of controls focus es mt O B cand hs]
    rfl

/-- The final relation slots transport. -/
theorem finalRel_map (idComp : C) (alias_of : R → Option C) (controls focus : R)
    (es : List (ResolvedEffect R C Prm)) (mt : R → RelMeta)
    (O : Observation R C) (B : Finset Entity) (cand : Candidate R C)
    (p : Entity ≃ Entity) (hEs : FixesEffects p es) (hB : fixes p B)
    (r : R) (s : Entity) :
    finalRel idComp alias_of controls focus es mt (Observation.map p O) B
        (Candidate.map p cand) r (p s)
      = (finalRel idComp alias_of controls focus es mt O B cand r s).map p := by
  have h := finalRel_cov idComp alias_of controls focus es mt O B cand p r s
  rwa [mapEffects_of_fixes hEs, image_fix p B hB] at h

/-- Relation-component presence transports. -/
theorem relPresent_map (p : Entity ≃ Entity) (alias_of : R → Option C)
    (rel : R → Entity → Option Entity) (c : C) (s : Entity) :
    relPresent alias_of (fun r' => GraphMap p (rel r')) c (p s) =
      relPresent alias_of rel c s := by
  classical
  have h1 : ∀ x : Option Entity, (x.map p).isSome = x.isSome := by
    intro x
    cases x with
    | none => rfl
    | some a => rfl
  unfold relPresent
  simp only [GraphMap_apply, h1]

/-- The derived component reads transport. -/
theorem compC_map (p : Entity ≃ Entity) (idComp : C) (alias_of : R → Option C)
    (comp : C → Entity → Bool) (live : Finset Entity)
    (rel : R → Entity → Option Entity) (c : C) (j : Entity) :
    compC idComp alias_of (fun c' x => comp c' (p.symm x)) (live.image p)
        (fun r' => GraphMap p (rel r')) c j =
      compC idComp alias_of comp live rel c (p.symm j) := by
  classical
  obtain ⟨s, rfl⟩ := Equiv.surjective p j
  rw [Equiv.symm_apply_apply p s, compC_apply, compC_apply]
  by_cases hc : c = idComp
  · rw [if_pos hc, if_pos hc]
    simp only [mem_image_map]
  · rw [if_neg hc, if_neg hc]
    by_cases hf : isForwardComp alias_of c
    · rw [if_pos hf, if_pos hf, relPresent_map]
    · rw [if_neg hf, if_neg hf]
      by_cases hs : s ∈ live
      · rw [if_pos ((mem_image_map p live s).mpr hs), if_pos hs]
        rw [Equiv.symm_apply_apply p s]
      · rw [if_neg (fun h => hs ((mem_image_map p live s).mp h)), if_neg hs]

/-- The structural projection commutes with the transport of the effects,
the Create set, the observation, and the candidate: the projection of the
transported inputs is the transport of the projection (C-T3.4). -/
theorem projC_cov (idComp : C) (alias_of : R → Option C) (controls focus : R)
    (es : List (ResolvedEffect R C Prm)) (mt : R → RelMeta)
    (O : Observation R C) (B : Finset Entity) (cand : Candidate R C)
    (p : Entity ≃ Entity) :
    projC idComp alias_of controls focus (mapEffects p es) mt (Observation.map p O)
        (B.image p) (Candidate.map p cand) =
      Observation.map p (projC idComp alias_of controls focus es mt O B cand) := by
  classical
  have hfinalGf : finalRel idComp alias_of controls focus (mapEffects p es) mt
      (Observation.map p O) (B.image p) (Candidate.map p cand)
      = fun r => GraphMap p (finalRel idComp alias_of controls focus es mt O B cand r) := by
    funext r j
    rw [← Equiv.apply_symm_apply p j,
      finalRel_cov idComp alias_of controls focus es mt O B cand p r (p.symm j),
      GraphMap_apply]
  apply Observation.ext
  · exact liveC_cov p es idComp mt O B cand
  · funext r j
    show finalRel idComp alias_of controls focus (mapEffects p es) mt (Observation.map p O)
        (B.image p) (Candidate.map p cand) r j
        = Option.map (⇑p) (finalRel idComp alias_of controls focus es mt O B cand r
          (p.symm j))
    exact congrFun (congrFun hfinalGf r) j
  · funext c j
    show compC idComp alias_of (fun c' x => cand.compStar c' (p.symm x))
        (liveC mt idComp (mapEffects p es) (Observation.map p O) (B.image p)
          (Candidate.map p cand))
        (finalRel idComp alias_of controls focus (mapEffects p es) mt (Observation.map p O)
          (B.image p) (Candidate.map p cand)) c j
        = compC idComp alias_of cand.compStar (liveC mt idComp es O B cand)
          (finalRel idComp alias_of controls focus es mt O B cand) c (p.symm j)
    rw [liveC_cov p es idComp mt O B cand, hfinalGf,
      compC_map p idComp alias_of cand.compStar (liveC mt idComp es O B cand)
        (finalRel idComp alias_of controls focus es mt O B cand) c j]

/-- The structural projection commutes with the transport: the projection of
the transported observation and candidate is the transport of the projection
(C-T3.4). -/
theorem projC_map (idComp : C) (alias_of : R → Option C) (controls focus : R)
    (es : List (ResolvedEffect R C Prm)) (mt : R → RelMeta)
    (O : Observation R C) (B : Finset Entity) (cand : Candidate R C)
    (p : Entity ≃ Entity) (hEs : FixesEffects p es) (hB : fixes p B) :
    projC idComp alias_of controls focus es mt (Observation.map p O) B
        (Candidate.map p cand) =
      Observation.map p (projC idComp alias_of controls focus es mt O B cand) := by
  have h := projC_cov idComp alias_of controls focus es mt O B cand p
  rwa [mapEffects_of_fixes hEs, image_fix p B hB] at h

/-- A pin naming an identity also names its image: `p` fixes every identity an
effect names. -/
theorem pinsRelSet_map (p : Entity ≃ Entity) {es : List (ResolvedEffect R C Prm)}
    (hEs : FixesEffects p es) (r : R) {x t : Entity} (h : pinsRelSet es r x t) :
    pinsRelSet es r (p x) t := by
  obtain ⟨ef, hef, heq⟩ := h
  have hpx : p x = x := hEs ef hef x (by rw [heq]; simp [efEntities])
  exact ⟨ef, hef, heq.trans
    (congrArg (fun e => ResolvedEffect.setRelation e r t) hpx.symm)⟩

theorem pinsRelClear_map (p : Entity ≃ Entity) {es : List (ResolvedEffect R C Prm)}
    (hEs : FixesEffects p es) (r : R) {x : Entity} (h : pinsRelClear es r x) :
    pinsRelClear es r (p x) := by
  obtain ⟨ef, hef, heq⟩ := h
  have hpx : p x = x := hEs ef hef x (by rw [heq]; simp [efEntities])
  exact ⟨ef, hef, heq.trans (congrArg (fun e => ResolvedEffect.clearRelation e r) hpx.symm)⟩

theorem relByCompSet_map (p : Entity ≃ Entity) {alias_of : R → Option C}
    {es : List (ResolvedEffect R C Prm)} (hEs : FixesEffects p es) (r : R) {x : Entity}
    (h : relByCompSet alias_of es r x) : relByCompSet alias_of es r (p x) := by
  obtain ⟨ef, hef, c, heq, halias⟩ := h
  have hpx : p x = x := hEs ef hef x (by rw [heq]; simp [efEntities])
  exact ⟨ef, hef, c,
    heq.trans (congrArg (fun e => ResolvedEffect.setComponent e c) hpx.symm), halias⟩

theorem relByCompClear_map (p : Entity ≃ Entity) {alias_of : R → Option C}
    {es : List (ResolvedEffect R C Prm)} (hEs : FixesEffects p es) (r : R) {x : Entity}
    (h : relByCompClear alias_of es r x) : relByCompClear alias_of es r (p x) := by
  obtain ⟨ef, hef, c, heq, halias⟩ := h
  have hpx : p x = x := hEs ef hef x (by rw [heq]; simp [efEntities])
  exact ⟨ef, hef, c,
    heq.trans (congrArg (fun e => ResolvedEffect.removeComponent e c) hpx.symm), halias⟩

theorem pinsCompTrue_map (p : Entity ≃ Entity) {es : List (ResolvedEffect R C Prm)}
    (hEs : FixesEffects p es) (c : C) {x : Entity} (h : pinsCompTrue es c x) :
    pinsCompTrue es c (p x) := by
  obtain ⟨ef, hef, heq⟩ := h
  have hpx : p x = x := hEs ef hef x (by rw [heq]; simp [efEntities])
  exact ⟨ef, hef, heq.trans (congrArg (fun e => ResolvedEffect.setComponent e c) hpx.symm)⟩

theorem pinsCompFalse_map (p : Entity ≃ Entity) {es : List (ResolvedEffect R C Prm)}
    (hEs : FixesEffects p es) (c : C) {x : Entity} (h : pinsCompFalse es c x) :
    pinsCompFalse es c (p x) := by
  obtain ⟨ef, hef, heq⟩ := h
  have hpx : p x = x := hEs ef hef x (by rw [heq]; simp [efEntities])
  exact ⟨ef, hef, heq.trans
    (congrArg (fun e => ResolvedEffect.removeComponent e c) hpx.symm)⟩

/-- A moved pin names the moved identities exactly when the original pin
names the originals. -/
theorem pinsRelSet_cov (p : Entity ≃ Entity) {es : List (ResolvedEffect R C Prm)} {r : R}
    {x t : Entity} : pinsRelSet (mapEffects p es) r (p x) (p t) ↔ pinsRelSet es r x t := by
  simp only [pinsRelSet, exists_eq_right]
  exact mem_mapEffects p (ef := .setRelation x r t)

theorem pinsRelClear_cov (p : Entity ≃ Entity) {es : List (ResolvedEffect R C Prm)} {r : R}
    {x : Entity} : pinsRelClear (mapEffects p es) r (p x) ↔ pinsRelClear es r x := by
  simp only [pinsRelClear, exists_eq_right]
  exact mem_mapEffects p (ef := .clearRelation x r)

theorem pinsCompTrue_cov (p : Entity ≃ Entity) {es : List (ResolvedEffect R C Prm)} {c : C}
    {x : Entity} : pinsCompTrue (mapEffects p es) c (p x) ↔ pinsCompTrue es c x := by
  simp only [pinsCompTrue, exists_eq_right]
  exact mem_mapEffects p (ef := .setComponent x c)

theorem pinsCompFalse_cov (p : Entity ≃ Entity) {es : List (ResolvedEffect R C Prm)} {c : C}
    {x : Entity} : pinsCompFalse (mapEffects p es) c (p x) ↔ pinsCompFalse es c x := by
  simp only [pinsCompFalse, exists_eq_right]
  exact mem_mapEffects p (ef := .removeComponent x c)

theorem relByCompSet_cov (p : Entity ≃ Entity) {alias_of : R → Option C}
    {es : List (ResolvedEffect R C Prm)} {r : R} {x : Entity} :
    relByCompSet alias_of (mapEffects p es) r (p x) ↔ relByCompSet alias_of es r x := by
  constructor
  · rintro ⟨_, hef, c, rfl, ha⟩
    exact ⟨_, (mem_mapEffects p (ef := .setComponent x c)).mp hef, c, rfl, ha⟩
  · rintro ⟨_, hef, c, rfl, ha⟩
    exact ⟨_, (mem_mapEffects p).mpr hef, c, rfl, ha⟩

theorem relByCompClear_cov (p : Entity ≃ Entity) {alias_of : R → Option C}
    {es : List (ResolvedEffect R C Prm)} {r : R} {x : Entity} :
    relByCompClear alias_of (mapEffects p es) r (p x) ↔ relByCompClear alias_of es r x := by
  constructor
  · rintro ⟨_, hef, c, rfl, ha⟩
    exact ⟨_, (mem_mapEffects p (ef := .removeComponent x c)).mp hef, c, rfl, ha⟩
  · rintro ⟨_, hef, c, rfl, ha⟩
    exact ⟨_, (mem_mapEffects p).mpr hef, c, rfl, ha⟩

/-- Candidate well-formedness transports with the moved effects: every pin
and every frame read moves with the candidate. -/
theorem Candidate.WF.cov {idComp : C} {alias_of : R → Option C}
    {es : List (ResolvedEffect R C Prm)} {O : Observation R C}
    {U : Finset Entity} (cand : Candidate R C)
    (hw : cand.WF idComp alias_of es O U) (p : Entity ≃ Entity) :
    (Candidate.map p cand).WF idComp alias_of (mapEffects p es) (Observation.map p O)
      (U.image p) where
  targets := by
    intro r s hs
    obtain ⟨v, hv, rfl⟩ := Finset.mem_image.mp hs
    rcases hw.targets r v hv with hn | ⟨t, htU, h2⟩
    · rw [Candidate.relStar_map, hn, Option.map_none]
      exact Or.inl rfl
    · exact Or.inr ⟨p t, Finset.mem_image.mpr ⟨t, htU, rfl⟩, GraphMap_some p _ v t h2⟩
  outside := by
    intro r s hs
    have hv : p.symm s ∉ U := by
      intro h
      exact hs (Finset.mem_image.mpr ⟨p.symm s, h, Equiv.apply_symm_apply p s⟩)
    show (cand.relStar r (p.symm s)).map p = none
    rw [hw.outside r (p.symm s) hv, Option.map_none]
  setPins := by
    intro r s t hp
    obtain ⟨s, rfl⟩ := p.surjective s
    obtain ⟨t, rfl⟩ := p.surjective t
    rw [Candidate.relStar_map, hw.setPins r s t ((pinsRelSet_cov p).mp hp), Option.map_some]
  clearPins := by
    intro r s hp
    obtain ⟨s, rfl⟩ := p.surjective s
    rw [Candidate.relStar_map, hw.clearPins r s ((pinsRelClear_cov p).mp hp),
      Option.map_none]
  compSetPins := by
    intro r s hp
    obtain ⟨s, rfl⟩ := p.surjective s
    obtain ⟨t, htU, h2⟩ := hw.compSetPins r s ((relByCompSet_cov p).mp hp)
    exact ⟨p t, Finset.mem_image.mpr ⟨t, htU, rfl⟩, by
      rw [Candidate.relStar_map, h2, Option.map_some]⟩
  compClearPins := by
    intro r s hp
    obtain ⟨s, rfl⟩ := p.surjective s
    rw [Candidate.relStar_map, hw.compClearPins r s ((relByCompClear_cov p).mp hp),
      Option.map_none]
  compTrue := by
    intro c s hoc hp
    obtain ⟨s, rfl⟩ := p.surjective s
    rw [Candidate.compStar_map, hw.compTrue c s hoc ((pinsCompTrue_cov p).mp hp)]
  compFalse := by
    intro c s hoc hp
    obtain ⟨s, rfl⟩ := p.surjective s
    rw [Candidate.compStar_map, hw.compFalse c s hoc ((pinsCompFalse_cov p).mp hp)]
  frameRel := by
    intro s hs r hp
    obtain ⟨v, hv, rfl⟩ := Finset.mem_image.mp hs
    have hnp : (¬ ∃ t, pinsRelSet es r v t) ∧ ¬ pinsRelClear es r v ∧
        ¬ relByCompSet alias_of es r v ∧ ¬ relByCompClear alias_of es r v :=
      ⟨fun ⟨t, hp2⟩ => hp.1 ⟨p t, (pinsRelSet_cov p).mpr hp2⟩,
        fun h => hp.2.1 ((pinsRelClear_cov p).mpr h),
        fun h => hp.2.2.1 ((relByCompSet_cov p).mpr h),
        fun h => hp.2.2.2 ((relByCompClear_cov p).mpr h)⟩
    rw [Candidate.relStar_map, hw.frameRel v hv r hnp, Observation.relation_map]
  frameComp := by
    intro s hs c hoc hp
    obtain ⟨v, hv, rfl⟩ := Finset.mem_image.mp hs
    have hnp : (¬ pinsCompTrue es c v) ∧ (¬ pinsCompFalse es c v) :=
      ⟨fun h => hp.1 ((pinsCompTrue_cov p).mpr h), fun h => hp.2 ((pinsCompFalse_cov p).mpr h)⟩
    rw [Candidate.compStar_map, hw.frameComp v hv c hoc hnp,
      Observation.component_map]
  newRel := by
    intro s hs hl r hp
    obtain ⟨v, hv, rfl⟩ := Finset.mem_image.mp hs
    have hvl : v ∉ O.live := fun h => hl (Finset.mem_image_of_mem p h)
    have hnp : (¬ ∃ t, pinsRelSet es r v t) ∧ ¬ pinsRelClear es r v ∧
        ¬ relByCompSet alias_of es r v ∧ ¬ relByCompClear alias_of es r v :=
      ⟨fun ⟨t, hp2⟩ => hp.1 ⟨p t, (pinsRelSet_cov p).mpr hp2⟩,
        fun h => hp.2.1 ((pinsRelClear_cov p).mpr h),
        fun h => hp.2.2.1 ((relByCompSet_cov p).mpr h),
        fun h => hp.2.2.2 ((relByCompClear_cov p).mpr h)⟩
    rw [Candidate.relStar_map, hw.newRel v hv hvl r hnp, Option.map_none]
  newComp := by
    intro s hs hl c hoc hp
    obtain ⟨v, hv, rfl⟩ := Finset.mem_image.mp hs
    have hvl : v ∉ O.live := fun h => hl (Finset.mem_image_of_mem p h)
    have hnp : (¬ pinsCompTrue es c v) ∧ (¬ pinsCompFalse es c v) :=
      ⟨fun h => hp.1 ((pinsCompTrue_cov p).mpr h), fun h => hp.2 ((pinsCompFalse_cov p).mpr h)⟩
    rw [Candidate.compStar_map, hw.newComp v hv hvl c hoc hnp]

/-- Candidate well-formedness transports: pins constrain only fixed
identities, and the frame reads transport. -/
theorem Candidate.WF.map {idComp : C} {alias_of : R → Option C}
    {es : List (ResolvedEffect R C Prm)} {O : Observation R C}
    {U : Finset Entity} (cand : Candidate R C)
    (hw : cand.WF idComp alias_of es O U) (p : Entity ≃ Entity)
    (hEs : FixesEffects p es) :
    (Candidate.map p cand).WF idComp alias_of es (Observation.map p O) (U.image p) := by
  have h := Candidate.WF.cov cand hw p
  rwa [mapEffects_of_fixes hEs] at h

/-- Validation transports forward with the moved effects and Create set;
`validC_cov` runs it in both directions. -/
theorem validC_cov_of (idComp : C) (alias_of : R → Option C) (controls focus cont : R)
    (mark : C)
    (es : List (ResolvedEffect R C Prm)) (mt : R → RelMeta)
    (O : Observation R C) (B : Finset Entity) (β : Prm → Entity)
    (cand : Candidate R C) (p : Entity ≃ Entity)
    (h : validC idComp alias_of controls focus cont mark es mt O B β cand) :
    validC idComp alias_of controls focus cont mark (mapEffects p es) mt (Observation.map p O)
      (B.image p) (p ∘ β) (Candidate.map p cand) := by
  classical
  have hfinalG : ∀ r, finalRel idComp alias_of controls focus (mapEffects p es) mt
      (Observation.map p O) (B.image p) (Candidate.map p cand) r
      = GraphMap p (finalRel idComp alias_of controls focus es mt O B cand r) := by
    intro r
    funext j
    rw [← Equiv.apply_symm_apply p j,
      finalRel_cov idComp alias_of controls focus es mt O B cand p r (p.symm j),
      GraphMap_apply]
  obtain ⟨hwf, hacy, hend, hcl⟩ := h
  refine ⟨?_, fun r hmt => ?_, fun r s t ht => ?_, ?_⟩
  · rw [Uset_cov p O B]
    exact Candidate.WF.cov cand hwf p
  · rw [hfinalG]
    exact GraphAcyclic.fmap p (hacy r hmt)
  · rw [← Equiv.apply_symm_apply p s, hfinalG, GraphMap_apply] at ht
    rcases h2 : finalRel idComp alias_of controls focus es mt O B cand r (p.symm s)
        with _|u
    · rw [h2, Option.map_none] at ht
      exact absurd ht (by simp)
    · rw [h2, Option.map_some] at ht
      have ht' : p u = t := Option.some.inj ht
      subst ht'
      rw [liveC_cov p es idComp mt O B cand]
      exact Finset.mem_image.mpr ⟨u, hend r (p.symm s) u h2, rfl⟩
  · rw [projC_cov idComp alias_of controls focus es mt O B cand p]
    exact cT3_4_clauses_cov p hcl

/-- Validation commutes with the transport of the effects, the Create set,
the observation, the binding, and the candidate. -/
theorem validC_cov (idComp : C) (alias_of : R → Option C) (controls focus cont : R)
    (mark : C)
    (es : List (ResolvedEffect R C Prm)) (mt : R → RelMeta)
    (O : Observation R C) (B : Finset Entity) (β : Prm → Entity)
    (cand : Candidate R C) (p : Entity ≃ Entity) :
    validC idComp alias_of controls focus cont mark (mapEffects p es) mt (Observation.map p O)
        (B.image p) (p ∘ β) (Candidate.map p cand) ↔
      validC idComp alias_of controls focus cont mark es mt O B β cand := by
  refine ⟨fun h => ?_, validC_cov_of idComp alias_of controls focus cont mark es mt O B β
    cand p⟩
  have hB : (B.image p).image p.symm = B := by
    rw [Finset.image_image, Equiv.symm_comp_self, Finset.image_id]
  have hβ : p.symm ∘ (p ∘ β) = β := by
    funext q
    exact Equiv.symm_apply_apply p (β q)
  have h' := validC_cov_of idComp alias_of controls focus cont mark _ mt _ _ _ _ p.symm h
  rwa [mapEffects_symm, Observation.map_symm_map, hB, hβ, Candidate.map_symm] at h'

/-- Validation commutes with the transport. -/
theorem validC_map (idComp : C) (alias_of : R → Option C) (controls focus cont : R)
    (mark : C)
    (es : List (ResolvedEffect R C Prm)) (mt : R → RelMeta)
    (O : Observation R C) (B : Finset Entity) (β : Prm → Entity)
    (cand : Candidate R C) (p : Entity ≃ Entity)
    (hEs : FixesEffects p es) (hB : fixes p B) :
    validC idComp alias_of controls focus cont mark es mt (Observation.map p O) B (p ∘ β)
        (Candidate.map p cand) ↔
      validC idComp alias_of controls focus cont mark es mt O B β cand := by
  have h := validC_cov idComp alias_of controls focus cont mark es mt O B β cand p
  rwa [mapEffects_of_fixes hEs, image_fix p B hB] at h

/-- Construction with validation commutes with the transport of the effects,
the Create set, the observation, the binding, and the candidate (C-T3.4). -/
theorem ofCandidate_cov (idComp : C) (alias_of : R → Option C) (controls focus cont : R)
    (mark : C)
    (es : List (ResolvedEffect R C Prm)) (mt : R → RelMeta)
    (O : Observation R C) (B : Finset Entity) (β : Prm → Entity)
    (cand : Candidate R C) (p : Entity ≃ Entity) :
    ofCandidate idComp alias_of controls focus cont mark (mapEffects p es) mt
        (Observation.map p O) (B.image p) (p ∘ β) (Candidate.map p cand)
      = (ofCandidate idComp alias_of controls focus cont mark es mt O B β cand).map
        (Observation.map p) := by
  classical
  by_cases hv : validC idComp alias_of controls focus cont mark es mt O B β cand
  · unfold ofCandidate
    rw [dif_pos
        ((validC_cov idComp alias_of controls focus cont mark es mt O B β cand p).mpr hv),
      dif_pos hv,
      projC_cov idComp alias_of controls focus es mt O B cand p]
    rfl
  · unfold ofCandidate
    rw [dif_neg (fun hh => hv ((validC_cov idComp alias_of controls focus cont mark es mt O B β
        cand p).mp hh)), dif_neg hv]
    rfl

/-- Construction with validation commutes with the transport: building on the
transported observation and candidate gives the transport of the build on the
originals (C-T3.4). -/
theorem ofCandidate_map (idComp : C) (alias_of : R → Option C) (controls focus cont : R)
    (mark : C)
    (es : List (ResolvedEffect R C Prm)) (mt : R → RelMeta)
    (O : Observation R C) (B : Finset Entity) (β : Prm → Entity)
    (cand : Candidate R C) (p : Entity ≃ Entity)
    (hEs : FixesEffects p es) (hB : fixes p B) :
    ofCandidate idComp alias_of controls focus cont mark es mt (Observation.map p O) B
        (p ∘ β) (Candidate.map p cand)
      = (ofCandidate idComp alias_of controls focus cont mark es mt O B β cand).map
        (Observation.map p) := by
  have h := ofCandidate_cov idComp alias_of controls focus cont mark es mt O B β cand p
  rwa [mapEffects_of_fixes hEs, image_fix p B hB] at h

/-- The moved effects declare the same `Create` parameters. -/
theorem createParams_mapEffects (p : Entity ≃ Entity) (es : List (ResolvedEffect R C Prm)) :
    createParams (mapEffects p es) = createParams es := by
  ext q
  exact mem_mapEffects p (ef := .create q)

/-- The moved effects read the same binding values at their `Create`
parameters. -/
theorem createVals_mapEffects (p : Entity ≃ Entity) (es : List (ResolvedEffect R C Prm))
    (β : Prm → Entity) : createVals (mapEffects p es) β = createVals es β := by
  rw [createVals, createVals, mapEffects, List.filterMap_map]
  exact List.filterMap_congr fun ef _ => by cases ef <;> rfl

end Covariance

end L0

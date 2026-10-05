/-
  The bridge from query-level data to the trace-level machinery: the C-D3.3
  declared-domain schema and query boundary, instantiated as the fixed
  `Registry` and finite `Scope` of C-D3.9, with the C-T3.5 trace soundness and
  completeness theorems instantiated at that boundary.

  A disagreement between these definitions and
  `docs/proofs/affordance-planning/03-finite-representation.md` or
  `04-bounded-planning.md` is a bug in this file; the specification is
  ground truth.
-/
import L0.Traces

open scoped Classical

noncomputable section

namespace L0

variable {R C Prm L A : Type} [Fintype R] [Fintype C] [Fintype Prm] [Fintype A]
  [DecidableEq R] [DecidableEq C] [DecidableEq Prm]

/-! ## The admitted schema (C-D1.7, C-D3.3) -/

/-- The resolution mode a query planning policy admits (C-D3.3). -/
inductive ResolutionMode where
  | deterministic | contested | opaque

/-- An affordance schema: its validation context, the declaration orders of
its input and result parameters, its resolution mode, the fixed authority
context, its validated guards with their declared domains, and its effect
list (C-D1.7, C-D3.3). -/
structure Schema (R C Prm L : Type) where
  ctx : Context R C Prm
  inputOrder : List Prm
  resultOrder : List Prm
  mode : ResolutionMode
  auth : List Entity → Bool
  guards : List (Formula Prm L R C)
  guardDoms : List (Finset Entity)
  effectList : List (Effect Prm L R C Prm)

/-- Schema admission (the C-D3.3 schema boundary): a well-formed context,
nodup input and result orders exactly covering the context's declared
parameters, admitted guards, one declared domain per guard, and admitted
effects. -/
def Schema.Admitted (α : Schema R C Prm L) : Prop :=
  α.ctx.Valid ∧ α.inputOrder.Nodup ∧ α.resultOrder.Nodup ∧
    α.ctx.inputs = α.inputOrder.toFinset ∧
    α.ctx.results = α.resultOrder.toFinset ∧
    (∀ F ∈ α.guards, Formula.Admitted α.ctx F) ∧
    α.guards.length = α.guardDoms.length ∧
    (∀ ef ∈ α.effectList, Effect.Admitted α.ctx ef)

/-- The actor/input/result environment of an occurrence (C-D1.7). Inputs are
valued by position in the declaration order; the value at an undeclared
parameter is never read, because admission confines every guard and effect
term to declared parameters. -/
def schemaEnv (α : Schema R C Prm L) (actor : Entity) (vs : List Entity)
    (β : Prm → Entity) : Env Prm :=
  { actor := actor
    inputVal := fun q => vs.getD (List.idxOf q α.inputOrder) 0
    resultVal := β }

/-- The schema's effect list resolved under the occurrence environment
(C-D2.1). -/
def resolveEffects (α : Schema R C Prm L) (actor : Entity) (vs : List Entity)
    (β : Prm → Entity) : List (ResolvedEffect R C Prm) :=
  α.effectList.map (resolveEffect (schemaEnv α actor vs β) fun _ => actor)

/-- Modeled applicability's guard component: every validated guard holds over
its declared domain, with result terms read at the actor (guards admit no
`Result` terms, so the result binding is vacuous here). -/
def schemaGuards (α : Schema R C Prm L) (actor : Entity) (O : Observation R C)
    (vs : List Entity) : Bool :=
  (α.guards.zip α.guardDoms).all fun p =>
    decide (formulaTrue O (schemaEnv α actor vs fun _ => actor) p.1 p.2)

/-- A `Create` in a schema's resolved effects comes from an admitted effect
of the schema. -/
theorem create_mem_resolveEffects {α : Schema R C Prm L} {actor : Entity}
    {vs : List Entity} {β : Prm → Entity} {q : Prm}
    (h : ResolvedEffect.create q ∈ resolveEffects α actor vs β) :
    ∃ ef, ef ∈ α.effectList ∧ ef = Effect.create q := by
  unfold resolveEffects at h
  obtain ⟨ef, hef, hfe⟩ := List.mem_map.mp h
  refine ⟨ef, hef, ?_⟩
  cases ef <;> simp_all [resolveEffect]

/-- C-D1.7 (`Create` names a declared result): every `Create` identity the
schema resolves is in its declared result signature. -/
theorem schema_sig_covers {α : Schema R C Prm L} (h : Schema.Admitted α) :
    ∀ (actor : Entity) (vs : List Entity) (β : Prm → Entity) (q : Prm),
      ResolvedEffect.create q ∈ resolveEffects α actor vs β → q ∈ α.resultOrder := by
  intro actor vs β q hq
  obtain ⟨ef, hef, rfl⟩ := create_mem_resolveEffects hq
  obtain ⟨_, _, _, _, hres, _, _, hadm⟩ := h
  have hqa : q ∈ α.ctx.results := by
    simpa [Effect.Admitted] using hadm _ hef
  rw [← List.mem_toFinset, ← hres]
  exact hqa

/-- The fixed planning registry of the schema boundary (C-D1.7, C-D3.9):
the declared result signatures, the schemas' resolved effects, the policy's
mode admission, the authority contexts, and the validated guards. -/
def registryOf (actor : Entity) (policy : Finset ResolutionMode)
    (α : A → Schema R C Prm L) (hadm : ∀ a, Schema.Admitted (α a)) :
    Registry R C Prm A :=
  { resultSig := fun a => (α a).resultOrder
    effects := fun a β vs => resolveEffects (α a) actor vs β
    modeAdmitted := fun a => decide ((α a).mode ∈ policy)
    authority := fun a vs => (α a).auth vs
    guards := fun a O vs => schemaGuards (α a) actor O vs
    sig_covers := fun a β vs q hq => schema_sig_covers (hadm a) actor vs β q hq }

/-! ## The C-T3.4 fixity bridge at the boundary

C-T3.4's `TraceRelabel` is a conjunction of per-state fixity hypotheses; the
one that a schema-built trace supplies from data rather than assumes is
`FixesEffects`: a relabeling that fixes the environment and every constant an
effect reads fixes every identity the resolved effects name. The remaining
components (`fixes` on `B`, frontier fixity, planned-label fixity,
`WFTransport`) stay hypotheses of the boundary application. -/

/-- A renaming fixing the environment and a term's constants fixes the
term's resolved value. -/
theorem resolve_fixed_here {p : Entity ≃ Entity} {η : Env Prm}
    (henv : Env.fixedBy p η) {ρ : L → Entity} (hρ : ∀ x, p (ρ x) = ρ x)
    (t : Term Prm L) (hconst : ∀ i, t = Term.constant i → p i = i) :
    p (resolve t η ρ) = resolve t η ρ := by
  have h := resolve_cov henv t ρ hconst
  rw [show (p ∘ ρ) = ρ from funext hρ] at h
  exact h.symm

/-- Schema effects resolved under a fixed environment from fixed-constant
effect lists name only fixed identities. -/
theorem resolveEffects_fixes {p : Entity ≃ Entity} {α : Schema R C Prm L}
    {actor : Entity} {vs : List Entity} {β : Prm → Entity}
    (henv : Env.fixedBy p (schemaEnv α actor vs β))
    (hfix : ∀ ef ∈ α.effectList, ∀ t ∈ Effect.terms ef, ∀ i,
      t = Term.constant i → p i = i) :
    FixesEffects p (resolveEffects α actor vs β) := by
  have hρ : ∀ x, p ((fun _ : L => actor) x) = (fun _ : L => actor) x :=
    fun _ => henv.1
  intro ef hef v hv
  unfold resolveEffects at hef
  obtain ⟨e, he, hfe⟩ := List.mem_map.mp hef
  subst hfe
  have hefix : ∀ t ∈ Effect.terms e, ∀ i, t = Term.constant i → p i = i :=
    hfix e he
  cases e with
  | setRelation e₁ _ t =>
      simp [resolveEffect, efEntities] at hv
      rcases hv with (rfl | rfl)
      · exact resolve_fixed_here henv hρ e₁ (hefix e₁ (by simp [Effect.terms]))
      · exact resolve_fixed_here henv hρ t (hefix t (by simp [Effect.terms]))
  | clearRelation e₁ _ =>
      simp [resolveEffect, efEntities] at hv
      rcases hv with rfl
      exact resolve_fixed_here henv hρ e₁ (hefix e₁ (by simp [Effect.terms]))
  | setComponent e₁ _ =>
      simp [resolveEffect, efEntities] at hv
      rcases hv with rfl
      exact resolve_fixed_here henv hρ e₁ (hefix e₁ (by simp [Effect.terms]))
  | removeComponent e₁ _ =>
      simp [resolveEffect, efEntities] at hv
      rcases hv with rfl
      exact resolve_fixed_here henv hρ e₁ (hefix e₁ (by simp [Effect.terms]))
  | setLocus e₁ t =>
      simp [resolveEffect, efEntities] at hv
      rcases hv with (rfl | rfl)
      · exact resolve_fixed_here henv hρ e₁ (hefix e₁ (by simp [Effect.terms]))
      · exact resolve_fixed_here henv hρ t (hefix t (by simp [Effect.terms]))
  | clearLocus e₁ =>
      simp [resolveEffect, efEntities] at hv
      rcases hv with rfl
      exact resolve_fixed_here henv hρ e₁ (hefix e₁ (by simp [Effect.terms]))
  | create _ =>
      simp [resolveEffect, efEntities] at hv
  | destroy e₁ =>
      simp [resolveEffect, efEntities] at hv
      rcases hv with rfl
      exact resolve_fixed_here henv hρ e₁ (hefix e₁ (by simp [Effect.terms]))

/-! ## The finite query scope (C-D3.3, C-D3.10) -/

/-- A planning query (C-D3.3): the fixed actor, the admitted resolution-mode
policy, one schema per affordance, the candidate `Known` domains per input
slot, the horizon, the exclusion query data, and the identity-space bound. -/
structure Query (R C Prm L A : Type) where
  actor : Entity
  policy : Finset ResolutionMode
  schemas : A → Schema R C Prm L
  known : List (Finset Entity)
  H : Nat
  X : Finset (A × Entity × List Entity)
  M : Entity

/-- Query validity: the identity-space bound, admitted schemas, and `Known`
domains inside the finite identity space. This is the declared domain C-T3.5's
completeness is relative to. -/
def Query.Valid (Q : Query R C Prm L A) : Prop :=
  Q.M ≤ maxIdentity ∧ (∀ a, Schema.Admitted (Q.schemas a)) ∧
    (∀ s ∈ Q.known, s ⊆ identities)

/-- Every identity tuple of length `n` over the finite identity space. -/
def idTuples (n : Nat) : Finset (List Entity) :=
  ((Finset.univ : Finset (Fin n)).pi fun _ => identities).image
    fun f => List.ofFn (fun i => f i (Finset.mem_univ i))

/-- Every result binding into the finite identity space `I` (C-D3.10). -/
def βFuns : Finset (Prm → Entity) :=
  (Finset.univ : Finset (Prm → { e : Entity // e ∈ identities })).image
    fun f q => (f q).1

theorem mem_idTuples (n : Nat) (vs : List Entity)
    (h : ∀ v ∈ vs, v ∈ identities) (hl : vs.length = n) : vs ∈ idTuples n := by
  subst hl
  refine Finset.mem_image.mpr ⟨fun i _ => vs.get ⟨i, i.isLt⟩,
    Finset.mem_pi.mpr (fun _ _ => h _ (List.get_mem _ _)), ?_⟩
  exact List.ofFn_get _

theorem mem_βFuns {β : Prm → Entity} (hβ : ∀ q, β q ∈ identities) : β ∈ βFuns :=
  Finset.mem_image.mpr ⟨fun q => ⟨β q, hβ q⟩, Finset.mem_univ _, rfl⟩

/-- The candidate input tuples of an occurrence with `arity` input slots at
prefix length `j`: each slot takes a `Known` value from its declared domain
or references a declared result of an earlier position (C-D3.3, C-D3.1). -/
def candidateArgs (known : List (Finset Entity)) (arity j : Nat) :
    Finset (List (PlanArgument Prm)) :=
  ((Finset.univ : Finset (Fin arity)).pi fun i =>
      (known.getD i ∅).image PlanArgument.known ∪
        (Finset.range j ×ˢ (Finset.univ : Finset Prm)).image
          (fun p => PlanArgument.resultRef p.1 p.2)).image
    fun f => List.ofFn (fun i => f i (Finset.mem_univ i))

/-- The finite query scope of C-D3.9 read off the query: the participation
schema set over policy-admitted affordances at identity input tuples and
identity result bindings, the declared labels over candidate argument tuples,
the identity result domain, the exclusions, and `M`. -/
def queryScope (Q : Query R C Prm L A) : Scope R C Prm A :=
  { actor := Q.actor
    schemas :=
      (Finset.univ : Finset { a : A // (Q.schemas a).mode ∈ Q.policy }).biUnion
        fun ⟨a, _⟩ =>
          (idTuples (Q.schemas a).inputOrder.length).biUnion
            (fun vs => βFuns.image
              (fun β => resolveEffects (Q.schemas a) Q.actor vs β))
    acts :=
      (Finset.univ : Finset { a : A // (Q.schemas a).mode ∈ Q.policy }).biUnion
        fun ⟨a, _⟩ =>
          (candidateArgs Q.known (Q.schemas a).inputOrder.length Q.H).image
            (PlannedAction.mk a)
    resultDom := identities
    X := Q.X
    M := Q.M }

theorem mem_queryScope_schemas {Q : Query R C Prm L A} (a : A)
    (ha : (Q.schemas a).mode ∈ Q.policy) (vs : List Entity) (β : Prm → Entity)
    (hvs : ∀ v ∈ vs, v ∈ identities)
    (hl : vs.length = (Q.schemas a).inputOrder.length)
    (hβ : ∀ q, β q ∈ identities) :
    resolveEffects (Q.schemas a) Q.actor vs β ∈ (queryScope Q).schemas := by
  unfold queryScope
  rw [Finset.mem_biUnion]
  refine ⟨⟨a, ha⟩, Finset.mem_univ _, ?_⟩
  rw [Finset.mem_biUnion]
  refine ⟨vs, mem_idTuples _ vs hvs hl, ?_⟩
  exact Finset.mem_image.mpr ⟨β, mem_βFuns hβ, rfl⟩

theorem mem_queryScope_acts {Q : Query R C Prm L A} (a : A)
    (ha : (Q.schemas a).mode ∈ Q.policy) (tuple : List (PlanArgument Prm))
    (ht : tuple ∈ candidateArgs Q.known (Q.schemas a).inputOrder.length Q.H) :
    PlannedAction.mk a tuple ∈ (queryScope Q).acts := by
  unfold queryScope
  rw [Finset.mem_biUnion]
  exact ⟨⟨a, ha⟩, Finset.mem_univ _, Finset.mem_image.mpr ⟨tuple, ht, rfl⟩⟩

/-! ## The boundary instantiation of C-T3.5 -/

/-- A resolved input tuple is exactly as long as the action's argument list. -/
theorem foldr_values_length (bnd : Bnd Prm) :
    ∀ (as : List (PlanArgument Prm)) (r : Option (List Entity))
      (w : List Entity),
      as.foldr
        (fun a rr => match resolveArg bnd a with
          | .value v => match rr with | some w => some (v :: w) | none => none
          | .missing _ _ => none)
        r = some w →
      ∃ r₀ : List Entity, r = some r₀ ∧ w.length = as.length + r₀.length := by
  intro as
  induction as with
  | nil => intro r w h; exact ⟨w, h, by simp⟩
  | cons a as ih =>
      intro r w h
      rw [List.foldr_cons] at h
      cases ha : resolveArg bnd a with
      | value v =>
          rw [ha] at h
          cases hrr : (as.foldr
            (fun a rr => match resolveArg bnd a with
              | .value v => match rr with | some w => some (v :: w) | none => none
              | .missing _ _ => none)
            r) with
          | none => rw [hrr] at h; exact absurd h (by rintro ⟨⟩)
          | some u =>
              rw [hrr] at h
              have hw : v :: u = w := Option.some.inj h
              subst hw
              obtain ⟨r₀, hr, hlen⟩ := ih r u hrr
              exact ⟨r₀, hr, by rw [List.length_cons, List.length_cons, hlen]; omega⟩
      | missing i q => rw [ha] at h; exact absurd h (by rintro ⟨⟩)

theorem resolveAction_length {act : PlannedAction A Prm} {bnd : Bnd Prm}
    {vs : List Entity} (h : resolveAction act bnd = some vs) :
    vs.length = act.inputs.length := by
  unfold resolveAction at h
  obtain ⟨r₀, hr, hlen⟩ := foldr_values_length bnd act.inputs (some []) vs h
  have hr₀ : [] = r₀ := Option.some.inj hr
  subst hr₀
  rwa [List.length_nil, Nat.add_zero] at hlen

/-- C-T3.5 (soundness) at the query boundary: every trace the query's
schema-built registry and scope represent is a completed nominal trace. -/
theorem queryTraceSound {Q : Query R C Prm L A} (hM : Q.M ≤ maxIdentity)
    (hadm : ∀ a, Schema.Admitted (Q.schemas a))
    (idComp : C) (alias_of : R → Option C) (controls focus : R) (mt : R → RelMeta)
    {init : Observation R C} {initF : Entity}
    {steps : List (TraceStep R C Prm A)}
    (hr : repOk (registryOf Q.actor Q.policy Q.schemas hadm) (queryScope Q)
      idComp alias_of controls focus mt init initF steps) :
    NomTrace idComp alias_of controls focus mt init initF steps :=
  cT3_5_trace_sound hM idComp alias_of controls focus mt hr

/-- C-T3.5 (completeness) at the query boundary: every completed nominal
trace of length at most `H` whose steps are policy-admitted, whose result
values, resolved input values, and frontier choices lie in the query's
declared domains, whose planned labels are candidate tuples of the declared
arity, and whose schema correspondence, modeled applicability, and exclusion
checks pass at every position against that position's prefix store, is
represented. -/
theorem queryTraceComplete {Q : Query R C Prm L A} (hM : Q.M ≤ maxIdentity)
    (hadm : ∀ a, Schema.Admitted (Q.schemas a))
    (idComp : C) (alias_of : R → Option C) (controls focus : R) (mt : R → RelMeta)
    {init : Observation R C} {initF : Entity}
    {steps : List (TraceStep R C Prm A)}
    (H : Nat) (hH : steps.length ≤ H)
    (htr : NomTrace idComp alias_of controls focus mt init initF steps)
    (hmode : ∀ s ∈ steps, (Q.schemas s.act.affordance).mode ∈ Q.policy)
    (hβ : ∀ s ∈ steps, ∀ q, s.β q ∈ identities)
    (hFM : ∀ s ∈ steps, s.F' ≤ Q.M)
    (harity : ∀ s ∈ steps,
      s.act.inputs.length = (Q.schemas s.act.affordance).inputOrder.length)
    (hcand : ∀ s ∈ steps,
      s.act.inputs ∈
        candidateArgs Q.known (Q.schemas s.act.affordance).inputOrder.length Q.H)
    (hres : ∀ i (hi : i < steps.length) (vs : List Entity),
      resolveAction (getLt steps i hi).act
          (storeOfSteps (registryOf Q.actor Q.policy Q.schemas hadm) steps i) =
        some vs → (∀ v ∈ vs, v ∈ identities))
    (happ : ∀ i (hi : i < steps.length), ∃ vs,
      resolveAction (getLt steps i hi).act
          (storeOfSteps (registryOf Q.actor Q.policy Q.schemas hadm) steps i) =
        some vs ∧
        (getLt steps i hi).es =
          (registryOf Q.actor Q.policy Q.schemas hadm).effects
            (getLt steps i hi).act.affordance (getLt steps i hi).β vs ∧
        applicable (registryOf Q.actor Q.policy Q.schemas hadm)
          (getLt steps i hi).O Q.actor (getLt steps i hi).act vs ∧
        ¬Excluded Q.X
          ((getLt steps i hi).act.affordance, Q.actor, vs)) :
    repOk (registryOf Q.actor Q.policy Q.schemas hadm) (queryScope Q)
      idComp alias_of controls focus mt init initF steps := by
  have hσ : ∀ s ∈ steps, s.es ∈ (queryScope Q).schemas := by
    intro s hs
    obtain ⟨⟨i, hi⟩, hget⟩ := List.mem_iff_get (l := steps) |>.mp hs
    obtain rfl : getLt steps i hi = s := hget
    obtain ⟨vs, hresolve, hes, _, _⟩ := happ i hi
    rw [hes]
    exact mem_queryScope_schemas (getLt steps i hi).act.affordance
      (hmode _ (getLt_mem steps i hi)) vs (getLt steps i hi).β
      (hres i hi vs hresolve)
      ((resolveAction_length hresolve).trans
        (harity _ (getLt_mem steps i hi)))
      (hβ _ (getLt_mem steps i hi))
  have hact : ∀ s ∈ steps, s.act ∈ (queryScope Q).acts := by
    intro s hs
    exact mem_queryScope_acts s.act.affordance (hmode s hs) s.act.inputs
      (hcand s hs)
  refine cT3_5_trace_complete hM idComp alias_of controls focus mt H hH htr
    hσ hact (fun s hs q => hβ s hs q) (fun s hs => hFM s hs) happ
    (fun s hs => decide_eq_true_iff.mpr (hmode s hs))

end L0

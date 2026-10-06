/-
  Boundary regressions: adversarial Lean examples exercising the actual
  definitions of the schema/query boundary. Each gap the boundary closes has
  a negative case (the failure is rejected) and a positive case (a
  well-formed counterpart passes), so rejecting everything cannot pass.

  Restoring any faulty definition must make one of these examples fail; the
  mutation checks in
  `docs/proofs/affordance-planning/checks/mutation_boundary.py` verify this.
-/
import L0.Allocation
import L0.Nominal
import L0.Traces

namespace L0.BoundaryTests

inductive TComp | c0 | marker deriving DecidableEq

instance : Fintype TComp :=
  ⟨({TComp.c0, TComp.marker} : Finset TComp), by
    intro x; cases x <;> decide⟩

inductive TRel | containment deriving DecidableEq

instance : Fintype TRel :=
  ⟨({TRel.containment} : Finset TRel), by
    intro x; cases x; decide⟩

inductive TPrm | in1 | in2 | res1 | res2 deriving DecidableEq

instance : Fintype TPrm :=
  ⟨({TPrm.in1, TPrm.in2, TPrm.res1, TPrm.res2} : Finset TPrm), by
    intro x; cases x <;> decide⟩

inductive TA | a1 | a2 deriving DecidableEq

instance : Fintype TA :=
  ⟨({TA.a1, TA.a2} : Finset TA), by intro x; cases x <;> decide⟩

noncomputable section

open scoped Classical

/-! ## 1. A dead identity cannot remain a guard witness (C-D3.3) -/

/-- `exists x. Component(x, c0, false)`: true only where `c0` reads false. -/
def F1 : Formula TPrm Unit TRel TComp where
  locals := [()]
  atoms := [Atom.component (Term.local ()) TComp.c0 false]

private theorem locals_F1 : F1.locals = ([()] : List Unit) := rfl

private theorem atoms_F1 :
    F1.atoms = [Atom.component (Term.local ()) TComp.c0 false] := rfl

/-- `c0` holds of 1 and fails of 2. -/
def compRead (e : Entity) : Bool := e = 1

def O1 : Observation TRel TComp where
  live := {1, 2}
  relTarget := fun _ _ => none
  componentRead := fun c e => c = TComp.c0 && compRead e
  containment := TRel.containment
  marker := TComp.marker

/-- Entity 2 is destroyed; `c0` still fails of it in the stale read. -/
def O2 : Observation TRel TComp where
  live := {1}
  relTarget := fun _ _ => none
  componentRead := fun c e => c = TComp.c0 && compRead e
  containment := TRel.containment
  marker := TComp.marker

def α1 : Schema TRel TComp TPrm Unit where
  ctx := { inputs := {TPrm.in1}, results := {TPrm.res1, TPrm.res2},
           rels := ∅, comps := {TComp.c0, TComp.marker}, U := identities }
  inputOrder := [TPrm.in1]
  resultOrder := [TPrm.res1, TPrm.res2]
  mode := ResolutionMode.deterministic
  auth := fun _ => true
  guards := [F1]
  guardMasks := [some {1, 2}]
  effectList := []

/-- The failure the boundary forbids: over the stale stored domain `{1, 2}`,
the destroyed entity 2 satisfies the guard. -/
example : formulaTrue O2 (schemaEnv α1 1 [] fun _ => 1) F1 {1, 2} :=
  ⟨fun _ => 2, fun _ _ => show (2 : Entity) ∈ ({1, 2} : Finset Entity) ∩ {1, 2}
    from by decide, fun a ha => by
    rw [atoms_F1] at ha
    have hat : a = Atom.component (Term.local ()) TComp.c0 false :=
      by simpa using ha
    subst hat
    exact show (O2.componentRead TComp.c0 2 = false) from rfl⟩

/-- Positive: with both identities live, the guard holds over the recomputed
domain `O1.live ∩ {1, 2}`. -/
example : schemaGuards α1 1 O1 [] = true := by
  show (((((⟨F1, some ({1, 2} : Finset Entity)⟩ :
      Formula TPrm Unit TRel TComp × Option (Finset Entity)) :: []) :
      List (Formula TPrm Unit TRel TComp × Option (Finset Entity))).all
      fun p => decide (formulaTrue O1 (schemaEnv α1 1 [] fun _ => 1) p.1
        (match p.2 with
          | none => O1.live
          | some K => O1.live ∩ K))) = true)
  rw [List.all_cons, List.all_nil, Bool.and_true]
  show decide (formulaTrue O1 (schemaEnv α1 1 [] fun _ => 1) F1
    (O1.live ∩ ({1, 2} : Finset Entity))) = true
  rw [decide_eq_true_iff]
  refine ⟨fun _ => 2, fun _ _ => show (2 : Entity) ∈ ({1, 2} : Finset Entity) ∩ {1, 2}
    from by decide, fun a ha => ?_⟩
  rw [atoms_F1] at ha
  have hat : a = Atom.component (Term.local ()) TComp.c0 false :=
    by simpa using ha
  subst hat
  exact show (O1.componentRead TComp.c0 2 = false) from rfl

/-- Negative: after entity 2 is destroyed, the guard fails. The domain is
recomputed as `O2.live ∩ {1, 2} = {1}`, where `c0` holds; the dead witness
2 is out of the live domain. -/
example : schemaGuards α1 1 O2 [] = false := by
  show (((((⟨F1, some ({1, 2} : Finset Entity)⟩ :
      Formula TPrm Unit TRel TComp × Option (Finset Entity)) :: []) :
      List (Formula TPrm Unit TRel TComp × Option (Finset Entity))).all
      fun p => decide (formulaTrue O2 (schemaEnv α1 1 [] fun _ => 1) p.1
        (match p.2 with
          | none => O2.live
          | some K => O2.live ∩ K))) = false)
  rw [List.all_cons, List.all_nil, Bool.and_true]
  show decide (formulaTrue O2 (schemaEnv α1 1 [] fun _ => 1) F1
    (O2.live ∩ ({1, 2} : Finset Entity))) = false
  rw [decide_eq_false_iff_not]
  intro ⟨ρ, hρ, ha⟩
  rw [locals_F1] at hρ
  have h1 : ρ () = 1 := by
    have hmem : ρ () ∈ O2.live :=
      (Finset.mem_inter.mp (hρ () (by simp))).1
    rwa [show O2.live = ({1} : Finset Entity) from rfl,
      Finset.mem_singleton] at hmem
  rw [atoms_F1] at ha
  have hfalse := ha (Atom.component (Term.local ()) TComp.c0 false)
    (by simp)
  simp [atomTrue, resolve, h1, O2, compRead] at hfalse

/-! ## 2. Known domains stay specific to each schema's input roles (C-D3.3) -/

/-- Per-role eligibility: `a1`'s `in1` Knows 1; `a2`'s `in1` Knows 2 and its
`in2` Knows 1. -/
def known2 : TA → TPrm → Finset Entity
  | TA.a1, TPrm.in1 => {1}
  | TA.a2, TPrm.in1 => {2}
  | TA.a2, TPrm.in2 => {1}
  | _, _ => ∅

/-- Positive: `a1`'s single input draws from its own domain. -/
example : [PlanArgument.known 1] ∈ candidateArgs known2 TA.a1 [TPrm.in1] 0 :=
  by decide

/-- Negative: `a2`'s `in1` domain is `{2}`, so `known 1` is not a candidate
for `a2` at the same declared parameter. -/
example : [PlanArgument.known 1] ∉
    candidateArgs known2 TA.a2 [TPrm.in1] 0 := by decide

/-- Positive: two roles of one affordance draw from their own domains. -/
example : [PlanArgument.known 2, PlanArgument.known 1] ∈
    candidateArgs known2 TA.a2 [TPrm.in1, TPrm.in2] 0 := by decide

/-- Negative: swapping the roles' values is not a candidate tuple: slot 0
draws from `in1`'s domain `{2}`. -/
example : [PlanArgument.known 1, PlanArgument.known 2] ∉
    candidateArgs known2 TA.a2 [TPrm.in1, TPrm.in2] 0 := by decide

/-! ## 3. Invalid queries fail admission; the valid counterpart passes
    (D4.1, C-D3.4) -/

/-- A guardless, effectless schema with a small universe. -/
def α3 : Schema TRel TComp TPrm TA :=
  { ctx := { inputs := {TPrm.in1}, results := {TPrm.res1}, rels := ∅,
             comps := {TComp.c0, TComp.marker}, U := {0, 1, 2} },
    inputOrder := [TPrm.in1], resultOrder := [TPrm.res1],
    mode := ResolutionMode.deterministic, auth := fun _ => true,
    guards := [], guardMasks := [], effectList := [] }

private theorem u3_subset : ∀ x ∈ ({0, 1, 2} : Finset Entity),
    x ∈ identities := by
  intro x hx
  rw [identities, Finset.mem_Icc, maxIdentity]
  simp only [Finset.mem_insert, Finset.mem_singleton] at hx
  rcases hx with (rfl | rfl | rfl) <;> norm_num

private theorem admissible3 : Schema.Admitted α3 :=
  ⟨Finset.disjoint_left.mpr fun x hx₁ hx₂ => by
    simp only [α3, Finset.mem_singleton] at hx₁ hx₂
    rw [hx₁] at hx₂
    exact absurd hx₂ (by decide),
    u3_subset, by decide, by decide, by decide, by decide,
    (fun _ hF => by cases hF), by decide,
    (fun _ hef => by cases hef)⟩

/-- A guardless schema whose universe leaves the identity space: admission
must catch it even though the guard conjuncts are vacuous. -/
def αBadU : Schema TRel TComp TPrm TA :=
  { α3 with ctx.U := {2^64} }

example : ¬ Schema.Admitted αBadU := by
  rintro ⟨_, hU, _, _, _, _, _, _, _⟩
  have hmem : (2^64 : Entity) ∈ ({2^64} : Finset Entity) :=
    Finset.mem_singleton_self _
  have h := hU hmem
  rw [identities, Finset.mem_Icc, maxIdentity] at h
  norm_num at h

def Qok : Query TRel TComp TPrm TA TA :=
  { actor := 1
    policy := {ResolutionMode.deterministic, ResolutionMode.contested}
    schemas := fun _ => α3
    known := fun _ q => if q = TPrm.in1 then {1} else ∅
    H := 2
    X := ∅
    M := maxIdentity }

/-- Positive: the well-formed query passes admission. -/
private theorem validQok : Query.Valid Qok := by
  refine ⟨fun x hx => ?_, Nat.le_refl _, rfl, fun a => admissible3,
    fun a => ?_, fun a q => ?_⟩
  · simp only [Qok, Finset.mem_insert, Finset.mem_singleton] at hx
    rcases hx with (rfl | rfl) <;> decide
  · show (1 : Entity) ∈ ({0, 1, 2} : Finset Entity)
    decide
  · show (if q = TPrm.in1 then ({1} : Finset Entity) else ∅) ⊆
      ({0, 1, 2} : Finset Entity)
    split
    · intro x hx
      rw [Finset.mem_singleton] at hx
      subst hx
      decide
    · intro x hx
      exact absurd hx (by simp)

/-- A policy admitting Opaque is not a planning policy (execution-only). -/
def Qopaque : Query TRel TComp TPrm TA TA :=
  { Qok with policy := {ResolutionMode.deterministic,
      ResolutionMode.contested, ResolutionMode.opaque} }

example : ¬ Query.Valid Qopaque := by
  rintro ⟨hp, _, _, _, _, _⟩
  have h : ResolutionMode.opaque ∈ Qopaque.policy := by decide
  exact absurd (hp h) (by decide)

/-- A query with a reduced allocator maximum. -/
def QreducedM : Query TRel TComp TPrm TA TA := { Qok with M := 5 }

/-- Admission rejects a reduced allocator maximum: C-D3.4 fixes `I` at `M`.
The bound conjunct alone does not admit `M := 5`. -/
example : ¬ Query.Valid QreducedM := by
  rintro ⟨_, _, hM, _, _, _⟩
  rw [maxIdentity] at hM
  exact absurd hM (by decide)

/-- A `Known` value outside the schema universe is rejected. -/
def QbadKnown : Query TRel TComp TPrm TA TA :=
  { Qok with known := fun _ q => if q = TPrm.in1 then {9} else ∅ }

example : ¬ Query.Valid QbadKnown := by
  rintro ⟨_, _, _, _, _, hknown⟩
  have h9 : (9 : Entity) ∈ (QbadKnown.schemas TA.a1).ctx.U :=
    hknown TA.a1 TPrm.in1 (by decide)
  exact absurd h9 (by decide)

/-- The actor outside every schema universe is rejected. -/
def QbadActor : Query TRel TComp TPrm TA TA := { Qok with actor := 9 }

example : ¬ Query.Valid QbadActor := by
  rintro ⟨_, _, _, _, hactor, _⟩
  exact absurd (hactor TA.a1) (by decide)

/-- The horizon is the query's own: `candidateArgs` offers result references
only into the prefix, so a reference at the horizon position is never a
candidate. -/
example : [PlanArgument.resultRef 0 TPrm.res1] ∈
    candidateArgs (fun _ _ => ∅) TA.a1 [TPrm.in1] 1 := by
  unfold candidateArgs
  decide

example : [PlanArgument.resultRef 1 TPrm.res1] ∉
    candidateArgs (fun _ _ => ∅) TA.a1 [TPrm.in1] 1 := by
  unfold candidateArgs
  decide

/-- A real trace step over `Qok`: an `in1`-valued `a1` occurrence. -/
private def st0 : TraceStep TRel TComp TPrm TA where
  act := PlannedAction.mk TA.a1 [PlanArgument.known 1]
  es := []
  β := fun _ => 0
  O := O1
  O' := O1
  F := 1
  F' := 1

/-- A two-step real trace fits the horizon: the completeness premise
`steps.length ≤ Q.H` holds, and its inputs are horizon candidates. -/
example : [st0, st0].length ≤ Qok.H := by decide

example : st0.act.inputs ∈ candidateArgs Qok.known st0.act.affordance
    (Qok.schemas st0.act.affordance).inputOrder Qok.H := by decide

/-- A three-step real trace exceeds the horizon: the length premise itself
fails, so the completeness theorem simply does not apply. -/
example : ¬ ([st0, st0, st0].length ≤ Qok.H) := by decide

/-- A real trace step that references the result at the horizon position is
not a candidate tuple: the horizon closes references as well as length. -/
private def stRef : TraceStep TRel TComp TPrm TA where
  act := PlannedAction.mk TA.a1 [PlanArgument.resultRef Qok.H TPrm.res1]
  es := []
  β := fun _ => 0
  O := O1
  O' := O1
  F := 1
  F' := 1

example : stRef.act.inputs ∉ candidateArgs Qok.known stRef.act.affordance
    (Qok.schemas stRef.act.affordance).inputOrder Qok.H := by decide

/-! ## 4. Renaming unused ordinary result identities preserves the permitted
    trace (C-D3.2, C-D3.7) -/

def α4 : Schema TRel TComp TPrm Unit :=
  { ctx := { inputs := {TPrm.in1}, results := {TPrm.res1, TPrm.res2},
             rels := ∅, comps := {TComp.c0, TComp.marker},
             U := {0, 7, 8, 9, 1} },
    inputOrder := [TPrm.in1], resultOrder := [TPrm.res1, TPrm.res2],
    mode := ResolutionMode.deterministic, auth := fun _ => true,
    guards := [], guardMasks := [],
    effectList := [Effect.setComponent (Term.result TPrm.res1) TComp.c0] }

/-- The occurrence binding: the effect reads `res1` (7); `res2` (8) is the
unused ordinary result. -/
def β4 : TPrm → Entity
  | TPrm.res1 => 7
  | TPrm.res2 => 8
  | _ => 0

/-- The relabeling moves the unused result value 8 and nothing the effects
read. -/
def pm : Equiv.Perm Entity := Equiv.swap 8 9

/-- Positive: the fixity bridge applies with fixity of the terms the effects
actually read. `Env.fixedBy` is not required. -/
example : FixesEffects pm (resolveEffects α4 1 [] β4) :=
  resolveEffects_fixes (p := pm) (α := α4) (actor := 1) (vs := []) (β := β4)
    (by
      intro ef hef t ht
      have he : ef ∈ α4.effectList := hef
      rw [show α4.effectList =
        [Effect.setComponent (Term.result TPrm.res1) TComp.c0]
        from rfl] at he
      have he2 : ef = Effect.setComponent (Term.result TPrm.res1)
          TComp.c0 := by simpa using he
      subst he2
      have ht' : t = Term.result TPrm.res1 := by
        rw [show Effect.terms
            (Effect.setComponent (Term.result TPrm.res1) TComp.c0) =
            [Term.result TPrm.res1] from rfl] at ht
        simpa using ht
      subst ht'
      exact by show (pm (β4 TPrm.res1) = β4 TPrm.res1); decide)

/-- The premise really is weaker than the old one: the whole environment is
NOT fixed, because the unused ordinary result moves. -/
example : ¬ Env.fixedBy pm (schemaEnv α4 1 [] β4) := by
  rintro ⟨_, _, hres⟩
  have h8 : pm (β4 TPrm.res2) = 9 := by decide
  have hthis : pm (β4 TPrm.res2) = β4 TPrm.res2 := hres TPrm.res2
  rw [h8] at hthis
  exact absurd hthis (by decide)

/-- The bridge is not vacuous: a renaming of an identity a term does read
fails the fixity premise, and its effect really is unfixed. -/
def qm : Equiv.Perm Entity := Equiv.swap 7 8

example : ¬ Term.fixedUnder (L := Unit) qm (schemaEnv α4 1 [] β4)
    (fun _ : Unit => (1 : Entity)) (Term.result TPrm.res1) := by
  intro h
  have : (Equiv.swap (7 : Entity) 8 7) = 7 := h
  exact absurd this (by decide)

example : ¬ FixesEffects qm (resolveEffects α4 1 [] β4) := by
  intro h
  have hmem : ResolvedEffect.setComponent 7 TComp.c0 ∈
      resolveEffects α4 1 [] β4 := by
    show _ ∈ ([ResolvedEffect.setComponent 7 TComp.c0] :
      List (ResolvedEffect TRel TComp TPrm))
    exact List.Mem.head []
  have h7 := h _ hmem 7 (List.Mem.head [])
  exact absurd h7 (by decide)

/-! ## 5. Ordinary results range over all of `I`, not `Known` or `live`
    (C-D3.2, C-D3.10) -/

private theorem u4_subset :
    ∀ x ∈ ({0, 7, 8, 9, 1} : Finset Entity), x ∈ identities := by
  intro x hx
  rw [identities, Finset.mem_Icc, maxIdentity]
  simp only [Finset.mem_insert, Finset.mem_singleton] at hx
  rcases hx with (rfl | rfl | rfl | rfl | rfl) <;> norm_num

private theorem admissible4 : Schema.Admitted α4 :=
  ⟨Finset.disjoint_left.mpr fun x h1 h2 => by
      simp only [α4, Finset.mem_insert, Finset.mem_singleton] at h1 h2
      rcases h1 with rfl
      rcases h2 with (h2 | h2) <;> exact absurd h2 (by decide),
    u4_subset, by decide, by decide, by decide, by decide,
    (fun _ h => by cases h), by decide,
    (fun ef hef => by
      rw [show α4.effectList =
        [Effect.setComponent (Term.result TPrm.res1) TComp.c0]
        from rfl] at hef
      have her : ef = Effect.setComponent (Term.result TPrm.res1)
          TComp.c0 := by simpa using hef
      subst her
      exact ⟨by decide, show TPrm.res1 ∈ α4.ctx.results from by decide⟩)⟩

/-- The query over schema `α4`, with no `Known` values at all. -/
def Q4 : Query TRel TComp TPrm Unit TA :=
  { actor := 1
    policy := {ResolutionMode.deterministic}
    schemas := fun _ => α4
    known := fun _ _ => ∅
    H := 1
    X := ∅
    M := maxIdentity }

private theorem validQ4 : Query.Valid Q4 :=
  ⟨fun x hx => by
      simp only [Q4, Finset.mem_singleton] at hx
      rcases hx with rfl
      decide,
    Nat.le_refl _, rfl, fun _ => admissible4,
    fun _ => show (1 : Entity) ∈ ({0, 7, 8, 9, 1} : Finset Entity)
      from by decide,
    fun _ _ => Finset.empty_subset _⟩

/-- The ordinary-result identity 7 the effect writes is in no `Known`
domain and is not live in `O1`. -/
example : (7 : Entity) ∉ Q4.known TA.a1 TPrm.res1 := by decide

example : (7 : Entity) ∉ O1.live := by decide

example : resolveEffects α4 1 [0] β4 =
    [ResolvedEffect.setComponent 7 TComp.c0] := rfl

/-- The scope still emits the occurrence: ordinary results range over all
of `I`, not a `Known` set, a live set, or a schema universe. -/
example : resolveEffects α4 1 [0] β4 ∈ (queryScope Q4).schemas := by
  refine mem_queryScope_schemas (Q := Q4) TA.a1 ?_ [0] β4 ?_ ?_ ?_
  · exact (Finset.mem_singleton (a := ResolutionMode.deterministic)).mpr rfl
  · intro v hv
    rcases List.mem_singleton.mp hv with rfl
    rw [identities, Finset.mem_Icc, maxIdentity]
    decide
  · rfl
  · intro q
    rw [identities, Finset.mem_Icc, maxIdentity]
    cases q <;> decide

/-- In-universe occurrences get their admitted binding derived from query
validity (C-D1.1); the emission above needs no such bound for results. -/
example : Env.Admitted α3.ctx (schemaEnv α3 1 [1] fun _ => 2) :=
  queryEnv_admitted (Q := Qok) validQok TA.a1 (vs := [1]) (β := fun _ => 2)
    (by decide) (by decide)

end

end L0.BoundaryTests

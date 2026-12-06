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
import L0.Plan
import L0.Canonical
import L0.Reduced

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

/-- Entity 2 is destroyed; `c0` still fails of it in the stale read. -/
def O2 : Observation TRel TComp where
  live := {1}
  relTarget := fun _ _ => none
  componentRead := fun c e => c = TComp.c0 && compRead e

def α1 : Schema TRel TComp TPrm Unit Unit where
  ctx := { inputs := {TPrm.in1}, results := {TPrm.res1, TPrm.res2},
           rels := ∅, comps := {TComp.c0, TComp.marker}, U := identities }
  inputOrder := [TPrm.in1]
  resultOrder := [TPrm.res1, TPrm.res2]
  mode := ResolutionMode.deterministic
  gate := fun _ _ _ => true
  guards := [F1]
  guardMasks := [some {1, 2}]
  guardReasons := ["c0 holds"]
  effectList := []

/-- The failure the boundary forbids: over the stale stored domain `{1, 2}`,
the destroyed entity 2 satisfies the guard. -/
example : formulaTrue TRel.containment TComp.marker O2 (schemaEnv α1 1 [] fun _ => 1) F1 {1, 2} :=
  ⟨fun _ => 2, fun _ _ => show (2 : Entity) ∈ ({1, 2} : Finset Entity) ∩ {1, 2}
    from by decide, fun a ha => by
    rw [atoms_F1] at ha
    have hat : a = Atom.component (Term.local ()) TComp.c0 false :=
      by simpa using ha
    subst hat
    exact show (O2.componentRead TComp.c0 2 = false) from rfl⟩

/-- Positive: with both identities live, the guard holds over the recomputed
domain `O1.live ∩ {1, 2}`. -/
example : schemaGuards TRel.containment TComp.marker α1 1 O1 [] = true := by
  rw [schemaGuards, show α1.guards.zip α1.guardMasks = [(F1, some {1, 2})] from rfl,
    List.all_cons, List.all_nil, Bool.and_true, decide_eq_true_iff]
  refine ⟨fun _ => 2, fun _ _ => show (2 : Entity) ∈ maskDom O1 (some {1, 2})
    from by decide, fun a ha => ?_⟩
  rw [atoms_F1] at ha
  have hat : a = Atom.component (Term.local ()) TComp.c0 false :=
    by simpa using ha
  subst hat
  exact show (O1.componentRead TComp.c0 2 = false) from rfl

/-- Negative: after entity 2 is destroyed, the guard fails. The domain is
recomputed as `O2.live ∩ {1, 2} = {1}`, where `c0` holds; the dead witness
2 is out of the live domain. -/
example : schemaGuards TRel.containment TComp.marker α1 1 O2 [] = false := by
  rw [schemaGuards, show α1.guards.zip α1.guardMasks = [(F1, some {1, 2})] from rfl,
    List.all_cons, List.all_nil, Bool.and_true, decide_eq_false_iff_not]
  intro ⟨ρ, hρ, ha⟩
  rw [locals_F1] at hρ
  have h1 : ρ () = 1 := by
    have hmem : ρ () ∈ O2.live ∩ {1, 2} := hρ () (by simp)
    rwa [show O2.live ∩ {1, 2} = ({1} : Finset Entity) by decide,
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
def α3 : Schema TRel TComp TPrm TA Unit :=
  { ctx := { inputs := {TPrm.in1}, results := {TPrm.res1}, rels := ∅,
             comps := {TComp.c0, TComp.marker}, U := {0, 1, 2} },
    inputOrder := [TPrm.in1], resultOrder := [TPrm.res1],
    mode := ResolutionMode.deterministic, gate := fun _ _ _ => true,
    guards := [], guardMasks := [], guardReasons := [], effectList := [] }

private theorem admissible3 : Schema.Admitted α3 := by decide

/-- A guardless schema whose universe leaves the identity space: admission
must catch it even though the guard conjuncts are vacuous. -/
def αBadU : Schema TRel TComp TPrm TA Unit :=
  { α3 with ctx.U := {2^64} }

example : ¬ Schema.Admitted αBadU := by decide

def Qok : Query TRel TComp TPrm TA TA Unit :=
  { actor := 1
    policy := {ResolutionMode.deterministic, ResolutionMode.contested}
    schemas := fun _ => α3
    known := fun _ q => if q = TPrm.in1 then {1} else ∅
    H := 2
    X := ∅
    M := maxIdentity
    auth := () }

/-- Positive: the well-formed query passes admission. -/
private theorem validQok : Query.Valid Qok := by decide

/-- A policy admitting Opaque is not a planning policy (execution-only). -/
def Qopaque : Query TRel TComp TPrm TA TA Unit :=
  { Qok with policy := {ResolutionMode.deterministic,
      ResolutionMode.contested, ResolutionMode.opaque} }

example : ¬ Query.Valid Qopaque := by decide

/-- A query with a reduced allocator maximum. -/
def QreducedM : Query TRel TComp TPrm TA TA Unit := { Qok with M := 5 }

/-- Admission rejects a reduced allocator maximum: C-D3.4 fixes `I` at `M`.
The bound conjunct alone does not admit `M := 5`. -/
example : ¬ Query.Valid QreducedM := by decide

/-- A `Known` value outside the schema universe is rejected. -/
def QbadKnown : Query TRel TComp TPrm TA TA Unit :=
  { Qok with known := fun _ q => if q = TPrm.in1 then {9} else ∅ }

example : ¬ Query.Valid QbadKnown := by decide

/-- The actor outside every schema universe is rejected. -/
def QbadActor : Query TRel TComp TPrm TA TA Unit := { Qok with actor := 9 }

example : ¬ Query.Valid QbadActor := by decide

/-- The reference window is the query's own: `candidateArgs` offers result
references only below position `j`, so a reference at position `j` is never
a candidate. -/
example : [PlanArgument.resultRef 0 TPrm.res1] ∈
    candidateArgs (fun _ _ => ∅) TA.a1 [TPrm.in1] 1 := by
  unfold candidateArgs
  decide

example : [PlanArgument.resultRef 1 TPrm.res1] ∉
    candidateArgs (fun _ _ => ∅) TA.a1 [TPrm.in1] 1 := by
  unfold candidateArgs
  decide

/-- A real trace step that references the result at position `Q.H` is not a
candidate tuple: the reference window closes references at the bound. -/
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

def α4 : Schema TRel TComp TPrm Unit Unit :=
  { ctx := { inputs := {TPrm.in1}, results := {TPrm.res1, TPrm.res2},
             rels := ∅, comps := {TComp.c0, TComp.marker},
             U := {0, 7, 8, 9, 1} },
    inputOrder := [TPrm.in1], resultOrder := [TPrm.res1, TPrm.res2],
    mode := ResolutionMode.deterministic, gate := fun _ _ _ => true,
    guards := [], guardMasks := [], guardReasons := [],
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

private theorem admissible4 : Schema.Admitted α4 := by decide

/-- The query over schema `α4`, with no `Known` values at all. -/
def Q4 : Query TRel TComp TPrm Unit TA Unit :=
  { actor := 1
    policy := {ResolutionMode.deterministic}
    schemas := fun _ => α4
    known := fun _ _ => ∅
    H := 1
    X := ∅
    M := maxIdentity
    auth := () }

private theorem validQ4 : Query.Valid Q4 := by decide

/-- The ordinary-result identity 7 the effect writes is in no `Known`
domain and is not live in `O1`. -/
example : (7 : Entity) ∉ Q4.known TA.a1 TPrm.res1 := by decide

example : (7 : Entity) ∉ O1.live := by decide

example : resolveEffects α4 1 [0] β4 =
    [ResolvedEffect.setComponent 7 TComp.c0] := rfl

/-- The scope admits the occurrence's resolved schema: ordinary results
range over all of `I`, not a `Known` set, a live set, or a schema universe.
This is membership in the choice space; the full emission test with a stored
ordinary result is section 5b below. -/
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
validity (C-D1.1); the emission below needs no such bound for results. -/
example : Env.Admitted α3.ctx (schemaEnv α3 1 [1] fun _ => 2) :=
  queryEnv_admitted (Q := Qok) validQok TA.a1 (vs := [1]) (β := fun _ => 2)
    (by decide) (by decide)

/-! ## 6. Real successor emission and storage of an ordinary result outside
    every `Known` domain and `live` (C-D2.5, C-D3.2, C-D3.9)

The membership example in section 5 shows the choice space admits such a
schema; this section proves the C-D3.9 emission test itself accepts a
concrete occurrence whose declared result binds an ordinary identity (7)
that is known to no one and lives nowhere, and that the prefix store then
carries it (C-D3.2's full result tuple). -/

private theorem memI (n : Nat) (h : n ≤ maxIdentity) :
    (n : Entity) ∈ identities := by
  rw [identities, Finset.mem_Icc]
  exact ⟨Nat.zero_le _, h⟩

def O6 : Observation TRel TComp :=
  { live := {1, 2},
    relTarget := fun _ _ => none,
    componentRead := fun _ _ => false }

private theorem live_O6 : O6.live = ({1, 2} : Finset Entity) := rfl
private theorem relT_O6 : O6.relTarget = fun _ _ => none := rfl
private theorem compR_O6 : O6.componentRead = fun _ _ => false := rfl

private def mt6 : TRel → RelMeta :=
  fun _ => { cascade := Cascade.detach, acyclic := true }

private def nof : TRel → Option TComp := fun _ => none

def act6 : PlannedAction TA TPrm :=
  PlannedAction.mk TA.a1 [PlanArgument.known 1]

def β6 : TPrm → Entity
  | TPrm.res1 => 7
  | _ => 0

private theorem β6mem : ∀ q, β6 q ∈ identities := by
  intro q
  cases q
  · exact memI 0 (by decide)
  · exact memI 0 (by decide)
  · exact memI 7 (by decide)
  · exact memI 0 (by decide)

def Q6 : Query TRel TComp TPrm TA TA Unit :=
  { actor := 1
    policy := {ResolutionMode.deterministic}
    schemas := fun _ => α3
    known := fun _ q => if q = TPrm.in1 then {1} else ∅
    H := 1
    X := ∅
    M := maxIdentity
    auth := () }

theorem validQ6 : Query.Valid Q6 := by decide

private def regQ : Registry TRel TComp TPrm TA :=
  registryOf TRel.containment TComp.marker Q6.actor Q6.auth Q6.policy Q6.schemas

/-- Anti-vacuity: 7 is outside every `Known` domain and not live. -/
example : (7 : Entity) ∉ Q6.known TA.a1 TPrm.res1 := by decide

example : (7 : Entity) ∉ O6.live := by decide

theorem front6 : FrontierAt 3 O6 :=
  ⟨by decide, by rw [maxIdentity]; decide,
   fun e he => by
     rw [live_O6, Finset.mem_insert, Finset.mem_singleton] at he
     rcases he with (rfl | rfl) <;> decide⟩

theorem res6 : resolveAction act6 (storeOfSteps regQ [] 0) = some [1] := by
  unfold resolveAction resolveArg
  rfl

theorem appl6 : applicable regQ O6 1 act6 [1] := by
  refine ⟨by rw [live_O6]; decide,
    fun v hv => by
      rcases List.mem_singleton.mp hv with rfl
      rw [live_O6]
      decide,
    rfl, rfl⟩

theorem nX6 : ¬ Excluded (∅ : Finset (TA × Entity × List Entity))
    (TA.a1, 1, [1]) := by
  rw [Excluded]
  decide

private def V6 : Finset Entity := Vset O6 ∅ ([] : List (ResolvedEffect TRel TComp TPrm))

def tab6 : Tabulated TRel TComp (Uset O6 ∅) V6 :=
  { relTab := fun _ _ => none
    compTab := fun _ _ => false }

def cand6 : Candidate TRel TComp :=
  Tabulated.ofTab (Uset O6 ∅) V6 tab6

theorem relStar6 : ∀ (r : TRel) (s : Entity), cand6.relStar r s = none := by
  classical
  intro r s
  simp only [cand6, Tabulated.ofTab]
  split <;> rfl

theorem compStar6 : ∀ (c : TComp) (s : Entity), cand6.compStar c s = false := by
  classical
  intro c s
  simp only [cand6, Tabulated.ofTab]
  split <;> rfl

theorem wf6 :
    cand6.WF TComp.c0 nof ([] : List (ResolvedEffect TRel TComp TPrm))
      O6 (Uset O6 ∅) := by
  refine ⟨fun r s _ => Or.inl (relStar6 r s), fun r s _ => relStar6 r s,
    ?_, ?_, ?_, ?_, ?_, ?_, ?_, ?_, fun s _ _ r _ => relStar6 r s,
    fun s _ _ c _ _ => compStar6 c s⟩
  · intro r s t h
    obtain ⟨ef, hmem, _⟩ := h
    exact absurd hmem (by cases hmem)
  · intro r s h
    obtain ⟨ef, hmem, _⟩ := h
    exact absurd hmem (by cases hmem)
  · intro r s h
    obtain ⟨ef, hmem, _, _, _⟩ := h
    exact absurd hmem (by cases hmem)
  · intro r s h
    obtain ⟨ef, hmem, _, _, _⟩ := h
    exact absurd hmem (by cases hmem)
  · intro c s _ h
    obtain ⟨ef, hmem, _⟩ := h
    exact absurd hmem (by cases hmem)
  · intro c s _ h
    obtain ⟨ef, hmem, _⟩ := h
    exact absurd hmem (by cases hmem)
  · intro s _ r _
    rw [relStar6, relT_O6]
  · intro s _ c _ _
    rw [compStar6, compR_O6]

theorem d0_6 :
    D0Of TComp.c0 ([] : List (ResolvedEffect TRel TComp TPrm))
      (Uset O6 ∅) = ∅ := by
  unfold D0Of
  simp

theorem rs6 : rsOf mt6 = (∅ : Finset TRel) := by
  classical
  decide

theorem cs6 : ∀ D : Finset Entity,
    closeStep (rsOf mt6) (predsOf cand6.relStar (Uset O6 ∅))
      (D0Of TComp.c0 ([] : List (ResolvedEffect TRel TComp TPrm))
        (Uset O6 ∅)) D = D := by
  intro D
  rw [d0_6, rs6]
  unfold closeStep
  simp

theorem closureC6 :
    closureC mt6 TComp.c0 ([] : List (ResolvedEffect TRel TComp TPrm))
      O6 ∅ cand6 = ∅ := by
  classical
  unfold closureC
  suffices h : ∀ n : Nat,
      Nat.iterate (closeStep (rsOf mt6)
        (predsOf cand6.relStar (Uset O6 ∅))
        (D0Of TComp.c0 ([] : List (ResolvedEffect TRel TComp TPrm))
          (Uset O6 ∅))) n ∅ = ∅ from h _
  intro n
  induction n with
  | zero => rfl
  | succ n ih => rw [Function.iterate_succ_apply', cs6, ih]

theorem liveC6 :
    liveC mt6 TComp.c0 ([] : List (ResolvedEffect TRel TComp TPrm))
      O6 ∅ cand6 = O6.live := by
  unfold liveC live' Uset
  rw [closureC6]
  simp

theorem repNone6 :
    ∀ (r : TRel) (s : Entity),
      repairedC mt6 TComp.c0 ([] : List (ResolvedEffect TRel TComp TPrm))
        O6 ∅ cand6 r s = none := by
  intro r s
  classical
  unfold repairedC repairTarget
  rw [relStar6]

theorem frNone6 :
    focusSlot TComp.c0 nof TRel.containment TRel.containment
      ([] : List (ResolvedEffect TRel TComp TPrm)) mt6 O6 ∅ cand6 =
      fun _ => none := by
  classical
  funext s
  unfold focusSlot
  rw [repNone6]

theorem fr6 :
    finalRel TComp.c0 nof TRel.containment TRel.containment
      ([] : List (ResolvedEffect TRel TComp TPrm)) mt6 O6 ∅ cand6 =
      fun _ _ => none := by
  classical
  funext r s
  unfold finalRel
  by_cases hs : s ∈ liveC mt6 TComp.c0
    ([] : List (ResolvedEffect TRel TComp TPrm)) O6 ∅ cand6
  · rw [if_pos hs]
    by_cases hr : r = TRel.containment
    · rw [if_pos hr, frNone6]
    · rw [if_neg hr, repNone6]
  · rw [if_neg hs]

private def noneFn : Entity → Option Entity := fun _ => none

private theorem noReachNone (a b : Entity) : ¬ GraphReach noneFn a b := by
  intro h
  induction h with
  | edge hab => exact absurd hab (by simp [noneFn])
  | trans _ _ ih => exact ih

theorem validC6 :
    validC TComp.c0 nof TRel.containment TRel.containment TRel.containment TComp.marker
      ([] : List (ResolvedEffect TRel TComp TPrm)) mt6 O6 ∅ β6 cand6 :=
  ⟨wf6,
   fun r _ e h => by
     rw [fr6] at h
     exact noReachNone e e h,
   fun r s t h => by
     rw [fr6] at h
     exact absurd h (by simp),
   fun ef hef => absurd hef (by cases hef)⟩

private theorem B0 : traceBOf ([] : List (ResolvedEffect TRel TComp TPrm)) β6 = ∅ := by
  simp [traceBOf, createVals]

theorem inputs6 :
    NominalInputs ([] : List (ResolvedEffect TRel TComp TPrm)) O6 ∅ β6 3 :=
  ⟨front6, fun b hb => absurd hb (by simp), B0,
    fun a ha => absurd ha (by simp [createParams])⟩

theorem cand6in :
    [PlanArgument.known 1] ∈
      candidateArgs Q6.known TA.a1 [TPrm.in1] Q6.H := by
  unfold candidateArgs
  decide

def c6 : SuccChoiceT regQ (queryScope Q6) O6 3 :=
  ⟨⟨[], mem_queryScope_schemas (Q := Q6) TA.a1
      ((Finset.mem_singleton (a := ResolutionMode.deterministic)).mpr rfl)
      [1] β6
      (fun v hv => by
        rcases List.mem_singleton.mp hv with rfl
        exact memI 1 (by rw [maxIdentity]; decide))
      rfl
      β6mem⟩,
    ⟨act6, mem_queryScope_acts (Q := Q6) TA.a1
      ((Finset.mem_singleton (a := ResolutionMode.deterministic)).mpr rfl)
      [PlanArgument.known 1] cand6in⟩,
    ⟨⟨β6, fun q _ => β6mem q, by funext q; cases q <;> rfl⟩,
     ⟨3, by decide, by decide⟩, tab6⟩⟩

theorem emits6 :
    emits regQ (queryScope Q6) TComp.c0 nof TRel.containment
      TRel.containment TRel.containment TComp.marker mt6 O6 3 (storeOfSteps regQ [] 0) c6 :=
  ⟨⟨[1], res6, rfl, appl6, nX6⟩, by decide, inputs6,
   by
     show traceBOf ([] : List (ResolvedEffect TRel TComp TPrm)) β6 ⊆
        Issued 3 3
     rw [B0]
     simp [Issued],
   validC6⟩

example : (([] : List (ResolvedEffect TRel TComp TPrm)), act6, β6,
    projC TComp.c0 nof TRel.containment TRel.containment
      ([] : List (ResolvedEffect TRel TComp TPrm)) mt6 O6 ∅ cand6,
    (3 : Entity)) ∈
    succSetL regQ (queryScope Q6) TComp.c0 nof TRel.containment
      TRel.containment TRel.containment TComp.marker mt6 O6 3 (storeOfSteps regQ [] 0) :=
  ⟨c6, emits6, rfl⟩

example :
    (projC TComp.c0 nof TRel.containment TRel.containment
      ([] : List (ResolvedEffect TRel TComp TPrm)) mt6 O6 ∅ cand6).live
      = O6.live := liveC6

example :
    ofCandidate TComp.c0 nof TRel.containment TRel.containment TRel.containment TComp.marker
      ([] : List (ResolvedEffect TRel TComp TPrm)) mt6 O6 ∅ β6 cand6 =
      some (projC TComp.c0 nof TRel.containment TRel.containment
        ([] : List (ResolvedEffect TRel TComp TPrm)) mt6 O6 ∅ cand6) := by
  rw [ofCandidate_eq_some]
  exact ⟨validC6, rfl⟩

def st6 : TraceStep TRel TComp TPrm TA where
  act := act6
  es := []
  β := β6
  O := O6
  O' := O6
  F := 3
  F' := 3

example : (storeOfSteps regQ [st6] 1) 0 TPrm.res1 = some 7 := by
  show storeOf [occOf α3.resultOrder β6] 0 TPrm.res1 = some 7
  unfold storeOf prefixKeys prefixKeysAux occOf
  rfl

example : (storeOfSteps regQ [st6] 0) 0 TPrm.res1 = none := by
  show storeOf ([] : List (Occurrence TPrm)) 0 TPrm.res1 = none
  rfl


/-! ## 7. Focus is judged on its C-D2.8 repaired target (C-D2.9)

Destroying 2 leaves the patched Focus edge `1 -> 2` with a dead target, and
`P*_focus(2) = 3` with `G_ctl(3) = 1`. Under Reparent the repaired edge is
`1 -> 3`, a proper Controls descendant, so Focus is kept. Under Detach the
repair clears it. Judging the unrepaired edge `1 -> 2` would clear the Reparent
case, because 2 is dead and has no Controls walk. -/

inductive FRel | containment | controls | focus deriving DecidableEq

instance : Fintype FRel :=
  ⟨({FRel.containment, FRel.controls, FRel.focus} : Finset FRel), by
    intro x; cases x <;> decide⟩

def O7 : Observation FRel TComp :=
  { live := {1, 2, 3},
    relTarget := fun _ _ => none,
    componentRead := fun _ _ => false }

def es7 : List (ResolvedEffect FRel TComp TPrm) := [ResolvedEffect.destroy 2]

def cand7 : Candidate FRel TComp where
  relStar := fun r s => match r, s with
    | FRel.focus, 1 => some 2
    | FRel.focus, 2 => some 3
    | FRel.controls, 3 => some 1
    | _, _ => none
  compStar := fun _ _ => false

/-- Every kind detaches except Focus, whose cascade is the parameter. -/
def mt7 (focusCascade : Cascade) : FRel → RelMeta
  | FRel.focus => { cascade := focusCascade, acyclic := true }
  | _ => { cascade := Cascade.detach, acyclic := true }

private def nof7 : FRel → Option TComp := fun _ => none

private theorem rs7 {k : Cascade} (hk : k ≠ Cascade.despawnSources) :
    rsOf (mt7 k) = ∅ :=
  Finset.filter_eq_empty_iff.mpr fun r _ => by cases r <;> simp [mt7, hk]

private theorem d0_7 : D0Of TComp.c0 es7 (Uset O7 ∅) = {2} := by decide

private theorem closure7 {k : Cascade} (hk : k ≠ Cascade.despawnSources) :
    closureC (mt7 k) TComp.c0 es7 O7 ∅ cand7 = {2} := by
  have cs : ∀ D : Finset Entity,
      closeStep (rsOf (mt7 k)) (predsOf cand7.relStar (Uset O7 ∅))
        (D0Of TComp.c0 es7 (Uset O7 ∅)) D = {2} ∪ D := by
    intro D
    rw [d0_7, rs7 hk]
    ext x
    simp [closeStep]
  unfold closureC
  rw [show (Uset O7 ∅).card = 3 from by decide]
  simp only [Function.iterate_succ_apply', Function.iterate_zero_apply, cs]
  decide

private theorem live7 {k : Cascade} (hk : k ≠ Cascade.despawnSources) :
    liveC (mt7 k) TComp.c0 es7 O7 ∅ cand7 = {1, 3} := by
  unfold liveC live'
  rw [closure7 hk]
  decide

private theorem ctl7 {k : Cascade} (hk : k ≠ Cascade.despawnSources) :
    gCtrlC (mt7 k) TComp.c0 es7 FRel.controls O7 ∅ cand7 3 = some 1 := by
  rw [gCtrlC_live _ _ _ _ _ _ _ (by rw [live7 hk]; decide)]
  unfold repairedC repairTarget
  rw [closure7 hk, live7 hk]
  simp [cand7]

private theorem repFocus7 :
    repairedC (mt7 Cascade.reparent) TComp.c0 es7 O7 ∅ cand7 FRel.focus 1 =
      some 3 := by
  unfold repairedC repairTarget
  rw [closure7 (by decide), live7 (by decide)]
  simp [cand7, reparentRel, mt7, reparentWalk]

private theorem detachFocus7 :
    repairedC (mt7 Cascade.detach) TComp.c0 es7 O7 ∅ cand7 FRel.focus 1 =
      none := by
  unfold repairedC repairTarget
  rw [closure7 (by decide), live7 (by decide)]
  simp [cand7, reparentRel, mt7]

/-- Positive: under Reparent, Focus(1) is kept at the first survivor 3. -/
example :
    finalRel TComp.c0 nof7 FRel.controls FRel.focus es7 (mt7 Cascade.reparent)
      O7 ∅ cand7 FRel.focus 1 = some 3 :=
  focusRetain cand7 repFocus7 (by rw [live7 (by decide)]; decide) (by decide)
    (GraphReach.edge (ctl7 (by decide)))

/-- Negative: under Detach, the dead target clears Focus(1). -/
example :
    finalRel TComp.c0 nof7 FRel.controls FRel.focus es7 (mt7 Cascade.detach)
      O7 ∅ cand7 FRel.focus 1 = none := by
  rw [finalRel_focus_live _ _ _ _ _ _ _ _ _ rfl (by rw [live7 (by decide)]; decide)]
  unfold focusSlot
  rw [detachFocus7]

/-! ## 8. A repeated `Create(p)` names one result (C-D2.2)

`B` is the identities bound to distinct `Create` parameters, so repeating
`Create(res1)` binds the single result `β6 res1 = 7`. Two distinct parameters
bound to one identity are rejected. -/

def esRep : List (ResolvedEffect TRel TComp TPrm) :=
  [ResolvedEffect.create TPrm.res1, ResolvedEffect.create TPrm.res1]

/-- Positive: the repeated parameter is admitted with `B = {7}`. -/
example : NominalInputs esRep O6 {7} β6 3 :=
  ⟨front6, fun b hb => by
      rw [Finset.mem_singleton.mp hb, maxIdentity]
      decide,
    by decide,
    fun a ha b hb _ => by
      simp only [createParams, esRep, Set.mem_ofPred_eq, List.mem_cons,
        ResolvedEffect.create.injEq, List.not_mem_nil, or_false, or_self] at ha hb
      rw [ha, hb]⟩

def esTwo : List (ResolvedEffect TRel TComp TPrm) :=
  [ResolvedEffect.create TPrm.res1, ResolvedEffect.create TPrm.res2]

/-- Negative: `res1` and `res2` both bound to 7. -/
example : ¬ NominalInputs esTwo O6 {7} (fun _ => 7) 3 := by
  intro ⟨_, _, _, hinj⟩
  have h := hinj (show TPrm.res1 ∈ createParams esTwo by simp [createParams, esTwo])
    (show TPrm.res2 ∈ createParams esTwo by simp [createParams, esTwo]) rfl
  cases h


/-! ## 9. A root goal reads no undeclared input (C-D1.2, D4.1)

A goal is admitted in its own context (`PlanQuery.goalCtx`). A root goal
declares no inputs, so a goal reading `Input(in1)` is rejected; declaring
`in1` in the goal context admits the same goal. -/

/-- `Exists(Input(in1), true)`, with no locals. -/
def goal9 : Formula TPrm TA TRel TComp where
  locals := []
  atoms := [Atom.existsE (Term.input TPrm.in1) true]

/-- `O6` with `c0` read as the `Id` component: it holds exactly of the live
identities. -/
def O9 : Observation TRel TComp :=
  { live := {1, 2},
    relTarget := fun _ _ => none,
    componentRead := fun c e => decide (c = TComp.c0 ∧ e ∈ ({1, 2} : Finset Entity)) }

def P9 (ins : Finset TPrm) : PlanQuery TRel TComp TPrm TA TA Unit :=
  { toQuery := Q6
    native := ⟨TComp.c0, nof, TRel.containment, TRel.containment,
      TRel.containment, TComp.marker, mt6⟩
    goalCtx := { inputs := ins, results := ∅, rels := ∅, comps := ∅,
                 U := {0, 1, 2} }
    goal := goal9
    goalInputs := fun _ => 1
    goalMask := none
    weight := fun _ _ => 1
    init := O9
    initF := 3 }

private theorem noReach_O9 {a b : Entity} (h : GraphReach (O9.relTarget TRel.containment) a b) :
    False := by
  induction h with
  | edge h => simp [O9] at h
  | trans _ _ ih _ => exact ih

private theorem coherent_O9 :
    O9.Coherent ⟨TComp.c0, nof, TRel.containment, TRel.containment,
      TRel.containment, TComp.marker, mt6⟩ where
  valid :=
    { liveTargets := fun _ _ _ h => by simp [O9] at h
      deadSource := fun _ _ _ => rfl
      deadComponent := fun _ _ h => by simp_all [O9]
      acyclic := fun _ h => noReach_O9 h }
  liveIdentities := by
    intro e he
    have h2 : e ≤ 2 := by
      simp [O9] at he
      rcases he with rfl | rfl <;> decide
    exact Finset.mem_Icc.mpr ⟨Nat.zero_le e, h2.trans (by unfold maxIdentity; decide)⟩
  idRead _ := by simp [O9]
  forwardRead _ _ _ h := by simp [nof] at h
  acyclic r _ hc := by cases r; exact absurd rfl hc
  focusValid _ _ h := by simp [O9] at h

/-- Positive: with `in1` declared, the goal is admitted and the query is
valid. -/
private theorem valid_P9 : (P9 {TPrm.in1}).Valid :=
  ⟨by decide, coherent_O9, front6⟩

/-- Negative: a root goal, with no declared inputs, reading `Input(in1)`. -/
example : ¬ (P9 ∅).Valid := fun h => absurd h.1 (by decide)

/-! ## 10. The initial observation is coherent (C-D1.3, D4.1)

D4.1 plans over a coherent observation. With `c0` the `Id` component, `O6`
is `Valid` but reads `C_Id(1) = false` at the live identity 1, so the query
is rejected; `O9`, which reads `c0` as liveness, is admitted. -/

def P10 (O : Observation TRel TComp) : PlanQuery TRel TComp TPrm TA TA Unit :=
  { P9 {TPrm.in1} with init := O }

/-- Positive: the Id-coherent observation is admitted. -/
example : (P10 O9).Valid := valid_P9

/-- Negative: the Id read disagrees with liveness at 1. -/
example : ¬ (P10 O6).Valid := by
  rintro ⟨_, hc, _⟩
  have h := hc.idRead 1
  simp [P10, P9, O6] at h

/-! ## 11. The frontier is not bounded by `F + H*R` (C-D3.10)

C-D3.10's counterexample with `F = 2`, `H = 1`, `R = 1`: actor 1 is live and
the goal is `Exists(Entity(4), true)`. One `Create` binds 4, so the step
allocates 2, 3, and 4 and retains 4, giving `F' = 5`. The positive case is
that nominal one-step trace reaching the goal; the negative case shows no
nominal one-step trace with `F' <= 3` reaches it, whatever the native
descriptors and effects. -/

def O11 : Observation TRel TComp :=
  { live := {1},
    relTarget := fun _ _ => none,
    componentRead := fun _ _ => false }

private def mt11 : TRel → RelMeta :=
  fun _ => { cascade := Cascade.detach, acyclic := true }

def es11 : List (ResolvedEffect TRel TComp TPrm) := [.create TPrm.res1]

def β11 : TPrm → Entity
  | TPrm.res1 => 4
  | _ => 0

def goal11 : Formula TPrm Unit TRel TComp :=
  ⟨[], [Atom.existsE (Term.constant 4) true]⟩

theorem goal11_iff (O : Observation TRel TComp) (η : Env TPrm) (D : Finset Entity) :
    formulaTrue TRel.containment TComp.marker O η goal11 D ↔ 4 ∈ O.live := by
  unfold formulaTrue
  by_cases h4 : 4 ∈ O.live
  · simp only [h4, iff_true]
    exact ⟨fun _ => 0, by simp [goal11], by simp [goal11, atomTrue, resolve, h4]⟩
  · simp only [h4, iff_false, not_exists]
    rintro ρ ⟨-, h⟩
    have := h _ (List.mem_singleton_self _)
    simp [atomTrue, resolve, h4] at this

def tab11 : Tabulated TRel TComp (Uset O11 (traceBOf es11 β11))
    (Vset O11 (traceBOf es11 β11) es11) :=
  { relTab := fun _ _ => none
    compTab := fun _ _ => false }

def cand11 : Candidate TRel TComp := Tabulated.ofTab _ _ tab11

def O11' : Observation TRel TComp :=
  projC TComp.c0 nof TRel.containment TRel.containment es11 mt11 O11
    (traceBOf es11 β11) cand11

def st11 : TraceStep TRel TComp TPrm TA where
  act := PlannedAction.mk TA.a1 []
  es := es11
  β := β11
  O := O11
  O' := O11'
  F := 2
  F' := 5

theorem stepOk11 :
    stepOk TComp.c0 nof TRel.containment TRel.containment TRel.containment TComp.marker mt11 st11 :=
  ⟨cT2_4_sound (by decide)
    ((ofCandidate_eq_some _ _ _ _ _ _ _ _ _ _ _ _ _).mpr
      ⟨(validTab_iff _ _ _ _ _ _ _ _ _ _ _ tab11).mp (by decide), rfl⟩),
    ⟨by decide, by decide⟩, by decide⟩

/-- Positive: the step with `F' = 5` is a nominal one-step trace from frontier
2 that reaches the goal. -/
example : NomTrace TComp.c0 nof TRel.containment TRel.containment TRel.containment
      TComp.marker mt11 O11 2 [st11] ∧
    st11.F' = 5 ∧ ∀ η D, formulaTrue TRel.containment TComp.marker st11.O' η goal11 D :=
  ⟨⟨⟨rfl, rfl, trivial⟩, fun i hi => by
      obtain rfl : i = 0 := by simpa using hi
      exact stepOk11⟩,
    rfl, fun _ _ => (goal11_iff _ _ _).mpr (by decide)⟩

/-- Negative: from frontier 2, a nominal step with `F' <= 3` keeps 4 dead. -/
example (idComp : TComp) (alias_of : TRel → Option TComp) (controls focus cont : TRel)
    (mark : TComp)
    (mt : TRel → RelMeta) (s : TraceStep TRel TComp TPrm TA)
    (hT : NomTrace idComp alias_of controls focus cont mark mt O11 2 [s]) (hF' : s.F' ≤ 3)
    (η : Env TPrm) (D : Finset Entity) :
    ¬ formulaTrue TRel.containment TComp.marker s.O' η goal11 D := by
  rw [goal11_iff]
  intro h4
  obtain ⟨⟨hO, hF, -⟩, hok⟩ := hT
  have hs : stepOk idComp alias_of controls focus cont mark mt s := hok 0 (by simp)
  obtain ⟨⟨⟨-, -, hsub⟩, -, -⟩, -, hB⟩ := hs
  rcases Finset.mem_union.mp (hsub h4) with h | h
  · rw [hO] at h
    exact absurd h (by decide)
  · have hI := hB h
    rw [Issued, Finset.mem_Ico] at hI
    exact absurd (lt_of_lt_of_le hI.2 hF') (by decide)

/-! ## 12. A prefix rename loses a continuation (C-T3.4 obligation)

C-T3.4's implementation obligation with `F = 2`, live `{1}`: the prefix's one
step stores the unallocated identity 2 as an ordinary result. Swapping 2 and
the allocator maximum `M` meets every relabeling condition at the prefix, yet
the original prefix can later Create 2 and resolve the earlier `ResultRef` to
a live input, while in the renamed prefix the reference holds `M`, which no
nominal state has live (`cT3_4_maxIdentity_dead`). -/

/-- The first step: from live `{1}` at frontier `2`, affordance `a1` returns
the unallocated identity `2` as an ordinary result and allocates nothing. -/
def β12a : TPrm → Entity
  | TPrm.res1 => 2
  | _ => 0

def tab12a : Tabulated TRel TComp
    (Uset O11 (traceBOf ([] : List (ResolvedEffect TRel TComp TPrm)) β12a))
    (Vset O11 (traceBOf ([] : List (ResolvedEffect TRel TComp TPrm)) β12a)
      ([] : List (ResolvedEffect TRel TComp TPrm))) :=
  { relTab := fun _ _ => none
    compTab := fun _ _ => false }

def O12 : Observation TRel TComp :=
  projC TComp.c0 nof TRel.containment TRel.containment
    ([] : List (ResolvedEffect TRel TComp TPrm)) mt11 O11
    (traceBOf ([] : List (ResolvedEffect TRel TComp TPrm)) β12a)
    (Tabulated.ofTab _ _ tab12a)

def st12a : TraceStep TRel TComp TPrm TA where
  act := PlannedAction.mk TA.a1 []
  es := []
  β := β12a
  O := O11
  O' := O12
  F := 2
  F' := 2

/-- The continuation: affordance `a2` Creates `res2` bound to `2`. -/
def es12b : List (ResolvedEffect TRel TComp TPrm) := [.create TPrm.res2]

def β12b : TPrm → Entity
  | TPrm.res2 => 2
  | _ => 0

def tab12b : Tabulated TRel TComp (Uset O12 (traceBOf es12b β12b))
    (Vset O12 (traceBOf es12b β12b) es12b) :=
  { relTab := fun _ _ => none
    compTab := fun _ _ => false }

def st12b : TraceStep TRel TComp TPrm TA where
  act := PlannedAction.mk TA.a2 []
  es := es12b
  β := β12b
  O := O12
  O' := projC TComp.c0 nof TRel.containment TRel.containment es12b mt11 O12
    (traceBOf es12b β12b) (Tabulated.ofTab _ _ tab12b)
  F := 2
  F' := 3

/-- The result signatures: `a1` declares `res1`, `a2` declares `res2`. -/
def reg12 : Registry TRel TComp TPrm TA where
  resultSig
    | TA.a1 => [TPrm.res1]
    | TA.a2 => [TPrm.res2]
  effects _ _ _ := []
  modeAdmitted _ := true
  authority _ _ := true
  guards _ _ _ := true
  guardWork _ _ _ := 0

theorem stepOk12a : stepOk TComp.c0 nof TRel.containment TRel.containment TRel.containment
    TComp.marker mt11 st12a :=
  ⟨cT2_4_sound (by decide)
    ((ofCandidate_eq_some _ _ _ _ _ _ _ _ _ _ _ _ _).mpr
      ⟨(validTab_iff _ _ _ _ _ _ _ _ _ _ _ tab12a).mp (by decide), rfl⟩),
    ⟨by decide, by decide⟩, by decide⟩

theorem stepOk12b : stepOk TComp.c0 nof TRel.containment TRel.containment TRel.containment
    TComp.marker mt11 st12b :=
  ⟨cT2_4_sound (by decide)
    ((ofCandidate_eq_some _ _ _ _ _ _ _ _ _ _ _ _ _).mpr
      ⟨(validTab_iff _ _ _ _ _ _ _ _ _ _ _ tab12b).mp (by decide), rfl⟩),
    ⟨by decide, by decide⟩, by decide⟩

/-- The reference to the earlier ordinary result. -/
def ref12 : PlannedAction TA TPrm := PlannedAction.mk TA.a1 [.resultRef 0 TPrm.res1]

/-- The original prefix has a continuation in which its stored value is a live
input: after `st12b` Creates `2`, the earlier `ResultRef` resolves to `2`, and
`2` is live. -/
theorem prefix12_original :
    NomTrace TComp.c0 nof TRel.containment TRel.containment TRel.containment TComp.marker mt11 O11 2
        [st12a, st12b] ∧
      resolveAction ref12 (storeOfSteps reg12 [st12a, st12b] 2) = some [2] ∧
      (2 : Entity) ∈ st12b.O'.live := by
  refine ⟨⟨⟨rfl, rfl, rfl, rfl, trivial⟩, fun i hi => ?_⟩, ?_, by decide⟩
  · match i, hi with
    | 0, _ => exact stepOk12a
    | 1, _ => exact stepOk12b
  · unfold resolveAction resolveArg
    rfl

/-- The swap of `2` and the allocator maximum `M`. -/
def σ12 : Entity ≃ Entity := Equiv.swap 2 maxIdentity

theorem σ12_one : σ12 1 = 1 :=
  Equiv.swap_apply_of_ne_of_ne (by decide) (by rw [maxIdentity]; decide)

theorem σ12_two : σ12 2 = maxIdentity := Equiv.swap_apply_left _ _

/-- The swap meets every relabeling condition at the prefix: it fixes the
actor `1`, the prefix's empty Create set and effects, and its label; it keeps
both prefix states well-formed at frontier `2` and leaves their live reads
unchanged. The renamed prefix is therefore nominal, and its store holds `M`
where the original holds `2`. -/
theorem prefix12_swap :
    σ12 1 = 1 ∧ TraceRelabel σ12 [st12a] ∧ WFTransport σ12 O12 2 ∧
      Observation.map σ12 O11 = O11 ∧ (Observation.map σ12 O12).live = O12.live ∧
      NomTrace TComp.c0 nof TRel.containment TRel.containment TRel.containment TComp.marker mt11
        (Observation.map σ12 O11) 2 ([st12a].map (mapTraceStep σ12)) ∧
      storeOfSteps reg12 ([st12a].map (mapTraceStep σ12)) 1 0 TPrm.res1 =
        some maxIdentity := by
  have hlive : O11.live = {1} := rfl
  have h12 : O12.live = {1} := by decide
  have himg : ∀ S : Finset Entity, S = {1} → S.image σ12 = S := by
    rintro S rfl
    rw [Finset.image_singleton, σ12_one]
  have hwf : ∀ O : Observation TRel TComp, O.live = {1} →
      WFTransport σ12 O 2 ∧ WFTransport σ12.symm (Observation.map σ12 O) 2 := by
    intro O hO
    refine ⟨fun e he => ?_, fun e he => ?_⟩
    · rw [hO, Finset.mem_singleton] at he
      rw [he, σ12_one]
      decide
    · obtain ⟨d, hd, rfl⟩ := Finset.mem_image.mp he
      rw [Equiv.symm_apply_apply]
      rw [hO, Finset.mem_singleton] at hd
      rw [hd]
      decide
  have hrel : TraceRelabel σ12 [st12a] := by
    refine ⟨?_, ?_, ?_, ?_, ?_⟩
    · intro s hs ef hef
      rw [List.mem_singleton] at hs
      subst hs
      exact absurd hef (by simp [st12a])
    · intro s hs b hb
      rw [List.mem_singleton] at hs
      subst hs
      exact absurd hb (by simp [st12a, traceBOf, createVals])
    · intro s hs
      rw [List.mem_singleton] at hs
      subst hs
      rfl
    · intro s hs
      rw [List.mem_singleton] at hs
      subst hs
      exact (hwf O11 hlive).1
    · intro s hs
      rw [List.mem_singleton] at hs
      subst hs
      exact (hwf O11 hlive).2
  have htr : NomTrace TComp.c0 nof TRel.containment TRel.containment TRel.containment
      TComp.marker mt11 O11 2 [st12a] :=
    ⟨⟨rfl, rfl, trivial⟩, fun i hi => by
      obtain rfl : i = 0 := by simpa using hi
      exact stepOk12a⟩
  refine ⟨σ12_one, hrel, (hwf O12 h12).1, ?_, himg _ h12,
    cT3_4_traceLift _ _ _ _ _ _ _ σ12 htr hrel, ?_⟩
  · exact Observation.ext (himg _ hlive) rfl rfl
  · rw [storeOfSteps_map]
    show (storeOfSteps reg12 [st12a] 1 0 TPrm.res1).map σ12 = some maxIdentity
    have : storeOfSteps reg12 [st12a] 1 0 TPrm.res1 = some 2 := by
      unfold storeOfSteps storeOf prefixKeys prefixKeysAux occOf
      rfl
    rw [this, Option.map_some, σ12_two]

/-- The renamed prefix has no continuation in which its stored value is live:
in every extension the earlier `ResultRef` still holds `M`, and in every
nominal continuation `M` is live at no state and no step is applicable with
`M` among its inputs. -/
theorem prefix12_renamed
    (steps : List (TraceStep TRel TComp TPrm TA)) (idComp : TComp)
    (alias_of : TRel → Option TComp) (controls focus cont : TRel) (mark : TComp)
    (mt : TRel → RelMeta)
    (init : Observation TRel TComp) (initF : Entity)
    (htr : NomTrace idComp alias_of controls focus cont mark mt init initF steps) :
    (∀ n, 1 ≤ n → storeOfSteps reg12 ([st12a].map (mapTraceStep σ12) ++ steps) n 0
        TPrm.res1 = some maxIdentity) ∧
      ∀ s ∈ steps, maxIdentity ∉ s.O.live ∧ maxIdentity ∉ s.O'.live ∧
        ∀ (reg : Registry TRel TComp TPrm TA) actor act vs, maxIdentity ∈ vs →
          ¬ applicable reg s.O actor act vs := by
  refine ⟨fun n hn => ?_, cT3_4_maxIdentity_dead htr⟩
  obtain ⟨k, rfl⟩ : ∃ k, n = k + 1 := ⟨n - 1, by omega⟩
  have h := (prefix12_swap).2.2.2.2.2.2
  unfold storeOfSteps at h ⊢
  rw [List.map_cons, List.map_nil, List.cons_append, take_succ_cons,
    List.map_cons, ← List.singleton_append, storeOf_append _ _ (by simp)]
  exact h

/-! ## 13. Every guard carries a refusal reason (C-D1.7)

C-D1.7's affordance has ordered guards with refusal reasons. A schema whose
guard has no reason fails admission; the same schema with one reason per
guard passes. Both cases run the admission decision in the kernel. -/

/-- `Exists(Input(in1), true)`, with no locals. -/
def F13 : Formula TPrm TA TRel TComp where
  locals := []
  atoms := [Atom.existsE (Term.input TPrm.in1) true]

def α13 (reasons : List String) : Schema TRel TComp TPrm TA Unit :=
  { α3 with guards := [F13], guardMasks := [none], guardReasons := reasons }

/-- Positive: one guard, one reason. -/
example : Schema.Admitted (α13 ["in1 is not live"]) := by decide

/-- Negative: one guard, no reason. -/
example : ¬ Schema.Admitted (α13 []) := by decide

/-! ## 14. Registry native admission (C-D1.3, C-D2.8, D4.1)

D4.1 validates the registry's alias admission: no relation forward-component
is `Id`, and distinct relations have distinct forward-components. A relation
aliasing `Id` (`c0`) and two relations sharing `marker` are each rejected; a
single relation aliasing the non-`Id` `marker` is admitted. It also validates
native kind admission: Containment and Controls are registered acyclic kinds
(C-D2.8), so the registry declares each acyclic. Over distinct containment,
Controls, and Focus kinds, leaving either declaration out is rejected; declaring
both, with Focus undeclared, is admitted. -/

/-- `P9` with `in1` declared and the alias map `alias_of`. -/
def P14 (alias_of : TRel → Option TComp) : PlanQuery TRel TComp TPrm TA TA Unit :=
  { P9 {TPrm.in1} with
    native := ⟨TComp.c0, alias_of, TRel.containment, TRel.containment,
      TRel.containment, TComp.marker, mt6⟩ }

/-- Positive: one relation aliasing `marker`, which is not `Id`. -/
example : (P14 fun _ => some TComp.marker).Admitted := by decide

/-- Negative: the relation's forward-component is `Id`. -/
example : ¬ (P14 fun _ => some TComp.c0).Admitted := by decide

/-- The section 3 schema over the vocabulary of section 7. -/
def αF : Schema FRel TComp TPrm TA Unit :=
  { ctx := { inputs := {TPrm.in1}, results := {TPrm.res1}, rels := ∅,
             comps := {TComp.c0, TComp.marker}, U := {0, 1, 2} },
    inputOrder := [TPrm.in1], resultOrder := [TPrm.res1],
    mode := ResolutionMode.deterministic, gate := fun _ _ _ => true,
    guards := [], guardMasks := [], guardReasons := [], effectList := [] }

/-- Controls and Focus share the forward-component `marker`. -/
def sharedAlias : FRel → Option TComp
  | FRel.controls => some TComp.marker
  | FRel.focus => some TComp.marker
  | _ => none

def P14F : PlanQuery FRel TComp TPrm TA TA Unit :=
  { actor := 1
    policy := {ResolutionMode.deterministic}
    schemas := fun _ => αF
    known := fun _ q => if q = TPrm.in1 then {1} else ∅
    H := 1
    X := ∅
    M := maxIdentity
    auth := ()
    native := ⟨TComp.c0, sharedAlias, FRel.controls, FRel.focus,
      FRel.containment, TComp.marker, mt7 Cascade.detach⟩
    goalCtx := { inputs := ∅, results := ∅, rels := ∅, comps := ∅, U := {0, 1, 2} }
    goal := ⟨[], []⟩
    goalInputs := fun _ => 1
    goalMask := none
    weight := fun _ _ => 1
    init := O7
    initF := 4 }

/-- Negative: two relations share one forward-component, though neither
aliases `Id`. -/
example : ¬ P14F.Admitted := by decide

/-- `P14F` with no aliases, declaring acyclic exactly the kinds in `rs`. -/
def P14K (rs : Finset FRel) : PlanQuery FRel TComp TPrm TA TA Unit :=
  { P14F with
    native := ⟨TComp.c0, fun _ => none, FRel.controls, FRel.focus,
      FRel.containment, TComp.marker,
      fun r => { cascade := Cascade.detach, acyclic := decide (r ∈ rs) }⟩ }

/-- Positive: containment and Controls are declared acyclic. -/
example : (P14K {FRel.containment, FRel.controls}).Admitted := by decide

/-- Negative: containment is not declared acyclic; every other admission step
passes. -/
example : ¬ (P14K {FRel.controls}).Admitted := by decide

/-- Negative: Controls is not declared acyclic; every other admission step
passes. -/
example : ¬ (P14K {FRel.containment}).Admitted := by decide

/-! ## 15. Dispatch reads the current authority context (C-D1.7, D5.1)

Planning evaluates the gate at the query's fixed authority context (D4.2);
dispatch evaluates it at the current one, which may differ (D5.1 item 3). The
gate of `αAuth` holds exactly at context `true`. Planning at fixed context
`true` finds `act6` applicable at the root, yet dispatch under current context
`false` blocks it at the gate; planning at fixed context `false` finds it
inapplicable, yet dispatch under current context `true` passes it. -/

/-- The section 3 schema with a gate that reads only the context. -/
def αAuth : Schema TRel TComp TPrm TA Bool :=
  { ctx := α3.ctx, inputOrder := α3.inputOrder, resultOrder := α3.resultOrder,
    mode := α3.mode, gate := fun cur _ _ => cur,
    guards := [], guardMasks := [], guardReasons := [], effectList := [] }

/-- The section 9 query over `αAuth` at the fixed authority context `fixed`. -/
def P15 (fixed : Bool) : PlanQuery TRel TComp TPrm TA TA Bool :=
  { actor := 1
    policy := {ResolutionMode.deterministic}
    schemas := fun _ => αAuth
    known := fun _ q => if q = TPrm.in1 then {1} else ∅
    H := 1
    X := ∅
    M := maxIdentity
    auth := fixed
    native := ⟨TComp.c0, nof, TRel.containment, TRel.containment,
      TRel.containment, TComp.marker, mt6⟩
    goalCtx := { inputs := {TPrm.in1}, results := ∅, rels := ∅, comps := ∅,
                 U := {0, 1, 2} }
    goal := goal9
    goalInputs := fun _ => 1
    goalMask := none
    weight := fun _ _ => 1
    init := O9
    initF := 3 }

private theorem valid15 (fixed : Bool) : (P15 fixed).Valid := by
  cases fixed
  · exact ⟨by decide, coherent_O9, front6⟩
  · exact ⟨by decide, coherent_O9, front6⟩

private theorem cand15 :
    [PlanArgument.known 1] ∈ candidateArgs (fun (_ : TA) (q : TPrm) =>
      if q = TPrm.in1 then ({1} : Finset Entity) else ∅) TA.a1 [TPrm.in1] 1 := by
  unfold candidateArgs
  decide

private theorem scope15 (fixed : Bool) : (P15 fixed).labelScope act6 :=
  ⟨mem_queryScope_acts (Q := (P15 fixed).toQuery) TA.a1 (by simp [P15, αAuth, α3])
      [PlanArgument.known 1] cand15,
    by simp [PlanQuery.reg, registryOf, P15, αAuth, α3]⟩

/-- Dispatch at the root state under current context `cur` passes exactly when
`cur` is `true`, whatever the fixed context. -/
private theorem dispatch15 (fixed cur : Bool) :
    (P15 fixed).dispatch cur ((P15 fixed).validator.st []) act6 =
      if cur then .ok else .blocked .gate := by
  have hres : resolveAction act6 ((P15 fixed).validator.st []).2.2 = some [1] := by
    unfold resolveAction resolveArg
    rfl
  unfold PlanQuery.dispatch
  rw [hres]
  cases cur <;> simp [P15, αAuth, PlanQuery.validator, PlanQuery.curO, lastO, O9,
    PlanQuery.firstFalseGuard]

/-- Negative: the label planning found applicable at fixed context `true` is
blocked at the gate under current context `false`. -/
example : (P15 true).app [] act6 ∧
    (P15 true).dispatch false ((P15 true).validator.st []) act6 = .blocked .gate :=
  ⟨(t5_1 (valid15 true).1 (scope15 true) rfl rfl rfl).mp (dispatch15 true true),
    dispatch15 true false⟩

/-- Positive: the label planning found inapplicable at fixed context `false`
passes dispatch under current context `true`. -/
example : ¬ (P15 false).app [] act6 ∧
    (P15 false).dispatch true ((P15 false).validator.st []) act6 = .ok := by
  refine ⟨fun h => ?_, dispatch15 false true⟩
  have h' : (P15 false).dispatch false ((P15 false).validator.st []) act6 = .ok :=
    (t5_1 (valid15 false).1 (scope15 false) rfl rfl rfl).mpr h
  rw [dispatch15 false false] at h'
  cases h'


/-! ## 16. A guard block reports the first false guard (C-D1.7, D5.1)

D5.1 blocks at item 4 with the index and declared refusal reason of the first
false guard in declaration order. With guards "locked" then "too heavy" both
false, dispatch reports index 0 and "locked", not the later false guard; with
"locked" true and "too heavy" false, it reports index 1 and "too heavy", not
the first guard's reason. -/

/-- `Exists(Input(in1), b)`, with no locals: true at the root exactly when
`b` is, since `in1` resolves to the live identity 1. -/
def F16 (b : Bool) : Formula TPrm TA TRel TComp where
  locals := []
  atoms := [Atom.existsE (Term.input TPrm.in1) b]

/-- The section 3 schema with guards "locked" (`F16 b0`) then "too heavy"
(`F16 b1`). -/
def α16 (b0 b1 : Bool) : Schema TRel TComp TPrm TA Unit :=
  { α3 with guards := [F16 b0, F16 b1], guardMasks := [none, none],
            guardReasons := ["locked", "too heavy"] }

/-- The section 9 query over `α16 b0 b1`. -/
def P16 (b0 b1 : Bool) : PlanQuery TRel TComp TPrm TA TA Unit :=
  { P9 {TPrm.in1} with schemas := fun _ => α16 b0 b1 }

private theorem dispatch16 (b0 b1 : Bool) :
    (P16 b0 b1).dispatch () ((P16 b0 b1).validator.st []) act6 =
      if b0 = false then .blocked (.guard 0 "locked")
      else if b1 = false then .blocked (.guard 1 "too heavy") else .ok := by
  have hres : resolveAction act6 ((P16 b0 b1).validator.st []).2.2 = some [1] := by
    unfold resolveAction resolveArg
    rfl
  unfold PlanQuery.dispatch
  rw [hres]
  cases b0 <;> cases b1 <;> simp [P16, P9, Q6, α16, α3, F16, PlanQuery.validator,
    PlanQuery.curO, lastO, O9, PlanQuery.firstFalseGuard, List.findIdx?_cons, schemaEnv,
    maskDom, evaluate, atomTrue, resolve]

/-- Both guards false: the block names the first, index 0 and "locked". -/
example : (P16 false false).dispatch () ((P16 false false).validator.st []) act6 =
    .blocked (.guard 0 "locked") :=
  dispatch16 false false

/-- First guard true, second false: the block names index 1 and "too heavy". -/
example : (P16 true false).dispatch () ((P16 true false).validator.st []) act6 =
    .blocked (.guard 1 "too heavy") :=
  dispatch16 true false

/-- Both guards true: dispatch passes. -/
example : (P16 true true).dispatch () ((P16 true true).validator.st []) act6 = .ok :=
  dispatch16 true true


/-! ## 17. The goal context declares each parameter once (C-D1.2, C-D1.6, D4.1)

Parameter identifiers are unique across the whole goal context, as in a schema
context. Declaring `in1` as both an input and a result is rejected, though the
goal reads only `Input(in1)`; `P9` with `in1` declared once is admitted. -/

/-- `P9` with `in1` declared as a goal input and a goal result. -/
def P17 : PlanQuery TRel TComp TPrm TA TA Unit :=
  { P9 {TPrm.in1} with
    goalCtx := { (P9 {TPrm.in1}).goalCtx with results := {TPrm.in1} } }

/-- Positive: `in1` is declared once. -/
example : (P9 {TPrm.in1}).Admitted := by decide

/-- Negative: `in1` is declared twice; every other admission step passes. -/
example : ¬ P17.Admitted := by decide

/-! ## 18. Exclusions name valid typed GroundActions (D4.1, C-D3.8)

D4.1 validates each exclusion before goal truth: its input tuple has the
declared input arity of its schema, and its actor and inputs lie in `I`. Its
inputs need not be live. Every affordance of `P9` has the one-input schema
`α3`. -/

/-- `P9` with `in1` declared and the single exclusion `x`. -/
def P18 (x : TA × Entity × List Entity) : PlanQuery TRel TComp TPrm TA TA Unit :=
  { P9 {TPrm.in1} with X := {x} }

/-- Positive: one input, the identity 7, which is not live initially. -/
example : (P18 (TA.a1, 1, [7])).Valid ∧ (7 : Entity) ∉ (P18 (TA.a1, 1, [7])).init.live :=
  ⟨⟨by decide, coherent_O9, front6⟩, by decide⟩

/-- Negative: no input for a schema that declares one. -/
example : ¬ (P18 (TA.a1, 1, [])).Admitted := by decide

/-- Negative: an input outside `I`. -/
example : ¬ (P18 (TA.a1, 1, [maxIdentity + 1])).Admitted := by decide

/-! ## 19. The validator settles the actual handler outcome (D5.2)

The world reports the raw handler outcome and the validator settles it.
`act6` dispatches at the root of `P10 O6`, whose schema `α3` declares the one
result `res1` under a Deterministic resolution, and has a successor there
(section 6), so the step is not stale. A commitment with an empty tuple is an
error, so the run stops at step 0 with no committed state and no key for the
step; the one-entry tuple commits and binds `(0, res1)`. A refusal under the
Deterministic `α3` is an error; the same refusal under a Contested copy of
`α3` stays a refusal. A label with no successor at its witness is stale and
not run. -/

/-- `α3` under a Contested resolution. -/
def α19 : Schema TRel TComp TPrm TA Unit :=
  { α3 with mode := ResolutionMode.contested }

/-- `P10 O6` over `α19`, under a policy admitting Contested. -/
def P19 : PlanQuery TRel TComp TPrm TA TA Unit :=
  { P10 O6 with
    policy := ({ResolutionMode.deterministic, ResolutionMode.contested} : Finset ResolutionMode)
    schemas := fun _ => α19 }

/-- A world whose handler reports `h` at every step and in which nothing else
commits. -/
def w19 (h : Handler (RawCommit TRel TComp) BlockReason PlanErr) :
    World Unit (PlanState TRel TComp TPrm) (PlannedAction TA TPrm) (RawCommit TRel TComp)
      BlockReason PlanErr :=
  ⟨fun _ => (), fun _ _ _ => h, fun _ s => s⟩

private theorem dispatch19 (Q : PlanQuery TRel TComp TPrm TA TA Unit)
    (hQ : Q = P10 O6 ∨ Q = P19) :
    Q.validator.dispatch () (Q.validator.st []) act6 = .ok := by
  rcases hQ with rfl | rfl
  · have hres : resolveAction act6 ((P10 O6).validator.st []).2.2 = some [1] := by
      unfold resolveAction resolveArg
      rfl
    rw [show (P10 O6).validator.dispatch = (P10 O6).dispatch from rfl]
    unfold PlanQuery.dispatch
    rw [hres]
    simp [P10, P9, Q6, α3, PlanQuery.validator, PlanQuery.curO, lastO, O6,
      PlanQuery.firstFalseGuard]
  · have hres : resolveAction act6 (P19.validator.st []).2.2 = some [1] := by
      unfold resolveAction resolveArg
      rfl
    rw [show P19.validator.dispatch = P19.dispatch from rfl]
    unfold PlanQuery.dispatch
    rw [hres]
    simp [P19, P10, P9, Q6, α19, α3, PlanQuery.validator, PlanQuery.curO, lastO, O6,
      PlanQuery.firstFalseGuard]

/-- The section 6 successor choice of `act6` at `O6`, under `P19`'s
Contested registry. -/
def c19 : SuccChoiceT P19.reg (queryScope P19.toQuery) O6 3 :=
  ⟨⟨[], mem_queryScope_schemas (Q := P19.toQuery) TA.a1 (by decide) [1] β6
      (fun v hv => by
        rcases List.mem_singleton.mp hv with rfl
        exact memI 1 (by rw [maxIdentity]; decide))
      rfl
      β6mem⟩,
    ⟨act6, mem_queryScope_acts (Q := P19.toQuery) TA.a1 (by decide)
      [PlanArgument.known 1] cand6in⟩,
    ⟨⟨β6, fun q _ => β6mem q, by funext q; cases q <;> rfl⟩,
     ⟨3, by decide, by decide⟩, tab6⟩⟩

theorem emits19 :
    emits P19.reg (queryScope P19.toQuery) TComp.c0 nof TRel.containment
      TRel.containment TRel.containment TComp.marker mt6 O6 3 (storeOfSteps P19.reg [] 0) c19 :=
  ⟨⟨[1], by unfold resolveAction resolveArg; rfl, rfl,
      ⟨by rw [live_O6]; decide,
        fun v hv => by
          rcases List.mem_singleton.mp hv with rfl
          rw [live_O6]
          decide,
        rfl, rfl⟩, nX6⟩,
   by decide, inputs6,
   by
     show traceBOf ([] : List (ResolvedEffect TRel TComp TPrm)) β6 ⊆ Issued 3 3
     rw [B0]
     simp [Issued],
   validC6⟩

/-- `act6` has a successor at the root of either query. -/
private theorem post19 (Q : PlanQuery TRel TComp TPrm TA TA Unit)
    (hQ : Q = P10 O6 ∨ Q = P19) : ∃ z zs, Q.validator.post [] act6 = z :: zs := by
  have hy : ∃ y, y ∈ Q.postList [] act6 := by
    rcases hQ with rfl | rfl
    · exact ⟨_, (PlanQuery.mem_postList (Q := P10 O6) (mem_queryScope_acts (Q := Q6) TA.a1
        ((Finset.mem_singleton (a := ResolutionMode.deterministic)).mpr rfl)
        [PlanArgument.known 1] cand6in)).mpr ⟨_, ⟨c6, emits6, rfl⟩, rfl, rfl⟩⟩
    · exact ⟨_, (PlanQuery.mem_postList (Q := P19) (mem_queryScope_acts (Q := P19.toQuery)
        TA.a1 (by decide) [PlanArgument.known 1] cand6in)).mpr
        ⟨_, ⟨c19, emits19, rfl⟩, rfl, rfl⟩⟩
  obtain ⟨y, hy⟩ := hy
  cases hp : Q.postList [] act6 with
  | nil => rw [hp] at hy; cases hy
  | cons z zs => exact ⟨z, zs, hp⟩

/-- The one-step run of `act6` from the root of `Q` against a world reporting
`h`: dispatch passes and the step has a successor, so a settlement to an
error or a refusal stops the run at step 0 with that outcome. -/
private theorem run19 (Q : PlanQuery TRel TComp TPrm TA TA Unit)
    (hQ : Q = P10 O6 ∨ Q = P19) (h : Handler (RawCommit TRel TComp) BlockReason PlanErr) :
    (∀ e, Q.settle 0 (Q.validator.st []) act6 h = .error e →
      execute Q.validator (w19 h) 0 (Q.validator.st []) [] [act6] =
        .unsupported 0 (.error e)) ∧
    ∀ r, Q.settle 0 (Q.validator.st []) act6 h = .refused r →
      execute Q.validator (w19 h) 0 (Q.validator.st []) [] [act6] =
        .unsupported 0 (.refused r) := by
  have hd : Q.validator.dispatch ((w19 h).auth 0) (Q.validator.st []) act6 = .ok :=
    dispatch19 Q hQ
  obtain ⟨z, zs, hp⟩ := post19 Q hQ
  refine ⟨fun e hs => ?_, fun r hs => ?_⟩
  · have hs' : Q.validator.settle 0 (Q.validator.st []) act6
        ((w19 h).commit 0 (Q.validator.st []) act6) = .error e := hs
    simp only [execute, hd, hp, hs']
  · have hs' : Q.validator.settle 0 (Q.validator.st []) act6
        ((w19 h).commit 0 (Q.validator.st []) act6) = .refused r := hs
    simp only [execute, hd, hp, hs']

/-- Negative: an empty tuple for the one declared result is an error, and the
run stops at step 0 with no committed state. -/
example : execute (P10 O6).validator (w19 (.committed (O9, 3, []))) 0
    ((P10 O6).validator.st []) [] [act6] = .unsupported 0 (.error .arity) :=
  (run19 _ (.inl rfl) _).1 _ (by simp [PlanQuery.settle, P10, P9, Q6, α3])

/-- Positive: the one-entry tuple commits and binds `(0, res1)` to its entry. -/
example : ∃ s', (P10 O6).settle 0 ((P10 O6).validator.st []) act6
    (.committed (O9, 3, [2])) = .committed s' ∧ s'.2.2 0 TPrm.res1 = some 2 :=
  ⟨(O9, 3, publish ((P10 O6).validator.st []).2.2 0 [TPrm.res1] [2]),
    by simp [PlanQuery.settle, P10, P9, Q6, α3, act6], by simp [publish, tupleVal]⟩

/-- Negative: a Deterministic handler that refuses after dispatch is an
error. -/
example : execute (P10 O6).validator (w19 (.refused .gate)) 0
    ((P10 O6).validator.st []) [] [act6] =
      .unsupported 0 (.error .deterministicRefusal) :=
  (run19 _ (.inl rfl) _).1 _ (by simp [PlanQuery.settle, P10, P9, Q6, α3, act6])

/-- Positive: the same refusal under a Contested resolution stays a
refusal. -/
example : execute P19.validator (w19 (.refused .gate)) 0 (P19.validator.st []) [] [act6] =
    .unsupported 0 (.refused .gate) :=
  (run19 _ (.inr rfl) _).2 _ (by simp [PlanQuery.settle, P19, α19, act6])

/-- Negative: a dispatchable label whose witness has no successor is stale,
and the world's handler outcome is never settled. -/
example {V : Validator Unit (PlanState TRel TComp TPrm) (PNode TRel TComp TPrm TA)
      (PlannedAction TA TPrm) (RawCommit TRel TComp) BlockReason PlanErr}
    {s : PlanState TRel TComp TPrm} {r : PNode TRel TComp TPrm TA}
    (hd : V.dispatch () s act6 = .ok) (hp : V.post r act6 = []) :
    execute V (w19 (.committed (O9, 3, [2]))) 0 s r [act6] = .unsupported 0 .stale := by
  have hd' : V.dispatch ((w19 (.committed (O9, 3, [2]))).auth 0) s act6 = .ok := hd
  simp only [execute, hd', hp]

/-! ## 20. Result bindings range over declared slots (C-D3.9, C-T3.5)

An action whose schema declares no result has one result binding at every
frontier choice, though `TPrm` has four parameters. A nominal witness whose
undeclared binding coordinates are `maxIdentity + 1`, outside `I`, is
represented by its canonical extension, which keeps its label, states,
frontiers, and store. -/

/-- `α3` with no declared result. -/
def α20 : Schema TRel TComp TPrm TA Unit :=
  { α3 with ctx.results := ∅, resultOrder := [] }

example : Schema.Admitted α20 := by decide

/-- Regression: at `F = M` an empty result signature gives one binding, not
one per assignment of the four parameters. -/
example : ((frontiers maxIdentity maxIdentity).flatMap fun _ =>
    betaList (queryScope { Q6 with schemas := fun _ => α20 })
      ((registryOf TRel.containment TComp.marker Q6.actor Q6.auth Q6.policy
        fun _ => α20).resultSig TA.a1)).length = 1 := by decide

private def sc20 : Scope TRel TComp TPrm TA :=
  { queryScope Q6 with resultDom := [1, 2].toFinset }

private theorem sort20 : sc20.resultDom.sort (· ≤ ·) = [1, 2] :=
  (List.toFinset_sort _ (by decide)).mpr (by decide)

/-- One declared slot over two identities gives two bindings, each holding
`canonVal` at every undeclared parameter. -/
example : (betaList sc20 [TPrm.res1]).length = 2 := by
  rw [betaList, sort20]
  decide

example : ∀ β ∈ betaList sc20 [TPrm.res1],
    β TPrm.in1 = canonVal ∧ β TPrm.in2 = canonVal ∧ β TPrm.res2 = canonVal := by
  rw [betaList, sort20]
  decide

/-- A binding of `α3`'s declared result `res1` to 7 whose undeclared
coordinates are `maxIdentity + 1`. -/
def β20 : TPrm → Entity
  | TPrm.res1 => 7
  | _ => maxIdentity + 1

/-- The all-coordinates range premise fails for `β20`. -/
example : β20 TPrm.res2 ∉ identities := by
  simp [β20, identities]

/-- The section 6 step from `O6` at frontier 3 under the binding `β`. -/
def st20 (β : TPrm → Entity) : TraceStep TRel TComp TPrm TA where
  act := act6
  es := []
  β := β
  O := O6
  O' := projC TComp.c0 nof TRel.containment TRel.containment
    ([] : List (ResolvedEffect TRel TComp TPrm)) mt6 O6 ∅ cand6
  F := 3
  F' := 3

/-- The canonical extension of the witness is the step at `β6`. -/
theorem canon20 : canonStep regQ (st20 β20) = st20 β6 := by
  show TraceStep.mk _ _ _ _ _ _ _ = TraceStep.mk _ _ _ _ _ _ _
  congr 1
  funext q
  cases q <;> rfl

private theorem nom20 : NomTrace TComp.c0 nof TRel.containment TRel.containment
    TRel.containment TComp.marker mt6 O6 3 [st20 β20] := by
  refine ⟨⟨rfl, rfl, trivial⟩, fun i hi => ?_⟩
  obtain rfl : i = 0 := by simpa using hi
  have h6 := emits_stepOk (s := st20 β6) (hM_le validQ6) TComp.c0 nof TRel.containment
    TRel.containment TRel.containment TComp.marker mt6 c6 emits6 rfl rfl rfl rfl rfl rfl
  exact nominalCertified_congr (β := β6) (β' := β20)
    (fun q hq => absurd (hq : ResolvedEffect.create q ∈ ([] : List (ResolvedEffect TRel TComp TPrm)))
      List.not_mem_nil) h6

/-- The witness is represented by its canonical extension, through the
query-level completeness theorem, whose result premise reads only `res1`. -/
theorem rep20 : repOk regQ (queryScope Q6) TComp.c0 nof TRel.containment
    TRel.containment TRel.containment TComp.marker mt6 O6 3
    ([st20 β20].map (canonStep regQ)) := by
  have hst : ∀ s ∈ [st20 β20], s = st20 β20 := fun s hs => List.mem_singleton.mp hs
  refine queryTraceComplete validQ6 TComp.c0 nof TRel.containment TRel.containment
    TRel.containment TComp.marker mt6 (by decide) nom20
    (fun s hs => by rw [hst s hs]; decide)
    (fun s hs q hq => ?_)
    (fun s hs => by rw [hst s hs]; show (3 : Entity) ≤ maxIdentity; decide)
    (fun s hs => by rw [hst s hs]; rfl)
    (fun s hs => by rw [hst s hs]; exact cand6in)
    (fun i hi vs hvs => ?_) (fun i hi => ?_)
  · rw [hst s hs] at hq ⊢
    obtain rfl : q = TPrm.res1 := List.mem_singleton.mp hq
    exact memI 7 (by decide)
  · obtain rfl : i = 0 := by simpa using hi
    have h1 : resolveAction act6 (storeOfSteps regQ [st20 β20] 0) = some [1] := by
      unfold resolveAction resolveArg
      rfl
    obtain rfl : [1] = vs := Option.some.inj (h1.symm.trans hvs)
    intro v hv
    rw [List.mem_singleton.mp hv]
    exact memI 1 (by decide)
  · obtain rfl : i = 0 := by simpa using hi
    exact ⟨[1], by unfold resolveAction resolveArg; rfl, rfl, appl6, nX6⟩

/-- The represented trace keeps the witness's store: `(0, res1)` holds 7. -/
example : storeOfSteps regQ ([st20 β20].map (canonStep regQ)) 1 0 TPrm.res1 = some 7 := by
  rw [storeOfSteps_canon]
  show storeOf [occOf α3.resultOrder β20] 0 TPrm.res1 = some 7
  unfold storeOf prefixKeys prefixKeysAux occOf
  rfl

/-! ## 21. Allocation canonicalization needs both premises (C-T3.6)

From live `{1}` at frontier 2, `make` Creates `res1` and `use` destroys the
actor, given one input. In the route `make; use` where `make` allocates the
temporary 2 and gives its result 3, `use` takes 3 and the goal
`Exists(1, false)` holds. A canonical `make` gives its result 2. With a gate
that admits only input 3 (premise 2 false) or a `Known` input 3 (premise 1
false), the route has no canonical route with the same labels. With both
premises met, C-T3.6 maps the non-canonical route to a canonical route of the
same cost. -/

/-- Live `{1}`, with `c0` read as the `Id` component. -/
def O21 : Observation TRel TComp :=
  { live := {1},
    relTarget := fun _ _ => none,
    componentRead := fun c e => decide (c = TComp.c0 ∧ e ∈ ({1} : Finset Entity)) }

def es21a : List (ResolvedEffect TRel TComp TPrm) := [.create TPrm.res1]

def β21 : TPrm → Entity
  | TPrm.res1 => 3
  | _ => 0

def tab21a : Tabulated TRel TComp (Uset O21 (traceBOf es21a β21))
    (Vset O21 (traceBOf es21a β21) es21a) :=
  { relTab := fun _ _ => none
    compTab := fun c v => decide (c = TComp.c0 ∧ v.1 ∈ ({1, 3} : Finset Entity)) }

/-- After `make`: 3 is live. -/
def O21a : Observation TRel TComp :=
  projC TComp.c0 nof TRel.containment TRel.containment es21a mt6 O21
    (traceBOf es21a β21) (Tabulated.ofTab _ _ tab21a)

def es21b : List (ResolvedEffect TRel TComp TPrm) := [.destroy 1]

def tab21b : Tabulated TRel TComp (Uset O21a (traceBOf es21b fun _ => 0))
    (Vset O21a (traceBOf es21b fun _ => 0) es21b) :=
  { relTab := fun _ _ => none
    compTab := fun c v => decide (c = TComp.c0 ∧ v.1 = 3) }

/-- After `use`: the actor 1 is destroyed. -/
def O21b : Observation TRel TComp :=
  projC TComp.c0 nof TRel.containment TRel.containment es21b mt6 O21a
    (traceBOf es21b fun _ => 0) (Tabulated.ofTab _ _ tab21b)

theorem nom21a : NominalCertified TComp.c0 nof TRel.containment TRel.containment
    TRel.containment TComp.marker es21a mt6 O21 (traceBOf es21a β21) β21 O21a 2 4 :=
  ⟨cT2_4_sound (by decide)
    ((ofCandidate_eq_some _ _ _ _ _ _ _ _ _ _ _ _ _).mpr
      ⟨(validTab_iff _ _ _ _ _ _ _ _ _ _ _ tab21a).mp (by decide), rfl⟩),
    ⟨by decide, by decide⟩, by decide⟩

theorem nom21b : NominalCertified TComp.c0 nof TRel.containment TRel.containment
    TRel.containment TComp.marker es21b mt6 O21a (traceBOf es21b fun _ => 0) (fun _ => 0)
    O21b 4 4 :=
  ⟨cT2_4_sound (by decide)
    ((ofCandidate_eq_some _ _ _ _ _ _ _ _ _ _ _ _ _).mpr
      ⟨(validTab_iff _ _ _ _ _ _ _ _ _ _ _ tab21b).mp (by decide), rfl⟩),
    ⟨by decide, by decide⟩, by decide⟩

def αMake : Schema TRel TComp TPrm TA Unit :=
  { ctx := { inputs := ∅, results := {TPrm.res1}, rels := ∅,
             comps := {TComp.c0, TComp.marker}, U := {0, 1, 2, 3} },
    inputOrder := [], resultOrder := [TPrm.res1],
    mode := ResolutionMode.deterministic, gate := fun _ _ _ => true,
    guards := [], guardMasks := [], guardReasons := [],
    effectList := [Effect.create TPrm.res1] }

def αUse (gate : Unit → Entity → List Entity → Bool) : Schema TRel TComp TPrm TA Unit :=
  { ctx := { inputs := {TPrm.in1}, results := ∅, rels := ∅,
             comps := {TComp.c0, TComp.marker}, U := {0, 1, 2, 3} },
    inputOrder := [TPrm.in1], resultOrder := [],
    mode := ResolutionMode.deterministic, gate := gate,
    guards := [], guardMasks := [], guardReasons := [],
    effectList := [Effect.destroy Term.actor] }

def goal21 : Formula TPrm TA TRel TComp := ⟨[], [Atom.existsE (Term.constant 1) false]⟩

/-- `make` (`a1`) Creates `res1`; `use` (`a2`) takes `in1`, whose `Known`
domain is `kn`, passes `gate`, and destroys the actor. -/
def P21 (gate : Unit → Entity → List Entity → Bool) (kn : Finset Entity) :
    PlanQuery TRel TComp TPrm TA TA Unit :=
  { actor := 1
    policy := {ResolutionMode.deterministic}
    schemas := fun a => match a with
      | TA.a1 => αMake
      | TA.a2 => αUse gate
    known := fun a q => if a = TA.a2 ∧ q = TPrm.in1 then kn else ∅
    H := 2
    X := ∅
    M := maxIdentity
    auth := ()
    native := ⟨TComp.c0, nof, TRel.containment, TRel.containment,
      TRel.containment, TComp.marker, mt6⟩
    goalCtx := { inputs := ∅, results := ∅, rels := ∅, comps := ∅, U := {0, 1, 2} }
    goal := goal21
    goalInputs := fun _ => 1
    goalMask := none
    weight := fun _ _ => 1
    init := O21
    initF := 2 }

/-- A gate that admits only the input tuple `[3]`. -/
def gate3 : Unit → Entity → List Entity → Bool := fun _ _ vs => decide (vs = [3])

/-- A gate that admits every input. -/
def gateT : Unit → Entity → List Entity → Bool := fun _ _ _ => true


private def nat21 : Native TRel TComp :=
  ⟨TComp.c0, nof, TRel.containment, TRel.containment, TRel.containment, TComp.marker, mt6⟩

private theorem noReach_O21 {a b : Entity}
    (h : GraphReach (O21.relTarget TRel.containment) a b) : False := by
  induction h with
  | edge h => simp [O21] at h
  | trans _ _ ih _ => exact ih

private theorem coherent_O21 : O21.Coherent nat21 where
  valid :=
    { liveTargets := fun _ _ _ h => by simp [O21] at h
      deadSource := fun _ _ _ => rfl
      deadComponent := fun _ _ h => by simp_all [O21]
      acyclic := fun _ h => noReach_O21 h }
  liveIdentities := by
    intro e he
    have h1 : e = 1 := by simpa [O21] using he
    rw [h1]
    exact memI 1 (by unfold maxIdentity; decide)
  idRead _ := by simp [O21, nat21]
  forwardRead _ _ _ h := by simp [nat21, nof] at h
  acyclic r _ hc := by cases r; exact absurd rfl hc
  focusValid _ _ h := by simp [O21] at h

private theorem front21 : FrontierAt 2 O21 :=
  ⟨by decide, by unfold maxIdentity; decide, fun e he => by
    have h1 : e = 1 := by simpa [O21] using he
    rw [h1]; decide⟩

theorem valid21G : (P21 gate3 ∅).Valid := ⟨by decide, coherent_O21, front21⟩
theorem valid21K : (P21 gateT {3}).Valid := ⟨by decide, coherent_O21, front21⟩
theorem valid21P : (P21 gateT ∅).Valid := ⟨by decide, coherent_O21, front21⟩

def make21 : PlannedAction TA TPrm := PlannedAction.mk TA.a1 []

def use21 (arg : PlanArgument TPrm) : PlannedAction TA TPrm := PlannedAction.mk TA.a2 [arg]

def ref21 : PlanArgument TPrm := .resultRef 0 TPrm.res1

/-- `make` from frontier 2 allocates the temporary 2 and gives `res1` the
identity 3 (`F' = 4`). -/
def st21a : TraceStep TRel TComp TPrm TA := ⟨make21, es21a, β21, O21, O21a, 2, 4⟩

/-- `use arg` destroys the actor and allocates nothing. -/
def st21b (arg : PlanArgument TPrm) : TraceStep TRel TComp TPrm TA :=
  ⟨use21 arg, es21b, fun _ => 0, O21a, O21b, 4, 4⟩

theorem goal21_iff (O : Observation TRel TComp) (η : Env TPrm) (D : Finset Entity) :
    formulaTrue TRel.containment TComp.marker O η goal21 D ↔ 1 ∉ O.live := by
  unfold formulaTrue
  by_cases h1 : (1 : Entity) ∈ O.live
  · simp only [h1, not_true_eq_false, iff_false, not_exists]
    rintro ρ ⟨-, h⟩
    have := h _ (List.mem_singleton_self _)
    simp [atomTrue, resolve, h1] at this
  · simp only [h1, not_false_eq_true, iff_true]
    exact ⟨fun _ => 0, by simp [goal21], by simp [goal21, atomTrue, resolve, h1]⟩

theorem nil_mem_candidateArgs (known : TA → TPrm → Finset Entity) (a : TA) (j : Nat) :
    [] ∈ candidateArgs known a [] j :=
  Finset.mem_image.mpr ⟨fun i => i.elim0, Finset.mem_pi.mpr fun i => i.elim0, rfl⟩

/-- The route `make; use arg` reaches the goal and its first step is not
canonical, when `arg` is a candidate that resolves to 3 in the store holding
3 and the gate admits `[3]`. -/
theorem route21 (gate : Unit → Entity → List Entity → Bool) (kn : Finset Entity)
    (arg : PlanArgument TPrm) (hQ : (P21 gate kn).Valid)
    (harg : [arg] ∈ candidateArgs (P21 gate kn).known TA.a2 [TPrm.in1] 2)
    (hres : resolveAction (use21 arg) (storeOf [⟨[(TPrm.res1, 3)]⟩]) = some [3])
    (hgate : gate () 1 [3] = true) :
    ∃ s, Succ (P21 gate kn).model (P21 gate kn).H [] s ∧
      s.map Prod.fst = [make21, use21 arg] ∧ ∃ t ∈ endOf [] s, ¬ t.Canonical := by
  have htr : NomTrace TComp.c0 nof TRel.containment TRel.containment TRel.containment
      TComp.marker mt6 O21 2 [st21a, st21b arg] :=
    ⟨⟨rfl, rfl, rfl, rfl, trivial⟩, fun i hi => match i, hi with
      | 0, _ => nom21a
      | 1, _ => nom21b⟩
  have hnX : ∀ t, ¬ Excluded (P21 gate kn).X t := fun t h => by
    change t ∈ (∅ : Finset _) at h
    simp at h
  obtain ⟨s, hr, hH, hend, -, hlab⟩ := t4_1_cover hQ (steps := [st21a, st21b arg]) le_rfl htr
    (fun s hs => by
      simp only [List.mem_cons, List.not_mem_nil, or_false] at hs
      rcases hs with rfl | rfl <;> exact Finset.mem_singleton_self _)
    (fun s hs q hq => by
      simp only [List.mem_cons, List.not_mem_nil, or_false] at hs
      rcases hs with rfl | rfl
      · change q ∈ [TPrm.res1] at hq
        rw [List.mem_singleton] at hq
        subst hq
        exact memI 3 (by unfold maxIdentity; decide)
      · change q ∈ ([] : List TPrm) at hq
        simp at hq)
    (fun s hs => by
      simp only [List.mem_cons, List.not_mem_nil, or_false] at hs
      rcases hs with rfl | rfl <;> (show (4 : Entity) ≤ maxIdentity; unfold maxIdentity; decide))
    (fun s hs => by
      simp only [List.mem_cons, List.not_mem_nil, or_false] at hs
      rcases hs with rfl | rfl <;> rfl)
    (fun s hs => by
      simp only [List.mem_cons, List.not_mem_nil, or_false] at hs
      rcases hs with rfl | rfl
      · exact nil_mem_candidateArgs _ _ _
      · exact harg)
    (fun i hi vs h v hv => match i, hi with
      | 0, _ => by
        change resolveAction make21 _ = some vs at h
        obtain rfl : [] = vs := Option.some.inj h
        exact absurd hv List.not_mem_nil
      | 1, _ => by
        change resolveAction (use21 arg) (storeOf [⟨[(TPrm.res1, 3)]⟩]) = some vs at h
        rw [hres] at h
        obtain rfl : [3] = vs := Option.some.inj h
        rw [List.mem_singleton.mp hv]
        exact memI 3 (by unfold maxIdentity; decide))
    (fun i hi => match i, hi with
      | 0, _ => ⟨[], rfl, rfl,
          ⟨show (1 : Entity) ∈ O21.live by decide, fun v hv => absurd hv List.not_mem_nil,
            rfl, rfl⟩, hnX _⟩
      | 1, _ => ⟨[3], hres, rfl,
          ⟨show (1 : Entity) ∈ O21a.live by decide, fun v hv => by
            rw [List.mem_singleton.mp hv]
            show (3 : Entity) ∈ O21a.live
            decide, hgate, rfl⟩, hnX _⟩)
  refine ⟨s, ⟨hr, hH, ?_⟩, hlab, canonStep (P21 gate kn).reg st21a, ?_, fun h => ?_⟩
  · show (P21 gate kn).goalAt (lastO O21 (endOf [] s))
    rw [hend]
    exact (goal21_iff _ _ _).mpr (show (1 : Entity) ∉ O21b.live by decide)
  · rw [hend]
    exact List.mem_cons_self
  · have h1 : 4 = 2 + (createSlots (canonStep (P21 gate kn).reg st21a)).length := h.1
    have h2 : (createSlots (canonStep (P21 gate kn).reg st21a)).length ≤ 1 :=
      (List.dedup_sublist _).length_le
    omega

/-- In a route of `P21 gate kn` labeled `make; use arg` whose steps are
canonical, `make` gives its result 2, so `use` resolves its input in the store
holding 2, keeps it live in `{1, 2}`, and passes the gate. -/
theorem canon21 {gate : Unit → Entity → List Entity → Bool} {kn : Finset Entity}
    {arg : PlanArgument TPrm} (hQ : (P21 gate kn).Valid)
    {s : Trace (PNode TRel TComp TPrm TA) (PlannedAction TA TPrm)}
    (hs : Succ (P21 gate kn).model (P21 gate kn).H [] s)
    (hl : s.map Prod.fst = [make21, use21 arg]) (hc : ∀ t ∈ endOf [] s, t.Canonical) :
    ∃ vs, resolveAction (use21 arg) (storeOf [⟨[(TPrm.res1, 2)]⟩]) = some vs ∧
      (∀ v ∈ vs, v ∈ ({1, 2} : Finset Entity)) ∧ gate () 1 vs = true := by
  obtain ⟨hrep, hlab⟩ := t4_1_route_rep (Q := P21 gate kn) (x := [])
    ⟨trivial, fun i h => absurd h (Nat.not_lt_zero _)⟩ hs.1
  obtain ⟨htr, hsc⟩ := cT3_5_trace_sound (hM_le hQ.1.query) _ _ _ _ _ _ _ hrep
  rw [hl] at hlab
  generalize endOf [] s = steps at htr hsc hlab hc
  rcases steps with _ | ⟨t0, _ | ⟨t1, _ | ⟨t2, rest⟩⟩⟩ <;> simp [labelsOf] at hlab
  obtain ⟨h0, h1⟩ := hlab
  obtain ⟨⟨hO0, hF0, hO1, -, -⟩, hok⟩ := htr
  obtain ⟨⟨⟨-, -, hsub⟩, -, -⟩, -, -⟩ := hok 0 (by simp)
  obtain ⟨vs0, -, hes0, -⟩ := hsc.2.2.2.2.1 0 (by simp)
  have hes : t0.es = [ResolvedEffect.create TPrm.res1] := by
    change t0.es = (P21 gate kn).reg.effects t0.act.affordance t0.β vs0 at hes0
    rw [h0] at hes0
    exact hes0
  have hsl : createSlots t0 = [t0.β TPrm.res1] := by
    unfold createSlots
    rw [hes]
    exact List.dedup_eq_self.mpr (List.nodup_singleton _)
  obtain ⟨-, hcs⟩ := hc t0 List.mem_cons_self
  rw [hsl, hF0] at hcs
  have hβ' : t0.β TPrm.res1 = (P21 gate kn).initF := by simpa using hcs
  have hβ : t0.β TPrm.res1 = 2 := hβ'
  obtain ⟨vs, hres, -, ⟨-, hlv, hauth, -⟩, -⟩ := hsc.2.2.2.2.1 1 (by simp)
  have hstore : storeOfSteps (P21 gate kn).reg [t0, t1] 1 = storeOf [⟨[(TPrm.res1, 2)]⟩] := by
    show storeOf [occOf ((P21 gate kn).reg.resultSig t0.act.affordance) t0.β] = _
    rw [h0, ← hβ]
    rfl
  change resolveAction t1.act (storeOfSteps (P21 gate kn).reg [t0, t1] 1) = some vs at hres
  rw [h1, hstore] at hres
  have hg : (P21 gate kn).reg.authority t1.act.affordance vs = true := hauth
  rw [h1] at hg
  refine ⟨vs, hres, fun v hv => ?_, hg⟩
  have hv' : v ∈ t0.O'.live := hO1 ▸ hlv v hv
  rcases Finset.mem_union.mp (hsub hv') with h | h
  · change v ∈ t0.O.live at h
    rw [hO0] at h
    change v ∈ ({1} : Finset Entity) at h
    simp_all
  · change v ∈ (createVals t0.es t0.β).toFinset at h
    rw [hes] at h
    simp [createVals, hβ] at h
    simp [h]

abbrev P21g : PlanQuery TRel TComp TPrm TA TA Unit := P21 gate3 ∅
abbrev P21k : PlanQuery TRel TComp TPrm TA TA Unit := P21 gateT {3}
abbrev P21p : PlanQuery TRel TComp TPrm TA TA Unit := P21 gateT ∅

/-- Regression (premise 2): the route exists, no canonical route has its
labels, and the gate is not blind. -/
theorem gate21 :
    (∃ s, Succ P21g.model P21g.H [] s ∧ s.map Prod.fst = [make21, use21 ref21]) ∧
      (¬ ∃ s', Succ P21g.model P21g.H [] s' ∧ s'.map Prod.fst = [make21, use21 ref21] ∧
        ∀ t ∈ endOf [] s', t.Canonical) ∧
      ¬ P21g.GateBlind := by
  refine ⟨?_, ?_, fun hG => ?_⟩
  · obtain ⟨s, hs, hl, -⟩ := route21 gate3 ∅ ref21 valid21G
      (by unfold candidateArgs; decide) rfl rfl
    exact ⟨s, hs, hl⟩
  · rintro ⟨s', hs', hl', hc'⟩
    obtain ⟨vs, hres, -, hg⟩ := canon21 valid21G hs' hl' hc'
    have h2 : resolveAction (use21 ref21) (storeOf [⟨[(TPrm.res1, 2)]⟩]) = some [2] := rfl
    rw [h2] at hres
    obtain rfl : [2] = vs := Option.some.inj hres
    exact absurd hg (by decide)
  · have h4 : (4 : Entity) ≤ maxIdentity := by unfold maxIdentity; decide
    have hne : ∀ e : Entity, e < P21g.initF ∨ maxIdentity ≤ e → e ≠ 2 ∧ e ≠ 3 := by
      intro e he
      change e < 2 ∨ maxIdentity ≤ e at he
      simp only [Entity] at *
      omega
    have h := hG (Equiv.swap 2 3) (fun e he => Equiv.swap_apply_of_ne_of_ne
      (hne e he).1 (hne e he).2) TA.a2 (by decide) [2]
    have h1 : Equiv.swap (2 : Entity) 3 1 = 1 := Equiv.swap_apply_of_ne_of_ne (by decide) (by decide)
    have h2 : Equiv.swap (2 : Entity) 3 2 = 3 := Equiv.swap_apply_left _ _
    change gate3 () (Equiv.swap 2 3 1) ([2].map (Equiv.swap 2 3)) = gate3 () 1 [2] at h
    rw [List.map_cons, List.map_nil, h1, h2] at h
    exact absurd h (by decide)

/-- Regression (premise 1): the route through the `Known` input 3 exists, no
canonical route has its labels, and 3 is a named identity at `initF` or
above. -/
theorem known21 :
    (∃ s, Succ P21k.model P21k.H [] s ∧ s.map Prod.fst = [make21, use21 (.known 3)]) ∧
      (¬ ∃ s', Succ P21k.model P21k.H [] s' ∧ s'.map Prod.fst = [make21, use21 (.known 3)] ∧
        ∀ t ∈ endOf [] s', t.Canonical) ∧
      ¬ P21k.NamedBelow := by
  refine ⟨?_, ?_, fun hN => absurd (hN.named 3 (by decide)) (by decide)⟩
  · obtain ⟨s, hs, hl, -⟩ := route21 gateT {3} (.known 3) valid21K
      (by unfold candidateArgs; decide) rfl rfl
    exact ⟨s, hs, hl⟩
  · rintro ⟨s', hs', hl', hc'⟩
    obtain ⟨vs, hres, hlv, -⟩ := canon21 valid21K hs' hl' hc'
    obtain rfl : [3] = vs := Option.some.inj hres
    exact absurd (hlv 3 List.mem_cons_self) (by decide)

theorem named21P : P21p.NamedBelow := P21p.namedBelow_iff.mpr
  ⟨by decide, by decide, fun t ht v hv => by
    change t ∈ [Term.constant 1] at ht
    rw [List.mem_singleton] at ht
    subst ht
    cases hv⟩

/-- Positive: with both premises met, the non-canonical route has a canonical
route with the same labels and cost. -/
theorem pos21 : ∃ s s', Succ P21p.model P21p.H [] s ∧ (∃ t ∈ endOf [] s, ¬ t.Canonical) ∧
    Succ P21p.model P21p.H [] s' ∧ s'.map Prod.fst = s.map Prod.fst ∧
      cost P21p.model [] s' = cost P21p.model [] s ∧ ∀ t ∈ endOf [] s', t.Canonical := by
  obtain ⟨s, hs, -, hnc⟩ := route21 gateT ∅ ref21 valid21P
    (by unfold candidateArgs; decide) rfl rfl
  obtain ⟨s', hs', hl, -, hcost, hc⟩ := cT3_6_canonical valid21P named21P
    (fun _ _ a _ _ => by cases a <;> rfl) hs
  exact ⟨s, s', hs, hnc, hs', hl, hcost, hc⟩

/-! ## 22. The planning entry point decides C-T3.6 premise 1 (D4.9)

D4.9 decides premise 1 after D4.1's validation and runs D4.8 only when it
holds. Section 21's query with the `Known` input 3 at the root frontier is
valid and has a route, but fails premise 1, so D4.9 returns an error before
any goal truth is read; the query without that input runs D4.8. -/

/-- Regression: the valid query whose named identity 3 is at the root
frontier, and which has a successful route, is rejected by the entry point. -/
theorem reduced22 : (P21k.plan runOps).out = .error .namedAboveFrontier :=
  (t4_6_plan_error valid21K _).mpr ⟨known21.2.2, rfl⟩

/-- Positive: the query whose named identities lie below the root frontier
runs D4.8's search through the entry point. -/
theorem reduced22P : (P21p.plan runOps).out = (search runOps P21p.ifaceC P21p.H).out := by
  rw [PlanQuery.plan_out valid21P, ite_eq_left named21P]

/-! ## 23. Labels offer only the node's result references (D4.6, C-D3.3)

Section 21's query with every input admitted and no `Known` input has the
reference window `H = 2`. At the root no step has declared a result, so the
generator offers `use` no input, although `ResultRef(0, res1)` is a window
choice of `use`'s input. After `make`, whose result signature is `[res1]`,
the generator offers `use` exactly `ResultRef(0, res1)`. -/

/-- `use`'s one input position. -/
def pos23 : Fin (P21p.schemas TA.a2).inputOrder.length := ⟨0, by decide⟩

theorem refs23_root : P21p.nodeRefs [] = [] := rfl

theorem refs23_make : P21p.nodeRefs [st21a] = [(0, TPrm.res1)] := rfl

/-- Regression: at the root, the window choice `ResultRef(0, res1)` resolves
through no step, and the generator does not offer it. -/
example : ref21 ∈ argChoiceSet P21p.known TA.a2 (P21p.schemas TA.a2).inputOrder P21p.H pos23 ∧
    ref21 ∉ P21p.argChoice [] TA.a2 pos23 := by
  refine ⟨by simp [argChoiceSet, ref21, P21], fun h => ?_⟩
  have h := (PlanQuery.mem_argChoice.mp h).2 0 TPrm.res1 rfl
  rw [refs23_root] at h
  exact List.not_mem_nil h

/-- Regression: after `make`, the window choices `ResultRef(1, res1)` (no
step 1) and `ResultRef(0, res2)` (not a result of `make`) are not offered. -/
example : PlanArgument.resultRef 1 TPrm.res1 ∉ P21p.argChoice [st21a] TA.a2 pos23 ∧
    PlanArgument.resultRef 0 TPrm.res2 ∉ P21p.argChoice [st21a] TA.a2 pos23 := by
  constructor <;> intro h <;> have h := (PlanQuery.mem_argChoice.mp h).2 _ _ rfl <;>
    rw [refs23_make] at h <;> simp at h

/-- Positive: after `make`, `ResultRef(0, res1)` is offered. -/
example : ref21 ∈ P21p.argChoice [st21a] TA.a2 pos23 := by
  refine PlanQuery.mem_argChoice.mpr ⟨by simp [argChoiceSet, ref21, P21], fun j p h => ?_⟩
  simp only [ref21, PlanArgument.resultRef.injEq] at h
  obtain ⟨rfl, rfl⟩ := h
  rw [refs23_make]
  exact List.mem_singleton_self _

/-! ## 24. A new subject starts empty (C-D2.6)

Section 11's step Creates 4 and has no other effect. A table that gives 4 a
containment target, or the ordinary component `marker`, fails validation,
though either choice meets every other check. The table that leaves 4 empty
validates. -/

def tab24rel : Tabulated TRel TComp (Uset O11 (traceBOf es11 β11))
    (Vset O11 (traceBOf es11 β11) es11) :=
  { relTab := fun _ s => if s.1 = 4 then some ⟨1, by decide⟩ else none
    compTab := fun _ _ => false }

def tab24comp : Tabulated TRel TComp (Uset O11 (traceBOf es11 β11))
    (Vset O11 (traceBOf es11 β11) es11) :=
  { relTab := fun _ _ => none
    compTab := fun c s => decide (c = TComp.marker ∧ s.1 = 4) }

/-- Regression: a containment target at the new subject that no effect sets. -/
example : ¬ validTab TComp.c0 nof TRel.containment TRel.containment TRel.containment
    TComp.marker es11 mt11 O11 (traceBOf es11 β11) β11 (Tabulated.ofTab _ _ tab24rel) := by
  decide

/-- Regression: an ordinary component at the new subject that no effect sets. -/
example : ¬ validTab TComp.c0 nof TRel.containment TRel.containment TRel.containment
    TComp.marker es11 mt11 O11 (traceBOf es11 β11) β11 (Tabulated.ofTab _ _ tab24comp) := by
  decide

/-- Positive: the new subject with no relation target and no component. -/
example : validTab TComp.c0 nof TRel.containment TRel.containment TRel.containment
    TComp.marker es11 mt11 O11 (traceBOf es11 β11) β11 (Tabulated.ofTab _ _ tab11) := by
  decide

end

/-
  Layer 0 trace lemmas: completed nominal traces and the C-T3.4 covariance
  lift, the terminating C-D3.9 successor enumeration, and the C-T3.5 trace
  correspondence through a horizon.

  A disagreement between these definitions and
  `docs/proofs/affordance-planning/03-representation-proof.md` or
  `04-planning-proof.md` is a bug in this file; the specification is
  ground truth.

  The declared result signature of each affordance is registry data
  (C-D1.7); the store extends with the whole accepted result tuple (C-D3.2),
  not only the Create bindings. `B` remains the Create set (C-D2.2).
-/
import L0.Allocation

/-! # Completed traces (03-representation-proof.md Sections 3-4) -/

namespace L0

variable {R C Prm A L : Type} [Fintype R] [Fintype C] [Fintype Prm]
  [DecidableEq R] [DecidableEq C] [DecidableEq Prm]
  {idComp : C} {alias_of : R → Option C} {controls focus : R}
  {mt : R → RelMeta} {p : Entity ≃ Entity}

/-! ## The trace shape

A completed trace is an initial state and a list of certified steps: each
step records its planned label (C-D3.3), the schema effects it resolved
(C-D2.1), the result binding `β` (C-D2.2), the head and successor states, and
the frontiers its certificate connects (C-D3.5). Position is list index; the
frontier and binding of position `i` are the fields of step `i`. -/

structure TraceStep (R C Prm A : Type) where
  act : PlannedAction A Prm
  es : List (ResolvedEffect R C Prm)
  β : Prm → Entity
  O : Observation R C
  O' : Observation R C
  F : Entity
  F' : Entity

/-- Indexing by a bound position (this toolchain's `List.get` takes a `Fin`). -/
def getLt {α : Type} (l : List α) (i : Nat) (h : i < l.length) : α :=
  l.get ⟨i, h⟩

theorem getLt_mem {α : Type} (l : List α) (i : Nat) (h : i < l.length) :
    getLt l i h ∈ l :=
  List.get_mem _ ⟨i, h⟩

theorem take_succ_cons {α : Type} (a : α) (l : List α) (i : Nat) :
    List.take (i + 1) (a :: l) = a :: List.take i l := rfl

theorem get_map {α β : Type} (f : α → β) :
    ∀ (l : List α) (i : Nat) (h : i < (l.map f).length) (h' : i < l.length),
      getLt (l.map f) i h = f (getLt l i h') := by
  intro l
  induction l with
  | nil => intro i h _; exact absurd h (by simp)
  | cons a rest ih =>
      intro i h h'
      cases i with
      | zero => rfl
      | succ i => exact ih _ _ (by simpa using h)

/-- The fixed planning registry of C-D1.7 and C-D3.9. Each affordance has a
typed result signature (its declared Entity result parameters), the resolved
effect list an input tuple produces under a result binding, and a resolution
mode admitted by the query's planning policy. Effects are resolved under the
actor/input/result environment (C-D1.7): effect terms may be `Result(p)`, so
the same action and inputs under different `β` resolve to different effects,
and `β` is an argument. `authority` and `guards` are the fixed authority
context and validated guards C-T3.5 assumes as modeled applicability. -/
structure Registry (R C Prm A : Type) where
  resultSig : A → List Prm
  effects : A → (Prm → Entity) → List Entity → List (ResolvedEffect R C Prm)
  modeAdmitted : A → Bool
  authority : A → List Entity → Bool
  guards : A → Observation R C → List Entity → Bool
  sig_covers : ∀ (a : A) (β : Prm → Entity) (vs : List Entity) (q : Prm),
    .create q ∈ effects a β vs → q ∈ resultSig a

/-- Modeled applicability (C-D3.2, C-T3.5): a live actor, live Entity inputs,
authority, and validated guards at the head state. A stored result resolving
successfully does not prove liveness; that is checked here. -/
def applicable {R C Prm A : Type} (reg : Registry R C Prm A)
    (O : Observation R C) (actor : Entity) (act : PlannedAction A Prm)
    (vs : List Entity) : Prop :=
  actor ∈ O.live ∧ (∀ v ∈ vs, v ∈ O.live) ∧
    reg.authority act.affordance vs = true ∧
    reg.guards act.affordance O vs = true

/-- The Create identities a step introduces (C-D2.2's `B`). -/
def traceBOf {R C Prm : Type} (es : List (ResolvedEffect R C Prm))
    (β : Prm → Entity) : Finset Entity := (createVals es β).toFinset

/-- C-D3.2: the whole accepted result tuple of an occurrence: one slot per
declared result parameter of the affordance, valued by the result binding `β`
(ordinary results included). Exact arity holds by construction. -/
def occOf {Prm : Type} (sig : List Prm) (β : Prm → Entity) : Occurrence Prm :=
  ⟨sig.zip (sig.map β)⟩

/-- A step satisfies the certified nominal relation C-D2.5 with the C-D3.5
certificate. -/
def stepOk {R C Prm A : Type} [Fintype R] [DecidableEq R] [DecidableEq C]
    (idComp : C) (alias_of : R → Option C) (controls focus : R)
    (mt : R → RelMeta) (s : TraceStep R C Prm A) : Prop :=
  NominalCertified idComp alias_of controls focus s.es mt s.O
    (traceBOf s.es s.β) s.β s.O' s.F s.F'

/-- Successor states and frontiers chain: each step's head state and initial
frontier equal the previous step's successor state and final frontier. -/
def chain {R C Prm A : Type} :
    Observation R C → Entity → List (TraceStep R C Prm A) → Prop
  | _, _, [] => True
  | i, f, s :: rest => s.O = i ∧ s.F = f ∧ chain s.O' s.F' rest

/-- A completed nominal trace: a chained list of certified steps. -/
def NomTrace {R C Prm A : Type} [Fintype R] [DecidableEq R] [DecidableEq C]
    (idComp : C) (alias_of : R → Option C) (controls focus : R)
    (mt : R → RelMeta) (init : Observation R C) (initF : Entity)
    (steps : List (TraceStep R C Prm A)) : Prop :=
  chain init initF steps ∧
    ∀ i (h : i < steps.length),
      stepOk idComp alias_of controls focus mt (getLt steps i h)

/-- The binding store after the first `n` steps (C-D3.2). -/
def storeOfSteps {R C Prm A : Type} [DecidableEq Prm]
    (reg : Registry R C Prm A) (steps : List (TraceStep R C Prm A))
    (n : Nat) : Bnd Prm :=
  storeOf ((steps.take n).map fun s =>
    occOf (reg.resultSig s.act.affordance) s.β)

/-! ## C-T3.4: the covariance lift over a completed trace -/

/-- The relabeling acts as the identity on everything the trace names: the
effect-named identities (`N`), each step's Create set (`B`), each step's
frontiers, and each step's planned labels; and it maps every step's head
state to a well-formed state at the step's frontier. -/
def TraceRelabel {R C Prm A : Type} [Fintype R] [DecidableEq R] [DecidableEq C]
    (p : Entity ≃ Entity) (steps : List (TraceStep R C Prm A)) : Prop :=
  (∀ s ∈ steps, FixesEffects p s.es) ∧
    (∀ s ∈ steps, fixes p (traceBOf s.es s.β)) ∧
    (∀ s ∈ steps, p s.F = s.F ∧ p s.F' = s.F') ∧
    (∀ s ∈ steps, mapPlannedAction p s.act = s.act) ∧
    (∀ s ∈ steps, WFTransport p s.O s.F) ∧
    (∀ s ∈ steps, WFTransport p.symm (Observation.map p s.O) s.F)

/-- The relabeling transports a step record. -/
def mapTraceStep {R C Prm A : Type} (p : Entity ≃ Entity)
    (s : TraceStep R C Prm A) : TraceStep R C Prm A :=
  { act := mapPlannedAction p s.act
    es := s.es
    β := p ∘ s.β
    O := Observation.map p s.O
    O' := Observation.map p s.O'
    F := s.F
    F' := s.F' }

theorem map_id_list {α : Type} (f : α → α) (l : List α)
    (h : ∀ x ∈ l, f x = x) : l.map f = l := by
  induction l with
  | nil => rfl
  | cons a rest ih =>
      rw [List.map_cons, h a (List.Mem.head _),
        ih (fun x hx => h x (List.Mem.tail _ hx))]

theorem traceBOf_comp {R C Prm : Type} {es : List (ResolvedEffect R C Prm)}
    {β : Prm → Entity} (p : Entity ≃ Entity) (h : fixes p (traceBOf es β)) :
    traceBOf es (p ∘ β) = traceBOf es β := by
  unfold traceBOf
  rw [createVals_comp, toFinset_map]
  exact image_fix p _ h

/-- C-T3.4 (trace transition component): the covariant transport of a
completed nominal trace is a completed nominal trace with the transported
labels, states, and bindings, at the same frontiers. -/
theorem cT3_4_traceLift {R C Prm A : Type} [Fintype R] [Fintype C]
    [DecidableEq R] [DecidableEq C]
    (idComp : C) (alias_of : R → Option C) (controls focus : R)
    (mt : R → RelMeta) (p : Entity ≃ Entity) {init : Observation R C}
    {steps : List (TraceStep R C Prm A)}
    (tr : NomTrace idComp alias_of controls focus mt init initF steps)
    (h : TraceRelabel p steps) :
    NomTrace idComp alias_of controls focus mt
      (Observation.map p init) initF (steps.map (mapTraceStep p)) := by
  obtain ⟨hchain, hok⟩ := tr
  have hc : ∀ (ss : List (TraceStep R C Prm A)) (i0 : Observation R C)
      (f0 : Entity), chain i0 f0 ss →
        chain (Observation.map p i0) f0 (ss.map (mapTraceStep p)) := by
    intro ss
    induction ss with
    | nil => intro i0 f0 _; simp [chain]
    | cons a rest ih =>
        intro i0 f0 hcs
        obtain ⟨h0, hf, h1⟩ := hcs
        exact ⟨by unfold mapTraceStep; rw [h0], hf, ih a.O' a.F' h1⟩
  refine ⟨hc steps init initF hchain, fun i hi => ?_⟩
  have hi' : i < steps.length := by simpa using hi
  rw [get_map (mapTraceStep p) steps i hi hi']
  have hs : getLt steps i hi' ∈ steps := getLt_mem steps i hi'
  have key := (cT3_4_certified p (h.1 _ hs) (h.2.1 _ hs) (h.2.2.2.2.1 _ hs)
    (h.2.2.2.2.2 _ hs)).mpr (hok i hi')
  show NominalCertified idComp alias_of controls focus (getLt steps i hi').es mt
      (Observation.map p (getLt steps i hi').O)
      (traceBOf (getLt steps i hi').es (p ∘ (getLt steps i hi').β))
      (p ∘ (getLt steps i hi').β) (Observation.map p (getLt steps i hi').O')
      (getLt steps i hi').F (getLt steps i hi').F'
  rw [traceBOf_comp p (h.2.1 _ hs)]
  exact key

/-- C-T3.4 (trace formula component): every participating formula has the
same truth at every trace position, in the transported trace under the fixed
environment as in the original. -/
theorem cT3_4_trace_formulas {η : Env Prm} (hη : Env.fixedBy p η)
    (Fm : Formula Prm L R C) (hconst : Fm.constsFixed p) :
    ∀ S : Observation R C,
      formulaTrue (Observation.map p S) η Fm (Observation.map p S).live ↔
        formulaTrue S η Fm S.live :=
  fun S => cT1_4_canonical p Fm hη hconst

/-! ### Provenance, exclusions, and weights at every position -/

def mapOccurrence {P : Type} (p : Entity ≃ Entity) (o : Occurrence P) :
    Occurrence P :=
  ⟨o.results.map fun ⟨q, v⟩ => (q, p v)⟩

theorem zip_map_snd {α : Type} (p : Entity ≃ Entity) :
    ∀ (l : List α) (v : List Entity),
      (l.zip v).map (fun ⟨a, x⟩ => (a, p x)) = l.zip (v.map (⇑p)) := by
  intro l
  induction l with
  | nil => intro v; rfl
  | cons a rest ih =>
      intro v
      cases v with
      | nil => rfl
      | cons x xs => simp [List.zip_cons_cons, ih xs]

theorem mapOccurrence_occOf {Prm : Type} (p : Entity ≃ Entity)
    (sig : List Prm) (β : Prm → Entity) :
    mapOccurrence p (occOf sig β) = occOf sig (p ∘ β) := by
  unfold occOf mapOccurrence
  rw [zip_map_snd, List.map_map]

theorem trip_map_eq {P : Type} (p : Entity ≃ Entity)
    (l : List (P × Entity)) (i : Nat) :
    (l.map (fun ⟨q, v⟩ => (q, p v))).map (fun ⟨q, v⟩ => (i, q, v)) =
      (l.map fun ⟨q, v⟩ => (i, q, v)).map
        (fun ⟨j, q, v⟩ => (j, q, p v)) := by
  induction l with
  | nil => rfl
  | cons a rest ih =>
      cases a with
      | mk q v => simp [List.map_cons, ih]

theorem prefixKeys_map {P : Type} (p : Entity ≃ Entity) :
    ∀ (occs : List (Occurrence P)) (i),
      prefixKeysAux (occs.map (mapOccurrence p)) i =
        (prefixKeysAux occs i).map fun ⟨j, q, v⟩ => (j, q, p v) := by
  intro occs
  induction occs with
  | nil => intro i; rfl
  | cons o rest ih =>
      intro i
      rw [List.map_cons, prefixKeysAux, prefixKeysAux,
        show (mapOccurrence p o).results =
            o.results.map (fun ⟨q, v⟩ => (q, p v)) from rfl,
        ih, List.map_append, trip_map_eq p o.results i]

theorem find?_map_triples {P : Type} [DecidableEq P] (p : Entity ≃ Entity) :
    ∀ (l : List (Nat × P × Entity)) (i : Nat) (q : P),
      (l.map fun ⟨j, q', v⟩ => (j, q', p v)).find?
          (fun ⟨j, q', _⟩ => j = i && q' = q) =
        (l.find? (fun ⟨j, q', _⟩ => j = i && q' = q)).map
          fun ⟨j, q', v⟩ => (j, q', p v) := by
  intro l
  induction l with
  | nil => intro i q; rfl
  | cons a rest ih =>
      intro i q
      rcases a with ⟨j, q', v⟩
      by_cases hi : j = i
      · by_cases hq : q' = q
        · simp [List.map_cons, hi, hq]
        · simp [List.map_cons, hi, hq, ih]
      · by_cases hq : q' = q
        · simp [List.map_cons, hi, hq, ih]
        · simp [List.map_cons, hi, hq, ih]

theorem storeOf_map' {P : Type} [DecidableEq P] (p : Entity ≃ Entity)
    (occs : List (Occurrence P)) :
    mapBnd p (storeOf occs) = storeOf (occs.map (mapOccurrence p)) := by
  funext i q
  show Option.map (⇑p)
        (((prefixKeys occs).find? fun ⟨j, q', _⟩ => j = i && q' = q).map
          fun (_, _, v) => v) =
      ((prefixKeys (occs.map (mapOccurrence p))).find?
        fun ⟨j, q', _⟩ => j = i && q' = q).map fun (_, _, v) => v
  rw [prefixKeys, prefixKeys, Option.map_map, prefixKeys_map,
    find?_map_triples, Option.map_map]
  rfl

theorem storeOfSteps_map {R C Prm A : Type} [DecidableEq Prm]
    (p : Entity ≃ Entity) (reg : Registry R C Prm A)
    (steps : List (TraceStep R C Prm A)) (n : Nat) :
    storeOfSteps reg (steps.map (mapTraceStep p)) n =
      mapBnd p (storeOfSteps reg steps n) := by
  unfold storeOfSteps
  rw [← List.map_take, storeOf_map', List.map_map, List.map_map]
  refine congrArg storeOf (congrArg (fun f => List.map f (steps.take n)) ?_)
  funext s
  exact (mapOccurrence_occOf p (reg.resultSig s.act.affordance) s.β).symm

/-- C-T3.4 (trace exclusion component): every exclusion decision agrees at
every position. -/
theorem cT3_4_trace_exclusions {R C Prm A : Type} [DecidableEq R] [DecidableEq C]
    {X : Finset (A × Entity × List Entity)}
    (hE : ∀ t ∈ X, ∀ v ∈ t.2.1 :: t.2.2, p v = v) (actor : Entity)
    (s : TraceStep R C Prm A) (vs : List Entity) :
    Excluded X (s.act.affordance, actor, vs.map p) ↔
      Excluded X (s.act.affordance, actor, vs) :=
  excluded_map_iff p hE _ _ _

theorem traceActs_take_map {R C Prm A : Type} (p : Entity ≃ Entity) :
    ∀ (steps : List (TraceStep R C Prm A)) (i : Nat),
      (steps.map fun t => (mapTraceStep p t).act).take i =
        ((steps.map fun t => t.act).take i).map (mapPlannedAction p) := by
  intro steps
  induction steps with
  | nil => intro i; cases i <;> rfl
  | cons a rest ih =>
      intro i
      cases i with
      | zero => rfl
      | succ i =>
          rw [List.map_cons, take_succ_cons, ih i, List.map_cons,
            take_succ_cons, List.map_cons]
          rw [show (mapTraceStep p a).act = mapPlannedAction p a.act from rfl]

theorem traceActs_id {R C Prm A : Type} (p : Entity ≃ Entity) :
    ∀ (steps : List (TraceStep R C Prm A)),
      (∀ s ∈ steps, mapPlannedAction p s.act = s.act) →
        (steps.map fun t => t.act).map (mapPlannedAction p) =
          steps.map fun t => t.act := by
  intro steps
  induction steps with
  | nil => intro _; rfl
  | cons a rest ih =>
      intro h
      rw [List.map_cons, List.map_cons, h a (List.Mem.head _),
        ih (fun s hs => h s (List.Mem.tail _ hs))]

/-- C-T3.4 (trace weight component): every step weight agrees at every
position: the relabeling fixes each planned label, so the C-D3.8 callback
returns the same weight at the transported prefix. -/
theorem cT3_4_trace_weights {R C Prm A : Type} (w : WeightFn A Prm)
    (p : Entity ≃ Entity) {steps : List (TraceStep R C Prm A)}
    (hact : ∀ s ∈ steps, mapPlannedAction p s.act = s.act)
    (i : Nat) (hi : i < steps.length) :
    w ((steps.map fun t => (mapTraceStep p t).act).take i)
      (mapTraceStep p (getLt steps i hi)).act =
      w ((steps.map fun t => t.act).take i) (getLt steps i hi).act := by
  rw [traceActs_take_map p steps i]
  have hp : ((steps.map fun t => t.act).take i).map (mapPlannedAction p) =
      (steps.map fun t => t.act).take i := by
    rw [List.map_take, traceActs_id p steps hact]
  have ha : (mapTraceStep p (getLt steps i hi)).act =
      (getLt steps i hi).act := by
    show mapPlannedAction p (getLt steps i hi).act = (getLt steps i hi).act
    exact hact _ (getLt_mem steps i hi)
  rw [hp, ha]

/-- C-T3.4 (trace provenance component): a missing reference names exactly
the same producer key `(StepId, ParameterId)` in both traces; provenance is
identity-free. -/
theorem cT3_4_trace_provenance {Prm : Type} (p : Entity ≃ Entity)
    (bnd : Bnd Prm) (a : PlanArgument Prm) (i : Nat) (q : Prm) :
    resolveArg (mapBnd p bnd) (mapPlanArgument p a) = .missing i q ↔
      resolveArg bnd a = .missing i q := by
  rw [resolveArg_map]
  cases resolveArg bnd a <;> simp

/-! # The C-D3.9 successor enumeration -/

/-- The finite query-scope data one state enumerates against: the query
actor, the participating schemas (admitted resolution modes), the declared
labels of C-D3.3, the finite identity domain `I` of C-D3.10, the exclusion
query data `E`, and the identity-space bound `M`. -/
structure Scope (R C Prm A : Type) where
  actor : Entity
  schemas : Finset (List (ResolvedEffect R C Prm))
  acts : Finset (PlannedAction A Prm)
  resultDom : Finset Entity
  X : Finset (A × Entity × List Entity)
  M : Entity

/-- The finite result-binding space: all functions into the finite identity
domain (C-D3.10's finite `I`). -/
def βSpace {R C Prm A : Type} (sc : Scope R C Prm A) : Type :=
  { β : Prm → Entity // ∀ q, β q ∈ sc.resultDom }

noncomputable instance βSpace.fintype {R C Prm A : Type} [Fintype Prm]
    (sc : Scope R C Prm A) : Fintype (βSpace sc) := by
  classical
  exact Fintype.ofEquiv (Prm → { e : Entity // e ∈ sc.resultDom })
    ⟨fun g => ⟨fun q => (g q).1, fun q => (g q).2⟩,
      fun f q => ⟨f.1 q, f.2 q⟩,
      fun _ => rfl, fun _ => rfl⟩

/-- The C-D3.9 choice record at one state with frontier `F`: a participating
schema, a declared label, a joint Entity result binding from the finite
domain, a frontier choice in `{F, ..., M}`, and the tabulated structural
candidate over `U` and `V`. Every component is a finite choice (C-D3.10), so
the enumeration terminates by exhaustion of this finite product. -/
def SuccChoiceT {R C Prm A : Type} (sc : Scope R C Prm A)
    (O : Observation R C) (F : Entity) : Type :=
  Σ es : { es // es ∈ sc.schemas },
  Σ _ : { act : PlannedAction A Prm // act ∈ sc.acts },
  Σ β : βSpace sc,
  Σ _ : { F' // F ≤ F' ∧ F' ≤ sc.M },
    Tabulated R C (Uset O (traceBOf es.1 β.1))
      (Vset O (traceBOf es.1 β.1) es.1)

/-- Frontier choices `F ≤ F' ≤ M` form a finite interval. -/
noncomputable instance frontierSel.fintype (F M : Entity) :
    Fintype { F' // F ≤ F' ∧ F' ≤ M } := by
  classical
  exact Fintype.ofEquiv (Finset.Icc F M)
    ⟨fun f => ⟨f.1, Finset.mem_Icc.mp f.2⟩,
      fun f => ⟨f.1, Finset.mem_Icc.mpr f.2⟩,
      fun _ => Subtype.ext rfl, fun _ => Subtype.ext rfl⟩

/-- The C-D3.9 emission test at one state: the chosen label resolves every
input in the binding store to a tuple whose registry effects are exactly the
chosen schema (schema correspondence), modeled applicability holds (live
actor and inputs, authority, validated guards) and the tuple is not excluded,
the resolution mode is admitted, the C-D2.2 binding conditions hold of the
constructed projection at the state's frontier, the Create set lies in the
issued interval of the chosen `F'`, and the tabulated candidate validates. -/
def emits {R C Prm A : Type} [Fintype R] [Fintype C] [DecidableEq R]
    [DecidableEq C]
    (reg : Registry R C Prm A) (sc : Scope R C Prm A) (idComp : C)
    (alias_of : R → Option C) (controls focus : R) (mt : R → RelMeta)
    (O : Observation R C) (F : Entity) (bnd : Bnd Prm)
    (c : SuccChoiceT sc O F) : Prop :=
  let es := c.1.1
  let act := c.2.1.1
  let β := c.2.2.1.1
  let B := traceBOf es β
  let cand := Tabulated.ofTab (Uset O B) (Vset O B es) c.2.2.2.2
  (∃ vs, resolveAction act bnd = some vs ∧
    es = reg.effects act.affordance β vs ∧
    applicable reg O sc.actor act vs ∧
    ¬Excluded sc.X (act.affordance, sc.actor, vs)) ∧
    reg.modeAdmitted c.2.1.1.affordance = true ∧
    NominalBindings es O B β
      (projC idComp alias_of controls focus es mt O B cand) F ∧
    B ⊆ Issued F c.2.2.2.1.1 ∧
    validC idComp alias_of controls focus es mt O B β cand

/-- The successor a choice emits: its schema, label, result binding,
projected state, and next frontier. -/
noncomputable def succEmit {R C Prm A : Type} [Fintype R] [DecidableEq R]
    [DecidableEq C] (sc : Scope R C Prm A)
    (idComp : C) (alias_of : R → Option C) (controls focus : R)
    (mt : R → RelMeta) (O : Observation R C) (F : Entity)
    (c : SuccChoiceT sc O F) :
    List (ResolvedEffect R C Prm) × PlannedAction A Prm × (Prm → Entity) ×
      Observation R C × Entity :=
  (c.1.1, c.2.1.1, c.2.2.1.1,
    projC idComp alias_of controls focus c.1.1 mt O
      (traceBOf c.1.1 c.2.2.1.1)
      (Tabulated.ofTab (Uset O (traceBOf c.1.1 c.2.2.1.1))
        (Vset O (traceBOf c.1.1 c.2.2.1.1) c.1.1) c.2.2.2.2),
    c.2.2.2.1.1)

/-- The enumerated successor set of C-D3.9 at one state, labeled by schema,
planned action, and result binding. -/
def succSetL {R C Prm A : Type} [Fintype R] [Fintype C] [DecidableEq R]
    [DecidableEq C]
    (reg : Registry R C Prm A) (sc : Scope R C Prm A) (idComp : C)
    (alias_of : R → Option C) (controls focus : R) (mt : R → RelMeta)
    (O : Observation R C) (F : Entity) (bnd : Bnd Prm) :
    Set (List (ResolvedEffect R C Prm) × PlannedAction A Prm ×
      (Prm → Entity) × Observation R C × Entity) :=
  { t | ∃ c, emits reg sc idComp alias_of controls focus mt O F bnd c ∧
      succEmit sc idComp alias_of controls focus mt O F c = t }

/-- The enumerated successor set is finite: its range is a finite type. This
is finiteness of the choice space only. It is not the C-D3.9/C-D3.10
effectivity claim: no terminating enumeration procedure is constructed here,
and no correctness bridge to one is proved. -/
theorem succSetL_finite {R C Prm A : Type} [Fintype R] [Fintype C]
    [Fintype Prm] [DecidableEq R] [DecidableEq C]
    (reg : Registry R C Prm A) (sc : Scope R C Prm A) (idComp : C)
    (alias_of : R → Option C) (controls focus : R) (mt : R → RelMeta)
    (O : Observation R C) (F : Entity) (bnd : Bnd Prm) :
    Set.Finite (succSetL reg sc idComp alias_of controls focus mt O F bnd) := by
  classical
  haveI : Finite (SuccChoiceT sc O F) := by
    unfold SuccChoiceT
    exact inferInstance
  refine Set.Finite.subset
    (Set.finite_range (succEmit sc idComp alias_of controls focus mt O F)) ?_
  rintro t ⟨c, _, rfl⟩
  exact ⟨c, rfl⟩

/-- C-T3.5 (soundness, one step): an emitted choice is a certified nominal
successor. -/
theorem emits_stepOk {R C Prm A : Type} [Fintype R] [Fintype C]
    [DecidableEq R] [DecidableEq C] {reg : Registry R C Prm A}
    {sc : Scope R C Prm A}
    (hM : sc.M ≤ maxIdentity)
    (idComp : C) (alias_of : R → Option C) (controls focus : R)
    (mt : R → RelMeta) {O : Observation R C} {F : Entity} {bnd : Bnd Prm}
    (c : SuccChoiceT sc O F) (hem : emits reg sc idComp alias_of controls
      focus mt O F bnd c)
    {s : TraceStep R C Prm A} (hO : s.O = O) (hes : s.es = c.1.1)
    (hβ : s.β = c.2.2.1.1) (hF' : s.F' = c.2.2.2.1.1) (hF : s.F = F)
    (hO' : s.O' = (succEmit sc idComp alias_of controls focus mt O F c).2.2.2.1) :
    stepOk idComp alias_of controls focus mt s := by
  obtain ⟨hres, _, hbind, hB, hvalid⟩ := hem
  show NominalCertified idComp alias_of controls focus s.es mt s.O
    (traceBOf s.es s.β) s.β s.O' s.F s.F'
  rw [hes, hβ, hO, hF, hF', hO']
  have hproj : NominalProjection idComp alias_of controls focus c.1.1 mt O
      (traceBOf c.1.1 c.2.2.1.1) c.2.2.1.1
      (projC idComp alias_of controls focus c.1.1 mt O
        (traceBOf c.1.1 c.2.2.1.1)
        (Tabulated.ofTab (Uset O (traceBOf c.1.1 c.2.2.1.1))
          (Vset O (traceBOf c.1.1 c.2.2.1.1) c.1.1) c.2.2.2.2)) :=
    ⟨Tabulated.ofTab (Uset O (traceBOf c.1.1 c.2.2.1.1))
      (Vset O (traceBOf c.1.1 c.2.2.1.1) c.1.1) c.2.2.2.2,
      (ofCandidate_eq_some idComp alias_of controls focus c.1.1 mt O
        (traceBOf c.1.1 c.2.2.1.1) c.2.2.1.1
        (Tabulated.ofTab (Uset O (traceBOf c.1.1 c.2.2.1.1))
          (Vset O (traceBOf c.1.1 c.2.2.1.1) c.1.1) c.2.2.2.2)
        (projC idComp alias_of controls focus c.1.1 mt O
          (traceBOf c.1.1 c.2.2.1.1)
          (Tabulated.ofTab (Uset O (traceBOf c.1.1 c.2.2.1.1))
            (Vset O (traceBOf c.1.1 c.2.2.1.1) c.1.1) c.2.2.2.2))).mpr
        ⟨hvalid, rfl⟩⟩
  refine ⟨⟨hbind, hproj, hvalid.2.2.2⟩,
    ⟨c.2.2.2.1.2.1, Nat.le_trans c.2.2.2.1.2.2 hM⟩, hB⟩

/-- C-T3.5 (exhaustiveness, one step): a certified nominal step whose schema,
label, and result values lie in the query scope and whose applicability and
exclusion checks pass is emitted. -/
theorem cT3_9_step_complete {R C Prm A : Type} [Fintype R] [Fintype C]
    [DecidableEq R] [DecidableEq C] {reg : Registry R C Prm A}
    {sc : Scope R C Prm A}
    (hM : sc.M ≤ maxIdentity)
    (idComp : C) (alias_of : R → Option C) (controls focus : R)
    (mt : R → RelMeta) {O : Observation R C} {F F' : Entity}
    {es : List (ResolvedEffect R C Prm)} {β : Prm → Entity}
    {bnd : Bnd Prm} {s : TraceStep R C Prm A}
    (hN : NominalCertified idComp alias_of controls focus es mt O
      (traceBOf es β) β s.O' F F')
    (hσ : es ∈ sc.schemas) (hact : s.act ∈ sc.acts)
    (hβ : ∀ q, β q ∈ sc.resultDom) (hFM : F' ≤ sc.M)
    (hes : s.es = es) (hβs : s.β = β) (hF's : s.F' = F')
    (hO : s.O = O) (hFs : s.F = F)
    (hres : ∃ vs, resolveAction s.act bnd = some vs ∧
      s.es = reg.effects s.act.affordance s.β vs ∧
      applicable reg s.O sc.actor s.act vs ∧
      ¬Excluded sc.X (s.act.affordance, sc.actor, vs))
    (hmode : reg.modeAdmitted s.act.affordance = true) :
    ∃ c, emits reg sc idComp alias_of controls focus mt O F bnd c ∧
      (s.es, s.act, s.β, s.O', s.F') =
        succEmit sc idComp alias_of controls focus mt O F c := by
  subst hO hFs hes hβs hF's
  obtain ⟨⟨hbind, hproj, hcl⟩, hcert, hB⟩ := hN
  obtain ⟨cand0, hc0⟩ := hproj
  obtain ⟨hv, hO'e⟩ :=
    (ofCandidate_eq_some idComp alias_of controls focus s.es mt s.O
      (traceBOf s.es s.β) s.β cand0 s.O').mp hc0
  set B := traceBOf s.es s.β with hBdef
  set ct := tabOf s.es s.O B cand0 hv.1 with hct
  have hprojEq : projC idComp alias_of controls focus s.es mt s.O B
      (Tabulated.ofTab (Uset s.O B) (Vset s.O B s.es) ct) =
      projC idComp alias_of controls focus s.es mt s.O B cand0 := by
    refine projC_congr idComp alias_of controls focus s.es mt s.O B
      (Tabulated.ofTab (Uset s.O B) (Vset s.O B s.es) ct) cand0 ?_ ?_
    · exact ofTab_tabOf_relStar s.es s.O B cand0 hv.1
    · exact fun c t ht => ofTab_tabOf_compStar s.es s.O B cand0 hv.1 c t
        (Finset.mem_union_left _
          (liveC_subset mt idComp s.es s.O B cand0 ht))
  have hproj' : projC idComp alias_of controls focus s.es mt s.O B
      (Tabulated.ofTab (Uset s.O B) (Vset s.O B s.es) ct) = s.O' := by
    rw [hprojEq, ← hO'e]
  let cterm : SuccChoiceT sc s.O s.F :=
    ⟨⟨s.es, hσ⟩, ⟨s.act, hact⟩, ⟨s.β, hβ⟩, ⟨s.F', ⟨hcert.1, hFM⟩⟩, ct⟩
  have hE : emits reg sc idComp alias_of controls focus mt s.O s.F bnd
      cterm := by
    unfold emits
    refine ⟨hres, hmode, ?_, hB,
      tabOf_valid controls focus mt s.es s.O B s.β cand0 hv⟩
    · show NominalBindings s.es s.O B s.β
        (projC idComp alias_of controls focus s.es mt s.O B
          (Tabulated.ofTab (Uset s.O B) (Vset s.O B s.es) ct)) s.F
      rw [hproj']
      exact hbind
  refine ⟨cterm, And.intro hE ?_⟩
  · simp only [succEmit, Prod.mk.injEq]
    exact ⟨rfl, rfl, rfl, hproj'.symm, rfl⟩

/-- A represented trace: every position emits its successor from the state
and frontier it chains to, against the trace's own prefix store. -/
def repOk {R C Prm A : Type} [Fintype R] [Fintype C] [DecidableEq R]
    [DecidableEq C] [DecidableEq Prm]
    (reg : Registry R C Prm A) (sc : Scope R C Prm A) (idComp : C)
    (alias_of : R → Option C) (controls focus : R) (mt : R → RelMeta)
    (init : Observation R C) (initF : Entity)
    (steps : List (TraceStep R C Prm A)) : Prop :=
  chain init initF steps ∧
    ∀ i (h : i < steps.length),
      ∃ c, emits reg sc idComp alias_of controls focus mt
        (getLt steps i h).O (getLt steps i h).F
        (storeOfSteps reg steps i) c ∧
        ((getLt steps i h).es, (getLt steps i h).act, (getLt steps i h).β,
          (getLt steps i h).O', (getLt steps i h).F') =
            succEmit sc idComp alias_of controls focus mt
              (getLt steps i h).O (getLt steps i h).F c

/-- C-T3.5 (represented to concrete-value nominal, through any horizon):
every represented trace is a completed nominal trace. Action labels,
observations, frontiers, and result bindings are the trace's own data, and
the C-D3.8 weight reads only the planned labels, so all five are preserved
stepwise by the one-step soundness of `emits_stepOk`. -/
theorem cT3_5_trace_sound {R C Prm A : Type} [Fintype R] [Fintype C]
    [DecidableEq R] [DecidableEq C] [DecidableEq Prm]
    {reg : Registry R C Prm A} {sc : Scope R C Prm A}
    (hM : sc.M ≤ maxIdentity)
    (idComp : C) (alias_of : R → Option C) (controls focus : R)
    (mt : R → RelMeta) {init : Observation R C} {initF : Entity}
    {steps : List (TraceStep R C Prm A)}
    (hr : repOk reg sc idComp alias_of controls focus mt init initF steps) :
    NomTrace idComp alias_of controls focus mt init initF steps := by
  obtain ⟨hchain, hm⟩ := hr
  refine ⟨hchain, fun i hi => ?_⟩
  obtain ⟨c, hem, htup⟩ := hm i hi
  simp only [succEmit, Prod.mk.injEq] at htup
  obtain ⟨h1, h2, h3, h4, h5⟩ := htup
  exact emits_stepOk hM idComp alias_of controls focus mt c hem
    (s := getLt steps i hi) rfl h1 h3 h5 rfl h4

/-- C-T3.5 (concrete-value nominal to represented, through horizon `H`):
every completed nominal trace of length at most `H` whose schemas, labels,
result values, and frontier choices lie in the query scope, whose admitted
resolution modes hold, and whose modeled applicability, schema
correspondence, and exclusion checks pass at every position against the
store of that position's prefix, is represented. Labels, observations,
frontiers, and result bindings are carried by the enumerated tuples
themselves. -/
theorem cT3_5_trace_complete {R C Prm A : Type} [Fintype R] [Fintype C]
    [DecidableEq R] [DecidableEq C] [DecidableEq Prm]
    {reg : Registry R C Prm A} {sc : Scope R C Prm A}
    (hM : sc.M ≤ maxIdentity)
    (idComp : C) (alias_of : R → Option C) (controls focus : R)
    (mt : R → RelMeta) {init : Observation R C} {initF : Entity}
    {steps : List (TraceStep R C Prm A)}
    (H : Nat) (hH : steps.length ≤ H)
    (htr : NomTrace idComp alias_of controls focus mt init initF steps)
    (hσ : ∀ s ∈ steps, s.es ∈ sc.schemas)
    (hact : ∀ s ∈ steps, s.act ∈ sc.acts)
    (hβ : ∀ s ∈ steps, ∀ q, s.β q ∈ sc.resultDom)
    (hFM : ∀ s ∈ steps, s.F' ≤ sc.M)
    (happ : ∀ i (hi : i < steps.length),
        ∃ vs, resolveAction (getLt steps i hi).act
            (storeOfSteps reg steps i) = some vs ∧
          (getLt steps i hi).es =
            reg.effects (getLt steps i hi).act.affordance
              (getLt steps i hi).β vs ∧
          applicable reg (getLt steps i hi).O sc.actor
            (getLt steps i hi).act vs ∧
          ¬Excluded sc.X
            ((getLt steps i hi).act.affordance, sc.actor, vs))
    (hmode : ∀ s ∈ steps, reg.modeAdmitted s.act.affordance = true) :
    repOk reg sc idComp alias_of controls focus mt init initF steps := by
  obtain ⟨hchain, hok⟩ := htr
  refine ⟨hchain, fun i hi => ?_⟩
  exact cT3_9_step_complete hM idComp alias_of controls focus mt (hok i hi)
    (hσ _ (getLt_mem steps i hi)) (hact _ (getLt_mem steps i hi))
    (hβ _ (getLt_mem steps i hi)) (hFM _ (getLt_mem steps i hi))
    rfl rfl rfl rfl rfl (happ i hi)
    (hmode _ (getLt_mem steps i hi))

end L0

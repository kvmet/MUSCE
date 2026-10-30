/-
  Layer 0 trace lemmas: completed nominal traces and the C-T3.4 covariance
  lift, the terminating C-D3.9 successor enumeration, and the C-T3.5 trace
  correspondence.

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

variable {R C Prm A L Au : Type} [Fintype R] [Fintype C] [Fintype Prm]
  [DecidableEq R] [DecidableEq C] [DecidableEq Prm]
  {idComp : C} {alias_of : R → Option C} {controls focus cont : R} {mark : C}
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
and `β` is an argument. `authority` is the gate's verdict on each
affordance and input tuple at the query's fixed authority context and actor
(C-D1.7, D4.2), and `guards` the validated guards, which C-T3.5 assumes as
modeled applicability; `guardWork` is the D4.5 work the guard evaluation
charges. -/
structure Registry (R C Prm A : Type) where
  resultSig : A → List Prm
  effects : A → (Prm → Entity) → List Entity → List (ResolvedEffect R C Prm)
  modeAdmitted : A → Bool
  authority : A → List Entity → Bool
  guards : A → Observation R C → List Entity → Bool
  guardWork : A → Observation R C → List Entity → Nat

/-- Every `Create` a registry's effects name is a declared result (C-D1.7).
Admitted schemas supply it (`registryOf_sigCovers`). -/
def Registry.SigCovers {R C Prm A : Type} (reg : Registry R C Prm A) : Prop :=
  ∀ (a : A) (β : Prm → Entity) (vs : List Entity) (q : Prm),
    .create q ∈ reg.effects a β vs → q ∈ reg.resultSig a

/-- A registry's effects read a result binding only at the declared result
slots (C-D1.7): bindings that agree there resolve the same effects. Admitted
schemas supply it (`registryOf_slotLocal`). -/
def Registry.SlotLocal {R C Prm A : Type} (reg : Registry R C Prm A) : Prop :=
  ∀ (a : A) (β β' : Prm → Entity) (vs : List Entity),
    (∀ q ∈ reg.resultSig a, β q = β' q) → reg.effects a β vs = reg.effects a β' vs

/-- The value C-D3.9 gives every parameter outside a label's declared result
slots. -/
def canonVal : Entity := 0

/-- C-D3.9's canonical extension of a binding on the declared result slots
`sig`: `β` on `sig`, `canonVal` elsewhere. -/
def canonExt {Prm : Type} [DecidableEq Prm] (sig : List Prm) (β : Prm → Entity) :
    Prm → Entity :=
  fun q => if q ∈ sig then β q else canonVal

theorem canonExt_of_mem {Prm : Type} [DecidableEq Prm] {sig : List Prm}
    {β : Prm → Entity} {q : Prm} (hq : q ∈ sig) : canonExt sig β q = β q :=
  ite_eq_left hq

theorem canonExt_canonExt {Prm : Type} [DecidableEq Prm] (sig : List Prm)
    (β : Prm → Entity) : canonExt sig (canonExt sig β) = canonExt sig β := by
  funext q
  by_cases hq : q ∈ sig
  · rw [canonExt_of_mem hq]
  · simp [canonExt, hq]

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

/-- An occurrence reads its binding only at the declared slots. -/
theorem occOf_congr {Prm : Type} {sig : List Prm} {β β' : Prm → Entity}
    (h : ∀ q ∈ sig, β q = β' q) : occOf sig β = occOf sig β' := by
  unfold occOf
  rw [List.map_congr_left h]

/-- A step satisfies the certified nominal relation C-D2.5 with the C-D3.5
certificate. -/
def stepOk {R C Prm A : Type} [Fintype R] [DecidableEq R] [DecidableEq C]
    (idComp : C) (alias_of : R → Option C) (controls focus cont : R) (mark : C)
    (mt : R → RelMeta) (s : TraceStep R C Prm A) : Prop :=
  NominalCertified idComp alias_of controls focus cont mark s.es mt s.O
    (traceBOf s.es s.β) s.β s.O' s.F s.F'

/-- Successor states and frontiers chain: each step's head state and initial
frontier equal the previous step's successor state and final frontier. -/
def chain {R C Prm A : Type} :
    Observation R C → Entity → List (TraceStep R C Prm A) → Prop
  | _, _, [] => True
  | i, f, s :: rest => s.O = i ∧ s.F = f ∧ chain s.O' s.F' rest

/-- A completed nominal trace: a chained list of certified steps. -/
def NomTrace {R C Prm A : Type} [Fintype R] [DecidableEq R] [DecidableEq C]
    (idComp : C) (alias_of : R → Option C) (controls focus cont : R) (mark : C)
    (mt : R → RelMeta) (init : Observation R C) (initF : Entity)
    (steps : List (TraceStep R C Prm A)) : Prop :=
  chain init initF steps ∧
    ∀ i (h : i < steps.length),
      stepOk idComp alias_of controls focus cont mark mt (getLt steps i h)

/-- The binding store after the first `n` steps (C-D3.2). -/
def storeOfSteps {R C Prm A : Type} [DecidableEq Prm]
    (reg : Registry R C Prm A) (steps : List (TraceStep R C Prm A))
    (n : Nat) : Bnd Prm :=
  storeOf ((steps.take n).map fun s =>
    occOf (reg.resultSig s.act.affordance) s.β)

/-- The keys of the binding store after the first `n` steps (C-D3.2): each
declared result slot of each step, in step order and declaration order. -/
def keysOfSteps {R C Prm A : Type} [DecidableEq Prm]
    (reg : Registry R C Prm A) (steps : List (TraceStep R C Prm A))
    (n : Nat) : List (Nat × Prm) :=
  storeKeys ((steps.take n).map fun s =>
    occOf (reg.resultSig s.act.affordance) s.β)

/-- The store after the first `n` steps holds a value at exactly its keys. -/
theorem storeOfSteps_isSome_iff {R C Prm A : Type} [DecidableEq Prm]
    {reg : Registry R C Prm A} {steps : List (TraceStep R C Prm A)} {n i : Nat}
    {p : Prm} :
    (storeOfSteps reg steps n i p).isSome = true ↔ (i, p) ∈ keysOfSteps reg steps n :=
  storeOf_isSome_iff

/-! ## Canonical extension of a trace (C-D3.9)

A trace step's binding is read only at the declared result slots of its
label's affordance: by the store (`occOf_congr`), by the nominal relation and
its certificate (`nominalCertified_congr`, which reads `Create` slots), and,
under `Registry.SlotLocal`, by the schema's effects. Its canonical extension
therefore represents the same trace. -/

/-- A step with its binding canonically extended off the declared result
slots of its label's affordance; every other field is unchanged. -/
def canonStep {R C Prm A : Type} [DecidableEq Prm] (reg : Registry R C Prm A)
    (s : TraceStep R C Prm A) : TraceStep R C Prm A :=
  { s with β := canonExt (reg.resultSig s.act.affordance) s.β }

theorem storeOfSteps_canon {R C Prm A : Type} [DecidableEq Prm]
    (reg : Registry R C Prm A) (steps : List (TraceStep R C Prm A)) (n : Nat) :
    storeOfSteps reg (steps.map (canonStep reg)) n = storeOfSteps reg steps n := by
  unfold storeOfSteps
  rw [← List.map_take, List.map_map]
  refine congrArg storeOf (List.map_congr_left fun s _ => ?_)
  exact occOf_congr fun q hq => canonExt_of_mem hq

theorem chain_canon {R C Prm A : Type} [DecidableEq Prm] (reg : Registry R C Prm A) :
    ∀ (steps : List (TraceStep R C Prm A)) (i : Observation R C) (f : Entity),
      chain i f (steps.map (canonStep reg)) ↔ chain i f steps
  | [], _, _ => Iff.rfl
  | s :: rest, i, f => by
      simp only [List.map_cons, chain]
      rw [chain_canon reg rest]
      rfl

theorem createVals_congr {R C Prm : Type} {es : List (ResolvedEffect R C Prm)}
    {β β' : Prm → Entity} (h : ∀ q ∈ createParams es, β q = β' q) :
    createVals es β = createVals es β' := by
  unfold createVals
  refine List.filterMap_congr fun ef hef => ?_
  cases ef with
  | create p => exact congrArg some (h p hef)
  | _ => rfl

theorem finalClausesC_congr {R C Prm : Type} [Fintype R] [DecidableEq R] [DecidableEq C]
    {idComp : C} {alias_of : R → Option C} {cont : R} {mark : C}
    {es : List (ResolvedEffect R C Prm)} {O' : Observation R C} {β β' : Prm → Entity}
    (h : ∀ q ∈ createParams es, β q = β' q)
    (hc : finalClausesC idComp alias_of cont mark es O' β) :
    finalClausesC idComp alias_of cont mark es O' β' := by
  intro ef hef
  have hcl := hc ef hef
  cases ef with
  | create p =>
      show β' p ∈ O'.live
      rw [← h p hef]
      exact hcl
  | _ => exact hcl

/-- The certified nominal relation reads its binding only at the `Create`
parameters of its effects (C-D2.2, C-D2.3). -/
theorem nominalCertified_congr {R C Prm : Type} [Fintype R] [DecidableEq R] [DecidableEq C]
    {idComp : C} {alias_of : R → Option C} {controls focus cont : R} {mark : C}
    {es : List (ResolvedEffect R C Prm)} {mt : R → RelMeta} {O O' : Observation R C}
    {β β' : Prm → Entity} {F F' : Entity} (h : ∀ q ∈ createParams es, β q = β' q)
    (hN : NominalCertified idComp alias_of controls focus cont mark es mt O
      (traceBOf es β) β O' F F') :
    NominalCertified idComp alias_of controls focus cont mark es mt O
      (traceBOf es β') β' O' F F' := by
  have hcv := createVals_congr h
  have hB : traceBOf es β' = traceBOf es β := by unfold traceBOf; rw [hcv]
  rw [hB]
  obtain ⟨⟨⟨⟨hfront, hfresh, hBeq, hinj⟩, hlive, hsub⟩, ⟨cand, hc⟩, hcl⟩, hcert, hIss⟩ := hN
  obtain ⟨hv, hO'⟩ := (ofCandidate_eq_some idComp alias_of controls focus cont mark es mt O
    (traceBOf es β) β cand O').mp hc
  refine ⟨⟨⟨⟨hfront, hfresh, by rw [hBeq, hcv], hinj.congr fun q hq => h q hq⟩, hlive, hsub⟩,
    ⟨cand, (ofCandidate_eq_some idComp alias_of controls focus cont mark es mt O
      (traceBOf es β) β' cand O').mpr
        ⟨⟨hv.1, hv.2.1, hv.2.2.1, finalClausesC_congr h hv.2.2.2⟩, hO'⟩⟩,
    finalClausesC_congr h hcl⟩, hcert, hIss⟩

/-- A certified step whose `Create` parameters are declared results stays
certified under its canonical extension. -/
theorem stepOk_canon {R C Prm A : Type} [Fintype R] [DecidableEq R] [DecidableEq C]
    [DecidableEq Prm] {idComp : C} {alias_of : R → Option C} {controls focus cont : R}
    {mark : C} {mt : R → RelMeta} (reg : Registry R C Prm A) {s : TraceStep R C Prm A}
    (hcr : ∀ q, ResolvedEffect.create q ∈ s.es → q ∈ reg.resultSig s.act.affordance)
    (h : stepOk idComp alias_of controls focus cont mark mt s) :
    stepOk idComp alias_of controls focus cont mark mt (canonStep reg s) :=
  nominalCertified_congr (fun q hq => (canonExt_of_mem (hcr q hq)).symm) h

/-! ## C-T3.4: the covariance lift over a completed trace -/

/-- The relabeling acts as the identity on everything the trace names: the
effect-named identities (`N`), each step's Create set (`B`), and each step's
planned labels; and it maps every step's head state to a well-formed state at
the step's frontier. The frontier is a counter, not an identity: transport
keeps it fixed (`mapTraceStep`). -/
def TraceRelabel {R C Prm A : Type} [Fintype R] [DecidableEq R] [DecidableEq C]
    (p : Entity ≃ Entity) (steps : List (TraceStep R C Prm A)) : Prop :=
  (∀ s ∈ steps, FixesEffects p s.es) ∧
    (∀ s ∈ steps, fixes p (traceBOf s.es s.β)) ∧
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
    (idComp : C) (alias_of : R → Option C) (controls focus cont : R) (mark : C)
    (mt : R → RelMeta) (p : Entity ≃ Entity) {init : Observation R C}
    {steps : List (TraceStep R C Prm A)}
    (tr : NomTrace idComp alias_of controls focus cont mark mt init initF steps)
    (h : TraceRelabel p steps) :
    NomTrace idComp alias_of controls focus cont mark mt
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
  have key := (cT3_4_certified p (h.1 _ hs) (h.2.1 _ hs) (h.2.2.2.1 _ hs)
    (h.2.2.2.2 _ hs)).mpr (hok i hi')
  show NominalCertified idComp alias_of controls focus cont mark (getLt steps i hi').es mt
      (Observation.map p (getLt steps i hi').O)
      (traceBOf (getLt steps i hi').es (p ∘ (getLt steps i hi').β))
      (p ∘ (getLt steps i hi').β) (Observation.map p (getLt steps i hi').O')
      (getLt steps i hi').F (getLt steps i hi').F'
  rw [traceBOf_comp p (h.2.1 _ hs)]
  exact key

/-- C-T3.4 (trace formula component): every participating formula has the
same truth at every trace position, in the transported trace under the fixed
environment as in the original. -/
theorem cT3_4_trace_formulas {η : Env Prm} (Fm : Formula Prm L R C)
    (hfree : Fm.freeFixed p η) :
    ∀ S : Observation R C,
      formulaTrue cont mark (Observation.map p S) η Fm (Observation.map p S).live ↔
        formulaTrue cont mark S η Fm S.live :=
  fun S => cT1_4_canonical p Fm hfree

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

/-- C-T3.4 (trace resolution component): at every position, the transported
label resolved in the transported prefix store gives the transported tuple,
and fails exactly when the original fails. -/
theorem cT3_4_trace_resolution {R C Prm A : Type} [DecidableEq Prm]
    (reg : Registry R C Prm A) (p : Entity ≃ Entity)
    (steps : List (TraceStep R C Prm A)) (i : Nat) (hi : i < steps.length)
    (hi' : i < (steps.map (mapTraceStep p)).length) :
    resolveAction (getLt (steps.map (mapTraceStep p)) i hi').act
        (storeOfSteps reg (steps.map (mapTraceStep p)) i) =
      (resolveAction (getLt steps i hi).act (storeOfSteps reg steps i)).map
        (List.map p) := by
  rw [get_map (mapTraceStep p) steps i hi' hi, storeOfSteps_map]
  exact resolveAction_map p _ _

/-- C-T3.4 (trace exclusion component): at every position where the original
label resolves in its prefix store to `vs`, the transported label resolves in
the transported store to `vs.map p`, and the exclusion decision on the
transported resolution agrees with the original. -/
theorem cT3_4_trace_exclusions {R C Prm A : Type} [DecidableEq Prm]
    {X : Finset (A × Entity × List Entity)}
    (hE : ∀ t ∈ X, ∀ v ∈ t.2.1 :: t.2.2, p v = v)
    (reg : Registry R C Prm A) (actor : Entity)
    (steps : List (TraceStep R C Prm A)) (i : Nat) (hi : i < steps.length)
    (hi' : i < (steps.map (mapTraceStep p)).length) {vs : List Entity}
    (hvs : resolveAction (getLt steps i hi).act (storeOfSteps reg steps i) =
      some vs) :
    resolveAction (getLt (steps.map (mapTraceStep p)) i hi').act
        (storeOfSteps reg (steps.map (mapTraceStep p)) i) = some (vs.map p) ∧
      (Excluded X ((getLt (steps.map (mapTraceStep p)) i hi').act.affordance,
          actor, vs.map p) ↔
        Excluded X ((getLt steps i hi).act.affordance, actor, vs)) := by
  refine ⟨by rw [cT3_4_trace_resolution reg p steps i hi hi', hvs]; rfl, ?_⟩
  rw [get_map (mapTraceStep p) steps i hi' hi]
  exact excluded_map_iff p hE _ _ _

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

section Merge

/-! ### C-T3.4 merge necessity (C-D3.7 quotient conditions)

Merges have no definition in the specification and their sufficiency is open,
so no merge participates in any theorem above. These are the necessity
counterexamples of C-T3.4's floor paragraph, stated as formula truth before
and after one pair is merged. -/

variable {R C P : Type} {cont : R} {mark : C}

/-- The map of a merge of `x` onto `y`: `x` goes to `y`, every other identity
stays. It is not injective when `x ≠ y`. -/
def mergeMap (x y e : Entity) : Entity := if e = x then y else e

/-- The merged observation of C-D3.7's quotient for one pair: the live set is
the image under `mergeMap x y`, the survivor `y` keeps its own reads with
targets moved by the map, and `x` reads nothing. -/
def Observation.merge (x y : Entity) (O : Observation R C) : Observation R C where
  live := O.live.image (mergeMap x y)
  relTarget r j := if j = x then none else (O.relTarget r j).map (mergeMap x y)
  componentRead c j := if j = x then false else O.componentRead c j

/-- The `Distinct`-chain formula of demand `W`: `W` locals, pairwise
`Distinct`. -/
def distinctChain (W : Nat) : Formula P (Fin W) R C where
  locals := List.finRange W
  atoms := (List.finRange W).flatMap fun i => (List.finRange W).filterMap fun j =>
    if i = j then none else some (.distinct (.local i) (.local j))

theorem mem_distinctChain_atoms {W : Nat} {a : Atom P (Fin W) R C} :
    a ∈ (distinctChain W : Formula P (Fin W) R C).atoms ↔
      ∃ i j, i ≠ j ∧ a = .distinct (.local i) (.local j) := by
  simp only [distinctChain, List.mem_flatMap, List.mem_finRange, true_and,
    List.mem_filterMap]
  constructor
  · rintro ⟨i, j, h⟩
    by_cases hij : i = j
    · simp [hij] at h
    · simp only [hij, ↓reduceIte, Option.some.injEq] at h
      exact ⟨i, j, hij, h.symm⟩
  · rintro ⟨i, j, hij, rfl⟩
    exact ⟨i, j, by simp [hij]⟩

/-- The chain of demand `W` holds over a domain exactly when the domain has at
least `W` members, whatever the observation and bindings. -/
theorem distinctChain_iff (O : Observation R C) (η : Env P) (W : Nat)
    (D : Finset Entity) :
    formulaTrue cont mark O η (distinctChain W) D ↔ W ≤ D.card := by
  constructor
  · rintro ⟨ρ, hD, ha⟩
    have hinj : Set.InjOn ρ (Finset.univ : Finset (Fin W)) := by
      intro i _ j _ hij
      by_contra hne
      have := ha _ (mem_distinctChain_atoms.mpr ⟨i, j, hne, rfl⟩)
      exact this hij
    have := Finset.card_le_card_of_injOn ρ
      (fun i _ => hD i (List.mem_finRange i)) hinj
    simpa using this
  · intro hW
    obtain ⟨s, hs, hcard⟩ := Finset.exists_subset_card_eq hW
    let e := (s.equivFinOfCardEq hcard).symm
    refine ⟨fun i => (e i).1, fun i _ => hs (e i).2, fun a ha => ?_⟩
    obtain ⟨i, j, hij, rfl⟩ := mem_distinctChain_atoms.mp ha
    intro h
    exact hij (e.injective (Subtype.ext h))


/-- C-D3.7 condition 3 (necessity of the floor): for every demand `W`, a merge
that leaves a domain fewer than `W` witnesses refutes the chain of demand `W`
that held over a domain of at least `W`. -/
theorem cD3_7_floor (O O' : Observation R C) (η : Env P) (W : Nat)
    {D D' : Finset Entity} (hD : W ≤ D.card) (hD' : D'.card < W) :
    formulaTrue cont mark O η (distinctChain W) D ∧
      ¬ formulaTrue cont mark O' η (distinctChain W) D' :=
  ⟨(distinctChain_iff O η W D).mpr hD,
    fun h => absurd ((distinctChain_iff O' η W D').mp h) (by omega)⟩

/-- C-D3.7 condition 3: the floor bounds demand across formula sets, not per
query; three locals over one live witness hold, because locals may alias. -/
theorem cD3_7_locals_alias (O : Observation R C) (η : Env P) (e : Entity) :
    formulaTrue cont mark O η (⟨[0, 1, 2], []⟩ : Formula P (Fin 3) R C) {e} :=
  ⟨fun _ => e, fun _ _ => Finset.mem_singleton_self e, fun _ h => absurd h (by simp)⟩

/-- Twins `a` and `b`: the only live identities, with no relation target and
no component, so no read distinguishes them. -/
def twins (a b : Entity) : Observation Unit Unit where
  live := {a, b}
  relTarget _ _ := none
  componentRead _ _ := false

theorem mergeMap_pair {x y : Entity} : ({x, y} : Finset Entity).image (mergeMap x y) = {y} := by
  ext e
  simp only [Finset.mem_image, Finset.mem_insert, Finset.mem_singleton, mergeMap]
  constructor
  · rintro ⟨d, hd | hd, rfl⟩ <;> by_cases h : d = x <;> simp_all
  · rintro rfl
    exact ⟨x, Or.inl rfl, by simp⟩

/-- C-T3.4 floor paragraph: over the canonical domain `{a, b}` of the twins,
`exists x, y . Distinct(x, y)` holds, and merging `a` onto `b` leaves one live
witness, where it fails. -/
theorem cT3_4_floor_twins {a b : Entity} (hab : a ≠ b) (η : Env P) :
    (∀ r, (twins a b).relTarget r a = (twins a b).relTarget r b) ∧
      (∀ c, (twins a b).componentRead c a = (twins a b).componentRead c b) ∧
      formulaTrue () () (twins a b) η (distinctChain 2) (twins a b).live ∧
      ¬ formulaTrue () () ((twins a b).merge a b) η (distinctChain 2)
        ((twins a b).merge a b).live := by
  have h1 : (twins a b).live.card = 2 := Finset.card_pair hab
  have h2 : ((twins a b).merge a b).live.card = 1 := by
    show (({a, b} : Finset Entity).image (mergeMap a b)).card = 1
    rw [mergeMap_pair, Finset.card_singleton]
  obtain ⟨ht, hf⟩ := cD3_7_floor (twins a b) ((twins a b).merge a b) η 2
    (D := (twins a b).live) (D' := ((twins a b).merge a b).live) (by omega) (by omega)
  exact ⟨fun _ => rfl, fun _ => rfl, ht, hf⟩

/-- `exists x . Distinct(x, n)` for a named identity `n`. -/
def namedDistinct (n : Entity) : Formula P Unit R C :=
  ⟨[()], [.distinct (.local ()) (.constant n)]⟩

/-- C-T3.4 floor paragraph (merge onto named): with live `{n, a}`, merging the
anonymous `a` onto the named `n` fixes `n` (condition 1) and keeps the floor
`min(|D|, W)` with `W = 1` (condition 3), yet `exists x . Distinct(x, n)`
flips. -/
theorem cT3_4_merge_onto_named (O : Observation R C) {n a : Entity} (hna : a ≠ n)
    (hlive : O.live = {n, a}) (η : Env P) :
    mergeMap a n n = n ∧
      min O.live.card (namedDistinct n : Formula P Unit R C).locals.length ≤
        (O.merge a n).live.card ∧
      formulaTrue cont mark O η (namedDistinct n) O.live ∧
      ¬ formulaTrue cont mark (O.merge a n) η (namedDistinct n) (O.merge a n).live := by
  have hm : (O.merge a n).live = {n} := by
    show O.live.image (mergeMap a n) = {n}
    rw [hlive, Finset.pair_comm, mergeMap_pair]
  refine ⟨by simp [mergeMap, hna.symm], ?_, ?_, ?_⟩
  · rw [hm]
    simp [namedDistinct]
  · refine ⟨fun _ => a, fun _ _ => by rw [hlive]; simp, fun x hx => ?_⟩
    simp only [namedDistinct, List.mem_singleton] at hx
    subst hx
    exact hna
  · rintro ⟨ρ, hD, ha⟩
    have hρ : ρ () = n := by
      have := hD () (List.mem_singleton_self _)
      rwa [hm, Finset.mem_singleton] at this
    exact ha _ (List.mem_singleton_self _) hρ

/-- Two readers `u` and `v` reading two distinct targets through `r`:
`exists x, y . R_r(u) = x and R_r(v) = y and Distinct(x, y)`. -/
def readPair (u v : Entity) (r : R) : Formula P (Fin 2) R C :=
  ⟨[0, 1], [.relIs (.constant u) r (.local 0), .relIs (.constant v) r (.local 1),
    .distinct (.local 0) (.local 1)]⟩

/-- C-T3.4 floor paragraph (read disagreement): merging `x` onto `y` when `u`
reads `x` and `v` reads `y` fixes both readers, yet leaves the two locals no
pair of distinct read targets. -/
theorem cT3_4_merge_read_disagreement (O : Observation R C) {u v x y : Entity}
    {r : R} (hxy : x ≠ y) (hux : u ≠ x) (hvx : v ≠ x) (hx : x ∈ O.live)
    (hy : y ∈ O.live) (hu : O.relTarget r u = some x) (hv : O.relTarget r v = some y)
    (η : Env P) :
    mergeMap x y u = u ∧ mergeMap x y v = v ∧
      formulaTrue cont mark O η (readPair u v r) O.live ∧
      ¬ formulaTrue cont mark (O.merge x y) η (readPair u v r) (O.merge x y).live := by
  refine ⟨by simp [mergeMap, hux], by simp [mergeMap, hvx], ?_, ?_⟩
  · refine ⟨![x, y], fun i _ => by fin_cases i <;> simpa, fun a ha => ?_⟩
    simp only [readPair, List.mem_cons, List.not_mem_nil, or_false] at ha
    rcases ha with rfl | rfl | rfl
    · simpa [atomTrue, resolve] using hu
    · simpa [atomTrue, resolve] using hv
    · simpa [atomTrue, resolve] using hxy
  · rintro ⟨ρ, -, ha⟩
    have h0 := ha (.relIs (.constant u) r (.local 0)) (by simp [readPair])
    have h1 := ha (.relIs (.constant v) r (.local 1)) (by simp [readPair])
    have h2 := ha (.distinct (.local 0) (.local 1)) (by simp [readPair])
    simp only [atomTrue, resolve, Observation.merge, hux, hvx, ↓reduceIte, hu, hv,
      Option.map_some, mergeMap, hxy.symm, Option.some.injEq] at h0 h1 h2
    exact h2 (h0.symm.trans h1)

/-- The C-T3.4 read-disagreement instance: live `{0, 1, 2, 3}`, `0` reads `1`
and `3` reads `2`. Merging `1` onto `2` fixes the readers and keeps three live
witnesses, above the floor `min(4, 2)`. -/
def readObs : Observation Unit Unit where
  live := {0, 1, 2, 3}
  relTarget _ e := if e = 0 then some 1 else if e = 3 then some 2 else none
  componentRead _ _ := false

theorem cT3_4_read_disagreement_instance (η : Env P) :
    min readObs.live.card (readPair 0 3 () : Formula P (Fin 2) Unit Unit).locals.length ≤
        (readObs.merge 1 2).live.card ∧
      formulaTrue () () readObs η (readPair 0 3 ()) readObs.live ∧
      ¬ formulaTrue () () (readObs.merge 1 2) η (readPair 0 3 ()) (readObs.merge 1 2).live := by
  obtain ⟨-, -, h1, h2⟩ := cT3_4_merge_read_disagreement readObs (u := 0) (v := 3)
    (x := 1) (y := 2) (r := ()) (by decide) (by decide) (by decide) (by decide)
    (by decide) rfl rfl η
  have hl : readObs.live.card = 4 := by decide
  have hc : (readObs.merge 1 2).live.card = 3 := by decide
  refine ⟨?_, h1, h2⟩
  rw [hl, hc]
  show min 4 2 ≤ 3
  decide

end Merge

/-! ### C-T3.4 implementation obligation: `M` is never live -/

section PrefixObligation

/-- C-D3.4: a certified step leaves its successor in frontier form at `F'`:
every final live identity was live below `F` or lies in the issued interval
below `F'`. -/
theorem nominalCertified_frontierAt {R C Prm : Type} [Fintype R] [DecidableEq R]
    [DecidableEq C] {idComp : C} {alias_of : R → Option C}
    {controls focus cont : R} {mark : C} {es : List (ResolvedEffect R C Prm)} {mt : R → RelMeta}
    {O O' : Observation R C} {B : Finset Entity} {β : Prm → Entity} {F F' : Entity}
    (hN : NominalCertified idComp alias_of controls focus cont mark es mt O B β O' F F') :
    FrontierAt F' O' := by
  obtain ⟨⟨⟨⟨hfront, -, -, -⟩, -, hsub⟩, -, -⟩, hc, hB⟩ := hN
  refine ⟨Nat.le_trans hfront.1 hc.1, hc.2, fun e he => ?_⟩
  rcases Finset.mem_union.mp (hsub he) with h | h
  · exact Nat.lt_of_lt_of_le (hfront.2.2 e h) hc.1
  · exact (Finset.mem_Ico.mp (hB h)).2

/-- C-T3.4 obligation (general half): a state in C-D3.4's frontier form never
has the allocator maximum `M` live. -/
theorem maxIdentity_not_live {R C : Type} {O : Observation R C} {F : Entity}
    (hF : FrontierAt F O) : maxIdentity ∉ O.live :=
  fun h => absurd (hF.2.2 _ h) (Nat.not_lt.mpr hF.2.1)

/-- C-T3.4 obligation (general half): at every state of a completed nominal
trace, head and successor alike, `M` is not live, so no step is modeled
applicable with `M` among its resolved inputs. A stored value `M` is never a
live input. -/
theorem cT3_4_maxIdentity_dead {R C Prm A : Type} [Fintype R] [DecidableEq R]
    [DecidableEq C] {idComp : C} {alias_of : R → Option C}
    {controls focus cont : R} {mark : C} {mt : R → RelMeta} {init : Observation R C}
    {initF : Entity} {steps : List (TraceStep R C Prm A)}
    (htr : NomTrace idComp alias_of controls focus cont mark mt init initF steps) :
    ∀ s ∈ steps, maxIdentity ∉ s.O.live ∧ maxIdentity ∉ s.O'.live ∧
      ∀ (reg : Registry R C Prm A) actor act vs, maxIdentity ∈ vs →
        ¬ applicable reg s.O actor act vs := by
  intro s hs
  obtain ⟨⟨i, hi⟩, hget⟩ := List.mem_iff_get.mp hs
  obtain rfl : getLt steps i hi = s := hget
  have hok := htr.2 i hi
  have hF : FrontierAt (getLt steps i hi).F (getLt steps i hi).O := hok.1.1.1.1
  exact ⟨maxIdentity_not_live hF, maxIdentity_not_live (nominalCertified_frontierAt hok),
    fun _ _ _ _ hv happ => maxIdentity_not_live hF (happ.2.1 _ hv)⟩

end PrefixObligation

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

/-- A C-D3.9 joint result binding for the declared result slots `sig`: each
declared slot takes a value in the finite result domain (C-D3.10's `I`), and
the binding is its own canonical extension, so every other parameter holds
`canonVal`. An empty `sig` admits exactly one binding. -/
def SlotBinding {R C Prm A : Type} [DecidableEq Prm] (sc : Scope R C Prm A)
    (sig : List Prm) (β : Prm → Entity) : Prop :=
  (∀ q ∈ sig, β q ∈ sc.resultDom) ∧ canonExt sig β = β

/-- The finite result-binding space of the declared result slots `sig`. -/
def βSpace {R C Prm A : Type} [DecidableEq Prm] (sc : Scope R C Prm A)
    (sig : List Prm) : Type :=
  { β : Prm → Entity // SlotBinding sc sig β }

/-- A binding of `βSpace` is determined by its values on the declared slots. -/
instance βSpace.finite {R C Prm A : Type} [Fintype Prm] [DecidableEq Prm]
    (sc : Scope R C Prm A) (sig : List Prm) : Finite (βSpace sc sig) := by
  refine Finite.of_injective (fun b : βSpace sc sig => fun q : { q // q ∈ sig } =>
    (⟨b.1 q.1, b.2.1 q.1 q.2⟩ : { e // e ∈ sc.resultDom })) fun b₁ b₂ h => ?_
  apply Subtype.ext
  rw [← b₁.2.2, ← b₂.2.2]
  funext q
  by_cases hq : q ∈ sig
  · rw [canonExt_of_mem hq, canonExt_of_mem hq]
    exact congrArg Subtype.val (congrFun h ⟨q, hq⟩)
  · simp [canonExt, hq]

/-- The C-D3.9 choice record at one state with frontier `F`: a participating
schema, a declared label, a joint Entity result binding of the label's
declared result slots from the finite domain, a frontier choice in
`{F, ..., M}`, and the tabulated structural candidate over `U` and `V`. Every
component is a finite choice (C-D3.10), so the enumeration terminates by
exhaustion of this finite product. -/
def SuccChoiceT {R C Prm A : Type} [DecidableEq Prm] (reg : Registry R C Prm A)
    (sc : Scope R C Prm A) (O : Observation R C) (F : Entity) : Type :=
  Σ es : { es // es ∈ sc.schemas },
  Σ act : { act : PlannedAction A Prm // act ∈ sc.acts },
  Σ β : βSpace sc (reg.resultSig act.1.affordance),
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
the resolution mode is admitted, the supplied bindings meet C-D2.2 at the
state's frontier, the Create set lies in the issued interval of the chosen
`F'`, and the tabulated candidate validates. The successor-side binding
conditions follow from validation (`cT2_4_sound`). -/
def emits {R C Prm A : Type} [Fintype R] [Fintype C] [DecidableEq R]
    [DecidableEq C] [DecidableEq Prm]
    (reg : Registry R C Prm A) (sc : Scope R C Prm A) (idComp : C)
    (alias_of : R → Option C) (controls focus cont : R) (mark : C) (mt : R → RelMeta)
    (O : Observation R C) (F : Entity) (bnd : Bnd Prm)
    (c : SuccChoiceT reg sc O F) : Prop :=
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
    NominalInputs es O B β F ∧
    B ⊆ Issued F c.2.2.2.1.1 ∧
    validC idComp alias_of controls focus cont mark es mt O B β cand

/-- The successor a choice emits: its schema, label, result binding,
projected state, and next frontier. -/
noncomputable def succEmit {R C Prm A : Type} [Fintype R] [DecidableEq R]
    [DecidableEq C] [DecidableEq Prm] {reg : Registry R C Prm A} (sc : Scope R C Prm A)
    (idComp : C) (alias_of : R → Option C) (controls focus : R)
    (mt : R → RelMeta) (O : Observation R C) (F : Entity)
    (c : SuccChoiceT reg sc O F) :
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
    [DecidableEq C] [DecidableEq Prm]
    (reg : Registry R C Prm A) (sc : Scope R C Prm A) (idComp : C)
    (alias_of : R → Option C) (controls focus cont : R) (mark : C) (mt : R → RelMeta)
    (O : Observation R C) (F : Entity) (bnd : Bnd Prm) :
    Set (List (ResolvedEffect R C Prm) × PlannedAction A Prm ×
      (Prm → Entity) × Observation R C × Entity) :=
  { t | ∃ c, emits reg sc idComp alias_of controls focus cont mark mt O F bnd c ∧
      succEmit sc idComp alias_of controls focus mt O F c = t }

/-- The enumerated successor set is finite: its range is a finite type. The
procedure that lists it is `succOut` in `L0/Enumeration.lean` (`mem_succOut`). -/
theorem succSetL_finite {R C Prm A : Type} [Fintype R] [Fintype C]
    [Fintype Prm] [DecidableEq R] [DecidableEq C] [DecidableEq Prm]
    (reg : Registry R C Prm A) (sc : Scope R C Prm A) (idComp : C)
    (alias_of : R → Option C) (controls focus cont : R) (mark : C) (mt : R → RelMeta)
    (O : Observation R C) (F : Entity) (bnd : Bnd Prm) :
    Set.Finite (succSetL reg sc idComp alias_of controls focus cont mark mt O F bnd) := by
  classical
  haveI : Finite (SuccChoiceT reg sc O F) := by
    unfold SuccChoiceT
    exact inferInstance
  refine Set.Finite.subset
    (Set.finite_range (succEmit (reg := reg) sc idComp alias_of controls focus mt O F)) ?_
  rintro t ⟨c, _, rfl⟩
  exact ⟨c, rfl⟩

/-- C-T3.5 (soundness, one step): an emitted choice is a certified nominal
successor. -/
theorem emits_stepOk {R C Prm A : Type} [Fintype R] [Fintype C]
    [DecidableEq R] [DecidableEq C] [DecidableEq Prm] {reg : Registry R C Prm A}
    {sc : Scope R C Prm A}
    (hM : sc.M ≤ maxIdentity)
    (idComp : C) (alias_of : R → Option C) (controls focus cont : R) (mark : C)
    (mt : R → RelMeta) {O : Observation R C} {F : Entity} {bnd : Bnd Prm}
    (c : SuccChoiceT reg sc O F) (hem : emits reg sc idComp alias_of controls
      focus cont mark mt O F bnd c)
    {s : TraceStep R C Prm A} (hO : s.O = O) (hes : s.es = c.1.1)
    (hβ : s.β = c.2.2.1.1) (hF' : s.F' = c.2.2.2.1.1) (hF : s.F = F)
    (hO' : s.O' = (succEmit sc idComp alias_of controls focus mt O F c).2.2.2.1) :
    stepOk idComp alias_of controls focus cont mark mt s := by
  obtain ⟨_, _, hin, hB, hvalid⟩ := hem
  show NominalCertified idComp alias_of controls focus cont mark s.es mt s.O
    (traceBOf s.es s.β) s.β s.O' s.F s.F'
  rw [hes, hβ, hO, hF, hF', hO']
  refine ⟨cT2_4_sound hin ((ofCandidate_eq_some idComp alias_of controls focus cont mark
      c.1.1 mt O (traceBOf c.1.1 c.2.2.1.1) c.2.2.1.1 _ _).mpr ⟨hvalid, rfl⟩),
    ⟨c.2.2.2.1.2.1, Nat.le_trans c.2.2.2.1.2.2 hM⟩, hB⟩

/-- C-T3.5 (exhaustiveness, one step): a certified nominal step whose schema,
label, and result values lie in the query scope and whose applicability and
exclusion checks pass is emitted. -/
theorem cT3_9_step_complete {R C Prm A : Type} [Fintype R] [Fintype C]
    [DecidableEq R] [DecidableEq C] [DecidableEq Prm] {reg : Registry R C Prm A}
    {sc : Scope R C Prm A}
    (hM : sc.M ≤ maxIdentity)
    (idComp : C) (alias_of : R → Option C) (controls focus cont : R) (mark : C)
    (mt : R → RelMeta) {O : Observation R C} {F F' : Entity}
    {es : List (ResolvedEffect R C Prm)} {β : Prm → Entity}
    {bnd : Bnd Prm} {s : TraceStep R C Prm A}
    (hN : NominalCertified idComp alias_of controls focus cont mark es mt O
      (traceBOf es β) β s.O' F F')
    (hσ : es ∈ sc.schemas) (hact : s.act ∈ sc.acts)
    (hβ : SlotBinding sc (reg.resultSig s.act.affordance) β) (hFM : F' ≤ sc.M)
    (hes : s.es = es) (hβs : s.β = β) (hF's : s.F' = F')
    (hO : s.O = O) (hFs : s.F = F)
    (hres : ∃ vs, resolveAction s.act bnd = some vs ∧
      s.es = reg.effects s.act.affordance s.β vs ∧
      applicable reg s.O sc.actor s.act vs ∧
      ¬Excluded sc.X (s.act.affordance, sc.actor, vs))
    (hmode : reg.modeAdmitted s.act.affordance = true) :
    ∃ c, emits reg sc idComp alias_of controls focus cont mark mt O F bnd c ∧
      (s.es, s.act, s.β, s.O', s.F') =
        succEmit sc idComp alias_of controls focus mt O F c := by
  subst hO hFs hes hβs hF's
  obtain ⟨⟨hbind, hproj, hcl⟩, hcert, hB⟩ := hN
  obtain ⟨cand0, hc0⟩ := hproj
  obtain ⟨hv, hO'e⟩ :=
    (ofCandidate_eq_some idComp alias_of controls focus cont mark s.es mt s.O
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
  let cterm : SuccChoiceT reg sc s.O s.F :=
    ⟨⟨s.es, hσ⟩, ⟨s.act, hact⟩, ⟨s.β, hβ⟩, ⟨s.F', ⟨hcert.1, hFM⟩⟩, ct⟩
  have hE : emits reg sc idComp alias_of controls focus cont mark mt s.O s.F bnd
      cterm := by
    unfold emits
    exact ⟨hres, hmode, hbind.1, hB,
      tabOf_valid controls focus cont mark mt s.es s.O B s.β cand0 hv⟩
  refine ⟨cterm, And.intro hE ?_⟩
  · simp only [succEmit, Prod.mk.injEq]
    exact ⟨rfl, rfl, rfl, hproj'.symm, rfl⟩

/-- A represented trace: every position emits its successor from the state
and frontier it chains to, against the trace's own prefix store. -/
def repOk {R C Prm A : Type} [Fintype R] [Fintype C] [DecidableEq R]
    [DecidableEq C] [DecidableEq Prm]
    (reg : Registry R C Prm A) (sc : Scope R C Prm A) (idComp : C)
    (alias_of : R → Option C) (controls focus cont : R) (mark : C) (mt : R → RelMeta)
    (init : Observation R C) (initF : Entity)
    (steps : List (TraceStep R C Prm A)) : Prop :=
  chain init initF steps ∧
    ∀ i (h : i < steps.length),
      ∃ c, emits reg sc idComp alias_of controls focus cont mark mt
        (getLt steps i h).O (getLt steps i h).F
        (storeOfSteps reg steps i) c ∧
        ((getLt steps i h).es, (getLt steps i h).act, (getLt steps i h).β,
          (getLt steps i h).O', (getLt steps i h).F') =
            succEmit sc idComp alias_of controls focus mt
              (getLt steps i h).O (getLt steps i h).F c

/-- C-T3.5's query scope over a trace, position by position: the schema,
label, and frontier choice lie in the scope, the result binding is a slot
binding of the label's declared result slots (`SlotBinding`); the label
resolves against the store of that position's prefix to a tuple whose
registry effects are the step's schema, which is modeled applicable and not
excluded; and the resolution mode is admitted. -/
def TraceInScope {R C Prm A : Type} [DecidableEq Prm]
    (reg : Registry R C Prm A) (sc : Scope R C Prm A)
    (steps : List (TraceStep R C Prm A)) : Prop :=
  (∀ s ∈ steps, s.es ∈ sc.schemas) ∧
    (∀ s ∈ steps, s.act ∈ sc.acts) ∧
    (∀ s ∈ steps, SlotBinding sc (reg.resultSig s.act.affordance) s.β) ∧
    (∀ s ∈ steps, s.F' ≤ sc.M) ∧
    (∀ i (hi : i < steps.length),
      ∃ vs, resolveAction (getLt steps i hi).act
          (storeOfSteps reg steps i) = some vs ∧
        (getLt steps i hi).es =
          reg.effects (getLt steps i hi).act.affordance
            (getLt steps i hi).β vs ∧
        applicable reg (getLt steps i hi).O sc.actor
          (getLt steps i hi).act vs ∧
        ¬Excluded sc.X ((getLt steps i hi).act.affordance, sc.actor, vs)) ∧
    (∀ s ∈ steps, reg.modeAdmitted s.act.affordance = true)

/-- A statement about every member of a list holds when it holds at every
position. -/
theorem forall_mem_of_getLt {α : Type} {l : List α} {Q : α → Prop}
    (h : ∀ i (hi : i < l.length), Q (getLt l i hi)) : ∀ x ∈ l, Q x := by
  intro x hx
  obtain ⟨⟨i, hi⟩, hget⟩ := List.mem_iff_get.mp hx
  obtain rfl : getLt l i hi = x := hget
  exact h i hi

/-- C-T3.5 (represented to concrete-value nominal, every finite length):
every represented trace is a completed nominal trace within the query scope:
at every position its schema, label, result values, and frontier choice lie
in the scope, its resolution mode is admitted, and its label resolves
against the prefix store to a tuple with schema correspondence, modeled
applicability, and no exclusion. These are exactly the premises of
`cT3_5_trace_complete` (`cT3_5_trace_iff`). -/
theorem cT3_5_trace_sound {R C Prm A : Type} [Fintype R] [Fintype C]
    [DecidableEq R] [DecidableEq C] [DecidableEq Prm]
    {reg : Registry R C Prm A} {sc : Scope R C Prm A}
    (hM : sc.M ≤ maxIdentity)
    (idComp : C) (alias_of : R → Option C) (controls focus cont : R) (mark : C)
    (mt : R → RelMeta) {init : Observation R C} {initF : Entity}
    {steps : List (TraceStep R C Prm A)}
    (hr : repOk reg sc idComp alias_of controls focus cont mark mt init initF steps) :
    NomTrace idComp alias_of controls focus cont mark mt init initF steps ∧
      TraceInScope reg sc steps := by
  obtain ⟨hchain, hm⟩ := hr
  have hpos : ∀ i (hi : i < steps.length),
      stepOk idComp alias_of controls focus cont mark mt (getLt steps i hi) ∧
        (getLt steps i hi).es ∈ sc.schemas ∧
        (getLt steps i hi).act ∈ sc.acts ∧
        SlotBinding sc (reg.resultSig (getLt steps i hi).act.affordance)
          (getLt steps i hi).β ∧
        (getLt steps i hi).F' ≤ sc.M ∧
        reg.modeAdmitted (getLt steps i hi).act.affordance = true ∧
        ∃ vs, resolveAction (getLt steps i hi).act
            (storeOfSteps reg steps i) = some vs ∧
          (getLt steps i hi).es =
            reg.effects (getLt steps i hi).act.affordance
              (getLt steps i hi).β vs ∧
          applicable reg (getLt steps i hi).O sc.actor
            (getLt steps i hi).act vs ∧
          ¬Excluded sc.X ((getLt steps i hi).act.affordance, sc.actor, vs) := by
    intro i hi
    obtain ⟨c, hem, htup⟩ := hm i hi
    simp only [succEmit, Prod.mk.injEq] at htup
    obtain ⟨h1, h2, h3, h4, h5⟩ := htup
    have hok := emits_stepOk hM idComp alias_of controls focus cont mark mt c hem
      (s := getLt steps i hi) rfl h1 h3 h5 rfl h4
    obtain ⟨⟨vs, hres, hes, happ, hex⟩, hmode, -⟩ := hem
    refine ⟨hok, by rw [h1]; exact c.1.2, by rw [h2]; exact c.2.1.2,
      by rw [h2, h3]; exact c.2.2.1.2, by rw [h5]; exact c.2.2.2.1.2.2,
      by rw [h2]; exact hmode, vs, by rw [h2]; exact hres,
      by rw [h1, h2, h3]; exact hes, by rw [h2]; exact happ,
      by rw [h2]; exact hex⟩
  exact ⟨⟨hchain, fun i hi => (hpos i hi).1⟩,
    forall_mem_of_getLt fun i hi => (hpos i hi).2.1,
    forall_mem_of_getLt fun i hi => (hpos i hi).2.2.1,
    forall_mem_of_getLt fun i hi => (hpos i hi).2.2.2.1,
    forall_mem_of_getLt fun i hi => (hpos i hi).2.2.2.2.1,
    fun i hi => (hpos i hi).2.2.2.2.2.2,
    forall_mem_of_getLt fun i hi => (hpos i hi).2.2.2.2.2.1⟩

/-- C-T3.5 (concrete-value nominal to represented, slot bindings): every
completed nominal trace whose schemas, labels, and frontier choices lie in the
query scope, whose result bindings are slot bindings (`SlotBinding`), whose
admitted resolution modes hold, and whose modeled
applicability, schema correspondence, and exclusion checks pass at every
position against the store of that position's prefix, is represented. This
correspondence holds for every finite trace meeting the premises; the
bounded-trace claim of C-T3.5 comes from the query-level scope (its length
bound `hH`, whose search-time enforcement is the Section 4 planner), not from
this lemma. Labels, observations, frontiers, and result bindings are carried
by the enumerated tuples themselves. -/
theorem cT3_5_trace_complete {R C Prm A : Type} [Fintype R] [Fintype C]
    [DecidableEq R] [DecidableEq C] [DecidableEq Prm]
    {reg : Registry R C Prm A} {sc : Scope R C Prm A}
    (hM : sc.M ≤ maxIdentity)
    (idComp : C) (alias_of : R → Option C) (controls focus cont : R) (mark : C)
    (mt : R → RelMeta) {init : Observation R C} {initF : Entity}
    {steps : List (TraceStep R C Prm A)}
    (htr : NomTrace idComp alias_of controls focus cont mark mt init initF steps)
    (hσ : ∀ s ∈ steps, s.es ∈ sc.schemas)
    (hact : ∀ s ∈ steps, s.act ∈ sc.acts)
    (hβ : ∀ s ∈ steps, SlotBinding sc (reg.resultSig s.act.affordance) s.β)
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
    repOk reg sc idComp alias_of controls focus cont mark mt init initF steps := by
  obtain ⟨hchain, hok⟩ := htr
  refine ⟨hchain, fun i hi => ?_⟩
  exact cT3_9_step_complete hM idComp alias_of controls focus cont mark mt (hok i hi)
    (hσ _ (getLt_mem steps i hi)) (hact _ (getLt_mem steps i hi))
    (hβ _ (getLt_mem steps i hi)) (hFM _ (getLt_mem steps i hi))
    rfl rfl rfl rfl rfl (happ i hi)
    (hmode _ (getLt_mem steps i hi))

/-- C-T3.5 (trace correspondence): a trace is represented exactly when it is
a completed nominal trace within the query scope. -/
theorem cT3_5_trace_iff {R C Prm A : Type} [Fintype R] [Fintype C]
    [DecidableEq R] [DecidableEq C] [DecidableEq Prm]
    {reg : Registry R C Prm A} {sc : Scope R C Prm A}
    (hM : sc.M ≤ maxIdentity)
    (idComp : C) (alias_of : R → Option C) (controls focus cont : R) (mark : C)
    (mt : R → RelMeta) {init : Observation R C} {initF : Entity}
    {steps : List (TraceStep R C Prm A)} :
    repOk reg sc idComp alias_of controls focus cont mark mt init initF steps ↔
      NomTrace idComp alias_of controls focus cont mark mt init initF steps ∧
        TraceInScope reg sc steps :=
  ⟨cT3_5_trace_sound hM idComp alias_of controls focus cont mark mt,
    fun ⟨htr, hσ, hact, hβ, hFM, happ, hmode⟩ =>
      cT3_5_trace_complete hM idComp alias_of controls focus cont mark mt htr hσ hact hβ
        hFM happ hmode⟩

/-- C-T3.5 (concrete-value nominal to represented): every completed nominal
trace whose declared result values lie in the result domain, and which meets
the other premises of `cT3_5_trace_complete`, is represented by its canonical
extension (`canonStep`). That trace differs only in each binding's undeclared
coordinates, which it sets to `canonVal`; its labels, schemas, states,
frontiers, and prefix stores (`storeOfSteps_canon`) are the original's. The
original's undeclared coordinates are unconstrained, `maxIdentity + 1`
included. The registry facts are schema admission (`registryOf_sigCovers`,
`registryOf_slotLocal`). -/
theorem cT3_5_trace_canon {R C Prm A : Type} [Fintype R] [Fintype C]
    [DecidableEq R] [DecidableEq C] [DecidableEq Prm]
    {reg : Registry R C Prm A} {sc : Scope R C Prm A}
    (hcov : reg.SigCovers) (hloc : reg.SlotLocal)
    (hM : sc.M ≤ maxIdentity)
    (idComp : C) (alias_of : R → Option C) (controls focus cont : R) (mark : C)
    (mt : R → RelMeta) {init : Observation R C} {initF : Entity}
    {steps : List (TraceStep R C Prm A)}
    (htr : NomTrace idComp alias_of controls focus cont mark mt init initF steps)
    (hσ : ∀ s ∈ steps, s.es ∈ sc.schemas)
    (hact : ∀ s ∈ steps, s.act ∈ sc.acts)
    (hβ : ∀ s ∈ steps, ∀ q ∈ reg.resultSig s.act.affordance, s.β q ∈ sc.resultDom)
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
    repOk reg sc idComp alias_of controls focus cont mark mt init initF
      (steps.map (canonStep reg)) := by
  have hget : ∀ i (hi : i < (steps.map (canonStep reg)).length) (hi' : i < steps.length),
      getLt (steps.map (canonStep reg)) i hi = canonStep reg (getLt steps i hi') :=
    fun i hi hi' => get_map (canonStep reg) steps i hi hi'
  have hlen : ∀ i, i < (steps.map (canonStep reg)).length → i < steps.length :=
    fun i hi => by simpa using hi
  have hmem : ∀ {P : TraceStep R C Prm A → Prop}, (∀ s ∈ steps, P (canonStep reg s)) →
      ∀ s ∈ steps.map (canonStep reg), P s := by
    intro P h s hs
    obtain ⟨t, ht, rfl⟩ := List.mem_map.mp hs
    exact h t ht
  refine cT3_5_trace_complete hM idComp alias_of controls focus cont mark mt
    ⟨(chain_canon reg steps init initF).mpr htr.1, fun i hi => ?_⟩
    (hmem hσ) (hmem hact)
    (hmem fun s hs => ⟨fun q (hq : q ∈ reg.resultSig s.act.affordance) => by
        show canonExt (reg.resultSig s.act.affordance) s.β q ∈ sc.resultDom
        rw [canonExt_of_mem hq]
        exact hβ s hs q hq,
      canonExt_canonExt _ _⟩)
    (hmem hFM) (fun i hi => ?_) (hmem hmode)
  · rw [hget i hi (hlen i hi)]
    obtain ⟨vs, -, hes, -, -⟩ := happ i (hlen i hi)
    exact stepOk_canon reg (fun q hq => hcov _ _ vs q (hes ▸ hq)) (htr.2 i (hlen i hi))
  · rw [hget i hi (hlen i hi), storeOfSteps_canon]
    obtain ⟨vs, hres, hes, happ', hex⟩ := happ i (hlen i hi)
    exact ⟨vs, hres, hes.trans (hloc _ _ _ vs fun q hq => (canonExt_of_mem hq).symm),
      happ', hex⟩

/-! ## C-T3.3 and C-D3.4 across a trace -/

/-- Every step of a completed nominal trace carries an allocation
certificate. -/
theorem nomTrace_certificate {R C Prm A : Type} [Fintype R] [DecidableEq R]
    [DecidableEq C] {idComp : C} {alias_of : R → Option C} {controls focus cont : R} {mark : C}
    {mt : R → RelMeta} {init : Observation R C} {initF : Entity}
    {steps : List (TraceStep R C Prm A)}
    (htr : NomTrace idComp alias_of controls focus cont mark mt init initF steps) :
    ∀ s ∈ steps, Certificate s.F s.F' :=
  forall_mem_of_getLt fun i hi => (htr.2 i hi).2.1

/-- Along a chain of certified advances every step starts at or above the
initial frontier: the frontier never decreases (C-D3.4). -/
theorem chain_initF_le {R C Prm A : Type} :
    ∀ {steps : List (TraceStep R C Prm A)} {init : Observation R C}
      {initF : Entity}, chain init initF steps →
      (∀ s ∈ steps, Certificate s.F s.F') → ∀ t ∈ steps, initF ≤ t.F
  | [], _, _, _, _, t, ht => absurd ht List.not_mem_nil
  | s :: rest, _, _, hc, hcert, t, ht => by
      obtain ⟨_, hF, hc⟩ := hc
      have hrest := chain_initF_le hc
        (fun x hx => hcert x (List.mem_cons_of_mem s hx))
      rcases List.mem_cons.mp ht with rfl | ht
      · exact Nat.le_of_eq hF.symm
      · rw [← hF]
        exact Nat.le_trans (hcert s List.mem_cons_self).1 (hrest t ht)

/-- Frontiers are monotone along a chain: an earlier step ends at or below a
later step's start. -/
theorem chain_frontier_mono {R C Prm A : Type} :
    ∀ {steps : List (TraceStep R C Prm A)} {init : Observation R C}
      {initF : Entity}, chain init initF steps →
      (∀ s ∈ steps, Certificate s.F s.F') →
      ∀ i j (hi : i < steps.length) (hj : j < steps.length), i < j →
        (getLt steps i hi).F' ≤ (getLt steps j hj).F
  | [], _, _, _, _, _, _, hi, _, _ => absurd hi (Nat.not_lt_zero _)
  | s :: rest, _, _, hc, hcert, i, j, hi, hj, hij => by
      obtain ⟨_, _, hc⟩ := hc
      have hcert' : ∀ x ∈ rest, Certificate x.F x.F' :=
        fun x hx => hcert x (List.mem_cons_of_mem s hx)
      match i, j, hi, hj, hij with
      | 0, j + 1, _, hj, _ =>
          exact chain_initF_le hc hcert' _ (getLt_mem rest j (by simpa using hj))
      | i + 1, j + 1, hi, hj, hij =>
          exact chain_frontier_mono hc hcert' i j (by simpa using hi)
            (by simpa using hj) (by omega)

/-- C-T3.3 (cross-occurrence freshness): distinct steps of a completed
nominal trace issue disjoint intervals. Represented traces inherit this
through `cT3_5_trace_sound`. -/
theorem cT3_3_issued_disjoint {R C Prm A : Type} [Fintype R] [DecidableEq R]
    [DecidableEq C] {idComp : C} {alias_of : R → Option C} {controls focus cont : R} {mark : C}
    {mt : R → RelMeta} {init : Observation R C} {initF : Entity}
    {steps : List (TraceStep R C Prm A)}
    (htr : NomTrace idComp alias_of controls focus cont mark mt init initF steps)
    {i j : Nat} (hi : i < steps.length) (hj : j < steps.length) (hij : i ≠ j) :
    Disjoint (Issued (getLt steps i hi).F (getLt steps i hi).F')
      (Issued (getLt steps j hj).F (getLt steps j hj).F') := by
  have hmono := chain_frontier_mono htr.1 (nomTrace_certificate htr)
  have key : ∀ i j (hi : i < steps.length) (hj : j < steps.length), i < j →
      Disjoint (Issued (getLt steps i hi).F (getLt steps i hi).F')
        (Issued (getLt steps j hj).F (getLt steps j hj).F') := by
    intro i j hi hj hlt
    rw [Finset.disjoint_left]
    intro a ha hb
    have h1 := (Finset.mem_Ico.mp ha).2
    have h2 := (Finset.mem_Ico.mp hb).1
    have h3 := hmono i j hi hj hlt
    simp only [Entity] at *
    omega
  rcases Nat.lt_or_gt_of_ne hij with h | h
  · exact key i j hi hj h
  · exact (key j i hj hi h).symm

/-- C-T3.3 (cross-occurrence freshness): every identity a step of a completed
nominal trace issues was not live at that step's head state or at any
earlier head state; by `chain`, each earlier successor state is the next
step's head state. -/
theorem cT3_3_issued_fresh {R C Prm A : Type} [Fintype R] [DecidableEq R]
    [DecidableEq C] {idComp : C} {alias_of : R → Option C} {controls focus cont : R} {mark : C}
    {mt : R → RelMeta} {init : Observation R C} {initF : Entity}
    {steps : List (TraceStep R C Prm A)}
    (htr : NomTrace idComp alias_of controls focus cont mark mt init initF steps)
    {i j : Nat} (hi : i < steps.length) (hj : j < steps.length) (hij : i ≤ j)
    {a : Entity} (ha : a ∈ Issued (getLt steps j hj).F (getLt steps j hj).F') :
    a ∉ (getLt steps i hi).O.live := by
  intro hl
  have hfront := (htr.2 i hi).1.1.1.1
  have hlt := hfront.2.2 a hl
  have hge := (Finset.mem_Ico.mp ha).1
  have hFF : (getLt steps i hi).F ≤ (getLt steps j hj).F := by
    rcases Nat.lt_or_eq_of_le hij with h | rfl
    · exact Nat.le_trans (nomTrace_certificate htr _ (getLt_mem steps i hi)).1
        (chain_frontier_mono htr.1 (nomTrace_certificate htr) i j hi hj h)
    · exact le_rfl
  simp only [Entity] at *
  omega

/-- The allocation history after the first `n` steps: `hist` extended by each
step's issued identities in allocation order. -/
def histAfter {R C Prm A : Type} (hist : List Entity)
    (steps : List (TraceStep R C Prm A)) (n : Nat) : List Entity :=
  hist ++ ((steps.take n).map fun s => issuedList s.F s.F').flatten

theorem histAfter_zero {R C Prm A : Type} (hist : List Entity)
    (steps : List (TraceStep R C Prm A)) : histAfter hist steps 0 = hist := by
  simp [histAfter]

theorem histAfter_cons_succ {R C Prm A : Type} (hist : List Entity)
    (s : TraceStep R C Prm A) (rest : List (TraceStep R C Prm A)) (n : Nat) :
    histAfter hist (s :: rest) (n + 1) =
      histAfter (hist ++ issuedList s.F s.F') rest n := by
  simp [histAfter, List.append_assoc]

/-- C-D3.4 (whole trace): along a chain of certified advances from a
high-water frontier, every step starts at a high-water frontier of the
history so far, ends at one of the history extended by its issued
identities, issues no identity already in the history, and keeps a history
without repeats free of repeats. A completed nominal trace supplies both
premises (`NomTrace`, `nomTrace_certificate`). -/
theorem highWater_trace {R C Prm A : Type} :
    ∀ {steps : List (TraceStep R C Prm A)} {init : Observation R C}
      {initF : Entity} {hist : List Entity}, chain init initF steps →
      (∀ s ∈ steps, Certificate s.F s.F') → HighWater hist initF →
      ∀ j (hj : j < steps.length),
        HighWater (histAfter hist steps j) (getLt steps j hj).F ∧
        HighWater (histAfter hist steps (j + 1)) (getLt steps j hj).F' ∧
        (∀ a ∈ issuedList (getLt steps j hj).F (getLt steps j hj).F',
          a ∉ histAfter hist steps j) ∧
        (hist.Nodup → (histAfter hist steps (j + 1)).Nodup)
  | [], _, _, _, _, _, _, _, hj => absurd hj (Nat.not_lt_zero _)
  | s :: rest, _, _, hist, hc, hcert, hw, j, hj => by
      obtain ⟨_, hF, hc⟩ := hc
      have hcs := hcert s List.mem_cons_self
      have hw0 : HighWater hist s.F := hF ▸ hw
      obtain ⟨hw1, hfresh, hnd⟩ := highWater_step hw0 hcs
      match j, hj with
      | 0, _ =>
          refine ⟨by rw [histAfter_zero]; exact hw0, ?_,
            by rw [histAfter_zero]; exact hfresh, ?_⟩
          · rw [histAfter_cons_succ, histAfter_zero]
            exact hw1
          · rw [histAfter_cons_succ, histAfter_zero]
            exact hnd
      | j + 1, hj =>
          have ih := highWater_trace hc
            (fun x hx => hcert x (List.mem_cons_of_mem s hx)) hw1 j
            (by simpa using hj)
          rw [histAfter_cons_succ, histAfter_cons_succ]
          exact ⟨ih.1, ih.2.1, ih.2.2.1, fun hn => ih.2.2.2 (hnd hn)⟩

/-! # The schema/query boundary in the representation machinery
    (C-D3.3, C-D3.9)

The declared `Schema`/`Query` data (defined in `Nominal.lean`, the authoritative
affordance model) instantiated as the fixed `Registry` and finite `Scope` this
file enumerates against. `registryOf` and `queryScope` are the whole
correspondence; the generic C-T3.5 lemmas apply at that boundary. -/

section Boundary

variable [Fintype A] [DecidableEq A]

/-- The bijection fixes the value a term resolves to under the given bindings.
Only the values a trace actually reads must stay fixed; an unreferenced
ordinary result may move (C-D3.2, C-D3.7). -/
def Term.fixedUnder (p : Entity ≃ Entity) (η : Env Prm)
    (ρ : L → Entity) (t : Term Prm L) : Prop :=
  p (resolve t η ρ) = resolve t η ρ

/-- The C-T3.4 fixity bridge over a schema's effects: a renaming that fixes
the resolved value of every term an effect reads fixes every identity the
resolved effects name. Whole-environment fixity is not needed: bindings no
effect reads, including unused ordinary results that C-D3.2 permits renaming,
contribute no named identity. -/
theorem resolveEffects_fixes {p : Entity ≃ Entity}
    {α : Schema R C Prm L Au} {actor : Entity} {vs : List Entity}
    {β : Prm → Entity}
    (hfix : ∀ ef ∈ α.effectList, ∀ t ∈ Effect.terms ef,
      Term.fixedUnder p (schemaEnv α actor vs β) (fun _ => actor) t) :
    FixesEffects p (resolveEffects α actor vs β) := by
  intro ef hef v hv
  unfold resolveEffects at hef
  obtain ⟨e, he, hfe⟩ := List.mem_map.mp hef
  subst hfe
  have hefix : ∀ t ∈ Effect.terms e,
      Term.fixedUnder p (schemaEnv α actor vs β) (fun _ => actor) t :=
    hfix e he
  cases e with
  | setRelation e₁ _ t =>
      simp [resolveEffect, efEntities] at hv
      rcases hv with (rfl | rfl)
      · exact hefix e₁ (by simp [Effect.terms])
      · exact hefix t (by simp [Effect.terms])
  | clearRelation e₁ _ =>
      simp [resolveEffect, efEntities] at hv
      rcases hv with rfl
      exact hefix e₁ (by simp [Effect.terms])
  | setComponent e₁ _ =>
      simp [resolveEffect, efEntities] at hv
      rcases hv with rfl
      exact hefix e₁ (by simp [Effect.terms])
  | removeComponent e₁ _ =>
      simp [resolveEffect, efEntities] at hv
      rcases hv with rfl
      exact hefix e₁ (by simp [Effect.terms])
  | setLocus e₁ t =>
      simp [resolveEffect, efEntities] at hv
      rcases hv with (rfl | rfl)
      · exact hefix e₁ (by simp [Effect.terms])
      · exact hefix t (by simp [Effect.terms])
  | clearLocus e₁ =>
      simp [resolveEffect, efEntities] at hv
      rcases hv with rfl
      exact hefix e₁ (by simp [Effect.terms])
  | create _ =>
      simp [resolveEffect, efEntities] at hv
  | destroy e₁ =>
      simp [resolveEffect, efEntities] at hv
      rcases hv with rfl
      exact hefix e₁ (by simp [Effect.terms])

/-- The fixed planning registry of the schema boundary (C-D1.7, C-D3.9):
the declared result signatures, the schemas' resolved effects, the policy's
mode admission, each schema's gate at the fixed authority context `auth` and
the actor (D4.2), and the validated guards under the containment relation
`cont` and locus marker `mark`, whose work is C-T1.3's counted
evaluation (`schemaGuardWork`). -/
noncomputable def registryOf (cont : R) (mark : C) (actor : Entity) (auth : Au)
    (policy : Finset ResolutionMode) (α : A → Schema R C Prm L Au) : Registry R C Prm A :=
  { resultSig := fun a => (α a).resultOrder
    effects := fun a β vs => resolveEffects (α a) actor vs β
    modeAdmitted := fun a => decide ((α a).mode ∈ policy)
    authority := fun a vs => (α a).gate auth actor vs
    guards := fun a O vs => schemaGuards cont mark (α a) actor O vs
    guardWork := fun a O vs => schemaGuardWork cont mark (α a) actor O vs }

theorem registryOf_sigCovers [DecidableEq L] {actor : Entity} {auth : Au}
    {policy : Finset ResolutionMode}
    {α : A → Schema R C Prm L Au} (hadm : ∀ a, Schema.Admitted (α a)) :
    (registryOf cont mark actor auth policy α).SigCovers :=
  fun a β vs q hq => schema_sig_covers (hadm a) actor vs β q hq

/-- An admitted effect term reads the result binding only at declared
results: `Result(p)` is admitted in effect scope only for a declared `p`
(C-D1.2). -/
theorem resolve_schemaEnv_congr {α : Schema R C Prm L Au} {actor : Entity}
    {vs : List Entity} {β β' : Prm → Entity} {ρ : L → Entity}
    (h : ∀ q ∈ α.ctx.results, β q = β' q) {t : Term Prm L}
    (ht : t.AdmittedAt α.ctx .effect) :
    resolve t (schemaEnv α actor vs β) ρ = resolve t (schemaEnv α actor vs β') ρ := by
  cases t with
  | result q => exact h q ht
  | «local» x => exact ht.elim
  | _ => rfl

/-- Admitted schemas read a result binding only at their declared result
slots (C-D1.2, C-D1.7): every `Result` term and every `Create` of an admitted
effect names a declared result, and `Schema.Admitted` makes the declared
results exactly the result order. -/
theorem registryOf_slotLocal [DecidableEq L] {actor : Entity} {auth : Au}
    {policy : Finset ResolutionMode}
    {α : A → Schema R C Prm L Au} (hadm : ∀ a, Schema.Admitted (α a)) :
    (registryOf cont mark actor auth policy α).SlotLocal := by
  intro a β β' vs h
  have hr : ∀ q ∈ (α a).ctx.results, β q = β' q :=
    fun q hq => h q ((hadm a).results q hq)
  show (α a).effectList.map _ = (α a).effectList.map _
  refine List.map_congr_left fun ef hef => ?_
  have had := (hadm a).effects ef hef
  cases ef <;>
    simp only [Effect.Admitted, Check.All, Effect.admitConds, Multiset.insert_eq_cons,
      Multiset.forall_mem_cons, Multiset.mem_singleton, forall_eq] at had <;>
    simp only [resolveEffect]
  case setRelation e r t =>
    rw [resolve_schemaEnv_congr hr had.2.1, resolve_schemaEnv_congr hr had.2.2]
  case clearRelation e r => rw [resolve_schemaEnv_congr hr had.2]
  case setComponent e c => rw [resolve_schemaEnv_congr hr had.2]
  case removeComponent e c => rw [resolve_schemaEnv_congr hr had.2]
  case setLocus e t =>
    rw [resolve_schemaEnv_congr hr had.1, resolve_schemaEnv_congr hr had.2]
  case clearLocus e => rw [resolve_schemaEnv_congr hr had]
  case destroy e => rw [resolve_schemaEnv_congr hr had]

/-- A planning query (C-D3.3, D4.1): the fixed actor, the admitted
resolution-mode policy, one schema per affordance, the eligible `Known`
domain per input role of each affordance, the bound `H` (the reference
window: `candidateArgs` admits result references only into a prefix of
length `H`, and `queryTraceComplete` scopes its statement to traces of at
most `H` steps, a bound the Section 4 planner enforces as the action-count
limit during search), the exclusion query
data, the allocator maximum, and the fixed authority context `auth` at which
modeled applicability evaluates every gate (C-D1.7, D4.1). -/
structure Query (R C Prm L A Au : Type) where
  actor : Entity
  policy : Finset ResolutionMode
  schemas : A → Schema R C Prm L Au
  known : A → Prm → Finset Entity
  H : Nat
  X : Finset (A × Entity × List Entity)
  M : Entity
  auth : Au

/-- The steps of exclusion validation (D4.1), per exclusion tuple: its input
tuple has the declared input arity of its affordance's schema, and its actor
and each input value lie in the identity space `I` (C-D1.1). A valid typed
GroundAction may name nonlive identities (D4.1). -/
def Query.exclusionConds (Q : Query R C Prm L A Au) : Multiset Check :=
  Q.X.val.bind fun x =>
    ⟨x.2.2.length = (Q.schemas x.1).inputOrder.length⟩ ::ₘ ⟨x.2.1 ≤ maxIdentity⟩ ::ₘ
      (x.2.2 : Multiset Entity).map fun v => ⟨v ≤ maxIdentity⟩

/-- The steps of query validity (D4.1): the declared policy is a subset of
`{Deterministic, Contested}` (Opaque is execution-only), the allocator
maximum lies in and is admitted as the identity space `I` (C-D3.4: the bound
is what the trace lemmas consume, the equality is the admission rule),
per affordance, its schema's admission steps (`Schema.admitConds`), the actor
in its universe, and each per-role `Known` domain in that universe (C-D1.1,
C-D3.2), and the exclusion steps (`Query.exclusionConds`). The schema steps
already confine each universe to the identity space, so they bound guardless
schemas too. -/
def Query.validConds [DecidableEq L] (Q : Query R C Prm L A Au) : Multiset Check :=
  ⟨Q.policy ⊆ {ResolutionMode.deterministic, ResolutionMode.contested}⟩ ::ₘ
    ⟨Q.M ≤ maxIdentity⟩ ::ₘ ⟨Q.M = maxIdentity⟩ ::ₘ
    ((Finset.univ : Finset A).val.bind fun a =>
      (Q.schemas a).admitConds + ⟨Q.actor ∈ (Q.schemas a).ctx.U⟩ ::ₘ
        (Finset.univ : Finset Prm).val.map fun q => ⟨Q.known a q ⊆ (Q.schemas a).ctx.U⟩) +
    Q.exclusionConds

/-- Query validity (D4.1): every step of `Query.validConds` passes. -/
def Query.Valid [DecidableEq L] (Q : Query R C Prm L A Au) : Prop :=
  Check.All Q.validConds

/-- D4.1's Section 3 query checks are decided without `Classical`: every
step ranges over a finite vocabulary or a `Finset`. -/
instance Query.Valid.decidable [DecidableEq L] (Q : Query R C Prm L A Au) :
    Decidable Q.Valid :=
  inferInstanceAs (Decidable (Check.All _))

section QueryValid

variable [DecidableEq L] {Q : Query R C Prm L A Au}

theorem Query.Valid.maxLe (hQ : Q.Valid) : Q.M ≤ maxIdentity :=
  (Check.all_cons.mp (Check.all_cons.mp (Check.all_add.mp hQ).1).2).1

theorem Query.Valid.schemas (hQ : Q.Valid) (a : A) : (Q.schemas a).Admitted :=
  (Check.all_add.mp (Check.all_bind.mp (Check.all_cons.mp (Check.all_cons.mp
    (Check.all_cons.mp (Check.all_add.mp hQ).1).2).2).2 a (Finset.mem_univ a))).1

theorem Query.Valid.actor (hQ : Q.Valid) (a : A) : Q.actor ∈ (Q.schemas a).ctx.U :=
  (Check.all_cons.mp (Check.all_add.mp (Check.all_bind.mp (Check.all_cons.mp
    (Check.all_cons.mp (Check.all_cons.mp (Check.all_add.mp hQ).1).2).2).2 a
      (Finset.mem_univ a))).2).1

end QueryValid

/-- The query construction supplies the C-D1.1 admitted occurrence binding
whenever the input values and the declared result values lie in the
schema's universe. Results outside the universe need no admission: they are
ordinary identities ranging over all of `I`. -/
theorem queryEnv_admitted [DecidableEq L] {Q : Query R C Prm L A Au} (hQ : Query.Valid Q)
    (a : A) {vs : List Entity} {β : Prm → Entity}
    (hvs : ∀ q ∈ (Q.schemas a).ctx.inputs,
      vs.getD (List.idxOf q (Q.schemas a).inputOrder) 0 ∈ (Q.schemas a).ctx.U)
    (hβ : ∀ q ∈ (Q.schemas a).ctx.results, β q ∈ (Q.schemas a).ctx.U) :
    Env.Admitted (Q.schemas a).ctx
      (schemaEnv (Q.schemas a) Q.actor vs β) :=
  Env.Admitted.intro (hQ.actor a) hvs hβ

/-- Every identity tuple of length `n` over the finite identity space.
Irreducible: unification must not evaluate the enumeration (its identity
space is `2^64` elements); membership is exposed by `mem_idTuples`. -/
@[irreducible] def idTuples (n : Nat) : Finset (List Entity) :=
  ((Finset.univ : Finset (Fin n)).pi fun _ => identities).image
    fun f => List.ofFn (fun i => f i (Finset.mem_univ i))

/-- Every result binding into the finite identity space `I` (C-D3.10).
Irreducible like `idTuples`; membership is `mem_βFuns`. -/
@[irreducible] def βFuns : Finset (Prm → Entity) :=
  (Finset.univ : Finset (Prm → { e : Entity // e ∈ identities })).image
    fun f q => (f q).1

theorem mem_idTuples (n : Nat) (vs : List Entity)
    (h : ∀ v ∈ vs, v ∈ identities) (hl : vs.length = n) : vs ∈ idTuples n := by
  rw [idTuples]
  subst hl
  refine Finset.mem_image.mpr ⟨fun i _ => vs.get ⟨i, i.isLt⟩,
    Finset.mem_pi.mpr (fun _ _ => h _ (List.get_mem _ _)), ?_⟩
  exact List.ofFn_get _

theorem mem_βFuns {β : Prm → Entity} (hβ : ∀ q, β q ∈ identities) :
    β ∈ βFuns := by
  rw [βFuns]
  exact Finset.mem_image.mpr ⟨fun q => ⟨β q, hβ q⟩, Finset.mem_univ _, rfl⟩

/-- The eligible `Known` domain at position `i` of affordance `a`'s declared
input order: the domain of the input role declared there (C-D3.3). -/
def knownAt (known : A → Prm → Finset Entity) (a : A) (order : List Prm)
    (i : Fin order.length) : Finset Entity :=
  known a (order.get i)

/-- A value of a position's eligible domain is a `Known` value of some input
role of the affordance. -/
theorem exists_known_of_mem_knownAt {known : A → Prm → Finset Entity} {a : A}
    {order : List Prm} {i : Fin order.length} {v : Entity}
    (h : v ∈ knownAt known a order i) : ∃ q, v ∈ known a q := by
  simp only [knownAt] at h
  aesop

/-- The choices at position `i` of an occurrence of affordance `a` with
declared input order `order` at prefix length `j`: a `Known` value from the
position's eligible domain, or a reference to a declared result of an earlier
occurrence (C-D3.3, C-D3.1). -/
def argChoiceSet (known : A → Prm → Finset Entity) (a : A) (order : List Prm)
    (j : Nat) (i : Fin order.length) : Finset (PlanArgument Prm) :=
  (knownAt known a order i).image PlanArgument.known ∪
    (Finset.range j ×ˢ (Finset.univ : Finset Prm)).image
      (fun p => PlanArgument.resultRef p.1 p.2)

/-- The candidate input tuples of an occurrence of affordance `a` with
declared input order `order` at prefix length `j`: each position takes one of
its choices (`argChoiceSet`) (C-D3.3, C-D3.1). -/
def candidateArgs (known : A → Prm → Finset Entity) (a : A)
    (order : List Prm) (j : Nat) : Finset (List (PlanArgument Prm)) :=
  ((Finset.univ : Finset (Fin order.length)).pi (argChoiceSet known a order j)).image
    fun f => List.ofFn (fun i => f i (Finset.mem_univ i))

/-- The finite query scope of C-D3.9 read off the query: the participation
schema set over policy-admitted affordances at identity input tuples and
identity result bindings, the declared labels over candidate argument tuples
whose result references lie in the query's reference window `Q.H` (the window
bounds references, not the trace length; Section 4 limits the action count),
the identity result domain, the exclusions, and the allocator maximum. -/
def queryScope (Q : Query R C Prm L A Au) : Scope R C Prm A :=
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
          (candidateArgs Q.known a (Q.schemas a).inputOrder Q.H).image
            (PlannedAction.mk a)
    resultDom := identities
    X := Q.X
    M := Q.M }

theorem mem_queryScope_schemas {Q : Query R C Prm L A Au} (a : A)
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

theorem mem_queryScope_acts {Q : Query R C Prm L A Au} (a : A)
    (ha : (Q.schemas a).mode ∈ Q.policy) (tuple : List (PlanArgument Prm))
    (ht : tuple ∈ candidateArgs Q.known a (Q.schemas a).inputOrder Q.H) :
    PlannedAction.mk a tuple ∈ (queryScope Q).acts := by
  unfold queryScope
  rw [Finset.mem_biUnion]
  exact ⟨⟨a, ha⟩, Finset.mem_univ _, Finset.mem_image.mpr ⟨tuple, ht, rfl⟩⟩

/-- A valid query's allocator maximum is the identity space `I` (C-D3.4),
so the scope maximum needs only the bound. -/
theorem hM_le [DecidableEq L] {Q : Query R C Prm L A Au} (hQ : Query.Valid Q) :
    (queryScope Q).M ≤ maxIdentity := hQ.maxLe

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
              exact ⟨r₀, hr,
                by rw [List.length_cons, List.length_cons, hlen]; omega⟩
      | missing i q => rw [ha] at h; exact absurd h (by rintro ⟨⟩)

theorem resolveAction_length {act : PlannedAction A Prm} {bnd : Bnd Prm}
    {vs : List Entity} (h : resolveAction act bnd = some vs) :
    vs.length = act.inputs.length := by
  unfold resolveAction at h
  obtain ⟨r₀, hr, hlen⟩ := foldr_values_length bnd act.inputs (some []) vs h
  have hr₀ : [] = r₀ := Option.some.inj hr
  subst hr₀
  rwa [List.length_nil, Nat.add_zero] at hlen

/-- C-T3.5 (soundness) at the query boundary: every trace the valid query's
schema-built registry and scope represent is a completed nominal trace. -/
theorem queryTraceSound [DecidableEq L] {Q : Query R C Prm L A Au} (hQ : Query.Valid Q)
    (idComp : C) (alias_of : R → Option C) (controls focus cont : R) (mark : C)
    (mt : R → RelMeta)
    {init : Observation R C} {initF : Entity}
    {steps : List (TraceStep R C Prm A)}
    (hr : repOk (registryOf cont mark Q.actor Q.auth Q.policy Q.schemas)
      (queryScope Q) idComp alias_of controls focus cont mark mt init initF steps) :
    NomTrace idComp alias_of controls focus cont mark mt init initF steps :=
  (cT3_5_trace_sound (hM_le hQ) idComp alias_of controls focus cont mark mt hr).1

set_option linter.unusedVariables false in
/-- C-T3.5 (completeness) at the query boundary: every completed nominal
trace within the query's scope whose steps are policy-admitted, whose declared
result values, resolved input values, and frontier choices lie in the query's
declared domains, whose planned labels are candidate tuples of the declared
arity, and whose schema correspondence, modeled applicability, and exclusion
checks pass at every position against that position's prefix store, is
represented by its canonical extension (`cT3_5_trace_canon`). Undeclared
result coordinates are unconstrained. The correspondence machinery itself
(cT3_5_trace_complete) needs no length bound; `hH` is the query's scope
condition that fixes which traces this statement covers, and the Section 4
planner enforces it during search. -/
theorem queryTraceComplete [DecidableEq L] {Q : Query R C Prm L A Au} (hQ : Query.Valid Q)
    (idComp : C) (alias_of : R → Option C) (controls focus cont : R) (mark : C)
    (mt : R → RelMeta)
    {init : Observation R C} {initF : Entity}
    {steps : List (TraceStep R C Prm A)}
    (hH : steps.length ≤ Q.H)
    (htr : NomTrace idComp alias_of controls focus cont mark mt init initF steps)
    (hmode : ∀ s ∈ steps, (Q.schemas s.act.affordance).mode ∈ Q.policy)
    (hβ : ∀ s ∈ steps, ∀ q ∈ (Q.schemas s.act.affordance).resultOrder,
      s.β q ∈ identities)
    (hFM : ∀ s ∈ steps, s.F' ≤ Q.M)
    (harity : ∀ s ∈ steps,
      s.act.inputs.length = (Q.schemas s.act.affordance).inputOrder.length)
    (hcand : ∀ s ∈ steps,
      s.act.inputs ∈ candidateArgs Q.known s.act.affordance
        (Q.schemas s.act.affordance).inputOrder Q.H)
    (hres : ∀ i (hi : i < steps.length) (vs : List Entity),
      resolveAction (getLt steps i hi).act
          (storeOfSteps (registryOf cont mark Q.actor Q.auth Q.policy Q.schemas)
            steps i) =
        some vs → (∀ v ∈ vs, v ∈ identities))
    (happ : ∀ i (hi : i < steps.length), ∃ vs,
      resolveAction (getLt steps i hi).act
          (storeOfSteps (registryOf cont mark Q.actor Q.auth Q.policy Q.schemas)
            steps i) =
        some vs ∧
        (getLt steps i hi).es =
          (registryOf cont mark Q.actor Q.auth Q.policy Q.schemas).effects
            (getLt steps i hi).act.affordance (getLt steps i hi).β vs ∧
        applicable (registryOf cont mark Q.actor Q.auth Q.policy Q.schemas)
          (getLt steps i hi).O Q.actor (getLt steps i hi).act vs ∧
        ¬Excluded Q.X
          ((getLt steps i hi).act.affordance, Q.actor, vs)) :
    repOk (registryOf cont mark Q.actor Q.auth Q.policy Q.schemas) (queryScope Q)
      idComp alias_of controls focus cont mark mt init initF
      (steps.map (canonStep (registryOf cont mark Q.actor Q.auth Q.policy Q.schemas))) := by
  have hloc := registryOf_slotLocal (cont := cont) (mark := mark) (actor := Q.actor)
    (auth := Q.auth) (policy := Q.policy) hQ.schemas
  have hσ : ∀ s ∈ steps, s.es ∈ (queryScope Q).schemas := by
    intro s hs
    obtain ⟨⟨i, hi⟩, hget⟩ := List.mem_iff_get (l := steps) |>.mp hs
    obtain rfl : getLt steps i hi = s := hget
    obtain ⟨vs, hresolve, hes, _, _⟩ := happ i hi
    set sig := (Q.schemas (getLt steps i hi).act.affordance).resultOrder
    rw [hes, hloc _ _ (canonExt sig (getLt steps i hi).β) vs
      fun q hq => (canonExt_of_mem hq).symm]
    refine mem_queryScope_schemas (getLt steps i hi).act.affordance
      (hmode _ (getLt_mem steps i hi)) vs _
      (hres i hi vs hresolve)
      ((resolveAction_length hresolve).trans
        (harity _ (getLt_mem steps i hi))) fun q => ?_
    by_cases hq : q ∈ sig
    · rw [canonExt_of_mem hq]
      exact hβ _ (getLt_mem steps i hi) q hq
    · simp only [canonExt, hq, ite_false, canonVal, identities, Finset.mem_Icc]
      exact ⟨le_rfl, Nat.zero_le _⟩
  have hact : ∀ s ∈ steps, s.act ∈ (queryScope Q).acts := by
    intro s hs
    exact mem_queryScope_acts s.act.affordance (hmode s hs) s.act.inputs
      (hcand s hs)
  exact cT3_5_trace_canon (registryOf_sigCovers hQ.schemas) hloc (hM_le hQ)
    idComp alias_of controls focus cont mark mt htr
    hσ hact hβ
    (fun s hs => hFM s hs) happ
    (fun s hs => decide_eq_true_iff.mpr (hmode s hs))

end Boundary

end L0

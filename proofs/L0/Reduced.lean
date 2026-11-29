/-
  Layer 0 reduced planning: D4.8, D4.9, and T4.6 of
  `docs/proofs/affordance-planning/04-bounded-planning.md` and
  `04-planning-proof.md`. Under C-T3.6's premises the search may enumerate
  only canonical successors: one frontier `F + |B|`, each Create parameter at
  its canonical slot, every other result value over the result domain. The
  planning entry point decides premise 1, runs the reduced search when it
  holds, and raises an error when it does not.

  A disagreement between these definitions and the specification is a bug in
  this file; the specification is ground truth.

  - D4.8 successors: `canonBeta`, `freeSlots`, `labelOutC`, the procedure
    `enumLabelC` (`enumLabelC_out`, `enumLabelC_atomic`), and its spec theorem
    `mem_labelOutC`
  - D4.8 Create order: `Schema.createOrder`, counted as `Schema.createOrderC`
  - D4.8 search: `PlanQuery.ifaceC`, `PlanQuery.modelC`; T4.6 `t4_6_sound`,
    `t4_6_noErr`, `t4_6_reduced`, `t4_6_complete`, `t4_6_meter`
  - D4.9 entry point: `PlanQuery.plan`, deciding `PlanQuery.namedBelowConds`;
    T4.6 `t4_6_plan_error`, `t4_6_plan`, `t4_6_plan_complete`, `t4_6_plan_meter`
-/
import L0.Canonical

set_option linter.unusedSectionVars false

namespace L0

/-! ## List facts -/

theorem dedup_map_of_injOn {α β : Type} [DecidableEq α] [DecidableEq β] {f : α → β} :
    ∀ {l : List α}, Set.InjOn f {a | a ∈ l} → (l.map f).dedup = l.dedup.map f
  | [], _ => rfl
  | a :: l, hf => by
      have hl : Set.InjOn f {b | b ∈ l} := fun x hx y hy =>
        hf (List.mem_cons_of_mem a hx) (List.mem_cons_of_mem a hy)
      by_cases ha : a ∈ l
      · rw [List.map_cons, List.dedup_cons_of_mem (List.mem_map_of_mem ha),
          List.dedup_cons_of_mem ha, dedup_map_of_injOn hl]
      · have hfa : f a ∉ l.map f := by
          intro h
          obtain ⟨b, hb, hfb⟩ := List.mem_map.mp h
          exact ha (hf List.mem_cons_self (List.mem_cons_of_mem a hb) hfb.symm ▸ hb)
        rw [List.map_cons, List.dedup_cons_of_notMem hfa, List.dedup_cons_of_notMem ha,
          List.map_cons, dedup_map_of_injOn hl]

/-- A list without repeats sends each member to its position after `F`. -/
theorem map_idxOf_eq_range' {α : Type} [DecidableEq α] :
    ∀ {l : List α}, l.Nodup → ∀ F : Nat, l.map (fun q => F + l.idxOf q) = List.range' F l.length
  | [], _, _ => rfl
  | a :: l, hnd, F => by
      obtain ⟨ha, hl⟩ := List.nodup_cons.mp hnd
      rw [List.map_cons, List.idxOf_cons_self, List.length_cons, List.range'_succ,
        ← map_idxOf_eq_range' hl (F + 1)]
      refine congrArg _ (List.map_congr_left fun q hq => ?_)
      rw [List.idxOf_cons_ne l (by rintro rfl; exact ha hq)]
      omega

section Successors

variable {R C Prm A : Type} [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq C]
  [DecidableEq Prm] [DecidableEq A]

/-! ## Create parameters -/

/-- The parameter a `Create` effect binds. -/
def ResolvedEffect.createParam : ResolvedEffect R C Prm → Option Prm
  | .create p => some p
  | _ => none

/-- The `Create` parameters of `es` in effect order, repeats kept. -/
def createList (es : List (ResolvedEffect R C Prm)) : List Prm :=
  es.filterMap ResolvedEffect.createParam

omit [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq C] [DecidableEq Prm] in
theorem createVals_eq_map (es : List (ResolvedEffect R C Prm)) (β : Prm → Entity) :
    createVals es β = (createList es).map β := by
  induction es with
  | nil => rfl
  | cons ef es ih =>
      cases ef <;> simp [createVals, createList, ResolvedEffect.createParam] at ih ⊢ <;> exact ih

omit [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq C] [DecidableEq Prm] in
theorem mem_createList {es : List (ResolvedEffect R C Prm)} {q : Prm} :
    q ∈ createList es ↔ ResolvedEffect.create q ∈ es := by
  unfold createList
  rw [List.mem_filterMap]
  constructor
  · rintro ⟨ef, hef, h⟩
    cases ef <;> simp [ResolvedEffect.createParam] at h
    exact h ▸ hef
  · exact fun h => ⟨_, h, rfl⟩

omit [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq C] [DecidableEq A] in
/-- `createSlots` under a binding injective on the Create parameters: the
parameters in their slot order, each bound by `β`. -/
theorem createSlots_eq_map (s : TraceStep R C Prm A)
    (hinj : Set.InjOn s.β (createParams s.es)) :
    createSlots s = (createList s.es).dedup.map s.β := by
  unfold createSlots
  rw [createVals_eq_map]
  exact dedup_map_of_injOn fun x hx y hy => hinj (mem_createList.mp hx) (mem_createList.mp hy)

/-! ## The canonical binding -/

/-- D4.8's binding: each Create parameter of the slot order `cq` takes its
canonical slot `F + i` at its position `i`, and every other parameter takes
`g`. -/
def canonBeta (F : Entity) (cq : List Prm) (g : Prm → Entity) : Prm → Entity :=
  fun q => if q ∈ cq then F + cq.idxOf q else g q

/-- The declared result slots of `sig` outside the slot order `cq`: their
values range over the result domain. -/
def freeSlots (sig cq : List Prm) : List Prm :=
  sig.filter (· ∉ cq)

omit [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq C] [DecidableEq A] in
theorem map_canonBeta {F : Entity} {cq : List Prm} (hnd : cq.Nodup) (g : Prm → Entity) :
    cq.map (canonBeta F cq g) = List.range' F cq.length := by
  rw [← map_idxOf_eq_range' hnd F]
  exact List.map_congr_left fun q hq => ite_eq_left hq

variable (reg : Registry R C Prm A) (sc : Scope R C Prm A) (ord : Order R C Prm A)
  (idComp : C) (alias_of : R → Option C) (controls focus cont : R) (mark : C) (mt : R → RelMeta)
  (O : Observation R C) (F : Entity) (bnd : Bnd Prm)

/-! ## The emitted list -/

/-- D4.8 at one label: its gate (`labelGate`), then, when the canonical
frontier `F + |cq|` is at most `M`, every binding of the free slots extended
by the canonical Create slots (`canonBeta`), at that frontier. `cps` gives
each affordance's Create slot order. -/
def labelOutC (cps : A → List Prm) (act : PlannedAction A Prm) : List (SuccTuple R C Prm A) :=
  labelGate reg sc O bnd act fun vs =>
    if F + (cps act.affordance).length ≤ sc.M then
      (betaList sc (freeSlots (reg.resultSig act.affordance) (cps act.affordance))).flatMap
        fun g => betaOut reg ord idComp alias_of controls focus cont mark mt O F act vs
          (F + (cps act.affordance).length) (canonBeta F (cps act.affordance) g)
    else []

/-! ## The charged procedure -/

variable {E V : Type} {m : Type → Type}

/-- D4.8's frontier and binding choice: charge the scan for the Create slot
order `cq` (`cqC`, its work and the order), then one unit for the canonical
frontier `F + |cq|` compared with `M`, then generate the bindings of the free
slots (`Ops.betaM`), with the consumer `k` at the canonical frontier and each
canonical binding. No other frontier or Create value is built or charged. -/
def Ops.canonBetaM (o : Ops E V m) {γ : Type} (sig : List Prm) (cqC : Nat × List Prm)
    (k : Entity → γ → (Prm → Entity) → m γ) (acc : γ) : m γ :=
  o.bind (o.call ⟨cqC.1, .ok cqC.2⟩) fun cq =>
  o.bind (o.call (Call.unit (decide (F + cq.length ≤ sc.M)))) fun ok =>
    if ok = true then
      o.betaM sc (freeSlots sig cq) (fun acc g => k (F + cq.length) acc (canonBeta F cq g)) acc
    else o.ret acc

/-- D4.8 at one label: C-D3.9's gate (`labelM`), then the Create-order scan,
the canonical frontier, and the bindings (`Ops.canonBetaM`), each binding tested and tabulated as in
C-D3.9 (`betaStep`). `cps` gives each affordance's Create slot order with the
work of the scan that finds it. -/
def enumLabelC (o : Ops E V m) (cps : A → Nat × List Prm) (acc : List (SuccTuple R C Prm A))
    (act : PlannedAction A Prm) : m (List (SuccTuple R C Prm A)) :=
  labelM reg sc O bnd o (fun vs acc =>
    o.canonBetaM sc F (reg.resultSig act.affordance) (cps act.affordance)
      (betaStep reg ord idComp alias_of controls focus cont mark mt O F o act vs) acc) acc act

/-! ### The uncut run emits the list -/

omit [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq C] [DecidableEq A] in
theorem canonBetaM_out {γ : Type} (sig : List Prm) (w : Nat) (cq : List Prm)
    (k : Entity → List γ → (Prm → Entity) → Run E V (List γ))
    (h : Entity → (Prm → Entity) → List γ) (hk : ∀ F' acc β, (k F' acc β).out = .ok (acc ++ h F' β))
    (acc : List γ) :
    ((runOps : Ops E V (Run E V)).canonBetaM sc F sig (w, cq) k acc).out =
      .ok (acc ++ if F + cq.length ≤ sc.M then
        (betaList sc (freeSlots sig cq)).flatMap fun g => h (F + cq.length) (canonBeta F cq g)
      else []) := by
  unfold Ops.canonBetaM
  rw [runOps_bind, runOps_call, runBind_of_ok rfl]
  dsimp only
  rw [runOps_bind, runOps_call, runBind_of_ok rfl]
  dsimp only
  by_cases hF : F + cq.length ≤ sc.M
  · rw [ite_eq_left (decide_eq_true hF), ite_eq_left hF]
    exact betaM_out sc _ (fun acc g => k (F + cq.length) acc (canonBeta F cq g))
      (fun g => h (F + cq.length) (canonBeta F cq g)) (fun acc g => hk _ acc _) acc
  · rw [ite_eq_right (by simpa using hF), ite_eq_right hF, List.append_nil]
    rfl

theorem enumLabelC_out (cps : A → Nat × List Prm) (acc : List (SuccTuple R C Prm A))
    (act : PlannedAction A Prm) :
    (enumLabelC reg sc ord idComp alias_of controls focus cont mark mt O F bnd
      (runOps : Ops E V (Run E V)) cps acc act).out =
      .ok (acc ++ labelOutC reg sc ord idComp alias_of controls focus cont mark mt O F bnd
        (fun a => (cps a).2) act) :=
  labelM_out reg sc O bnd _ _ (fun vs acc => canonBetaM_out sc F _ _ _ _ _
    (betaStep_out reg ord idComp alias_of controls focus cont mark mt O F act vs) acc) acc act

/-! ### The meter (D4.5) -/

omit [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq C] [DecidableEq A] in
theorem meterOf_canonBetaM {γ : Type} (sig : List Prm) (cqC : Nat × List Prm)
    (k : Entity → γ → (Prm → Entity) → Run E V γ) (acc : γ) :
    meterOf ((runOps : Ops E V (Run E V)).canonBetaM sc F sig cqC k acc) =
      (meterOps : Ops E V (Meter E)).canonBetaM sc F sig cqC
        (fun F' acc β => meterOf (k F' acc β)) acc := by
  simp only [Ops.canonBetaM, Ops.betaM, meterOf_bind, meterOf_call, meterOf_ite, meterOf_ret,
    meterOf_funsM]

theorem meterOf_enumLabelC (cps : A → Nat × List Prm) (acc : List (SuccTuple R C Prm A))
    (act : PlannedAction A Prm) :
    meterOf (enumLabelC reg sc ord idComp alias_of controls focus cont mark mt O F bnd
      (runOps : Ops E V (Run E V)) cps acc act) =
      enumLabelC reg sc ord idComp alias_of controls focus cont mark mt O F bnd
        (meterOps : Ops E V (Meter E)) cps acc act := by
  simp only [enumLabelC, meterOf_labelM, meterOf_canonBetaM, meterOf_betaStep]

/-- D4.5 (atomic call) for D4.8: one call charging the reduced procedure's
counted work meters exactly as the procedure charging each operation. -/
theorem enumLabelC_atomic (cps : A → Nat × List Prm) (acc : List (SuccTuple R C Prm A))
    (act : PlannedAction A Prm) :
    (meterOps : Ops E V (Meter E)).call
        ⟨(enumLabelC reg sc ord idComp alias_of controls focus cont mark mt O F bnd
            (runOps : Ops E V (Run E V)) cps acc act).work,
          (enumLabelC reg sc ord idComp alias_of controls focus cont mark mt O F bnd
            (runOps : Ops E V (Run E V)) cps acc act).out⟩ =
      enumLabelC reg sc ord idComp alias_of controls focus cont mark mt O F bnd
        (meterOps : Ops E V (Meter E)) cps acc act := by
  rw [meterOps_call_run, meterOf_enumLabelC]

/-! ### The emitted list is exactly the canonical part of C-D3.9's set -/

omit [Fintype R] [Fintype C] [DecidableEq R] [DecidableEq C] [DecidableEq Prm] in
theorem mem_labelGate {γ : Type} {act : PlannedAction A Prm} {inner : List Entity → List γ}
    {y : γ} :
    y ∈ labelGate reg sc O bnd act inner ↔ reg.modeAdmitted act.affordance = true ∧
      ∃ vs, resolveAction act bnd = some vs ∧
        (applicable reg O sc.actor act vs ∧ ¬Excluded sc.X (act.affordance, sc.actor, vs)) ∧
        y ∈ inner vs := by
  unfold labelGate
  by_cases hm : reg.modeAdmitted act.affordance = true
  · rw [ite_eq_left hm]
    cases resolveAction act bnd with
    | none => simp [hm]
    | some vs =>
        simp only [Option.elim]
        split_ifs with ha <;> simp [hm, ha]
  · simp [hm]

omit [DecidableEq A] in
/-- The shape of what one binding emits: its schema, label, binding, and
frontier choice, after its binding and certificate test passed. -/
theorem betaOut_shape {act : PlannedAction A Prm} {vs : List Entity} {F' : Entity}
    {β : Prm → Entity} {y : SuccTuple R C Prm A}
    (hy : y ∈ betaOut reg ord idComp alias_of controls focus cont mark mt O F act vs F' β) :
    (NominalInputs (reg.effects act.affordance β vs) O
        (traceBOf (reg.effects act.affordance β vs) β) β F ∧
      traceBOf (reg.effects act.affordance β vs) β ⊆ Issued F F') ∧
      y.1 = reg.effects act.affordance β vs ∧ y.2.1 = act ∧ y.2.2.1 = β ∧ y.2.2.2.2 = F' := by
  unfold betaOut at hy
  split_ifs at hy with hb
  swap
  · exact absurd hy (by simp)
  obtain ⟨t, -, hy⟩ := List.mem_flatMap.mp hy
  unfold tabOut at hy
  split_ifs at hy
  swap
  · exact absurd hy (by simp)
  rw [List.mem_singleton] at hy
  subst hy
  exact ⟨hb, rfl, rfl, rfl, rfl⟩

/-- At one label's inputs, the canonical bindings are exactly the C-D3.9
bindings whose step is canonical. `cq` is the Create slot order of every
resolution (`hcq`), each Create parameter is declared (`hcov`), and every
identity below `M` is in the result domain (`hdom`). -/
theorem mem_canonInner {act : PlannedAction A Prm} {vs : List Entity} {cq : List Prm}
    (hcov : reg.SigCovers) (hdom : ∀ v < sc.M, v ∈ sc.resultDom)
    (hcq : ∀ β, (createList (reg.effects act.affordance β vs)).dedup = cq)
    (y : SuccTuple R C Prm A) :
    (y ∈ if F + cq.length ≤ sc.M then
        (betaList sc (freeSlots (reg.resultSig act.affordance) cq)).flatMap fun g =>
          betaOut reg ord idComp alias_of controls focus cont mark mt O F act vs
            (F + cq.length) (canonBeta F cq g)
      else []) ↔
      (y ∈ (frontiers F sc.M).flatMap fun F' =>
          (betaList sc (reg.resultSig act.affordance)).flatMap
            (betaOut reg ord idComp alias_of controls focus cont mark mt O F act vs F')) ∧
        (⟨y.2.1, y.1, y.2.2.1, O, y.2.2.2.1, F, y.2.2.2.2⟩ : TraceStep R C Prm A).Canonical := by
  have hnd : cq.Nodup := hcq (fun _ => canonVal) ▸ List.nodup_dedup _
  have hsig : ∀ q ∈ cq, q ∈ reg.resultSig act.affordance := fun q hq => by
    rw [← hcq (fun _ => canonVal)] at hq
    exact hcov _ _ _ _ (mem_createList.mp (List.dedup_subset _ hq))
  -- A step of a binding that passed its test has `createSlots = cq.map β`.
  have hslots : ∀ β, Set.InjOn β (createParams (reg.effects act.affordance β vs)) →
      ∀ O' F', createSlots (⟨act, reg.effects act.affordance β vs, β, O, O', F, F'⟩ :
        TraceStep R C Prm A) = cq.map β := fun β hinj O' F' => by
    rw [createSlots_eq_map _ hinj]
    exact congrArg (List.map β) (hcq β)
  constructor
  · intro hy
    split_ifs at hy with hF
    swap
    · exact absurd hy (by simp)
    obtain ⟨g, hg, hy⟩ := List.mem_flatMap.mp hy
    obtain ⟨hb, h1, h2, h3, h4⟩ := betaOut_shape reg ord idComp alias_of controls focus cont mark
      mt O F hy
    obtain ⟨hgd, hgc⟩ := (mem_betaList g).mp hg
    have hβ : canonBeta F cq g ∈ betaList sc (reg.resultSig act.affordance) := by
      refine (mem_betaList _).mpr ⟨fun q hq => ?_, funext fun q => ?_⟩
      · by_cases hqc : q ∈ cq
        · rw [canonBeta, ite_eq_left hqc]
          exact hdom (F + cq.idxOf q) (by
            have := List.idxOf_lt_length_iff.mpr hqc
            simp only [Entity] at hF ⊢
            omega)
        · rw [canonBeta, ite_eq_right hqc]
          exact hgd q (List.mem_filter.mpr ⟨hq, by simpa using hqc⟩)
      · by_cases hq : q ∈ reg.resultSig act.affordance
        · exact canonExt_of_mem hq
        · have hqc : q ∉ cq := fun h => hq (hsig q h)
          have hqf : q ∉ freeSlots (reg.resultSig act.affordance) cq := fun h =>
            hq (List.mem_filter.mp h).1
          rw [canonExt, ite_eq_right hq, canonBeta, ite_eq_right hqc, ← hgc, canonExt,
            ite_eq_right hqf]
    refine ⟨List.mem_flatMap.mpr ⟨F + cq.length, mem_frontiers.mpr ⟨Nat.le_add_right _ _, hF⟩,
      List.mem_flatMap.mpr ⟨_, hβ, hy⟩⟩, ?_⟩
    obtain ⟨es, a', β', O', F'⟩ := y
    dsimp only at h1 h2 h3 h4 ⊢
    subst es a' β' F'
    unfold TraceStep.Canonical
    rw [hslots _ hb.1.2.2.2, List.length_map, map_canonBeta hnd]
    exact ⟨rfl, rfl⟩
  · rintro ⟨hy, hcan⟩
    obtain ⟨F', hF', hy⟩ := List.mem_flatMap.mp hy
    obtain ⟨β, hβ, hy⟩ := List.mem_flatMap.mp hy
    obtain ⟨hb, h1, h2, h3, h4⟩ := betaOut_shape reg ord idComp alias_of controls focus cont mark
      mt O F hy
    obtain ⟨hβd, hβc⟩ := (mem_betaList β).mp hβ
    obtain ⟨es, a', β', O', F''⟩ := y
    dsimp only at h1 h2 h3 h4 hcan
    subst es a' β' F''
    unfold TraceStep.Canonical at hcan
    dsimp only at hcan
    rw [hslots _ hb.1.2.2.2, List.length_map, ← map_canonBeta hnd (fun _ => canonVal)] at hcan
    obtain ⟨hFF, hmap⟩ := hcan
    have hval : ∀ q ∈ cq, β q = F + cq.idxOf q := fun q hq => by
      have := (List.map_inj_left.mp hmap) q hq
      rwa [canonBeta, ite_eq_left hq] at this
    have hgb : canonBeta F cq (canonExt (freeSlots (reg.resultSig act.affordance) cq) β) = β := by
      funext q
      by_cases hqc : q ∈ cq
      · rw [canonBeta, ite_eq_left hqc, hval q hqc]
      · rw [canonBeta, ite_eq_right hqc]
        by_cases hq : q ∈ reg.resultSig act.affordance
        · exact canonExt_of_mem (List.mem_filter.mpr ⟨hq, by simpa using hqc⟩)
        · have hqf : q ∉ freeSlots (reg.resultSig act.affordance) cq := fun h =>
            hq (List.mem_filter.mp h).1
          rw [canonExt, ite_eq_right hqf, ← hβc, canonExt, ite_eq_right hq]
    have hF : F + cq.length ≤ sc.M := hFF ▸ (mem_frontiers.mp hF').2
    rw [ite_eq_left hF]
    refine List.mem_flatMap.mpr ⟨canonExt (freeSlots (reg.resultSig act.affordance) cq) β,
      (mem_betaList _).mpr ⟨fun q hq => ?_, canonExt_canonExt _ _⟩, ?_⟩
    · rw [canonExt_of_mem hq]
      exact hβd q (List.mem_filter.mp hq).1
    · rw [hgb, ← hFF]
      exact hy

/-- D4.8 at one label (the reduced C-D3.9): for a label of the scope, the
procedure's output is exactly the label's part of the enumerated successor
set whose step is canonical (C-T3.6). -/
theorem mem_labelOutC (hord : ord.Covers sc) (hsc : sc.SchemasCover reg) (hcov : reg.SigCovers)
    (hdom : ∀ v < sc.M, v ∈ sc.resultDom) {cps : A → List Prm}
    (hcq : ∀ a β vs, (createList (reg.effects a β vs)).dedup = cps a)
    {act : PlannedAction A Prm} (hact : act ∈ sc.acts) (y : SuccTuple R C Prm A) :
    y ∈ labelOutC reg sc ord idComp alias_of controls focus cont mark mt O F bnd cps act ↔
      (y ∈ succSetL reg sc idComp alias_of controls focus cont mark mt O F bnd ∧ y.2.1 = act) ∧
        (⟨y.2.1, y.1, y.2.2.1, O, y.2.2.2.1, F, y.2.2.2.2⟩ : TraceStep R C Prm A).Canonical := by
  rw [← mem_labelOut reg sc ord idComp alias_of controls focus cont mark mt O F bnd hord hsc hact,
    labelOutC, labelOut, mem_labelGate, mem_labelGate]
  constructor
  · rintro ⟨hm, vs, hres, happ, hy⟩
    obtain ⟨hy, hc⟩ := (mem_canonInner reg sc ord idComp alias_of controls focus cont mark mt O F
      hcov hdom (fun β => hcq act.affordance β vs) y).mp hy
    exact ⟨⟨hm, vs, hres, happ, hy⟩, hc⟩
  · rintro ⟨⟨hm, vs, hres, happ, hy⟩, hc⟩
    exact ⟨hm, vs, hres, happ, (mem_canonInner reg sc ord idComp alias_of controls focus cont mark
      mt O F hcov hdom (fun β => hcq act.affordance β vs) y).mpr ⟨hy, hc⟩⟩

end Successors

/-! ## D4.8 at a planning query -/

section Search

variable {R C Prm L A Au : Type} [Fintype R] [Fintype C] [Fintype Prm] [Fintype A]
  [DecidableEq R] [DecidableEq C] [DecidableEq Prm] [DecidableEq L] [DecidableEq A]

/-- The parameter a schema's `Create` effect binds. -/
def Effect.createParam {P L R C Prm : Type} : Effect P L R C Prm → Option Prm
  | .create p => some p
  | _ => none

/-- A schema's Create slot order: its `Create` parameters, each once, in the
order of their last `Create` effect (`createSlots`). -/
def Schema.createOrder (α : Schema R C Prm L Au) : List Prm :=
  (α.effectList.filterMap Effect.createParam).dedup

/-- `createOrder` counted (D4.5): one unit per effect scanned, with the
order. -/
def Schema.createOrderC (α : Schema R C Prm L Au) : Nat × List Prm :=
  (α.effectList.length, α.createOrder)

omit [Fintype R] [Fintype C] [Fintype Prm] [Fintype A] [DecidableEq R] [DecidableEq C]
  [DecidableEq L] [DecidableEq A] in
/-- Resolution keeps each `Create` parameter, so a schema's slot order is the
slot order of every resolution. -/
theorem createList_resolveEffects (α : Schema R C Prm L Au) (actor : Entity) (vs : List Entity)
    (β : Prm → Entity) :
    (createList (resolveEffects α actor vs β)).dedup = α.createOrder := by
  unfold createList resolveEffects Schema.createOrder
  rw [List.filterMap_map]
  congr 2
  funext ef
  cases ef <;> rfl

variable (Q : PlanQuery R C Prm L A Au)

/-- D4.8 at a node and label, run uncut: its charged work and its emitted
tuples. -/
noncomputable def PlanQuery.postRunC (x : PNode R C Prm A) (a : PlannedAction A Prm) :
    Run PlanErr Unit (List (SuccTuple R C Prm A)) :=
  enumLabelC Q.reg Q.scope Q.ord Q.native.idComp Q.native.alias_of Q.native.controls
    Q.native.focus Q.native.containment Q.native.marker Q.native.mt (Q.curO x) (Q.curF x)
    (Q.bnd x) runOps (fun a => (Q.schemas a).createOrderC) [] a

/-- D4.8's successors listed: the nodes the reduced procedure's tuples extend
`x` to. -/
noncomputable def PlanQuery.postListC (x : PNode R C Prm A)
    (a : PlannedAction A Prm) : List (PNode R C Prm A) :=
  (labelOutC Q.reg Q.scope Q.ord Q.native.idComp Q.native.alias_of Q.native.controls
    Q.native.focus Q.native.containment Q.native.marker Q.native.mt (Q.curO x) (Q.curF x)
    (Q.bnd x) (fun a => (Q.schemas a).createOrder) a).map fun t => x ++ [Q.stepOf x t]

/-- D4.8's callbacks: D4.6's, with `post` charging and returning the reduced
procedure (`enumLabelC`, `enumLabelC_atomic`). -/
noncomputable def PlanQuery.ifaceC :
    Iface PlanErr (PNode R C Prm A) (PlannedAction A Prm) :=
  { Q.iface with
    post := fun x a => ⟨(Q.postRunC x a).work,
      (Q.postRunC x a).out.map (List.map fun t => x ++ [Q.stepOf x t])⟩ }

/-- The search graph D4.8 explores: D4.2's, with validity strengthened by
C-T3.6 premise 1 and each edge restricted to a canonical step. -/
def PlanQuery.modelC : Model (PNode R C Prm A) (PlannedAction A Prm) :=
  { Q.model with
    valid := Q.Valid ∧ Q.NamedBelow
    edge := fun x a y => ∃ t ∈ Q.succ x, t.2.1 = a ∧ (Q.stepOf x t).Canonical ∧
      y = x ++ [Q.stepOf x t] }

variable {Q}

theorem PlanQuery.postC_out (x : PNode R C Prm A) (a : PlannedAction A Prm) :
    (Q.ifaceC.post x a).out = .ok (Q.postListC x a) := by
  show Except.map _ (Q.postRunC x a).out = _
  rw [PlanQuery.postRunC, enumLabelC_out, List.nil_append]
  rfl

/-- D4.8 at a node: for a label of the query, the reduced procedure's nodes
are exactly the reduced model's successors. -/
theorem PlanQuery.mem_postListC (hQ : Q.Valid) {x : PNode R C Prm A} {a : PlannedAction A Prm}
    (ha : a ∈ Q.scope.acts) {y : PNode R C Prm A} :
    y ∈ Q.postListC x a ↔ Q.modelC.edge x a y := by
  have hdom : ∀ v < Q.scope.M, v ∈ Q.scope.resultDom := fun v hv =>
    Finset.mem_Icc.mpr ⟨Nat.zero_le _, (le_of_lt hv).trans hQ.1.query.maxLe⟩
  have hmem := mem_labelOutC Q.reg Q.scope Q.ord Q.native.idComp Q.native.alias_of
    Q.native.controls Q.native.focus Q.native.containment Q.native.marker Q.native.mt
    (Q.curO x) (Q.curF x) (Q.bnd x) Q.ord_covers Q.scope_schemasCover
    (registryOf_sigCovers hQ.1.query.schemas) hdom
    (fun a β vs => createList_resolveEffects (Q.schemas a) Q.actor vs β) ha
  unfold PlanQuery.postListC
  rw [List.mem_map]
  constructor
  · rintro ⟨t, ht, rfl⟩
    obtain ⟨⟨hs, hact⟩, hc⟩ := (hmem t).mp ht
    exact ⟨t, hs, hact, hc, rfl⟩
  · rintro ⟨t, hs, hact, hc, rfl⟩
    exact ⟨t, (hmem t).mpr ⟨⟨hs, hact⟩, hc⟩, rfl⟩

/-- T4.6 (callbacks): over a valid query whose named identities lie below the
root frontier, the reduced interface answers the reduced model. -/
theorem t4_6_sound (hQ : Q.Valid) (hN : Q.NamedBelow) : Sound Q.ifaceC Q.modelC where
  validate _ := ⟨hQ, hN⟩
  goal := (t4_1_sound hQ).goal
  labels := (t4_1_sound hQ).labels
  post x a ys happ h y := by
    rw [PlanQuery.postC_out, Except.ok.injEq] at h
    subst h
    exact PlanQuery.mem_postListC hQ happ.1
  weight := (t4_1_sound hQ).weight

/-- T4.6 (no operational error): over a valid query, every reduced call
returns. -/
theorem t4_6_noErr (hQ : Q.Valid) : NoErr Q.ifaceC where
  validate := (t4_1_noErr hQ).validate
  goal := (t4_1_noErr hQ).goal
  labels := (t4_1_noErr hQ).labels
  post x a := ⟨_, Q.postC_out x a⟩
  weight := (t4_1_noErr hQ).weight

/-! ### Reduced routes are the canonical routes of the model -/

theorem route_prefix :
    ∀ {x : PNode R C Prm A} {s : Trace (PNode R C Prm A) (PlannedAction A Prm)},
      Route Q.model x s → x <+: endOf x s
  | _, [], _ => List.prefix_refl _
  | _, (_, _) :: _, ⟨_, ⟨_, _, _, rfl⟩, hr⟩ =>
      (List.prefix_append _ _).trans (route_prefix hr)

theorem route_of_modelC :
    ∀ {x : PNode R C Prm A} {s : Trace (PNode R C Prm A) (PlannedAction A Prm)},
      Route Q.modelC x s → Route Q.model x s
  | _, [], _ => trivial
  | _, (_, _) :: _, ⟨ha, ⟨t, ht, hta, _, hy⟩, hr⟩ => ⟨ha, ⟨t, ht, hta, hy⟩, route_of_modelC hr⟩

theorem route_modelC :
    ∀ {x : PNode R C Prm A} {s : Trace (PNode R C Prm A) (PlannedAction A Prm)},
      Route Q.model x s → (∀ t ∈ endOf x s, t.Canonical) → Route Q.modelC x s
  | _, [], _, _ => trivial
  | x, (_, _) :: _, ⟨ha, ⟨t, ht, hta, rfl⟩, hr⟩, hc =>
      ⟨ha, ⟨t, ht, hta, hc _ ((route_prefix hr).subset
        (List.mem_append_right x List.mem_cons_self)), rfl⟩, route_modelC hr hc⟩

theorem canonical_of_modelC :
    ∀ {x : PNode R C Prm A} {s : Trace (PNode R C Prm A) (PlannedAction A Prm)},
      Route Q.modelC x s → (∀ t ∈ x, t.Canonical) → ∀ t ∈ endOf x s, t.Canonical
  | _, [], _, hx => hx
  | x, (_, _) :: s, ⟨_, ⟨t, _, _, hc, rfl⟩, hr⟩, hx => by
      show ∀ t' ∈ endOf (x ++ [Q.stepOf x t]) s, t'.Canonical
      exact canonical_of_modelC hr fun t' ht' => (List.mem_append.mp ht').elim (hx t')
        fun h => (List.mem_singleton.mp h) ▸ hc

theorem cost_modelC :
    ∀ (x : PNode R C Prm A) (s : Trace (PNode R C Prm A) (PlannedAction A Prm)),
      cost Q.modelC x s = cost Q.model x s
  | _, [] => rfl
  | _, (_, y) :: s => congrArg (_ + ·) (cost_modelC y s)

/-- T4.6: a completed reduced search is correct for the unreduced model.
Under a valid query whose named identities lie below the root frontier and
whose gates are blind to unnamed identities (C-T3.6), it returns no route
exactly when the unreduced model has no successful route within the horizon,
and a returned route is a successful unreduced route of canonical steps at its
exact cost, of minimum cost among all unreduced successful routes. -/
theorem t4_6_reduced (hQ : Q.Valid) (hN : Q.NamedBelow) (hG : Q.GateBlind)
    {r : Option (Trace (PNode R C Prm A) (PlannedAction A Prm) × Nat)}
    (h : (search runOps Q.ifaceC Q.H).out = .ok r) :
    (r = none ↔ ¬∃ s, Succ Q.model Q.H [] s) ∧
      ∀ tr c, r = some (tr, c) → Succ Q.model Q.H [] tr ∧ cost Q.model [] tr = c ∧
        (∀ t ∈ endOf [] tr, t.Canonical) ∧
        ∀ s, Succ Q.model Q.H [] s → c ≤ cost Q.model [] s := by
  obtain ⟨-, hnone, hsome⟩ := t4_4 (t4_6_sound hQ hN) h
  have hlift : ∀ s, Succ Q.model Q.H [] s →
      ∃ s', Succ Q.modelC Q.H [] s' ∧ cost Q.model [] s' = cost Q.model [] s := by
    intro s hs
    obtain ⟨s', ⟨hr, hl, hg⟩, -, -, hcost, hc⟩ := cT3_6_canonical hQ hN hG hs
    exact ⟨s', ⟨route_modelC hr hc, hl, hg⟩, hcost⟩
  refine ⟨hnone.trans (not_congr ⟨fun ⟨s, hr, hl, hg⟩ => ⟨s, route_of_modelC hr, hl, hg⟩,
    fun ⟨s, hs⟩ => (hlift s hs).imp fun _ h => h.1⟩), fun tr c hr => ?_⟩
  obtain ⟨⟨hrt, hl, hg⟩, hc, hmin⟩ := hsome tr c hr
  refine ⟨⟨route_of_modelC hrt, hl, hg⟩, (cost_modelC _ _).symm.trans hc,
    canonical_of_modelC hrt (by simp), fun s hs => ?_⟩
  obtain ⟨s', hs', hcost⟩ := hlift s hs
  exact (hmin s' hs').trans_eq ((cost_modelC _ _).trans hcost)

/-- T4.6 (complete traversal, T4.3 for D4.8): with no work cutoff, the
reduced search over such a query returns a semantic result. -/
theorem t4_6_complete (hQ : Q.Valid) (hN : Q.NamedBelow) :
    ∃ r, (search runOps Q.ifaceC Q.H).out = .ok r :=
  t4_3_complete (t4_6_sound hQ hN) (t4_6_noErr hQ) Q.H

/-- T4.6 (the meter, T4.5 for D4.8): with `B` units, the metered reduced
search is the uncut reduced search cut at `B`. -/
theorem t4_6_meter (B : Nat) :
    search meterOps Q.ifaceC Q.H B = meterOf (search runOps Q.ifaceC Q.H) B :=
  t4_5_meter Q.ifaceC Q.H B

/-! ## D4.9: the planning entry point -/

variable (Q) in
/-- D4.9: D4.1's validation (`iface.validate`), then C-T3.6 premise 1 decided
over its named pieces, one charged step per member of `namedBelowConds`,
raising `namedAboveFrontier` when it fails, then D4.6's traversal from the
root over D4.8's callbacks (`ifaceC`). -/
noncomputable def PlanQuery.plan {m : Type → Type}
    (o : Ops PlanErr (Trace (PNode R C Prm A) (PlannedAction A Prm)) m) :
    m (Option (Trace (PNode R C Prm A) (PlannedAction A Prm) × Nat)) :=
  o.bind (o.call Q.iface.validate) fun _ =>
  o.bind (o.call ⟨Multiset.card Q.namedBelowConds,
    if Q.NamedBelow then .ok () else .error .namedAboveFrontier⟩) fun _ =>
  visit o Q.ifaceC Q.H Q.iface.root 0 [] none

/-- On a valid query, D4.9 returns the outcome of D4.8's search when C-T3.6
premise 1 holds and `namedAboveFrontier` when it does not. -/
theorem PlanQuery.plan_out (hQ : Q.Valid) :
    (Q.plan runOps).out = if Q.NamedBelow then (search runOps Q.ifaceC Q.H).out
      else .error .namedAboveFrontier := by
  have hv := (t4_1_noErr hQ).validate
  unfold PlanQuery.plan
  rw [search_run, runOps_bind, runOps_call, runBind_of_ok hv, runOps_bind, runOps_call]
  by_cases hN : Q.NamedBelow
  · rw [ite_eq_left hN, ite_eq_left hN, runBind_of_ok (a := ()) rfl,
      runBind_of_ok (p := ⟨_, [], Q.ifaceC.validate.out⟩) hv]
    rfl
  · rw [ite_eq_right hN, ite_eq_right hN, runBind_of_error (e := .namedAboveFrontier) rfl]

/-- T4.6 for D4.9 (the error case): over a valid query, planning raises an
error exactly when C-T3.6 premise 1 fails, and that error is
`namedAboveFrontier`. -/
theorem t4_6_plan_error (hQ : Q.Valid) (e : PlanErr) :
    (Q.plan runOps).out = .error e ↔ ¬ Q.NamedBelow ∧ e = .namedAboveFrontier := by
  rw [PlanQuery.plan_out hQ]
  by_cases hN : Q.NamedBelow
  · obtain ⟨r, hr⟩ := t4_6_complete hQ hN
    rw [ite_eq_left hN, hr]
    exact ⟨fun h => (nomatch h), fun h => absurd hN h.1⟩
  · rw [ite_eq_right hN]
    exact ⟨fun h => ⟨hN, (Except.error.inj h).symm⟩, fun h => h.2 ▸ rfl⟩

/-- T4.6 for D4.9: a completed planning run is correct for the unreduced
model. Under a valid query whose gates are blind to unnamed identities, it
returns no route exactly when the model has no successful route within the
horizon, and a returned route is a successful route at its exact cost, of
minimum cost among all of them. A completed run met C-T3.6 premise 1
(`t4_6_plan_error`), so `t4_6_reduced` gives the statement. -/
theorem t4_6_plan (hQ : Q.Valid) (hG : Q.GateBlind)
    {r : Option (Trace (PNode R C Prm A) (PlannedAction A Prm) × Nat)}
    (h : (Q.plan runOps).out = .ok r) :
    (r = none ↔ ¬∃ s, Succ Q.model Q.H [] s) ∧
      ∀ tr c, r = some (tr, c) → Succ Q.model Q.H [] tr ∧ cost Q.model [] tr = c ∧
        ∀ s, Succ Q.model Q.H [] s → c ≤ cost Q.model [] s := by
  have hN : Q.NamedBelow := by
    by_contra hN
    rw [(t4_6_plan_error hQ _).mpr ⟨hN, rfl⟩] at h
    cases h
  rw [PlanQuery.plan_out hQ, ite_eq_left hN] at h
  obtain ⟨hnone, hsome⟩ := t4_6_reduced hQ hN hG h
  exact ⟨hnone, fun tr c hr => (hsome tr c hr).imp_right fun h => ⟨h.1, h.2.2⟩⟩

/-- T4.6 for D4.9 (complete traversal): with no work cutoff, planning over a
valid query that meets C-T3.6 premise 1 returns a semantic result. -/
theorem t4_6_plan_complete (hQ : Q.Valid) (hN : Q.NamedBelow) :
    ∃ r, (Q.plan runOps).out = .ok r := by
  rw [PlanQuery.plan_out hQ, ite_eq_left hN]
  exact t4_6_complete hQ hN

theorem meterOf_plan :
    meterOf (Q.plan runOps) = Q.plan meterOps := by
  simp only [PlanQuery.plan, meterOf_bind, meterOf_call, meterOf_visit]

/-- T4.6 for D4.9 (the meter, T4.5's shape): with `B` units, the metered
planning run is the uncut planning run cut at `B`. -/
theorem t4_6_plan_meter (B : Nat) :
    Q.plan meterOps B = meterOf (Q.plan runOps) B := by
  rw [meterOf_plan]

end Search

end L0

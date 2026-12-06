/-
  Layer 0 planning instantiation: the Section 1 through 3 model as the
  Section 4 search interface and the Section 5 reference validator, giving
  T4.1, T5.1, T5.4, and C1 (T6.1) of `docs/proofs/affordance-planning` over
  the model itself.

  A disagreement between these definitions and the specification is a bug in
  this file; the specification is ground truth.

  - D4.1 `PlanQuery`, `PlanQuery.Admitted`, `PlanQuery.Valid`, the procedure
    `PlanQuery.validB` (`PlanQuery.validB_iff`); D4.2 `PNode`, `PlanQuery.model`
  - C-T2.3 (Focus acyclicity) at a query `PlanQuery.cT2_3_focusAcyclic`
  - D4.6 `labels`: `PlanQuery.labelGen` over `PlanQuery.argChoices` and the
    node's references `PlanQuery.nodeRefs` (`PlanQuery.labels_atomic`,
    `PlanQuery.mem_labels`, `PlanQuery.mem_argTuples`); C-D3.9's schema
    membership at the query scope `PlanQuery.scope_schemasCover`
  - T4.1 `t4_1_sound`, `t4_1_noErr`, `t4_1_route_rep`, `t4_1_rep_route`,
    `t4_1_witness`, `t4_1_cover`
  - D5.1 `PlanQuery.dispatch`, `PlanQuery.firstFalseGuard`; T5.1 `t5_1`,
    `t5_1_faithful`; C-D1.7 `PlanQuery.cD1_7_reasons_unread`
  - D5.3's rebased witness `rebaseNode`, `PlanQuery.reroot`,
    `PlanQuery.rebases`
  - D5.2 `RawCommit`, `tupleVal`, `publish`, `PlanQuery.settle`,
    `PlanQuery.settle_arity`, `PlanQuery.settle_eq_committed`,
    `PlanQuery.settle_committed`, `PlanQuery.settle_refused`,
    `PlanQuery.settle_error`, `PlanQuery.settle_fresh`, `PlanQuery.root_fresh`,
    `PlanQuery.execute_extends`; D5.3 `PlanQuery.Supports`,
    `PlanQuery.d5_3_state_iff`, `PlanQuery.d5_3_support`
  - T5.4 `t5_4_frontier`
  - T6.1 `c1_route`, `c1`, `c1_quiet`
  - C-D3.7 `PlanQuery.N`, `traceB`, `PlanQuery.E`, `PlanQuery.W`,
    `PlanQuery.Relabeling`, `cD3_7_relabel`; C-T3.4 at a masked domain
    `cT3_4_formulas_masked`, `PlanQuery.cT3_4_goal`, `PlanQuery.cT3_4_guards`
-/
import L0.Traces
import L0.Enumeration
import L0.Exec

set_option linter.unusedSectionVars false

namespace L0

section Plan

variable {R C Prm L A Au : Type} [Fintype R] [Fintype C] [Fintype Prm] [Fintype A]
  [DecidableEq R] [DecidableEq C] [DecidableEq Prm] [DecidableEq L] [DecidableEq A]
  {cont : R} {mark : C}

/-- A planning query (D4.1): the Section 3 query, the native descriptors, the
goal with its context, fixed input bindings, and witness mask, the C-D3.8
weight function, and the initial observation and frontier. A root goal
declares no goal inputs (C-D1.2); declared inputs form the explicit goal
context, valued by `goalInputs`. -/
structure PlanQuery (R C Prm L A Au : Type) extends Query R C Prm L A Au where
  native : Native R C
  goalCtx : Context R C Prm
  goal : Formula Prm L R C
  goalInputs : Prm → Entity
  goalMask : Option (Finset Entity)
  weight : WeightFn A Prm
  init : Observation R C
  initF : Entity

variable (Q : PlanQuery R C Prm L A Au)

/-- The goal's fixed free bindings: the query actor and the declared goal
inputs. No formula position admits a result term. -/
def PlanQuery.goalEnv : Env Prm := ⟨Q.actor, Q.goalInputs, fun _ => Q.actor⟩

/-- The steps of D4.1's structural validation, which reads no state: the
Section 3 query's steps (`Query.validConds`, exclusions included), the goal's
admission steps in its context (`Formula.admitConds`), its fixed bindings'
(`Env.admitConds`), and the goal context's unique declarations
(`Context.validConds`, C-D1.6), and the registry's C-D1.3 native admission
steps: alias admission (`aliasConds`), no relation forward-component is `Id`
and distinct relations have distinct forward-components, and native kind
admission (`nativeKindConds`), containment and Controls are declared
acyclic. -/
def PlanQuery.admitConds : Multiset Check :=
  Q.toQuery.validConds + Formula.admitConds Q.goalCtx Q.goal +
    Env.admitConds Q.goalCtx Q.goalEnv + aliasConds Q.native.idComp Q.native.alias_of +
    Q.goalCtx.validConds + nativeKindConds Q.native.mt Q.native.containment Q.native.controls

/-- D4.1's structural validation: every step of `PlanQuery.admitConds`
passes. -/
def PlanQuery.Admitted : Prop :=
  Check.All Q.admitConds

/-- Query validity (D4.1): structural validation, and the initial observation
is coherent (C-D1.3) with a safe frontier (C-D3.4). -/
def PlanQuery.Valid : Prop :=
  Q.Admitted ∧
    Q.init.Coherent Q.native ∧ FrontierAt Q.initF Q.init

instance PlanQuery.Admitted.decidable : Decidable Q.Admitted :=
  inferInstanceAs (Decidable (Check.All _))

section AdmittedParts

variable {Q}

theorem PlanQuery.Admitted.query (h : Q.Admitted) : Q.toQuery.Valid :=
  h.mono fun _ hc => by simp only [PlanQuery.admitConds, Multiset.mem_add, hc, true_or]

theorem PlanQuery.Admitted.goalNodup (h : Q.Admitted) : Q.goal.locals.Nodup :=
  (all_nodupConds _).mp (h.mono fun _ hc => by
    simp only [PlanQuery.admitConds, Formula.admitConds, Multiset.mem_add, hc, true_or,
      or_true])

theorem PlanQuery.Admitted.goalWellScoped (h : Q.Admitted) : Q.goal.WellScoped :=
  Formula.wellScoped_of_scopeConds (h.mono fun _ hc => by
    simp only [PlanQuery.admitConds, Formula.admitConds, Multiset.mem_add, hc, true_or,
      or_true])

/-- C-D2.8: an admitted registry declares Controls acyclic. -/
theorem PlanQuery.Admitted.controlsAcyclic (h : Q.Admitted) :
    (Q.native.mt Q.native.controls).acyclic = true :=
  (h.mono (t := nativeKindConds Q.native.mt Q.native.containment Q.native.controls)
    fun _ hc => by simp only [PlanQuery.admitConds, Multiset.mem_add, hc, or_true]) _
    (Multiset.mem_cons_of_mem (Multiset.mem_singleton_self _))

end AdmittedParts

/-! ## The D4.1 validation procedure

`Coherent` quantifies over every identity through total read functions, so no
procedure decides it for an arbitrary observation. On a supported observation
(O1: every read at a nonlive identity is absent) it is equivalent to the same
checks over the finite live set, which are decided without `Classical`. -/

/-- The steps of `Observation.Coherent` over the live set (C-D1.3), per live
identity `e`: its target in each relation is live, it does not return to
itself within `live.card` containment steps, it lies in `I`, its Id read
agrees with liveness, its Focus target `t`, when set, has `t ≠ e` and a
Controls walk of between 1 and `live.card` steps from `t` to `e`, its
forward-component read in each aliased relation agrees with that relation,
and it does not return to itself within `live.card` steps of each other
registered acyclic relation. -/
def Observation.coherentConds (N : Native R C) (O : Observation R C) : Multiset Check :=
  O.live.val.bind fun e =>
    (Finset.univ : Finset R).val.map (fun r =>
        ⟨(O.relTarget r e).all (fun t => decide (t ∈ O.live)) = true⟩) +
      (Finset.Icc 1 O.live.card).val.map
        (fun n => ⟨nth (O.containerOf N.containment) n e ≠ some e⟩) +
      (⟨e ≤ maxIdentity⟩ ::ₘ ⟨O.componentRead N.idComp e = true⟩ ::ₘ
        ⟨(O.relTarget N.focus e).all (fun (t : Entity) => decide (t ≠ e ∧
          ∃ n ∈ Finset.Icc (1 : Nat) O.live.card,
            nth (O.relTarget N.controls) n t = some e)) = true⟩ ::ₘ
        ((Finset.univ.filter fun r => (N.alias_of r).isSome = true).val.map (fun r =>
            ⟨∀ c, N.alias_of r = some c →
              O.componentRead c e = (O.relTarget r e).isSome⟩) +
          (Finset.univ.filter fun r => (N.mt r).acyclic = true ∧ r ≠ N.containment).val.bind
            fun r => (Finset.Icc 1 O.live.card).val.map fun n =>
              ⟨nth (O.relTarget r) n e ≠ some e⟩))

/-- `Observation.Coherent` decided over the live set (C-D1.3): every step of
`Observation.coherentConds` passes. -/
def Observation.CoherentOnLive (N : Native R C) (O : Observation R C) : Prop :=
  Check.All (O.coherentConds N)

instance Observation.CoherentOnLive.decidable (N : Native R C) (O : Observation R C) :
    Decidable (O.CoherentOnLive N) :=
  inferInstanceAs (Decidable (Check.All _))

theorem Observation.coherentOnLive_iff {N : Native R C} {O : Observation R C}
    (hS : O.Supported) : O.CoherentOnLive N ↔ O.Coherent N := by
  have hsteps : O.CoherentOnLive N ↔
      (∀ r, ∀ e ∈ O.live, (O.relTarget r e).all (fun t => decide (t ∈ O.live)) = true) ∧
      (∀ e ∈ O.live, ∀ n ∈ Finset.Icc 1 O.live.card,
        nth (O.containerOf N.containment) n e ≠ some e) ∧
      (∀ e ∈ O.live, e ≤ maxIdentity) ∧
      (∀ i ∈ O.live, O.componentRead N.idComp i = true) ∧
      (∀ r c, N.alias_of r = some c → ∀ i ∈ O.live,
        O.componentRead c i = (O.relTarget r i).isSome) ∧
      (∀ r, (N.mt r).acyclic = true → r ≠ N.containment → ∀ e ∈ O.live,
        ∀ n ∈ Finset.Icc 1 O.live.card, nth (O.relTarget r) n e ≠ some e) ∧
      ∀ s ∈ O.live, (O.relTarget N.focus s).all (fun (t : Entity) => decide (t ≠ s ∧
        ∃ n ∈ Finset.Icc (1 : Nat) O.live.card, nth (O.relTarget N.controls) n t = some s)) =
        true := by
    simp only [Observation.CoherentOnLive, Observation.coherentConds, Check.all_bind,
      Check.all_add, Check.all_cons, Check.all_map, Finset.mem_val, Finset.mem_univ,
      Finset.mem_filter, true_and, forall_const, and_imp]
    constructor
    · intro h
      exact ⟨fun r e he => (h e he).1.1 r, fun e he => (h e he).1.2,
        fun e he => (h e he).2.1, fun e he => (h e he).2.2.1,
        fun r c hrc e he => (h e he).2.2.2.2.1 r (by simp [hrc]) c hrc,
        fun r hr hc e he => (h e he).2.2.2.2.2 r hr hc, fun e he => (h e he).2.2.2.1⟩
    · rintro ⟨htgt, hcyc, hid, hidr, hfwd, hreg, hfoc⟩ e he
      exact ⟨⟨fun r => htgt r e he, hcyc e he⟩, hid e he, hidr e he, hfoc e he,
        fun r _ c hrc => hfwd r c hrc e he, fun r hr hc => hreg r hr hc e he⟩
  rw [hsteps]
  obtain ⟨hds, hdc⟩ := hS
  have hacy : O.containmentAcyclic N.containment ↔
      ∀ e ∈ O.live, ∀ n ∈ Finset.Icc 1 O.live.card,
        nth (O.containerOf N.containment) n e ≠ some e :=
    graphAcyclic_iff_bounded (hds N.containment)
  constructor
  · rintro ⟨htgt, hcyc, hid, hidr, hfwd, hreg, hfoc⟩
    refine ⟨⟨fun r e t h => ?_, hds, hdc, hacy.mpr hcyc⟩, fun e he => ?_,
      fun i => ?_, fun r c i hrc => ?_,
      fun r hr hc => (graphAcyclic_iff_bounded (hds r)).mpr (hreg r hr hc),
      fun s t h => ?_⟩
    · by_cases he : e ∈ O.live
      · have := htgt r e he
        rw [h] at this
        simpa using this
      · rw [hds r e he] at h
        exact absurd h (by simp)
    · exact Finset.mem_Icc.mpr ⟨Nat.zero_le e, hid e he⟩
    · by_cases hi : i ∈ O.live
      · simp [hidr i hi, hi]
      · simpa [hi] using hdc N.idComp i hi
    · by_cases hi : i ∈ O.live
      · exact hfwd r c hrc i hi
      · simp [hds r i hi, hdc c i hi]
    · by_cases hs : s ∈ O.live
      · have hst := hfoc s hs
        rw [h, Option.all_some, decide_eq_true_iff] at hst
        exact ⟨hst.1, (graphReach_iff_bounded (hds N.controls)).mpr hst.2⟩
      · rw [hds N.focus s hs] at h
        exact absurd h (by simp)
  · intro h
    refine ⟨fun r e _ => ?_, hacy.mp h.valid.acyclic,
      fun e he => (Finset.mem_Icc.mp (h.liveIdentities he)).2,
      fun i hi => by simpa [hi] using h.idRead i,
      fun r c hrc i _ => h.forwardRead r c i hrc,
      fun r hr hc => (graphAcyclic_iff_bounded (hds r)).mp (h.acyclic r hr hc),
      fun s _ => ?_⟩
    · rcases ht : O.relTarget r e with _ | t
      · rfl
      · simpa using h.valid.liveTargets r e t ht
    · rcases ht : O.relTarget N.focus s with _ | t
      · rfl
      · obtain ⟨hne, hgr⟩ := h.focusValid s t ht
        rw [Option.all_some, decide_eq_true_iff]
        exact ⟨hne, (graphReach_iff_bounded (hds N.controls)).mp hgr⟩

/-- D4.1 validation decided over finite data: structural validation,
coherence over the live set, and the frontier. -/
abbrev PlanQuery.ValidOnLive : Prop :=
  Q.Admitted ∧ Q.init.CoherentOnLive Q.native ∧
    FrontierAt Q.initF Q.init

/-- The D4.1 validation procedure. -/
def PlanQuery.validB : Bool := decide Q.ValidOnLive

theorem PlanQuery.validB_iff (hS : Q.init.Supported) : Q.validB = true ↔ Q.Valid := by
  rw [PlanQuery.validB, decide_eq_true_iff]
  exact and_congr_right' (and_congr_left' (Observation.coherentOnLive_iff hS))

/-- The observation reads of the coherence steps (`coherentConds`, D4.5):
per live identity, its target in each relation and that target's liveness,
the reads of its bounded containment acyclicity test with every prefix walk
read anew (`cycleReads`), its Id read, the component and relation reads of
each aliased relation, the reads of its acyclicity test in each other
registered acyclic relation (`cycleReads`), and its Focus read with, when it
is set to a target other than itself, the reads of the bounded Controls
reachability test from the target (`reachReads`). -/
noncomputable def PlanQuery.validReads : Nat :=
  ((Q.init.live.sort (· ≤ ·)).map fun e =>
    ((Finset.univ : Finset R).toList.map fun r =>
        1 + if (Q.init.relTarget r e).isSome then 1 else 0).sum +
      cycleReads (Q.init.containerOf Q.native.containment) Q.init.live.card e + 1 +
      2 * ((Finset.univ : Finset R).toList.filter fun r =>
        (Q.native.alias_of r).isSome).length +
      (((Finset.univ : Finset R).toList.filter fun r =>
        (Q.native.mt r).acyclic && decide (r ≠ Q.native.containment)).map fun r =>
          cycleReads (Q.init.relTarget r) Q.init.live.card e).sum +
      1 + (Q.init.relTarget Q.native.focus e).elim 0 fun t =>
        if t = e then 0
        else reachReads (Q.init.relTarget Q.native.controls) Q.init.live.card t e).sum

theorem PlanQuery.Valid.supported {Q : PlanQuery R C Prm L A Au} (h : Q.Valid) :
    Q.init.Supported :=
  h.2.1.supported

noncomputable def PlanQuery.reg : Registry R C Prm A :=
  registryOf Q.native.containment Q.native.marker Q.actor Q.auth Q.policy Q.schemas

def PlanQuery.scope : Scope R C Prm A := queryScope Q.toQuery

/-! ## Nodes and the modeled search graph (D4.2, D4.3) -/

/-- A search node (D4.2): the represented trace from the root. Its
observation, frontier, store, and labeled prefix are read off the steps;
it also keeps each step's resolved effects and result binding. -/
abbrev PNode (R C Prm A : Type) := List (TraceStep R C Prm A)

/-- The observation after a step list from `i`. -/
def lastO : Observation R C → List (TraceStep R C Prm A) → Observation R C
  | i, [] => i
  | _, s :: rest => lastO s.O' rest

/-- The frontier after a step list from `f`. -/
def lastF : Entity → List (TraceStep R C Prm A) → Entity
  | f, [] => f
  | _, s :: rest => lastF s.F' rest

theorem lastO_snoc (i : Observation R C) :
    ∀ (x : List (TraceStep R C Prm A)) (s : TraceStep R C Prm A),
      lastO i (x ++ [s]) = s.O'
  | [], _ => rfl
  | y :: x, s => lastO_snoc y.O' x s

theorem lastF_snoc (f : Entity) :
    ∀ (x : List (TraceStep R C Prm A)) (s : TraceStep R C Prm A),
      lastF f (x ++ [s]) = s.F'
  | [], _ => rfl
  | y :: x, s => lastF_snoc y.F' x s

def PlanQuery.curO (x : PNode R C Prm A) : Observation R C := lastO Q.init x

def PlanQuery.curF (x : PNode R C Prm A) : Entity := lastF Q.initF x

/-- The node's result store (C-D3.2). -/
noncomputable def PlanQuery.bnd (x : PNode R C Prm A) : Bnd Prm :=
  storeOfSteps Q.reg x x.length

/-- The planned labels of a node. -/
def labelsOf (x : PNode R C Prm A) : List (PlannedAction A Prm) :=
  x.map (·.act)

/-- The C-D3.9 accepted successors at a node, as emitted tuples. -/
def PlanQuery.succ (x : PNode R C Prm A) :
    Set (List (ResolvedEffect R C Prm) × PlannedAction A Prm × (Prm → Entity) ×
      Observation R C × Entity) :=
  succSetL Q.reg Q.scope Q.native.idComp Q.native.alias_of Q.native.controls
    Q.native.focus Q.native.containment Q.native.marker Q.native.mt (Q.curO x) (Q.curF x) (Q.bnd x)

/-- The step an emitted tuple adds at a node. -/
def PlanQuery.stepOf (x : PNode R C Prm A)
    (t : List (ResolvedEffect R C Prm) × PlannedAction A Prm × (Prm → Entity) ×
      Observation R C × Entity) : TraceStep R C Prm A :=
  ⟨t.2.1, t.1, t.2.2.1, Q.curO x, t.2.2.2.1, Q.curF x, t.2.2.2.2⟩

/-- The tests D4.2 applies to a label at a node: its mode is admitted, its
inputs resolve through the node's store, the actor and inputs are live, the
gate holds at the query's fixed authority context (through `Q.reg`), the
guards hold, and the resolved GroundAction is not excluded. -/
def PlanQuery.appTest (x : PNode R C Prm A) (a : PlannedAction A Prm) : Prop :=
  Q.reg.modeAdmitted a.affordance = true ∧
    ∃ vs, resolveAction a (Q.bnd x) = some vs ∧
      applicable Q.reg (Q.curO x) Q.actor a vs ∧
      ¬Excluded Q.X (a.affordance, Q.actor, vs)

/-- D4.2 applicability of a C-D3.3 label: a label of the query's scope that
passes `appTest`. -/
def PlanQuery.app (x : PNode R C Prm A) (a : PlannedAction A Prm) : Prop :=
  a ∈ Q.scope.acts ∧ Q.appTest x a

/-- `G_Q` of D4.3 at an observation: the goal under its fixed bindings, over
the live witnesses recomputed in that observation. -/
def PlanQuery.goalAt (O : Observation R C) : Prop :=
  formulaTrue Q.native.containment Q.native.marker O Q.goalEnv Q.goal (maskDom O Q.goalMask)

/-- The modeled search graph of D4.2 and D4.3. -/
def PlanQuery.model : Model (PNode R C Prm A) (PlannedAction A Prm) where
  valid := Q.Valid
  goal x := Q.goalAt (Q.curO x)
  app := Q.app
  edge x a y := ∃ t ∈ Q.succ x, t.2.1 = a ∧ y = x ++ [Q.stepOf x t]
  wt x a := Q.weight (labelsOf x) a

theorem PlanQuery.post_finite (x : PNode R C Prm A) (a : PlannedAction A Prm) :
    Set.Finite {y | Q.model.edge x a y} := by
  refine Set.Finite.subset
    ((succSetL_finite Q.reg Q.scope Q.native.idComp Q.native.alias_of
      Q.native.controls Q.native.focus
      Q.native.containment Q.native.marker Q.native.mt (Q.curO x) (Q.curF x)
      (Q.bnd x)).image fun t => x ++ [Q.stepOf x t]) ?_
  rintro y ⟨t, ht, _, rfl⟩
  exact ⟨t, ht, rfl⟩

/-! ## The search interface (D4.6 callbacks) -/

/-- The operational errors of the instantiation: a query that fails D4.1
validation, a query that names an identity at or above the root frontier
(D4.9), a missing store key at dispatch (D5.1 item 1), an actual result tuple
of the wrong arity (D5.2), and a Deterministic handler's refusal after
dispatch (D5.2). -/
inductive PlanErr where
  | invalid
  | namedAboveFrontier
  | missing
  | arity
  | deterministicRefusal

/-- The goal evaluation of C-T1.3 at an observation. -/
def PlanQuery.evalGoal (O : Observation R C) : Bool :=
  evaluate Q.native.containment Q.native.marker O Q.goalEnv (maskDom O Q.goalMask) Q.goal.atoms
    Q.goal.locals
    fun _ => 0

/-- The goal evaluation by C-T1.3's counted evaluator, with its D4.5 work:
its outcome is `evalGoal`'s. -/
def PlanQuery.evalGoalC (O : Observation R C) : Nat × Bool :=
  evaluateC Q.native.containment Q.native.marker O Q.goalEnv (maskDom O Q.goalMask) Q.goal.atoms
    Q.goal.locals fun _ => 0

/-- The orders the C-D3.9 procedure iterates in: the vocabularies and the
query's labels, each listed once. -/
noncomputable def PlanQuery.ord : Order R C Prm A :=
  ⟨Finset.univ.toList, Finset.univ.toList, Q.scope.acts.toList⟩

theorem PlanQuery.ord_covers : Q.ord.Covers Q.scope :=
  ⟨fun _ => Finset.mem_toList.mpr (Finset.mem_univ _),
    fun _ => Finset.mem_toList.mpr (Finset.mem_univ _),
    fun _ => Finset.mem_toList⟩

/-- The C-D3.9 procedure at a node and label, run uncut: its charged work and
its emitted tuples. -/
noncomputable def PlanQuery.postRun (x : PNode R C Prm A) (a : PlannedAction A Prm) :
    Run PlanErr Unit (List (SuccTuple R C Prm A)) :=
  enumLabel Q.reg Q.scope Q.ord Q.native.idComp Q.native.alias_of Q.native.controls
    Q.native.focus
    Q.native.containment Q.native.marker Q.native.mt (Q.curO x) (Q.curF x) (Q.bnd x) runOps [] a

/-- `Post_Q(x, a)` listed: the nodes the procedure's tuples extend `x` to. -/
noncomputable def PlanQuery.postList (x : PNode R C Prm A)
    (a : PlannedAction A Prm) : List (PNode R C Prm A) :=
  (labelOut Q.reg Q.scope Q.ord Q.native.idComp Q.native.alias_of Q.native.controls
    Q.native.focus
    Q.native.containment Q.native.marker Q.native.mt (Q.curO x) (Q.curF x) (Q.bnd x) a).map
    fun t => x ++ [Q.stepOf x t]

/-- The D4.5 work of testing a completed label at a node, as C-D3.9 tests it:
one per input resolved (`resolveWork`) and the counted applicability and
exclusion test of a resolved label (`appC`). The label generator charges the
label's affordance, mode test, and input choices (`labelGen`). -/
noncomputable def PlanQuery.appWork (x : PNode R C Prm A) (a : PlannedAction A Prm) :
    Nat :=
  resolveWork (Q.bnd x) a.inputs + (resolveAction a (Q.bnd x)).elim 0 fun vs =>
    (appC Q.reg (Q.curO x) Q.actor a vs Q.X).1

/-- The result references a label at node `x` can resolve: the keys of the
node's store (C-D3.2), each declared result slot of each step of `x` in step
order and declaration order. -/
noncomputable def PlanQuery.nodeRefs (x : PNode R C Prm A) : List (Nat × Prm) :=
  keysOfSteps Q.reg x x.length

/-- The choices for input position `i` of affordance `a` at node `x`: the
position's known values, then the node's references (`nodeRefs`) that are
choices of the position inside the window `Q.H` (`argChoiceSet`, C-D3.3). -/
noncomputable def PlanQuery.argChoice (x : PNode R C Prm A) (a : A)
    (i : Fin (Q.schemas a).inputOrder.length) : List (PlanArgument Prm) :=
  (knownAt Q.known a (Q.schemas a).inputOrder i).toList.map PlanArgument.known ++
    ((Q.nodeRefs x).map fun ip => PlanArgument.resultRef ip.1 ip.2).filter
      fun arg => decide (arg ∈ argChoiceSet Q.known a (Q.schemas a).inputOrder Q.H i)

/-- The choices for each input of affordance `a` at node `x`, position by
position over its declared input order (`argChoice`). -/
noncomputable def PlanQuery.argChoices (x : PNode R C Prm A) (a : A) :
    List (List (PlanArgument Prm)) :=
  List.ofFn (Q.argChoice x a)

open Classical in
/-- A completed label at node `x`: charge its test (`appWork`) and keep it
when it passes (`appTest`). The generator builds only scope labels
(`mem_argTuples`), so the leaf tests no scope membership. -/
noncomputable def PlanQuery.labelLeaf {E V : Type} {m : Type → Type} (o : Ops E V m)
    (x : PNode R C Prm A) (acc : List (PlannedAction A Prm)) (a : PlannedAction A Prm) :
    m (List (PlannedAction A Prm)) :=
  o.bind (o.call ⟨Q.appWork x a, .ok (decide (Q.appTest x a))⟩) fun ok =>
    if ok = true then o.ret (acc ++ [a]) else o.ret acc

/-- D4.6's applicable labels at node `x`, generated by C-D3.9's label loop
(`Ops.labelsM`): each affordance and its mode test charged, each admitted
affordance's input tuples built one charged choice at a time over its
declared input order (`argChoices`), and each completed label tested at the
leaf (`labelLeaf`). -/
noncomputable def PlanQuery.labelGen {E V : Type} {m : Type → Type} (o : Ops E V m)
    (x : PNode R C Prm A) : m (List (PlannedAction A Prm)) :=
  o.labelsM (Finset.univ : Finset A).toList Q.reg.modeAdmitted
    (Q.argChoices x) (Q.labelLeaf o x) []

/-- The label generator at a node, run uncut: its charged work and its
labels. -/
noncomputable def PlanQuery.labelsRun (x : PNode R C Prm A) :
    Run PlanErr Unit (List (PlannedAction A Prm)) :=
  Q.labelGen runOps x

/-- The callbacks of D4.6 over the model, each charging its D4.5 work.
`validate` runs the D4.1 procedure `validB` and charges each of its validation
steps: each admission step (`admitConds`), each coherence step
(`coherentConds`) with each observation read it makes (`validReads`), and the
frontier's two bounds with each live identity compared with it. `goal`
charges C-T1.3's counted evaluation (`evalGoalC`), and `weight` one unit per
call. `labels` charges the label generator's counted work as one call
(`labelGen`, `labels_atomic`), and `post` the C-D3.9 procedure's
(`enumLabel_atomic`). -/
noncomputable def PlanQuery.iface :
    Iface PlanErr (PNode R C Prm A) (PlannedAction A Prm) where
  validate := ⟨Multiset.card Q.admitConds + Multiset.card (Q.init.coherentConds Q.native) +
      Q.validReads + (2 + Q.init.live.card),
    if Q.validB then .ok () else .error .invalid⟩
  root := []
  goal x := ⟨(Q.evalGoalC (Q.curO x)).1, .ok (Q.evalGoalC (Q.curO x)).2⟩
  labels x := ⟨(Q.labelsRun x).work, (Q.labelsRun x).out⟩
  weight x a := ⟨1, .ok (Q.weight (labelsOf x) a)⟩
  post x a := ⟨(Q.postRun x a).work,
    (Q.postRun x a).out.map (List.map fun t => x ++ [Q.stepOf x t])⟩

theorem PlanQuery.post_out (x : PNode R C Prm A) (a : PlannedAction A Prm) :
    (Q.iface.post x a).out = .ok (Q.postList x a) := by
  show Except.map _ (Q.postRun x a).out = _
  rw [PlanQuery.postRun, enumLabel_out, List.nil_append]
  rfl

open Classical in
theorem PlanQuery.labelLeaf_out {E V : Type} (x : PNode R C Prm A)
    (acc : List (PlannedAction A Prm)) (a : PlannedAction A Prm) :
    (Q.labelLeaf (runOps : Ops E V (Run E V)) x acc a).out =
      .ok (acc ++ if Q.appTest x a then [a] else []) := by
  unfold PlanQuery.labelLeaf
  rw [out_bind_ok]
  by_cases h : Q.appTest x a
  · rw [ite_eq_left (decide_eq_true h), ite_eq_left h]
    rfl
  · rw [ite_eq_right (by simpa using h), ite_eq_right h, List.append_nil]
    rfl

open Classical in
/-- The labels the generator returns: each admitted affordance's input
tuples over `argChoices` at the node, in order, kept where the label applies. -/
theorem PlanQuery.labels_out (x : PNode R C Prm A) :
    (Q.iface.labels x).out = .ok ((Finset.univ : Finset A).toList.flatMap fun a =>
      if Q.reg.modeAdmitted a = true then
        (tuplesOf (Q.argChoices x a)).flatMap fun args =>
          if Q.appTest x ⟨a, args⟩ then [⟨a, args⟩] else []
      else []) := by
  show (Q.labelGen runOps x).out = _
  rw [PlanQuery.labelGen, labelsM_out _ _ _ _ (fun a => if Q.appTest x a then [a] else [])
    (Q.labelLeaf_out x), List.nil_append]

theorem PlanQuery.meterOf_labelLeaf {E V : Type} (x : PNode R C Prm A)
    (acc : List (PlannedAction A Prm)) (a : PlannedAction A Prm) :
    meterOf (Q.labelLeaf (runOps : Ops E V (Run E V)) x acc a) =
      Q.labelLeaf (meterOps : Ops E V (Meter E)) x acc a := by
  simp only [PlanQuery.labelLeaf, meterOf_bind, meterOf_call, meterOf_ite, meterOf_ret]

theorem PlanQuery.meterOf_labelGen {E V : Type} (x : PNode R C Prm A) :
    meterOf (Q.labelGen (runOps : Ops E V (Run E V)) x) =
      Q.labelGen (meterOps : Ops E V (Meter E)) x := by
  simp only [PlanQuery.labelGen, meterOf_labelsM, Q.meterOf_labelLeaf]

/-- D4.5 (atomic call): `labels`, one call charging the label generator's
counted work, meters exactly as the generator charging each affordance, mode
test, input choice, and completed label's test before it runs. A budget that
runs out inside a label's construction is exhausted before its test. -/
theorem PlanQuery.labels_atomic (x : PNode R C Prm A) :
    (meterOps : Ops PlanErr Unit (Meter PlanErr)).call (Q.iface.labels x) =
      Q.labelGen (meterOps : Ops PlanErr Unit (Meter PlanErr)) x := by
  show (meterOps : Ops PlanErr Unit (Meter PlanErr)).call
    ⟨(Q.labelGen runOps x).work, (Q.labelGen runOps x).out⟩ = _
  rw [meterOps_call_run, Q.meterOf_labelGen]

variable {Q}

/-- A choice of an input position at node `x` is a window choice of the
position (`argChoiceSet`) whose result reference, if any, is a key of the
node's store (`nodeRefs`). -/
theorem PlanQuery.mem_argChoice {x : PNode R C Prm A} {a : A}
    {i : Fin (Q.schemas a).inputOrder.length} {arg : PlanArgument Prm} :
    arg ∈ Q.argChoice x a i ↔
      arg ∈ argChoiceSet Q.known a (Q.schemas a).inputOrder Q.H i ∧
        ∀ j p, arg = .resultRef j p → (j, p) ∈ Q.nodeRefs x := by
  unfold PlanQuery.argChoice
  cases arg with
  | known v => simp [argChoiceSet]
  | resultRef j p =>
      simp only [List.mem_append, List.mem_map, Finset.mem_toList, List.mem_filter,
        decide_eq_true_eq, PlanArgument.resultRef.injEq, Prod.exists]
      constructor
      · rintro (⟨_, _, h⟩ | ⟨⟨j', p', hm, rfl, rfl⟩, hw⟩)
        · cases h
        · exact ⟨hw, fun _ _ h => by rw [← h.1, ← h.2]; exact hm⟩
      · rintro ⟨hw, hr⟩
        exact .inr ⟨⟨j, p, hr j p ⟨rfl, rfl⟩, rfl, rfl⟩, hw⟩

/-- C-D3.3 at node `x`: the generated input tuples of affordance `a` are
exactly its candidate tuples (`candidateArgs`) whose result references are
keys of the node's store (`nodeRefs`). -/
theorem PlanQuery.mem_argTuples {x : PNode R C Prm A} {a : A} {t : List (PlanArgument Prm)} :
    t ∈ tuplesOf (Q.argChoices x a) ↔
      t ∈ candidateArgs Q.known a (Q.schemas a).inputOrder Q.H ∧
        ∀ j p, PlanArgument.resultRef j p ∈ t → (j, p) ∈ Q.nodeRefs x := by
  rw [mem_tuplesOf, PlanQuery.argChoices, List.forall₂_iff_get, candidateArgs,
    Finset.mem_image]
  constructor
  · rintro ⟨hl, ht⟩
    rw [List.length_ofFn] at hl
    have hc : ∀ n (h : n < t.length), t[n] ∈ Q.argChoice x a ⟨n, by omega⟩ := fun n h => by
      simpa using ht n h (by simp; omega)
    refine ⟨⟨fun i _ => t.get ⟨i, by omega⟩,
      Finset.mem_pi.mpr fun i _ => (PlanQuery.mem_argChoice.mp (hc i (by omega))).1,
      List.ext_get (by simp [hl]) fun n h₁ h₂ => by simp⟩, fun j p hm => ?_⟩
    obtain ⟨n, hn, he⟩ := List.getElem_of_mem hm
    exact (PlanQuery.mem_argChoice.mp (hc n hn)).2 j p he
  · rintro ⟨⟨f, hf, rfl⟩, hr⟩
    refine ⟨by simp, fun n h₁ h₂ => ?_⟩
    simp only [List.get_eq_getElem, List.getElem_ofFn]
    refine PlanQuery.mem_argChoice.mpr
      ⟨Finset.mem_pi.mp hf ⟨n, by simpa using h₂⟩ (Finset.mem_univ _), fun j p he => hr j p ?_⟩
    rw [← he]
    exact List.mem_ofFn.mpr ⟨_, rfl⟩

/-- T4.1 (labels): the generator returns exactly the applicable labels. -/
theorem PlanQuery.mem_labels {x : PNode R C Prm A} {ls : List (PlannedAction A Prm)}
    (h : (Q.iface.labels x).out = .ok ls) (b : PlannedAction A Prm) :
    b ∈ ls ↔ Q.app x b := by
  classical
  rw [Q.labels_out x, Except.ok.injEq] at h
  subst h
  simp only [List.mem_flatMap, Finset.mem_toList, Finset.mem_univ, true_and]
  constructor
  · rintro ⟨a, hb⟩
    split_ifs at hb with hm
    · obtain ⟨args, hargs, hb⟩ := List.mem_flatMap.mp hb
      split_ifs at hb with happ
      · rw [List.mem_singleton] at hb
        subst hb
        refine ⟨mem_queryScope_acts a ?_ args (PlanQuery.mem_argTuples.mp hargs).1, happ⟩
        simpa [PlanQuery.reg, registryOf] using hm
      · exact absurd hb List.not_mem_nil
    · exact absurd hb List.not_mem_nil
  · intro happ
    have hacts := happ.1
    unfold PlanQuery.scope queryScope at hacts
    obtain ⟨⟨a, _⟩, -, hm⟩ := Finset.mem_biUnion.mp hacts
    obtain ⟨args, hargs, rfl⟩ := Finset.mem_image.mp hm
    refine ⟨a, ?_⟩
    rw [ite_eq_left happ.2.1]
    obtain ⟨vs, hvs, -⟩ := happ.2.2
    refine List.mem_flatMap.mpr ⟨args, PlanQuery.mem_argTuples.mpr ⟨hargs, fun j p hm =>
      storeOfSteps_isSome_iff.mp (resolveAction_ref hvs hm)⟩, ?_⟩
    rw [ite_eq_left happ.2]
    exact List.mem_singleton_self _

/-- On a supported initial observation, validation succeeds only on a valid
query. -/
theorem PlanQuery.valid_of_validate (hS : Q.init.Supported)
    (h : Q.iface.validate.out = .ok ()) : Q.Valid := by
  refine (Q.validB_iff hS).mp ?_
  by_contra hn
  simp [PlanQuery.iface, hn] at h

theorem PlanQuery.evalGoal_iff (hA : Q.Admitted) (O : Observation R C) :
    Q.evalGoal O = true ↔ Q.goalAt O :=
  cT1_3 Q.native.containment Q.native.marker O Q.goalEnv hA.goalNodup hA.goalWellScoped _ _

/-- C-D3.9 at the query scope: the schema of a scope label at inputs in `I`
and a result binding of its declared slots is a participating schema
(`queryScope`), so the procedure tests no schema membership. -/
theorem PlanQuery.scope_schemasCover : Q.scope.SchemasCover Q.reg := by
  intro act hact _ bnd vs hres hvs β hβ
  have hacts := hact
  unfold PlanQuery.scope queryScope at hacts
  obtain ⟨⟨a, ha⟩, -, hm⟩ := Finset.mem_biUnion.mp hacts
  obtain ⟨args, hargs, rfl⟩ := Finset.mem_image.mp hm
  have hlen : args.length = (Q.schemas a).inputOrder.length := by
    unfold candidateArgs at hargs
    obtain ⟨f, -, rfl⟩ := Finset.mem_image.mp hargs
    exact List.length_ofFn
  refine mem_queryScope_schemas a ha vs β
    (fun v hv => Finset.mem_Icc.mpr ⟨Nat.zero_le _, hvs v hv⟩)
    ((resolveAction_length hres).trans hlen) fun q => ?_
  rw [← hβ.2]
  by_cases hq : q ∈ Q.reg.resultSig a
  · rw [canonExt_of_mem hq]
    exact hβ.1 q hq
  · simp only [canonExt, hq, ite_false, canonVal, identities, Finset.mem_Icc]
    exact ⟨le_rfl, Nat.zero_le _⟩

/-- C-D3.9 at a node: for a label of the query, the procedure's nodes are
exactly the model's successors. -/
theorem PlanQuery.mem_postList {x : PNode R C Prm A} {a : PlannedAction A Prm}
    (ha : a ∈ Q.scope.acts) {y : PNode R C Prm A} :
    y ∈ Q.postList x a ↔ Q.model.edge x a y := by
  unfold PlanQuery.postList
  rw [List.mem_map]
  constructor
  · rintro ⟨t, ht, rfl⟩
    obtain ⟨hs, hact⟩ := (mem_labelOut _ _ _ _ _ _ _ _ _ _ _ _ _ Q.ord_covers
      Q.scope_schemasCover ha t).mp ht
    exact ⟨t, hs, hact, rfl⟩
  · rintro ⟨t, hs, hact, rfl⟩
    exact ⟨t, (mem_labelOut _ _ _ _ _ _ _ _ _ _ _ _ _ Q.ord_covers
      Q.scope_schemasCover ha t).mpr ⟨hs, hact⟩,
      rfl⟩

/-- T4.1 (callbacks): over a valid query, the interface answers the model. -/
theorem t4_1_sound (hQ : Q.Valid) : Sound Q.iface Q.model where
  validate _ := hQ
  goal x b h := by
    simp only [PlanQuery.iface, Except.ok.injEq] at h
    subst h
    exact PlanQuery.evalGoal_iff hQ.1 _
  labels _ _ h a := PlanQuery.mem_labels h a
  post x a ys happ h y := by
    rw [PlanQuery.post_out, Except.ok.injEq] at h
    subst h
    exact PlanQuery.mem_postList happ.1
  weight x a w _ h := by
    simp only [PlanQuery.iface, Except.ok.injEq] at h
    exact h.symm

/-- T4.1 (no operational error): over a valid query, every call returns. -/
theorem t4_1_noErr (hQ : Q.Valid) : NoErr Q.iface where
  validate := by
    simp [PlanQuery.iface, (Q.validB_iff hQ.supported).mpr hQ]
  goal _ := ⟨_, rfl⟩
  labels x := ⟨_, Q.labels_out x⟩
  post x a := ⟨_, Q.post_out x a⟩
  weight _ _ := ⟨_, rfl⟩

/-- D4.3's prefix weights: a node's labels are its planned prefix. -/
def PlanQuery.prefixWeights : PrefixWeights Q.model [] where
  labels := labelsOf
  w := Q.weight
  root_labels := rfl
  edge_labels := by
    rintro x a y ⟨t, _, rfl, rfl⟩
    simp [labelsOf, PlanQuery.stepOf]
  wt_eq _ _ := rfl

/-! ## T4.1: routes are represented traces -/

theorem chain_snoc :
    ∀ (i : Observation R C) (f : Entity) (x : List (TraceStep R C Prm A))
      (s : TraceStep R C Prm A),
      chain i f (x ++ [s]) ↔ chain i f x ∧ s.O = lastO i x ∧ s.F = lastF f x
  | i, f, [], s => by simp [chain, lastO, lastF]
  | i, f, y :: x, s => by
      simp only [List.cons_append, chain, lastO, lastF]
      rw [chain_snoc y.O' y.F' x s]
      tauto

theorem getLt_snoc_left {α : Type} (x : List α) (s : α) (i : Nat)
    (h : i < (x ++ [s]).length) (h' : i < x.length) :
    getLt (x ++ [s]) i h = getLt x i h' := by
  simp [getLt, List.getElem_append_left h']

theorem getLt_snoc_last {α : Type} (x : List α) (s : α)
    (h : x.length < (x ++ [s]).length) : getLt (x ++ [s]) x.length h = s := by
  simp [getLt]

theorem storeOfSteps_snoc (reg : Registry R C Prm A)
    (x : List (TraceStep R C Prm A)) (s : TraceStep R C Prm A) {i : Nat}
    (hi : i ≤ x.length) : storeOfSteps reg (x ++ [s]) i = storeOfSteps reg x i := by
  simp [storeOfSteps, List.take_append_of_le_length hi]

/-- A represented trace extends by one step exactly when the step chains to
the trace's end and is emitted there against the trace's store. -/
theorem repOk_snoc {reg : Registry R C Prm A} {sc : Scope R C Prm A}
    {idComp : C} {alias_of : R → Option C} {controls focus cont : R} {mark : C}
    {mt : R → RelMeta} {init : Observation R C} {initF : Entity}
    {x : List (TraceStep R C Prm A)} {s : TraceStep R C Prm A} :
    repOk reg sc idComp alias_of controls focus cont mark mt init initF (x ++ [s]) ↔
      repOk reg sc idComp alias_of controls focus cont mark mt init initF x ∧
        s.O = lastO init x ∧ s.F = lastF initF x ∧
        ∃ c, emits reg sc idComp alias_of controls focus cont mark mt s.O s.F
          (storeOfSteps reg x x.length) c ∧
          (s.es, s.act, s.β, s.O', s.F') =
            succEmit sc idComp alias_of controls focus mt s.O s.F c := by
  unfold repOk
  rw [chain_snoc]
  constructor
  · rintro ⟨⟨hc, hO, hF⟩, hm⟩
    refine ⟨⟨hc, fun i hi => ?_⟩, hO, hF, ?_⟩
    · have hi' : i < (x ++ [s]).length := by simp; omega
      have h := hm i hi'
      rwa [getLt_snoc_left x s i hi' hi,
        storeOfSteps_snoc reg x s (Nat.le_of_lt hi)] at h
    · have hl : x.length < (x ++ [s]).length := by simp
      have h := hm x.length hl
      rwa [getLt_snoc_last x s hl, storeOfSteps_snoc reg x s le_rfl] at h
  · rintro ⟨⟨hc, hm⟩, hO, hF, c, hem, he⟩
    refine ⟨⟨hc, hO, hF⟩, fun i hi => ?_⟩
    have hle : i ≤ x.length := by simp at hi; omega
    rcases Nat.lt_or_eq_of_le hle with hlt | rfl
    · rw [getLt_snoc_left x s i hi hlt, storeOfSteps_snoc reg x s hle]
      exact hm i hlt
    · rw [getLt_snoc_last x s hi, storeOfSteps_snoc reg x s le_rfl]
      exact ⟨c, hem, he⟩

/-- C-D3.10 (finiteness within `H`): the represented traces from the initial
state with at most `H` steps form a finite set. Each extends a shorter one by
a step read off a tuple of the finite successor set at its end
(`repOk_snoc`, `succSetL_finite`). -/
theorem cD3_10_traces_finite (reg : Registry R C Prm A) (sc : Scope R C Prm A)
    (idComp : C) (alias_of : R → Option C) (controls focus cont : R) (mark : C)
    (mt : R → RelMeta)
    (init : Observation R C) (initF : Entity) (H : Nat) :
    {x : List (TraceStep R C Prm A) |
      repOk reg sc idComp alias_of controls focus cont mark mt init initF x ∧
        x.length ≤ H}.Finite := by
  have hlen : ∀ n, {x : List (TraceStep R C Prm A) |
      repOk reg sc idComp alias_of controls focus cont mark mt init initF x ∧
        x.length = n}.Finite := by
    intro n
    induction n with
    | zero =>
        exact (Set.finite_singleton []).subset fun x hx =>
          List.length_eq_zero_iff.mp hx.2
    | succ n ih =>
        refine (ih.biUnion fun x _ =>
          (succSetL_finite reg sc idComp alias_of controls focus cont mark mt (lastO init x)
            (lastF initF x) (storeOfSteps reg x x.length)).image
            fun t => x ++ [⟨t.2.1, t.1, t.2.2.1, lastO init x, t.2.2.2.1, lastF initF x,
              t.2.2.2.2⟩]).subset ?_
        rintro y ⟨hy, hl⟩
        obtain ⟨x, s, rfl⟩ : ∃ x s, y = x ++ [s] :=
          ⟨y.dropLast, y.getLast (by rintro rfl; simp at hl),
            (List.dropLast_append_getLast _).symm⟩
        obtain ⟨hx, hO, hF, c, hem, he⟩ := repOk_snoc.mp hy
        obtain ⟨act, es, β, O, O', F, F'⟩ := s
        dsimp only at hO hF hem he
        subst hO hF
        simp only [Set.mem_iUnion, Set.mem_image]
        exact ⟨x, ⟨hx, by simp at hl; omega⟩, (es, act, β, O', F'),
          ⟨c, hem, he.symm⟩, rfl⟩
  refine ((Set.finite_le_nat H).biUnion fun n _ => hlen n).subset ?_
  rintro x ⟨hx, hl⟩
  exact Set.mem_biUnion (x := x.length) hl ⟨hx, rfl⟩

/-- The primitive state tables over `I` (C-D3.10) with component index `K`:
liveness, each component, and each relation target, `None` or an identity in
`I`. -/
abbrev Observation.Tables (R K : Type) :=
  (identities → Bool) × (K → identities → Bool) × (R → identities → Option identities)

/-- The restriction of an observation to its primitive tables over `I`: the
ordinary components only, since the Id and forward-component reads are derived
(C-D1.3). A target outside `I` reads `None`. -/
def Observation.restrict (idComp : C) (alias_of : R → Option C) (O : Observation R C) :
    Observation.Tables R {c // ordinaryComp idComp alias_of c} :=
  (fun i => decide (i.1 ∈ O.live), fun c i => O.componentRead c.1 i.1,
    fun r i => (O.relTarget r i.1).bind fun t =>
      if h : t ∈ identities then some ⟨t, h⟩ else none)

/-- C-D3.10: a coherent observation is determined by its primitive tables over
`I`. Every read at
an identity outside the live set is absent, every target is live, hence in
`I`, and the Id and forward-component reads follow from liveness and targets. -/
theorem Observation.eq_of_restrict_eq {N : Native R C}
    {O₁ O₂ : Observation R C} (h₁ : O₁.Coherent N)
    (h₂ : O₂.Coherent N)
    (h : O₁.restrict N.idComp N.alias_of = O₂.restrict N.idComp N.alias_of) :
    O₁ = O₂ := by
  simp only [Observation.restrict, Prod.mk.injEq] at h
  obtain ⟨hl, hcomp, hrel⟩ := h
  have hlive : O₁.live = O₂.live := by
    ext e
    by_cases he : e ∈ identities
    · simpa using congrFun hl ⟨e, he⟩
    · exact ⟨fun h => absurd (h₁.liveIdentities h) he,
        fun h => absurd (h₂.liveIdentities h) he⟩
  have htgt : O₁.relTarget = O₂.relTarget := by
    funext r e
    by_cases he : e ∈ O₁.live
    · have hb := congrFun (congrFun hrel r) ⟨e, h₁.liveIdentities he⟩
      have hin : ∀ (O : Observation R C), O.Coherent N →
          ∀ t, O.relTarget r e = some t → t ∈ identities :=
        fun O hO t ht => hO.liveIdentities (hO.valid.liveTargets r e t ht)
      rcases ht₁ : O₁.relTarget r e with _ | t₁ <;>
        rcases ht₂ : O₂.relTarget r e with _ | t₂
      · rfl
      · simp [ht₁, ht₂, hin O₂ h₂ t₂ ht₂] at hb
      · simp [ht₁, ht₂, hin O₁ h₁ t₁ ht₁] at hb
      · simp [ht₁, ht₂, hin O₁ h₁ t₁ ht₁, hin O₂ h₂ t₂ ht₂] at hb
        rw [hb]
    · rw [h₁.valid.deadSource r e he, h₂.valid.deadSource r e (hlive ▸ he)]
  refine Observation.ext hlive htgt ?_
  funext c e
  by_cases hord : ordinaryComp N.idComp N.alias_of c
  · by_cases he : e ∈ O₁.live
    · exact congrFun (congrFun hcomp ⟨c, hord⟩) ⟨e, h₁.liveIdentities he⟩
    · have h1 := h₁.valid.deadComponent c e he
      have h2 := h₂.valid.deadComponent c e (hlive ▸ he)
      simp only [Bool.not_eq_true] at h1 h2
      rw [h1, h2]
  · simp only [ordinaryComp, not_and, not_forall, not_not] at hord
    by_cases hid : c = N.idComp
    · subst hid
      rw [h₁.idRead, h₂.idRead, hlive]
    · obtain ⟨r, hr⟩ := hord hid
      rw [h₁.forwardRead r c e hr, h₂.forwardRead r c e hr, htgt]

/-- C-D3.10 (state bound) at a bound `N` named apart from `maxIdentity`, so the
kernel compares the bound's terms with `N` free: on the closed literal it would
evaluate `2 ^ (maxIdentity + 1)`. -/
private theorem cD3_10_bound_at (N : Entity) (hN : N = maxIdentity) (nd : Native R C) :
    {p : Observation R C × Entity | p.1.Coherent nd ∧ FrontierAt p.2 p.1}.Finite ∧
      {p : Observation R C × Entity | p.1.Coherent nd ∧ FrontierAt p.2 p.1}.ncard ≤
        N * 2 ^ (N + 1) *
          2 ^ (Fintype.card {c // ordinaryComp nd.idComp nd.alias_of c} * (N + 1)) *
          (N + 1 + 1) ^ (Fintype.card R * (N + 1)) := by
  set S := {p : Observation R C × Entity | p.1.Coherent nd ∧ FrontierAt p.2 p.1}
  set K := {c // ordinaryComp nd.idComp nd.alias_of c}
  set T : Set (Entity × Observation.Tables R K) := Set.Icc 1 N ×ˢ Set.univ with hTdef
  let g : Observation R C × Entity → Entity × Observation.Tables R K :=
    fun p => (p.2, p.1.restrict nd.idComp nd.alias_of)
  have hmaps : ∀ p ∈ S, g p ∈ T := fun p hp =>
    ⟨⟨hp.2.1, hN ▸ hp.2.2.1⟩, Set.mem_univ _⟩
  have hinj : Set.InjOn g S := by
    intro p₁ hp₁ p₂ hp₂ he
    have he' : p₁.2 = p₂.2 ∧
        p₁.1.restrict nd.idComp nd.alias_of = p₂.1.restrict nd.idComp nd.alias_of :=
      Prod.mk.inj he
    exact Prod.ext (Observation.eq_of_restrict_eq hp₁.1 hp₂.1 he'.2) he'.1
  have hT : T.Finite := (Set.finite_Icc 1 N).prod Set.finite_univ
  refine ⟨Set.Finite.of_finite_image (hT.subset (Set.image_subset_iff.mpr hmaps)) hinj, ?_⟩
  refine le_trans (Set.ncard_le_ncard_of_injOn g hmaps hinj hT) (le_of_eq ?_)
  have hcard : ∀ M J, Nat.card identities = J → M * Nat.card (Observation.Tables R K) =
      M * 2 ^ J * 2 ^ (Fintype.card K * J) * (J + 1) ^ (Fintype.card R * J) := by
    intro M J hJ
    simp only [Nat.card_prod, Nat.card_fun, Finite.card_option, hJ,
      Nat.card_eq_fintype_card (α := Bool), Fintype.card_bool,
      Nat.card_eq_fintype_card (α := K), Nat.card_eq_fintype_card (α := R)]
    rw [← pow_mul, ← pow_mul, mul_comm J (Fintype.card K), mul_comm J (Fintype.card R),
      ← mul_assoc, ← mul_assoc]
  rw [hTdef, Set.ncard_prod, ← Finset.coe_Icc, Set.ncard_coe_finset, Nat.card_Icc,
    Nat.add_sub_cancel, Set.ncard_univ]
  have hJ : Nat.card identities = N + 1 := by
    rw [Nat.card_eq_finsetCard, identities, Nat.card_Icc, Nat.sub_zero, hN]
  exact hcard N (N + 1) hJ

/-- C-D3.10 (state bound): the coherent observations with a safe frontier
`1 <= F <= M`, paired with that frontier, form a finite set of at most
`M * 2^J * 2^(c*J) * (J+1)^(r*J)` elements, where `J = |I| = M + 1`, `c` counts
the ordinary components, and `r = |R|`. The containment relation and locus
marker are native descriptors of `nd` (C-D1.3), not reads, so they add no
factor. -/
theorem cD3_10_bound (nd : Native R C) :
    {p : Observation R C × Entity | p.1.Coherent nd ∧ FrontierAt p.2 p.1}.Finite ∧
      {p : Observation R C × Entity | p.1.Coherent nd ∧ FrontierAt p.2 p.1}.ncard ≤
        maxIdentity * 2 ^ (maxIdentity + 1) *
          2 ^ (Fintype.card {c // ordinaryComp nd.idComp nd.alias_of c} * (maxIdentity + 1)) *
          (maxIdentity + 1 + 1) ^ (Fintype.card R * (maxIdentity + 1)) :=
  cD3_10_bound_at maxIdentity rfl nd

/-- An edge of the model extends the node by one represented step. -/
theorem PlanQuery.edge_iff {x y : PNode R C Prm A} {a : PlannedAction A Prm} :
    Q.model.edge x a y ↔ ∃ s, y = x ++ [s] ∧ s.act = a ∧ s.O = Q.curO x ∧
      s.F = Q.curF x ∧
      ∃ c, emits Q.reg Q.scope Q.native.idComp Q.native.alias_of
        Q.native.controls Q.native.focus
        Q.native.containment Q.native.marker Q.native.mt s.O s.F (Q.bnd x) c ∧
        (s.es, s.act, s.β, s.O', s.F') =
          succEmit Q.scope Q.native.idComp Q.native.alias_of Q.native.controls
            Q.native.focus Q.native.mt s.O s.F c := by
  constructor
  · rintro ⟨t, ⟨c, hem, he⟩, rfl, rfl⟩
    exact ⟨Q.stepOf x t, rfl, rfl, rfl, rfl, c, hem, he.symm⟩
  · rintro ⟨⟨act, es, β, O, O', F, F'⟩, rfl, rfl, hO, hF, c, hem, he⟩
    dsimp only at hO hF
    subst hO hF
    exact ⟨(es, act, β, O', F'), ⟨c, hem, he.symm⟩, rfl, rfl⟩

/-- Every edge's label is applicable at its source: emission checks D4.2's
applicability conditions. -/
theorem PlanQuery.edge_app {x y : PNode R C Prm A} {a : PlannedAction A Prm}
    (h : Q.model.edge x a y) : Q.app x a := by
  obtain ⟨t, ⟨c, hem, rfl⟩, rfl, _⟩ := h
  obtain ⟨⟨vs, hres, _, happ, hex⟩, hmode, _⟩ := hem
  exact ⟨c.2.1.2, hmode, vs, hres, happ, hex⟩

/-- C-T2.3 (Focus acyclicity, C-D2.9) at a planning query: every successor an
admitted query emits has an acyclic Focus graph. Admission supplies the
Controls flag `L0.cT2_3_focusAcyclic` takes (`PlanQuery.Admitted.controlsAcyclic`). -/
theorem PlanQuery.cT2_3_focusAcyclic (hQ : Q.Admitted) {x : PNode R C Prm A}
    {t : List (ResolvedEffect R C Prm) × PlannedAction A Prm × (Prm → Entity) ×
      Observation R C × Entity} (ht : t ∈ Q.succ x) :
    GraphAcyclic (t.2.2.2.1.relTarget Q.native.focus) := by
  obtain ⟨c, hem, rfl⟩ := ht
  exact L0.cT2_3_focusAcyclic _ hem.2.2.2.2 hQ.controlsAcyclic

theorem PlanQuery.edge_rep {x y : PNode R C Prm A} {a : PlannedAction A Prm}
    (hx : repOk Q.reg Q.scope Q.native.idComp Q.native.alias_of
      Q.native.controls Q.native.focus
      Q.native.containment Q.native.marker Q.native.mt Q.init Q.initF x)
    (h : Q.model.edge x a y) :
    repOk Q.reg Q.scope Q.native.idComp Q.native.alias_of
      Q.native.controls Q.native.focus
      Q.native.containment Q.native.marker Q.native.mt Q.init Q.initF y ∧
      labelsOf y = labelsOf x ++ [a] := by
  obtain ⟨s, rfl, rfl, hO, hF, c, hem, he⟩ := PlanQuery.edge_iff.mp h
  exact ⟨repOk_snoc.mpr ⟨hx, hO, hF, c, hem, he⟩, by simp [labelsOf]⟩

/-- T4.1 (represented to modeled): a route from a represented node ends at a
represented trace whose labels extend the node's by the route's labels. -/
theorem t4_1_route_rep :
    ∀ {x : PNode R C Prm A} {s : Trace (PNode R C Prm A) (PlannedAction A Prm)},
      repOk Q.reg Q.scope Q.native.idComp Q.native.alias_of
        Q.native.controls Q.native.focus
        Q.native.containment Q.native.marker Q.native.mt Q.init Q.initF x →
      Route Q.model x s →
      repOk Q.reg Q.scope Q.native.idComp Q.native.alias_of
        Q.native.controls Q.native.focus
        Q.native.containment Q.native.marker Q.native.mt Q.init Q.initF
        (endOf x s) ∧
        labelsOf (endOf x s) = labelsOf x ++ s.map Prod.fst
  | _, [], hx, _ => ⟨hx, by simp [endOf]⟩
  | x, (a, y) :: s, hx, ⟨_, he, hr⟩ => by
      obtain ⟨hy, hl⟩ := PlanQuery.edge_rep hx he
      obtain ⟨hend, hl'⟩ := t4_1_route_rep hy hr
      exact ⟨hend, by simp [endOf, hl', hl]⟩

theorem route_snoc {N L : Type} {M : Model N L} :
    ∀ {x : N} {s : Trace N L} {a : L} {y : N},
      Route M x s → M.app (endOf x s) a → M.edge (endOf x s) a y →
      Route M x (s ++ [(a, y)]) ∧ endOf x (s ++ [(a, y)]) = y
  | _, [], _, _, _, ha, he => ⟨⟨ha, he, trivial⟩, rfl⟩
  | _, (_, _) :: _, _, _, ⟨ha', he', hr⟩, ha, he => by
      obtain ⟨hr', hend⟩ := route_snoc hr ha he
      exact ⟨⟨ha', he', hr'⟩, hend⟩

/-- T4.1 (modeled to represented): every represented trace from the initial
state is the end of a route from the root with its labels. -/
theorem t4_1_rep_route :
    ∀ {steps : List (TraceStep R C Prm A)},
      repOk Q.reg Q.scope Q.native.idComp Q.native.alias_of
        Q.native.controls Q.native.focus
        Q.native.containment Q.native.marker Q.native.mt Q.init Q.initF steps →
      ∃ s, Route Q.model [] s ∧ endOf [] s = steps ∧
        s.map Prod.fst = labelsOf steps := by
  intro steps
  induction steps using List.reverseRecOn with
  | nil => intro _; exact ⟨[], trivial, rfl, rfl⟩
  | append_singleton x st ih =>
      intro h
      obtain ⟨hx, hO, hF, c, hem, he⟩ := repOk_snoc.mp h
      obtain ⟨s, hr, hend, hl⟩ := ih hx
      have hedge : Q.model.edge (endOf [] s) st.act (x ++ [st]) := by
        rw [hend]
        exact PlanQuery.edge_iff.mpr ⟨st, rfl, rfl, hO, hF, c, hem, he⟩
      obtain ⟨hr', hend'⟩ := route_snoc hr (PlanQuery.edge_app hedge) hedge
      exact ⟨_, hr', hend', by simp [labelsOf, hl]⟩

/-- T4.1 (nominal witness): every node a route reaches from the root is a
completed nominal trace with the route's labels. -/
theorem t4_1_witness (hQ : Q.Valid)
    {s : Trace (PNode R C Prm A) (PlannedAction A Prm)}
    (hs : Route Q.model [] s) :
    NomTrace Q.native.idComp Q.native.alias_of Q.native.controls
      Q.native.focus Q.native.containment Q.native.marker Q.native.mt Q.init Q.initF
      (endOf [] s) ∧
      labelsOf (endOf [] s) = s.map Prod.fst := by
  obtain ⟨hrep, hl⟩ := t4_1_route_rep (x := []) ⟨trivial, fun i h => absurd h
    (Nat.not_lt_zero _)⟩ hs
  exact ⟨queryTraceSound hQ.1.query _ _ _ _ _ _ _ hrep, by simpa [labelsOf] using hl⟩

/-! ## D4.2's node tuple -/

variable (Q)

/-- The D4.2 tuple of a node: observation, frontier, store, labeled prefix. -/
noncomputable def PlanQuery.tuple (x : PNode R C Prm A) :
    Observation R C × Entity × Bnd Prm × List (PlannedAction A Prm) :=
  (Q.curO x, Q.curF x, Q.bnd x, labelsOf x)

variable {Q}

theorem PlanQuery.bnd_eq (x : PNode R C Prm A) :
    Q.bnd x = storeOf (x.map fun s => occOf (Q.reg.resultSig s.act.affordance) s.β) := by
  simp [PlanQuery.bnd, storeOfSteps]

theorem PlanQuery.tuple_post_sub {x₁ x₂ : PNode R C Prm A}
    (h : Q.tuple x₁ = Q.tuple x₂) (a : PlannedAction A Prm) :
    Q.tuple '' {y | Q.model.edge x₁ a y} ⊆ Q.tuple '' {y | Q.model.edge x₂ a y} := by
  simp only [PlanQuery.tuple, Prod.mk.injEq] at h
  obtain ⟨hO, hF, hb, hl⟩ := h
  have hsucc : Q.succ x₁ = Q.succ x₂ := by simp only [PlanQuery.succ, hO, hF, hb]
  have hlen : x₁.length = x₂.length := by
    simpa [labelsOf] using congrArg List.length hl
  rintro _ ⟨_, ⟨t, ht, rfl, rfl⟩, rfl⟩
  refine ⟨x₂ ++ [Q.stepOf x₂ t], ⟨t, hsucc ▸ ht, rfl, rfl⟩, ?_⟩
  simp only [PlanQuery.tuple, PlanQuery.curO, PlanQuery.curF, lastO_snoc,
    lastF_snoc, PlanQuery.stepOf, Prod.mk.injEq, labelsOf, List.map_append,
    List.map_cons, List.map_nil, true_and]
  refine ⟨?_, by simpa [labelsOf] using hl.symm⟩
  rw [PlanQuery.bnd_eq, PlanQuery.bnd_eq, List.map_append, List.map_append]
  refine storeOf_snoc_congr ?_ (by simp [hlen]) _ |>.symm
  rw [← PlanQuery.bnd_eq, ← PlanQuery.bnd_eq, hb]

/-- D4.2's node is the tuple `(O, F, Bnd, p)`: goal truth, applicability,
weights, and the tuples of `Post_Q` read only a node's tuple, so routes over
represented traces and routes over tuples carry the same labels, goal truth,
and costs. -/
theorem PlanQuery.tuple_congr {x₁ x₂ : PNode R C Prm A}
    (h : Q.tuple x₁ = Q.tuple x₂) :
    (Q.model.goal x₁ ↔ Q.model.goal x₂) ∧
      (∀ a, Q.model.app x₁ a ↔ Q.model.app x₂ a) ∧
      (∀ a, Q.model.wt x₁ a = Q.model.wt x₂ a) ∧
      ∀ a, Q.tuple '' {y | Q.model.edge x₁ a y} =
        Q.tuple '' {y | Q.model.edge x₂ a y} := by
  have h' := h
  simp only [PlanQuery.tuple, Prod.mk.injEq] at h'
  obtain ⟨hO, -, hb, hl⟩ := h'
  refine ⟨?_, fun a => ?_, fun a => ?_, fun a =>
    (PlanQuery.tuple_post_sub h a).antisymm (PlanQuery.tuple_post_sub h.symm a)⟩
  · show Q.goalAt (Q.curO x₁) ↔ Q.goalAt (Q.curO x₂)
    rw [hO]
  · show Q.app x₁ a ↔ Q.app x₂ a
    simp only [PlanQuery.app, PlanQuery.appTest, hO, hb]
  · show Q.weight (labelsOf x₁) a = Q.weight (labelsOf x₂) a
    rw [hl]

theorem lastO_canon (reg : Registry R C Prm A) :
    ∀ (i : Observation R C) (x : List (TraceStep R C Prm A)),
      lastO i (x.map (canonStep reg)) = lastO i x
  | _, [] => rfl
  | _, s :: rest => lastO_canon reg s.O' rest

theorem lastF_canon (reg : Registry R C Prm A) :
    ∀ (f : Entity) (x : List (TraceStep R C Prm A)),
      lastF f (x.map (canonStep reg)) = lastF f x
  | _, [] => rfl
  | _, s :: rest => lastF_canon reg s.F' rest

theorem labelsOf_canon (reg : Registry R C Prm A) (x : List (TraceStep R C Prm A)) :
    labelsOf (x.map (canonStep reg)) = labelsOf x := by
  simp only [labelsOf, List.map_map]
  rfl

/-- A node and its canonical extension have the same D4.2 tuple: the
extension changes only binding coordinates that no store key reads. -/
theorem PlanQuery.tuple_canon (x : PNode R C Prm A) :
    Q.tuple (x.map (canonStep Q.reg)) = Q.tuple x := by
  simp only [PlanQuery.tuple, PlanQuery.curO, PlanQuery.curF, PlanQuery.bnd, lastO_canon,
    lastF_canon, labelsOf_canon, List.length_map, storeOfSteps_canon]

/-- T4.1 (coverage): every completed nominal trace from the initial state
within the query scope and horizon, whose declared result values lie in `I`,
whose labels are candidate tuples of the declared arity, and whose
applicability, schema correspondence, and exclusion checks pass at every
position, is represented by the end of a route from the root with its labels
and length: its canonical extension (`canonStep`), which has the trace's
D4.2 tuple `(O, F, Bnd, labels)`. Undeclared result coordinates are
unconstrained. -/
theorem t4_1_cover (hQ : Q.Valid) {steps : List (TraceStep R C Prm A)}
    (hH : steps.length ≤ Q.H)
    (htr : NomTrace Q.native.idComp Q.native.alias_of Q.native.controls
      Q.native.focus Q.native.containment Q.native.marker Q.native.mt Q.init Q.initF steps)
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
      resolveAction (getLt steps i hi).act (storeOfSteps Q.reg steps i) =
        some vs → (∀ v ∈ vs, v ∈ identities))
    (happ : ∀ i (hi : i < steps.length), ∃ vs,
      resolveAction (getLt steps i hi).act (storeOfSteps Q.reg steps i) =
        some vs ∧
        (getLt steps i hi).es =
          Q.reg.effects (getLt steps i hi).act.affordance
            (getLt steps i hi).β vs ∧
        applicable Q.reg (getLt steps i hi).O Q.actor (getLt steps i hi).act vs ∧
        ¬Excluded Q.X ((getLt steps i hi).act.affordance, Q.actor, vs)) :
    ∃ s, Route Q.model [] s ∧ s.length ≤ Q.H ∧
      endOf [] s = steps.map (canonStep Q.reg) ∧
      Q.tuple (endOf [] s) = Q.tuple steps ∧
      s.map Prod.fst = labelsOf steps := by
  obtain ⟨s, hr, hend, hl⟩ := t4_1_rep_route
    (queryTraceComplete hQ.1.query _ _ _ _ _ _ _ hH htr hmode hβ hFM harity hcand hres happ)
  rw [labelsOf_canon] at hl
  refine ⟨s, hr, ?_, hend, by rw [hend]; exact PlanQuery.tuple_canon steps, hl⟩
  have := congrArg List.length hl
  simp only [List.length_map, labelsOf] at this
  omega

/-! ## The rebased witness (D5.3) -/

/-- Node `x` with its last step's observation and frontier replaced by `O`
and `F`, keeping every step's label and result binding: the witness rebased
onto a dispatch read (D5.3). The root has no step to rebase, so an execution
starts at the root of the query rerooted at its first read
(`PlanQuery.reroot`). -/
def rebaseNode (O : Observation R C) (F : Entity) : PNode R C Prm A → PNode R C Prm A
  | [] => []
  | [s] => [{ s with O' := O, F' := F }]
  | s :: t :: x => s :: rebaseNode O F (t :: x)

theorem rebaseNode_snoc (O : Observation R C) (F : Entity) :
    ∀ (x : PNode R C Prm A) (s : TraceStep R C Prm A),
      rebaseNode O F (x ++ [s]) = x ++ [{ s with O' := O, F' := F }]
  | [], _ => rfl
  | [_], _ => rfl
  | u :: v :: x, s => by
      show u :: rebaseNode O F ((v :: x) ++ [s]) = _
      rw [rebaseNode_snoc O F (v :: x) s]
      rfl

/-- Rebasing a node onto its own observation and frontier keeps it. -/
theorem rebaseNode_self (i : Observation R C) (f : Entity) :
    ∀ x : PNode R C Prm A, rebaseNode (lastO i x) (lastF f x) x = x
  | [] => rfl
  | [_] => rfl
  | s :: t :: x => congrArg (s :: ·) (rebaseNode_self s.O' s.F' (t :: x))

theorem labelsOf_rebaseNode (O : Observation R C) (F : Entity) :
    ∀ x : PNode R C Prm A, labelsOf (rebaseNode O F x) = labelsOf x
  | [] => rfl
  | [_] => rfl
  | s :: t :: x => congrArg (s.act :: ·) (labelsOf_rebaseNode O F (t :: x))

/-- The query with its root at observation `O` and frontier `F`: the root
the first dispatch reads, when other commits land between planning and that
dispatch. Every other part of the query is `Q`'s. -/
def PlanQuery.reroot (O : Observation R C) (F : Entity) : PlanQuery R C Prm L A Au :=
  { Q with init := O, initF := F }

/-! ## The reference validator (D5.1 to D5.3) -/

/-- The first failing condition of D5.1 items 2 to 5. A guard refusal carries
the index, from 0 in declaration order, and the declared refusal reason of the
first false guard (C-D1.7). -/
inductive BlockReason where
  | liveness
  | gate
  | guard (index : Nat) (reason : String)
  | excluded

/-- The committed state the validator reads: observation, frontier, store. -/
abbrev PlanState (R C Prm : Type) := Observation R C × Entity × Bnd Prm

/-- The payload of a committed handler run (D5.2): the observation and frontier
taken inside the commit interval, and the actual result tuple listed in the
declaration order of the affordance's results. -/
abbrev RawCommit (R C : Type) := Observation R C × Entity × List Entity

/-- The value of result `p` in a tuple `β` listed in the declaration order
`sig` (C-D3.2): the entry at `p`'s first position, or none when `p` is not
declared or `β` is too short. -/
def tupleVal (sig : List Prm) (β : List Entity) (p : Prm) : Option Entity :=
  ((sig.zip β).find? fun q => q.1 = p).map Prod.snd

/-- D5.2 publication of occurrence `j`'s actual tuple `β` onto the store `b`:
the keys at index `j` are exactly the declared results of `sig`, valued by
`tupleVal`; every other key is `b`'s. -/
def publish (b : Bnd Prm) (j : Nat) (sig : List Prm) (β : List Entity) : Bnd Prm :=
  fun i p => if i = j then tupleVal sig β p else b i p

variable (Q)

/-- The index of the first false guard of affordance `a` in declaration order,
or `none` when every guard holds: C-T1.3's evaluation of each guard over its
selected witness domain recomputed in `O`, stopping at the first false one as
the counted guard work `schemaGuardWork` does. -/
def PlanQuery.firstFalseGuard (O : Observation R C) (a : A) (vs : List Entity) :
    Option Nat :=
  ((Q.schemas a).guards.zip (Q.schemas a).guardMasks).findIdx? fun p =>
    !evaluate Q.native.containment Q.native.marker O
      (schemaEnv (Q.schemas a) Q.actor vs fun _ => Q.actor)
      (maskDom O p.2) p.1.atoms p.1.locals fun _ => 0

open Classical in
/-- D5.1 dispatch under the current authority context `cur` at the committed
state, in item order: a missing store key is an error; otherwise the first
failing condition of items 2 to 5 blocks. The gate reads `cur`, which need not
equal the query's fixed context (D5.1 item 3). A guard block carries the first
false guard's index and declared reason; admission gives one reason per guard,
so the default `""` is never read on an admitted schema. C-T1.3's evaluator is
total, so no guard evaluation fails and dispatch raises no evaluation error. -/
noncomputable def PlanQuery.dispatch (cur : Au) (st : PlanState R C Prm)
    (a : PlannedAction A Prm) : Dispatch BlockReason PlanErr :=
  match resolveAction a st.2.2 with
  | none => .error .missing
  | some vs =>
      if ¬(Q.actor ∈ st.1.live ∧ ∀ v ∈ vs, v ∈ st.1.live) then .blocked .liveness
      else if (Q.schemas a.affordance).gate cur Q.actor vs = false then .blocked .gate
      else match Q.firstFalseGuard st.1 a.affordance vs with
        | some i => .blocked (.guard i ((Q.schemas a.affordance).guardReasons.getD i ""))
        | none =>
            if (a.affordance, Q.actor, vs) ∈ Q.X then .blocked .excluded
            else .ok

/-- D5.2 settlement of step `j`'s raw handler outcome, dispatched at state `st`
with label `a`. A commitment whose actual tuple has the declared arity
(C-D3.2) publishes exactly the declared keys `(j, p)` onto the dispatch
state's store, last, after the commit and the read; a wrong arity is an error.
A refusal is an error under a Deterministic resolution, whose contract obliges
a dispatchable handler to commit, and stays a refusal under a Contested or
Opaque one. A commit failure stays an error. -/
def PlanQuery.settle (j : Nat) (st : PlanState R C Prm) (a : PlannedAction A Prm) :
    Handler (RawCommit R C) BlockReason PlanErr →
      Commit (PlanState R C Prm) BlockReason PlanErr
  | .committed (O', F', β) =>
      if β.length = (Q.schemas a.affordance).resultOrder.length then
        .committed (O', F', publish st.2.2 j (Q.schemas a.affordance).resultOrder β)
      else .error .arity
  | .refused rsn =>
      if (Q.schemas a.affordance).mode = .deterministic then .error .deterministicRefusal
      else .refused rsn
  | .error e => .error e

/-- The reference validator of D6.1 premise 5 over the model: a node's state
is its observation, frontier, and store; commits settle by `settle`; the
terminal goal is C-T1.3's evaluation on the committed observation; a witness
rebases onto a read's observation and frontier (`rebaseNode`). -/
noncomputable def PlanQuery.validator :
    Validator Au (PlanState R C Prm) (PNode R C Prm A) (PlannedAction A Prm)
      (RawCommit R C) BlockReason PlanErr where
  st x := (Q.curO x, Q.curF x, Q.bnd x)
  post := Q.postList
  dispatch := Q.dispatch
  settle := Q.settle
  goal st := .ok (Q.evalGoal st.1)
  rebase x st := rebaseNode st.1 st.2.1 x

/-- The label scope D5.1 does not recheck: the query's C-D3.3 labels of
admitted modes. -/
def PlanQuery.labelScope (a : PlannedAction A Prm) : Prop :=
  a ∈ Q.scope.acts ∧ Q.reg.modeAdmitted a.affordance = true

variable {Q}

/-- C-T1.3 at dispatch: no guard is false exactly when modeled
applicability's guard decision holds. -/
theorem PlanQuery.firstFalseGuard_eq_none {a : A} (hadm : Schema.Admitted (Q.schemas a))
    (O : Observation R C) (vs : List Entity) :
    Q.firstFalseGuard O a vs = none ↔
      schemaGuards Q.native.containment Q.native.marker (Q.schemas a) Q.actor O vs = true := by
  unfold PlanQuery.firstFalseGuard schemaGuards
  rw [List.findIdx?_eq_none_iff, List.all_eq_true]
  refine forall_congr' fun p => imp_congr_right fun hp => ?_
  obtain ⟨F, m⟩ := p
  have hF : F ∈ (Q.schemas a).guards := (List.of_mem_zip hp).1
  simp only [Bool.not_eq_eq_eq_not, Bool.not_false]
  rw [cT1_3 Q.native.containment Q.native.marker O _ (hadm.guards F hF).nodup
    (hadm.guards F hF).wellScoped]
  simp only [decide_eq_true_eq]

/-- C-D1.7: planning reads guard truth, never a refusal reason. Replacing the
refusal reasons of every schema leaves the registry, modeled applicability,
and `Post_Q` unchanged. -/
theorem PlanQuery.cD1_7_reasons_unread (rs : A → List String) :
    let Q' : PlanQuery R C Prm L A Au :=
      { Q with schemas := fun a => { Q.schemas a with guardReasons := rs a } }
    Q'.reg = Q.reg ∧ Q'.model.app = Q.model.app ∧ Q'.model.edge = Q.model.edge :=
  ⟨rfl, rfl, rfl⟩

/-- T5.1: over a structurally valid query, dispatch of a scoped label under a
current authority context equal to the query's fixed context, at a state
whose observation is a node's and whose store resolves the label as the
node's store does, returns `ok` exactly when the label is applicable at the
node. The frontier and the initial observation are not read. -/
theorem t5_1 (hA : Q.Admitted) {x : PNode R C Prm A} {a : PlannedAction A Prm}
    (hsc : Q.labelScope a) {cur : Au} {O : Observation R C} {F : Entity} {b : Bnd Prm}
    (hcur : cur = Q.auth) (hO : O = Q.curO x)
    (hb : resolveAction a b = resolveAction a (Q.bnd x)) :
    Q.dispatch cur (O, F, b) a = .ok ↔ Q.app x a := by
  classical
  subst hcur hO
  have hg := PlanQuery.firstFalseGuard_eq_none (a := a.affordance) (hA.query.schemas _)
    (Q.curO x)
  unfold PlanQuery.dispatch PlanQuery.app PlanQuery.appTest
  simp only [hb]
  cases hr : resolveAction a (Q.bnd x) with
  | none => simp
  | some vs =>
      simp only [← hg, Option.some.injEq, exists_eq_left', applicable,
        PlanQuery.reg, registryOf, Excluded]
      simp only [PlanQuery.labelScope, PlanQuery.reg, registryOf] at hsc
      simp only [hsc, true_and]
      rcases Q.firstFalseGuard (Q.curO x) a.affordance vs with _ | i <;>
        split_ifs <;> simp_all

/-- T5.1 as D6.1 premise 5: the reference validator is faithful to the model
at the query's fixed authority context. -/
theorem t5_1_faithful (hA : Q.Admitted) :
    Faithful Q.validator Q.model Q.labelScope Q.auth where
  app_scope _ _ h := ⟨h.1, h.2.1⟩
  dispatch x a hsc := t5_1 hA hsc rfl rfl rfl
  post _ _ hsc _ := (PlanQuery.mem_postList hsc.1).trans
    ⟨fun h => ⟨PlanQuery.edge_app h, h⟩, And.right⟩
  goal x b h := by
    simp only [PlanQuery.validator, Except.ok.injEq] at h
    subst h
    exact PlanQuery.evalGoal_iff hA _

/-- T5.4(2), legality: no live identity reaches `M` under a safe frontier
(C-D3.4), so `L(M)` admits no flipping pair. -/
theorem t5_4_frontier {O : Observation R C} {F : Entity} (h : FrontierAt F O) :
    maxIdentity ∉ O.live :=
  fun hm => absurd (lt_of_lt_of_le (h.2.2 _ hm) h.2.1) (lt_irrefl _)

/-! ## D5.2 settlement and D5.3 support over the model -/

theorem tupleVal_not_mem {sig : List Prm} {p : Prm} (β : List Entity) (hp : p ∉ sig) :
    tupleVal sig β p = none := by
  unfold tupleVal
  rw [Option.map_eq_none_iff, List.find?_eq_none]
  intro q hq hqp
  exact hp ((decide_eq_true_iff.mp hqp) ▸ (List.of_mem_zip hq).1)

/-- A declared result's value is the tuple's entry at its position. -/
theorem tupleVal_idxOf : ∀ {sig : List Prm} {p : Prm} (β : List Entity), p ∈ sig →
    tupleVal sig β p = β[sig.idxOf p]?
  | [], _, _, h => absurd h List.not_mem_nil
  | _ :: _, _, [], _ => by simp [tupleVal]
  | q :: sig, p, b :: β, h => by
      by_cases hq : q = p
      · subst hq
        simp [tupleVal]
      · have ih := tupleVal_idxOf β ((List.mem_cons.mp h).resolve_left (Ne.symm hq))
        simp only [tupleVal] at ih ⊢
        simp [hq, ih]

/-- Publications of two tuples at one index agree exactly when the tuples agree
on every declared result. -/
theorem publish_eq_iff {b : Bnd Prm} {j : Nat} {sig : List Prm} {β₁ β₂ : List Entity} :
    publish b j sig β₁ = publish b j sig β₂ ↔
      ∀ p ∈ sig, tupleVal sig β₁ p = tupleVal sig β₂ p := by
  constructor
  · intro h p _
    simpa [publish] using congrFun (congrFun h j) p
  · intro h
    funext i p
    unfold publish
    split_ifs
    · by_cases hp : p ∈ sig
      · exact h p hp
      · rw [tupleVal_not_mem _ hp, tupleVal_not_mem _ hp]
    · rfl

/-- C-D3.2: extending a complete prefix by an occurrence publishes its tuple at
the prefix length. -/
theorem storeOf_snoc_publish (occ : List (Occurrence Prm)) (sig : List Prm)
    (β : List Entity) :
    storeOf (occ ++ [⟨sig.zip β⟩]) = publish (storeOf occ) occ.length sig β := by
  funext i p
  unfold publish
  split_ifs with hi
  · subst hi
    unfold storeOf tupleVal
    rw [prefixKeys_append, List.find?_append]
    have hnone : (prefixKeys occ).find? (fun ⟨j, q, _⟩ => j = occ.length && q = p) =
        none := by
      rw [List.find?_eq_none]
      rintro ⟨j, q, v⟩ hm
      have := (prefixKeysAux_index occ 0 hm).2
      have hne : j ≠ occ.length := by omega
      simp [hne]
    rw [hnone, Option.none_or, List.find?_map, Option.map_map]
    congr 1
    congr 1
    funext ⟨q, v⟩
    simp
  · by_cases hlt : i < occ.length
    · exact storeOf_extend _ hlt
    · rw [storeOf_ge p (by simp; omega), storeOf_ge p (by omega)]

/-- A successor's store is its parent's with the step's tuple published at the
parent's length. -/
theorem PlanQuery.bnd_snoc (x : PNode R C Prm A) (s : TraceStep R C Prm A) :
    Q.bnd (x ++ [s]) = publish (Q.bnd x) x.length (Q.schemas s.act.affordance).resultOrder
      ((Q.schemas s.act.affordance).resultOrder.map s.β) := by
  rw [PlanQuery.bnd_eq, PlanQuery.bnd_eq, List.map_append, List.map_singleton]
  have h := storeOf_snoc_publish (x.map fun s => occOf (Q.reg.resultSig s.act.affordance) s.β)
    (Q.schemas s.act.affordance).resultOrder
    ((Q.schemas s.act.affordance).resultOrder.map s.β)
  rw [List.length_map] at h
  exact h

/-- Each node of `Post_Q(x, a)` extends `x` by one step, so along an execution
from the root the step index is the witness node's length. -/
theorem PlanQuery.postList_length {x y : PNode R C Prm A} {a : PlannedAction A Prm}
    (hy : y ∈ Q.postList x a) : y.length = x.length + 1 := by
  unfold PlanQuery.postList at hy
  obtain ⟨t, -, rfl⟩ := List.mem_map.mp hy
  simp

/-- Rebasing keeps a node's store, which reads only its labels and result
bindings. -/
theorem PlanQuery.bnd_rebaseNode (O : Observation R C) (F : Entity) (x : PNode R C Prm A)
    (s : TraceStep R C Prm A) : Q.bnd (rebaseNode O F (x ++ [s])) = Q.bnd (x ++ [s]) := by
  rw [rebaseNode_snoc, Q.bnd_snoc, Q.bnd_snoc]

/-- D5.3's rebase laws over the model, against a world whose reads keep the
store, which is the executor's: a successor rebased onto a read has that read
as its state, and a node rebased onto its own state is kept. -/
theorem PlanQuery.rebases
    {w : World Au (PlanState R C Prm) (PlannedAction A Prm) (RawCommit R C) BlockReason
      PlanErr}
    (hw : ∀ j s, (w.read j s).2.2 = s.2.2) : Rebases Q.validator w where
  st_rebase j r a y hy := by
    change y ∈ Q.postList r a at hy
    unfold PlanQuery.postList at hy
    obtain ⟨t, -, rfl⟩ := List.mem_map.mp hy
    have hb := hw j (Q.validator.st (r ++ [Q.stepOf r t]))
    rcases hread : w.read j (Q.validator.st (r ++ [Q.stepOf r t])) with ⟨O, F, b⟩
    rw [hread] at hb
    simp only [rebaseAt, hread]
    show (Q.curO (rebaseNode O F (r ++ [Q.stepOf r t])),
      Q.curF (rebaseNode O F (r ++ [Q.stepOf r t])),
      Q.bnd (rebaseNode O F (r ++ [Q.stepOf r t]))) = (O, F, b)
    rw [Q.bnd_rebaseNode, rebaseNode_snoc, PlanQuery.curO, PlanQuery.curF, lastO_snoc,
      lastF_snoc]
    exact congrArg _ (congrArg _ hb.symm)
  self y := rebaseNode_self Q.init Q.initF y

/-- D5.2 (wrong arity): an actual tuple whose arity differs from the declared
one settles to an error, not a partially bound tuple. -/
theorem PlanQuery.settle_arity {j : Nat} {st : PlanState R C Prm}
    {a : PlannedAction A Prm} {O' : Observation R C} {F' : Entity} {β : List Entity}
    (h : β.length ≠ (Q.schemas a.affordance).resultOrder.length) :
    Q.settle j st a (.committed (O', F', β)) = .error .arity := by
  simp [PlanQuery.settle, h]

/-- D5.2 (published last): a step settles to a committed state exactly when
the handler committed with a tuple of the declared arity, and that state is
the publication onto the dispatch state's store. A refusal, a commit failure,
or a wrong arity settles to no state, so the store gains no key for `j`. -/
theorem PlanQuery.settle_eq_committed {j : Nat} {st : PlanState R C Prm}
    {a : PlannedAction A Prm} {h : Handler (RawCommit R C) BlockReason PlanErr}
    {s' : PlanState R C Prm} :
    Q.settle j st a h = .committed s' ↔
      ∃ O' F' β, h = .committed (O', F', β) ∧
        β.length = (Q.schemas a.affordance).resultOrder.length ∧
        s' = (O', F', publish st.2.2 j (Q.schemas a.affordance).resultOrder β) := by
  cases h with
  | committed raw =>
      obtain ⟨O', F', β⟩ := raw
      by_cases hl : β.length = (Q.schemas a.affordance).resultOrder.length
      · simp [PlanQuery.settle, hl, eq_comm]
      · simp [PlanQuery.settle, hl]
  | refused rsn =>
      simp only [PlanQuery.settle]
      split_ifs <;> simp
  | error e => simp [PlanQuery.settle]

/-- D5.2 (extension): a committed settlement keeps every key of the dispatch
state's store at another index, binds `(j, p)` for each declared result `p` to
the tuple's entry at `p`'s position, and adds no undeclared key at `j`. When
the dispatch store has no key at `j`, as a node's store has none at or past
its length (`storeOf_ge`), publication only adds keys. -/
theorem PlanQuery.settle_committed {j : Nat} {st : PlanState R C Prm}
    {a : PlannedAction A Prm} {O' : Observation R C} {F' : Entity} {β : List Entity}
    (h : β.length = (Q.schemas a.affordance).resultOrder.length) :
    ∃ b', Q.settle j st a (.committed (O', F', β)) = .committed (O', F', b') ∧
      (∀ i, i ≠ j → ∀ p, b' i p = st.2.2 i p) ∧
      (∀ p ∈ (Q.schemas a.affordance).resultOrder,
        ∃ v, β[(Q.schemas a.affordance).resultOrder.idxOf p]? = some v ∧ b' j p = some v) ∧
      (∀ p, p ∉ (Q.schemas a.affordance).resultOrder → b' j p = none) ∧
      ((∀ p, st.2.2 j p = none) → ∀ i p v, st.2.2 i p = some v → b' i p = some v) := by
  refine ⟨publish st.2.2 j (Q.schemas a.affordance).resultOrder β,
    by simp [PlanQuery.settle, h], fun i hi p => by simp [publish, hi],
    fun p hp => ?_, fun p hp => by simp [publish, tupleVal_not_mem β hp],
    fun hj i p v hv => ?_⟩
  swap
  · by_cases hi : i = j
    · subst hi
      rw [hj] at hv
      cases hv
    · simp [publish, hi, hv]
  have hlt : (Q.schemas a.affordance).resultOrder.idxOf p < β.length :=
    h ▸ List.idxOf_lt_length_of_mem hp
  exact ⟨_, List.getElem?_eq_getElem hlt,
    by simp [publish, tupleVal_idxOf β hp, List.getElem?_eq_getElem hlt]⟩

/-- D5.2 (fresh index): a committed settlement of step `j` from a store with
no key at an index of at least `j` leaves no key at an index of at least
`j + 1` and keeps every binding of the dispatch store. -/
theorem PlanQuery.settle_fresh {j : Nat} {st s' : PlanState R C Prm}
    {a : PlannedAction A Prm} {h : Handler (RawCommit R C) BlockReason PlanErr}
    (hfresh : ∀ i, j ≤ i → ∀ p, st.2.2 i p = none) (hs : Q.settle j st a h = .committed s') :
    (∀ i, j + 1 ≤ i → ∀ p, s'.2.2 i p = none) ∧
      ∀ i p v, st.2.2 i p = some v → s'.2.2 i p = some v := by
  obtain ⟨_, _, _, -, -, rfl⟩ := PlanQuery.settle_eq_committed.mp hs
  refine ⟨fun i hi p => ?_, fun i p v hv => ?_⟩
  · have hne : i ≠ j := by omega
    simp [publish, hne, hfresh i (by omega) p]
  · by_cases hi : i = j
    · subst hi
      rw [hfresh i le_rfl p] at hv
      cases hv
    · simp [publish, hi, hv]

/-- The root's store has no key (C-D3.2). -/
theorem PlanQuery.root_fresh :
    ∀ i, 0 ≤ i → ∀ p, (Q.validator.st []).2.2 i p = none := fun i _ p => by
  show Q.bnd [] i p = none
  rw [PlanQuery.bnd_eq]
  exact storeOf_ge p (by simp)

/-- D5.2 (extension never changes an earlier binding), over a run of the
reference validator from a store with no key at an index of at least `j`, as
the root's store at step 0 has none (`root_fresh`), against a world whose
reads keep the store: every step `k` the run
reaches is dispatched at a state whose store has no key at an index of at
least `k`, that store keeps every binding of the starting store, and every
committed settlement of step `k` there only adds keys. -/
theorem PlanQuery.execute_extends
    {w : World Au (PlanState R C Prm) (PlannedAction A Prm) (RawCommit R C) BlockReason
      PlanErr}
    (hw : ∀ j s, (w.read j s).2.2 = s.2.2)
    {j k : Nat} {s t : PlanState R C Prm} {r r' : PNode R C Prm A}
    {as as' : List (PlannedAction A Prm)}
    (hfresh : ∀ i, j ≤ i → ∀ p, s.2.2 i p = none)
    (hv : Visits Q.validator w j s r as k t r' as') :
    (∀ i, k ≤ i → ∀ p, t.2.2 i p = none) ∧
      (∀ i p v, s.2.2 i p = some v → t.2.2 i p = some v) ∧
      ∀ a h t', Q.settle k t a h = .committed t' →
        ∀ i p v, t.2.2 i p = some v → t'.2.2 i p = some v := by
  induction hv with
  | here j s r as =>
      exact ⟨hfresh, fun _ _ _ h => h, fun _ _ _ hs => (Q.settle_fresh hfresh hs).2⟩
  | next _ hs _ _ ih =>
      obtain ⟨hf', hkeep⟩ := Q.settle_fresh hfresh hs
      obtain ⟨hk, hkeep', hstep⟩ := ih (fun i hi p => by rw [hw]; exact hf' i hi p)
      exact ⟨hk, fun i p v h => hkeep' i p v (by rw [hw]; exact hkeep i p v h), hstep⟩

/-- D5.2 (refusal): a refusal settles to an error under a Deterministic
resolution and stays a refusal under a Contested or Opaque one. -/
theorem PlanQuery.settle_refused {j : Nat} {st : PlanState R C Prm}
    {a : PlannedAction A Prm} {rsn : BlockReason} :
    ((Q.schemas a.affordance).mode = .deterministic →
        Q.settle j st a (.refused rsn) = .error .deterministicRefusal) ∧
      ((Q.schemas a.affordance).mode ≠ .deterministic →
        Q.settle j st a (.refused rsn) = .refused rsn) :=
  ⟨fun h => by simp [PlanQuery.settle, h], fun h => by simp [PlanQuery.settle, h]⟩

/-- D5.2 (commit failure): a raw error stays an error. -/
theorem PlanQuery.settle_error {j : Nat} {st : PlanState R C Prm}
    {a : PlannedAction A Prm} {e : PlanErr} :
    Q.settle j st a (.error e) = .error e := rfl

variable (Q) in
/-- D5.3's three tests of node `y` after occurrence `j` of label `a` commits
with actual tuple `β`, observation `O'`, and frontier `F'`: (1) the tuple's
entry at each declared result `p` equals `y`'s store at `(j, p)`; (2) `O'`
agrees with `y`'s observation on every C-D1.3 primitive read; (3) `F'` is
`y`'s frontier. -/
def PlanQuery.Supports (j : Nat) (a : PlannedAction A Prm) (O' : Observation R C)
    (F' : Entity) (β : List Entity) (y : PNode R C Prm A) : Prop :=
  (∀ p ∈ (Q.schemas a.affordance).resultOrder,
      β[(Q.schemas a.affordance).resultOrder.idxOf p]? = Q.bnd y j p) ∧
    (O'.live = (Q.curO y).live ∧ O'.relTarget = (Q.curO y).relTarget ∧
      O'.componentRead = (Q.curO y).componentRead) ∧
    F' = Q.curF y

/-- D5.3: let occurrence `x.length` of a scoped label `a` commit from a store
equal to node `x`'s, with observation `O'`, frontier `F'`, and actual tuple
`β`. A node `y` of `Post_Q(x, a)` has the settled state as its modeled state
exactly when it passes D5.3's three tests. -/
theorem PlanQuery.d5_3_state_iff {x y : PNode R C Prm A} {a : PlannedAction A Prm}
    (ha : a ∈ Q.scope.acts) (hy : y ∈ Q.postList x a) (O' : Observation R C) (F' : Entity)
    (β : List Entity) :
    Q.validator.st y =
        (O', F', publish (Q.bnd x) x.length (Q.schemas a.affordance).resultOrder β) ↔
      Q.Supports x.length a O' F' β y := by
  obtain ⟨t, -, hact, rfl⟩ := (PlanQuery.mem_postList ha).mp hy
  generalize hs : Q.stepOf x t = s
  have hact' : s.act = a := hs ▸ hact
  have hb := Q.bnd_snoc x s
  rw [hact'] at hb
  have hO : Q.curO (x ++ [s]) = s.O' := lastO_snoc _ _ _
  have hF : Q.curF (x ++ [s]) = s.F' := lastF_snoc _ _ _
  have hobs : ∀ O₁ O₂ : Observation R C, O₁ = O₂ ↔
      O₂.live = O₁.live ∧ O₂.relTarget = O₁.relTarget ∧
        O₂.componentRead = O₁.componentRead := by
    rintro ⟨l₁, r₁, c₁⟩ ⟨l₂, r₂, c₂⟩
    constructor
    · rintro ⟨⟩
      exact ⟨rfl, rfl, rfl⟩
    · rintro ⟨rfl, rfl, rfl⟩
      rfl
  have htup : (∀ p ∈ (Q.schemas a.affordance).resultOrder,
        β[(Q.schemas a.affordance).resultOrder.idxOf p]? = Q.bnd (x ++ [s]) x.length p) ↔
      Q.bnd (x ++ [s]) =
        publish (Q.bnd x) x.length (Q.schemas a.affordance).resultOrder β := by
    rw [hb, publish_eq_iff]
    refine forall_congr' fun p => imp_congr_right fun hp => ?_
    rw [← tupleVal_idxOf β hp]
    simp only [publish]
    exact eq_comm
  show (Q.curO (x ++ [s]), Q.curF (x ++ [s]), Q.bnd (x ++ [s])) = _ ↔ _
  rw [Prod.mk.injEq, Prod.mk.injEq, PlanQuery.Supports, htup, hobs, hO, hF]
  constructor
  · rintro ⟨h1, h2, h3⟩
    exact ⟨h3, h1, h2.symm⟩
  · rintro ⟨h3, h1, h2⟩
    exact ⟨h1, h2.symm, h3⟩

/-- D5.3 over the model: at a step whose dispatch state is node `x`'s modeled
state and whose index is `x`'s length, a committed settlement with
observation `O'`, frontier `F'`, and actual tuple `β` is supported only by a
node of `Post_Q(x, a)` passing D5.3's three tests, and the support test names
a node whenever one passes them. -/
theorem PlanQuery.d5_3_support {x : PNode R C Prm A} {a : PlannedAction A Prm}
    (ha : a ∈ Q.scope.acts) {O' : Observation R C} {F' : Entity} {β : List Entity}
    {s' : PlanState R C Prm}
    (hs : Q.settle x.length (Q.validator.st x) a (.committed (O', F', β)) = .committed s') :
    (∀ y, Q.validator.support s' x a = some y →
        y ∈ Q.postList x a ∧ Q.Supports x.length a O' F' β y) ∧
      ((∃ y ∈ Q.postList x a, Q.Supports x.length a O' F' β y) →
        ∃ y, Q.validator.support s' x a = some y) := by
  obtain ⟨_, _, _, he, -, rfl⟩ := PlanQuery.settle_eq_committed.mp hs
  cases he
  refine ⟨fun y hy => ?_, fun ⟨y, hy, hsup⟩ => ?_⟩
  · obtain ⟨hpost, hst⟩ := support_spec hy
    exact ⟨hpost, (Q.d5_3_state_iff ha hpost _ _ _).mp hst⟩
  · refine Option.isSome_iff_exists.mp ?_
    unfold Validator.support
    exact List.find?_isSome.mpr
      ⟨y, hy, @decide_eq_true _ (Classical.propDecidable _)
        ((Q.d5_3_state_iff ha hy _ _ _).mpr hsup)⟩

/-! ## T6.1 (C1) over the model -/

/-- T6.1 (C1) for any labels a route of the search returns: over a
structurally valid query, let `as` be labels of the query's scope, at most
`Q.H` of them, of cost `c` under the query's weights, and let the reference
validator execute them from the query's root against a world whose reads keep
the store. If it reports observed success with terminal read `t`, then (1)
the goal holds in the terminal read's observation, (2) the executed labels
with the supporting successors form a successful rebased route within the
horizon of cost `c`, each step an edge of the model from its witness, and (3)
every step dispatched under its current authority context at its dispatch
state and its commit was supported by a successor of its witness. The current
authority contexts are unconstrained. -/
theorem c1_route (hA : Q.Admitted)
    {w : World Au (PlanState R C Prm) (PlannedAction A Prm) (RawCommit R C) BlockReason
      PlanErr}
    (hw : ∀ j s, (w.read j s).2.2 = s.2.2)
    {as : List (PlannedAction A Prm)} {c : Nat} (hsc : ∀ a ∈ as, Q.labelScope a)
    (hlen : as.length ≤ Q.H) (hcost : labelCost Q.weight [] as = c)
    {t : PlanState R C Prm} {ys : List (PNode R C Prm A)}
    (hexec : execute Q.validator w 0 (Q.validator.st []) [] as = .observedSuccess t ys) :
    Q.goalAt t.1 ∧
      (RRoute Q.model (rebaseAt Q.validator w) 0 [] (witnessTrace as ys) ∧
        (witnessTrace as ys).length ≤ Q.H ∧
        Q.model.goal (rendOf (rebaseAt Q.validator w) 0 [] (witnessTrace as ys)) ∧
        (witnessTrace as ys).map Prod.fst = as ∧
        rcost Q.model (rebaseAt Q.validator w) 0 [] (witnessTrace as ys) = c) ∧
      Chain Q.validator w 0 [] as ys := by
  obtain ⟨hgoal, hroute, hchain⟩ :=
    t6_1_route (t5_1_faithful hA) PlanQuery.prefixWeights (Q.rebases hw)
      (fun j y => labelsOf_rebaseNode _ _ y) hsc hlen hcost hexec
  refine ⟨?_, hroute, hchain⟩
  simp only [PlanQuery.validator, Except.ok.injEq] at hgoal
  exact (PlanQuery.evalGoal_iff hA _).mp hgoal

/-- T6.1 (C1) for D4.6: let the reference search over a planning query return
`Optimal(route, c)` from complete traversal. Query validity follows from the
search's own validation on an initial observation meeting O1's support clause
(D6.1 premise 3), and T4.4 gives the route's labels `c1_route`'s premises. Let
the first dispatch read observation `O` and frontier `F`: the execution
starts at the root of the query rerooted there, which has the same scope,
horizon, and weights, so it has `c1_route`'s three conclusions. -/
theorem c1 (hO1 : Q.init.Supported)
    {route : Trace (PNode R C Prm A) (PlannedAction A Prm)} {c : Nat}
    (hsearch : (search runOps Q.iface Q.H).out = .ok (some (route, c)))
    {O : Observation R C} {F : Entity}
    {w : World Au (PlanState R C Prm) (PlannedAction A Prm) (RawCommit R C) BlockReason
      PlanErr}
    (hw : ∀ j s, (w.read j s).2.2 = s.2.2)
    {t : PlanState R C Prm} {ys : List (PNode R C Prm A)}
    (hexec : execute (Q.reroot O F).validator w 0 ((Q.reroot O F).validator.st []) []
      (route.map Prod.fst) = .observedSuccess t ys) :
    (Q.reroot O F).goalAt t.1 ∧
      (RRoute (Q.reroot O F).model (rebaseAt (Q.reroot O F).validator w) 0 []
          (witnessTrace (route.map Prod.fst) ys) ∧
        (witnessTrace (route.map Prod.fst) ys).length ≤ Q.H ∧
        (Q.reroot O F).model.goal (rendOf (rebaseAt (Q.reroot O F).validator w) 0 []
          (witnessTrace (route.map Prod.fst) ys)) ∧
        (witnessTrace (route.map Prod.fst) ys).map Prod.fst = route.map Prod.fst ∧
        rcost (Q.reroot O F).model (rebaseAt (Q.reroot O F).validator w) 0 []
          (witnessTrace (route.map Prod.fst) ys) = c) ∧
      Chain (Q.reroot O F).validator w 0 [] (route.map Prod.fst) ys := by
  have hv : Q.iface.validate.out = .ok () := by
    rw [search_run] at hsearch
    obtain ⟨⟨⟩, hv, _⟩ := runBind_ok hsearch
    exact hv
  have hQ := PlanQuery.valid_of_validate hO1 hv
  obtain ⟨_, _, hopt⟩ := t4_4 (t4_1_sound hQ) hsearch
  obtain ⟨hsucc, hcost, _⟩ := hopt route c rfl
  obtain ⟨hsc, hlen, hc⟩ :=
    route_labels (t5_1_faithful hQ.1) PlanQuery.prefixWeights hsucc.1 hsucc.2.1 hcost
  exact c1_route (Q := Q.reroot O F) hQ.1 hw hsc hlen hc hexec

/-- T6.1 (C1) when nothing commits between planning and the terminal check:
every read returns the committed state, so the execution starts at the
query's own root, each witness is the previous supporting successor, and the
executed labels with the witnesses form a successful route from the root of
cost `c`, each witness a completed nominal trace. -/
theorem c1_quiet (hO1 : Q.init.Supported)
    {route : Trace (PNode R C Prm A) (PlannedAction A Prm)} {c : Nat}
    (hsearch : (search runOps Q.iface Q.H).out = .ok (some (route, c)))
    {w : World Au (PlanState R C Prm) (PlannedAction A Prm) (RawCommit R C) BlockReason
      PlanErr}
    (hq : ∀ j s, w.read j s = s)
    {t : PlanState R C Prm} {ys : List (PNode R C Prm A)}
    (hexec : execute Q.validator w 0 (Q.validator.st []) [] (route.map Prod.fst) =
      .observedSuccess t ys) :
    Q.goalAt t.1 ∧
      (Succ Q.model Q.H [] (witnessTrace (route.map Prod.fst) ys) ∧
        (witnessTrace (route.map Prod.fst) ys).map Prod.fst = route.map Prod.fst ∧
        cost Q.model [] (witnessTrace (route.map Prod.fst) ys) = c ∧
        NomTrace Q.native.idComp Q.native.alias_of Q.native.controls
          Q.native.focus Q.native.containment Q.native.marker Q.native.mt Q.init Q.initF
          (endOf [] (witnessTrace (route.map Prod.fst) ys))) ∧
      Chain Q.validator w 0 [] (route.map Prod.fst) ys := by
  have hv : Q.iface.validate.out = .ok () := by
    rw [search_run] at hsearch
    obtain ⟨⟨⟩, hv, _⟩ := runBind_ok hsearch
    exact hv
  have hQ := PlanQuery.valid_of_validate hO1 hv
  obtain ⟨hgoal, ⟨hsucc, hlab, hcost⟩, hchain⟩ :=
    t6_1_quiet (t4_1_sound hQ) (t5_1_faithful hQ.1) PlanQuery.prefixWeights
      (Q.rebases fun j s => by rw [hq]) hq hsearch hexec
  refine ⟨?_, ⟨hsucc, hlab, hcost, (t4_1_witness hQ hsucc.1).1⟩, hchain⟩
  simp only [PlanQuery.validator, Except.ok.injEq] at hgoal
  exact (PlanQuery.evalGoal_iff hQ.1 _).mp hgoal

/-! ## C-D3.7: the reduction sets `N`, `B`, `E`, and `W` -/

/-- The identity a `Constant` term names. -/
def Term.constVal : Term Prm L → Option Entity
  | .constant i => some i
  | _ => none

/-- The value a free term (`Actor`, `Input`, `Result`) takes under `η`; a
local or a constant is not a free term. -/
def Term.freeVal (η : Env Prm) : Term Prm L → Option Entity
  | .actor => some η.actor
  | .input q => some (η.inputVal q)
  | .result q => some (η.resultVal q)
  | .local _ => none
  | .constant _ => none

/-- `p` fixes the value under `η` of every free term in `ts`. -/
def FixesFree (p : Entity ≃ Entity) (η : Env Prm) (ts : List (Term Prm L)) : Prop :=
  ∀ t ∈ ts, ∀ v, t.freeVal η = some v → p v = v

/-- The `Constant` identities a formula names. -/
def Formula.constants (F : Formula Prm L R C) : Finset Entity :=
  (F.terms.filterMap Term.constVal).toFinset

/-- The `Constant` identities a schema's guards and effects name. -/
def Schema.constants (α : Schema R C Prm L Au) : Finset Entity :=
  ((α.guards.flatMap Formula.terms ++ α.effectList.flatMap Effect.terms).filterMap
    Term.constVal).toFinset

/-- The knowledge-set members a witness mask enumerates; the canonical
domain enumerates none. -/
def maskMembers : Option (Finset Entity) → Finset Entity
  | none => ∅
  | some K => K

/-- The knowledge-set members of a schema's guard masks. -/
def Schema.maskMembers (α : Schema R C Prm L Au) : Finset Entity :=
  α.guardMasks.foldr (fun m acc => L0.maskMembers m ∪ acc) ∅

variable (Q)

/-- The participating affordances: those whose resolution mode the query's
policy admits (C-D3.9). -/
def PlanQuery.part : Finset A :=
  Finset.univ.filter fun a => (Q.schemas a).mode ∈ Q.policy

/-- C-D3.7's named set `N`: the query actor, every `Constant` of the goal and
of each participating schema's guards and effects, every value of a
participating `Known` domain, and the members of every knowledge mask of the
goal and of the participating guards. -/
def PlanQuery.N : Finset Entity :=
  insert Q.actor (Q.goal.constants ∪ maskMembers Q.goalMask ∪
    Q.part.biUnion fun a =>
      (Q.schemas a).constants ∪ (Q.schemas a).maskMembers ∪
        Finset.univ.biUnion (Q.known a))

/-- C-D3.7's fresh set `B`: the Create-bound identities across the trace. -/
def traceB (steps : List (TraceStep R C Prm A)) : Finset Entity :=
  steps.foldr (fun s acc => traceBOf s.es s.β ∪ acc) ∅

/-- C-D3.7's query-data set `E`: the Entity values of the exclusion tuples.
The C-D3.8 weight context holds no Entity value here: `WeightFn` reads only
planned labels, so its fixed data names no identity. -/
def PlanQuery.E : Finset Entity :=
  Q.X.biUnion fun t => (t.2.1 :: t.2.2).toFinset

/-- C-D3.7's witness demand `W`: the most locals the goal or any
participating guard declares. -/
def PlanQuery.W : Nat :=
  max Q.goal.locals.length
    (Q.part.sup fun a => ((Q.schemas a).guards.map fun F => F.locals.length).foldr max 0)

theorem le_foldr_max {l : List Nat} {n : Nat} (h : n ∈ l) : n ≤ l.foldr max 0 := by
  induction l with
  | nil => exact absurd h (by simp)
  | cons a rest ih =>
      rcases List.mem_cons.mp h with rfl | h
      · exact le_max_left _ _
      · exact le_trans (ih h) (le_max_right _ _)

/-- `W` bounds the locals of every participating formula. -/
theorem PlanQuery.locals_le_W :
    Q.goal.locals.length ≤ Q.W ∧
      ∀ a ∈ Q.part, ∀ F ∈ (Q.schemas a).guards, F.locals.length ≤ Q.W := by
  refine ⟨le_max_left _ _, fun a ha F hF => le_trans ?_ (le_max_right _ _)⟩
  exact le_trans (le_foldr_max
    (List.mem_map_of_mem (f := fun F : Formula Prm L R C => F.locals.length) hF))
    (Finset.le_sup (f := fun a => ((Q.schemas a).guards.map
      fun F => F.locals.length).foldr max 0) ha)

/-- C-D3.7's trace free-term values: the relabeling fixes the value of every
free term of the goal under its bindings, and at every position whose label
resolves, every free term of the schema's effects under the occurrence
environment and of its guards under the guard environment. -/
def PlanQuery.FixesTraceFree (p : Entity ≃ Entity)
    (steps : List (TraceStep R C Prm A)) : Prop :=
  FixesFree p Q.goalEnv Q.goal.terms ∧
    ∀ i (hi : i < steps.length) vs,
      resolveAction (getLt steps i hi).act (storeOfSteps Q.reg steps i) = some vs →
        FixesFree p (schemaEnv (Q.schemas (getLt steps i hi).act.affordance) Q.actor vs
            (getLt steps i hi).β)
          ((Q.schemas (getLt steps i hi).act.affordance).effectList.flatMap Effect.terms) ∧
        FixesFree p (schemaEnv (Q.schemas (getLt steps i hi).act.affordance) Q.actor vs
            fun _ => Q.actor)
          ((Q.schemas (getLt steps i hi).act.affordance).guards.flatMap Formula.terms)

/-- A C-D3.7 relabeling of a completed trace: a bijection that is the identity
on `N ∪ B ∪ E` and on every trace free-term value, and maps each head state to
a well-formed state at its frontier. The frontier counter is not an identity;
`mapTraceStep` leaves it alone. -/
structure PlanQuery.Relabeling (p : Entity ≃ Entity)
    (steps : List (TraceStep R C Prm A)) : Prop where
  named : fixes p Q.N
  fresh : fixes p (traceB steps)
  data : fixes p Q.E
  free : Q.FixesTraceFree p steps
  wf : ∀ s ∈ steps, WFTransport p s.O s.F

variable {Q}

theorem traceBOf_sub_traceB {steps : List (TraceStep R C Prm A)}
    {s : TraceStep R C Prm A} (hs : s ∈ steps) :
    traceBOf s.es s.β ⊆ traceB steps := by
  induction steps with
  | nil => exact absurd hs (by simp)
  | cons a rest ih =>
      rcases List.mem_cons.mp hs with rfl | h
      · exact Finset.subset_union_left
      · exact (ih h).trans Finset.subset_union_right

theorem PlanQuery.sub_N {a : A} (ha : a ∈ Q.part) :
    (Q.schemas a).constants ⊆ Q.N ∧ (Q.schemas a).maskMembers ⊆ Q.N ∧
      ∀ q, Q.known a q ⊆ Q.N := by
  have h : (Q.schemas a).constants ∪ (Q.schemas a).maskMembers ∪
      Finset.univ.biUnion (Q.known a) ⊆ Q.N := fun x hx =>
    Finset.mem_insert_of_mem (Finset.mem_union_right _
      (Finset.mem_biUnion.mpr ⟨a, ha, hx⟩))
  refine ⟨fun x hx => h ?_, fun x hx => h ?_, fun q x hx => h ?_⟩
  · simp [hx]
  · simp [hx]
  · exact Finset.mem_union_right _ (Finset.mem_biUnion.mpr ⟨q, Finset.mem_univ _, hx⟩)

/-- A formula whose constants and free-term values a relabeling fixes meets
C-T1.4's premise. -/
theorem Formula.freeFixed_of_fixes {p : Entity ≃ Entity} {F : Formula Prm L R C}
    {η : Env Prm} {S : Finset Entity} (hc : ∀ i, Term.constant i ∈ F.terms → i ∈ S)
    (hS : fixes p S) (hf : FixesFree p η F.terms) : F.freeFixed p η := by
  intro a ha t ht
  have hmem : t ∈ F.terms := List.mem_flatMap.mpr ⟨a, ha, ht⟩
  cases t with
  | actor => exact hf _ hmem _ rfl
  | input q => exact hf _ hmem _ rfl
  | result q => exact hf _ hmem _ rfl
  | «local» x => trivial
  | constant i => exact hS i (hc i hmem)

theorem mem_constants_of {ts : List (Term Prm L)} {i : Entity}
    (h : Term.constant i ∈ ts) : i ∈ (ts.filterMap Term.constVal).toFinset :=
  List.mem_toFinset.mpr (List.mem_filterMap.mpr ⟨_, h, rfl⟩)

theorem mem_efEntities_resolve {η : Env Prm} {ρ : L → Entity}
    {ef : Effect Prm L R C Prm} {v : Entity}
    (hv : v ∈ efEntities (resolveEffect η ρ ef)) :
    ∃ t ∈ ef.terms, v = resolve t η ρ := by
  cases ef <;> simp_all [resolveEffect, efEntities, Effect.terms]

/-- The resolved effects of a schema are fixed when the relabeling fixes the
actor, the schema's constants, and the free-term values of its effects. -/
theorem fixesEffects_resolveEffects {p : Entity ≃ Entity} {α : Schema R C Prm L Au}
    {actor : Entity} {vs : List Entity} {β : Prm → Entity} {S : Finset Entity}
    (hS : fixes p S) (hact : actor ∈ S) (hc : α.constants ⊆ S)
    (hf : FixesFree p (schemaEnv α actor vs β) (α.effectList.flatMap Effect.terms)) :
    FixesEffects p (resolveEffects α actor vs β) := by
  intro ef hef v hv
  obtain ⟨ef0, hef0, rfl⟩ := List.mem_map.mp hef
  obtain ⟨t, ht, rfl⟩ := mem_efEntities_resolve hv
  have hmem : t ∈ α.effectList.flatMap Effect.terms := List.mem_flatMap.mpr ⟨_, hef0, ht⟩
  cases t with
  | actor => exact hf _ hmem _ rfl
  | input q => exact hf _ hmem _ rfl
  | result q => exact hf _ hmem _ rfl
  | «local» x => exact hS _ hact
  | constant i =>
      exact hS _ (hc (mem_constants_of (List.mem_append_right _ hmem)))

/-- A label of the query scope takes each `Known` value from a participating
`Known` domain. -/
theorem known_of_mem_acts {act : PlannedAction A Prm}
    (h : act ∈ (queryScope Q.toQuery).acts) :
    act.affordance ∈ Q.part ∧
      ∀ v, PlanArgument.known v ∈ act.inputs → ∃ q, v ∈ Q.known act.affordance q := by
  unfold queryScope at h
  obtain ⟨⟨a, ha⟩, -, hm⟩ := Finset.mem_biUnion.mp h
  obtain ⟨tuple, ht, rfl⟩ := Finset.mem_image.mp hm
  refine ⟨Finset.mem_filter.mpr ⟨Finset.mem_univ _, ha⟩, fun v hv => ?_⟩
  unfold candidateArgs at ht
  obtain ⟨f, hf, rfl⟩ := Finset.mem_image.mp ht
  obtain ⟨i, hi⟩ := List.mem_ofFn.mp hv
  have hfi := Finset.mem_pi.mp hf i (Finset.mem_univ _)
  rw [hi] at hfi
  rcases Finset.mem_union.mp hfi with h1 | h1
  · obtain ⟨w, hw, hwv⟩ := Finset.mem_image.mp h1
    cases hwv
    exact exists_known_of_mem_knownAt hw
  · obtain ⟨_, -, hpv⟩ := Finset.mem_image.mp h1
    cases hpv

/-- C-D3.7 to C-T3.4: a C-D3.7 relabeling of a completed nominal trace in the
query's scope meets every premise the C-T3.4 theorems take: `TraceRelabel`
(transition, provenance, weights), the exclusion set's fixity (exclusions),
and C-T1.4's premise for the goal and for each guard at each position
(formulas). -/
theorem cD3_7_relabel {idComp : C} {alias_of : R → Option C} {controls focus cont : R} {mark : C}
    {mt : R → RelMeta} {init : Observation R C} {initF : Entity}
    {steps : List (TraceStep R C Prm A)} {p : Entity ≃ Entity}
    (htr : NomTrace idComp alias_of controls focus cont mark mt init initF steps)
    (hsc : TraceInScope Q.reg Q.scope steps) (hp : Q.Relabeling p steps) :
    TraceRelabel p steps ∧ (∀ t ∈ Q.X, ∀ v ∈ t.2.1 :: t.2.2, p v = v) ∧
      Q.goal.freeFixed p Q.goalEnv ∧
      ∀ i (hi : i < steps.length) vs,
        resolveAction (getLt steps i hi).act (storeOfSteps Q.reg steps i) = some vs →
          ∀ F ∈ (Q.schemas (getLt steps i hi).act.affordance).guards,
            F.freeFixed p (schemaEnv (Q.schemas (getLt steps i hi).act.affordance)
              Q.actor vs fun _ => Q.actor) := by
  have hactor : Q.actor ∈ Q.N := Finset.mem_insert_self _ _
  have hpart : ∀ s ∈ steps, s.act.affordance ∈ Q.part := fun s hs =>
    (known_of_mem_acts (hsc.2.1 s hs)).1
  have hpos : ∀ i (hi : i < steps.length), (getLt steps i hi).act.affordance ∈ Q.part :=
    fun i hi => hpart _ (getLt_mem steps i hi)
  refine ⟨⟨?_, ?_, ?_, hp.wf, ?_⟩, ?_, ?_, ?_⟩
  · refine forall_mem_of_getLt fun i hi => ?_
    obtain ⟨vs, hres, hes, -, -⟩ := hsc.2.2.2.2.1 i hi
    rw [hes]
    exact fixesEffects_resolveEffects hp.named hactor (Q.sub_N (hpos i hi)).1
      ((hp.free.2 i hi vs hres).1)
  · exact fun s hs b hb => hp.fresh b (traceBOf_sub_traceB hs hb)
  · intro s hs
    obtain ⟨-, hk⟩ := known_of_mem_acts (hsc.2.1 s hs)
    show { s.act with inputs := s.act.inputs.map (mapPlanArgument p) } = s.act
    rw [mapArgs_id s.act.inputs p fun a ha v hv => by
      subst hv
      obtain ⟨q, hq⟩ := hk v ha
      exact hp.named v ((Q.sub_N (hpart s hs)).2.2 q hq)]
  · refine forall_mem_of_getLt fun i hi => ?_
    have hF : FrontierAt (getLt steps i hi).F (getLt steps i hi).O := (htr.2 i hi).1.1.1.1
    intro e he
    obtain ⟨d, hd, rfl⟩ := Finset.mem_image.mp he
    rw [Equiv.symm_apply_apply]
    exact hF.2.2 d hd
  · intro t ht v hv
    exact hp.data v (Finset.mem_biUnion.mpr ⟨t, ht, List.mem_toFinset.mpr hv⟩)
  · exact Formula.freeFixed_of_fixes (fun i hi => Finset.mem_insert_of_mem
      (Finset.mem_union_left _ (Finset.mem_union_left _ (mem_constants_of hi))))
      hp.named hp.free.1
  · intro i hi vs hres F hF
    refine Formula.freeFixed_of_fixes (fun j hj => (Q.sub_N (hpos i hi)).1
      (mem_constants_of (List.mem_append_left _ (List.mem_flatMap.mpr ⟨F, hF, hj⟩))))
      hp.named fun t ht => (hp.free.2 i hi vs hres).2 t
        (List.mem_flatMap.mpr ⟨F, hF, ht⟩)

/-! ## C-T3.4 formulas at a knowledge-scoped domain -/

/-- With the mask's members fixed, the transported domain is the image of the
original domain. -/
theorem maskDom_map (p : Entity ≃ Entity) (O : Observation R C)
    (m : Option (Finset Entity)) (hm : fixes p (maskMembers m)) :
    maskDom (Observation.map p O) m = (maskDom O m).image p := by
  cases m with
  | none => rfl
  | some K =>
      simp only [maskDom, Observation.map, Finset.image_inter _ _ p.injective,
        image_fix p K hm]

/-- C-T3.4 (formula component) over each formula's own C-D3.3 domain: the
canonical live domain, or a knowledge-scoped domain whose mask members the
relabeling fixes (they lie in `N`). -/
theorem cT3_4_formulas_masked {p : Entity ≃ Entity} {η : Env Prm}
    (Fm : Formula Prm L R C) (hfree : Fm.freeFixed p η)
    (m : Option (Finset Entity)) (hm : fixes p (maskMembers m)) (S : Observation R C) :
    formulaTrue cont mark (Observation.map p S) η Fm (maskDom (Observation.map p S) m) ↔
      formulaTrue cont mark S η Fm (maskDom S m) := by
  rw [maskDom_map p S m hm]
  exact cT1_4 p Fm _ hfree

/-- C-T3.4 (formula component, goal): under a C-D3.7 relabeling the goal has
the same truth over its masked domain in every transported state. -/
theorem PlanQuery.cT3_4_goal {p : Entity ≃ Entity} (hN : fixes p Q.N)
    (hfree : Q.goal.freeFixed p Q.goalEnv) (S : Observation R C) :
    Q.goalAt (Observation.map p S) ↔ Q.goalAt S :=
  cT3_4_formulas_masked Q.goal hfree Q.goalMask
    (fun x hx => hN x (Finset.mem_insert_of_mem
      (Finset.mem_union_left _ (Finset.mem_union_right _ hx)))) S

theorem mem_schema_maskMembers {α : Schema R C Prm L Au} {m : Option (Finset Entity)}
    (hm : m ∈ α.guardMasks) : maskMembers m ⊆ α.maskMembers := by
  unfold Schema.maskMembers
  generalize α.guardMasks = l at hm
  induction l with
  | nil => exact absurd hm (by simp)
  | cons a rest ih =>
      rcases List.mem_cons.mp hm with rfl | h
      · exact Finset.subset_union_left
      · exact (ih h).trans Finset.subset_union_right

/-- C-T3.4 (formula component, guards): under a C-D3.7 relabeling every guard
of a participating schema, each over its own masked domain, has the same
truth in every transported state, so the guard decision agrees. -/
theorem PlanQuery.cT3_4_guards {p : Entity ≃ Entity} (hN : fixes p Q.N) {a : A}
    (ha : a ∈ Q.part) {vs : List Entity}
    (hfree : ∀ F ∈ (Q.schemas a).guards,
      F.freeFixed p (schemaEnv (Q.schemas a) Q.actor vs fun _ => Q.actor))
    (S : Observation R C) :
    schemaGuards Q.native.containment Q.native.marker (Q.schemas a) Q.actor
        (Observation.map p S) vs =
      schemaGuards Q.native.containment Q.native.marker (Q.schemas a) Q.actor S vs := by
  unfold schemaGuards
  refine Bool.eq_iff_iff.mpr ?_
  simp only [List.all_eq_true, decide_eq_true_eq]
  refine forall₂_congr fun g hg => ?_
  have hF := List.of_mem_zip hg
  exact cT3_4_formulas_masked g.1 (hfree g.1 hF.1) g.2
    (fun x hx => hN x ((Q.sub_N ha).2.1 (mem_schema_maskMembers hF.2 hx))) S

end Plan

end L0

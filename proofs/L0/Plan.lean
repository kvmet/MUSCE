/-
  Layer 0 planning instantiation: the Section 1 through 3 model as the
  Section 4 search interface and the Section 5 reference validator, giving
  T4.1, T5.1, T5.4, and C1 (T6.1) of `docs/proofs/affordance-planning` over
  the model itself.

  A disagreement between these definitions and the specification is a bug in
  this file; the specification is ground truth.

  - D4.1 `PlanQuery`, `PlanQuery.Valid`; D4.2 `PNode`, `PlanQuery.model`
  - T4.1 `t4_1_sound`, `t4_1_noErr`, `t4_1_route_rep`, `t4_1_rep_route`,
    `t4_1_witness`, `t4_1_cover`
  - D5.1 `PlanQuery.dispatch`; T5.1 `t5_1`, `t5_1_faithful`
  - T5.4 `t5_4_frontier`
  - T6.1 `c1`
-/
import L0.Traces
import L0.Enumeration
import L0.Exec

set_option linter.unusedSectionVars false

namespace L0

section Plan

variable {R C Prm L A : Type} [Fintype R] [Fintype C] [Fintype Prm] [Fintype A]
  [DecidableEq R] [DecidableEq C] [DecidableEq Prm] [DecidableEq L] [DecidableEq A]

/-- The native descriptors the transition model reads (C-D2.2): the identity
component, each relation's alias component, the control and focus relations,
and each relation's metadata. -/
structure Native (R C : Type) where
  idComp : C
  alias_of : R → Option C
  controls : R
  focus : R
  mt : R → RelMeta

/-- A planning query (D4.1): the Section 3 query, the native descriptors, the
goal with its context, fixed input bindings, and witness mask, the C-D3.8
weight function, and the initial observation and frontier. A root goal
declares no goal inputs (C-D1.2); declared inputs form the explicit goal
context, valued by `goalInputs`. -/
structure PlanQuery (R C Prm L A : Type) extends Query R C Prm L A where
  native : Native R C
  goalCtx : Context R C Prm
  goal : Formula Prm L R C
  goalInputs : Prm → Entity
  goalMask : Option (Finset Entity)
  weight : WeightFn A Prm
  init : Observation R C
  initF : Entity

/-- A selected witness domain (C-D3.3): the live set, cut to the mask when
one is given. -/
def maskDom (O : Observation R C) : Option (Finset Entity) → Finset Entity
  | none => O.live
  | some K => O.live ∩ K

variable (Q : PlanQuery R C Prm L A)

/-- The goal's fixed free bindings: the query actor and the declared goal
inputs. No formula position admits a result term. -/
def PlanQuery.goalEnv : Env Prm := ⟨Q.actor, Q.goalInputs, fun _ => Q.actor⟩

/-- Query validity (D4.1): the Section 3 query is valid, the goal is admitted
in its context under its fixed bindings, and the initial observation is
coherent (C-D1.3) with a safe frontier (C-D3.4). -/
def PlanQuery.Valid : Prop :=
  Q.toQuery.Valid ∧ Formula.Admitted Q.goalCtx Q.goal ∧
    Q.goalEnv.Admitted Q.goalCtx ∧
    Q.init.Coherent Q.native.idComp Q.native.alias_of ∧ FrontierAt Q.initF Q.init

noncomputable def PlanQuery.reg : Registry R C Prm A :=
  registryOf Q.actor Q.policy Q.schemas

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
    Q.native.focus Q.native.mt (Q.curO x) (Q.curF x) (Q.bnd x)

/-- The step an emitted tuple adds at a node. -/
def PlanQuery.stepOf (x : PNode R C Prm A)
    (t : List (ResolvedEffect R C Prm) × PlannedAction A Prm × (Prm → Entity) ×
      Observation R C × Entity) : TraceStep R C Prm A :=
  ⟨t.2.1, t.1, t.2.2.1, Q.curO x, t.2.2.2.1, Q.curF x, t.2.2.2.2⟩

/-- D4.2 applicability of a C-D3.3 label: its mode is admitted, its inputs
resolve through the node's store, the actor and inputs are live, the gate
permits the fixed authority context, the guards hold, and the resolved
GroundAction is not excluded. -/
def PlanQuery.app (x : PNode R C Prm A) (a : PlannedAction A Prm) : Prop :=
  a ∈ Q.scope.acts ∧ Q.reg.modeAdmitted a.affordance = true ∧
    ∃ vs, resolveAction a (Q.bnd x) = some vs ∧
      applicable Q.reg (Q.curO x) Q.actor a vs ∧
      ¬Excluded Q.X (a.affordance, Q.actor, vs)

/-- `G_Q` of D4.3 at an observation: the goal under its fixed bindings, over
the live witnesses recomputed in that observation. -/
def PlanQuery.goalAt (O : Observation R C) : Prop :=
  formulaTrue O Q.goalEnv Q.goal (maskDom O Q.goalMask)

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
      Q.native.controls Q.native.focus Q.native.mt (Q.curO x) (Q.curF x)
      (Q.bnd x)).image fun t => x ++ [Q.stepOf x t]) ?_
  rintro y ⟨t, ht, _, rfl⟩
  exact ⟨t, ht, rfl⟩

/-! ## The search interface (D4.6 callbacks) -/

/-- The operational errors of the instantiation: a query that fails D4.1
validation, and a missing store key at dispatch (D5.1 item 1). -/
inductive PlanErr where
  | invalid
  | missing

/-- The goal evaluation of C-T1.3 at an observation. -/
def PlanQuery.evalGoal (O : Observation R C) : Bool :=
  evaluate O Q.goalEnv (maskDom O Q.goalMask) Q.goal.atoms Q.goal.locals
    fun _ => 0

/-- The orders the C-D3.9 procedure iterates in: the vocabularies and the
query's labels, each listed once. -/
noncomputable def PlanQuery.ord : Order R C Prm A :=
  ⟨Finset.univ.toList, Finset.univ.toList, Finset.univ.toList, Q.scope.acts.toList⟩

theorem PlanQuery.ord_covers : Q.ord.Covers Q.scope :=
  ⟨fun _ => Finset.mem_toList.mpr (Finset.mem_univ _),
    fun _ => Finset.mem_toList.mpr (Finset.mem_univ _),
    fun _ => Finset.mem_toList.mpr (Finset.mem_univ _),
    fun _ => Finset.mem_toList⟩

/-- The C-D3.9 procedure at a node and label, run uncut: its charged work and
its emitted tuples. -/
noncomputable def PlanQuery.postRun (x : PNode R C Prm A) (a : PlannedAction A Prm) :
    Run PlanErr Unit (List (SuccTuple R C Prm A)) :=
  enumLabel Q.reg Q.scope Q.ord Q.native.idComp Q.native.alias_of Q.native.controls
    Q.native.focus Q.native.mt (Q.curO x) (Q.curF x) (Q.bnd x) runOps [] a

/-- `Post_Q(x, a)` listed: the nodes the procedure's tuples extend `x` to. -/
noncomputable def PlanQuery.postList (x : PNode R C Prm A)
    (a : PlannedAction A Prm) : List (PNode R C Prm A) :=
  (labelOut Q.reg Q.scope Q.ord Q.native.idComp Q.native.alias_of Q.native.controls
    Q.native.focus Q.native.mt (Q.curO x) (Q.curF x) (Q.bnd x) a).map
    fun t => x ++ [Q.stepOf x t]

open Classical in
/-- The callbacks of D4.6 over the model. `post` charges the C-D3.9
procedure's counted work as one call (`enumLabel_atomic`); every other call
charges one unit. -/
noncomputable def PlanQuery.iface :
    Iface PlanErr (PNode R C Prm A) (PlannedAction A Prm) where
  validate := ⟨1, if Q.Valid then .ok () else .error .invalid⟩
  root := []
  goal x := ⟨1, .ok (Q.evalGoal (Q.curO x))⟩
  labels x := ⟨1, .ok (Q.scope.acts.filter (Q.app x)).toList⟩
  weight x a := ⟨1, .ok (Q.weight (labelsOf x) a)⟩
  post x a := ⟨(Q.postRun x a).work,
    (Q.postRun x a).out.map (List.map fun t => x ++ [Q.stepOf x t])⟩

theorem PlanQuery.post_out (x : PNode R C Prm A) (a : PlannedAction A Prm) :
    (Q.iface.post x a).out = .ok (Q.postList x a) := by
  show Except.map _ (Q.postRun x a).out = _
  rw [PlanQuery.postRun, enumLabel_out, List.nil_append]
  rfl

variable {Q}

theorem PlanQuery.valid_of_validate (h : Q.iface.validate.out = .ok ()) :
    Q.Valid := by
  classical
  by_contra hn
  simp [PlanQuery.iface, hn] at h

theorem PlanQuery.evalGoal_iff (hQ : Q.Valid) (O : Observation R C) :
    Q.evalGoal O = true ↔ Q.goalAt O :=
  cT1_3 O Q.goalEnv hQ.2.1.2.1 hQ.2.1.2.2.1 _ _

/-- C-D3.9 at a node: for a label of the query, the procedure's nodes are
exactly the model's successors. -/
theorem PlanQuery.mem_postList {x : PNode R C Prm A} {a : PlannedAction A Prm}
    (ha : a ∈ Q.scope.acts) {y : PNode R C Prm A} :
    y ∈ Q.postList x a ↔ Q.model.edge x a y := by
  unfold PlanQuery.postList
  rw [List.mem_map]
  constructor
  · rintro ⟨t, ht, rfl⟩
    obtain ⟨hs, hact⟩ := (mem_labelOut _ _ _ _ _ _ _ _ _ _ _ Q.ord_covers ha t).mp ht
    exact ⟨t, hs, hact, rfl⟩
  · rintro ⟨t, hs, hact, rfl⟩
    exact ⟨t, (mem_labelOut _ _ _ _ _ _ _ _ _ _ _ Q.ord_covers ha t).mpr ⟨hs, hact⟩,
      rfl⟩

/-- T4.1 (callbacks): over a valid query, the interface answers the model. -/
theorem t4_1_sound (hQ : Q.Valid) : Sound Q.iface Q.model where
  validate h := PlanQuery.valid_of_validate h
  goal x b h := by
    simp only [PlanQuery.iface, Except.ok.injEq] at h
    subst h
    exact PlanQuery.evalGoal_iff hQ _
  labels x ls h a := by
    classical
    simp only [PlanQuery.iface, Except.ok.injEq] at h
    subst h
    simp only [Finset.mem_toList, Finset.mem_filter]
    exact ⟨fun h => h.2, fun h => ⟨h.1, h⟩⟩
  post x a ys happ h y := by
    rw [PlanQuery.post_out, Except.ok.injEq] at h
    subst h
    exact PlanQuery.mem_postList happ.1
  weight x a w _ h := by
    simp only [PlanQuery.iface, Except.ok.injEq] at h
    exact h.symm

/-- T4.1 (no operational error): over a valid query, every call returns. -/
theorem t4_1_noErr (hQ : Q.Valid) : NoErr Q.iface where
  validate := by classical simp [PlanQuery.iface, hQ]
  goal _ := ⟨_, rfl⟩
  labels _ := ⟨_, rfl⟩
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
    {idComp : C} {alias_of : R → Option C} {controls focus : R}
    {mt : R → RelMeta} {init : Observation R C} {initF : Entity}
    {x : List (TraceStep R C Prm A)} {s : TraceStep R C Prm A} :
    repOk reg sc idComp alias_of controls focus mt init initF (x ++ [s]) ↔
      repOk reg sc idComp alias_of controls focus mt init initF x ∧
        s.O = lastO init x ∧ s.F = lastF initF x ∧
        ∃ c, emits reg sc idComp alias_of controls focus mt s.O s.F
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
    (idComp : C) (alias_of : R → Option C) (controls focus : R) (mt : R → RelMeta)
    (init : Observation R C) (initF : Entity) (H : Nat) :
    {x : List (TraceStep R C Prm A) |
      repOk reg sc idComp alias_of controls focus mt init initF x ∧
        x.length ≤ H}.Finite := by
  have hlen : ∀ n, {x : List (TraceStep R C Prm A) |
      repOk reg sc idComp alias_of controls focus mt init initF x ∧
        x.length = n}.Finite := by
    intro n
    induction n with
    | zero =>
        exact (Set.finite_singleton []).subset fun x hx =>
          List.length_eq_zero_iff.mp hx.2
    | succ n ih =>
        refine (ih.biUnion fun x _ =>
          (succSetL_finite reg sc idComp alias_of controls focus mt (lastO init x)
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

/-- An edge of the model extends the node by one represented step. -/
theorem PlanQuery.edge_iff {x y : PNode R C Prm A} {a : PlannedAction A Prm} :
    Q.model.edge x a y ↔ ∃ s, y = x ++ [s] ∧ s.act = a ∧ s.O = Q.curO x ∧
      s.F = Q.curF x ∧
      ∃ c, emits Q.reg Q.scope Q.native.idComp Q.native.alias_of
        Q.native.controls Q.native.focus Q.native.mt s.O s.F (Q.bnd x) c ∧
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

theorem PlanQuery.edge_rep {x y : PNode R C Prm A} {a : PlannedAction A Prm}
    (hx : repOk Q.reg Q.scope Q.native.idComp Q.native.alias_of
      Q.native.controls Q.native.focus Q.native.mt Q.init Q.initF x)
    (h : Q.model.edge x a y) :
    repOk Q.reg Q.scope Q.native.idComp Q.native.alias_of
      Q.native.controls Q.native.focus Q.native.mt Q.init Q.initF y ∧
      labelsOf y = labelsOf x ++ [a] := by
  obtain ⟨s, rfl, rfl, hO, hF, c, hem, he⟩ := PlanQuery.edge_iff.mp h
  exact ⟨repOk_snoc.mpr ⟨hx, hO, hF, c, hem, he⟩, by simp [labelsOf]⟩

/-- T4.1 (represented to modeled): a route from a represented node ends at a
represented trace whose labels extend the node's by the route's labels. -/
theorem t4_1_route_rep :
    ∀ {x : PNode R C Prm A} {s : Trace (PNode R C Prm A) (PlannedAction A Prm)},
      repOk Q.reg Q.scope Q.native.idComp Q.native.alias_of
        Q.native.controls Q.native.focus Q.native.mt Q.init Q.initF x →
      Route Q.model x s →
      repOk Q.reg Q.scope Q.native.idComp Q.native.alias_of
        Q.native.controls Q.native.focus Q.native.mt Q.init Q.initF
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
        Q.native.controls Q.native.focus Q.native.mt Q.init Q.initF steps →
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
      Q.native.focus Q.native.mt Q.init Q.initF (endOf [] s) ∧
      labelsOf (endOf [] s) = s.map Prod.fst := by
  obtain ⟨hrep, hl⟩ := t4_1_route_rep (x := []) ⟨trivial, fun i h => absurd h
    (Nat.not_lt_zero _)⟩ hs
  exact ⟨queryTraceSound hQ.1 _ _ _ _ _ hrep, by simpa [labelsOf] using hl⟩

/-- T4.1 (coverage): every completed nominal trace from the initial state
within the query scope and horizon, whose labels are candidate tuples of the
declared arity and whose applicability, schema correspondence, and exclusion
checks pass at every position, is the end of a route from the root with its
labels and length. -/
theorem t4_1_cover (hQ : Q.Valid) {steps : List (TraceStep R C Prm A)}
    (hH : steps.length ≤ Q.H)
    (htr : NomTrace Q.native.idComp Q.native.alias_of Q.native.controls
      Q.native.focus Q.native.mt Q.init Q.initF steps)
    (hmode : ∀ s ∈ steps, (Q.schemas s.act.affordance).mode ∈ Q.policy)
    (hβ : ∀ s ∈ steps, ∀ q, s.β q ∈ identities)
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
    ∃ s, Route Q.model [] s ∧ s.length ≤ Q.H ∧ endOf [] s = steps ∧
      s.map Prod.fst = labelsOf steps := by
  obtain ⟨s, hr, hend, hl⟩ := t4_1_rep_route
    (queryTraceComplete hQ.1 _ _ _ _ _ hH htr hmode hβ hFM harity hcand hres happ)
  refine ⟨s, hr, ?_, hend, hl⟩
  have := congrArg List.length hl
  simp only [List.length_map, labelsOf] at this
  omega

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
    simp only [PlanQuery.app, hO, hb]
  · show Q.weight (labelsOf x₁) a = Q.weight (labelsOf x₂) a
    rw [hl]

/-! ## The reference validator (D5.1 to D5.3) -/

/-- The first failing condition of D5.1 items 2 to 5. -/
inductive BlockReason where
  | liveness
  | gate
  | guard
  | excluded

/-- The committed state the validator reads: observation, frontier, store. -/
abbrev PlanState (R C Prm : Type) := Observation R C × Entity × Bnd Prm

variable (Q)

/-- The guards of affordance `a` under C-T1.3's evaluation, each over its
selected witness domain recomputed in `O`. -/
def PlanQuery.guardsEval (O : Observation R C) (a : A) (vs : List Entity) :
    Bool :=
  ((Q.schemas a).guards.zip (Q.schemas a).guardMasks).all fun p =>
    evaluate O (schemaEnv (Q.schemas a) Q.actor vs fun _ => Q.actor)
      (maskDom O p.2) p.1.atoms p.1.locals fun _ => 0

open Classical in
/-- D5.1 dispatch at the committed state, in item order: a missing store key
is an error; otherwise the first failing condition of items 2 to 5 blocks.
The gate reads the query's fixed authority context, T5.1's premise on the
current authority verdict. -/
noncomputable def PlanQuery.dispatch (st : PlanState R C Prm)
    (a : PlannedAction A Prm) : Dispatch BlockReason PlanErr :=
  match resolveAction a st.2.2 with
  | none => .error .missing
  | some vs =>
      if ¬(Q.actor ∈ st.1.live ∧ ∀ v ∈ vs, v ∈ st.1.live) then .blocked .liveness
      else if (Q.schemas a.affordance).auth vs = false then .blocked .gate
      else if Q.guardsEval st.1 a.affordance vs = false then .blocked .guard
      else if (a.affordance, Q.actor, vs) ∈ Q.X then .blocked .excluded
      else .ok

/-- The reference validator of D6.1 premise 5 over the model: a node's state
is its observation, frontier, and store; the terminal goal is C-T1.3's
evaluation on the committed observation. -/
noncomputable def PlanQuery.validator :
    Validator (PlanState R C Prm) (PNode R C Prm A) (PlannedAction A Prm)
      BlockReason PlanErr where
  st x := (Q.curO x, Q.curF x, Q.bnd x)
  post := Q.postList
  dispatch := Q.dispatch
  goal st := .ok (Q.evalGoal st.1)

/-- The label scope D5.1 does not recheck: the query's C-D3.3 labels of
admitted modes. -/
def PlanQuery.labelScope (a : PlannedAction A Prm) : Prop :=
  a ∈ Q.scope.acts ∧ Q.reg.modeAdmitted a.affordance = true

variable {Q}

theorem PlanQuery.guardsEval_eq {a : A} (hadm : Schema.Admitted (Q.schemas a))
    (O : Observation R C) (vs : List Entity) :
    Q.guardsEval O a vs = schemaGuards (Q.schemas a) Q.actor O vs := by
  unfold PlanQuery.guardsEval schemaGuards
  rw [Bool.eq_iff_iff, List.all_eq_true, List.all_eq_true]
  refine forall_congr' fun p => imp_congr_right fun hp => ?_
  obtain ⟨F, m⟩ := p
  have hF : F ∈ (Q.schemas a).guards := (List.of_mem_zip hp).1
  obtain ⟨_, hnd, hsc, _⟩ := hadm.2.2.2.2.2.2.1 F hF
  rw [cT1_3 O _ hnd hsc]
  simp only [decide_eq_true_eq]
  cases m <;> rfl

/-- T5.1: over a valid query, dispatch of a scoped label at a state whose
observation is a node's and whose store resolves the label as the node's
store does returns `ok` exactly when the label is applicable at the node.
The frontier is not read. -/
theorem t5_1 (hQ : Q.Valid) {x : PNode R C Prm A} {a : PlannedAction A Prm}
    (hsc : Q.labelScope a) {O : Observation R C} {F : Entity} {b : Bnd Prm}
    (hO : O = Q.curO x) (hb : resolveAction a b = resolveAction a (Q.bnd x)) :
    Q.dispatch (O, F, b) a = .ok ↔ Q.app x a := by
  classical
  subst hO
  have hg := PlanQuery.guardsEval_eq (a := a.affordance) (hQ.1.2.2.2.1 _)
    (Q.curO x)
  unfold PlanQuery.dispatch PlanQuery.app
  simp only [hb]
  cases hr : resolveAction a (Q.bnd x) with
  | none => simp
  | some vs =>
      simp only [hg, Option.some.injEq, exists_eq_left', applicable,
        PlanQuery.reg, registryOf, Excluded]
      simp only [PlanQuery.labelScope, PlanQuery.reg, registryOf] at hsc
      simp only [hsc, true_and]
      split_ifs <;> simp_all

theorem t5_1_faithful (hQ : Q.Valid) :
    Faithful Q.validator Q.model Q.labelScope where
  app_scope _ _ h := ⟨h.1, h.2.1⟩
  dispatch x a hsc := t5_1 hQ hsc rfl rfl
  post _ _ happ _ := PlanQuery.mem_postList happ.1
  goal x b h := by
    simp only [PlanQuery.validator, Except.ok.injEq] at h
    subst h
    exact PlanQuery.evalGoal_iff hQ _

/-- T5.4(2), legality: no live identity reaches `M` under a safe frontier
(C-D3.4), so `L(M)` admits no flipping pair. -/
theorem t5_4_frontier {O : Observation R C} {F : Entity} (h : FrontierAt F O) :
    maxIdentity ∉ O.live :=
  fun hm => absurd (lt_of_lt_of_le (h.2.2 _ hm) h.2.1) (lt_irrefl _)

/-! ## T6.1 (C1) over the model -/

/-- T6.1 (C1): let the reference search over a planning query return
`Optimal(route, c)` from complete traversal, and let the reference validator
execute the route's labels from the initial committed state. If it reports
observed success with terminal state `t`, then (1) the goal holds in the
terminal committed observation, (2) the executed labels with the witness
nodes form a successful route within the horizon of cost `c`, each witness a
completed nominal trace, and (3) every step dispatched at its committed state
and its commit was supported by a successor of its witness. Query validity
follows from the search's own validation. -/
theorem c1 {w : World (PlanState R C Prm) (PlannedAction A Prm) BlockReason PlanErr}
    {route : Trace (PNode R C Prm A) (PlannedAction A Prm)} {c : Nat}
    (hsearch : (search runOps Q.iface Q.H).out = .ok (some (route, c)))
    {t : PlanState R C Prm} {ys : List (PNode R C Prm A)}
    (hexec : execute Q.validator w 0 (Q.validator.st []) [] (route.map Prod.fst) =
      .observedSuccess t ys) :
    Q.goalAt t.1 ∧
      (Succ Q.model Q.H [] (witnessTrace (route.map Prod.fst) ys) ∧
        (witnessTrace (route.map Prod.fst) ys).map Prod.fst = route.map Prod.fst ∧
        cost Q.model [] (witnessTrace (route.map Prod.fst) ys) = c ∧
        NomTrace Q.native.idComp Q.native.alias_of Q.native.controls
          Q.native.focus Q.native.mt Q.init Q.initF
          (endOf [] (witnessTrace (route.map Prod.fst) ys))) ∧
      Chain Q.validator [] (route.map Prod.fst) ys := by
  have hv : Q.iface.validate.out = .ok () := by
    rw [search_run] at hsearch
    obtain ⟨⟨⟩, hv, _⟩ := runBind_ok hsearch
    exact hv
  have hQ := PlanQuery.valid_of_validate hv
  obtain ⟨hgoal, ⟨hsucc, hlab, hcost⟩, hchain⟩ :=
    t6_1 (t4_1_sound hQ) (t5_1_faithful hQ) PlanQuery.prefixWeights hsearch hexec
  refine ⟨?_, ⟨hsucc, hlab, hcost, (t4_1_witness hQ hsucc.1).1⟩, hchain⟩
  simp only [PlanQuery.validator, Except.ok.injEq] at hgoal
  exact (PlanQuery.evalGoal_iff hQ _).mp hgoal

end Plan

end L0

import Planning.Core

/-! X1-T2.2. Compare the full successor lists by membership, then lift to routes. -/

namespace Planning.Core
open L0 Transition

variable {R C P L A Au : Type}
    [DecidableEq P] [DecidableEq R] [DecidableEq C] [DecidableEq A]
    [Fintype P] [Fintype A] (Q : PlanQuery R C P L A Au)

def ready (s : Scene R C P A) (a : PlannedAction A P) (vs : List Entity) : Prop :=
  let α := Q.schemas a.affordance
  a ∈ Q.scope.acts ∧ α.mode ∈ Q.policy ∧ resolveAction a (store s.trace) = some vs ∧
    Q.actor ∈ s.node.core.live ∧ (∀ v ∈ vs, v ∈ s.node.core.live) ∧
    α.gate Q.auth Q.actor vs = true ∧
    (∀ pair ∈ α.guards.zip α.guardMasks,
      truth Q.native.containment Q.native.marker s.node.core (readings (model Q.native) s.node)
        (schemaEnv α Q.actor vs (fun _ => Q.actor)) ⟨pair.1.locals, pair.1.atoms.map Test.core⟩
        (maskDom s.node.core pair.2)) ∧ ¬Excluded Q.X (a.affordance, Q.actor, vs)

theorem ready_embed (x : PNode R C P A) (a : PlannedAction A P) (vs : List Entity) :
    ready Q (embed Q x) a vs ↔
      a ∈ Q.scope.acts ∧ Q.reg.modeAdmitted a.affordance = true ∧
      resolveAction a (Q.bnd x) = some vs ∧ applicable Q.reg (Q.curO x) Q.actor a vs ∧
      ¬Excluded Q.X (a.affordance, Q.actor, vs) := by
  simp only [ready, store_embed, core_truth, applicable, PlanQuery.reg, registryOf,
    schemaGuards, List.all_eq_true, decide_eq_true_eq, and_assoc]
  rfl

theorem applicable_iff (x : PNode R C P A) (a : PlannedAction A P) :
    (∃ vs, ready Q (embed Q x) a vs) ↔ Q.app x a := by
  simp only [ready_embed, PlanQuery.app, PlanQuery.appTest, exists_and_left]

variable [Fintype R] [Fintype C] [DecidableEq L]

noncomputable def vocabulary (Q : PlanQuery R C P L A Au) : Vocabulary R C :=
  ⟨Q.ord.rels, Q.ord.comps, Q.ord_covers.1, Q.ord_covers.2.1⟩

def edge (s : Scene R C P A) (a : PlannedAction A P) (t : Scene R C P A) : Prop :=
  let α := Q.schemas a.affordance
  let m := model Q.native
  ∃ vs, ready Q s a vs ∧
    observable m t ∈ (successors m (prediction α a Q.actor vs) s (vocabulary Q)
      (ordinary α a Q.actor vs) (fun _ _ _ => frontiers 0 maxIdentity)).map (observable m)

theorem edge_certified (valid : Q.toQuery.Valid) (x : PNode R C P A)
    (a : PlannedAction A P) (t : Scene R C P A) :
    edge Q (embed Q x) a t ↔
      ∃ vs β, ready Q (embed Q x) a vs ∧ SlotBinding Q.scope (Q.reg.resultSig a.affordance) β ∧
        (let es := Q.reg.effects a.affordance β vs
         NominalCertified Q.native.idComp Q.native.alias_of Q.native.controls Q.native.focus
           Q.native.containment Q.native.marker es Q.native.mt (Q.curO x) (traceBOf es β) β
           t.node.core (Q.curF x) t.frontier) ∧
        t.trace = (embed Q x).trace ++ [(a, binding (Q.reg.resultSig a.affordance) β)] := by
  have inputs : FrameInputs (model Q.native) (embed Q x) :=
    ⟨fun _ g => Fin.elim0 g, by simp [model], by simp [model]⟩
  apply exists_congr
  intro vs
  have ok := valid.schemas a.affordance
  rw [x1_t2_1 _ _ _ _ _ (scope _ _ _ _ ok) (by simp [prediction]) inputs,
    predicts_iff _ _ _ _ _ _ _ ok]
  simp only [← exists_and_left, SlotBinding, and_assoc]
  rfl

theorem edge_iff (valid : Q.toQuery.Valid) (x : PNode R C P A)
    (a : PlannedAction A P) (t : Scene R C P A) :
    edge Q (embed Q x) a t ↔ ∃ y, Q.model.edge x a y ∧ embed Q y = t := by
  rw [edge_certified Q valid]
  constructor
  · rintro ⟨vs, β, readyAt, slots, cert, tr⟩
    obtain ⟨ha, mode, res, app, ex⟩ := (ready_embed Q x a vs).mp readyAt
    let es := Q.reg.effects a.affordance β vs
    let s : TraceStep R C P A := ⟨a, es, β, Q.curO x, t.node.core, Q.curF x, t.frontier⟩
    obtain ⟨_, limit, live⟩ := cert.1.1.1.1
    have bounded : ∀ v ∈ vs, v ≤ maxIdentity := fun v hv =>
      (live v (app.2.1 v hv)).le.trans limit
    have cover := Q.scope_schemasCover a ha mode _ _ res bounded β slots
    have maximum : Q.scope.M = maxIdentity := by
      have conditions := (Check.all_add.mp valid).1
      simp only [Check.all_cons] at conditions
      exact conditions.2.2.1
    have finish : t.frontier ≤ Q.scope.M := maximum.symm ▸ cert.2.1.2
    have emitted := cT3_9_step_complete (s := s) (sc := Q.scope) (reg := Q.reg)
      (bnd := Q.bnd x) valid.maxLe _ _ _ _ _ _ _ cert cover ha slots finish
      rfl rfl rfl rfl rfl ⟨vs, res, rfl, app, ex⟩ mode
    refine ⟨x ++ [s], PlanQuery.edge_iff.mpr ⟨s, rfl, rfl, rfl, rfl, emitted⟩, ?_⟩
    apply scene_eq
    · exact lastO_snoc Q.init x s
    · exact lastF_snoc Q.initF x s
    · rw [tr]
      simp only [embed, List.map_append, List.map_singleton]
      rfl
  · rintro ⟨y, edgeAt, rfl⟩
    obtain ⟨_, ⟨c, hem, rfl⟩, rfl, rfl⟩ := edgeAt
    obtain ⟨vs, res, eq, app, ex⟩ := hem.1
    let s := Q.stepOf x (succEmit Q.scope Q.native.idComp Q.native.alias_of Q.native.controls
      Q.native.focus Q.native.mt (Q.curO x) (Q.curF x) c)
    have cert := emits_stepOk (s := s) (sc := Q.scope) valid.maxLe _ _ _ _ _ _ _ c hem
      rfl rfl rfl rfl rfl rfl
    refine ⟨vs, c.2.2.1.1, (ready_embed Q x _ _).mpr ⟨c.2.1.2, hem.2.1, res, app, ex⟩,
      c.2.2.1.2, ?_, ?_⟩
    · simp only [embed, PlanQuery.curO, PlanQuery.curF, lastO_snoc, lastF_snoc, succEmit, ← eq]
      exact cert
    · simp only [embed, List.map_append, List.map_singleton]
      rfl

theorem post_iff (valid : Q.toQuery.Valid) (x : PNode R C P A)
    (a : PlannedAction A P) (ha : a ∈ Q.scope.acts) (t : Scene R C P A) :
    edge Q (embed Q x) a t ↔ t ∈ (Q.postList x a).map (embed Q) := by
  rw [edge_iff Q valid, List.mem_map]
  exact exists_congr fun _ => and_congr_left' (Q.mem_postList ha).symm

def route : Scene R C P A → Trace (Scene R C P A) (PlannedAction A P) → Prop
  | _, [] => True
  | s, (a, t) :: rest => edge Q s a t ∧ route t rest

/-- Each prefix retains the action, state, frontier and all bindings for later references. -/
theorem x1_t2_2 (valid : Q.toQuery.Valid) (x : PNode R C P A)
    (tr : Trace (Scene R C P A) (PlannedAction A P)) :
    route Q (embed Q x) tr ↔
      ∃ path, Route Q.model x path ∧ path.map (fun p => (p.1, embed Q p.2)) = tr := by
  induction tr generalizing x with
  | nil => exact ⟨fun _ => ⟨[], trivial, rfl⟩, fun _ => trivial⟩
  | cons entry rest ih =>
    obtain ⟨a, t⟩ := entry
    rw [route, edge_iff Q valid]
    constructor
    · rintro ⟨⟨y, next, rfl⟩, tail⟩
      obtain ⟨path, ok, rfl⟩ := (ih y).mp tail
      exact ⟨(a, y) :: path, ⟨Q.edge_app next, next, ok⟩, rfl⟩
    · rintro ⟨_ | ⟨⟨b, y⟩, path⟩, ok, eq⟩
      · contradiction
      simp only [List.map_cons, List.cons.injEq, Prod.mk.injEq] at eq
      obtain ⟨⟨rfl, rfl⟩, rfl⟩ := eq
      obtain ⟨_, next, tail⟩ := ok
      exact ⟨⟨y, next, rfl⟩, (ih y).mpr ⟨path, tail, rfl⟩⟩

end Planning.Core

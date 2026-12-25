import Planning.Goals
import Planning.Frontier
import Planning.Routes

/-! X1-D2.5 and X1-D2.6. Only observable endpoints enter the search graph. -/

namespace Planning.Search
open L0 Transition

variable {G R C A P L : Type} {V F : C → Type} {S : G → Scale}
    [DecidableEq C] (q : Query A P L R V F S)

abbrev Observed (R A P : Type) (F : C → Type) (S : G → Scale) :=
  View R F S × Entity × List (Label A P × Results.Binding P)

structure Ready (s : Scene R A P F S) : Prop where
  frame : FrameInputs q.model s
  coherent : s.node.core.Coherent q.model.native
  frontier : FrontierAt s.frontier s.node.core

structure Point (q : Query A P L R V F S) where
  state : Observed R A P F S
  incoming : Bool
  represented : ∃ s : Scene R A P F S, Ready q s ∧ observable q.model s = state

noncomputable def Point.scene (p : Point q) := p.represented.choose

def point (s : Scene R A P F S) (h : Ready q s) (hit : Bool) : Point q :=
  ⟨observable q.model s, hit, s, h, rfl⟩

variable [DecidableEq P] [DecidableEq A] [DecidableEq L] [DecidableEq R]
    [Fintype P] [Fintype C] [Fintype R] [LinearOrder G]

def step (l : Label A P) (x : Action A) : Step (A × List Payload) P L R V S :=
  let α := q.schemas x.schema
  ⟨l, q.actor, (env q x.schema x.values).inputVal, α.known, α.witnesses, α.prediction,
    α.templates, α.declarationFilter, α.requestFilter⟩

open Classical in
/-- Pin admission depends only on the registered schema, so one table serves every node. -/
noncomputable def pinTable (a : A) : Bool :=
  decide (∀ l (x : Action A), x.schema = a → pinned (step q l x) q.model.native)

omit [DecidableEq A] [DecidableEq C] [DecidableEq L] [DecidableEq R] [Fintype P]
    [Fintype C] [Fintype R] [LinearOrder G] in
theorem pinTable_iff (l : Label A P) (x : Action A) :
    pinTable q x.schema ↔ pinned (step q l x) q.model.native := by
  classical
  rw [pinTable, decide_eq_true_eq]
  refine ⟨fun h => h l x rfl, ?_⟩
  intro h k y same
  simpa only [pinned, step, same] using h

noncomputable def admitted (s : Scene R A P F S) :=
  if s.trace.all (fun e => e.1.affordance.2.isEmpty) then
    (applicable q s).filter fun (_, x) => pinTable q x.schema
  else []

structure Registered : Prop where
  root : Ready q q.root
  empty : q.root.trace = []
  nativeKinds : let n := q.model.native
    Check.All (nativeKindConds n.mt n.containment n.controls)
  aliases : AliasesWF q.model.native.idComp q.model.native.alias_of
  prediction : ∀ a, let α := q.schemas a
    let Γ := context q α.inputs.toFinset α.prediction.roles
    Γ.Valid ∧ α.prediction.scoped Γ
  declaration : ∀ a, let α := q.schemas a
    (formulaChecks q α.inputs.toFinset α.prediction.roles α.declarationFilter).2
  templates : ∀ a p t, (q.schemas a).templates p = some t →
    (∀ r e, t.link r = some e → e ∈ identities) ∧
    ∀ g, (t.reading g).isSome → q.model.isOpaque g
  assigned : ∀ l x p t, (step q l x).templates p = some t → p ∈ created (step q l x)
  active : ∀ l x p, p ∈ created (step q l x) → p ∈ (q.schemas x.schema).prediction.roles
  nodup : ∀ a, (q.schemas a).ordinary.Nodup
  roles : ∀ l x p, p ∈ (q.schemas x.schema).ordinary ↔
    p ∈ (q.schemas x.schema).prediction.roles ∧ p ∉ created (step q l x)
  bounded : validate q → ∀ s, Ready q s → ∀ l x, (l, x) ∈ admitted q s →
    Bounded q.model (step q l x) s (q.schemas x.schema).ordinary (q.schemas x.schema).provide

omit [Fintype C] [LinearOrder G] in
theorem scope (reg : Registered q) (ok : validate q) (l : Label A P) (x : Action A) :
    BindingScope (step q l x) (q.schemas x.schema).ordinary :=
  ⟨reg.active l x, reg.nodup x.schema, reg.roles l x,
    filter_admitted q _ _ _ (reg.declaration x.schema),
    filter_admitted q _ _ _ (((validated q ok).2.2 x.schema).2)⟩

noncomputable def post (p : Point q) (l : Label A P) (x : Action A) :=
  let α := q.schemas x.schema
  restrictedSuccessors q.model (step q l x) (Point.scene q p) q.vocab α.ordinary α.provide

theorem frame (p : Point q) (l : Label A P) (x : Action A) {t} (h : t ∈ post q p l x)
    (reg : Registered q) (ok : validate q) (member : (l, x) ∈ admitted q (Point.scene q p)) :
    Ready q t := by
  have pre : Ready q (Point.scene q p) := p.represented.choose_spec.1
  obtain ⟨coherent, frontier, inputs, _⟩ :=
    successor_preserves q.model (step q l x) (Point.scene q p) q.vocab _ _
      (scope q reg ok l x) (reg.assigned l x) pre.frame
      (reg.bounded ok _ pre l x member) (Check.all_cons.mp reg.nativeKinds).1
      reg.aliases ((restricted_iff _ _ _ _ _ _ (reg.nodup x.schema) t).mp h).1
  exact ⟨inputs, coherent, frontier⟩

noncomputable def edges (reg : Registered q) (ok : validate q) (p : Point q) :
    List (Label A P × Point q) :=
  let s := Point.scene q p
  (admitted q s).attach.flatMap fun pair =>
    let l := pair.val.1
    let x := pair.val.2
    (post q p l x).attach.map fun t =>
      (l, point q t.val (frame q p l x t.property reg ok pair.property) (matchesRequest q s x))

noncomputable def edge (p : Point q) (l : Label A P) (r : Point q) : Prop :=
  let s := Point.scene q p
  let t := Point.scene q r
  ∃ x, ((∀ e ∈ s.trace, e.1.affordance.2 = []) ∧ allowed q s l x ∧
    pinned (step q l x) q.model.native) ∧ (requested q s x ↔ r.incoming) ∧
    within (q.schemas x.schema).ordinary t ∧ predicts q.model (step q l x) s t ∧
    ∃ b, t.trace = s.trace ++ [(l, b)] ∧
      offered (step q l x) (predecessor q.model (step q l x) s)
        (q.schemas x.schema).ordinary (q.schemas x.schema).provide b

omit [DecidableEq P] [DecidableEq A] [DecidableEq L] [DecidableEq R] [Fintype P]
    [Fintype C] [Fintype R] [LinearOrder G] in
theorem point_eq (r : Point q) (t : Scene R A P F S) (ht : Ready q t) (b : Bool) :
    point q t ht b = r ↔ observable q.model t = observable q.model (Point.scene q r) ∧
      b = r.incoming := by
  have eq : observable q.model (Point.scene q r) = r.state := r.represented.choose_spec.2
  rw [eq]
  cases r
  simp [point]

omit [Fintype C] [Fintype R] [LinearOrder G] in
theorem admitted_iff (ok : validate q) (s : Scene R A P F S) (l : Label A P) (x : Action A) :
    (l, x) ∈ admitted q s ↔ (∀ e ∈ s.trace, e.1.affordance.2 = []) ∧
      allowed q s l x ∧ pinned (step q l x) q.model.native := by
  unfold admitted
  split <;> rename_i h <;>
    simp only [List.all_eq_true, List.isEmpty_iff] at h <;>
    simp only [h, false_and, List.mem_filter,
      allowed_iff q s ok, pinTable_iff q l x, List.not_mem_nil]
  exact (and_iff_right h).symm

theorem edges_exact (reg : Registered q) (ok : validate q) (p : Point q) (l : Label A P) (r : Point q) :
    (l, r) ∈ edges q reg ok p ↔ edge q p l r := by
  let s := Point.scene q p
  let t := Point.scene q r
  have pre : Ready q s := p.represented.choose_spec.1
  have exactPost (x : Action A) (h : (l, x) ∈ admitted q s) :=
    successors_exact q.model (step q l x) s q.vocab _ _ (scope q reg ok l x) (reg.assigned l x)
      pre.frame (reg.bounded ok s pre l x h) t
  have restricted (x : Action A) := restricted_observable q.model (step q l x) s q.vocab _
    (q.schemas x.schema).provide (reg.nodup x.schema) t
  rw [edges, List.mem_flatMap]
  constructor
  · rintro ⟨⟨⟨a, x⟩, ready⟩, _, mem⟩
    obtain ⟨⟨u, hu⟩, _, eq⟩ := List.mem_map.mp mem
    obtain ⟨rfl, same⟩ := Prod.mk.inj eq
    obtain ⟨obs, hit⟩ := (point_eq q r _ _ _).mp same
    obtain ⟨mem, small⟩ := (restricted x).mp (List.mem_map.mpr ⟨u, hu, obs⟩)
    exact ⟨x, (admitted_iff q ok s _ x).mp ready, (request_iff q s ok x).symm.trans (by rw [hit]),
      small, (exactPost x ready).mp mem⟩
  · rintro ⟨x, ready, hit, below, valid⟩
    have ready := (admitted_iff q ok s l x).mpr ready
    have hit := Bool.eq_iff_iff.mpr ((request_iff q s ok x).trans hit)
    obtain ⟨u, hu, obs⟩ := List.mem_map.mp ((restricted x).mpr ⟨(exactPost x ready).mpr valid, below⟩)
    refine ⟨⟨(l, x), ready⟩, List.mem_attach _ _, List.mem_map.mpr ⟨⟨u, hu⟩, List.mem_attach _ _, ?_⟩⟩
    exact Prod.ext rfl ((point_eq q r u (frame q p l x hu reg ok ready) _).mpr ⟨obs, hit⟩)

abbrev Price (R A P : Type) (F : C → Type) (S : G → Scale) :=
  Observed R A P F S → List (Label A P) → Label A P →
    Observed R A P F S → Observed R A P F S → Nat

noncomputable def model (price : Price R A P F S) : Guided.Model (Point q) (Label A P) where
  goal p := achieved q (Point.scene q p) p.incoming
  edge := edge q
  weight p l r := price (observable q.model q.root) (p.state.2.2.map Prod.fst) l p.state r.state

end Planning.Search

import Planning.Goals
import Planning.Routes

/-! X1-D2.5 and X1-D2.6. Only observable endpoints enter the search graph. -/

namespace Planning.Search
open L0 Transition

variable {G R C A P L : Type} {V F : C → Type} {S : G → Scale}
    [DecidableEq C] (q : Query A P L R V F S)

abbrev Observed (R A P : Type) (F : C → Type) (S : G → Scale) :=
  View R F S × Entity × List (Label A P × Results.Binding P)

structure Point (q : Query A P L R V F S) where
  state : Observed R A P F S
  incoming : Bool
  represented : ∃ s : Scene R A P F S, FrameInputs q.model s ∧ observable q.model s = state

noncomputable def Point.scene (p : Point q) := p.represented.choose

def point (s : Scene R A P F S) (h : FrameInputs q.model s) (hit : Bool) : Point q :=
  ⟨observable q.model s, hit, s, h, rfl⟩

variable [DecidableEq P] [DecidableEq A] [DecidableEq L] [DecidableEq R]
    [Fintype P] [Fintype C] [Fintype R] [LinearOrder G]

def step (l : Label A P) (x : Action A) : Step (A × List Payload) P L R V S :=
  let α := q.schemas x.schema
  ⟨l, q.actor, (env q x.schema x.values).inputVal, α.known, α.witnesses, α.prediction,
    α.templates, α.declarationFilter, α.requestFilter⟩

structure Registered : Prop where
  root : FrameInputs q.model q.root
  empty : q.root.trace = []
  coherent : q.root.node.core.Coherent q.model.native
  frontier : FrontierAt q.root.frontier q.root.node.core
  acyclic : (q.model.native.mt q.model.native.containment).acyclic = true
  aliases : AliasesWF q.model.native.idComp q.model.native.alias_of
  scope : ∀ l x, BindingScope (step q l x) (q.schemas x.schema).ordinary
  assigned : ∀ l x p t, (step q l x).templates p = some t → p ∈ created (step q l x)
  bounded : ∀ l x s, Bounded q.model (step q l x) s
    (q.schemas x.schema).ordinary (q.schemas x.schema).provide


noncomputable def post (p : Point q) (l : Label A P) (x : Action A) :=
  let α := q.schemas x.schema
  successors q.model (step q l x) (Point.scene q p) q.vocab α.ordinary α.provide

omit [DecidableEq A] [Fintype P] in
theorem frame (p : Point q) (l : Label A P) (x : Action A) {t} (h : t ∈ post q p l x)
    (reg : Registered q) : FrameInputs q.model t :=
  (successor_preserves q.model (step q l x) (Point.scene q p) q.vocab _ _
    (reg.scope l x) (reg.assigned l x) p.represented.choose_spec.1
    (reg.bounded l x _) reg.acyclic reg.aliases h).2.2.1

open Classical in
noncomputable def admitted (s : Scene R A P F S) :=
  if s.trace.all (fun e => e.1.affordance.2.isEmpty) then
    (applicable q s).filter fun (l, x) => decide (pinned (step q l x) q.model.native)
  else []

noncomputable def edges (reg : Registered q) (p : Point q) : List (Label A P × Point q) :=
  let s := Point.scene q p
  (admitted q s).flatMap fun (l, x) =>
    (post q p l x).attach.map fun t =>
      (l, point q t.val (frame q p l x t.property reg) (matchesRequest q s x))

noncomputable def edge (p : Point q) (l : Label A P) (r : Point q) : Prop :=
  let s := Point.scene q p
  let t := Point.scene q r
  ∃ x, ((∀ e ∈ s.trace, e.1.affordance.2 = []) ∧ allowed q s l x ∧
    pinned (step q l x) q.model.native) ∧ (requested q s x ↔ r.incoming) ∧
    predicts q.model (step q l x) s t ∧
    ∃ b, t.trace = s.trace ++ [(l, b)] ∧
      offered (step q l x) (predecessor q.model (step q l x) s)
        (q.schemas x.schema).ordinary (q.schemas x.schema).provide b

omit [DecidableEq P] [DecidableEq A] [DecidableEq L] [DecidableEq R] [Fintype P]
    [Fintype C] [Fintype R] [LinearOrder G] in
theorem point_eq (r : Point q) (t : Scene R A P F S) (ht : FrameInputs q.model t) (b : Bool) :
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
    simp only [h, false_and, List.mem_filter, decide_eq_true_iff,
      allowed_iff q s ok, List.not_mem_nil]
  exact (and_iff_right h).symm

theorem edges_exact (reg : Registered q) (ok : validate q) (p : Point q) (l : Label A P) (r : Point q) :
    (l, r) ∈ edges q reg p ↔ edge q p l r := by
  let s := Point.scene q p
  let t := Point.scene q r
  have exactPost (x : Action A) :=
    successors_exact q.model (step q l x) s q.vocab _ _ (reg.scope l x) (reg.assigned l x)
      p.represented.choose_spec.1 (reg.bounded l x s) t
  rw [edges, List.mem_flatMap]
  constructor
  · rintro ⟨⟨a, x⟩, ready, mem⟩
    obtain ⟨⟨u, hu⟩, _, eq⟩ := List.mem_map.mp mem
    obtain ⟨rfl, same⟩ := Prod.mk.inj eq
    obtain ⟨obs, hit⟩ := (point_eq q r _ _ _).mp same
    exact ⟨x, (admitted_iff q ok s _ x).mp ready, (request_iff q s ok x).symm.trans (by rw [hit]),
      (exactPost x).mp (List.mem_map.mpr ⟨u, hu, obs⟩)⟩
  · rintro ⟨x, ready, hit, valid⟩
    have ready := (admitted_iff q ok s l x).mpr ready
    have hit := Bool.eq_iff_iff.mpr ((request_iff q s ok x).trans hit)
    obtain ⟨u, hu, obs⟩ := List.mem_map.mp ((exactPost x).mpr valid)
    refine ⟨(l, x), ready, List.mem_map.mpr ⟨⟨u, hu⟩, List.mem_attach _ _, ?_⟩⟩
    exact Prod.ext rfl ((point_eq q r u (frame q p l x hu reg) _).mpr ⟨obs, hit⟩)

abbrev Price (R A P : Type) (F : C → Type) (S : G → Scale) :=
  Observed R A P F S → List (Label A P) → Label A P →
    Observed R A P F S → Observed R A P F S → Nat

noncomputable def model (price : Price R A P F S) : Guided.Model (Point q) (Label A P) where
  goal p := achieved q (Point.scene q p) p.incoming
  edge := edge q
  weight p l r := price (observable q.model q.root) (p.state.2.2.map Prod.fst) l p.state r.state

end Planning.Search

import Planning.Preservation

/-! X1-D2.4. Restrict each ordinary domain before taking the product. -/

namespace Planning.Transition
open L0 Results
set_option linter.unusedSectionVars false

variable {R C G A P L : Type} {V F : C → Type} {S : G → Scale}

def within (roles : List P) (t : State R A P F S) : Bool :=
  t.trace.getLast?.all fun entry =>
    roles.all fun i => (entry.2 i).all fun e => decide (e < t.frontier)

theorem within_iff (roles : List P) {t : State R A P F S} {xs l b}
    (tr : t.trace = xs ++ [(l, b)]) :
    within roles t ↔ ∀ i ∈ roles, ∀ e, b i = some e → e < t.frontier := by
  simp [within, tr, List.all_eq_true, Option.all_eq_true]

def restrictDomain (finish : Entity) (domain : P → List Entity) :=
  fun p => (domain p).filter fun e => decide (e < finish)

variable [DecidableEq P] [DecidableEq R] [DecidableEq C] [DecidableEq L]
  [Fintype C] [Fintype R] [LinearOrder G]
  (m : Model R V F S) (d : Step A P L R V S) (s : State R A P F S)
  (v : Vocabulary R C) (roles : List P) (provide : Predecessor S P R C → Binding P → P → List Entity)

theorem restricted_tuples (domain : P → List Entity) (nd : roles.Nodup) (seed b : Binding P)
    (finish : Entity) :
    b ∈ tuples (restrictDomain finish domain) roles seed ↔
      b ∈ tuples domain roles seed ∧ ∀ i ∈ roles, ∀ e, b i = some e → e < finish := by
  rw [tuples_exact _ _ nd, tuples_exact _ _ nd]
  simp only [fits, restrictDomain, List.mem_filter, decide_eq_true_eq]
  constructor
  · rintro ⟨mem, rest⟩
    refine ⟨⟨?_, rest⟩, ?_⟩
    · intro i hi
      obtain ⟨e, ⟨he, _⟩, eq⟩ := mem i hi
      exact ⟨e, he, eq⟩
    · intro i hi e eq
      obtain ⟨a, ⟨_, lt⟩, ha⟩ := mem i hi
      exact Option.some.inj (ha.symm.trans eq) ▸ lt
  · rintro ⟨⟨mem, rest⟩, small⟩
    refine ⟨?_, rest⟩
    intro i hi
    obtain ⟨e, he, eq⟩ := mem i hi
    exact ⟨e, ⟨he, small i hi e eq⟩, eq⟩

variable (pre : Predecessor S P R C)

def restrictedBindings (start : Entity) :=
  if FrontierAt start pre.core then
    (frontiers start maxIdentity).flatMap fun finish =>
      (allocations d start finish).flatMap fun seed =>
        let domain := fun p b => restrictDomain finish (provide p b)
        (predict pre domain roles seed d.declarationFilter d.requestFilter).map fun b => (finish, b)
  else []

theorem restricted_bindings (nd : roles.Nodup) (start finish : Entity) (b : Binding P) :
    (finish,b) ∈ restrictedBindings d roles provide pre start ↔
      (finish,b) ∈ bindings d pre roles provide start ∧
        ∀ i ∈ roles, ∀ e, b i = some e → e < finish := by
  unfold restrictedBindings bindings
  split
  · simp only [List.mem_flatMap, List.mem_map, Prod.mk.injEq, predict, List.mem_filter,
      restricted_tuples roles _ nd]
    constructor
    · rintro ⟨f, hf, seed, hs, c, ⟨⟨mem, lt⟩, tests⟩, hf1, hb⟩
      subst finish b
      exact ⟨⟨f, hf, seed, hs, c, ⟨mem, tests⟩, rfl, rfl⟩, lt⟩
    · rintro ⟨⟨f, hf, seed, hs, c, ⟨mem, tests⟩, hf1, hb⟩, lt⟩
      subst finish b
      exact ⟨f, hf, seed, hs, c, ⟨⟨mem, lt⟩, tests⟩, rfl, rfl⟩
  · simp

def restrictedSuccessors : List (State R A P F S) :=
  if liveTargets d s v then
    (restrictedBindings d roles provide (predecessor m d s) s.frontier).flatMap
      fun (finish, b) => (expand m d s v b).map fun node =>
        ⟨node, finish, s.trace ++ [(d.label, b)]⟩
  else []

theorem restricted_iff (nd : roles.Nodup) (t : State R A P F S) :
    t ∈ restrictedSuccessors m d s v roles provide ↔
      t ∈ successors m d s v roles provide ∧ within roles t := by
  unfold restrictedSuccessors successors
  split
  · simp only [List.mem_flatMap, List.mem_map]
    constructor
    · rintro ⟨⟨f,b⟩, h, node, mem, rfl⟩
      obtain ⟨old, lt⟩ := (restricted_bindings d roles provide _ nd _ f b).mp h
      exact ⟨⟨(f,b), old, node, mem, rfl⟩, (within_iff roles (t := ⟨node,f,s.trace ++ [(d.label,b)]⟩) (xs := s.trace)
        (l := d.label) (b := b) rfl).mpr lt⟩
    · rintro ⟨⟨⟨f,b⟩, h, node, mem, rfl⟩, small⟩
      refine ⟨(f,b), (restricted_bindings d roles provide _ nd _ f b).mpr ⟨h, ?_⟩, node, mem, rfl⟩
      exact (within_iff roles (t := ⟨node,f,s.trace ++ [(d.label,b)]⟩) (xs := s.trace) (l := d.label) (b := b) rfl).mp small
  · simp

theorem restricted_observable (nd : roles.Nodup) (t : State R A P F S) :
    observable m t ∈ (restrictedSuccessors m d s v roles provide).map (observable m) ↔
      observable m t ∈ (successors m d s v roles provide).map (observable m) ∧ within roles t := by
  have same (u : State R A P F S) (eq : observable m u = observable m t) :
      within roles u = within roles t := by
    simp only [observable, Prod.mk.injEq] at eq
    simp only [within, eq.2.1, eq.2.2]
  rw [List.mem_map, List.mem_map]
  constructor
  · rintro ⟨u, h, eq⟩
    obtain ⟨mem, small⟩ := (restricted_iff m d s v roles provide nd u).mp h
    exact ⟨⟨u, mem, eq⟩, (same u eq).symm.trans small⟩
  · rintro ⟨⟨u, mem, eq⟩, small⟩
    exact ⟨u, (restricted_iff m d s v roles provide nd u).mpr ⟨mem, (same u eq).trans small⟩, eq⟩

end Planning.Transition

namespace Planning.Core
open L0 Transition
set_option linter.unusedSectionVars false

variable {R C P L A Au : Type} [DecidableEq P] [DecidableEq R] [DecidableEq C] [DecidableEq A]
    [Fintype P] [Fintype A] [Fintype R] [Fintype C] [DecidableEq L] (Q : PlanQuery R C P L A Au)

def common (a : PlannedAction A P) (t : Scene R C P A) :=
  within (ordinary (Q.schemas a.affordance) a Q.actor []) t

def restrictedEdge (s : Scene R C P A) (a : PlannedAction A P) (t : Scene R C P A) : Prop :=
  let α := Q.schemas a.affordance
  let m := model Q.native
  ∃ vs, ready Q s a vs ∧
    observable m t ∈ (restrictedSuccessors m (prediction α a Q.actor vs) s (vocabulary Q)
      (ordinary α a Q.actor vs) (fun _ _ _ => frontiers 0 maxIdentity)).map (observable m)

theorem common_edge (valid : Q.toQuery.Valid) (s : Scene R C P A)
    (a : PlannedAction A P) (t : Scene R C P A) :
    restrictedEdge Q s a t ↔ edge Q s a t ∧ common Q a t := by
  unfold restrictedEdge edge
  simp only [← exists_and_right, and_assoc]
  apply exists_congr
  intro vs
  exact and_congr_right' (restricted_observable _ _ _ _ _ _
    (scope _ _ _ _ (valid.schemas a.affordance)).nodup t)

theorem common_post (valid : Q.toQuery.Valid) (x : PNode R C P A)
    (a : PlannedAction A P) (ha : a ∈ Q.scope.acts) (t : Scene R C P A) :
    restrictedEdge Q (embed Q x) a t ↔ t ∈ (Q.postList x a).map (embed Q) ∧ common Q a t := by
  rw [common_edge Q valid, post_iff Q valid _ _ ha]

def restrictedRoute : Scene R C P A → Trace (Scene R C P A) (PlannedAction A P) → Prop
  | _, [] => True
  | s, (a,t) :: rest => restrictedEdge Q s a t ∧ restrictedRoute t rest

theorem common_route (valid : Q.toQuery.Valid) (x : PNode R C P A)
    (tr : Trace (Scene R C P A) (PlannedAction A P)) :
    restrictedRoute Q (embed Q x) tr ↔
      ∃ path, Route Q.model x path ∧ (∀ e ∈ path, common Q e.1 (embed Q e.2)) ∧
        path.map (fun p => (p.1, embed Q p.2)) = tr := by
  have bridge (s : Scene R C P A) (xs : Trace (Scene R C P A) (PlannedAction A P)) :
      restrictedRoute Q s xs ↔ route Q s xs ∧ ∀ e ∈ xs, common Q e.1 e.2 := by
    induction xs generalizing s with
    | nil => simp [restrictedRoute, route]
    | cons e xs ih =>
      obtain ⟨a,t⟩ := e
      simp only [restrictedRoute, route, common_edge Q valid, ih, List.forall_mem_cons]
      exact ⟨fun h => ⟨⟨h.1.1,h.2.1⟩,h.1.2,h.2.2⟩, fun h => ⟨⟨h.1.1,h.2.1⟩,h.1.2,h.2.2⟩⟩
  rw [bridge, x1_t2_2 Q valid]
  constructor
  · rintro ⟨⟨path, ok, rfl⟩, small⟩
    refine ⟨path, ok, ?_, rfl⟩
    intro e he
    exact small (e.1, embed Q e.2) (List.mem_map.mpr ⟨e, he, rfl⟩)
  · rintro ⟨path, ok, small, rfl⟩
    refine ⟨⟨path, ok, rfl⟩, ?_⟩
    intro e he
    obtain ⟨a, ha, rfl⟩ := List.mem_map.mp he
    exact small a ha

end Planning.Core

/-
  Layer 0 execution and composition, generic layer: the D5.1 to D5.6
  reference validator over the Section 4 successor interface, T5.2, T5.3, and
  the combined theorem T6.1 (C1) of
  `docs/proofs/affordance-planning/05-execution-proof.md` and
  `06-composition-proof.md`. `L0/Plan.lean` instantiates the interface with the
  Section 1 through 3 model (T5.1, T5.4).

  A disagreement between these definitions and the specification is a bug in
  this file; the specification is ground truth.

  - D5.1 `Dispatch`; D5.2 `Handler`, `Commit`, `Validator.settle`; D5.3
    `Validator.support`, `Visits`, `Visits.execute_eq`; D5.6
    `StepResult`, `PlanResult`; the validator run `execute`
  - T5.2 `t5_2_dispatch`, `t5_2_route`
  - T5.3 `t5_3_success_supported`, `t5_3_support`, `t5_3_stop`
  - T5.4 `t5_4_sufficient`, `t5_4_flip`, `t5_4_reduce`
  - T6.1 `t6_1`
-/
import L0.Search

namespace L0

section Exec

variable {Au E N L S Raw Rsn : Type}

/-- The D5.1 dispatch verdict at the actual state: dispatchable, blocked on the
first failing condition of items 2 to 5, or an error (a missing store key or an
evaluation failure). -/
inductive Dispatch (Rsn E : Type) where
  | ok
  | blocked (reason : Rsn)
  | error (e : E)

/-- The raw outcome of the one handler run inside a D5.2 commit interval,
before the validator settles it: commitment with the payload `raw` taken
inside the interval, a reported refusal, or a commit failure. -/
inductive Handler (Raw Rsn E : Type) where
  | committed (raw : Raw)
  | refused (reason : Rsn)
  | error (e : E)

/-- The D5.2 outcome of a commit interval as the validator settles it: the
committed state (observation, frontier, and the store extended by the actual
result tuple, published last), a Contested or Opaque declination before the
first mutation, or an error. -/
inductive Commit (S Rsn E : Type) where
  | committed (s' : S)
  | refused (reason : Rsn)
  | error (e : E)

/-- D5.6 step results. A mismatch names a step, or the terminal check. -/
inductive StepResult (Rsn E : Type) where
  | committed
  | refused (reason : Rsn)
  | blocked (reason : Rsn)
  | mismatch (terminal : Bool)
  | error (e : E)

/-- D5.6 plan results. `observedSuccess` carries the terminal committed state
and the witness nodes of the supported commits. -/
inductive PlanResult (S N Rsn E : Type) where
  | observedSuccess (terminal : S) (witnesses : List N)
  | unsupported (step : Nat) (r : StepResult Rsn E)
  | error (e : E)

/-- The reference validator of D6.1 premise 5 over the Section 4 interface.
`st` is a node's modeled state (observation, frontier, store); `post` is the
node's enumerated `Post_Q`. Dispatch reads the current authority context
(D5.1 item 3) and the fresh committed state, and the terminal goal is
evaluated on the committed state. The authority context is not part of the
state `S`: D5.3 support compares states, and authority may change during
execution. `settle j s a h` is D5.2's internal validation of the raw handler
outcome `h` of step `j`, dispatched at state `s` with label `a`: it yields the
committed state, a refusal, or an error. -/
structure Validator (Au S N L Raw Rsn E : Type) where
  st : N → S
  post : N → L → List N
  dispatch : Au → S → L → Dispatch Rsn E
  settle : Nat → S → L → Handler Raw Rsn E → Commit S Rsn E
  goal : S → Except E Bool

open Classical in
/-- D5.3 support: a successor of the current witness node under the label
whose modeled state agrees with the committed state on every read, the
frontier, and the store (hence on the declared result tuple). The first such
successor in enumeration order becomes the next witness. -/
noncomputable def Validator.support (V : Validator Au S N L Raw Rsn E) (s' : S) (r : N)
    (a : L) : Option N :=
  (V.post r a).find? fun y => decide (V.st y = s')

/-- The world of an execution (D5.1, D5.2, D6.1 premise 4): the current
authority context at each step `j`, which the app supplies and which may
differ from step to step and from the query's fixed context, and, inside each
commit interval, the raw outcome of the handler run for step `j`, dispatched
at state `s` with label `a`, which the validator settles. -/
structure World (Au S L Raw Rsn E : Type) where
  auth : Nat → Au
  commit : Nat → S → L → Handler Raw Rsn E

/-- The validator run (D5.1 to D5.5) of a route's labels from step `j` at
committed state `s` and witness node `r`. Step `j` dispatches under the
world's current authority context `w.auth j`, and the validator settles the
world's raw handler outcome (`Validator.settle`). Every stop discards the
suffix. -/
noncomputable def execute (V : Validator Au S N L Raw Rsn E) (w : World Au S L Raw Rsn E) :
    Nat → S → N → List L → PlanResult S N Rsn E
  | j, s, _, [] =>
      match V.goal s with
      | .ok true => .observedSuccess s []
      | .ok false => .unsupported j (.mismatch true)
      | .error e => .error e
  | j, s, r, a :: as =>
      match V.dispatch (w.auth j) s a with
      | .blocked rsn => .unsupported j (.blocked rsn)
      | .error e => .unsupported j (.error e)
      | .ok =>
          match V.settle j s a (w.commit j s a) with
          | .refused rsn => .unsupported j (.refused rsn)
          | .error e => .unsupported j (.error e)
          | .committed s' =>
              match V.support s' r a with
              | none => .unsupported j (.mismatch false)
              | some y =>
                  match execute V w (j + 1) s' y as with
                  | .observedSuccess t ys => .observedSuccess t (y :: ys)
                  | res => res

/-- The run of `execute` from step `j` at committed state `s` and witness `r`
with labels `as` reaches step `k` at committed state `t`, witness `r'`, and
remaining labels `as'`: each earlier step dispatched, settled to a committed
state, and found support, the one branch on which `execute` continues. -/
inductive Visits (V : Validator Au S N L Raw Rsn E) (w : World Au S L Raw Rsn E) :
    Nat → S → N → List L → Nat → S → N → List L → Prop
  | here (j : Nat) (s : S) (r : N) (as : List L) : Visits V w j s r as j s r as
  | next {j : Nat} {s s' : S} {r y : N} {a : L} {as : List L} {k : Nat} {t : S} {r' : N}
      {as' : List L} :
      V.dispatch (w.auth j) s a = .ok → V.settle j s a (w.commit j s a) = .committed s' →
      V.support s' r a = some y → Visits V w (j + 1) s' y as k t r' as' →
      Visits V w j s r (a :: as) k t r' as'

/-- A run that reaches step `k` stops with the outcome of the run from step
`k` whenever that one stops: `Visits` follows `execute`. -/
theorem Visits.execute_eq {V : Validator Au S N L Raw Rsn E} {w : World Au S L Raw Rsn E}
    {j k : Nat} {s t : S} {r r' : N} {as as' : List L}
    (hv : Visits V w j s r as k t r' as') {res : PlanResult S N Rsn E}
    (hres : execute V w k t r' as' = res) (hstop : ∀ t' ys, res ≠ .observedSuccess t' ys) :
    execute V w j s r as = res := by
  induction hv with
  | here => exact hres
  | next hd hs hy _ ih =>
      cases res with
      | observedSuccess t' ys => exact absurd rfl (hstop t' ys)
      | unsupported _ _ => simp only [execute, hd, hs, hy, ih hres]
      | error _ => simp only [execute, hd, hs, hy, ih hres]

variable {M : Model N L}

/-- The validator reads what the model means at the query's fixed authority
context `auth`. `scope` is the query's label scope, which D5.1 does not
recheck: every applicable label lies in it, and for a label in it a dispatch
verdict under `auth` at a node's own state is `ok` exactly when the label is
applicable there (T5.1). `post` enumerates exactly the node's successors under
a scoped label, so it is empty when the label is not applicable (D4.2), and
the terminal goal on a node's state evaluates the node's goal. -/
structure Faithful (V : Validator Au S N L Raw Rsn E) (M : Model N L) (scope : L → Prop)
    (auth : Au) : Prop where
  app_scope : ∀ x a, M.app x a → scope a
  dispatch : ∀ x a, scope a → (V.dispatch auth (V.st x) a = .ok ↔ M.app x a)
  post : ∀ x a, scope a → ∀ y, y ∈ V.post x a ↔ M.app x a ∧ M.edge x a y
  goal : ∀ x b, V.goal (V.st x) = .ok b → (b = true ↔ M.goal x)

theorem support_spec {V : Validator Au S N L Raw Rsn E} {s' : S} {r y : N} {a : L}
    (h : V.support s' r a = some y) : y ∈ V.post r a ∧ V.st y = s' := by
  classical
  unfold Validator.support at h
  exact ⟨List.mem_of_find?_eq_some h, by simpa using List.find?_some h⟩

/-- The supported chain of an execution from step `j`: from witness `r`, each
label was dispatched under its step's current authority context `au j` at its
witness's modeled state, and its next witness is one of that witness's
enumerated successors under the label. -/
inductive Chain (V : Validator Au S N L Raw Rsn E) (au : Nat → Au) :
    Nat → N → List L → List N → Prop
  | nil (j : Nat) (r : N) : Chain V au j r [] []
  | cons {j : Nat} {r : N} {a : L} {y : N} {as : List L} {ys : List N} :
      V.dispatch (au j) (V.st r) a = .ok → y ∈ V.post r a → Chain V au (j + 1) y as ys →
      Chain V au j r (a :: as) (y :: ys)

/-- The last witness of a chain. -/
def lastNode : N → List N → N
  | r, [] => r
  | _, y :: ys => lastNode y ys

/-- T5.3 (no silent continuation) and T5.2: an execution that reports
observed success from a state equal to its witness node's modeled state passed,
at every step, dispatch under that step's current authority context at the
committed state and a support test over the witness node's successors; each
committed state equals its witness's modeled state, and the terminal goal
evaluated true on the terminal committed state. -/
theorem t5_3_success_supported {V : Validator Au S N L Raw Rsn E} {w : World Au S L Raw Rsn E} :
    ∀ (as : List L) (j : Nat) (s : S) (r : N) (t : S) (ys : List N),
      V.st r = s → execute V w j s r as = .observedSuccess t ys →
      Chain V w.auth j r as ys ∧ V.goal t = .ok true ∧ V.st (lastNode r ys) = t
  | [], j, s, r, t, ys, hs, h => by
      simp only [execute] at h
      split at h
      · cases h; exact ⟨.nil j r, by rename_i hg; exact hg, hs⟩
      · cases h
      · cases h
  | a :: as, j, s, r, t, ys, hs, h => by
      simp only [execute] at h
      cases hd : V.dispatch (w.auth j) s a with
      | blocked rsn => simp [hd] at h
      | error e => simp [hd] at h
      | ok =>
        cases hw : V.settle j s a (w.commit j s a) with
        | refused _ => simp [hd, hw] at h
        | error _ => simp [hd, hw] at h
        | committed s' =>
          cases hy : V.support s' r a with
          | none => simp [hd, hw, hy] at h
          | some y =>
            obtain ⟨hpost, hst⟩ := support_spec hy
            cases hrec : execute V w (j + 1) s' y as with
            | unsupported k r' => simp [hd, hw, hy, hrec] at h
            | error e => simp [hd, hw, hy, hrec] at h
            | observedSuccess t' ys' =>
              simp only [hd, hw, hy, hrec, PlanResult.observedSuccess.injEq] at h
              obtain ⟨rfl, rfl⟩ := h
              obtain ⟨hc, hgoal, hlast⟩ :=
                t5_3_success_supported as (j + 1) s' y t' ys' hst hrec
              exact ⟨.cons (by rw [hs]; exact hd) hpost hc, hgoal, hlast⟩

/-- The trace an execution witnesses: each label paired with its witness. -/
def witnessTrace (as : List L) (ys : List N) : Trace N L := as.zip ys

/-- The witness chain of an execution is a route of the model. Each witness is
a successor of the previous one under the label, so the label was applicable
there (D4.2): no step's current authority context need equal the query's. -/
theorem route_of_chain {V : Validator Au S N L Raw Rsn E} {scope : L → Prop} {auth : Au}
    (hF : Faithful V M scope auth) {au : Nat → Au} :
    ∀ {j : Nat} {r : N} {as : List L} {ys : List N}, Chain V au j r as ys →
      (∀ a ∈ as, scope a) →
      ys.length = as.length ∧ Route M r (witnessTrace as ys) ∧
        endOf r (witnessTrace as ys) = lastNode r ys
  | _, _, _, _, .nil _ r, _ => ⟨rfl, trivial, rfl⟩
  | _, r, a :: as, y :: ys, .cons _ hp hc, hsc => by
      obtain ⟨happ, hedge⟩ := (hF.post r a (hsc a List.mem_cons_self) y).mp hp
      obtain ⟨hl, hr, he⟩ := route_of_chain hF hc
        (fun a' ha' => hsc a' (List.mem_cons_of_mem _ ha'))
      exact ⟨by simp [hl], ⟨happ, hedge, hr⟩, he⟩

/-- T5.2(2): at a step whose committed state equals witness `r`'s modeled
state, and whose current authority context equals the query's fixed context
`auth` (T5.1's premise, for this step only), dispatch of a scoped label is
`ok` exactly when the label is applicable at `r`. -/
theorem t5_2_dispatch {V : Validator Au S N L Raw Rsn E} {scope : L → Prop} {auth : Au}
    (hF : Faithful V M scope auth) {r : N} {s : S} {v : Au} {a : L}
    (hs : V.st r = s) (hv : v = auth) (hsc : scope a) :
    V.dispatch v s a = .ok ↔ M.app r a := by
  subst hs hv
  exact hF.dispatch r a hsc

/-- T5.2(3): an execution of labels `as` from the root that reports observed
success witnesses a successful route with exactly those labels: the labels
with the witness nodes form a route of the model, the goal holds at its last
witness, and the terminal committed state is that witness's modeled state.
The current authority contexts are unconstrained (`route_of_chain`). -/
theorem t5_2_route {V : Validator Au S N L Raw Rsn E} {w : World Au S L Raw Rsn E}
    {scope : L → Prop} {auth : Au} (hF : Faithful V M scope auth) {as : List L} {r : N}
    {t : S}
    {ys : List N} (hsc : ∀ a ∈ as, scope a)
    (h : execute V w 0 (V.st r) r as = .observedSuccess t ys) :
    (witnessTrace as ys).map Prod.fst = as ∧ Route M r (witnessTrace as ys) ∧
      M.goal (endOf r (witnessTrace as ys)) ∧
      V.st (endOf r (witnessTrace as ys)) = t := by
  obtain ⟨hc, hgoal, hlast⟩ := t5_3_success_supported as 0 _ r t ys rfl h
  obtain ⟨hlen, hroute, hend⟩ := route_of_chain hF hc hsc
  refine ⟨?_, hroute, ?_, by rw [hend]; exact hlast⟩
  · simp [witnessTrace, List.map_fst_zip, hlen]
  · rw [hend]
    exact (hF.goal _ true (by rw [hlast]; exact hgoal)).mp rfl

/-- T5.3 (support verdict): a supported continuation is emitted only for a
successor of the current witness under the label whose modeled state equals
the committed state; equality of states is the conjunction of D5.3's three
conditions in the instantiation. -/
theorem t5_3_support {V : Validator Au S N L Raw Rsn E} {s' : S} {r y : N} {a : L}
    (h : V.support s' r a = some y) : y ∈ V.post r a ∧ V.st y = s' :=
  support_spec h

/-- T5.3 (stops): a stopped execution names a block, a refusal, an error, or a
mismatch, never a committed step. -/
theorem t5_3_stop {V : Validator Au S N L Raw Rsn E} {w : World Au S L Raw Rsn E} :
    ∀ (as : List L) (j : Nat) (s : S) (r : N) (k : Nat) (res : StepResult Rsn E),
      execute V w j s r as = .unsupported k res → res ≠ .committed
  | [], j, s, r, k, res, h => by
      simp only [execute] at h
      split at h <;> cases h; exact fun h' => by cases h'
  | a :: as, j, s, r, k, res, h => by
      simp only [execute] at h
      cases hd : V.dispatch (w.auth j) s a with
      | blocked rsn =>
          simp only [hd, PlanResult.unsupported.injEq] at h
          obtain ⟨rfl, rfl⟩ := h; exact fun h' => by cases h'
      | error e =>
          simp only [hd, PlanResult.unsupported.injEq] at h
          obtain ⟨rfl, rfl⟩ := h; exact fun h' => by cases h'
      | ok =>
        cases hw : V.settle j s a (w.commit j s a) with
        | refused rsn =>
            simp only [hd, hw, PlanResult.unsupported.injEq] at h
            obtain ⟨rfl, rfl⟩ := h; exact fun h' => by cases h'
        | error e =>
            simp only [hd, hw, PlanResult.unsupported.injEq] at h
            obtain ⟨rfl, rfl⟩ := h; exact fun h' => by cases h'
        | committed s' =>
          cases hy : V.support s' r a with
          | none =>
              simp only [hd, hw, hy, PlanResult.unsupported.injEq] at h
              obtain ⟨rfl, rfl⟩ := h; exact fun h' => by cases h'
          | some y =>
            cases hrec : execute V w (j + 1) s' y as with
            | observedSuccess t' ys' => simp [hd, hw, hy, hrec] at h
            | error e => simp [hd, hw, hy, hrec] at h
            | unsupported k' r' =>
              simp only [hd, hw, hy, hrec, PlanResult.unsupported.injEq] at h
              obtain ⟨rfl, rfl⟩ := h
              exact t5_3_stop as (j + 1) s' y k' r' hrec

/-! ### T5.4: observation sufficiency -/

/-- T5.4(1): every continuation decision is a function of the current
authority context, the committed state, the witness node, and the label, with
query data fixed in `V`. Equal inputs give equal dispatch, support, and
terminal goal verdicts. -/
theorem t5_4_sufficient (V : Validator Au S N L Raw Rsn E) {v₁ v₂ : Au} {s₁ s₂ : S}
    {r₁ r₂ : N} (hv : v₁ = v₂) (hs : s₁ = s₂) (hr : r₁ = r₂) (a : L) :
    V.dispatch v₁ s₁ a = V.dispatch v₂ s₂ a ∧ V.support s₁ r₁ a = V.support s₂ r₂ a ∧
      V.goal s₁ = V.goal s₂ := by
  subst hv hs hr
  exact ⟨rfl, rfl, rfl⟩

/-- T5.4(2): at a step whose witness has the single successor `y` under the
label (`Post_Q` is a set, so the enumerated list may repeat `y`), support
holds at `y`'s modeled state and fails at every other state, so two states
differing on any coordinate flip the support verdict. -/
theorem t5_4_flip (V : Validator Au S N L Raw Rsn E) {r y : N} {a : L}
    (hpost : ∀ z, z ∈ V.post r a ↔ z = y) :
    V.support (V.st y) r a = some y ∧
      ∀ s', s' ≠ V.st y → V.support s' r a = none := by
  classical
  unfold Validator.support
  refine ⟨?_, fun s' hs => ?_⟩
  · have hsome : ((V.post r a).find? fun z => decide (V.st z = V.st y)).isSome :=
      List.find?_isSome.mpr ⟨y, (hpost y).mpr rfl, decide_eq_true rfl⟩
    obtain ⟨z, hz⟩ := Option.isSome_iff_exists.mp hsome
    rw [hz, (hpost z).mp (List.mem_of_find?_eq_some hz)]
  · refine List.find?_eq_none.mpr fun z hz => ?_
    rw [(hpost z).mp hz]
    simpa using Ne.symm hs

/-- D5.4's invariance condition for a reduced validator that keeps `π s` of
each committed state: states agreeing under `π` get the same dispatch verdict
under each authority context, and the same support and terminal goal
verdicts. -/
def Invariant {S' : Type} (V : Validator Au S N L Raw Rsn E) (π : S → S') : Prop :=
  ∀ s₁ s₂, π s₁ = π s₂ →
    (∀ v a, V.dispatch v s₁ a = V.dispatch v s₂ a) ∧ V.goal s₁ = V.goal s₂ ∧
      ∀ r a, V.support s₁ r a = V.support s₂ r a

/-- T5.4(3): decisions computed from the retained slots `π s` alone agree with
the full validator's at every state exactly when the invariance condition
holds. -/
theorem t5_4_reduce {S' : Type} (V : Validator Au S N L Raw Rsn E) (π : S → S') :
    (∃ (d : Au → S' → L → Dispatch Rsn E) (g : S' → Except E Bool)
        (u : S' → N → L → Option N),
      ∀ s, (∀ v a, d v (π s) a = V.dispatch v s a) ∧ g (π s) = V.goal s ∧
        ∀ r a, u (π s) r a = V.support s r a) ↔
      Invariant V π := by
  classical
  constructor
  · rintro ⟨d, g, u, h⟩ s₁ s₂ he
    refine ⟨fun v a => ?_, ?_, fun r a => ?_⟩
    · rw [← (h s₁).1 v a, ← (h s₂).1 v a, he]
    · rw [← (h s₁).2.1, ← (h s₂).2.1, he]
    · rw [← (h s₁).2.2 r a, ← (h s₂).2.2 r a, he]
  · intro hI
    refine ⟨fun v s' a => if h : ∃ s, π s = s' then V.dispatch v (Classical.choose h) a
        else .ok,
      fun s' => if h : ∃ s, π s = s' then V.goal (Classical.choose h) else .ok false,
      fun s' r a => if h : ∃ s, π s = s' then V.support (Classical.choose h) r a
        else none,
      fun s => ?_⟩
    have hex : ∃ s₀, π s₀ = π s := ⟨s, rfl⟩
    obtain ⟨hd, hg, hu⟩ := hI _ s (Classical.choose_spec hex)
    simp only [dif_pos hex]
    exact ⟨hd, hg, hu⟩

/-- Every label of a route is applicable at some node. -/
theorem route_app : ∀ {x : N} {s : Trace N L}, Route M x s →
    ∀ a ∈ s.map Prod.fst, ∃ x', M.app x' a
  | _, [], _, _, h => by simp at h
  | x, (a', y) :: s, ⟨ha, _, hr⟩, a, h => by
      rcases List.mem_cons.mp h with rfl | h
      · exact ⟨x, ha⟩
      · exact route_app hr a h

/-- Weights read only the label prefix (D4.3): each node carries its labels,
the root has none, every successor extends its parent's labels by the edge's
label, and the weight is a function of the labels and the next label. -/
structure PrefixWeights (M : Model N L) (root : N) where
  labels : N → List L
  w : List L → L → Nat
  root_labels : labels root = []
  edge_labels : ∀ x a y, M.edge x a y → labels y = labels x ++ [a]
  wt_eq : ∀ x a, M.wt x a = w (labels x) a

/-- The cost of a label sequence after the prefix `pre` under prefix weights. -/
def labelCost (w : List L → L → Nat) : List L → List L → Nat
  | _, [] => 0
  | pre, a :: as => w pre a + labelCost w (pre ++ [a]) as

theorem cost_eq_labelCost {root : N} (P : PrefixWeights M root) :
    ∀ (x : N) (s : Trace N L), Route M x s →
      cost M x s = labelCost P.w (P.labels x) (s.map Prod.fst)
  | _, [], _ => rfl
  | x, (a, y) :: s, ⟨_, he, hr⟩ => by
      simp only [cost, List.map_cons, labelCost, P.wt_eq, ← P.edge_labels x a y he]
      rw [cost_eq_labelCost P y s hr]

/-- T6.1 (C1), over the interface, for any route the search returns: let
`route` be a route within the horizon at exact cost `c`, and let the faithful
reference validator execute the route's labels from the root's committed
state. If it reports observed success with terminal state `t`, then (1) the
goal is true at the terminal committed state, (2) the executed labels with the
witness nodes form a successful route within the horizon whose cost is `c`,
and (3) every step dispatched under its current authority context at its
committed state and its commit was supported by a successor of its witness
node. The current authority contexts are unconstrained: the witness chain is a
route because each witness is a successor under its label. Outcomes other than
observed success never reach this conclusion (`t5_3_stop`). -/
theorem t6_1_route {r : N} {H : Nat}
    {V : Validator Au S N L Raw Rsn E} {scope : L → Prop} {auth : Au}
    (hF : Faithful V M scope auth)
    (P : PrefixWeights M r)
    {w : World Au S L Raw Rsn E} {route : Trace N L} {c : Nat}
    (hroute : Route M r route) (hlen : route.length ≤ H) (hcost : cost M r route = c)
    {t : S} {ys : List N}
    (hexec : execute V w 0 (V.st r) r (route.map Prod.fst) =
      .observedSuccess t ys) :
    V.goal t = .ok true ∧
      (Succ M H r (witnessTrace (route.map Prod.fst) ys) ∧
        (witnessTrace (route.map Prod.fst) ys).map Prod.fst = route.map Prod.fst ∧
        cost M r (witnessTrace (route.map Prod.fst) ys) = c) ∧
      Chain V w.auth 0 r (route.map Prod.fst) ys := by
  obtain ⟨hc, hgoal, _⟩ := t5_3_success_supported _ 0 _ r t ys rfl hexec
  have hsc : ∀ a ∈ route.map Prod.fst, scope a := by
    intro a ha
    obtain ⟨x, hx⟩ := route_app hroute a ha
    exact hF.app_scope x a hx
  obtain ⟨hlenW, _, _⟩ := route_of_chain hF hc hsc
  obtain ⟨hlab, hrouteW, hg, _⟩ := t5_2_route hF hsc hexec
  have hlenT : (witnessTrace (route.map Prod.fst) ys).length = route.length := by
    simp [witnessTrace, hlenW]
  refine ⟨hgoal, ⟨⟨hrouteW, by rw [hlenT]; exact hlen, hg⟩, hlab, ?_⟩, hc⟩
  rw [cost_eq_labelCost P _ _ hrouteW, hlab, ← cost_eq_labelCost P _ _ hroute, hcost]

/-- T6.1 (C1) for D4.6: a sound search over a valid query that returns
`Optimal(route, c)` from complete traversal meets `t6_1_route`'s premises
(T4.4), so its execution has the same three conclusions. -/
theorem t6_1 {I : Iface E N L} (hS : Sound I M) {H : Nat}
    {V : Validator Au S N L Raw Rsn E} {scope : L → Prop} {auth : Au}
    (hF : Faithful V M scope auth)
    (P : PrefixWeights M I.root)
    {w : World Au S L Raw Rsn E} {route : Trace N L} {c : Nat}
    (hsearch : (search runOps I H).out = .ok (some (route, c)))
    {t : S} {ys : List N}
    (hexec : execute V w 0 (V.st I.root) I.root (route.map Prod.fst) =
      .observedSuccess t ys) :
    V.goal t = .ok true ∧
      (Succ M H I.root (witnessTrace (route.map Prod.fst) ys) ∧
        (witnessTrace (route.map Prod.fst) ys).map Prod.fst = route.map Prod.fst ∧
        cost M I.root (witnessTrace (route.map Prod.fst) ys) = c) ∧
      Chain V w.auth 0 I.root (route.map Prod.fst) ys := by
  obtain ⟨_, _, hopt⟩ := t4_4 hS hsearch
  obtain ⟨hsucc, hcost, _⟩ := hopt route c rfl
  exact t6_1_route hF P hsucc.1 hsucc.2.1 hcost hexec

end Exec

end L0

import L0.Canonical
import Planning.Edges

/-! X1-T2.4. Relocate the template seed and the repaired native observation together. -/

namespace Planning
open L0 Transition
set_option linter.unusedSectionVars false

variable {G R C A P L : Type} {V F : C → Type} {S : G → Scale}
  [DecidableEq C] [DecidableEq R] [Fintype R] (σ : Entity ≃ Entity)

namespace Patch

variable (p : Patch R P V S) (n : Native R C)

def move : Patch R P V S :=
  ⟨p.before.map σ, mapEffects σ p.effects, σ ∘ p.results, p.births.image σ, p.template ∘ σ.symm⟩

def slots := (createVals p.effects p.results).dedup

theorem slots_move : (move σ p).slots = p.slots.map σ := by
  simp only [slots, move, createVals_mapEffects, createVals_comp,
    List.dedup_map_of_injective σ.injective]

def Links : Prop := ∀ e t, p.template e = some t → ∀ r, (t.link r).map σ = t.link r

theorem seed_move (links : Links σ p) : (move σ p).seed = p.seed.map σ := by
  apply ObservationEq
  · ext e
    obtain ⟨i, rfl⟩ := σ.surjective e
    simp only [seed, Finset.mem_union, Finset.mem_filter]
    change _ ↔ σ i ∈ Finset.image σ _
    rw [mem_image_map]
    simp only [Finset.mem_union, Finset.mem_filter, move, Observation.map, mem_image_map,
      Function.comp_apply, Equiv.symm_apply_apply]
  · funext r e
    obtain ⟨i, rfl⟩ := σ.surjective e
    simp only [seed, move, Observation.map, Function.comp_apply, Equiv.symm_apply_apply, mem_image_map]
    cases ht : p.template i with
    | none => simp
    | some t => by_cases h : i ∈ p.births <;> simp [h, links i t ht r]
  · funext c e
    obtain ⟨i, rfl⟩ := σ.surjective e
    simp only [seed, move, Observation.map, Function.comp_apply, Equiv.symm_apply_apply, mem_image_map]

theorem pin_move (links : Links σ p) (r : R) (i : Entity) :
    (move σ p).pin n r (σ i) = (p.pin n r i).map σ := by
  have no : ((mapEffects σ p.effects).findSome? (exactPin n.alias_of r (σ i))).isNone =
      (p.effects.findSome? (exactPin n.alias_of r i)).isNone := by
    rw [Bool.eq_iff_iff, Option.isNone_iff_eq_none, Option.isNone_iff_eq_none,
      List.findSome?_eq_none_iff, List.findSome?_eq_none_iff]
    simp only [mapEffects, List.forall_mem_map]
    refine forall_congr' fun e => forall_congr' fun _ => ?_
    cases e <;> simp [exactPin, ResolvedEffect.map]
  simp only [pin, move, no, mem_image_map, Function.comp_apply, Equiv.symm_apply_apply]
  split
  · cases ht : p.template i with
    | none => rfl
    | some t => exact (links i t ht r).symm
  · rfl

theorem projects_move (links : Links σ p) {after} (h : p.projects n after) :
    (move σ p).projects n (after.map σ) := by
  obtain ⟨cand, honors, out⟩ := h
  refine ⟨cand.map σ, ?_, ?_⟩
  · intro r j hj t ht
    obtain ⟨i, rfl⟩ := σ.surjective j
    rw [pin_move σ p n links] at ht
    obtain ⟨v, hv, rfl⟩ := Option.map_eq_some_iff.mp ht
    rw [seed_move σ p links] at hj
    change σ i ∈ Uset _ (p.births.image σ) at hj
    rw [Uset_cov, mem_image_map] at hj
    rw [Candidate.relStar_map, honors r i hj v hv]
    rfl
  · rw [seed_move σ p links]
    simp only [move, ofCandidate_cov, out, Option.map_some]

theorem compact (links : Links σ p) {a b f : Entity} {after}
    (h : p.certified n a b after) (safe : FrontierAt f (p.before.map σ))
    (le : f ≤ a) (order : p.slots.map σ = List.range' f p.slots.length) :
    (move σ p).certified n f (f + p.slots.length) (after.map σ) ∧
      f + p.slots.length ≤ b := by
  obtain ⟨⟨_, _, eq, inj⟩, ⟨ab, hi⟩, sub, out⟩ := h
  have mem (e) : e ∈ p.slots ↔ e ∈ p.births := by simp [eq, slots]
  have cap : p.slots.length ≤ b - a := by
    rw [← List.toFinset_card_of_nodup (show p.slots.Nodup from List.nodup_dedup _), ← Nat.card_Ico]
    exact Finset.card_le_card fun e he => sub ((mem e).mp (List.mem_toFinset.mp he))
  have issued : (move σ p).births ⊆ Issued f (f + p.slots.length) := by
    intro e he
    obtain ⟨i, hi, rfl⟩ := Finset.mem_image.mp he
    exact Finset.mem_Ico.mpr (List.mem_range'_1.mp (order ▸ List.mem_map_of_mem ((mem i).mpr hi)))
  have limit : f + p.slots.length ≤ b := by
    simp only [Entity] at *
    omega
  refine ⟨⟨⟨safe, ?_, ?_, ?_⟩, ⟨Nat.le_add_right _ _, limit.trans hi⟩, issued, projects_move σ p n links out⟩, limit⟩
  · intro e he
    obtain ⟨low, high⟩ := Finset.mem_Ico.mp (issued he)
    exact ⟨low, high.le.trans (limit.trans hi)⟩
  · simp only [move, eq, createVals_mapEffects, createVals_comp, toFinset_map]
  · simp only [move, createParams_mapEffects]
    exact fun _ hx _ hy hxy => inj hx hy (σ.injective hxy)

end Patch

namespace Transition

variable (d : Step A P L R V S) (η : Env P)

structure FixedTerms : Prop where
  native : ∀ ef, Clause.core ef ∈ d.prediction.effects →
    ∀ t ∈ ef.terms, ∀ i, t = .constant i → σ i = i
  gauge : ∀ t g op, Clause.gauge t g op ∈ d.prediction.effects →
    ∀ i, t = .constant i → σ i = i

theorem native_move [Fintype C] [Fintype P] [DecidableEq P] [DecidableEq L] (fix : FixedTerms σ d) (zero : σ 0 = 0) :
    nativeEffects d (η.map σ) = mapEffects σ (nativeEffects d η) := by
  have z : (σ ∘ fun _ : L => 0) = fun _ => 0 := by simp [Function.comp_def, zero]
  rw [nativeEffects, nativeEffects, mapEffects, List.map_filterMap]
  apply List.filterMap_congr
  intro ef h
  cases ef with
  | gauge => rfl
  | core e =>
    have eq := resolveEffect_envMap (η := η) (ρ := fun _ => 0) σ (fix.native e h)
    rw [z] at eq
    exact congrArg some eq.symm

theorem template_move (es : List (ResolvedEffect R C P)) (i : Entity) :
    (mapEffects σ es).findSome? (owner (σ ∘ η.resultVal) (σ i)) =
      es.findSome? (owner η.resultVal i) := by
  induction es with
  | nil => rfl
  | cons e es ih =>
    simp only [mapEffects, List.map_cons, List.findSome?_cons] at *
    rw [ih]
    cases e <;> simp [owner, ResolvedEffect.map]

theorem changes_move [DecidableEq G] (fix : FixedTerms σ d) (zero : σ 0 = 0) (g : G) (e : Entity) :
    changes d (η.map σ) g (σ e) = changes d η g e := by
  apply List.filterMap_congr
  intro ef h
  cases ef with
  | core => rfl
  | gauge t j op =>
    have eq := resolve_envMap (η := η) (fix.gauge t j op h) (fun _ => 0)
    have z : (σ ∘ fun _ : L => 0) = fun _ => 0 := by simp [Function.comp_def, zero]
    rw [z] at eq
    simp only [eq, EmbeddingLike.apply_eq_iff_eq]

end Transition
end Planning

/-! X1-T2.4. One permutation acts on the entire trace, including ordinary bindings. -/

noncomputable section
namespace Planning.Search.Transport
open L0 Transition Modeled
set_option linter.unusedSectionVars false

variable {G R C A P L : Type} {V F : C → Type} {S : G → Scale}
  [DecidableEq C] [DecidableEq P] [DecidableEq R] [DecidableEq A] [DecidableEq L]
  [Fintype R] [Fintype C] [Fintype P] [LinearOrder G] (q : Query A P L R V F S) (σ : Entity ≃ Entity)

def bind (b : Results.Binding P) : Results.Binding P := fun p => (b p).map σ
def act (x : Action A) : Action A := {x with values := x.values.map σ}
def history (xs : List (Label A P × Results.Binding P)) :=
  xs.map fun e => (e.1, bind σ e.2)

def Renaming (field : (c : C) → F c → F c) (a b : Node R F S) : Prop :=
  b.core = a.core.map σ ∧
  (∀ c ∈ q.model.tracked, ∀ e, b.fixed c (σ e) = (a.fixed c e).map (field c)) ∧
  ∀ g, q.model.isOpaque g → ∀ e, projection b g (σ e) = projection a g e

def moveNode (field : (c : C) → F c → F c) (a : Node R F S) : Node R F S :=
  ⟨a.core.map σ, fun c e => (a.fixed c (σ.symm e)).map (field c),
    fun g e => a.initial g (σ.symm e), fun g e => a.edits g (σ.symm e)⟩

theorem moved (field : (c : C) → F c → F c) (a : Node R F S) :
    Renaming q σ field a (moveNode σ field a) := by
  exact ⟨rfl, by simp [moveNode], by simp [moveNode, projection, Observation.map]⟩

def FixedFormula (f : Planning.Formula S P L R C) : Prop :=
  ∀ a ∈ f.atoms, ∀ t ∈ a.terms, ∀ i, t = .constant i → σ i = i

def FixedCondition (c : Condition S P L R C) : Prop :=
  FixedFormula σ c.formula ∧ ∀ k, c.mask = some k → k.image σ = k

def FixedGoal : Prop :=
  match q.goal with
  | .state bs _ c => (∀ i, σ (bs i) = bs i) ∧ FixedCondition σ c
  | .perform _ fixed _ c => (∀ pe ∈ fixed, σ pe.2 = pe.2) ∧ FixedCondition σ c

structure Laws (field : (c : C) → F c → F c) : Prop where
  zero : σ 0 = 0
  upper : ∀ e, maxIdentity ≤ e → σ e = e
  actor : σ q.actor = q.actor
  root : Renaming q σ field q.root.node q.root.node
  known : ∀ a p e, e ∈ q.known a p → σ e = e
  guards : ∀ a c, c ∈ (q.schemas a).guards → FixedCondition σ c
  goal : FixedGoal q σ
  exclude : ∀ u x, (u, x) ∈ q.excluded → act σ x = x
  rules : ∀ r ∈ q.rules, (∀ pe ∈ r.fixed, σ pe.2 = pe.2) ∧ FixedCondition σ r.condition
  gate : ∀ x, q.gate q.actor (act σ x) = q.gate q.actor x
  terms : ∀ l x, FixedTerms σ (step q l x)
  masks : ∀ a, (q.schemas a).witnesses.image σ = (q.schemas a).witnesses
  decl : ∀ a, FixedFormula σ (q.schemas a).declarationFilter
  request : ∀ a, FixedFormula σ (q.schemas a).requestFilter
  links : ∀ a p t, (q.schemas a).templates p = some t → ∀ r, (t.link r).map σ = t.link r
  defaults : ∀ a p t, (q.schemas a).templates p = some t → ∀ c,
    (t.fixed c (q.model.project c)).map (field c) = t.fixed c (q.model.project c)
  reader : ∀ a b, Renaming q σ field a b → ∀ g e
    (u v : (d : {d // d ∈ q.model.readers.deps g}) → Entity → Option (S d.val).Value),
    (∀ d i, v d (σ i) = u d i) →
    let r := q.model.readers
    r.run g (σ e) (r.gather g (q.model.base (view q.model b) g) (σ e) v) =
      r.run g e (r.gather g (q.model.base (view q.model a) g) e u)
  provider : ∀ a b, Renaming q σ field a b → ∀ (l : Label A P) (x : Action A) seed p e,
    let α := q.schemas x.schema
    let pre := fun node y => predecessor q.model (step q l y) (⟨node, 0, []⟩ : Scene R A P F S)
    e ∈ α.provide (pre a x) seed p → σ e ∈ α.provide (pre b (act σ x)) (bind σ seed) p

variable {q σ} {field : (c : C) → F c → F c} (h : Laws q σ field)
include h

theorem reads {a b : Node R F S} (ren : Renaming q σ field a b) (g : G) (e : Entity) :
    readings q.model b g (σ e) = readings q.model a g e := by
  unfold readings
  conv_lhs => rw [Readers.read]
  conv_rhs => rw [Readers.read]
  have live : σ e ∈ b.core.live ↔ e ∈ a.core.live := by rw [ren.1]; exact mem_image_map _ _ _
  simp only [live]
  split
  · exact h.reader a b ren g e _ _ fun d i => reads ren d.val i
  · rfl
termination_by q.model.readers.rank g
decreasing_by exact q.model.readers.earlier g _ d.property

theorem formula {a b : Node R F S} (ren : Renaming q σ field a b)
    {f : Planning.Formula S P L R C} (fix : FixedFormula σ f) (η : Env P) (D : Finset Entity) :
    truth q.model.native.containment q.model.native.marker b.core (readings q.model b)
      (η.map σ) f (D.image σ) ↔
    truth q.model.native.containment q.model.native.marker a.core (readings q.model a) η f D := by
  have test (ρ : L → Entity) (t) (ht : t ∈ f.atoms) :
      holds q.model.native.containment q.model.native.marker b.core (readings q.model b)
        (η.map σ) (σ ∘ ρ) t ↔
      holds q.model.native.containment q.model.native.marker a.core (readings q.model a) η ρ t := by
    have eq := fun u hu => resolve_envMap (η := η) (fix t ht u hu) ρ
    rw [ren.1]
    cases t with
    | core => exact atomTrue_map_env eq
    | unary g e op => simp only [holds, eq e (by simp [Test.terms]), reads h ren]
    | compare g e t op =>
      simp only [holds, eq e (by simp [Test.terms]), eq t (by simp [Test.terms]), reads h ren]
  constructor
  · rintro ⟨ρ, mem, ok⟩
    refine ⟨σ.symm ∘ ρ, fun x hx => ?_, fun t ht => (test _ t ht).mp ?_⟩
    · obtain ⟨e, he, eq⟩ := Finset.mem_image.mp (mem x hx)
      simpa [Function.comp, ← eq] using he
    · simpa [Function.comp_def] using ok t ht
  · rintro ⟨ρ, mem, ok⟩
    exact ⟨σ ∘ ρ, fun x hx => Finset.mem_image_of_mem σ (mem x hx),
      fun t ht => (test ρ t ht).mpr (ok t ht)⟩


theorem condition {s t : Scene R A P F S} (ren : Renaming q σ field s.node t.node)
    {c : Condition S P L R C} (fix : FixedCondition σ c) (η : Env P) :
    satisfies q t (η.map σ) c ↔ satisfies q s η c := by
  have dom : maskDom t.node.core c.mask = (maskDom s.node.core c.mask).image σ := by
    rw [ren.1]
    cases hm : c.mask with
    | none => rfl
    | some k => simp only [maskDom, Observation.map, Finset.image_inter _ _ σ.injective, fix.2 k hm]
  rw [satisfies, satisfies, dom]
  exact formula h ren fix.1 η _

theorem env_act (x : Action A) :
    env q (act σ x).schema (act σ x).values = (env q x.schema x.values).map σ := by
  simp only [act, env, Env.map, Function.comp_def, h.actor, getD_map_zero h.zero]

omit h in
theorem fixed_inputs (x : Action A) {fixed : List (P × Entity)}
    (fix : ∀ pe ∈ fixed, σ pe.2 = pe.2) :
    (∀ pe ∈ fixed, ((env q x.schema x.values).map σ).inputVal pe.1 = pe.2) ↔
    (∀ pe ∈ fixed, (env q x.schema x.values).inputVal pe.1 = pe.2) := by
  refine forall₂_congr fun pe hp => ?_
  change σ _ = pe.2 ↔ _
  conv_lhs => rhs; rw [← fix pe hp]
  exact σ.injective.eq_iff

theorem rule {s t : Scene R A P F S} (ren : Renaming q σ field s.node t.node)
    (x : Action A) (r : Rule S A P L R C) (hr : r ∈ q.rules) :
    forbids q t (act σ x) r ↔ forbids q s x r := by
  have fix := h.rules r hr
  simp only [forbids, env_act h, condition h (s := s) (t := t) ren fix.2]
  exact and_congr_right fun _ => and_congr_left fun _ => fixed_inputs (q := q) x fix.1

theorem request {s t : Scene R A P F S} (ren : Renaming q σ field s.node t.node)
    (x : Action A) : requested q t (act σ x) ↔ requested q s x := by
  have fix := h.goal
  unfold requested
  cases hg : q.goal with
  | state => rfl
  | perform a fixed payload c =>
    simp only [FixedGoal, hg] at fix
    simp only [env_act h, condition h (s := s) (t := t) ren fix.2]
    exact and_congr_right fun _ => and_congr_right fun _ =>
      and_congr_left fun _ => fixed_inputs (q := q) x fix.1

theorem goal {s t : Scene R A P F S} (ren : Renaming q σ field s.node t.node)
    (hit : Bool) : achieved q t hit ↔ achieved q s hit := by
  have fix := h.goal
  unfold achieved
  cases hg : q.goal with
  | perform => rfl
  | state bs ctx c =>
    simp only [FixedGoal, hg] at fix
    simpa only [Env.map, Function.comp_def, h.actor, fix.1] using
      condition h (s := s) (t := t) ren fix.2 ⟨q.actor, bs, fun _ => q.actor⟩

omit h in
theorem store {xs : List (Label A P × Results.Binding P)} :
    Core.store (history σ xs) = mapBnd σ (Core.store xs) := by
  funext i p
  simp only [Core.store, history, List.getElem?_map, mapBnd]
  cases xs[i]? <;> rfl

omit h in
theorem paired {α β : Type} {r : α → β → Prop} {xs ys} (pairs : List.Forall₂ r xs ys)
    {x} (hx : x ∈ xs) : ∃ y ∈ ys, r x y := by
  induction pairs with
  | nil => contradiction
  | cons ok _ ih =>
    rcases List.mem_cons.mp hx with rfl | mem
    · exact ⟨_, List.mem_cons_self, ok⟩
    · obtain ⟨y, hy, valid⟩ := ih mem
      exact ⟨y, List.mem_cons_of_mem _ hy, valid⟩

theorem allow {s t : Scene R A P F S} (ren : Renaming q σ field s.node t.node)
    (tr : t.trace = history σ s.trace) {l : Label A P} {x : Action A}
    (ok : allowed q s l x) : allowed q t l (act σ x) := by
  obtain ⟨pay, args, res, schema, payload, mode, policy, actor, live, gate, excl, guards, rules, last⟩ := ok
  have same : mapPlannedAction σ l = l := by
    unfold mapPlannedAction
    rw [mapArgs_id]
    intro a ha v eq
    obtain ⟨p, _, hp⟩ := paired args ha
    subst a
    exact h.known _ p v hp
  refine ⟨pay, args.imp ?_, ?_, schema, payload, mode, policy, ?_, ?_, ?_, ?_, ?_, ?_, ?_⟩
  · intro a p ha
    cases a with
    | known => exact ha
    | resultRef =>
      simp only [eligible, tr, store, mapBnd, Option.isSome_map] at *
      simpa only [history, List.length_map] using ha
  · rw [tr, store, ← same, resolveAction_map, res]; rfl
  · rw [ren.1, ← h.actor]
    exact Finset.mem_image_of_mem σ actor
  · intro i hi
    obtain ⟨e, he, rfl⟩ := List.mem_map.mp hi
    rw [ren.1]
    exact Finset.mem_image_of_mem σ (live e he)
  · rwa [h.gate]
  · intro mem
    have fixed := h.exclude _ _ mem
    have inv (y : Action A) : act σ.symm (act σ y) = y := by
      simp [act, List.map_map, Function.comp_def]
    have sameX := congrArg (act σ.symm) fixed
    rw [inv, inv] at sameX
    exact excl (by rwa [sameX] at mem)
  · intro c hc
    rw [env_act h]
    exact (condition h ren (h.guards x.schema c hc) _).mpr (guards c hc)
  · intro r hr banned
    exact rules r hr ((rule h ren x r hr).mp banned)
  · exact last.imp_right (request h ren x).mpr



def assignment (q : Query A P L R V F S) (x : Action A) (b : Results.Binding P) : Env P :=
  ⟨q.actor, (env q x.schema x.values).inputVal, fun p => (b p).getD 0⟩

theorem assignment_move (x : Action A) (b : Results.Binding P) :
    assignment q (act σ x) (bind σ b) = (assignment q x b).map σ := by
  rw [assignment, env_act h, assignment]
  simp only [Env.map, h.actor]
  congr 1
  funext p
  cases hp : b p <;> simp [bind, hp, h.zero]

def edits (q : Query A P L R V F S) (s : Scene R A P F S) (l : Label A P) (x : Action A)
    (b : Results.Binding P) := patch (step q l x) s (assignment q x b)

theorem edits_move {s t : Scene R A P F S} (ren : Renaming q σ field s.node t.node)
    (l : Label A P) (x : Action A) (b : Results.Binding P) :
    edits q t l (act σ x) (bind σ b) = Patch.move σ (edits q s l x b) := by
  rw [edits, assignment_move h, edits]
  have es : nativeEffects (step q l (act σ x)) ((assignment q x b).map σ) =
      mapEffects σ (nativeEffects (step q l x) (assignment q x b)) :=
    native_move σ (step q l x) _ (h.terms l x) h.zero
  simp only [patch, Patch.move, es, ren.1, createVals_mapEffects]
  simp only [Env.map, createVals_comp,
    toFinset_map]
  congr 1
  funext e
  obtain ⟨i, rfl⟩ := σ.surjective e
  rw [Function.comp_apply, Equiv.symm_apply_apply, template_move]
  rfl

omit h in
theorem template_source (s : Scene R A P F S) (l : Label A P) (x : Action A)
    (b : Results.Binding P) (i : Entity) (t : Template R V S)
    (ht : (edits q s l x b).template i = some t) :
    ∃ p, (q.schemas x.schema).templates p = some t := by
  obtain ⟨p, _, given⟩ := Option.bind_eq_some_iff.mp ht
  exact ⟨p, given⟩

theorem filters {s t : Scene R A P F S} (ren : Renaming q σ field s.node t.node)
    (l : Label A P) (x : Action A) (b : Results.Binding P)
    (f : Planning.Formula S P L R C) (fix : FixedFormula σ f)
    (ok : Results.satisfies (predecessor q.model (step q l x) s) b f) :
    Results.satisfies (predecessor q.model (step q l (act σ x)) t) (bind σ b) f := by
  let c : Condition S P L R C := ⟨f, some (q.schemas x.schema).witnesses⟩
  have fixed : FixedCondition σ c := ⟨fix, by simp [c, h.masks]⟩
  change satisfies q t (assignment q (act σ x) (bind σ b)) c
  rw [assignment_move h]
  exact (condition h ren fixed (assignment q x b)).mpr ok

theorem offers {s t : Scene R A P F S} (ren : Renaming q σ field s.node t.node)
    (l : Label A P) (x : Action A) (b : Results.Binding P)
    (ok : offered (step q l x) (predecessor q.model (step q l x) s)
      (q.schemas x.schema).ordinary (q.schemas x.schema).provide b) :
    offered (step q l (act σ x)) (predecessor q.model (step q l (act σ x)) t)
      (q.schemas x.schema).ordinary (q.schemas x.schema).provide (bind σ b) := by
  intro p hp
  obtain ⟨e, he, hb⟩ := ok p hp
  have seed : seedOf (step q l (act σ x)) (bind σ b) = bind σ (seedOf (step q l x) b) := by
    funext j
    change seedOf (step q l x) (bind σ b) j = _
    simp only [seedOf, bind]
    split <;> rfl
  rw [seed]
  exact ⟨σ e, h.provider _ _ ren l x _ p e he, by simp [bind, hb]⟩


theorem frame_move {s t : Scene R A P F S} (ren : Renaming q σ field s.node t.node)
    (l : Label A P) (x : Action A) (b : Results.Binding P) (a : Node R F S)
    (ok : Modeled.frame s.node a (edits q s l x b).birthTemplate q.model.tracked
      q.model.project q.model.isOpaque (changes (step q l x) (assignment q x b))
      q.model.readers (fun z => q.model.base (view q.model z))) :
    Modeled.frame t.node (moveNode σ field a) (Patch.move σ (edits q s l x b)).birthTemplate
      q.model.tracked q.model.project q.model.isOpaque
      (changes (step q l (act σ x)) (assignment q (act σ x) (bind σ b)))
      q.model.readers (fun z => q.model.base (view q.model z)) := by
  let p := edits q s l x b
  have birth (e) : (Patch.move σ p).birthTemplate (σ e) = p.birthTemplate e := by
    simp [Patch.birthTemplate, Patch.move]
  unfold p at birth
  have old (e) : σ e ∈ t.node.core.live ↔ e ∈ s.node.core.live := by
    rw [ren.1]; exact mem_image_map _ _ _
  have new := moved q σ field a
  have live (e) : σ e ∈ (moveNode σ field a).core.live ↔ e ∈ a.core.live := mem_image_map _ _ _
  constructor
  · intro c hc j
    obtain ⟨i, rfl⟩ := σ.surjective j
    have deflt : ((p.birthTemplate i).fixed c (q.model.project c)).map (field c) =
        (p.birthTemplate i).fixed c (q.model.project c) := by
      unfold Patch.birthTemplate
      cases ht : p.template i with
      | none => rfl
      | some u =>
        obtain ⟨role, given⟩ := template_source s l x b i u ht
        exact h.defaults _ _ _ given c
    obtain ⟨present, value⟩ := ok.1 c hc i
    unfold p at deflt
    simp only [new.2.1 c hc, Option.isSome_map, present, live, old, ren.2.1 c hc, birth]
    have comp := Observation.component_map σ a.core c i
    simp only [moveNode, comp, true_and]
    rw [value]
    split_ifs <;> first | rfl | exact deflt
  · intro g j
    obtain ⟨i, rfl⟩ := σ.surjective j
    have before := reads h ren g i
    have after := reads h new g i
    have ch : changes (step q l (act σ x)) (assignment q (act σ x) (bind σ b)) g (σ i) =
        changes (step q l x) (assignment q x b) g i := by
      rw [assignment_move h]
      exact changes_move σ _ _ (h.terms l x) h.zero g i
    unfold readings at before after
    have valid := ok.2 g i
    by_cases op : q.model.isOpaque g
    · simp only [op, ite_true, before, after, ch, birth, old, live, ren.2.2 g op,
        new.2.2 g op] at valid ⊢
      exact valid
    · simp only [op, Bool.false_eq_true, ite_false, before, after, ch] at valid ⊢
      exact valid

end Planning.Search.Transport

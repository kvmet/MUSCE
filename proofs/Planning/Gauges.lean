import Planning.Fixed

/-! X1-D2.4. Enumerate joint opaque assignments before testing derived clauses. -/

namespace Planning.Transition
open L0 Modeled

namespace Gauges

variable {K : Type} {D : K → Type} [DecidableEq K]

/-- Each slot has its own scale. The last slot varies fastest. -/
def product (domain : (k : K) → List (D k)) : List K → ((k : K) → D k) → List ((k : K) → D k)
  | [], seed => [seed]
  | k :: ks, seed => (domain k).flatMap fun v => product domain ks (Function.update seed k v)

theorem product_exact (domain : (k : K) → List (D k)) (keys : List K) (nd : keys.Nodup)
    (seed f : (k : K) → D k) :
    f ∈ product domain keys seed ↔
      ∀ k, if k ∈ keys then f k ∈ domain k else f k = seed k := by
  induction keys generalizing seed with
  | nil => simp [product, funext_iff]
  | cons k ks ih =>
    obtain ⟨fresh, tail⟩ := List.nodup_cons.mp nd
    rw [product, List.mem_flatMap]
    constructor
    · rintro ⟨v, hv, mem⟩ j
      have hj := (ih tail _).mp mem j
      by_cases h : j = k
      · subst j
        have eq : f k = v := by simpa [fresh] using hj
        simp [eq, hv]
      · simpa [h] using hj
    · intro ok
      refine ⟨f k, by simpa using ok k, (ih tail _).mpr ?_⟩
      intro j
      by_cases h : j = k
      · subst j
        simp [fresh]
      · simpa [h] using ok j

theorem product_nodup (domain : (k : K) → List (D k)) (distinct : ∀ k, (domain k).Nodup)
    (keys : List K) (nd : keys.Nodup) (seed : (k : K) → D k) :
    (product domain keys seed).Nodup := by
  induction keys generalizing seed with
  | nil => simp [product]
  | cons k ks ih =>
    obtain ⟨fresh, tail⟩ := List.nodup_cons.mp nd
    rw [product, List.nodup_flatMap]
    refine ⟨fun _ _ => ih tail _, (distinct k).imp ?_⟩
    intro a b ne f ha hb
    have eq (v : D k) (h : f ∈ product domain ks (Function.update seed k v)) : f k = v := by
      simpa [fresh] using (product_exact domain ks tail _ f).mp h k
    exact ne ((eq a ha).symm.trans (eq b hb))

variable {R C G A P L : Type} {V F : C → Type} {S : G → Scale}
variable (step : Step A P L R V S) (η : Env P) [LinearOrder G]

def mentioned : List (Entity × G) :=
  let keys := step.prediction.effects.filterMap fun
    | .gauge t g _ => some (resolve t η (fun _ => 0), g)
    | .core _ => none
  keys.dedup.mergeSort fun a b => decide (toLex a ≤ toLex b)

theorem mentioned_nodup : (mentioned step η).Nodup := by
  unfold mentioned
  exact (List.mergeSort_perm _ _).nodup_iff.mpr (List.nodup_dedup _)

theorem mem_mentioned (k : Entity × G) :
    k ∈ mentioned step η ↔ changes step η k.2 k.1 ≠ [] := by
  obtain ⟨e, g⟩ := k
  simp only [mentioned, List.mem_mergeSort, List.mem_dedup, changes]
  induction step.prediction.effects with
  | nil => simp
  | cons ef rest ih =>
    cases ef with
    | core => exact ih
    | gauge t d op =>
      by_cases hg : d = g
      · subst d
        by_cases he : resolve t η (fun _ => 0) = e
        · simp [he]
        · simp [he, Ne.symm he, ih]
      · simp [hg, Ne.symm hg, ih]

theorem choices_nodup {s : Scale} (live : Bool) (prior initial : Option s.Value)
    (ops : List (Change s)) : (choices live prior initial ops).Nodup := by
  apply List.Nodup.filter
  apply List.nodup_cons.mpr
  refine ⟨by simp, List.Nodup.map (Option.some_injective _) ?_⟩
  exact (ranks_ordered ops).imp fun {a b} h eq => by
    subst b
    split at h <;> exact lt_irrefl _ h

variable (m : Model R V F S)
    (before : State R A P F S) (base : Node R F S)

abbrev Assignment (S : G → Scale) := (k : Entity × G) → Option (S k.2).Value

def initial (k : Entity × G) :=
  if k.1 ∈ before.node.core.live then projection before.node k.2 k.1
  else ((patch step before η).birthTemplate k.1).reading k.2

def domain (k : Entity × G) :=
  choices (decide (k.1 ∈ base.core.live)) (projection before.node k.2 k.1)
    (initial step η before k) (changes step η k.2 k.1)

def slots := (mentioned step η).filter fun k => m.isOpaque k.2

def seed (k : Entity × G) :=
  if m.isOpaque k.2 && decide (k.1 ∈ base.core.live) then initial step η before k else none

def assignments : List (Assignment S) :=
  product (domain step η before base) (slots step η m) (seed step η m before base)

theorem slots_nodup : (slots step η m).Nodup := (mentioned_nodup step η).filter _

theorem assignments_nodup : (assignments step η m before base).Nodup :=
  product_nodup _ (fun _ => choices_nodup _ _ _ _) _ (slots_nodup step η m) _

theorem assignments_exact (f : Assignment S) :
    f ∈ assignments step η m before base ↔
      ∀ k, if m.isOpaque k.2 then f k ∈ domain step η before base k else f k = none := by
  rw [assignments, product_exact _ _ (slots_nodup step η m)]
  apply forall_congr'
  intro k
  by_cases op : m.isOpaque k.2 = true
  · by_cases empty : changes step η k.2 k.1 = []
    · simp [slots, mem_mentioned, op, empty, seed, domain, unchanged]
    · simp [slots, mem_mentioned, op, empty]
  · simp [slots, op, seed]

def materialize (f : Assignment S) : Node R F S :=
  { base with initial := fun g e => f (e, g), edits := fun _ _ => none }

variable [DecidableEq C]

def values (n : Node R F S) : Assignment S := fun k => (view m n).opaqueValues k.2 k.1

theorem recover {f : Assignment S} (h : f ∈ assignments step η m before base) :
    values m (materialize base f) = f := by
  funext k
  have ok := (assignments_exact step η m before base f).mp h k
  by_cases op : m.isOpaque k.2 = true
  · by_cases live : k.1 ∈ base.core.live
    · simp [values, view, materialize, op, projection, live]
    · simp only [ite_eq_left op, domain, choices_exact, accepts, decide_eq_false live,
        Bool.false_or, Bool.and_eq_true, Option.isNone_iff_eq_none] at ok
      simp [values, view, materialize, op, projection, live, ok.1]
  · simp [op] at ok
    simp [values, view, op, ok]

def derived (n : Node R F S) : Bool :=
  (mentioned step η).all fun k =>
    m.isOpaque k.2 || (changes step η k.2 k.1).all
      (Change.test (readings m before.node k.2 k.1) (readings m n k.2 k.1))

theorem derived_exact (n : Node R F S) :
    derived step η m before n = true ↔
      ∀ g e, m.isOpaque g = false → (changes step η g e).all
        (Change.test (readings m before.node g e) (readings m n g e)) = true := by
  rw [derived, List.all_eq_true]
  constructor
  · intro h g e hg
    by_cases empty : changes step η g e = []
    · simp [empty]
    · simpa [hg] using h (e, g) ((mem_mentioned step η _).mpr empty)
  · intro h k _
    cases op : m.isOpaque k.2
    · exact h _ _ op
    · rfl

def enumerate : List (Node R F S) :=
  ((assignments step η m before base).map (materialize base)).filter (derived step η m before)

theorem enumerate_nodup :
    ((enumerate step η m before base).map (view m)).Nodup := by
  unfold enumerate
  apply List.Nodup.sublist (List.filter_sublist.map _)
  rw [List.map_map, List.nodup_map_iff_inj_on (assignments_nodup step η m before base)]
  intro f hf g hg eq
  rw [← recover step η m before base hf, ← recover step η m before base hg]
  unfold values
  exact congrArg (fun v : View R F S => fun k : Entity × G => v.opaqueValues k.2 k.1) eq

/-- An opaque reader returns the modeled projection at its own node. -/
def Conforms : Prop :=
  ∀ (n : Node R F S) g e, m.isOpaque g = true → readings m n g e = projection n g e

theorem frame_iff (conforms : Conforms m) (n : Node R F S) (core : n.core = base.core) :
    frame before.node n (patch step before η).birthTemplate m.tracked m.project m.isOpaque
      (changes step η) m.readers (fun z => m.base (view m z)) ↔
    fixedFrame before.node n m.tracked m.project (patch step before η).birthTemplate ∧
    values m n ∈ assignments step η m before base ∧ derived step η m before n = true := by
  rw [frame, assignments_exact, derived_exact]
  apply and_congr_right
  intro _
  constructor
  · intro h
    constructor
    · rintro ⟨e, g⟩
      cases op : m.isOpaque g
      · simp [values, view, op]
      · have ok := h g e
        simp only [op, ite_true] at ok
        simpa [values, view, op, domain, initial, ← core, ← ok.1, ← ok.2.1] using ok.2.2
    · intro g e op
      simpa [op, readings] using h g e
  · rintro ⟨opaqueOk, derivedOk⟩ g e
    cases op : m.isOpaque g
    · exact derivedOk g e op
    · simp only [ite_true]
      refine ⟨conforms _ _ _ op, conforms _ _ _ op, ?_⟩
      change readings m n g e ∈ choices _ (readings m before.node g e)
        (if e ∈ before.node.core.live then readings m before.node g e else _) _
      rw [conforms n g e op, conforms before.node g e op, core]
      simpa [values, view, op, domain, initial] using opaqueOk (e, g)

theorem enumerate_exact (conforms : Conforms m)
    (fixed : fixedFrame before.node base m.tracked m.project (patch step before η).birthTemplate)
    (after : Node R F S) :
    view m after ∈ (enumerate step η m before base).map (view m) ↔
      after.core = base.core ∧ frame before.node after (patch step before η).birthTemplate
        m.tracked m.project m.isOpaque (changes step η) m.readers (fun z => m.base (view m z)) := by
  rw [enumerate, List.mem_map]
  constructor
  · rintro ⟨n, mem, eq⟩
    obtain ⟨assigned, ok⟩ := List.mem_filter.mp mem
    obtain ⟨f, hf, rfl⟩ := List.mem_map.mp assigned
    refine ⟨congrArg View.core eq.symm, (same_frame m rfl eq _ _).mp ?_⟩
    apply (frame_iff step η m before base conforms (materialize base f) rfl).mpr
    exact ⟨fixed, (recover step η m before base hf).symm ▸ hf, ok⟩
  · rintro ⟨core, valid⟩
    obtain ⟨fa, mem, ok⟩ := (frame_iff step η m before base conforms after core).mp valid
    let n := materialize base (values m after)
    have eq : view m n = view m after := by
      have same := fixed_unique _ m before.node core.symm fixed fa
      rw [view, view, View.mk.injEq]
      refine ⟨core.symm, same, ?_⟩
      funext g e
      exact congrFun (recover step η m before base mem) (e, g)
    refine ⟨n, List.mem_filter.mpr ⟨List.mem_map.mpr ⟨_, mem, rfl⟩, ?_⟩, eq⟩
    unfold derived at ok ⊢
    rwa [same_readings m eq]

end Gauges
end Planning.Transition

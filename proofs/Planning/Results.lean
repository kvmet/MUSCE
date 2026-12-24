import Planning.Contracts

/-! X1-D2.4. Bind ordinary roles after allocation and before applying effects. -/

namespace Planning.Results
open L0

variable {P G L R C E : Type} {S : G → Scale} [DecidableEq P]

abbrev Binding (P : Type) := P → Option Entity

/-- The seed binds Create roles. Each other role has its own candidate domain. -/
def tuples (domain : P → List Entity) : List P → Binding P → List (Binding P)
  | [], seed => [seed]
  | p :: ps, seed => (domain p).flatMap fun e =>
      tuples domain ps (Function.update seed p (some e))

def fits (domain : P → List Entity) (roles : List P) (seed b : Binding P) : Prop :=
  (∀ p ∈ roles, ∃ e ∈ domain p, b p = some e) ∧
  ∀ p ∉ roles, b p = seed p

theorem tuples_exact (domain : P → List Entity) (roles : List P) (nd : roles.Nodup)
    (seed b : Binding P) :
    b ∈ tuples domain roles seed ↔ fits domain roles seed b := by
  induction roles generalizing seed with
  | nil => simp [tuples, fits, funext_iff]
  | cons p ps ih =>
    obtain ⟨hp, tail⟩ := List.nodup_cons.mp nd
    rw [tuples, List.mem_flatMap]
    constructor
    · rintro ⟨e, he, member⟩
      obtain ⟨inside, outside⟩ := (ih tail _).mp member
      constructor
      · intro q hq
        rcases List.mem_cons.mp hq with rfl | h
        · exact ⟨e, he, by simpa using outside q hp⟩
        · exact inside q h
      · intro q hq
        simp only [List.mem_cons, not_or] at hq
        simpa [hq.1] using outside q hq.2
    · rintro ⟨inside, outside⟩
      obtain ⟨e, he, eq⟩ := inside p List.mem_cons_self
      refine ⟨e, he, (ih tail _).mpr ⟨fun q h => inside q (List.mem_cons_of_mem _ h), ?_⟩⟩
      intro q hq
      by_cases same : q = p
      · subst q
        simpa using eq
      · simpa [same] using outside q (by simp [same, hq])

theorem exact_roles {part : Part P E} {seed b : Binding P} {roles : List P}
    {domain : P → List Entity} (h : fits domain roles seed b)
    (split : ∀ p, p ∈ roles ↔ p ∈ part.roles ∧ seed p = none)
    (created : ∀ p, (seed p).isSome → p ∈ part.roles) : part.exact b := by
  intro p
  by_cases hp : p ∈ roles
  · obtain ⟨e, _, eq⟩ := h.1 p hp
    simp [eq, (split p).mp hp |>.1]
  · rw [h.2 p hp]
    refine ⟨created p, fun active => ?_⟩
    exact Option.isSome_iff_ne_none.mpr (fun h => hp ((split p).mpr ⟨active, h⟩))

omit [DecidableEq P] in
/-- The reference permits any identity, including aliases and nonlive identities. -/
theorem unrestricted {roles : List P} {seed b : Binding P} {domain : P → List Entity}
    (h : fits domain roles seed b) (bounded : ∀ p ∈ roles, ∀ e ∈ domain p, e ∈ identities) :
    fits (fun _ => identities.toList) roles seed b := by
  refine ⟨?_, h.2⟩
  intro p hp
  obtain ⟨e, he, eq⟩ := h.1 p hp
  exact ⟨e, Finset.mem_toList.mpr (bounded p hp e he), eq⟩

structure Predecessor (S : G → Scale) (P R C : Type) where
  core : Observation R C
  readings : Readings S
  actor : Entity
  inputs : P → Entity
  known : Finset Entity
  witnesses : Finset Entity
  containment : R
  marker : C

variable [DecidableEq L] (pre : Predecessor S P R C)

def env (b : Binding P) : Env P := ⟨pre.actor, pre.inputs, fun p => (b p).getD 0⟩

def admitted (part : Part P E) (f : Formula S P L R C) : Prop :=
  f.locals.Nodup ∧ f.Scoped ∧
  ∀ a ∈ f.atoms, ∀ t ∈ a.terms, ∀ p, t = .result p → p ∈ part.roles

omit [DecidableEq P] [DecidableEq L] in
theorem resolved {part : Part P E} {b : Binding P} {f : Formula S P L R C}
    (ok : admitted part f) (bound : part.exact b)
    {a : Test S P L R C} (ha : a ∈ f.atoms) {p : P} (hp : .result p ∈ a.terms) :
    b p = some ((env pre b).resultVal p) := by
  obtain ⟨e, he, _⟩ := Part.bound bound (ok.2.2 a ha _ hp p rfl)
  simp [env, he]

def test (b : Binding P) (f : Formula S P L R C) : Bool :=
  evaluate pre.containment pre.marker pre.core pre.readings (env pre b)
    pre.witnesses f.atoms f.locals (fun _ => 0)

def satisfies (b : Binding P) (f : Formula S P L R C) : Prop :=
  truth pre.containment pre.marker pre.core pre.readings (env pre b) f pre.witnesses

def predict (provider : Predecessor S P R C → Binding P → P → List Entity)
    (roles : List P) (seed : Binding P) (decl request : Formula S P L R C) :=
  (tuples (provider pre seed) roles seed).filter fun b => test pre b decl && test pre b request

theorem predict_exact (provider : Predecessor S P R C → Binding P → P → List Entity)
    (roles : List P) (nd : roles.Nodup) (seed b : Binding P)
    (part : Part P E) (decl request : Formula S P L R C)
    (hd : admitted part decl) (hr : admitted part request) :
    b ∈ predict pre provider roles seed decl request ↔
      fits (provider pre seed) roles seed b ∧ satisfies pre b decl ∧ satisfies pre b request := by
  rw [predict, List.mem_filter, tuples_exact _ _ nd, Bool.and_eq_true]
  unfold test satisfies
  rw [x1_t1_2 _ _ _ _ _ _ decl hd.1 hd.2.1, x1_t1_2 _ _ _ _ _ _ request hr.1 hr.2.1]

theorem predicted_roles {N : Type} (d : Declaration P E N)
    (provider : Predecessor S P R C → Binding P → P → List Entity)
    (roles : List P) (nd : roles.Nodup) (seed b : Binding P)
    (decl request : Formula S P L R C)
    (hd : admitted d.prediction decl) (hr : admitted d.prediction request)
    (split : ∀ p, p ∈ roles ↔ p ∈ d.prediction.roles ∧ seed p = none)
    (created : ∀ p, (seed p).isSome → p ∈ d.prediction.roles)
    (member : b ∈ predict pre provider roles seed decl request) :
    d.prediction.exact b := by
  have accepted := (predict_exact pre provider roles nd seed b d.prediction decl request hd hr).mp member
  exact exact_roles accepted.1 split created

end Planning.Results

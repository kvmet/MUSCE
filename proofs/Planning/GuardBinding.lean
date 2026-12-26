import Planning.Goals

/-! X1 input binding at the current node. A reverse lookup tests membership
by the same functional read as its forward lookup. -/

namespace Planning.Search.GuardBinding
open L0
set_option linter.unusedSectionVars false

variable {G R C A P L : Type} {V F : C → Type} {S : G → Scale}

structure Link (P L : Type) where
  src : Term P L
  dst : Term P L
  read : Entity → Option Entity

def link (cont : R) (mark : C) (o : Observation R C) : Test S P L R C → Option (Link P L)
  | .core (.relIs u r v) => some ⟨u, v, o.relTarget r⟩
  | .core (.locIs u v) => some ⟨u, v, o.locus cont mark⟩
  | _ => none

def Link.holds (l : Link P L) (η : Env P) (ρ : L → Entity) :=
  l.read (resolve l.src η ρ) = some (resolve l.dst η ρ)

/-- The outer option records whether the local was fixed, the inner one whether
the fixing read had a target. -/
abbrev Fixed (L : Type) := L → Option (Option Entity)

variable (actor : Entity) (chosen : P → Option Entity)

def known (fixed : Fixed L) : Term P L → Option (Option Entity)
  | .actor => some (some actor)
  | .constant e => some (some e)
  | .input p => (chosen p).map some
  | .local i => fixed i
  | .result _ => none

variable [DecidableEq L] [DecidableEq P]

def fixOne (fixed : Fixed L) (l : Link P L) : Fixed L :=
  match l.dst with
  | .local i =>
    if (fixed i).isSome then fixed else
    match known actor chosen fixed l.src with
    | some (some u) => Function.update fixed i (some (l.read u))
    | _ => fixed
  | _ => fixed

/-- Each productive pass fixes at least one new local. -/
def close (links : List (Link P L)) : Nat → Fixed L
  | 0 => fun _ => none
  | n + 1 => links.foldl (fixOne actor chosen) (close links n)

def checksSlot (p : P) : Term P L → Bool
  | .input i => decide (i = p)
  | _ => false

def allows (fixed : Fixed L) (p : P) (e : Entity) (l : Link P L) : Bool :=
  if checksSlot p l.src then
    (known actor chosen fixed l.dst).all fun v => v.isSome && l.read e == v
  else if checksSlot p l.dst then
    (known actor chosen fixed l.src).all fun u => u.bind l.read == some e
  else true

variable {actor chosen} {η : Env P} {ρ : L → Entity}

def Agrees (f : Fixed L) (ρ : L → Entity) :=
  ∀ i v, f i = some v → v = some (ρ i)

theorem known_eq (inputs : ∀ i v, chosen i = some v → v = η.inputVal i)
    {f : Fixed L} (ok : Agrees f ρ) (t : Term P L) (v : Option Entity)
    (h : known η.actor chosen f t = some v) : v = some (resolve t η ρ) := by
  cases t with
  | «local» i => exact ok i v h
  | input i =>
    obtain ⟨e, he, rfl⟩ := Option.map_eq_some_iff.mp h
    exact congrArg some (inputs i e he)
  | _ => simp_all [known, resolve]

theorem close_agrees (inputs : ∀ i v, chosen i = some v → v = η.inputVal i)
    (links : List (Link P L)) (sat : ∀ l ∈ links, l.holds η ρ) (n : Nat) :
    Agrees (close η.actor chosen links n) ρ := by
  induction n with
  | zero => simp [close, Agrees]
  | succ n ih =>
    rw [close]
    apply List.foldlRecOn (motive := fun f => Agrees f ρ) _ _ ih
    intro f ok l mem
    have eq := sat l mem
    unfold Link.holds at eq
    unfold fixOne
    split
    next i hi =>
      split
      · exact ok
      split
      next u hu =>
        have same := Option.some.inj (known_eq inputs ok l.src _ hu)
        rw [same, eq, hi, resolve]
        intro j v hv
        by_cases h : j = i
        · subst j; simpa using hv.symm
        · exact ok j v (by simpa [Function.update_of_ne h] using hv)
      · exact ok
    · exact ok

theorem slot_eq {p : P} {t : Term P L} (h : checksSlot p t) :
    resolve t η ρ = η.inputVal p := by
  cases t <;> simp_all [checksSlot, resolve]

theorem allows_of_holds (inputs : ∀ i v, chosen i = some v → v = η.inputVal i)
    {f : Fixed L} (ok : Agrees f ρ) (p : P) (l : Link P L) (sat : l.holds η ρ) :
    allows η.actor chosen f p (η.inputVal p) l := by
  unfold Link.holds at sat
  unfold allows
  split
  next h =>
    rw [← slot_eq (η := η) (ρ := ρ) h, sat]
    cases hx : known η.actor chosen f l.dst with
    | none => rfl
    | some v => rw [known_eq inputs ok _ _ hx]; simp
  next =>
    split
    next h =>
      rw [← slot_eq (η := η) (ρ := ρ) h]
      cases hx : known η.actor chosen f l.src with
      | none => rfl
      | some u => rw [known_eq inputs ok _ _ hx]; simp [sat]
    · rfl

def gaugeFree (c : Condition S P L R C) :=
  c.formula.atoms.all fun a => match a with
    | .core _ => true
    | _ => false

def permits (cont : R) (mark : C) (o : Observation R C) (actor : Entity)
    (chosen : P → Option Entity) (p : P) (e : Entity) (c : Condition S P L R C) :=
  let links := c.formula.atoms.filterMap (link cont mark o)
  let fixed := close actor chosen links c.formula.locals.length
  links.all (allows actor chosen fixed p e)

theorem permits_of_truth {cont : R} {mark : C} {o : Observation R C} {v : Readings S}
    {c : Condition S P L R C} {D : Finset Entity}
    (inputs : ∀ i x, chosen i = some x → x = η.inputVal i) (p : P)
    (sat : truth cont mark o v η c.formula D) :
    permits cont mark o η.actor chosen p (η.inputVal p) c := by
  obtain ⟨ρ, _, all⟩ := sat
  have good : ∀ l ∈ c.formula.atoms.filterMap (link cont mark o), l.holds η ρ := by
    intro l h
    obtain ⟨a, mem, hl⟩ := List.mem_filterMap.mp h
    have ha := all a mem
    cases a with
    | core a => cases a <;> simp [link] at hl <;> subst l <;> exact ha
    | _ => simp [link] at hl
  exact List.all_eq_true.mpr fun l h =>
    allows_of_holds inputs (close_agrees inputs _ good _) p l (good l h)


/-- Traverse only the prefixes that pass the slot test. -/
def enumerate {α : Type} (keep : List α → α → Bool) (pre : List α) :
    List (List α) → List (List α)
  | [] => [pre]
  | xs :: rest => xs.flatMap fun x =>
      if keep pre x then enumerate keep (pre ++ [x]) rest else []

theorem ordered {α β : Type} (keep : List α → α → Bool) (emit : List α → Option β)
    (safe : ∀ pre x rest y, emit (pre ++ x :: rest) = some y → keep pre x)
    (pre : List α) (domains : List (List α)) :
    (enumerate keep pre domains).filterMap emit =
      (tuplesOf domains).filterMap (fun tail => emit (pre ++ tail)) := by
  induction domains generalizing pre with
  | nil => simp [enumerate, tuplesOf, List.filterMap_cons]
  | cons xs rest ih =>
    rw [enumerate, tuplesOf, List.filterMap_flatMap, List.filterMap_flatMap]
    apply List.flatMap_congr
    intro x _
    rw [List.filterMap_map]
    split
    · simp [ih]
    next no =>
      symm
      apply List.filterMap_eq_nil_iff.mpr
      intro tail _
      cases h : emit (pre ++ x :: tail) with
      | none => exact h
      | some y => exact False.elim (no (safe pre x tail y h))

noncomputable section

variable (q : Query A P L R V F S) (s : Scene R A P F S)

def value (a : PlanArgument P) : Entity :=
  match resolveArg (Core.store s.trace) a with
  | .value e => e
  | .missing .. => 0

theorem values_eq (a : A) (vs : List Payload) (xs : List (PlanArgument P))
    (ys : List Entity) (h : resolveAction (⟨(a, vs), xs⟩ : Label A P) (Core.store s.trace) = some ys) :
    ys = xs.map (value s) := by
  induction xs generalizing ys with
  | nil => simpa [resolveAction] using h.symm
  | cons x xs ih =>
    cases hx : resolveArg (Core.store s.trace) x with
    | missing => simp [resolveAction, hx] at h
    | value e =>
      cases ht : resolveAction (⟨(a, vs), xs⟩ : Label A P) (Core.store s.trace) with
      | none =>
        unfold resolveAction at ht
        simp [resolveAction, hx, ht] at h
      | some tail =>
        have eq := ih tail ht
        unfold resolveAction at ht
        simp [resolveAction, hx, ht] at h
        simp [← h, value, hx, eq]

def keep (a : A) (pre : List (PlanArgument P)) : PlanArgument P → Bool
  | .resultRef .. => true
  | .known e =>
    let schema := q.schemas a
    let picked := fun i => (pre[schema.inputs.idxOf i]?).map (value s)
    match schema.inputs[pre.length]? with
    | none => true
    | some p => (schema.guards.takeWhile gaugeFree).all
        (permits q.model.native.containment q.model.native.marker s.node.core q.actor picked p e)

variable [DecidableEq A] [DecidableEq R] [DecidableEq C] [Fintype P]

def emit (a : A) (vs : List Payload) (args : List (PlanArgument P)) :
    Option (Label A P × Action A) := do
  let l : Label A P := ⟨(a, vs), args⟩
  let ys ← resolveAction l (Core.store s.trace)
  let x : Action A := ⟨a, ys, vs⟩
  if accepts q s x then some (l, x) else none

theorem survives (ok : validate q) (a : A) (vs : List Payload) (pre : List (PlanArgument P))
    (arg : PlanArgument P) (tail : List (PlanArgument P)) (y : Label A P × Action A)
    (h : emit q s a vs (pre ++ arg :: tail) = some y) : keep q s a pre arg := by
  cases arg with
  | resultRef => rfl
  | known e =>
    obtain ⟨ys, res, hit⟩ := Option.bind_eq_some_iff.mp h
    dsimp only at hit
    split at hit
    next accepted =>
      have valid := ok
      simp only [validate, validation, schemaChecks, allC_snd, List.all_cons, Bool.and_eq_true,
        List.all_nil, and_true, true_and, checks_pass] at valid
      have nd := (unique_pass _).mp (valid.2.2.2.2.1 a (q.covers a)).1
      have guards := ((validated q ok).2.2 a).1
      rw [values_eq s a vs _ _ res] at accepted
      simp only [accepts, Bool.and_eq_true, List.all_eq_true] at accepted
      let xs := pre ++ PlanArgument.known e :: tail
      let η := env q a (xs.map (value s))
      have picked : ∀ i v, (pre[(q.schemas a).inputs.idxOf i]?).map (value s) = some v →
          v = η.inputVal i := by
        intro i v hv
        obtain ⟨u, hu, rfl⟩ := Option.map_eq_some_iff.mp hv
        have lt := List.getElem?_eq_some_iff.mp hu
        simp only [η, env, xs, List.getD_eq_getElem?_getD, List.getElem?_map,
          List.getElem?_append_left lt.choose, hu, Option.map_some, Option.getD_some]
      unfold keep
      dsimp only
      split
      · rfl
      next p hp =>
        obtain ⟨lt, rfl⟩ := List.getElem?_eq_some_iff.mp hp
        have val : η.inputVal (q.schemas a).inputs[pre.length] = e := by
          simp [η, env, xs, nd.idxOf_getElem, List.getD_eq_getElem?_getD,
            value, resolveArg]
        apply List.all_eq_true.mpr
        intro c hc
        have mem := (List.takeWhile_sublist gaugeFree).subset hc
        have sat := (test_iff q s (η := η) (guards c mem)).mp (accepted.1.1.2 c mem)
        exact val ▸ permits_of_truth (c := c) picked (q.schemas a).inputs[pre.length] sat
    next => contradiction

def boundApplicable :=
  q.order.flatMap fun a => (payloads q a).flatMap fun vs =>
    (enumerate (keep q s a) [] (choices q s a)).filterMap (emit q s a vs)

theorem applicable_eq (ok : validate q) : boundApplicable q s = applicable q s := by
  unfold boundApplicable applicable candidates
  simp only [List.filterMap_flatMap, List.filterMap_map]
  apply List.flatMap_congr
  intro a _
  apply List.flatMap_congr
  intro vs _
  rw [ordered _ _ (survives q s ok a vs)]
  rfl

end
end Planning.Search.GuardBinding

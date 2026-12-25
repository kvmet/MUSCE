import Planning.Execution

/-! X1-T3.3. Progress at a fixed measure threshold under interference. -/

noncomputable section
namespace Planning.Search.Execution
open L0 Transition Transport
set_option linter.unusedSectionVars false

inductive Threshold (s : Scale) where
  | atLeast (ordered : s.ordered = true) (target : s.Value)
  | atMost (ordered : s.ordered = true) (target : s.Value)

namespace Threshold

variable {s : Scale} (t : Threshold s)

def test : Threshold s → Unary s
  | .atLeast h v => .atLeast h v
  | .atMost h v => .atMost h v

def shift : Threshold s → Change s
  | .atLeast h _ => .up h
  | .atMost h _ => .down h

def distance (v : s.Value) : Nat :=
  match t with
  | .atLeast _ target => target.val - v.val
  | .atMost _ target => v.val - target.val

theorem zero (v : s.Value) : t.distance v = 0 ↔ t.test.test (some v) = true := by
  cases t <;> simp [distance, test, Unary.test, Nat.sub_eq_zero_iff_le]

theorem absent : t.test.test none = false := by
  cases t <;> rfl

theorem maximum (v : s.Value) : t.distance v ≤ s.size - 1 := by
  cases t <;> simp only [distance] <;> omega

def credit (commit : Bool) (a b : s.Value) : Nat :=
  if commit = true ∧ t.distance b < t.distance a then 1 else 0

def reversal (a b : s.Value) : Nat := t.distance b - t.distance a

theorem step (commit : Bool) (a b : s.Value) :
    t.credit commit a b + t.distance b ≤ t.distance a + t.reversal a b := by
  unfold credit reversal
  split <;> omega

theorem strict {before after : Option s.Value} (h : t.shift.test before after = true) :
    ∃ a b, before = some a ∧ after = some b ∧
      (t.test.test (some a) = false → t.credit true a b = 1 ∧ t.reversal a b = 0) := by
  obtain _ | a := before
  · cases t <;> simp [shift, Change.test] at h
  obtain _ | b := after
  · cases t <;> simp [shift, Change.test] at h
  refine ⟨a, b, rfl, rfl, ?_⟩
  intro short
  have pos : t.distance a ≠ 0 := fun eq => Bool.false_ne_true (short.symm.trans ((t.zero a).mp eq))
  have closer : t.distance b < t.distance a := by
    cases t <;> simp only [distance] at pos ⊢
    · have up : a.val < b.val := of_decide_eq_true (show decide (a < b) = true from h)
      omega
    · have down : b.val < a.val := of_decide_eq_true (show decide (b < a) = true from h)
      omega
  simp [credit, reversal, closer, Nat.sub_eq_zero_of_le closer.le]

end Threshold

variable {G R C A P L N : Type} {V F : C → Type} {S : G → Scale}
  [DecidableEq C] [DecidableEq P] [DecidableEq R] [DecidableEq A] [DecidableEq L]
  [Fintype R] [Fintype C] [Fintype P] [LinearOrder G] [DecidableEq N]

variable (g : G) (e : Entity)

/-- Only an accepted tuple marks a pursuit commit. Installation supplies no live reading. -/
def interval : Event A P L R N V F S → Option (Option (S g).Value × Option (S g).Value × Bool)
  | .install .. => none
  | .check q p =>
    let v := readings q.model (scene q p).node g e
    some (v, v, false)
  | .turn q _ p post _ _ out =>
    let a := readings q.model (scene q p).node g e
    let b := readings q.model post.node g e
    match out with
    | .dispatched _ (.ok (some _)) => some (a, b, true)
    | .dispatched .. => some (a, b, false)
    | _ => some (a, a, false)

/-- C1 logs put the latest event first. Intervening changes may be recorded individually or net. -/
inductive Prefix (t : Threshold (S g)) (initial : (S g).Value) :
    List (Event A P L R N V F S) → (S g).Value → Nat → Nat → Prop where
  | start : Prefix t initial [] initial 0 0
  | between {log a p r} (prior : Prefix t initial log a p r) (b : (S g).Value) :
      Prefix t initial log b p (r + t.reversal a b)
  | skip {log a p r event} (prior : Prefix t initial log a p r) (silent : interval g e event = none) :
      Prefix t initial (event :: log) a p r
  | observe {log a b p r event commit} (prior : Prefix t initial log a p r)
      (read : interval g e event = some (some a, some b, commit)) :
      Prefix t initial (event :: log) b (p + t.credit commit a b) (r + t.reversal a b)

variable {g e} {t : Threshold (S g)} {initial current : (S g).Value}
  {log : List (Event A P L R N V F S)} {p r : Nat}

/-- Taking each gap net suffices to record every log with defined readings. -/
theorem recordable (t : Threshold (S g)) (initial : (S g).Value)
    (defined : ∀ event ∈ log, interval g e event = none ∨
      ∃ a b commit, interval g e event = some (some a, some b, commit)) :
    ∃ v p r, Prefix g e t initial log v p r := by
  induction log with
  | nil => exact ⟨_, _, _, .start⟩
  | cons event log ih =>
    obtain ⟨v, p, r, prior⟩ := ih fun ev h => defined ev (List.mem_cons_of_mem _ h)
    rcases defined event (by simp) with silent | ⟨a, b, commit, read⟩
    · exact ⟨_, _, _, .skip prior silent⟩
    · exact ⟨_, _, _, .observe (.between prior a) read⟩

theorem x1_t3_3 (path : Prefix g e t initial log current p r) :
    p + t.distance current ≤ t.distance initial + r := by
  induction path with
  | start => simp
  | skip _ _ ih => exact ih
  | @between _ a _ _ _ b ih =>
    unfold Threshold.reversal
    omega
  | @observe _ a b _ _ _ commit _ _ ih =>
    have := t.step commit a b
    omega

theorem bounded_reversals (path : Prefix g e t initial log current p r)
    {budget : Nat} (bounded : r ≤ budget) (enough : t.distance initial + budget ≤ p) :
    t.test.test (some current) = true := by
  apply (t.zero current).mp
  have := x1_t3_3 path
  omega

theorem no_setbacks (path : Prefix g e t initial log current p 0)
    (enough : (S g).size - 1 ≤ p) : t.test.test (some current) = true := by
  exact bounded_reversals path (Nat.le_refl 0) (by simpa using (t.maximum initial).trans enough)

variable (base : Query A P L R V F S) (decl : A → Declaration P (Clause S P L R C) N)

/-- The active row names the actual subject, including a role supplied by this commit. -/
theorem promised_progress {st} (run : Run base decl st log)
    (q : Query A P L R V F S) (ctx : Context q N) (pre : Point q)
    (post : Scene R A P F S) (ready : Ready q post) (x : Action A)
    (name : Option N) (tuple : Results.Binding P) (xs : List (Label A P × Results.Binding P))
    (next : Continuation (Path ctx.replay))
    (mem : Event.turn q ctx pre post ready (.commit name tuple)
      (.dispatched x (.ok (some (name, xs, next)))) ∈ log)
    {part : Part P (Clause S P L R C)} (selected : (ctx.decl x.schema).resolution name = some part)
    (subject : Term P L) (active : Clause.gauge subject g t.shift ∈ part.effects)
    (same : resolve subject ⟨q.actor, (env q x.schema x.values).inputVal,
      fun k => (tuple k).getD 0⟩ (fun _ => 0) = e) :
    ∃ a b, interval g e (Event.turn q ctx pre post ready (.commit name tuple)
      (.dispatched x (.ok (some (name, xs, next))))) = some (some a, some b, true) ∧
      (t.test.test (some a) = false → t.credit true a b = 1 ∧ t.reversal a b = 0) := by
  have ok := (x1_t3_2 base decl run).2 _ mem
  obtain ⟨b, eq, valid, _, _⟩ := ok.2.2.2.2.2.2
  cases eq
  obtain ⟨actual, row, _, holds⟩ := valid.1
  rw [selected] at row
  cases row
  have effect := holds _ active
  simp only [Clause.holds, Resolution.env, same] at effect
  obtain ⟨a, b, ha, hb, progress⟩ := t.strict effect
  exact ⟨a, b, by simp [interval, ha, hb], progress⟩

end Planning.Search.Execution

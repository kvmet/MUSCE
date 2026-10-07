/-
  Layer 0 bounded planning, generic layer: the D4.6 reference procedure over
  a successor interface, its D4.5 meter, and the theorems T4.2 through T4.5 of
  `docs/proofs/affordance-planning/04-planning-proof.md`. `L0/Plan.lean`
  instantiates the interface with the Section 1 through 3 model (T4.1).

  A disagreement between these definitions and the specification is a bug in
  this file; the specification is ground truth.

  - D4.4 `SearchResult`; D4.5 `charge`, `meterOps`; D4.6 `visit`, `search`
  - T4.2 `t4_2_exists`, `t4_2_min`
  - T4.3 `t4_3_complete`, `t4_3_coverage`
  - T4.4 `t4_4`
  - T4.5 `t4_5_meter`, `t4_5_outcome`, `t4_5_complete`, `t4_5_work`
-/
import Mathlib

namespace L0

section Search

/-! ## The procedure, written once against its operations -/

/-- One query-consulting step of D4.6 (validation, a goal evaluation, a label
or successor enumeration, a weight call, a cost addition): `work` charged
operations (D4.5) followed by its outcome. -/
structure Call (E α : Type) where
  work : Nat
  out : Except E α

/-- The single charged unit with no outcome of its own: a loop iteration, an
iterator advancement, or a best-route comparison. -/
def Call.tick {E : Type} : Call E Unit := ⟨1, .ok ()⟩

/-- The operations D4.6 is written against. `call` performs a step's charged
work, then yields its outcome or raises its error; `note` records a visited
prefix. One definition of the procedure runs under every interpretation. -/
structure Ops (E V : Type) (m : Type → Type) where
  ret : {α : Type} → α → m α
  bind : {α β : Type} → m α → (α → m β) → m β
  call : {α : Type} → Call E α → m α
  note : V → m Unit

variable {E V : Type} {m : Type → Type}

/-- An engine-controlled loop: each iteration is charged before it runs. -/
def Ops.foldM (o : Ops E V m) {α β : Type} (f : β → α → m β) :
    List α → β → m β
  | [], b => o.ret b
  | a :: as, b => o.bind (o.call Call.tick) fun _ =>
      o.bind (f b a) fun b' => o.foldM f as b'

/-- The query as the procedure consults it (D4.1, D4.2): whole-query
validation, the root node, goal evaluation, the applicable labels at a node,
a label's weight at a node, and the label's accepted successors. -/
structure Iface (E N L : Type) where
  validate : Call E Unit
  root : N
  goal : N → Call E Bool
  labels : N → Call E (List L)
  weight : N → L → Call E Nat
  post : N → L → Call E (List N)

variable {N L : Type}

/-- A trace below a node: each step's label and the successor it reached. -/
abbrev Trace (N L : Type) := List (L × N)

/-- The best-route comparison of D4.6: keep the incumbent unless the candidate
is strictly cheaper. -/
def better (best : Option (Trace N L × Nat)) (cand : Trace N L × Nat) :
    Option (Trace N L × Nat) :=
  match best with
  | none => some cand
  | some b => if cand.2 < b.2 then some cand else some b

/-- One label's expansion inside `visit`: price the label, enumerate its
successors, and visit each with the extended trace and cost through `rec`. -/
def labelStep (o : Ops E (Trace N L) m) (I : Iface E N L)
    (rec : N → Nat → Trace N L → Option (Trace N L × Nat) →
      m (Option (Trace N L × Nat)))
    (x : N) (c : Nat) (tr : Trace N L) (best : Option (Trace N L × Nat)) (a : L) :
    m (Option (Trace N L × Nat)) :=
  o.bind (o.call (I.weight x a)) fun w =>
  o.bind (o.call (I.post x a)) fun ys =>
  o.foldM (fun best y =>
    o.bind (o.call ⟨1, .ok (c + w)⟩) fun c' => rec y c' (tr ++ [(a, y)]) best) ys best

/-- The goal test at a visited node, then `expand` if it fails. A goal node
records the candidate route through one best-route comparison. -/
def atNode (o : Ops E (Trace N L) m) (I : Iface E N L) (x : N) (c : Nat)
    (tr : Trace N L) (best : Option (Trace N L × Nat))
    (expand : m (Option (Trace N L × Nat))) : m (Option (Trace N L × Nat)) :=
  o.bind (o.note tr) fun _ =>
  o.bind (o.call (I.goal x)) fun g =>
  if g = true then o.bind (o.call Call.tick) fun _ => o.ret (better best (tr, c))
  else expand

/-- `visit` of D4.6 with `k` action occurrences left before the horizon, at
node `x`, reached by `tr` at accumulated cost `c`, with incumbent `best`. The
goal is tested before the horizon stops expansion. Structural recursion on
`k`: the kernel's totality check is the termination half of T4.3. -/
def visit (o : Ops E (Trace N L) m) (I : Iface E N L) :
    Nat → N → Nat → Trace N L → Option (Trace N L × Nat) →
      m (Option (Trace N L × Nat))
  | 0, x, c, tr, best => atNode o I x c tr best (o.ret best)
  | k + 1, x, c, tr, best => atNode o I x c tr best
      (o.bind (o.call (I.labels x)) fun ls =>
        o.foldM (labelStep o I (visit o I k) x c tr) ls best)

/-- `search` of D4.6 with horizon `H`: validate the entire query, then visit
the root with zero cost, an empty trace, and no incumbent. -/
def search (o : Ops E (Trace N L) m) (I : Iface E N L) (H : Nat) :
    m (Option (Trace N L × Nat)) :=
  o.bind (o.call I.validate) fun _ => visit o I H I.root 0 [] none

/-! ## The uncut run: charged work, visited prefixes, and outcome -/

/-- An uncut execution: its charged work, the prefixes it visited in order,
and its outcome. An error keeps the work and visits performed before it. -/
structure Run (E V α : Type) where
  work : Nat
  log : List V
  out : Except E α

def runBind {α β : Type} (p : Run E V α) (f : α → Run E V β) : Run E V β :=
  match p.out with
  | .ok a => ⟨p.work + (f a).work, p.log ++ (f a).log, (f a).out⟩
  | .error e => ⟨p.work, p.log, .error e⟩

def runOps : Ops E V (Run E V) where
  ret a := ⟨0, [], .ok a⟩
  bind := runBind
  call c := ⟨c.work, [], c.out⟩
  note v := ⟨0, [v], .ok ()⟩

/-! ## The metered run (D4.5) -/

/-- Why a metered run stopped without a semantic result. -/
inductive Abort (E : Type) where
  | exhausted
  | err (e : E)

/-- A metered computation: from the remaining units, an abort or a value with
the units left. -/
def Meter (E α : Type) : Type := Nat → Except (Abort E) (α × Nat)

def meterBind {α β : Type} (p : Meter E α) (f : α → Meter E β) : Meter E β :=
  fun r => match p r with
    | .ok (a, r') => f a r'
    | .error e => .error e

/-- D4.5's `charge()`: abort as exhausted at zero, else spend one unit. -/
def charge : Meter E Unit :=
  fun r => if r = 0 then .error .exhausted else .ok ((), r - 1)

def chargeN : Nat → Meter E Unit
  | 0 => fun r => .ok ((), r)
  | n + 1 => meterBind charge fun _ => chargeN n

/-- A step charges each of its units before it runs, so an error it would
raise is unknown if the meter runs out first. -/
def meterOps : Ops E V (Meter E) where
  ret a := fun r => .ok (a, r)
  bind := meterBind
  call c := meterBind (chargeN c.work) fun _ r =>
    match c.out with
    | .ok a => .ok (a, r)
    | .error e => .error (.err e)
  note _ := fun r => .ok ((), r)

/-! ## Results (D4.4) -/

inductive SearchResult (E T : Type) where
  | optimal (route : T) (cost : Nat)
  | noRoute
  | exhausted
  | error (e : E)

def ofBest {T : Type} : Option (T × Nat) → SearchResult E T
  | some (t, c) => .optimal t c
  | none => .noRoute

/-- The public result of an uncut run. -/
def runResult {T : Type} (p : Run E V (Option (T × Nat))) : SearchResult E T :=
  match p.out with
  | .ok b => ofBest b
  | .error e => .error e

/-- The public result of a metered run. Any incumbent is discarded on abort. -/
def meterResult {T : Type} : Except (Abort E) (Option (T × Nat) × Nat) →
    SearchResult E T
  | .ok (b, _) => ofBest b
  | .error .exhausted => .exhausted
  | .error (.err e) => .error e

/-! ## T4.5: the metered run is the uncut run cut at its budget -/

theorem runOps_ret {α : Type} (a : α) :
    (runOps : Ops E V (Run E V)).ret a = ⟨0, [], .ok a⟩ := rfl
theorem runOps_bind {α β : Type} (p : Run E V α) (f : α → Run E V β) :
    (runOps : Ops E V (Run E V)).bind p f = runBind p f := rfl
theorem runOps_call {α : Type} (c : Call E α) :
    (runOps : Ops E V (Run E V)).call c = ⟨c.work, [], c.out⟩ := rfl
theorem runOps_note (v : V) :
    (runOps : Ops E V (Run E V)).note v = ⟨0, [v], .ok ()⟩ := rfl

theorem runBind_of_ok {α β : Type} {p : Run E V α} {f : α → Run E V β} {a : α}
    (h : p.out = .ok a) :
    runBind p f = ⟨p.work + (f a).work, p.log ++ (f a).log, (f a).out⟩ := by
  unfold runBind; rw [h]

theorem runBind_of_error {α β : Type} {p : Run E V α} {f : α → Run E V β} {e : E}
    (h : p.out = .error e) : runBind p f = ⟨p.work, p.log, .error e⟩ := by
  unfold runBind; rw [h]

theorem runBind_call_ok {α β : Type} {c : Call E α} {f : α → Run E V β} {a : α}
    (h : c.out = .ok a) :
    runBind ⟨c.work, [], c.out⟩ f = ⟨c.work + (f a).work, (f a).log, (f a).out⟩ := by
  rw [runBind_of_ok (p := ⟨c.work, [], c.out⟩) h, List.nil_append]

theorem runBind_ok {α β : Type} {p : Run E V α} {f : α → Run E V β} {b : β}
    (h : (runBind p f).out = .ok b) :
    ∃ a, p.out = .ok a ∧ (f a).out = .ok b := by
  rcases hp : p.out with e | a
  · rw [runBind_of_error hp] at h; cases h
  · rw [runBind_of_ok hp] at h; exact ⟨a, rfl, h⟩

/-- The metered computation an uncut run determines: it completes with the
uncut outcome when the budget covers the uncut work, and is exhausted
otherwise. -/
def meterOf {α : Type} (p : Run E V α) : Meter E α := fun B =>
  if p.work ≤ B then
    match p.out with
    | .ok a => .ok (a, B - p.work)
    | .error e => .error (.err e)
  else .error .exhausted

theorem chargeN_eq (n B : Nat) :
    (chargeN n : Meter E Unit) B =
      if n ≤ B then .ok ((), B - n) else .error .exhausted := by
  induction n generalizing B with
  | zero => simp [chargeN]
  | succ n ih =>
      simp only [chargeN, meterBind, charge]
      by_cases hB : B = 0
      · subst hB; simp
      · simp only [hB, ite_false, ih]
        by_cases h : n ≤ B - 1
        · rw [ite_eq_left h, ite_eq_left (by omega)]
          congr 2; omega
        · rw [ite_eq_right h, ite_eq_right (by omega)]

theorem meterOf_ret {α : Type} (a : α) :
    meterOf ((runOps : Ops E V (Run E V)).ret a) = (meterOps : Ops E V (Meter E)).ret a := by
  funext B; simp [meterOf, runOps, meterOps]

theorem meterOf_call {α : Type} (c : Call E α) :
    meterOf ((runOps : Ops E V (Run E V)).call c) = (meterOps : Ops E V (Meter E)).call c := by
  funext B
  simp only [meterOf, runOps, meterOps, meterBind, chargeN_eq]
  by_cases h : c.work ≤ B
  · simp only [h, ↓reduceIte]
  · simp only [h, ↓reduceIte]

/-- D4.5 (atomic call): one call charging an uncut run's work and yielding its
outcome meters exactly as that run charging each operation in turn, so an
operation that counts its charges and reports them as one call gives the same
exhausted or error outcome at every budget. -/
theorem meterOps_call_run {α : Type} (p : Run E V α) :
    (meterOps : Ops E V (Meter E)).call ⟨p.work, p.out⟩ = meterOf p :=
  (meterOf_call (V := V) ⟨p.work, p.out⟩).symm

theorem meterOf_note (v : V) :
    meterOf ((runOps : Ops E V (Run E V)).note v) = (meterOps : Ops E V (Meter E)).note v := by
  funext B; simp [meterOf, runOps, meterOps]

theorem meterOf_bind {α β : Type} (p : Run E V α) (f : α → Run E V β) :
    meterOf ((runOps : Ops E V (Run E V)).bind p f) =
      (meterOps : Ops E V (Meter E)).bind (meterOf p) (fun a => meterOf (f a)) := by
  funext B
  show meterOf (runBind p f) B = meterBind (meterOf p) (fun a => meterOf (f a)) B
  unfold meterBind
  rcases hp : p.out with e | a
  · rw [runBind_of_error hp]
    simp only [meterOf, hp]
    by_cases h : p.work ≤ B
    · simp only [ite_eq_left h]
    · simp only [ite_eq_right h]
  · rw [runBind_of_ok hp]
    simp only [meterOf, hp]
    by_cases h : p.work ≤ B
    · simp only [ite_eq_left h]
      by_cases h' : (f a).work ≤ B - p.work
      · rw [ite_eq_left h', ite_eq_left (by omega)]
        cases (f a).out <;> simp only [Nat.sub_sub]
      · rw [ite_eq_right h', ite_eq_right (by omega)]
    · simp only [ite_eq_right h, ite_eq_right (show ¬p.work + (f a).work ≤ B by omega)]

theorem meterOf_ite {α : Type} (g : Bool) (p q : Run E V α) :
    meterOf (if g = true then p else q) = if g = true then meterOf p else meterOf q := by
  cases g <;> rfl

theorem meterOf_foldM {α β : Type} (f : β → α → Run E V β) :
    ∀ (l : List α) (b : β),
      meterOf ((runOps : Ops E V (Run E V)).foldM f l b) =
        (meterOps : Ops E V (Meter E)).foldM (fun b a => meterOf (f b a)) l b
  | [], b => by simp only [Ops.foldM]; exact meterOf_ret b
  | a :: as, b => by
      simp only [Ops.foldM, meterOf_bind, meterOf_call, meterOf_foldM f as]

/-- D4.5 (an errorless step): a call charging `w` units is exhausted exactly
at a budget below `w`, and otherwise yields its value with `B - w` left. -/
theorem meterOps_call_ok {α : Type} (w : Nat) (a : α) (B : Nat) :
    (meterOps : Ops E V (Meter E)).call (⟨w, .ok a⟩ : Call E α) B =
      if w ≤ B then .ok (a, B - w) else .error .exhausted := by
  rw [← meterOf_call (V := V)]
  rfl

/-- D4.5 (splitting a charge): one call charging `a + b` units meters exactly
as a call charging `a` units followed by one charging `b` with the outcome, so
the charges of errorless operations may be grouped into one call. -/
theorem meterOps_call_add {α : Type} (a b : Nat) (out : Except E α) :
    (meterOps : Ops E V (Meter E)).call ⟨a + b, out⟩ =
      (meterOps : Ops E V (Meter E)).bind
        ((meterOps : Ops E V (Meter E)).call (⟨a, .ok ()⟩ : Call E Unit))
        fun _ => (meterOps : Ops E V (Meter E)).call ⟨b, out⟩ := by
  have h := meterOf_bind (V := V) ((runOps : Ops E V (Run E V)).call (⟨a, .ok ()⟩ : Call E Unit))
    fun _ => (runOps : Ops E V (Run E V)).call ⟨b, out⟩
  simp only [meterOf_call] at h
  rw [← h, ← meterOf_call (V := V)]
  rfl

/-- D4.5 (a cut inside a prefix): a budget below the work of the prefix `p`
exhausts the run, whatever outcome the later steps `f` would reach. -/
theorem meterOf_bind_cut {α β : Type} (p : Run E V α) (f : α → Run E V β) {B : Nat}
    (h : B < p.work) :
    meterOf ((runOps : Ops E V (Run E V)).bind p f) B = .error .exhausted := by
  rw [meterOf_bind]
  show meterBind (meterOf p) (fun a => meterOf (f a)) B = _
  simp only [meterBind, meterOf, ite_eq_right (show ¬p.work ≤ B by omega)]

/-- D4.5 (past a completed prefix): once the budget covers an errorless
prefix `p`, the later steps run on the units it leaves. -/
theorem meterOf_bind_pass {α β : Type} (p : Run E V α) (f : α → Run E V β) {a : α}
    (hp : p.out = .ok a) {B : Nat} (h : p.work ≤ B) :
    meterOf ((runOps : Ops E V (Run E V)).bind p f) B = meterOf (f a) (B - p.work) := by
  rw [meterOf_bind]
  show meterBind (meterOf p) (fun a => meterOf (f a)) B = _
  simp only [meterBind, meterOf, ite_eq_left h, hp]

theorem meterOf_atNode (I : Iface E N L) (x : N) (c : Nat) (tr : Trace N L)
    (best : Option (Trace N L × Nat)) (ex : Run E (Trace N L) (Option (Trace N L × Nat))) :
    meterOf (atNode runOps I x c tr best ex) = atNode meterOps I x c tr best (meterOf ex) := by
  simp only [atNode, meterOf_bind, meterOf_note, meterOf_call, meterOf_ite, meterOf_ret]

theorem meterOf_labelStep (I : Iface E N L)
    (rr : N → Nat → Trace N L → Option (Trace N L × Nat) →
      Run E (Trace N L) (Option (Trace N L × Nat)))
    (x : N) (c : Nat) (tr : Trace N L) (best : Option (Trace N L × Nat)) (a : L) :
    meterOf (labelStep runOps I rr x c tr best a) =
      labelStep meterOps I (fun y c' t b => meterOf (rr y c' t b)) x c tr best a := by
  simp only [labelStep, meterOf_bind, meterOf_call, meterOf_foldM]

theorem meterOf_visit (I : Iface E N L) :
    ∀ (k : Nat) (x : N) (c : Nat) (tr : Trace N L) (best : Option (Trace N L × Nat)),
      meterOf (visit runOps I k x c tr best) = visit meterOps I k x c tr best
  | 0, x, c, tr, best => by
      simp only [visit, meterOf_atNode, meterOf_ret]
  | k + 1, x, c, tr, best => by
      have hrec : (fun y c' t b => meterOf (visit runOps I k y c' t b)) =
          visit meterOps I k := by
        funext y c' t b; exact meterOf_visit I k y c' t b
      simp only [visit, meterOf_atNode, meterOf_bind, meterOf_call, meterOf_foldM,
        meterOf_labelStep, hrec]

theorem search_run (I : Iface E N L) (H : Nat) :
    search runOps I H =
      runBind ⟨I.validate.work, [], I.validate.out⟩
        (fun _ => visit runOps I H I.root 0 [] none) := rfl

theorem meterOf_search (I : Iface E N L) (H : Nat) :
    meterOf (search runOps I H) = search meterOps I H := by
  simp only [search, meterOf_bind, meterOf_call, meterOf_visit]

/-- T4.5 (the meter): with `B` units, the metered search is the uncut search
cut at `B`. It completes exactly when the uncut work fits, then leaving
`B - W` units, so it performs at most `B` charged operations; otherwise it is
exhausted. -/
theorem t4_5_meter (I : Iface E N L) (H B : Nat) :
    search meterOps I H B = meterOf (search runOps I H) B := by
  rw [meterOf_search]

/-- T4.5 (diagnostic separation): a metered search either reports the uncut
search's result or reports exhaustion. It never turns an error or a failed
charge into NoRoute or Optimal. -/
theorem t4_5_outcome (I : Iface E N L) (H B : Nat) :
    meterResult (search meterOps I H B) = .exhausted ∨
      meterResult (search meterOps I H B) = runResult (search runOps I H) := by
  rw [t4_5_meter]
  simp only [meterOf, runResult]
  split_ifs
  · right; cases (search runOps I H).out <;> rfl
  · left; rfl

/-- T4.5 (sufficient budget): every budget at least the uncut work `W`
completes with the uncut search's result. -/
theorem t4_5_complete (I : Iface E N L) (H B : Nat)
    (hB : (search runOps I H).work ≤ B) :
    meterResult (search meterOps I H B) = runResult (search runOps I H) := by
  rw [t4_5_meter]
  simp only [meterOf, ite_eq_left hB, runResult]
  cases (search runOps I H).out <;> rfl

/-- T4.5 (charged-work bound): a completed metered search spent exactly the
uncut work, which is at most its budget. -/
theorem t4_5_work (I : Iface E N L) (H B : Nat) {b : Option (Trace N L × Nat)}
    {r : Nat} (h : search meterOps I H B = .ok (b, r)) :
    (search runOps I H).work ≤ B ∧ r = B - (search runOps I H).work := by
  rw [t4_5_meter] at h
  simp only [meterOf] at h
  split_ifs at h with hW
  · refine ⟨hW, ?_⟩
    cases hout : (search runOps I H).out with
    | error e => rw [hout] at h; cases h
    | ok a => rw [hout] at h; cases h; rfl

/-! ## The modeled routes (D4.2, D4.3) -/

/-- The semantic query the interface answers: query validity, goal truth,
applicability, the successor relation, and step weights. -/
structure Model (N L : Type) where
  valid : Prop
  goal : N → Prop
  app : N → L → Prop
  edge : N → L → N → Prop
  wt : N → L → Nat

variable (M : Model N L)

/-- A route below `x`: each label is applicable at its node and reaches its
successor through the successor relation. -/
def Route : N → Trace N L → Prop
  | _, [] => True
  | x, (a, y) :: s => M.app x a ∧ M.edge x a y ∧ Route y s

/-- The node a trace ends at. -/
def endOf : N → Trace N L → N
  | x, [] => x
  | _, (_, y) :: s => endOf y s

/-- D4.3's exact cost: the sum of the step weights. -/
def cost : N → Trace N L → Nat
  | _, [] => 0
  | x, (a, y) :: s => M.wt x a + cost y s

/-- A successful route within horizon `H`. -/
def Succ (H : Nat) (x : N) (s : Trace N L) : Prop :=
  Route M x s ∧ s.length ≤ H ∧ M.goal (endOf x s)

/-- No proper prefix of the trace ends at a goal node. -/
def FirstGoal (x : N) (s : Trace N L) : Prop :=
  ∀ j < s.length, ¬M.goal (endOf x (s.take j))

variable {M}

theorem route_take : ∀ {x : N} {s : Trace N L} (j : Nat), Route M x s →
    Route M x (s.take j)
  | _, [], _, _ => by simp [Route]
  | _, (_, _) :: _, 0, _ => by simp [Route]
  | _, (_, _) :: _, j + 1, ⟨ha, he, hr⟩ => ⟨ha, he, route_take j hr⟩

theorem cost_take_le : ∀ {x : N} {s : Trace N L} (j : Nat),
    cost M x (s.take j) ≤ cost M x s
  | _, [], _ => by simp [cost]
  | _, (_, _) :: _, 0 => by simp [cost]
  | _, (_, _) :: _, j + 1 => by
      simp only [List.take_succ_cons, cost]
      exact Nat.add_le_add_left (cost_take_le j) _

/-- T4.2 (minimum): every successful route has a prefix that is a successful
route reaching the goal first, of no greater cost. -/
theorem t4_2_min {H : Nat} {x : N} {s : Trace N L} (hs : Succ M H x s) :
    ∃ j ≤ s.length, Succ M H x (s.take j) ∧ FirstGoal M x (s.take j) ∧
      cost M x (s.take j) ≤ cost M x s := by
  classical
  have hex : ∃ j, j ≤ s.length ∧ M.goal (endOf x (s.take j)) :=
    ⟨s.length, le_rfl, by rw [List.take_length]; exact hs.2.2⟩
  refine ⟨Nat.find hex, (Nat.find_spec hex).1, ⟨route_take _ hs.1, ?_,
    (Nat.find_spec hex).2⟩, ?_, cost_take_le _⟩
  · rw [List.length_take]; exact le_trans (min_le_right _ _) hs.2.1
  · intro j hj hg
    rw [List.length_take] at hj
    have hjs : j < Nat.find hex := lt_of_lt_of_le hj (min_le_left _ _)
    rw [List.take_take, min_eq_left (le_of_lt hjs)] at hg
    exact Nat.find_min hex hjs ⟨le_trans (le_of_lt hjs) (Nat.find_spec hex).1, hg⟩

/-- T4.2 (existence): a successful route exists exactly when a successful
route reaching the goal first exists. -/
theorem t4_2_exists {H : Nat} {x : N} :
    (∃ s, Succ M H x s) ↔ ∃ s, Succ M H x s ∧ FirstGoal M x s := by
  constructor
  · rintro ⟨s, hs⟩
    obtain ⟨j, _, hj, hf, _⟩ := t4_2_min hs
    exact ⟨_, hj, hf⟩
  · rintro ⟨s, hs, _⟩
    exact ⟨s, hs⟩

/-! ## Correct callbacks -/

/-- The interface answers the model: whatever a call returns successfully is
correct. Validation succeeds only on a valid query; a goal evaluation returns
goal truth; the label enumeration lists exactly the applicable labels; a
successor enumeration for an applicable label lists exactly its successors;
and a weight call for an applicable label returns its weight. -/
structure Sound (I : Iface E N L) (M : Model N L) : Prop where
  validate : I.validate.out = .ok () → M.valid
  goal : ∀ x b, (I.goal x).out = .ok b → (b = true ↔ M.goal x)
  labels : ∀ x ls, (I.labels x).out = .ok ls → ∀ a, a ∈ ls ↔ M.app x a
  post : ∀ x a ys, M.app x a → (I.post x a).out = .ok ys →
    ∀ y, y ∈ ys ↔ M.edge x a y
  weight : ∀ x a w, M.app x a → (I.weight x a).out = .ok w → w = M.wt x a

/-- No operational errors: every call returns. -/
structure NoErr (I : Iface E N L) : Prop where
  validate : I.validate.out = .ok ()
  goal : ∀ x, ∃ b, (I.goal x).out = .ok b
  labels : ∀ x, ∃ ls, (I.labels x).out = .ok ls
  post : ∀ x a, ∃ ys, (I.post x a).out = .ok ys
  weight : ∀ x a, ∃ w, (I.weight x a).out = .ok w

/-! ## The incumbent invariant -/

/-- `r` is a least-cost element of the incumbent `b` together with `S`, and is
absent exactly when both are empty. -/
def IsBest {T : Type} (r b : Option (T × Nat)) (S : Set (T × Nat)) : Prop :=
  (r = none ↔ b = none ∧ S = ∅) ∧
    ∀ t, r = some t → (b = some t ∨ t ∈ S) ∧
      (∀ u, b = some u → t.2 ≤ u.2) ∧ ∀ u ∈ S, t.2 ≤ u.2

theorem isBest_self {T : Type} (b : Option (T × Nat)) : IsBest b b ∅ := by
  refine ⟨by simp, fun t ht => ⟨Or.inl ht, fun u hu => ?_, by simp⟩⟩
  rw [ht] at hu; cases hu; exact le_rfl

theorem isBest_better (b : Option (Trace N L × Nat)) (t : Trace N L × Nat) :
    IsBest (better b t) b {t} := by
  refine ⟨?_, fun r hr => ?_⟩
  · cases b with
    | none => simp [better]
    | some b => simp only [better]; split_ifs <;> simp
  · cases b with
    | none =>
        simp only [better, Option.some.injEq] at hr; subst hr
        exact ⟨Or.inr rfl, by simp, by simp⟩
    | some b =>
        simp only [better] at hr
        split_ifs at hr with h
        · cases hr
          exact ⟨Or.inr rfl, fun u hu => by cases hu; exact le_of_lt h,
            by simp⟩
        · cases hr
          exact ⟨Or.inl rfl, fun u hu => by cases hu; exact le_rfl,
            fun u hu => by rw [Set.mem_singleton_iff] at hu; subst hu; omega⟩

theorem isBest_trans {T : Type} {r₁ r₂ b : Option (T × Nat)}
    {S₁ S₂ : Set (T × Nat)} (h₁ : IsBest r₁ b S₁) (h₂ : IsBest r₂ r₁ S₂) :
    IsBest r₂ b (S₁ ∪ S₂) := by
  refine ⟨?_, fun t ht => ?_⟩
  · rw [h₂.1, h₁.1, Set.union_empty_iff]; tauto
  · obtain ⟨hmem, hb, hS⟩ := h₂.2 t ht
    rcases hmem with h | h
    · obtain ⟨hmem', hb', hS'⟩ := h₁.2 t h
      refine ⟨hmem'.imp_right Or.inl, hb', fun u hu => ?_⟩
      rcases hu with hu | hu
      · exact hS' u hu
      · exact hS u hu
    · refine ⟨Or.inr (Or.inr h), fun u hu => ?_, fun u hu => ?_⟩
      · cases hr : r₁ with
        | none => rw [hr] at hb; rw [h₁.1.mp hr |>.1] at hu; cases hu
        | some v =>
            exact le_trans (hb v hr) ((h₁.2 v hr).2.1 u hu)
      · rcases hu with hu | hu
        · cases hr : r₁ with
          | none => rw [h₁.1.mp hr |>.2] at hu; cases hu
          | some v => exact le_trans (hb v hr) ((h₁.2 v hr).2.2 u hu)
        · exact hS u hu

theorem isBest_congr {T : Type} {r b : Option (T × Nat)} {S S' : Set (T × Nat)}
    (h : IsBest r b S) (hS : S = S') : IsBest r b S' := hS ▸ h

theorem foldM_cons {α β : Type} (f : β → α → Run E (Trace N L) β) (a : α)
    (as : List α) (b : β) :
    (runOps : Ops E (Trace N L) (Run E (Trace N L))).foldM f (a :: as) b =
      ⟨1 + (runBind (f b a) fun b' => runOps.foldM f as b').work,
        (runBind (f b a) fun b' => runOps.foldM f as b').log,
        (runBind (f b a) fun b' => runOps.foldM f as b').out⟩ := by
  rw [Ops.foldM, runOps_bind, runOps_call, runBind_call_ok (c := Call.tick) rfl]
  rfl

theorem foldM_best {α : Type} {S : α → Set (Trace N L × Nat)}
    (f : Option (Trace N L × Nat) → α → Run E (Trace N L) (Option (Trace N L × Nat))) :
    ∀ (l : List α) (b r : Option (Trace N L × Nat)),
      (∀ a ∈ l, ∀ b r, (f b a).out = .ok r → IsBest r b (S a)) →
      ((runOps : Ops E (Trace N L) (Run E (Trace N L))).foldM f l b).out = .ok r →
      IsBest r b (⋃ a ∈ l, S a)
  | [], b, r, _, h => by
      rw [Ops.foldM, runOps_ret] at h
      cases Except.ok.inj h
      simpa using isBest_self b
  | a :: as, b, r, hf, h => by
      rw [foldM_cons] at h
      obtain ⟨b', hb', h⟩ := runBind_ok h
      have h₁ := hf a List.mem_cons_self b b' hb'
      have h₂ := foldM_best f as b' r
        (fun a' ha' => hf a' (List.mem_cons_of_mem _ ha')) h
      refine isBest_congr (isBest_trans h₁ h₂) ?_
      ext t; simp

/-! ## T4.3 and T4.4 -/

/-- The first-goal routes below `x` within `k` more steps. -/
def FG (k : Nat) (x : N) (s : Trace N L) : Prop :=
  Route M x s ∧ s.length ≤ k ∧ M.goal (endOf x s) ∧ FirstGoal M x s

/-- The prefixes D4.6 visits below `x` within `k` more steps: routes no
proper prefix of which reaches the goal. -/
def Visited (k : Nat) (x : N) (s : Trace N L) : Prop :=
  Route M x s ∧ s.length ≤ k ∧ FirstGoal M x s

theorem firstGoal_cons {x y : N} {a : L} {s : Trace N L} :
    FirstGoal M x ((a, y) :: s) ↔ ¬M.goal x ∧ FirstGoal M y s := by
  constructor
  · intro h
    refine ⟨fun hg => h 0 (by simp) (by simpa [endOf] using hg), fun j hj hg => ?_⟩
    exact h (j + 1) (by simp; omega) (by simpa [endOf] using hg)
  · rintro ⟨hx, hy⟩ j hj
    cases j with
    | zero => simpa [endOf] using hx
    | succ j =>
        simp only [List.take_succ_cons, endOf]
        exact hy j (by simp at hj; omega)

theorem fg_goal {k : Nat} {x : N} (hx : M.goal x) {s : Trace N L} :
    FG (M := M) k x s ↔ s = [] := by
  constructor
  · rintro ⟨_, _, _, hf⟩
    cases s with
    | nil => rfl
    | cons p s => obtain ⟨a, y⟩ := p; exact absurd hx (firstGoal_cons.mp hf).1
  · rintro rfl; simpa [FG, Route, endOf, FirstGoal] using hx

theorem fg_succ {k : Nat} {x : N} (hx : ¬M.goal x) {s : Trace N L} :
    FG (M := M) (k + 1) x s ↔
      ∃ a y s', s = (a, y) :: s' ∧ M.app x a ∧ M.edge x a y ∧ FG (M := M) k y s' := by
  constructor
  · rintro ⟨hr, hl, hg, hf⟩
    cases s with
    | nil => exact absurd (by simpa [endOf] using hg) hx
    | cons p s' =>
        obtain ⟨a, y⟩ := p
        obtain ⟨ha, he, hr'⟩ := hr
        exact ⟨a, y, s', rfl, ha, he, hr', by simp at hl; omega,
          by simpa [endOf] using hg, (firstGoal_cons.mp hf).2⟩
  · rintro ⟨a, y, s', rfl, ha, he, hr', hl, hg, hf⟩
    exact ⟨⟨ha, he, hr'⟩, by simp; omega, by simpa [endOf] using hg,
      firstGoal_cons.mpr ⟨hx, hf⟩⟩

theorem fg_zero {x : N} (hx : ¬M.goal x) {s : Trace N L} : ¬FG (M := M) 0 x s := by
  rintro ⟨_, hl, hg, _⟩
  cases s with
  | nil => exact hx (by simpa [endOf] using hg)
  | cons _ _ => simp at hl

/-- The candidates `visit` weighs below a node: each first-goal route below
it, appended to the trace so far, at the accumulated cost. -/
def cands (k : Nat) (x : N) (c : Nat) (tr : Trace N L) : Set (Trace N L × Nat) :=
  (fun s => (tr ++ s, c + cost M x s)) '' {s | FG (M := M) k x s}

theorem goal_false {I : Iface E N L} (hS : Sound I M) {x : N}
    (hg : (I.goal x).out = .ok false) : ¬M.goal x := fun h' => by
  have := (hS.goal x false hg).mpr h'; cases this

/-- Unfold one visited node of the uncut run: its note, then its goal call. -/
theorem atNode_run (I : Iface E N L) (x : N) (c : Nat) (tr : Trace N L)
    (best : Option (Trace N L × Nat))
    (ex : Run E (Trace N L) (Option (Trace N L × Nat))) {g : Bool}
    (hg : (I.goal x).out = .ok g) :
    atNode runOps I x c tr best ex =
      if g = true then
        ⟨(I.goal x).work + 1, [tr], .ok (better best (tr, c))⟩
      else ⟨(I.goal x).work + ex.work, tr :: ex.log, ex.out⟩ := by
  simp only [atNode, runOps_bind, runOps_note, runOps_call, runOps_ret]
  rw [runBind_of_ok (p := ⟨0, [tr], .ok ()⟩) rfl]
  dsimp only
  rw [runBind_call_ok hg]
  cases g
  · simp
  · simp only [↓reduceIte]
    rw [runBind_call_ok (c := Call.tick) rfl]
    simp [Call.tick]

theorem atNode_run_error (I : Iface E N L) (x : N) (c : Nat) (tr : Trace N L)
    (best : Option (Trace N L × Nat))
    (ex : Run E (Trace N L) (Option (Trace N L × Nat))) {e : E}
    (hg : (I.goal x).out = .error e) :
    (atNode runOps I x c tr best ex).out = .error e := by
  simp only [atNode, runOps_bind, runOps_note, runOps_call]
  rw [runBind_of_ok (p := ⟨0, [tr], .ok ()⟩) rfl]
  dsimp only
  rw [runBind_of_error (p := ⟨(I.goal x).work, [], (I.goal x).out⟩) hg]

theorem atNode_ok {I : Iface E N L} {x : N} {c : Nat} {tr : Trace N L}
    {best : Option (Trace N L × Nat)}
    {ex : Run E (Trace N L) (Option (Trace N L × Nat))} {r : Option (Trace N L × Nat)}
    (h : (atNode runOps I x c tr best ex).out = .ok r) :
    ∃ g, (I.goal x).out = .ok g ∧
      (g = true → r = better best (tr, c)) ∧ (g = false → ex.out = .ok r) := by
  rcases hg : (I.goal x).out with e | g
  · rw [atNode_run_error I x c tr best ex hg] at h; cases h
  · refine ⟨g, rfl, fun hgt => ?_, fun hgf => ?_⟩
    · subst hgt; rw [atNode_run I x c tr best ex hg] at h
      exact (Except.ok.inj h).symm
    · subst hgf; rw [atNode_run I x c tr best ex hg] at h; exact h

theorem labelStep_run (I : Iface E N L)
    (rr : N → Nat → Trace N L → Option (Trace N L × Nat) →
      Run E (Trace N L) (Option (Trace N L × Nat)))
    (x : N) (c : Nat) (tr : Trace N L) (best : Option (Trace N L × Nat)) (a : L)
    {w : Nat} {ys : List N} (hw : (I.weight x a).out = .ok w)
    (hys : (I.post x a).out = .ok ys) :
    labelStep runOps I rr x c tr best a =
      ⟨(I.weight x a).work + ((I.post x a).work +
        (runOps.foldM (fun best y =>
          runBind ⟨1, [], .ok (c + w)⟩ fun c' => rr y c' (tr ++ [(a, y)]) best)
          ys best).work),
       (runOps.foldM (fun best y =>
          runBind ⟨1, [], .ok (c + w)⟩ fun c' => rr y c' (tr ++ [(a, y)]) best)
          ys best).log,
       (runOps.foldM (fun best y =>
          runBind ⟨1, [], .ok (c + w)⟩ fun c' => rr y c' (tr ++ [(a, y)]) best)
          ys best).out⟩ := by
  simp only [labelStep, runOps_bind, runOps_call]
  rw [runBind_call_ok hw, runBind_call_ok hys]

theorem labelStep_ok {I : Iface E N L}
    {rr : N → Nat → Trace N L → Option (Trace N L × Nat) →
      Run E (Trace N L) (Option (Trace N L × Nat))}
    {x : N} {c : Nat} {tr : Trace N L} {best r : Option (Trace N L × Nat)} {a : L}
    (h : (labelStep runOps I rr x c tr best a).out = .ok r) :
    ∃ w ys, (I.weight x a).out = .ok w ∧ (I.post x a).out = .ok ys ∧
      (runOps.foldM (fun best y =>
          runBind ⟨1, [], .ok (c + w)⟩ fun c' => rr y c' (tr ++ [(a, y)]) best)
          ys best).out = .ok r := by
  simp only [labelStep, runOps_bind, runOps_call] at h
  obtain ⟨w, hw, h⟩ := runBind_ok h
  obtain ⟨ys, hys, h⟩ := runBind_ok h
  exact ⟨w, ys, hw, hys, h⟩

theorem visit_best {I : Iface E N L} (hS : Sound I M) :
    ∀ (k : Nat) (x : N) (c : Nat) (tr : Trace N L) (b r : Option (Trace N L × Nat)),
      (visit runOps I k x c tr b).out = .ok r → IsBest r b (cands (M := M) k x c tr) := by
  intro k
  induction k with
  | zero =>
      intro x c tr b r h
      rw [visit] at h
      obtain ⟨g, hg, ht, hf⟩ := atNode_ok h
      cases g with
      | true =>
          rw [ht rfl]
          have hx := (hS.goal x true hg).mp rfl
          refine isBest_congr (isBest_better b (tr, c)) ?_
          ext t; simp [cands, fg_goal hx, cost]
      | false =>
          have hr := hf rfl
          rw [runOps_ret] at hr; cases Except.ok.inj hr
          refine isBest_congr (isBest_self b) ?_
          ext t; simp [cands, fg_zero (goal_false hS hg)]
  | succ k ih =>
      intro x c tr b r h
      rw [visit] at h
      obtain ⟨g, hg, ht, hf⟩ := atNode_ok h
      cases g with
      | true =>
          rw [ht rfl]
          have hx := (hS.goal x true hg).mp rfl
          refine isBest_congr (isBest_better b (tr, c)) ?_
          ext t; simp [cands, fg_goal hx, cost]
      | false =>
          have hx := goal_false hS hg
          have h := hf rfl
          rw [runOps_bind, runOps_call] at h
          obtain ⟨ls, hls, h⟩ := runBind_ok h
          have hfold := foldM_best (S := fun a =>
              ⋃ y ∈ {y | M.edge x a y},
                cands (M := M) k y (c + M.wt x a) (tr ++ [(a, y)])) _ ls b r
            ?_ h
          · refine isBest_congr hfold ?_
            ext ⟨t, d⟩
            simp only [Set.mem_iUnion, cands, Set.mem_image, Set.mem_ofPred_eq,
              fg_succ hx, exists_prop, Prod.mk.injEq]
            constructor
            · rintro ⟨a, ha, y, hy, s', hs', rfl, rfl⟩
              exact ⟨(a, y) :: s', ⟨a, y, s', rfl, (hS.labels x ls hls a).mp ha,
                hy, hs'⟩, by simp, by simp [cost]; omega⟩
            · rintro ⟨s, ⟨a, y, s', rfl, ha, hy, hs'⟩, rfl, rfl⟩
              exact ⟨a, (hS.labels x ls hls a).mpr ha, y, hy, s', hs',
                by simp, by simp [cost]; omega⟩
          · intro a ha b₁ r₁ h₁
            have happ := (hS.labels x ls hls a).mp ha
            obtain ⟨w, ys, hw, hys, h₁⟩ := labelStep_ok h₁
            have hw' := hS.weight x a w happ hw
            subst hw'
            have hinner := foldM_best (S := fun y =>
                cands (M := M) k y (c + M.wt x a) (tr ++ [(a, y)])) _ ys b₁ r₁
              ?_ h₁
            · refine isBest_congr hinner ?_
              ext t
              simp only [Set.mem_iUnion, Set.mem_ofPred_eq, exists_prop]
              exact exists_congr fun y =>
                and_congr_left fun _ => hS.post x a ys happ hys y
            · intro y _ b₂ r₂ h₂
              rw [runBind_of_ok (p := ⟨1, [], .ok (c + M.wt x a)⟩) rfl] at h₂
              exact ih y _ _ b₂ r₂ h₂

/-- T4.4: a search that completes is correct. A completed search validated a
valid query. It returns no route exactly when no successful route exists
within the horizon, and a returned route is a successful route within the
horizon at its exact cost, of minimum cost among all of them. -/
theorem t4_4 {I : Iface E N L} (hS : Sound I M) {H : Nat}
    {r : Option (Trace N L × Nat)} (h : (search runOps I H).out = .ok r) :
    M.valid ∧ (r = none ↔ ¬∃ s, Succ M H I.root s) ∧
      ∀ tr c, r = some (tr, c) → Succ M H I.root tr ∧ cost M I.root tr = c ∧
        ∀ s, Succ M H I.root s → c ≤ cost M I.root s := by
  rw [search_run] at h
  obtain ⟨_, hv, h⟩ := runBind_ok h
  have hb := visit_best hS H I.root 0 [] none r h
  refine ⟨hS.validate hv, ?_, fun tr c hr => ?_⟩
  · rw [hb.1, t4_2_exists]
    constructor
    · rintro ⟨-, hempty⟩ ⟨s, hs, hf⟩
      have hmem : ([] ++ s, 0 + cost M I.root s) ∈ cands (M := M) H I.root 0 [] :=
        ⟨s, ⟨hs.1, hs.2.1, hs.2.2, hf⟩, rfl⟩
      rw [hempty] at hmem; exact hmem
    · intro hn
      refine ⟨rfl, Set.eq_empty_of_forall_notMem ?_⟩
      rintro t ⟨s, hs, rfl⟩
      exact hn ⟨s, ⟨hs.1, hs.2.1, hs.2.2.1⟩, hs.2.2.2⟩
  · obtain ⟨hmem, _, hmin⟩ := hb.2 (tr, c) hr
    rcases hmem with hmem | hmem
    · cases hmem
    obtain ⟨s, hs, he⟩ := hmem
    simp only [List.nil_append, Nat.zero_add, Prod.mk.injEq] at he
    obtain ⟨rfl, rfl⟩ := he
    refine ⟨⟨hs.1, hs.2.1, hs.2.2.1⟩, rfl, fun s' hs' => ?_⟩
    obtain ⟨j, _, hj, hf, hle⟩ := t4_2_min hs'
    exact le_trans (hmin _ ⟨_, ⟨hj.1, hj.2.1, hj.2.2, hf⟩, rfl⟩) (by simpa using hle)

/-! ### T4.3: complete traversal and its coverage -/

theorem foldM_ok {α β : Type} (f : β → α → Run E (Trace N L) β)
    (P : Trace N L → Prop) :
    ∀ (l : List α) (b : β),
      (∀ a ∈ l, ∀ b, (∃ r, (f b a).out = .ok r) ∧ ∀ v, v ∈ (f b a).log → P v) →
      (∃ r, ((runOps : Ops E (Trace N L) (Run E (Trace N L))).foldM f l b).out = .ok r) ∧
        ∀ v, v ∈ ((runOps : Ops E (Trace N L) (Run E (Trace N L))).foldM f l b).log → P v
  | [], b, _ => by simp [Ops.foldM, runOps]
  | a :: as, b, hf => by
      obtain ⟨⟨r, hr⟩, hlog⟩ := hf a List.mem_cons_self b
      obtain ⟨⟨r', hr'⟩, hlog'⟩ := foldM_ok f P as r
        (fun a' ha' => hf a' (List.mem_cons_of_mem _ ha'))
      rw [foldM_cons, runBind_of_ok hr]
      exact ⟨⟨r', hr'⟩, fun v hv => by
        simp only [List.mem_append] at hv
        rcases hv with hv | hv
        · exact hlog v hv
        · exact hlog' v hv⟩

theorem foldM_log_cover {α β : Type} (f : β → α → Run E (Trace N L) β)
    (v : Trace N L) :
    ∀ (l : List α) (b : β),
      (∀ a ∈ l, ∀ b, ∃ r, (f b a).out = .ok r) →
      ∀ a ∈ l, (∀ b, v ∈ (f b a).log) →
        v ∈ ((runOps : Ops E (Trace N L) (Run E (Trace N L))).foldM f l b).log
  | [], _, _, a, ha, _ => by simp at ha
  | a :: as, b, hok, a', ha', hv => by
      obtain ⟨r, hr⟩ := hok a List.mem_cons_self b
      rw [foldM_cons, runBind_of_ok hr]
      simp only [List.mem_append]
      rcases List.mem_cons.mp ha' with rfl | ha'
      · exact Or.inl (hv b)
      · exact Or.inr (foldM_log_cover f v as r
          (fun a'' ha'' => hok a'' (List.mem_cons_of_mem _ ha'')) a' ha' hv)

theorem visited_goal {k : Nat} {x : N} (hx : M.goal x) {s : Trace N L} :
    Visited (M := M) k x s ↔ s = [] := by
  constructor
  · rintro ⟨_, _, hf⟩
    cases s with
    | nil => rfl
    | cons p s => obtain ⟨a, y⟩ := p; exact absurd hx (firstGoal_cons.mp hf).1
  · rintro rfl; simp [Visited, Route, FirstGoal]

theorem visited_zero {x : N} {s : Trace N L} :
    Visited (M := M) 0 x s ↔ s = [] := by
  constructor
  · rintro ⟨_, hl, _⟩; exact List.eq_nil_of_length_eq_zero (by omega)
  · rintro rfl; simp [Visited, Route, FirstGoal]

theorem visited_succ {k : Nat} {x : N} (hx : ¬M.goal x) {s : Trace N L} :
    Visited (M := M) (k + 1) x s ↔ s = [] ∨
      ∃ a y s', s = (a, y) :: s' ∧ M.app x a ∧ M.edge x a y ∧ Visited (M := M) k y s' := by
  constructor
  · rintro ⟨hr, hl, hf⟩
    cases s with
    | nil => exact Or.inl rfl
    | cons p s' =>
        obtain ⟨a, y⟩ := p
        obtain ⟨ha, he, hr'⟩ := hr
        exact Or.inr ⟨a, y, s', rfl, ha, he, hr', by simp at hl; omega,
          (firstGoal_cons.mp hf).2⟩
  · rintro (rfl | ⟨a, y, s', rfl, ha, he, hr', hl, hf⟩)
    · simp [Visited, Route, FirstGoal]
    · exact ⟨⟨ha, he, hr'⟩, by simp; omega, firstGoal_cons.mpr ⟨hx, hf⟩⟩

/-- One label's expansion with no operational errors: it returns, and it
visits exactly the extensions through that label's successors. -/
theorem labelStep_cover {I : Iface E N L} (hS : Sound I M) (hN : NoErr I) {k : Nat}
    (ih : ∀ (x : N) (c : Nat) (tr : Trace N L) (b : Option (Trace N L × Nat)),
      (∃ r, (visit runOps I k x c tr b).out = .ok r) ∧
        ∀ v, v ∈ (visit runOps I k x c tr b).log ↔
          ∃ s, v = tr ++ s ∧ Visited (M := M) k x s)
    (x : N) (c : Nat) (tr : Trace N L) (a : L) (happ : M.app x a)
    (b : Option (Trace N L × Nat)) :
    (∃ r, (labelStep runOps I (visit runOps I k) x c tr b a).out = .ok r) ∧
      ∀ v, v ∈ (labelStep runOps I (visit runOps I k) x c tr b a).log ↔
        ∃ y s', v = tr ++ (a, y) :: s' ∧ M.edge x a y ∧ Visited (M := M) k y s' := by
  obtain ⟨w, hw⟩ := hN.weight x a
  obtain ⟨ys, hys⟩ := hN.post x a
  rw [labelStep_run I _ x c tr b a hw hys]
  have hstep : ∀ y b', runBind (⟨1, [], .ok (c + w)⟩ : Run E (Trace N L) Nat)
      (fun c' => visit runOps I k y c' (tr ++ [(a, y)]) b') =
      ⟨1 + (visit runOps I k y (c + w) (tr ++ [(a, y)]) b').work,
        (visit runOps I k y (c + w) (tr ++ [(a, y)]) b').log,
        (visit runOps I k y (c + w) (tr ++ [(a, y)]) b').out⟩ := by
    intro y b'
    rw [runBind_of_ok (p := ⟨1, [], .ok (c + w)⟩) rfl, List.nil_append]
  refine ⟨?_, fun v => ⟨fun hv => ?_, fun hv => ?_⟩⟩
  · exact (foldM_ok _ (fun _ => True) ys b fun y _ b'' => by
      rw [hstep]; exact ⟨(ih y _ _ b'').1, fun _ _ => trivial⟩).1
  · refine (foldM_ok _ (fun v => ∃ y s', v = tr ++ (a, y) :: s' ∧
        M.edge x a y ∧ Visited (M := M) k y s') ys b fun y hy b'' => ?_).2 v hv
    rw [hstep]
    refine ⟨(ih y _ _ b'').1, fun v hv => ?_⟩
    obtain ⟨s', rfl, hs'⟩ := ((ih y _ _ b'').2 v).mp hv
    exact ⟨y, s', by simp, (hS.post x a ys happ hys y).mp hy, hs'⟩
  · obtain ⟨y, s', rfl, he, hs'⟩ := hv
    refine foldM_log_cover _ _ ys b (fun y _ b'' => by
      rw [hstep]; exact (ih y _ _ b'').1) y ((hS.post x a ys happ hys y).mpr he)
      fun b'' => ?_
    rw [hstep]
    exact ((ih y _ _ b'').2 _).mpr ⟨s', by simp, hs'⟩

/-- T4.3 at a node: with no operational errors, `visit` returns, and it
visits exactly the prefixes `tr ++ s` for the routes `s` below the node within
the remaining steps that reach no goal before their end. -/
theorem visit_cover {I : Iface E N L} (hS : Sound I M) (hN : NoErr I) :
    ∀ (k : Nat) (x : N) (c : Nat) (tr : Trace N L) (b : Option (Trace N L × Nat)),
      (∃ r, (visit runOps I k x c tr b).out = .ok r) ∧
        ∀ v, v ∈ (visit runOps I k x c tr b).log ↔
          ∃ s, v = tr ++ s ∧ Visited (M := M) k x s := by
  intro k
  induction k with
  | zero =>
      intro x c tr b
      obtain ⟨g, hg⟩ := hN.goal x
      rw [visit, atNode_run I x c tr b _ hg]
      cases g with
      | true =>
          have hx := (hS.goal x true hg).mp rfl
          refine ⟨⟨_, rfl⟩, fun v => ?_⟩
          simp [visited_goal hx]
      | false =>
          refine ⟨⟨_, rfl⟩, fun v => ?_⟩
          simp [visited_zero, runOps_ret]
  | succ k ih =>
      intro x c tr b
      obtain ⟨g, hg⟩ := hN.goal x
      rw [visit, atNode_run I x c tr b _ hg]
      cases g with
      | true =>
          have hx := (hS.goal x true hg).mp rfl
          refine ⟨⟨_, rfl⟩, fun v => ?_⟩
          simp [visited_goal hx]
      | false =>
          have hx := goal_false hS hg
          obtain ⟨ls, hls⟩ := hN.labels x
          simp only [Bool.false_eq_true, ↓reduceIte, runOps_bind, runOps_call]
          rw [runBind_call_ok hls]
          dsimp only
          have hbody := fun a (ha : a ∈ ls) =>
            labelStep_cover hS hN ih x c tr a ((hS.labels x ls hls a).mp ha)
          refine ⟨(foldM_ok _ (fun _ => True) ls b fun a ha b' =>
              ⟨(hbody a ha b').1, fun _ _ => trivial⟩).1, fun v => ?_⟩
          simp only [List.mem_cons, visited_succ hx]
          constructor
          · rintro (rfl | hv)
            · exact ⟨[], by simp, Or.inl rfl⟩
            · obtain ⟨y, s', a, rfl, ha, he, hs'⟩ :=
                (foldM_ok _ (fun v => ∃ y s', ∃ a, v = tr ++ (a, y) :: s' ∧
                    M.app x a ∧ M.edge x a y ∧ Visited (M := M) k y s') ls b
                  fun a ha b' => by
                    refine ⟨(hbody a ha b').1, fun v hv => ?_⟩
                    obtain ⟨y, s', rfl, he, hs'⟩ := ((hbody a ha b').2 v).mp hv
                    exact ⟨y, s', a, rfl, (hS.labels x ls hls a).mp ha, he, hs'⟩).2 v hv
              exact ⟨(a, y) :: s', rfl, Or.inr ⟨a, y, s', rfl, ha, he, hs'⟩⟩
          · rintro ⟨s, rfl, rfl | ⟨a, y, s', rfl, ha, he, hs'⟩⟩
            · exact Or.inl (by simp)
            · have ha' := (hS.labels x ls hls a).mpr ha
              exact Or.inr (foldM_log_cover _ _ ls b
                (fun a ha b' => (hbody a ha b').1) a ha'
                fun b' => ((hbody a ha' b').2 _).mpr ⟨y, s', rfl, he, hs'⟩)

/-- T4.3 (complete traversal): with no work cutoff and no operational errors,
D4.6 returns a semantic result. -/
theorem t4_3_complete {I : Iface E N L} (hS : Sound I M) (hN : NoErr I) (H : Nat) :
    ∃ r, (search runOps I H).out = .ok r := by
  rw [search_run, runBind_call_ok hN.validate]
  exact (visit_cover hS hN H I.root 0 [] none).1

/-- T4.3 (coverage): with no work cutoff and no operational errors, D4.6
visits exactly the routes through the horizon that have no proper prefix
satisfying the goal. -/
theorem t4_3_coverage {I : Iface E N L} (hS : Sound I M) (hN : NoErr I) (H : Nat)
    (v : Trace N L) :
    v ∈ (search runOps I H).log ↔
      Route M I.root v ∧ v.length ≤ H ∧ FirstGoal M I.root v := by
  rw [search_run, runBind_call_ok hN.validate]
  dsimp only
  rw [(visit_cover hS hN H I.root 0 [] none).2 v]
  simp [Visited]

end Search

end L0

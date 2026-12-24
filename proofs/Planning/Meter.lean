import Planning.Coverage

/-! A run retains its publication history as proof evidence. Each tick tests the engine first. -/

namespace Planning.Guided
open L0

variable {N L E : Type} [DecidableEq L] (cfg : Config) (s : Search N L)

structure Limits where
  engine : Nat
  search : Nat

structure State (N L : Type) where
  book : Book N L := {}
  published : List (Witness N L) := []
  search : Nat := 0
  improvement : Nat := 0

def used (t : State N L) := t.search + t.improvement

def install (t : State N L) (w : Witness N L) : State N L :=
  {t with book := record cfg t.book w, published := w :: t.published}

def spend (t : State N L) : State N L :=
  if t.book.best.isSome then {t with improvement := t.improvement + 1}
  else {t with search := t.search + 1}

variable (lim : Limits)

def blocked (t : State N L) : Option Stop :=
  if lim.engine ≤ used t then some .engine
  else if t.book.best.isSome then
    if cfg.improvement ≤ t.improvement then some .improvement else none
  else if lim.search ≤ t.search then some .search else none

abbrev Fault (E : Type) := Nat → Op → Option E
abbrev Report (N L E : Type) := State N L × Except E Stop

variable (fault : Fault E)

def run : State N L → Program N L → Report N L E
  | t, .stop why => (t, .ok why)
  | t, .publish w p => run (install cfg t w) p
  | t, .tick op p =>
    match blocked cfg lim t with
    | some why => (t, .ok why)
    | none => match fault (used t) op with
      | some e => (spend t, .error e)
      | none => run (spend t) p

inductive Answer (N L E : Type) where
  | route (w : Witness N L) (why : Stop)
  | noRoute
  | exhausted (why : Stop)
  | error (diagnostic : E)

def answer (r : Report N L E) : Answer N L E :=
  match r.2 with
  | .error e => .error e
  | .ok reason =>
    match r.1.book.best with
    | some w => .route w reason
    | none => if reason = .empty then .noRoute else .exhausted reason

omit [DecidableEq L] in
theorem engine_first (t : State N L) (empty : lim.engine ≤ used t) :
    blocked cfg lim t = some .engine := by simp [blocked, empty]

theorem cutoff (t : State N L) (op : Op) (p : Program N L) (reason : Stop)
    (stop : blocked cfg lim t = some reason) :
    run cfg lim fault t (.tick op p) = (t, .ok reason) := by simp [run, stop]

theorem failure (t : State N L) (op : Op) (p : Program N L) (e : E)
    (paid : blocked cfg lim t = none) (fail : fault (used t) op = some e) :
    answer (run cfg lim fault t (.tick op p)) = .error e := by
  simp [run, paid, fail, answer]

theorem validate_only (t : State N L) (n : Nat) (empty : t.book.best = none) :
    let r := run cfg lim fault t (charge .validate n (.stop .empty))
    r.1.book.best = none ∧
      (r.2 = .ok .engine ∨ r.2 = .ok .search ∨ r.2 = .ok .empty ∨ ∃ e, r.2 = .error e) := by
  induction n generalizing t with
  | zero => exact ⟨empty, .inr (.inr (.inl rfl))⟩
  | succ n ih =>
    rw [charge, run]
    simp only [blocked, empty, Option.isSome_none, Bool.false_eq_true, ite_false]
    split
    next why eq =>
      split_ifs at eq <;> cases eq <;> simp [empty]
    split
    · simp [spend, empty]
    exact ih _ (by simp [spend, empty])

theorem validation_paid (t : State N L) (n : Nat) (empty : t.book.best = none)
    (engine : used t + n ≤ lim.engine) (search : t.search + n ≤ lim.search)
    (clean : ∀ i < n, fault (used t + i) .validate = none) :
    (run cfg lim fault t (charge .validate n (.stop .empty))).2 = .ok .empty := by
  induction n generalizing t with
  | zero => rfl
  | succ n ih =>
    have paid : blocked cfg lim t = none := by
      simp only [blocked, empty, Option.isSome_none, Bool.false_eq_true, ite_false]
      split_ifs <;> first | rfl | omega
    have now : fault (used t) .validate = none := by simpa using clean 0 (Nat.succ_pos n)
    rw [charge, run, paid, now]
    simp only [used] at engine
    apply ih
    · simp [spend, empty]
    · simp [used, spend, empty]; omega
    · simp [spend, empty]; omega
    · intro i hi
      have eq : used (spend t) + i = used t + (i + 1) := by
        simp [used, spend, empty]; omega
      rw [eq]
      exact clean _ (Nat.succ_lt_succ hi)

structure Valid (t : State N L) : Prop where
  engine : used t ≤ lim.engine
  search : t.search ≤ lim.search
  improvement : t.improvement ≤ cfg.improvement
  sound : ∀ w ∈ t.published, success s.model s.root s.horizon w
  best : IsBest t.book.best none {w | w ∈ t.published}
  distinct : t.book.seen.Nodup
  keys : ∀ k, k ∈ t.book.seen ↔ cfg.cap.isSome ∧ ∃ w ∈ t.published, key w = k

omit [DecidableEq L] in
theorem initial : Valid cfg s lim {} := by
  refine ⟨Nat.zero_le _, Nat.zero_le _, Nat.zero_le _, by simp, ?_, by simp, by simp⟩
  simpa using (isBest_self (none : Option (Witness N L)))

variable {cfg s lim} {t : State N L}

theorem Valid.install (h : Valid cfg s lim t) {w : Witness N L}
    (hw : success s.model s.root s.horizon w) : Valid cfg s lim (install cfg t w) := by
  refine ⟨h.engine, h.search, h.improvement, ?_, ?_, ?_, ?_⟩
  · simpa [Guided.install] using And.intro hw h.sound
  · apply isBest_congr (isBest_trans h.best (isBest_better _ w))
    ext
    simp [Guided.install]
  · simp only [Guided.install, record]
    split
    · exact h.distinct.insert
    · simp
  · intro k
    simp only [Guided.install, record]
    split <;> simp_all [h.keys, eq_comm (a := k)]

omit [DecidableEq L] in
@[simp] theorem spend_book : (spend t).book = t.book := by unfold spend; split <;> rfl

omit [DecidableEq L] in
theorem Valid.spend (h : Valid cfg s lim t) (ok : blocked cfg lim t = none) :
    Valid cfg s lim (spend t) := by
  obtain ⟨he, hs, hi, sound, best, distinct, keys⟩ := h
  unfold blocked used at ok
  unfold Guided.spend
  split_ifs at ok ⊢ <;> try contradiction
  all_goals
    refine ⟨?_, ?_, ?_, sound, best, distinct, keys⟩ <;> simp only [used] <;> omega

/-- The last publication introduces the final distinct key. Histories are newest first. -/
def AtCap (k : Nat) (r : Report N L E) : Prop :=
  r.1.book.seen.length = k ∧ r.2 = .ok .cap ∧
    ∃ w prior, r.1.published = w :: prior ∧ (∀ u ∈ prior, key u ≠ key w) ∧
      (k = 1 → prior = [] ∧ r.1.book.best = some w)

def RespectsCap (k : Nat) (r : Report N L E) :=
  r.1.book.seen.length < k ∨ AtCap k r

theorem run_cap {p : Program N L} (h : Valid cfg s lim t) (ok : safe cfg s t.book p)
    {k : Nat} (cap : cfg.cap = some k) (below : t.book.seen.length < k) :
    RespectsCap k (run cfg lim fault t p) := by
  induction p generalizing t with
  | stop why => exact .inl below
  | tick op p ih =>
    rw [run]
    split
    · exact .inl below
    next paid =>
      have lt : (spend t).book.seen.length < k := by simpa using below
      split
      · exact .inl lt
      · exact ih (h.spend paid) (by simpa only [spend_book, safe] using ok) lt
  | publish w p ih =>
    rw [run]
    have count : (install cfg t w).book.seen = t.book.seen.insert (key w) := by
      simp [install, record, cap]
    by_cases lt : (install cfg t w).book.seen.length < k
    · exact ih (h.install ok.1) ok.2.2 lt
    have hit : capped cfg (record cfg t.book w) := by
      change capped cfg (install cfg t w).book
      simp [capped, cap, Nat.le_of_not_gt lt]
    have stop := ok.2.1 hit
    subst p
    rw [run]
    have fresh : key w ∉ t.book.seen := by
      intro mem
      apply lt
      rwa [count, List.insert_of_mem mem]
    have size : (install cfg t w).book.seen.length = k := by
      rw [count, List.insert_of_not_mem fresh, List.length_cons] at lt ⊢
      omega
    refine .inr ⟨size, rfl, w, t.published, rfl, ?_, ?_⟩
    · intro u hu eq
      exact fresh ((h.keys _).mpr ⟨by simp [cap], u, hu, eq⟩)
    · intro one
      have empty : t.book.seen = [] := List.length_eq_zero_iff.mp (by omega)
      have unpublished : t.published = [] := by
        apply List.eq_nil_iff_forall_not_mem.mpr
        intro u hu
        have mem := (h.keys (key u)).mpr ⟨by simp [cap], u, hu, rfl⟩
        simp [empty] at mem
      have best : t.book.best = none := by
        cases hb : t.book.best with
        | none => rfl
        | some v =>
          have mem := (h.best.2 v hb).1
          simp [unpublished] at mem
      exact ⟨unpublished, by simp [install, record, best, better]⟩

def Accounted (cfg : Config) (s : Search N L) (lim : Limits) (r : Report N L E) : Prop :=
  Valid cfg s lim r.1 ∧ ∀ reason, r.2 = .ok reason →
    finished cfg s r.1.book reason ∨ blocked cfg lim r.1 = some reason

theorem run_accounted {p : Program N L} (h : Valid cfg s lim t) (ok : safe cfg s t.book p) :
    Accounted cfg s lim (run cfg lim fault t p) := by
  induction p generalizing t with
  | stop reason =>
    rw [run]
    exact ⟨h, fun _ eq => by cases eq; exact .inl ok⟩
  | publish w p ih =>
    rw [run]
    exact ih (h.install ok.1) ok.2.2
  | tick op p ih =>
    rw [run]
    split
    next eq => exact ⟨h, fun _ hr => by cases hr; exact .inr eq⟩
    next paid =>
      split
      · exact ⟨h.spend paid, by simp⟩
      · exact ih (h.spend paid) (by simpa only [spend_book, safe] using ok)

def correct (cfg : Config) (s : Search N L) (lim : Limits) (r : Report N L E) : Prop :=
  Accounted cfg s lim r ∧ ∀ k, cfg.cap = some k → 0 < k → RespectsCap k r

theorem run_correct {p : Program N L} (ok : safe cfg s {} p) :
    correct cfg s lim (run cfg lim fault {} p) :=
  ⟨run_accounted fault (initial cfg s lim) ok, fun _ cap pos =>
    run_cap fault (initial cfg s lim) ok cap pos⟩

end Planning.Guided

import Planning.Meter

/-! X1-T2.3. Work sufficient for a complete run, and guarantees at any earlier cutoff. -/

namespace Planning.Guided
open L0

variable {N L E : Type} [DecidableEq L] {cfg : Config} {s : Search N L} {lim : Limits}
    {t : State N L}

omit [DecidableEq L] in
theorem Valid.witness (v : Valid cfg s lim t) {w : Witness N L} (h : t.book.best = some w) :
    success s.model s.root s.horizon w ∧ ∀ u ∈ t.published, w.2 ≤ u.2 := by
  obtain ⟨mem, _, best⟩ := v.best.2 w h
  exact ⟨v.sound w (mem.resolve_left (by simp)), best⟩

omit [DecidableEq L] in
theorem Valid.minimum (v : Valid cfg s lim t) {w : Witness N L} (h : t.book.best = some w)
    (opt : optimal s t.book) : minimum s.model s.root s.horizon w.2 := by
  refine ⟨⟨w.1, (v.witness h).1⟩, ?_⟩
  rintro c ⟨p, hp⟩
  obtain ⟨u, eq, le⟩ := opt _ hp
  obtain rfl := Option.some.inj (eq.symm.trans h)
  exact le

omit [DecidableEq L] in
theorem returned {r : Report N L E} (h : correct cfg s lim r) {w : Witness N L}
    {why : Stop} (out : answer r = .route w why) :
    success s.model s.root s.horizon w ∧ ∀ u ∈ r.1.published, w.2 ≤ u.2 := by
  unfold answer at out
  split at out
  · contradiction
  split at out
  next eq =>
    cases out
    exact h.1.witness eq
  next => split at out <;> contradiction

omit [DecidableEq L] in
theorem absent {r : Report N L E} (h : correct cfg s lim r) (out : answer r = .noRoute) :
    ¬∃ w, success s.model s.root s.horizon w := by
  unfold answer at out
  split at out
  · contradiction
  next reason stop =>
    split at out
    · contradiction
    next none =>
      split at out
      next empty =>
        subst reason
        rcases h.2 .empty stop with opt | fail
        · rintro ⟨w, hw⟩
          obtain ⟨_, eq, _⟩ := (show optimal s r.1.book from opt) w hw
          simp [none] at eq
        · unfold blocked at fail
          split_ifs at fail <;> contradiction
      next => contradiction

def work : Program N L → Nat
  | .stop _ => 0
  | .tick _ p => work p + 1
  | .publish _ p => work p

def phaseWork (improving : Bool) : Bool → Program N L → Nat
  | _, .stop _ => 0
  | active, .tick _ p => phaseWork improving active p + if active = improving then 1 else 0
  | _, .publish _ p => phaseWork improving true p

structure Enough (cfg : Config) (lim : Limits) (t : State N L) (p : Program N L) : Prop where
  engine : used t + work p ≤ lim.engine
  search : t.search + phaseWork false t.book.best.isSome p ≤ lim.search
  improvement : t.improvement + phaseWork true t.book.best.isSome p ≤ cfg.improvement

def reliable : Fault E := fun _ _ => none

theorem sufficient {p : Program N L} (ok : safe cfg s t.book p) (enough : Enough cfg lim t p) :
    let r := run cfg lim (reliable (E := E)) t p
    ∃ why, r.2 = .ok why ∧ finished cfg s r.1.book why := by
  induction p generalizing t with
  | stop why => exact ⟨why, rfl, ok⟩
  | publish w p ih =>
    have present : (install cfg t w).book.best.isSome = true := by
      simp only [install, record, better]
      cases t.book.best <;> simp [apply_ite]
    apply ih ok.2
    constructor
    · exact enough.engine
    · rw [present]; exact enough.search
    · rw [present]; exact enough.improvement
  | tick op p ih =>
    obtain ⟨he, hs, hi⟩ := enough
    simp only [work, phaseWork] at he hs hi
    have paid : blocked cfg lim t = none := by
      unfold blocked
      cases h : t.book.best.isSome <;> simp [h] at hs hi ⊢ <;>
        split_ifs <;> first | rfl | omega
    simp only [run, paid, reliable]
    apply ih
    · unfold spend
      split <;> exact ok
    · simp only [used] at he
      cases h : t.book.best.isSome <;> simp [h] at hs hi <;>
        constructor <;> simp [used, spend, h] <;> omega

structure Complete (cfg : Config) (s : Search N L) (r : Report N L E) : Prop where
  absence : answer r = .noRoute ↔ ¬∃ w, success s.model s.root s.horizon w
  found : ∀ w, r.1.book.best = some w →
    ∃ why, answer r = .route w why ∧
      (cfg.cap = none → 0 < cfg.improvement → minimum s.model s.root s.horizon w.2)

omit [DecidableEq L] in
theorem complete {r : Report N L E} (v : Valid cfg s lim r.1)
    (done : ∃ why, r.2 = .ok why ∧ finished cfg s r.1.book why) : Complete cfg s r := by
  obtain ⟨why, stop, ok⟩ := done
  cases hb : r.1.book.best with
  | none =>
    have empty : why = .empty ∧ optimal s r.1.book := by
      cases why <;> simp_all [finished]
    have no : ¬∃ w, success s.model s.root s.horizon w := by
      rintro ⟨w, hw⟩
      obtain ⟨u, h, _⟩ := empty.2 w hw
      simp [hb] at h
    exact ⟨by simp [answer, stop, hb, empty.1, no], by simp [hb]⟩
  | some w =>
    have ex : ∃ w, success s.model s.root s.horizon w := ⟨w, (v.witness hb).1⟩
    refine ⟨by simp [answer, stop, hb, ex], ?_⟩
    intro u hu
    refine ⟨why, by simp [answer, stop, hu], fun uncapped pos => v.minimum hu ?_⟩
    cases why <;> simp [finished, uncapped, Nat.ne_of_gt pos] at ok
    · exact ok
    · exact ok.2

theorem guarantees (cfg : Config) (lim : Limits) (hs : Exact s) (fault : Fault E) :
    correct cfg s lim (run cfg lim fault {} (program cfg s)) ∧
    (Enough cfg lim {} (program cfg s) →
      Complete cfg s (run cfg lim (reliable (E := E)) {} (program cfg s))) := by
  have ok := program_safe cfg hs
  exact ⟨run_correct fault (initial cfg s lim) ok, fun h =>
    complete (run_correct reliable (initial cfg s lim) ok).1 (sufficient ok h)⟩

end Planning.Guided

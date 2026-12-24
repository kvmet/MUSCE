import Planning.Guided

/-! X1-T2.3. Every unseen improvement extends a queued prefix. -/

namespace Planning.Guided
open L0

variable {N L : Type} [DecidableEq L] (cfg : Config) (s : Search N L)

def beats (b : Book N L) (w : Witness N L) := ∃ v, b.best = some v ∧ v.2 ≤ w.2

def optimal (b : Book N L) := ∀ w, success s.model s.root s.horizon w → beats b w

structure Covers (xs : List (Entry N L)) (b : Book N L) : Prop where
  sound : ∀ x ∈ xs, ∀ w, below s.model x w → success s.model s.root s.horizon w
  complete : ∀ w, success s.model s.root s.horizon w →
    beats b w ∨ ∃ x ∈ xs, below s.model x w

def finished (b : Book N L) : Stop → Prop
  | .empty => optimal s b
  | .bound => b.best.isSome ∧ optimal s b
  | .cap => cfg.cap.isSome ∧ b.best.isSome ∧ capped cfg b
  | .improvement => cfg.improvement = 0 ∧ b.best.isSome
  | _ => False

def safe : Book N L → Program N L → Prop
  | b, .stop r => finished cfg s b r
  | b, .tick _ p => safe b p
  | b, .publish w p => success s.model s.root s.horizon w ∧
      (capped cfg (record cfg b w) → p = .stop .cap) ∧ safe (record cfg b w) p

theorem safe_charge (op : Op) (k : Nat) (b : Book N L) (p : Program N L) :
    safe cfg s b (charge op k p) ↔ safe cfg s b p := by
  induction k <;> simp_all [charge, safe]

theorem safe_expand (x : Entry N L) (b : Book N L) (p : Program N L) :
    safe cfg s b (expand s x p) ↔ safe cfg s b p := by
  unfold expand
  split
  · rfl
  rw [safe_charge]
  induction s.children x.node <;> simp_all [file, safe]

theorem improves (b : Book N L) (v w : Witness N L)
    (h : beats b w ∨ v.2 ≤ w.2) : beats (record cfg b v) w := by
  unfold beats at *
  simp only [record]
  cases hb : b.best with
  | none => simp [hb] at h; exact ⟨_, rfl, h⟩
  | some u =>
    simp [hb] at h
    rw [better]
    split
    · exact ⟨v, rfl, by omega⟩
    · exact ⟨u, rfl, by omega⟩

theorem publish_safe {b : Book N L} {w : Witness N L} {p : Program N L}
    (hw : success s.model s.root s.horizon w)
    (hp : safe cfg s (record cfg b w) p) : safe cfg s b (compete cfg b w p) := by
  have present : (record cfg b w).best.isSome := by
    simp only [record, better]
    cases b.best <;> simp [apply_ite]
  unfold compete
  dsimp only
  rw [safe]
  split <;> try rw [safe_charge, safe]
  all_goals
    refine ⟨hw, fun hit => ite_eq_left hit, ?_⟩
    split
    next h =>
      exact ⟨by cases hc : cfg.cap <;> simp_all [capped], present, h⟩
    next =>
      split
      next h => exact ⟨h, present⟩
      next => exact hp

variable {s} {b : Book N L} {xs : List (Entry N L)}

omit [DecidableEq L] in
theorem Covers.perm (h : Covers s xs b) {ys} (p : ys.Perm xs) : Covers s ys b :=
  ⟨fun x hx => h.sound x (p.mem_iff.mp hx), by simpa only [p.mem_iff] using h.complete⟩

omit [DecidableEq L] in
theorem Covers.bound (h : Covers s xs b) (stop : bound b xs) : optimal s b := by
  simp only [Guided.bound, Option.any_eq_true, List.all_eq_true, decide_eq_true_eq] at stop
  obtain ⟨v, hv, le⟩ := stop
  intro w hw
  rcases h.complete w hw with ok | ⟨x, hx, next⟩
  · exact ok
  exact ⟨v, hv, (le x hx).trans (paid_le _ next)⟩

variable {x : Entry N L}

theorem Covers.publish (h : Covers s (x :: xs) b) :
    Covers s xs (record cfg b (x.path, x.paid)) := by
  refine ⟨fun y hy => h.sound y (List.mem_cons_of_mem _ hy), ?_⟩
  intro w hw
  rcases h.complete w hw with ok | ⟨y, hy, next⟩
  · exact .inl (improves cfg _ _ _ (.inl ok))
  rcases List.mem_cons.mp hy with rfl | rest
  · exact .inl (improves cfg _ _ _ (.inr (paid_le _ next)))
  exact .inr ⟨_, rest, next⟩

omit [DecidableEq L] in
theorem child_iff (hs : Exact s) (y : Entry N L) :
    y ∈ children s x ↔ 0 < x.left ∧
      ∃ a n, s.model.edge x.node a n ∧ extend s.model x (a, n) = y := by
  unfold children
  split
  next h => simp [h]
  next h => simp [List.mem_map, hs.edges, Nat.pos_of_ne_zero h]

omit [DecidableEq L] in
theorem Covers.expand (h : Covers s (x :: xs) b) (hs : Exact s) (no : ¬s.model.goal x.node) :
    Covers s (xs ++ children s x) b := by
  constructor
  · intro y hy w hw
    rcases List.mem_append.mp hy with mem | mem
    · exact h.sound y (List.mem_cons_of_mem _ mem) w hw
    obtain ⟨pos, a, n, e, rfl⟩ := (child_iff hs y).mp mem
    exact h.sound x List.mem_cons_self w ((descend _ _ _).mpr (.inr ⟨pos, a, n, e, hw⟩))
  · intro w hw
    rcases h.complete w hw with ok | ⟨y, hy, next⟩
    · exact .inl ok
    rcases List.mem_cons.mp hy with eq | rest
    · subst y
      obtain ⟨pos, a, n, e, hw'⟩ := ((descend _ _ _).mp next).resolve_left (fun h => no h.1)
      exact .inr ⟨_, List.mem_append_right _ ((child_iff hs _).mpr ⟨pos, a, n, e, rfl⟩), hw'⟩
    exact .inr ⟨_, List.mem_append_left _ rest, next⟩

omit [DecidableEq L] in
theorem empty_optimal (h : Covers s [] b) : optimal s b := by
  simpa [optimal] using h.complete

theorem loop_safe {xs : List (Entry N L)} {b : Book N L} (hs : Exact s) (h : Covers s xs b) :
    safe cfg s b (loop cfg s xs b) := by
  have p := order_perm cfg s xs
  rw [loop]
  split
  next eq =>
    rw [eq] at p
    exact empty_optimal (h.perm p)
  next x rest eq =>
    rw [eq] at p
    have h' := h.perm p
    rw [safe, safe_charge]
    split
    next stop =>
      exact ⟨by cases eqb : b.best <;> simp_all only [bound, Option.any_none, Bool.false_eq_true,
        Option.isSome_some], h.bound stop⟩
    rw [safe, safe_charge]
    split
    next goal =>
      apply publish_safe
      · exact h'.sound x List.mem_cons_self _ ((descend _ _ _).mpr
          (.inl ⟨(hs.goals _).mp goal, rfl⟩))
      · exact loop_safe hs (h'.publish cfg)
    next no =>
      rw [safe_expand]
      exact loop_safe hs (h'.expand hs (mt (hs.goals _).mpr no))

termination_by pending s xs
decreasing_by
  · exact (smaller cfg s (by assumption)).1
  · exact (smaller cfg s (by assumption)).2

theorem program_safe (hs : Exact s) : safe cfg s {} (program cfg s) := by
  unfold program
  dsimp only
  rw [safe_charge]
  unfold file
  rw [safe, safe, safe]
  apply loop_safe cfg hs
  constructor
  · intro x hx
    obtain rfl := List.mem_singleton.mp hx
    exact fun w => (below_start _ _ _ w).mp
  · exact fun w hw => .inr ⟨_, List.mem_singleton_self _, (below_start _ _ _ w).mpr hw⟩

end Planning.Guided

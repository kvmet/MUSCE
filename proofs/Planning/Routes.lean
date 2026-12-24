import L0.Search

/-! X1-D2.6. A witness records each successor. A plan key projects only the labels. -/

namespace Planning.Guided
open L0

structure Model (N L : Type) where
  edge : N → L → N → Prop
  goal : N → Prop
  weight : N → L → N → Nat

variable {N L : Type} (m : Model N L)

abbrev Witness (N L : Type) := Trace N L × Nat

def key (w : Witness N L) : List L := w.1.map Prod.fst

def route : N → Trace N L → Prop
  | _, [] => True
  | x, (a, y) :: rest => m.edge x a y ∧ route y rest

def cost : N → Trace N L → Nat
  | _, [] => 0
  | x, (a, y) :: rest => m.weight x a y + cost y rest

def success (root : N) (h : Nat) (w : Witness N L) : Prop :=
  route m root w.1 ∧ w.1.length ≤ h ∧ m.goal (endOf root w.1) ∧ cost m root w.1 = w.2

def minimum (root : N) (h c : Nat) : Prop :=
  (∃ tr, success m root h (tr, c)) ∧ ∀ d, (∃ tr, success m root h (tr, d)) → c ≤ d

structure Entry (N L : Type) where
  node : N
  path : Trace N L
  paid : Nat
  left : Nat

def start (root : N) (h : Nat) : Entry N L := ⟨root, [], 0, h⟩

def extend (x : Entry N L) (e : L × N) : Entry N L :=
  ⟨e.2, x.path ++ [e], x.paid + m.weight x.node e.1 e.2, x.left - 1⟩

def below (x : Entry N L) (w : Witness N L) : Prop :=
  ∃ t, route m x.node t ∧ t.length ≤ x.left ∧ m.goal (endOf x.node t) ∧
    w = (x.path ++ t, x.paid + cost m x.node t)

theorem below_start (root : N) (h : Nat) (w : Witness N L) :
    below m (start root h) w ↔ success m root h w := by
  rcases w with ⟨t, c⟩
  simp [below, start, success, eq_comm (a := c)]

theorem paid_le {x : Entry N L} {w : Witness N L} (hw : below m x w) : x.paid ≤ w.2 := by
  obtain ⟨_, _, _, _, rfl⟩ := hw
  exact Nat.le_add_right _ _

theorem descend (x : Entry N L) (w : Witness N L) :
    below m x w ↔
      (m.goal x.node ∧ w = (x.path, x.paid)) ∨
      (0 < x.left ∧ ∃ a y, m.edge x.node a y ∧ below m (extend m x (a, y)) w) := by
  constructor
  · rintro ⟨_ | ⟨⟨a, y⟩, t⟩, hr, hl, hg, rfl⟩
    · exact .inl ⟨hg, by simp [cost]⟩
    · simp only [List.length_cons] at hl
      refine .inr ⟨by omega, a, y, hr.1, t, hr.2, ?_, hg, ?_⟩
      · simp only [extend]; omega
      · simp [extend, cost, Nat.add_assoc]
  · rintro (⟨hg, rfl⟩ | ⟨hl, a, y, he, t, hr, hn, hg, rfl⟩)
    · exact ⟨[], trivial, Nat.zero_le _, hg, by simp [cost]⟩
    · refine ⟨(a, y) :: t, ⟨he, hr⟩, ?_, hg, ?_⟩
      · simp only [extend, List.length_cons] at hn ⊢
        omega
      · simp [extend, cost, Nat.add_assoc]

end Planning.Guided

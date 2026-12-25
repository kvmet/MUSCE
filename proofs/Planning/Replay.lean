import Planning.Routes

/-! Fixed-label traversal. Only work through the first witness enters the charge count. -/

namespace Planning.Replay
open L0 Guided

variable {N L W : Type}

structure Trial (W : Type) where
  work : Nat
  result : Option W

def first (f : N → Trial W) : List N → Trial W
  | [] => ⟨0, none⟩
  | x :: xs =>
    let a := f x
    if a.result.isSome then a else ⟨a.work + (first f xs).work, (first f xs).result⟩

theorem selected (f : N → Trial W) (xs : List N) {w}
    (h : (first f xs).result = some w) : ∃ x ∈ xs, (f x).result = some w := by
  induction xs with
  | nil => contradiction
  | cons x xs ih =>
    simp only [first] at h
    split at h
    · exact ⟨x, List.mem_cons_self, h⟩
    · obtain ⟨y, hy, found⟩ := ih h
      exact ⟨y, List.mem_cons_of_mem _ hy, found⟩

theorem missed (f : N → Trial W) (xs : List N) (h : (first f xs).result = none) :
    ∀ x ∈ xs, (f x).result = none := by
  induction xs with
  | nil => simp
  | cons x xs ih =>
    simp only [first] at h
    split at h
    next yes => simp [h] at yes
    next no =>
      intro y hy
      rcases List.mem_cons.mp hy with rfl | mem
      · simpa using no
      · exact ih h y mem

structure Traversal (N L : Type) where
  children : N → L → List N
  hit : N → Bool
  expand : N → L → Nat
  check : N → Nat

variable (t : Traversal N L) (m : Guided.Model N L)

structure Exact : Prop where
  children : ∀ x l y, y ∈ t.children x l ↔ m.edge x l y
  hit : ∀ y, t.hit y ↔ m.goal y

def branch (l : L) (tail : N → Trial (Trace N L)) (y : N) : Trial (Trace N L) :=
  let reads := 2 + t.check y
  if t.hit y then ⟨reads + 1, some [(l,y)]⟩
  else
    let rest := tail y
    ⟨reads + rest.work + (if rest.result.isSome then 1 else 0),
      rest.result.map ((l,y) :: ·)⟩

def visit : List L → N → Trial (Trace N L)
  | [], _ => ⟨1, none⟩
  | l :: ls, x =>
    let out := first (branch t l (visit ls)) (t.children x l)
    ⟨1 + t.expand x l + out.work, out.result⟩

def supports (x : N) (ls : List L) (xs : Trace N L) :=
  xs ≠ [] ∧ (∃ unused, xs.map Prod.fst ++ unused = ls) ∧
    Guided.route m x xs ∧ m.goal (endOf x xs)

def earliest : Trace N L → Prop
  | [] => False
  | [_] => True
  | (_, y) :: b :: xs => ¬ m.goal y ∧ earliest (b :: xs)

theorem sound (ok : Exact t m) (ls : List L) (x : N) (xs : Trace N L)
    (h : (visit t ls x).result = some xs) : supports m x ls xs ∧ earliest m xs := by
  induction ls generalizing x xs with
  | nil => contradiction
  | cons l ls ih =>
    obtain ⟨y, hy, found⟩ := selected (w := xs) (branch t l (visit t ls)) (t.children x l) h
    have edge := (ok.children x l y).mp hy
    simp only [branch] at found
    split at found
    next yes =>
      cases found
      exact ⟨⟨by simp, ⟨ls, rfl⟩, ⟨edge, trivial⟩, (ok.hit y).mp yes⟩, trivial⟩
    next no =>
      obtain ⟨tail, eq, rfl⟩ := Option.map_eq_some_iff.mp found
      obtain ⟨⟨ne, ⟨unused, key⟩, path, goal⟩, early⟩ := ih y tail eq
      refine ⟨⟨by simp, ⟨unused, by simp [key]⟩, ⟨edge, path⟩, goal⟩, ?_⟩
      cases tail with
      | nil => contradiction
      | cons b rest => exact ⟨fun g => no ((ok.hit y).mpr g), early⟩

theorem negative (ok : Exact t m) (ls : List L) (x : N) (h : (visit t ls x).result = none) :
    ∀ xs, ¬ supports m x ls xs := by
  induction ls generalizing x with
  | nil =>
    rintro (_ | ⟨⟨a, y⟩, xs⟩) ⟨ne, ⟨unused, key⟩, _⟩
    · contradiction
    · simp at key
  | cons l ls ih =>
    rintro (_ | ⟨⟨a, y⟩, xs⟩) ⟨ne, ⟨unused, key⟩, path, goal⟩
    · contradiction
    simp only [List.map_cons, List.cons_append, List.cons.injEq] at key
    obtain ⟨same, key⟩ := key
    subst l
    have failed := missed (branch t a (visit t ls)) (t.children x a) h y
      ((ok.children x a y).mpr path.1)
    simp only [branch] at failed
    split at failed
    · contradiction
    next no =>
      have absent : (visit t ls y).result = none := by simpa using failed
      apply ih y absent xs
      refine ⟨?_, ⟨unused, key⟩, path.2, goal⟩
      rintro rfl
      exact no ((ok.hit y).mpr goal)

inductive Answer (W : Type) where
  | witness (w : W)
  | unsupported
  | engine
  | allowance
  | error

/-- Fault indices count paid units, including validation. An unpaid read cannot fail. -/
def run (engine allowance : Nat) (fault : Option Nat) (a : Trial W) : Answer W :=
  if fault.any (fun i => decide (i < min a.work (min engine allowance))) then .error
  else if min engine allowance < a.work then
    if engine ≤ allowance then .engine else .allowance
  else match a.result with
    | none => .unsupported
    | some w => .witness w

def pay (result : Option W) : Nat → Nat → Nat → Option Nat → Answer W
  | 0, _, _, _ => match result with
    | none => .unsupported
    | some w => .witness w
  | _ + 1, 0, _, _ => .engine
  | _ + 1, _ + 1, 0, _ => .allowance
  | _ + 1, _ + 1, _ + 1, some 0 => .error
  | n + 1, e + 1, b + 1, some (i + 1) => pay result n e b (some i)
  | n + 1, e + 1, b + 1, none => pay result n e b none

theorem run_eq_pay (engine allowance : Nat) (fault : Option Nat) (a : Trial W) :
    run engine allowance fault a = pay a.result a.work engine allowance fault := by
  obtain ⟨n, result⟩ := a
  induction n generalizing engine allowance fault with
  | zero => cases fault <;> cases result <;> simp [run, pay]
  | succ n ih =>
    cases engine with
    | zero => cases fault <;> simp [run, pay]
    | succ e =>
      cases allowance with
      | zero => cases fault <;> simp [run, pay]
      | succ b =>
        cases fault with
        | none => simpa [run, pay, Nat.succ_min_succ] using ih e b none
        | some i =>
          cases i with
          | zero => simp [run, pay, Nat.succ_min_succ]
          | succ i => simpa [run, pay, Nat.succ_min_succ] using ih e b (some i)

def correct (x : N) (ls : List L) : Answer (Trace N L) → Prop
  | .witness xs => supports m x ls xs ∧ earliest m xs
  | .unsupported => ∀ xs, ¬ supports m x ls xs
  | _ => True

theorem checked (ok : Exact t m) (x : N) (ls : List L) (validation engine allowance : Nat)
    (fault : Option Nat) :
    correct m x ls (run engine allowance fault
      ⟨validation + (visit t ls x).work, (visit t ls x).result⟩) := by
  unfold run
  split
  · trivial
  split
  · split <;> trivial
  split <;> rename_i eq
  · exact negative t m ok ls x eq
  · exact sound t m ok ls x _ eq

theorem completes (engine allowance : Nat) (a : Trial W)
    (paid : a.work ≤ min engine allowance) :
    run engine allowance none a = (match a.result with
      | none => .unsupported | some w => .witness w) := by
  simp [run, Nat.not_lt.mpr paid]

theorem cutoff (engine allowance : Nat) (a : Trial W)
    (short : min engine allowance < a.work) :
    run engine allowance none a = (if engine ≤ allowance then .engine else .allowance) := by
  simp [run, short]

end Planning.Replay

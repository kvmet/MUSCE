import Planning.Routes

/-! X1-D2.7. New prefixes follow previously filed entries of equal rank. -/

namespace Planning.Guided
open L0

variable {N L : Type}

inductive Stop where
  | empty | bound | cap | improvement | search | engine
  deriving DecidableEq

inductive Op where
  | validate | file | estimate | rank | loop | compare | pop | goal
  | enumerate | price | add | best | key | count
  deriving DecidableEq

inductive Program (N L : Type) where
  | stop (why : Stop)
  | tick (op : Op) (next : Program N L)
  | publish (w : Witness N L) (next : Program N L)

def charge (op : Op) : Nat → Program N L → Program N L
  | 0, p => p
  | n + 1, p => .tick op (charge op n p)

structure Book (N L : Type) where
  best : Option (Witness N L) := none
  seen : List (List L) := []

structure Config where
  cap : Option Nat
  improvement : Nat
  defaultCost : Nat

variable [DecidableEq L] (cfg : Config)

def record (b : Book N L) (w : Witness N L) : Book N L :=
  ⟨better b.best w, if cfg.cap.isSome then b.seen.insert (key w) else []⟩

def capped (b : Book N L) := cfg.cap.any fun k => decide (k ≤ b.seen.length)

def compete (b : Book N L) (w : Witness N L) (next : Program N L) : Program N L :=
  let updated := record cfg b w
  let done := if capped cfg updated then .stop .cap
    else if cfg.improvement = 0 then .stop .improvement else next
  let publish := Program.publish w done
  .tick .best (if cfg.cap.isSome then
    charge .key (b.seen.length + 1) (.tick .count publish) else publish)

structure Search (N L : Type) where
  model : Model N L
  root : N
  horizon : Nat
  children : N → List (L × N)
  goal : N → Bool
  estimate : Entry N L → Nat
  validationWork : Nat
  goalWork : N → Nat
  expansionWork : N → Nat

variable (s : Search N L)

structure Exact : Prop where
  edges : ∀ n a y, (a, y) ∈ s.children n ↔ s.model.edge n a y
  goals : ∀ n, s.goal n ↔ s.model.goal n

def rank (x : Entry N L) := x.paid + s.estimate x * cfg.defaultCost

/-- A stable sort makes the position among ties the filing serial. -/
def order (xs : List (Entry N L)) :=
  xs.mergeSort fun x y => decide (rank cfg s x ≤ rank cfg s y)

omit [DecidableEq L] in
theorem order_perm (xs : List (Entry N L)) : (order cfg s xs).Perm xs :=
  List.mergeSort_perm _ _

def children (x : Entry N L) :=
  if x.left = 0 then [] else (s.children x.node).map (extend s.model x)

def bound (b : Book N L) (xs : List (Entry N L)) :=
  b.best.any fun w => xs.all fun x => decide (w.2 ≤ x.paid)

def file (p : Program N L) : Program N L := .tick .estimate (.tick .rank (.tick .file p))

def expand (x : Entry N L) (p : Program N L) : Program N L :=
  if x.left = 0 then p else
    charge .enumerate (s.expansionWork x.node + 1)
      ((s.children x.node).foldr (fun _ r => .tick .loop (.tick .price (.tick .add (file r)))) p)

/-- The finite tree size is a termination measure, independent of the charged operations. -/
def size : Nat → N → Nat
  | 0, _ => 1
  | h + 1, n => ((s.children n).map fun e => size h e.2).sum + 1

def pending (xs : List (Entry N L)) := (xs.map fun x => size s x.left x.node).sum

omit [DecidableEq L] in
theorem pending_children (x : Entry N L) :
    pending s (children s x) + 1 = size s x.left x.node := by
  cases x with
  | mk n t c h => cases h <;> simp [pending, children, extend, size, Function.comp_def]

omit [DecidableEq L] in
theorem smaller {xs rest : List (Entry N L)} {x : Entry N L}
    (eq : order cfg s xs = x :: rest) :
    pending s rest < pending s xs ∧ pending s (rest ++ children s x) < pending s xs := by
  have perm := order_perm cfg s xs
  rw [eq] at perm
  have sum : pending s (x :: rest) = pending s xs := (perm.map _).sum_eq
  rw [← sum]
  have same : pending s (rest ++ children s x) = pending s rest + pending s (children s x) := by
    simp [pending]
  rw [same]
  change pending s rest < size s x.left x.node + pending s rest ∧
    _ < size s x.left x.node + pending s rest
  rw [← pending_children s x]
  omega

def loop (xs : List (Entry N L)) (b : Book N L) : Program N L :=
    match _eq : order cfg s xs with
    | [] => .stop .empty
    | x :: rest =>
      .tick .loop (charge .compare (if b.best.isSome then xs.length else 0)
        (if bound b xs then .stop .bound else
          .tick .pop (charge .goal (s.goalWork x.node + 1)
            (if s.goal x.node then
              let w := (x.path, x.paid)
              compete cfg b w (loop rest (record cfg b w))
            else expand s x (loop (rest ++ children s x) b)))))
termination_by pending s xs
decreasing_by
  · exact (smaller cfg s _eq).1
  · exact (smaller cfg s _eq).2

def program : Program N L :=
  let xs := [start s.root s.horizon]
  charge .validate (s.validationWork + 1) (file (loop cfg s xs {}))

end Planning.Guided

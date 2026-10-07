/-
  D4.5 meter regressions: Lean examples evaluating the counted work of the
  C-D2.7 and C-D2.8 walks and of the C-D2.6 effect and vocabulary scans, at
  one unit per visited identity and per inspected effect, and the metered
  repair at budgets that run out before, inside, and after a Reparent walk.
-/
import L0.Enumeration

namespace L0.MeterTests

inductive MRel | containment | link deriving DecidableEq

instance : Fintype MRel :=
  ⟨({MRel.containment, MRel.link} : Finset MRel), by intro x; cases x <;> decide⟩

inductive MComp | idc | marker | c0 deriving DecidableEq

inductive MPrm | p deriving DecidableEq

/-! ## 1. A Reparent repair charges each dead identity it walks through

Identities `1` through `k + 2` are live and `link` steps from each of `1`
through `k + 1` to the next. Destroying `2` through `k + 1` leaves `1` with a
dead `link` target, which Reparent follows through the `k` dead identities to
the survivor `k + 2`. The slot costs one read of `P*`, one survival test, and
the walk: two units per dead identity and one for the survivor, `2k + 3` in
all. -/

def chainO (k : Nat) : Observation MRel MComp where
  live := Finset.Icc 1 (k + 2)
  relTarget := fun r s => if r = MRel.link ∧ 1 ≤ s ∧ s ≤ k + 1 then some (s + 1) else none
  componentRead := fun _ _ => false
  containment := MRel.containment
  marker := MComp.marker

def chainEs (k : Nat) : List (ResolvedEffect MRel MComp MPrm) :=
  (List.range' 2 k).map ResolvedEffect.destroy

def chainCand (k : Nat) : Candidate MRel MComp := ⟨(chainO k).relTarget, fun _ _ => false⟩

/-- `link` repairs by Reparent; Containment detaches. -/
def chainMt : MRel → RelMeta
  | MRel.link => { cascade := Cascade.reparent, acyclic := true }
  | MRel.containment => { cascade := Cascade.detach, acyclic := true }

def chainRels : List MRel := [MRel.containment, MRel.link]

theorem closure3 :
    closureC chainMt MComp.idc (chainEs 3) (chainO 3) ∅ (chainCand 3) = {2, 3, 4} := by
  decide

theorem live3 : liveC chainMt MComp.idc (chainEs 3) (chainO 3) ∅ (chainCand 3) = {1, 5} := by
  decide

theorem closure4 :
    closureC chainMt MComp.idc (chainEs 4) (chainO 4) ∅ (chainCand 4) = {2, 3, 4, 5} := by
  decide

theorem live4 : liveC chainMt MComp.idc (chainEs 4) (chainO 4) ∅ (chainCand 4) = {1, 6} := by
  decide

/-- Three dead identities: the slot costs `2 * 3 + 3`. -/
example : repairTargetC chainMt (chainCand 3).relStar
    (closureC chainMt MComp.idc (chainEs 3) (chainO 3) ∅ (chainCand 3))
    (liveC chainMt MComp.idc (chainEs 3) (chainO 3) ∅ (chainCand 3)) MRel.link 1 =
      (9, some 5) := by
  rw [closure3, live3]
  decide

/-- Four dead identities: the slot costs `2 * 4 + 3`. -/
example : repairTargetC chainMt (chainCand 4).relStar
    (closureC chainMt MComp.idc (chainEs 4) (chainO 4) ∅ (chainCand 4))
    (liveC chainMt MComp.idc (chainEs 4) (chainO 4) ∅ (chainCand 4)) MRel.link 1 =
      (11, some 6) := by
  rw [closure4, live4]
  decide

/-- The candidate's whole repair: the walk's `2k + 3`, one unit per survivor
slot iterated, and one read and one unit for each of the three other slots,
`2k + 10` in all; it grows by two per dead identity. -/
example : repairWork MComp.idc chainRels MRel.containment MRel.containment (chainEs 3)
    chainMt (chainO 3) ∅ (chainCand 3) = 16 := by
  decide

example : repairWork MComp.idc chainRels MRel.containment MRel.containment (chainEs 4)
    chainMt (chainO 4) ∅ (chainCand 4) = 18 := by
  decide

/-! ## 2. A budget that runs out inside the walk is exhausted

The slot of section 1 with three dead identities costs 9: 2 before the walk
and 7 in it. -/

abbrev mOps : Ops Unit Unit (Meter Unit) := meterOps

/-- The reads before the walk and three of its seven units: exhausted. -/
example : repairTargetM mOps chainMt (chainCand 3).relStar {2, 3, 4} {1, 5} MRel.link 1
    (2 + 3) = .error .exhausted := rfl

/-- One unit short of the full work: exhausted. -/
example : repairTargetM mOps chainMt (chainCand 3).relStar {2, 3, 4} {1, 5} MRel.link 1 8 =
    .error .exhausted := rfl

/-- One unit more than the full work: the uncut outcome with one unit left. -/
example : repairTargetM mOps chainMt (chainCand 3).relStar {2, 3, 4} {1, 5} MRel.link 1 10 =
    .ok (some 5, 1) := rfl

/-- The one call `tabStep`'s count makes for the slot meters the same way. -/
example : mOps.call ⟨(repairTargetC chainMt (chainCand 3).relStar
      (closureC chainMt MComp.idc (chainEs 3) (chainO 3) ∅ (chainCand 3))
      (liveC chainMt MComp.idc (chainEs 3) (chainO 3) ∅ (chainCand 3)) MRel.link 1).1,
    .ok (repairTargetC chainMt (chainCand 3).relStar
      (closureC chainMt MComp.idc (chainEs 3) (chainO 3) ∅ (chainCand 3))
      (liveC chainMt MComp.idc (chainEs 3) (chainO 3) ∅ (chainCand 3)) MRel.link 1).2⟩
      (2 + 3) = .error .exhausted := by
  rw [repairTarget_atomic, closure3, live3]
  rfl

/-! ## 3. An effect scan charges only the effects it inspects

The mention test of slot `(link, 3)` stops at the second of four effects. -/

def scanEs : List (ResolvedEffect MRel MComp MPrm) :=
  [.setRelation 1 MRel.link 2, .clearRelation 3 MRel.link, .destroy 4, .create MPrm.p]

/-- `link` is the forward-component alias of `c0`. -/
def aliasL : MRel → Option MComp
  | MRel.link => some MComp.c0
  | MRel.containment => none

/-- The scan stops at the effect naming the slot: two units. -/
example : mentionsRelC aliasL scanEs MRel.link 3 = (2, true) := by decide

/-- An unmentioned slot inspects every effect. -/
example : mentionsRelC aliasL scanEs MRel.link 9 = (4, false) := by decide

/-- Stepwise, one unit pays for the first effect only, and two reach the
short circuit with nothing left. -/
example : mOps.anyM (scanEs.map fun ef => (1, mentionsRel aliasL MRel.link 3 ef)) 1 =
    .error .exhausted := rfl

example : mOps.anyM (scanEs.map fun ef => (1, mentionsRel aliasL MRel.link 3 ef)) 2 =
    .ok (true, 0) := rfl

/-- The ordinary-component test stops at the `Id` comparison for `Id`, scans
both relations for `marker`, and stops at the alias `link` for `c0`. -/
example : ordinaryCompC MComp.idc aliasL chainRels MComp.idc = (1, false) := by decide

example : ordinaryCompC MComp.idc aliasL chainRels MComp.marker = (3, true) := by decide

example : ordinaryCompC MComp.idc aliasL chainRels MComp.c0 = (3, false) := by decide

end L0.MeterTests

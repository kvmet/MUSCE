/-
  D4.5 meter regressions: Lean examples evaluating the counted work of the
  C-D2.7 and C-D2.8 walks and of the C-D2.6 effect and vocabulary scans, at
  one unit per visited identity and per inspected effect, the metered repair
  at budgets that run out before, inside, and after a Reparent walk, and the
  C-D2.7 worklist at budgets that run out inside and after it, the reads of
  every prefix walk of a bounded acyclicity test, table construction
  charged its slot values and one choice per open slot, exhausted inside a
  table before its consumer runs, a frame-pinned table that costs its slot
  values where every slot over `None ∪ U` exhausts the same budget, input labels built one charged choice at a time,
  exhausted inside a label before its applicability leaf runs, and D4.8's
  Create-order scan, canonical frontier, and bindings against C-D3.9's full
  frontiers and bindings.
-/
import L0.Reduced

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

/-! ## 4. The death closure charges its worklist, linearly in the chain

Identities `1` through `6` are live and `link`, a DespawnSources relation
here, steps from each of `1` through `5` to the next. Destroying `k + 1`
kills the chain of its `k` predecessors. The roots cost 13: one unit and a
one-effect root scan for each of the six identities, and one push. Each of
the `k + 1` pops costs 9: the pop, two relation tests, and six reads of
`link`; each of the `k` predecessors found adds a membership test and a
push. The closure costs `11k + 22`. -/

def dsO : Observation MRel MComp where
  live := [1, 2, 3, 4, 5, 6].toFinset
  relTarget := fun r s => if r = MRel.link ∧ 1 ≤ s ∧ s ≤ 5 then some (s + 1) else none
  componentRead := fun _ _ => false

def dsEs (k : Nat) : List (ResolvedEffect MRel MComp MPrm) := [.destroy (k + 1)]

def dsCand : Candidate MRel MComp := ⟨dsO.relTarget, fun _ _ => false⟩

/-- `link` despawns its sources; Containment detaches. -/
def dsMt : MRel → RelMeta
  | MRel.link => { cascade := Cascade.despawnSources, acyclic := true }
  | MRel.containment => { cascade := Cascade.detach, acyclic := true }

theorem dsSort : (Uset dsO ∅).sort (· ≤ ·) = [1, 2, 3, 4, 5, 6] := by
  rw [show Uset dsO ∅ = [1, 2, 3, 4, 5, 6].toFinset by decide]
  exact (List.toFinset_sort _ (by decide)).mpr (by decide)

example : closureC dsMt MComp.idc (dsEs 3) dsO ∅ dsCand = {1, 2, 3, 4} := by decide

/-- Chains of one to four predecessors: 33, 44, 55, 66. -/
example : closureWork MComp.idc chainRels dsMt (dsEs 1) dsO ∅ dsCand = 33 := by
  rw [closureWork, dsSort]; decide

example : closureWork MComp.idc chainRels dsMt (dsEs 2) dsO ∅ dsCand = 44 := by
  rw [closureWork, dsSort]; decide

example : closureWork MComp.idc chainRels dsMt (dsEs 3) dsO ∅ dsCand = 55 := by
  rw [closureWork, dsSort]; decide

example : closureWork MComp.idc chainRels dsMt (dsEs 4) dsO ∅ dsCand = 66 := by
  rw [closureWork, dsSort]; decide

/-- The chain of three, charged step by step: the roots and the first pop
cost 24, so a budget of 30 runs out inside the second pop. -/
example : closureWLM mOps MComp.idc chainRels dsMt (dsEs 3) [1, 2, 3, 4, 5, 6]
    dsCand.relStar 30 = .error .exhausted := rfl

/-- One unit short of the full work: exhausted. -/
example : closureWLM mOps MComp.idc chainRels dsMt (dsEs 3) [1, 2, 3, 4, 5, 6]
    dsCand.relStar 54 = .error .exhausted := rfl

/-- One unit more than the full work: the closure with one unit left. -/
example : (closureWLM mOps MComp.idc chainRels dsMt (dsEs 3) [1, 2, 3, 4, 5, 6]
    dsCand.relStar 56).map (fun p => (decide (p.1 = {1, 2, 3, 4}), p.2)) = .ok (true, 1) :=
  rfl

/-- The one call `tabStep`'s count makes for the closure meters the same way. -/
example : mOps.call ⟨closureWork MComp.idc chainRels dsMt (dsEs 3) dsO ∅ dsCand,
    .ok (closureC dsMt MComp.idc (dsEs 3) dsO ∅ dsCand)⟩ 30 = .error .exhausted := by
  rw [closureWork, ← closureWL_snd MComp.idc (rels := chainRels) (fun r => by cases r <;> decide),
    closureWL_atomic,
    dsSort]
  rfl

/-! ## 5. An acyclicity test charges the reads of every prefix walk

Identities `1`, `2`, `3` are live and Containment steps from `1` to `2` and
from `2` to `3`. The bounded acyclicity test of `e` decides
`nth f n e ≠ some e` for each `1 ≤ n ≤ 3`, and each prefix walk reads anew.
From `1` the walks read 1, 2, and 3 slots (6 reads); from `2`, 1, 2, and 2,
since the walk ends after `3` (5); from `3`, one read each (3). The three
identities' tests read 14 slots, where one walk of at most 3 reads per
identity would charge 9. -/

def cyc3O : Observation MRel MComp where
  live := {1, 2, 3}
  relTarget := fun r s => if r = MRel.containment ∧ 1 ≤ s ∧ s ≤ 2 then some (s + 1) else none
  componentRead := fun _ _ => false

example : cycleReads (cyc3O.containerOf MRel.containment) 3 1 = 6 := by decide

example : cycleReads (cyc3O.containerOf MRel.containment) 3 2 = 5 := by decide

example : cycleReads (cyc3O.containerOf MRel.containment) 3 3 = 3 := by decide

/-- The reads D4.1 validation charges for the containment test (`validReads`). -/
example : (([1, 2, 3] : List Entity).map
    (cycleReads (cyc3O.containerOf MRel.containment) 3)).sum = 14 := by decide

/-- The checks a candidate's validation charges for the same test
(`validTabChecks`): one unit per prefix length and its reads, `9 + 14`. -/
example : (([1, 2, 3] : List Entity).map fun e =>
    (allC (cycleChecks (cyc3O.containerOf MRel.containment) 3 e)).1).sum = 23 := by decide

/-! ## 6. A table is built one charged choice per open slot

Identity `1` is live with no relation targets. The effects Create one new
subject, `2`, and set `c0`, the forward-component alias of `link`, at `1` and
at `2`. Over `U = {1, 2}` with no component slots, the frame pins
`containment` at `1` to `none`, and the new subject `2` starts empty, so
`containment` at `2` is `none`. The presence pins open `link` at `1` and at
`2` over `1` and `2`. The slot values cost one unit per slot, one per effect
scanned for its pins, and one read of `O` per frame-pinned slot:
`5 + 4 + 4 + 4 = 17`. A pinned slot takes its value without a choice, so the
two open slots cost `2 + 2 * 2 = 6` choices for 4 tables, `23` in all, and
the first table is complete at `17 + 1 + 1 = 19`. -/

theorem sort12 : ({1, 2} : Finset Entity).sort (· ≤ ·) = [1, 2] := by
  rw [show ({1, 2} : Finset Entity) = [1, 2].toFinset by decide]
  exact (List.toFinset_sort _ (by decide)).mpr (by decide)

theorem finList12 : finList ({1, 2} : Finset Entity) = [⟨1, by decide⟩, ⟨2, by decide⟩] := by
  refine List.map_injective_iff.mpr Subtype.val_injective ?_
  have h : (finList ({1, 2} : Finset Entity)).map Subtype.val =
      ({1, 2} : Finset Entity).sort (· ≤ ·) := by
    simp only [finList, List.map_map]
    exact List.attach_map_subtype_val _
  rw [h, sort12]
  rfl

/-- No relation is the forward-component alias of a component. -/
def noAlias : MRel → Option MComp := fun _ => none

def newO : Observation MRel MComp where
  live := {1}
  relTarget := fun _ _ => none
  componentRead := fun _ _ => false

def newEs : List (ResolvedEffect MRel MComp MPrm) :=
  [.create MPrm.p, .setComponent 1 MComp.c0, .setComponent 2 MComp.c0]

/-- The counted slot values of section 6 (`relValsC`, `compValsC`). -/
def relV6 := relValsC aliasL newEs newO {1, 2}

def compV6 (c : MComp) (s : (∅ : Finset Entity)) : Nat × List Bool :=
  compValsC MComp.idc aliasL chainRels newEs newO {1, 2} c s

/-- A consumer that raises an error when it is reached. -/
def failK : Unit → Tabulated MRel MComp ({1, 2} : Finset Entity) ∅ → Meter Unit Unit :=
  fun _ _ => mOps.call ⟨0, .error ()⟩

/-- Eighteen units pay for the slot values and the first open slot's choice:
exhausted inside the first table's construction, before the consumer runs. -/
example : mOps.tabsM chainRels [] {1, 2} ∅ relV6 compV6 failK () 18 = .error .exhausted := by
  simp only [Ops.tabsM, relV6, relValsC, relVals, finList12]
  rfl

/-- Nineteen units complete the first table, and the consumer raises its error. -/
example : mOps.tabsM chainRels [] {1, 2} ∅ relV6 compV6 failK () 19 = .error (.err ()) := by
  simp only [Ops.tabsM, relV6, relValsC, relVals, finList12]
  rfl

/-- A consumer that counts the tables it receives. -/
def countK : Nat → Tabulated MRel MComp ({1, 2} : Finset Entity) ∅ → Meter Unit Nat :=
  fun n _ => mOps.ret (n + 1)

/-- All 4 tables cost 23 units: one unit short is exhausted, and the full
work counts every table. -/
example : mOps.tabsM chainRels [] {1, 2} ∅ relV6 compV6 countK 0 22 = .error .exhausted := by
  simp only [Ops.tabsM, relV6, relValsC, relVals, finList12]
  rfl

example : mOps.tabsM chainRels [] {1, 2} ∅ relV6 compV6 countK 0 23 = .ok (4, 0) := by
  simp only [Ops.tabsM, relV6, relValsC, relVals, finList12]
  rfl

/-! ## 7. An input label is built one charged choice at a time

Affordance `a1` has two inputs with two and three choices, and `a2`'s mode is
not admitted. The label generator charges one unit per affordance and one for
its mode test, then one before each input choice of `a1`, so the first
complete label costs 4 and all six labels cost `(2 + 2 + 6) + 2 = 12`. -/

inductive MAff | a1 | a2 deriving DecidableEq

def admittedM : MAff → Bool
  | MAff.a1 => true
  | MAff.a2 => false

def choicesM : MAff → List (List (PlanArgument MPrm))
  | MAff.a1 => [[.known 1, .known 2], [.known 3, .resultRef 0 MPrm.p, .resultRef 1 MPrm.p]]
  | MAff.a2 => [[.known 1]]

/-- A leaf that raises an error when a completed label reaches it. -/
def failLeaf : Unit → PlannedAction MAff MPrm → Meter Unit Unit :=
  fun _ _ => mOps.call ⟨0, .error ()⟩

/-- Three units pay for `a1`, its mode test, and its first input's choice:
exhausted inside the first label's construction, before the leaf runs. -/
example : mOps.labelsM [MAff.a1, MAff.a2] admittedM choicesM failLeaf () 3 =
    .error .exhausted := rfl

/-- Four units complete the first label, and the leaf raises its error. -/
example : mOps.labelsM [MAff.a1, MAff.a2] admittedM choicesM failLeaf () 4 =
    .error (.err ()) := rfl

/-- A leaf that counts the labels it receives. -/
def countLeaf : Nat → PlannedAction MAff MPrm → Meter Unit Nat :=
  fun n _ => mOps.ret (n + 1)

/-- One unit short of the full work: exhausted. -/
example : mOps.labelsM [MAff.a1, MAff.a2] admittedM choicesM countLeaf 0 11 =
    .error .exhausted := rfl

/-- One unit more than the full work: all six labels with one unit left. -/
example : mOps.labelsM [MAff.a1, MAff.a2] admittedM choicesM countLeaf 0 13 =
    .ok (6, 1) := rfl

/-! ## 8. D4.8 charges only the Create-order scan, the canonical frontier, and bindings

A label declares the result slots `made` and `kept`, and its schema's two
effects Create `made` and destroy the actor. The result domain is `{1, 2}`,
the frontier is `2`, and `M = 4`. C-D3.9 charges one unit per frontier choice
among `2, 3, 4` and six per frontier for the bindings (two choices for `made`,
then two for `kept` after each), `3 * 7 = 21` units for 12 bindings. D4.8
charges one unit per effect scanned for the Create order `[made]`, one for the
canonical frontier `3`, and two for `kept`'s choices, `2 + 1 + 2 = 5` units
for 2 bindings, each with `made` at `2`. -/

inductive CPrm | made | kept deriving DecidableEq

/-- The label's schema: two effects, Creating only `made`. -/
def σ8 : Schema MRel MComp CPrm MAff Unit :=
  { ctx := { inputs := ∅, results := {CPrm.made, CPrm.kept}, rels := ∅, comps := ∅,
             U := {1, 2} },
    inputOrder := [], resultOrder := [CPrm.made, CPrm.kept],
    mode := ResolutionMode.deterministic, gate := fun _ _ _ => true,
    guards := [], guardMasks := [], guardReasons := [],
    effectList := [Effect.create CPrm.made, Effect.destroy Term.actor] }

theorem order8 : σ8.createOrderC = (2, [CPrm.made]) := rfl

def sc8 : Scope MRel MComp CPrm MAff := ⟨0, ∅, ∅, {1, 2}, ∅, 4⟩

theorem sort8 : sc8.resultDom.sort (· ≤ ·) = [1, 2] := sort12

/-- A consumer that counts the bindings it receives. -/
def countB : Entity → Nat → (CPrm → Entity) → Meter Unit Nat :=
  fun _ n _ => mOps.ret (n + 1)

/-- C-D3.9's frontier choices and bindings: one unit short of 21 is
exhausted, and 21 units reach all 12 bindings. -/
example : mOps.frontierBetaM sc8 2 [CPrm.made, CPrm.kept] countB 0 20 = .error .exhausted := by
  simp only [Ops.frontierBetaM, Ops.betaM, sort8]
  rfl

example : mOps.frontierBetaM sc8 2 [CPrm.made, CPrm.kept] countB 0 21 = .ok (12, 0) := by
  simp only [Ops.frontierBetaM, Ops.betaM, sort8]
  rfl

/-- D4.8's Create-order scan, canonical frontier, and bindings: one unit
short of 5 is exhausted, and 5 units reach both bindings. -/
example : mOps.canonBetaM sc8 2 [CPrm.made, CPrm.kept] σ8.createOrderC countB 0 4 =
    .error .exhausted := by
  simp only [Ops.canonBetaM, order8, Ops.betaM, sort8]
  rfl

example : mOps.canonBetaM sc8 2 [CPrm.made, CPrm.kept] σ8.createOrderC countB 0 5 =
    .ok (2, 0) := by
  simp only [Ops.canonBetaM, order8, Ops.betaM, sort8]
  rfl

/-- A consumer that records the frontier and the two slot values. -/
def recordB : Entity → List (Entity × Entity × Entity) → (CPrm → Entity) →
    Meter Unit (List (Entity × Entity × Entity)) :=
  fun F' acc β => mOps.ret (acc ++ [(F', β CPrm.made, β CPrm.kept)])

/-- The canonical frontier is `3`, `made` takes the slot `2`, and `kept`
ranges over the result domain. -/
example : mOps.canonBetaM sc8 2 [CPrm.made, CPrm.kept] σ8.createOrderC recordB [] 5 =
    .ok ([(3, 2, 1), (3, 2, 2)], 0) := by
  simp only [Ops.canonBetaM, order8, Ops.betaM, sort8]
  rfl

/-! ## 9. A frame-pinned table costs its slot values, not the choices

Identities `1`, `2`, and `3` are live, `link` steps from `1` to `2` and from
`2` to `3`, and the effect list is empty. Over `U = {1, 2, 3}` every one of
the six relation slots is pinned by the frame, so the one table costs two
units per slot, `12` in all. Enumerating every slot over `none` and `U`
costs `4 + 16 + 64 + 256 + 1024 + 4096 = 5460` choices for 4096 tables, and
the same 12 units are exhausted after 6 tables. -/

theorem sort123 : ({1, 2, 3} : Finset Entity).sort (· ≤ ·) = [1, 2, 3] := by
  rw [show ({1, 2, 3} : Finset Entity) = [1, 2, 3].toFinset by decide]
  exact (List.toFinset_sort _ (by decide)).mpr (by decide)

theorem finList123 : finList ({1, 2, 3} : Finset Entity) =
    [⟨1, by decide⟩, ⟨2, by decide⟩, ⟨3, by decide⟩] := by
  refine List.map_injective_iff.mpr Subtype.val_injective ?_
  have h : (finList ({1, 2, 3} : Finset Entity)).map Subtype.val =
      ({1, 2, 3} : Finset Entity).sort (· ≤ ·) := by
    simp only [finList, List.map_map]
    exact List.attach_map_subtype_val _
  rw [h, sort123]
  rfl

def frameO : Observation MRel MComp where
  live := {1, 2, 3}
  relTarget := fun r s => if r = MRel.link ∧ s < 3 then some (s + 1) else none
  componentRead := fun _ _ => false

def relV9 := relValsC (Prm := MPrm) noAlias [] frameO {1, 2, 3}

def compV9 (c : MComp) (s : (∅ : Finset Entity)) : Nat × List Bool :=
  compValsC (Prm := MPrm) MComp.idc noAlias chainRels [] frameO {1, 2, 3} c s

def countK9 : Nat → Tabulated MRel MComp ({1, 2, 3} : Finset Entity) ∅ → Meter Unit Nat :=
  fun n _ => mOps.ret (n + 1)

/-- One unit short of the slot values is exhausted, and 12 units reach the
one table. -/
example : mOps.tabsM chainRels [] {1, 2, 3} ∅ relV9 compV9 countK9 0 11 =
    .error .exhausted := by
  simp only [Ops.tabsM, relV9, relValsC, relVals, finList123]
  rfl

example : mOps.tabsM chainRels [] {1, 2, 3} ∅ relV9 compV9 countK9 0 12 = .ok (1, 0) := by
  simp only [Ops.tabsM, relV9, relValsC, relVals, finList123]
  rfl

/-- Every relation slot over `none` and `U`, one charged choice before each
value (`Ops.funsM`): 12 units are exhausted. -/
example : mOps.funsM none (none :: (finList ({1, 2, 3} : Finset Entity)).map some)
    (fun n (_ : MRel × ({1, 2, 3} : Finset Entity) → Option ({1, 2, 3} : Finset Entity)) =>
      mOps.ret (n + 1))
    (chainRels.flatMap fun r => (finList ({1, 2, 3} : Finset Entity)).map fun s => (r, s))
    id 0 12 = .error .exhausted := by
  simp only [finList123]
  rfl

end L0.MeterTests

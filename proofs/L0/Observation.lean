/-
  The observed state of the planning model, formalizing C-D1.3
  (`docs/proofs/affordance-planning/01-language-and-domains.md`) and the
  structural vocabulary of C-D2.2. The relation and component vocabularies are
  abstract finite types (approved representation: the registry supplies finite
  sets of identifiers); every numeric identity is below `maxIdentity` in the
  allocation sections, while the observation itself imposes no frontier.

  A disagreement between these definitions and
  `docs/proofs/affordance-planning/` is a bug in this file; the specification
  is ground truth.
-/
import Mathlib

/-! # Observations (C-D1.3) -/

namespace L0

/-- Entity identities, as opaque indices (C-D1.1). -/
abbrev Entity := Nat

/-- `M = 2^64 - 1`, the top of the identity space (C-D3.4). -/
def maxIdentity : Entity := 2^64 - 1

/-- The identity space `I = {0, ..., M}` as a finite set (C-D3.10). -/
def identities : Finset Entity := Finset.Icc 0 maxIdentity

/-- The cascade policy of a relation kind, mirroring `musce_core::Cascade`. -/
inductive Cascade where
  | despawnSources
  | reparent
  | detach
  deriving BEq, DecidableEq

/-- Native relation metadata (C-D2.2): cascade policy and registered
acyclicity. -/
structure RelMeta where
  cascade : Cascade
  acyclic : Bool
  deriving BEq

/-- The native descriptors (C-D2.2, C-D1.3): the identity component, each
relation's alias component, the Controls and Focus relations, the containment
relation and the locus-marker component, and each relation's metadata.
Containment is one of the relation reads and the marker one of the component
reads; the derived `Loc` read follows the one and tests the other. -/
structure Native (R C : Type) where
  idComp : C
  alias_of : R → Option C
  controls : R
  focus : R
  containment : R
  marker : C
  mt : R → RelMeta

/--
The observation `O` of C-D1.3. Relation targets and component reads are total
functions on all identities; `Valid` below restricts them: a nonlive source has
no target, and a nonlive subject has no component. `locus`, the `Id` read, and
relation forward-components are *derived* reads, not slots.
-/
structure Observation (R C : Type) where
  live : Finset Entity
  relTarget : R → Entity → Option Entity
  componentRead : C → Entity → Bool

variable {cont : R} {mark : C}

/-- The strict container of an entity: its target in the containment
relation `cont`. -/
def Observation.containerOf (O : Observation R C) (cont : R) (e : Entity) :
    Option Entity :=
  O.relTarget cont e

/-- Every relation target is live: `R_r : I -> Option(L)`. -/
def Observation.liveTargets (O : Observation R C) : Prop :=
  ∀ r e t, O.relTarget r e = some t → t ∈ O.live

/-- A nonlive source has no target. -/
def Observation.deadSourceReads (O : Observation R C) : Prop :=
  ∀ r e, e ∉ O.live → O.relTarget r e = none

/-- A nonlive subject has no component. -/
def Observation.deadComponentReads (O : Observation R C) : Prop :=
  ∀ c e, e ∉ O.live → ¬ O.componentRead c e

/-- Reachability along a functional target map: a nonempty directed walk. -/
inductive GraphReach (f : Entity → Option Entity) : Entity → Entity → Prop where
  | edge {a b} (h : f a = some b) : GraphReach f a b
  | trans {a b c} (hab : GraphReach f a b) (hbc : GraphReach f b c) : GraphReach f a c

/-- A functional graph is acyclic when no identity reaches itself. -/
def GraphAcyclic (f : Entity → Option Entity) : Prop := ∀ e, ¬ GraphReach f e e

/-- Containment is acyclic: the containment case of registered acyclicity. -/
def Observation.containmentAcyclic (O : Observation R C) (cont : R) : Prop :=
  GraphAcyclic (O.relTarget cont)

/-- The read assumptions of C-D1.3 for the containment relation `cont`
(owned by the World, premise O1). -/
structure Observation.Valid (O : Observation R C) (cont : R) where
  liveTargets : O.liveTargets
  deadSource : O.deadSourceReads
  deadComponent : O.deadComponentReads
  acyclic : O.containmentAcyclic cont

/-- Every read at a nonlive identity is absent, so the observation is its
finite tables over `live`: the part of the read assumptions (O1) that ranges
over all identities. -/
def Observation.Supported (O : Observation R C) : Prop :=
  O.deadSourceReads ∧ O.deadComponentReads

theorem Observation.Valid.supported {O : Observation R C} (h : O.Valid cont) :
    O.Supported :=
  ⟨h.deadSource, h.deadComponent⟩

/-- C-D1.3: `C_Id(i)` equals membership in `L`. -/
def Observation.idCoherent (O : Observation R C) (idComp : C) : Prop :=
  ∀ i, O.componentRead idComp i = decide (i ∈ O.live)

/-- C-D1.3: a relation forward-component read equals whether its
corresponding `R_r(i)` is set. -/
def Observation.aliasCoherent (O : Observation R C) (alias_of : R → Option C) :
    Prop :=
  ∀ r c i, alias_of r = some c → O.componentRead c i = (O.relTarget r i).isSome

/-- C-D1.3 registered acyclicity, for every relation other than the
containment relation `cont`: each relation `mt` declares acyclic has no cycle
among its targets. Containment's acyclicity is `Valid.acyclic`. -/
def Observation.registeredAcyclic (O : Observation R C) (mt : R → RelMeta) (cont : R) :
    Prop :=
  ∀ r, (mt r).acyclic = true → r ≠ cont → GraphAcyclic (O.relTarget r)

/-- C-D1.3 Focus validity (C-D2.9): every set `Focus(s) = Some t` has `t ≠ s`
and Controls reaches `s` from `t` along a nonempty path, so `t` is a proper
Controls descendant of `s`. -/
def Observation.focusValid (O : Observation R C) (controls focus : R) : Prop :=
  ∀ s t, O.relTarget focus s = some t → t ≠ s ∧ GraphReach (O.relTarget controls) t s

/-- A coherent observation (C-D1.3, D4.1) for the native descriptors `N`: a
live set contained in `I` and the five native invariants. Live endpoints and
absent dead reads are `valid`'s `liveTargets`, `deadSource`, and
`deadComponent` (a nonlive subject has no locus by `locus`); derived-read
coherence is `idRead` and `forwardRead` (`locus` computes `Loc`); registered
acyclicity is `valid.acyclic` for containment and `acyclic` for the rest; Focus
validity is `focusValid`. `live ⊆ identities` stays out of `Valid` because
`map_valid` transports along an arbitrary `Entity ≃ Entity`, which need not
preserve it. -/
structure Observation.Coherent (N : Native R C) (O : Observation R C) : Prop where
  valid : O.Valid N.containment
  liveIdentities : O.live ⊆ identities
  idRead : O.idCoherent N.idComp
  forwardRead : O.aliasCoherent N.alias_of
  acyclic : O.registeredAcyclic N.mt N.containment
  focusValid : O.focusValid N.controls N.focus

theorem Observation.Coherent.supported {N : Native R C} {O : Observation R C}
    (h : O.Coherent N) : O.Supported :=
  h.valid.supported

/-- Every relation `N.mt` declares acyclic, containment included, has no
cycle in a coherent observation (C-D1.3 invariant 4). -/
theorem Observation.Coherent.regAcyclic {N : Native R C} {O : Observation R C}
    (h : O.Coherent N) {r : R} (hr : (N.mt r).acyclic = true) :
    GraphAcyclic (O.relTarget r) := by
  by_cases hc : r = N.containment
  · subst hc
    exact h.valid.acyclic
  · exact h.acyclic r hr hc

/-- C-D2.10 (Id row): between Id-coherent observations, the Id read of an
identity changes exactly when its liveness changes. -/
theorem Observation.idRead_frame {O O' : Observation R C} {idComp : C}
    (hO : O.idCoherent idComp) (hO' : O'.idCoherent idComp) (i : Entity) :
    O'.componentRead idComp i = O.componentRead idComp i ↔
      (i ∈ O'.live ↔ i ∈ O.live) := by
  rw [hO i, hO' i]
  exact decide_eq_decide

/-- C-D2.10 (relation-component row): between alias-coherent observations,
the forward-component read of `alias_of r = some c` changes exactly when the
set-ness of `R_r` changes. -/
theorem Observation.forwardRead_frame {O O' : Observation R C}
    {alias_of : R → Option C} (hO : O.aliasCoherent alias_of)
    (hO' : O'.aliasCoherent alias_of) {r : R} {c : C} (hr : alias_of r = some c)
    (i : Entity) :
    O'.componentRead c i = O.componentRead c i ↔
      (O'.relTarget r i).isSome = (O.relTarget r i).isSome := by
  rw [hO r c i hr, hO' r c i hr]

/--
The `n`-th strict containment ancestor of `e`, or `none` if the chain ends
before then. `ancestor 0 e = e`.
-/
def Observation.ancestor (O : Observation R C) (cont : R) : Nat → Entity → Option Entity
  | 0, e => some e
  | n + 1, e => (O.ancestor cont n e).bind (O.containerOf cont)

/--
`Loc(e) = Some(t)` in the sense of C-D1.3: `t` is a strict containment
ancestor, marked, and no nearer strict ancestor is marked.
-/
inductive IsFirstMarkedAncestor (cont : R) (mark : C) (O : Observation R C) :
    Entity → Entity → Prop where
  | intro {e t n} : O.ancestor cont (n + 1) e = some t → O.componentRead mark t →
      (∀ u m, m < n → O.ancestor cont (m + 1) e = some u → ¬ O.componentRead mark u) →
      IsFirstMarkedAncestor cont mark O e t

/--
The derived locus read `Loc : I -> Option(L)` (C-D1.3): the first marked
strict containment ancestor, computed with bounded fuel. The fuel is
`live.card`, which suffices for valid observations because every ancestor is
live and an acyclic functional chain on a finite live set cannot exceed it
(`locus_correct`). A nonlive subject has no strict ancestor and reads `none`.
-/
def Observation.locusAt (O : Observation R C) (cont : R) (mark : C) : Nat → Entity → Option Entity
  | 0, _ => none
  | fuel + 1, e =>
      match O.containerOf cont e with
      | none => none
      | some c => if O.componentRead mark c then some c else O.locusAt cont mark fuel c

/-- The derived locus read of C-D1.3. -/
def Observation.locus (O : Observation R C) (cont : R) (mark : C) (e : Entity) : Option Entity :=
  O.locusAt cont mark O.live.card e

/--
`t` is the first marked strict containment ancestor of `e`, found within the
first `n` steps of the containment walk.
-/
def FirstMarkedWithin (cont : R) (mark : C) (O : Observation R C) (n : Nat)
    (e t : Entity) : Prop :=
  ∃ m, m < n ∧ O.ancestor cont (m + 1) e = some t ∧ O.componentRead mark t ∧
    ∀ u k, k < m → O.ancestor cont (k + 1) e = some u → ¬ O.componentRead mark u

/-- The step equation of the locus walk, as a rewrite target that leaves the
recursive call intact. -/
theorem Observation.locusAt_succ (O : Observation R C) (fuel e) :
    O.locusAt cont mark (fuel + 1) e =
      match O.containerOf cont e with
      | none => none
      | some c => if O.componentRead mark c then some c else O.locusAt cont mark fuel c := rfl

theorem IsFirstMarkedAncestor_iff (O : Observation R C) (e t) :
    IsFirstMarkedAncestor cont mark O e t ↔ ∃ n, FirstMarkedWithin cont mark O n e t := by
  constructor
  · rintro ⟨han, hmt, hb⟩
    exact ⟨_, ⟨_, Nat.lt_add_one _, han, hmt, hb⟩⟩
  · rintro ⟨nN, m, _hmn, han, hmt, hb⟩
    exact ⟨han, hmt, fun u k hk => hb u k hk⟩

theorem Observation.ancestor_succ_eq (O : Observation R C) (n e) :
    O.ancestor cont (n + 1) e = (O.ancestor cont n e).bind (O.containerOf cont) := rfl

theorem Observation.ancestor_pos_eq_none (O : Observation R C) {e}
    (hc : O.containerOf cont e = none) : ∀ {k}, 0 < k → O.ancestor cont k e = none := by
  intro k hk
  cases k with
  | zero => exact absurd hk (by simp)
  | succ k =>
      cases k with
      | zero => exact hc
      | succ k' =>
          rw [ancestor_succ_eq,
            O.ancestor_pos_eq_none hc (show 0 < k' + 1 from by omega)]
          rfl

theorem Observation.ancestor_chain (O : Observation R C) {e c}
    (hc : O.containerOf cont e = some c) : ∀ k, O.ancestor cont (k + 1) e = O.ancestor cont k c
  | 0 => hc
  | k + 1 => by
      rw [ancestor_succ_eq, O.ancestor_chain hc k, ← ancestor_succ_eq]

/-- The bounded correctness of the fuel walk: `locusAt` returns exactly the
first marked ancestor within its fuel. No validity assumptions are needed;
both sides are bounded by the same fuel. -/
theorem locusAt_iff_firstWithin (O : Observation R C) :
    ∀ (n : Nat) e t, O.locusAt cont mark n e = some t ↔ FirstMarkedWithin cont mark O n e t := by
  intro n
  induction n with
  | zero =>
      intro e t
      unfold FirstMarkedWithin
      constructor
      · intro h; exact absurd h (by simp [Observation.locusAt])
      · rintro ⟨m, hm, _, _, _⟩; exact absurd hm (Nat.not_lt_zero _)
  | succ n ih =>
      intro e t
      unfold FirstMarkedWithin
      rw [Observation.locusAt_succ]
      rcases hc : O.containerOf cont e with _|c
      · dsimp only
        constructor
        · intro h; exact absurd h (by simp)
        · rintro ⟨m, _hm, ham, _, _⟩
          have hz : O.ancestor cont (m + 1) e = none :=
            O.ancestor_pos_eq_none hc (by omega)
          exact absurd (hz.symm.trans ham) (by rintro ⟨⟩)
      · dsimp only
        have h1 : O.ancestor cont 1 e = some c := hc
        by_cases hm : O.componentRead mark c
        · rw [if_pos hm]
          constructor
          · intro h
            cases h
            exact ⟨0, by omega, hc, hm, fun _ k hk => absurd hk (by omega)⟩
          · rintro ⟨m, _hm0, ham, hmt, hb⟩
            cases m with
            | zero => exact h1.symm.trans ham
            | succ m' => exact absurd hm (hb c 0 (by omega) h1)
        · rw [if_neg hm, ih c t]
          unfold FirstMarkedWithin
          constructor
          · -- A marked ancestor found from `c` within `n` steps is found from
            -- `e` one step later; level 1 of the `e` chain is the unmarked `c`.
            rintro ⟨m, _hm1, ham, hmt, hb⟩
            refine ⟨m + 1, by omega, ?_, hmt, fun u k hk hu => ?_⟩
            · rw [O.ancestor_chain hc (m + 1)]
              exact ham
            · by_cases hk0 : k = 0
              · subst hk0
                have hu1 : O.ancestor cont 1 e = some u := hu
                have hcw : c = u := Option.some_inj.mp (h1.symm.trans hu1)
                intro hmarked
                rw [← hcw] at hmarked
                exact hm hmarked
              · have hku : k = k - 1 + 1 := by omega
                rw [hku, O.ancestor_chain hc (k - 1 + 1)] at hu
                exact hb u (k - 1) (by omega) hu
          · -- A marked ancestor of `e` at level `m + 1` with `m >= 1` is that
            -- same entity at level `m` from the unmarked `c`.
            rintro ⟨m, _hm1, ham, hmt, hb⟩
            by_cases hm0 : m = 0
            · subst hm0
              have ham1 : O.ancestor cont 1 e = some t := ham
              have hct : c = t := Option.some_inj.mp (h1.symm.trans ham1)
              exact absurd (by rw [hct]; exact hmt) hm
            · refine ⟨m - 1, by omega, ?_, hmt, fun v k hk hv => ?_⟩
              · rw [← O.ancestor_chain hc (m - 1 + 1),
                  show m - 1 + 1 + 1 = m + 1 from by omega]
                exact ham
              · rw [← O.ancestor_chain hc (k + 1)] at hv
                exact hb v (k + 1) (by omega) hv

/-- Every level of a defined containment chain is defined. -/
theorem Observation.ancestor_defined (O : Observation R C) {n e t}
    (h : O.ancestor cont (n + 1) e = some t) :
    ∀ k, k ≤ n + 1 → ∃ v, O.ancestor cont k e = some v := by
  have aux : ∀ (j : Nat), ∀ m, ∀ {v}, O.ancestor cont (j + m) e = some v →
      ∃ w, O.ancestor cont j e = some w := by
    intro j m
    induction m with
    | zero => intro v hv; exact ⟨v, hv⟩
    | succ m ih =>
        intro v hv
        rw [show j + (m + 1) = (j + m) + 1 from by omega] at hv
        rw [ancestor_succ_eq] at hv
        cases h2 : O.ancestor cont (j + m) e with
        | none => exact absurd hv (by rw [h2]; simp)
        | some c =>
            obtain ⟨w, hw⟩ := ih h2
            exact ⟨w, hw⟩
  intro k hk
  exact aux k (n + 1 - k) (by
    have : k + (n + 1 - k) = n + 1 := by omega
    rw [this]; exact h)

/-- Distinct levels of a defined containment chain give distinct entities, by
acyclicity. -/
theorem Observation.ancestor_distinct (O : Observation R C) (hO : O.Valid cont) {n e}
    (hs : ∀ k, k ≤ n → ∃ v, O.ancestor cont k e = some v) :
    ∀ i j, i < j → j ≤ n → O.ancestor cont i e ≠ O.ancestor cont j e := by
  have reach : ∀ m, ∀ k, k ≤ n → k + m ≤ n → ∀ (x y : Entity),
      O.ancestor cont k e = some x → O.ancestor cont (k + m) e = some y → 1 ≤ m →
      GraphReach (O.containerOf cont) x y := by
    intro m
    induction m with
    | zero => intro k _ _ _ _ _ _ hm; omega
    | succ m ih =>
        intro k hk hn x y hx hy hm
        obtain ⟨d, hdk⟩ := hs (k + 1) (by omega)
        have hcd : O.containerOf cont x = some d := by
          rw [ancestor_succ_eq, hx] at hdk
          exact hdk
        rcases Nat.eq_zero_or_pos m with rfl | _
        · have hy' : O.ancestor cont (k + 1) e = some y := hy
          exact GraphReach.edge (hcd.trans (hdk.symm.trans hy'))
        · refine GraphReach.trans (GraphReach.edge hcd)
            (ih (k + 1) (by omega) (by omega) d y hdk ?_ (by omega))
          rw [show k + 1 + m = k + (m + 1) from by omega]
          exact hy
  intro i j hij hj heq
  obtain ⟨x, hx⟩ := hs i (by omega)
  obtain ⟨y, hy⟩ := hs j hj
  have hxy : x = y := by
    apply Option.some_inj.mp
    rw [← hx, ← hy]
    exact heq
  have hjm : O.ancestor cont (i + (j - i)) e = some y := by
    rw [show i + (j - i) = j from by omega]
    exact hy
  have : GraphReach (O.containerOf cont) y y :=
    hxy ▸ reach (j - i) i (by omega) (by omega) x y hx hjm (by omega)
  exact hO.acyclic _ this

/--
The fuel bound implements the spec's "first marked ancestor". Every strict
ancestor of a valid observation is live and pairwise distinct, so a chain of
`m + 2` levels fits below the live cardinality, which the fuel then covers.
-/
theorem locus_correct (O : Observation R C) (hO : O.Valid cont) (e t) :
    O.locus cont mark e = some t ↔ IsFirstMarkedAncestor cont mark O e t := by
  unfold Observation.locus
  rw [IsFirstMarkedAncestor_iff, locusAt_iff_firstWithin O]
  unfold FirstMarkedWithin
  constructor
  · rintro ⟨m, hm, ham, hmt, hb⟩
    exact ⟨_, m, hm, ham, hmt, hb⟩
  · rintro ⟨nN, m, hmN, ham, hmt, hb⟩
    have hs : ∀ k, k ≤ m + 1 → ∃ v, O.ancestor cont k e = some v :=
      O.ancestor_defined ham
    have hl : ∀ k, k ≤ m + 1 → ∃ v, O.ancestor cont k e = some v ∧ v ∈ O.live := by
      intro k hk
      obtain ⟨v, hv⟩ := hs k hk
      refine ⟨v, hv, ?_⟩
      cases k with
      | zero =>
          have he : e = v := Option.some_inj.mp hv
          rw [← he]
          by_contra hne
          obtain ⟨c, hc⟩ := hs 1 (by omega)
          have hce : O.containerOf cont e = some c := hc
          have hnone : O.containerOf cont e = none := hO.deadSource cont e hne
          exact absurd hce (by rw [hnone]; simp)
      | succ k' =>
          rw [O.ancestor_succ_eq (n := k')] at hv
          obtain ⟨d, hd⟩ := hs k' (by omega)
          rw [hd] at hv
          have hcd : O.containerOf cont d = some v := by simpa using hv
          exact hO.liveTargets cont d v hcd
    have hdistinct : ∀ {i j}, i ≤ m + 1 → j ≤ m + 1 →
        O.ancestor cont i e = O.ancestor cont j e → i = j := by
      intro i j hi hj hij
      rcases Nat.lt_trichotomy i j with hlt | heq | hgt
      · exact absurd hij (O.ancestor_distinct hO hs i j hlt (by omega))
      · exact heq
      · exact absurd hij.symm (O.ancestor_distinct hO hs j i hgt (by omega))
    have hcard : m + 2 ≤ O.live.card := by
      let f : Fin (m + 2) → Entity :=
        fun k => Classical.choose (hl k.1 (by omega))
      have hf : ∀ k : Fin (m + 2), O.ancestor cont k.1 e = some (f k) ∧ f k ∈ O.live :=
        fun k => Classical.choose_spec (hl k.1 (by omega))
      have hsub : Finset.image f Finset.univ ⊆ O.live := by
        intro x hx
        obtain ⟨k, _, rfl⟩ := Finset.mem_image.mp hx
        exact (hf k).2
      have hinj : Function.Injective f := by
        intro a b hab
        apply Fin.eq_of_val_eq
        exact hdistinct (by omega) (by omega)
          (((hf a).1.trans (congrArg some hab)).trans (hf b).1.symm)
      have hinjc : (Finset.image f Finset.univ).card = m + 2 := by
        rw [Finset.card_image_of_injective _ hinj, Finset.card_univ, Fintype.card_fin]
      rw [← hinjc]
      exact Finset.card_le_card hsub
    exact ⟨m, by omega, ham, hmt, hb⟩

/--
`Area(O, e)` (C-D2.3): `e` plus its containment descendants, each visited
child included, but no descent from a marked entity. A marked root contributes
only itself; a nested marker contributes its shell and shields its contents.
-/
inductive InArea (cont : R) (mark : C) : Observation R C → Entity → Entity → Prop where
  | root (O e) : InArea cont mark O e e
  | descend {O e c t} (hc : InArea cont mark O e c) (hct : O.containerOf cont t = some c)
      (hmark : ¬ O.componentRead mark c) : InArea cont mark O e t

/--
The covariant transport of an identity renaming (C-T1.4). The vocabulary is
unchanged; only identities move.
-/
def Observation.map (p : Entity ≃ Entity) (O : Observation R C) :
    Observation R C where
  live := O.live.image p
  relTarget r j := (O.relTarget r (p.symm j)).map p
  componentRead c j := O.componentRead c (p.symm j)

@[simp]
theorem Observation.containerOf_map (p : Entity ≃ Entity) (O : Observation R C) (e) :
    (O.map p).containerOf cont (p e) = (O.containerOf cont e).map p := by
  simp [Observation.containerOf, Observation.map]

@[simp]
theorem Observation.containerOf_map' (p : Entity ≃ Entity) (O : Observation R C) (j) :
    (O.map p).containerOf cont j = (O.containerOf cont (p.symm j)).map p := rfl

@[simp]
theorem Observation.relation_map (p : Entity ≃ Entity) (O : Observation R C) (r e) :
    (O.map p).relTarget r (p e) = (O.relTarget r e).map p := by
  simp [Observation.map]

@[simp]
theorem Observation.component_map (p : Entity ≃ Entity) (O : Observation R C) (c e) :
    (O.map p).componentRead c (p e) = O.componentRead c e := by
  simp [Observation.map]

/-- Fuel-covariance of the locus walk; drives the `Locus` atom case of C-T1.4. -/
theorem Observation.locusAt_map (p : Entity ≃ Entity) (O : Observation R C) :
    ∀ n e, (O.map p).locusAt cont mark n (p e) = (O.locusAt cont mark n e).map p
  | 0, _ => rfl
  | fuel + 1, e => by
      rw [locusAt_succ, locusAt_succ, containerOf_map]
      cases h : O.containerOf cont e with
      | none => simp
      | some c =>
          by_cases hm : O.componentRead mark c
          · simp [hm]
          · simp [hm, locusAt_map p O fuel]

/-- Fuel-covariance of the full locus read: renaming preserves live cardinality. -/
theorem Observation.locus_map (p : Entity ≃ Entity) (O : Observation R C) (e) :
    (O.map p).locus cont mark (p e) = (O.locus cont mark e).map p := by
  have hc : (O.map p).live.card = O.live.card := Finset.card_image_of_injective _ p.injective
  show (O.map p).locusAt cont mark ((O.map p).live.card) (p e) = (O.locus cont mark e).map p
  rw [hc]
  exact Observation.locusAt_map p O _ _

/-- Containment reach inverts along an identity renaming. -/
theorem contReach_map_inv (p : Entity ≃ Entity) (O : Observation R C) :
    ∀ x y, GraphReach ((O.map p).containerOf cont) x y →
      GraphReach (O.containerOf cont) (p.symm x) (p.symm y)
  | x, y, GraphReach.edge h => by
      refine GraphReach.edge ?_
      rcases h' : O.containerOf cont (p.symm x) with _|w
      · rw [Observation.containerOf_map', h'] at h
        simp at h
      · have h2 := h
        rw [Observation.containerOf_map', h'] at h2
        have hwy : p w = y := Option.some_inj.mp h2
        have : p.symm y = w := by rw [← hwy, Equiv.symm_apply_apply]
        rw [this]
  | x, y, GraphReach.trans h₁ h₂ =>
      (contReach_map_inv p O _ _ h₁).trans (contReach_map_inv p O _ _ h₂)

/-- C-D3.7: a relabeling is a bijection `pi` of identities that is the identity
on `N union B union E` and on every trace free-term value. `fixes` carries the
per-component fixity hypotheses; the bijection is the `Equiv` itself. -/
def fixes (p : Entity ≃ Entity) (S : Finset Entity) : Prop :=
  ∀ x ∈ S, p x = x

theorem fixes_symm (p : Entity ≃ Entity) (S : Finset Entity) (h : fixes p S) :
    fixes p.symm S := by
  intro x hx
  have hx' : p x = x := h x hx
  exact (congrArg p.symm hx').symm.trans (Equiv.symm_apply_apply p x)

/-- Two observations with equal fields are equal. -/
theorem Observation.ext {O₁ O₂ : Observation R C}
    (h1 : O₁.live = O₂.live) (h2 : O₁.relTarget = O₂.relTarget)
    (h3 : O₁.componentRead = O₂.componentRead) :
    O₁ = O₂ := by
  cases O₁ with | mk l₁ rt₁ cr₁ =>
  cases O₂ with | mk l₂ rt₂ cr₂ =>
  subst h1; subst h2; subst h3
  rfl

/-- The transport of a valid observation is valid. -/
theorem Observation.map_valid (p : Entity ≃ Entity) (O : Observation R C)
    (hO : O.Valid cont) : (O.map p).Valid cont where
  liveTargets := by
    intro r j t ht
    have h1 : (O.map p).relTarget r j = (O.relTarget r (p.symm j)).map p := rfl
    rw [h1] at ht
    rcases h : O.relTarget r (p.symm j) with _|w
    · exact absurd ht (by rw [h]; simp)
    · have hwt : p w = t :=
        Option.some_inj.mp
          (show ((some w : Option Entity).map p : Option Entity) = some t by rw [← h, ht])
      subst hwt
      exact Finset.mem_image.mpr ⟨w, hO.liveTargets r (p.symm j) w h, rfl⟩
  deadSource := by
    intro r j hj
    have hnw : p.symm j ∉ O.live := by
      intro h
      exact hj (Finset.mem_image.mpr ⟨p.symm j, h, by simp⟩)
    show (O.relTarget r (p.symm j)).map p = none
    rw [hO.deadSource r (p.symm j) hnw]
    rfl
  deadComponent := by
    intro c j hj
    have hnw : p.symm j ∉ O.live := by
      intro h
      exact hj (Finset.mem_image.mpr ⟨p.symm j, h, by simp⟩)
    exact hO.deadComponent c (p.symm j) hnw
  acyclic := by
    intro e h
    exact hO.acyclic (p.symm e) (contReach_map_inv p O e e h)

/-- No strict containment ancestor of `e` at levels `1` through `n` is marked:
the lookup has not stopped before level `n + 1`. The third field of
`IsFirstMarkedAncestor` has exactly this shape. -/
def Observation.unmarkedUpTo (O : Observation R C) (cont : R) (mark : C) (e : Entity)
    (n : Nat) : Prop :=
  ∀ u m, m < n → O.ancestor cont (m + 1) e = some u → ¬ O.componentRead mark u

theorem Observation.unmarkedUpTo_mono (O : Observation R C) {e : Entity} {n k : Nat}
    (h : O.unmarkedUpTo cont mark e n) (hk : k ≤ n) : O.unmarkedUpTo cont mark e k :=
  fun u m hm hu => h u m (by omega) hu

/-- One more unmarked level extends `unmarkedUpTo` by one. -/
theorem Observation.unmarkedUpTo_succ (O : Observation R C) {e : Entity} {n : Nat}
    (h : O.unmarkedUpTo cont mark e n)
    (hn : ∀ u, O.ancestor cont (n + 1) e = some u → ¬ O.componentRead mark u) :
    O.unmarkedUpTo cont mark e (n + 1) := by
  intro u m hm hu
  rcases Nat.lt_succ_iff_lt_or_eq.mp hm with hlt | rfl
  · exact h u m hlt hu
  · exact hn u hu

/-- The primitive reads the locus lookup of `O` traverses from `e` agree in
`O'` (C-D2.10): the containment target of `e` and of each strict ancestor
visited before the first marked one, and marker presence at each visited
strict ancestor up to and including the first marked one. Subject liveness
needs no separate hypothesis: in a valid observation a nonlive subject has no
container, so the container read of `e` already decides it. -/
def Observation.lookupAgrees (O : Observation R C) (cont : R) (mark : C)
    (O' : Observation R C) (e : Entity) : Prop :=
  (∀ k v, O.ancestor cont k e = some v → O.unmarkedUpTo cont mark e k →
      O'.containerOf cont v = O.containerOf cont v) ∧
    ∀ k v, O.ancestor cont (k + 1) e = some v → O.unmarkedUpTo cont mark e k →
      O'.componentRead mark v = O.componentRead mark v

/-- Under lookup agreement, the two ancestor chains agree one level past every
unmarked prefix. -/
theorem Observation.ancestor_lookupAgrees {O O' : Observation R C} {e : Entity}
    (h : O.lookupAgrees cont mark O' e) :
    ∀ k, O.unmarkedUpTo cont mark e k → O'.ancestor cont (k + 1) e = O.ancestor cont (k + 1) e := by
  intro k
  induction k with
  | zero =>
      intro hu
      exact h.1 0 e rfl hu
  | succ k ih =>
      intro hu
      rw [O'.ancestor_succ_eq (k + 1), O.ancestor_succ_eq (k + 1),
        ih (O.unmarkedUpTo_mono hu (by omega))]
      rcases hkv : O.ancestor cont (k + 1) e with _|v
      · rfl
      · exact h.1 (k + 1) v hkv hu

/-- Under lookup agreement, the two lookups stop at the same level. -/
theorem Observation.unmarkedUpTo_lookupAgrees {O O' : Observation R C} {e : Entity}
    (h : O.lookupAgrees cont mark O' e) :
    ∀ n, O'.unmarkedUpTo cont mark e n ↔ O.unmarkedUpTo cont mark e n := by
  intro n
  induction n with
  | zero => exact ⟨fun _ u m hm => absurd hm (by omega), fun _ u m hm => absurd hm (by omega)⟩
  | succ n ih =>
      constructor
      · intro h'
        have hn : O.unmarkedUpTo cont mark e n := ih.mp (O'.unmarkedUpTo_mono h' (by omega))
        refine O.unmarkedUpTo_succ hn fun u hu hmark => h' u n (by omega) ?_ ?_
        · rw [Observation.ancestor_lookupAgrees h n hn]
          exact hu
        · rw [h.2 n u hu hn]
          exact hmark
      · intro hO
        have hn : O.unmarkedUpTo cont mark e n := O.unmarkedUpTo_mono hO (by omega)
        refine O'.unmarkedUpTo_succ (ih.mpr hn) fun u hu hmark => hO u n (by omega) ?_ ?_
        · rw [← Observation.ancestor_lookupAgrees h n hn]
          exact hu
        · have hu' : O.ancestor cont (n + 1) e = some u := by
            rw [← Observation.ancestor_lookupAgrees h n hn]
            exact hu
          rw [← h.2 n u hu' hn]
          exact hmark

/-- C-D2.10 (sparse locus frame): if the primitive reads the original lookup
traverses from `e`, up to its first marker, agree in `O'`, then the derived
locus of `e` is unchanged. -/
theorem locus_frame_sparse (O O' : Observation R C)
    (hO : O.Valid cont) (hO' : O'.Valid cont) {e : Entity} (h : O.lookupAgrees cont mark O' e) :
    O'.locus cont mark e = O.locus cont mark e := by
  have ifma : ∀ t,
      IsFirstMarkedAncestor cont mark O' e t ↔ IsFirstMarkedAncestor cont mark O e t := by
    intro t
    constructor
    · rintro ⟨han, hmt, hb⟩
      have hn : O.unmarkedUpTo cont mark e _ := (Observation.unmarkedUpTo_lookupAgrees h _).mp hb
      have han' := (Observation.ancestor_lookupAgrees h _ hn).symm.trans han
      refine ⟨han', ?_, hn⟩
      rw [← h.2 _ t han' hn]
      exact hmt
    · rintro ⟨han, hmt, hb⟩
      refine ⟨(Observation.ancestor_lookupAgrees h _ hb).trans han, ?_,
        (Observation.unmarkedUpTo_lookupAgrees h _).mpr hb⟩
      rw [h.2 _ t han hb]
      exact hmt
  rcases hl : O.locus cont mark e with _|t
  · rcases hp : O'.locus cont mark e with _|t'
    · rfl
    · exfalso
      have h2 : O.locus cont mark e = some t' :=
        (locus_correct O hO e t').mpr (ifma t' |>.mp ((locus_correct O' hO' e t').mp hp))
      exact absurd h2 (by rw [hl]; simp)
  · apply (locus_correct O' hO' e t).mpr
    exact ifma t |>.mpr ((locus_correct O hO e t).mp hl)

/-- C-T2.3 (locus clause): a locus change requires a change of a primitive
read the original lookup traverses before it stops at its first marker. -/
theorem locus_change_read_change (O O' : Observation R C)
    (hO : O.Valid cont) (hO' : O'.Valid cont) {e : Entity}
    (h : O'.locus cont mark e ≠ O.locus cont mark e) :
    (∃ k v, O.ancestor cont k e = some v ∧ O.unmarkedUpTo cont mark e k ∧
        O'.containerOf cont v ≠ O.containerOf cont v) ∨
      ∃ k v, O.ancestor cont (k + 1) e = some v ∧ O.unmarkedUpTo cont mark e k ∧
        O'.componentRead mark v ≠ O.componentRead mark v := by
  by_contra hcon
  push Not at hcon
  exact h (locus_frame_sparse O O' hO hO' ⟨hcon.1, hcon.2⟩)

end L0

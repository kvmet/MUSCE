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

/-- The native descriptors (C-D2.2): the identity component, each relation's
alias component, the Controls and Focus relations, and each relation's
metadata. -/
structure Native (R C : Type) where
  idComp : C
  alias_of : R → Option C
  controls : R
  focus : R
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
  /-- The distinguished native containment relation. -/
  containment : R
  /-- The distinguished locus-marker component. -/
  marker : C

/-- The strict container of an entity. -/
def Observation.containerOf (O : Observation R C) (e : Entity) : Option Entity :=
  O.relTarget O.containment e

/-- Every relation target is live: `R_r : I -> Option(L)`. -/
def Observation.liveTargets (O : Observation R C) : Prop :=
  ∀ r e t, O.relTarget r e = some t → t ∈ O.live

/-- A nonlive source has no target. -/
def Observation.deadSourceReads (O : Observation R C) : Prop :=
  ∀ r e, e ∉ O.live → O.relTarget r e = none

/-- A nonlive subject has no component. -/
def Observation.deadComponentReads (O : Observation R C) : Prop :=
  ∀ c e, e ∉ O.live → ¬ O.componentRead c e

/-- Strict containment edges and their transitive closure. -/
inductive ContReach {R C : Type} (O : Observation R C) : Entity → Entity → Prop where
  | edge {a b} (h : O.containerOf a = some b) : ContReach O a b
  | trans {a b c} (hab : ContReach O a b) (hbc : ContReach O b c) : ContReach O a c

/-- Containment is acyclic. -/
def Observation.containmentAcyclic (O : Observation R C) : Prop :=
  ∀ e, ¬ ContReach O e e

/-- Reachability along a functional target map: a nonempty directed walk. -/
inductive GraphReach (f : Entity → Option Entity) : Entity → Entity → Prop where
  | edge {a b} (h : f a = some b) : GraphReach f a b
  | trans {a b c} (hab : GraphReach f a b) (hbc : GraphReach f b c) : GraphReach f a c

/-- A functional graph is acyclic when no identity reaches itself. -/
def GraphAcyclic (f : Entity → Option Entity) : Prop := ∀ e, ¬ GraphReach f e e

/-- `ContReach` and functional reachability along the containment slot
coincide. -/
theorem contReach_iff {O : Observation R C} {a b} :
    ContReach O a b ↔ GraphReach O.containerOf a b := by
  constructor
  · intro h
    induction h with
    | edge hab => exact GraphReach.edge hab
    | trans _ _ ih1 ih2 => exact GraphReach.trans ih1 ih2
  · intro h
    induction h with
    | edge hab => exact ContReach.edge hab
    | trans _ _ ih1 ih2 => exact ContReach.trans ih1 ih2

/-- The read assumptions of C-D1.3 (owned by the World, premise O1). -/
structure Observation.Valid (O : Observation R C) where
  liveTargets : O.liveTargets
  deadSource : O.deadSourceReads
  deadComponent : O.deadComponentReads
  acyclic : O.containmentAcyclic

/-- Every read at a nonlive identity is absent, so the observation is its
finite tables over `live`: the part of the read assumptions (O1) that ranges
over all identities. -/
def Observation.Supported (O : Observation R C) : Prop :=
  O.deadSourceReads ∧ O.deadComponentReads

theorem Observation.Valid.supported {O : Observation R C} (h : O.Valid) :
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

/-- C-D1.3 registered acyclicity, for every relation other than containment:
each relation `mt` declares acyclic has no cycle among its targets.
Containment's acyclicity is `Valid.acyclic`, which holds whether or not `mt`
declares it. -/
def Observation.registeredAcyclic (O : Observation R C) (mt : R → RelMeta) : Prop :=
  ∀ r, (mt r).acyclic = true → r ≠ O.containment → GraphAcyclic (O.relTarget r)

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
  valid : O.Valid
  liveIdentities : O.live ⊆ identities
  idRead : O.idCoherent N.idComp
  forwardRead : O.aliasCoherent N.alias_of
  acyclic : O.registeredAcyclic N.mt
  focusValid : O.focusValid N.controls N.focus

theorem Observation.Coherent.supported {N : Native R C} {O : Observation R C}
    (h : O.Coherent N) : O.Supported :=
  h.valid.supported

/-- Every relation `N.mt` declares acyclic, containment included, has no
cycle in a coherent observation (C-D1.3 invariant 4). -/
theorem Observation.Coherent.regAcyclic {N : Native R C} {O : Observation R C}
    (h : O.Coherent N) {r : R} (hr : (N.mt r).acyclic = true) :
    GraphAcyclic (O.relTarget r) := by
  by_cases hc : r = O.containment
  · subst hc
    exact fun e he => h.valid.acyclic e (contReach_iff.mpr he)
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
def Observation.ancestor (O : Observation R C) : Nat → Entity → Option Entity
  | 0, e => some e
  | n + 1, e => (O.ancestor n e).bind O.containerOf

/--
`Loc(e) = Some(t)` in the sense of C-D1.3: `t` is a strict containment
ancestor, marked, and no nearer strict ancestor is marked.
-/
inductive IsFirstMarkedAncestor {R C : Type} (O : Observation R C) :
    Entity → Entity → Prop where
  | intro {e t n} : O.ancestor (n + 1) e = some t → O.componentRead O.marker t →
      (∀ u m, m < n → O.ancestor (m + 1) e = some u → ¬ O.componentRead O.marker u) →
      IsFirstMarkedAncestor O e t

/--
The derived locus read `Loc : I -> Option(L)` (C-D1.3): the first marked
strict containment ancestor, computed with bounded fuel. The fuel is
`live.card`, which suffices for valid observations because every ancestor is
live and an acyclic functional chain on a finite live set cannot exceed it
(`locus_correct`). A nonlive subject has no strict ancestor and reads `none`.
-/
def Observation.locusAt (O : Observation R C) : Nat → Entity → Option Entity
  | 0, _ => none
  | fuel + 1, e =>
      match O.containerOf e with
      | none => none
      | some c => if O.componentRead O.marker c then some c else O.locusAt fuel c

/-- The derived locus read of C-D1.3. -/
def Observation.locus (O : Observation R C) (e : Entity) : Option Entity :=
  O.locusAt O.live.card e

/--
`t` is the first marked strict containment ancestor of `e`, found within the
first `n` steps of the containment walk.
-/
def FirstMarkedWithin {R C : Type} (O : Observation R C) (n : Nat)
    (e t : Entity) : Prop :=
  ∃ m, m < n ∧ O.ancestor (m + 1) e = some t ∧ O.componentRead O.marker t ∧
    ∀ u k, k < m → O.ancestor (k + 1) e = some u → ¬ O.componentRead O.marker u

/-- The step equation of the locus walk, as a rewrite target that leaves the
recursive call intact. -/
theorem Observation.locusAt_succ (O : Observation R C) (fuel e) :
    O.locusAt (fuel + 1) e =
      match O.containerOf e with
      | none => none
      | some c => if O.componentRead O.marker c then some c else O.locusAt fuel c := rfl

theorem IsFirstMarkedAncestor_iff {R C : Type} (O : Observation R C) (e t) :
    IsFirstMarkedAncestor O e t ↔ ∃ n, FirstMarkedWithin O n e t := by
  constructor
  · rintro ⟨han, hmt, hb⟩
    exact ⟨_, ⟨_, Nat.lt_add_one _, han, hmt, hb⟩⟩
  · rintro ⟨nN, m, _hmn, han, hmt, hb⟩
    exact ⟨han, hmt, fun u k hk => hb u k hk⟩

theorem Observation.ancestor_succ_eq (O : Observation R C) (n e) :
    O.ancestor (n + 1) e = (O.ancestor n e).bind O.containerOf := rfl

theorem Observation.ancestor_pos_eq_none (O : Observation R C) {e}
    (hc : O.containerOf e = none) : ∀ {k}, 0 < k → O.ancestor k e = none := by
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
    (hc : O.containerOf e = some c) : ∀ k, O.ancestor (k + 1) e = O.ancestor k c
  | 0 => hc
  | k + 1 => by
      rw [ancestor_succ_eq, O.ancestor_chain hc k, ← ancestor_succ_eq]

/-- The bounded correctness of the fuel walk: `locusAt` returns exactly the
first marked ancestor within its fuel. No validity assumptions are needed;
both sides are bounded by the same fuel. -/
theorem locusAt_iff_firstWithin {R C : Type} (O : Observation R C) :
    ∀ (n : Nat) e t, O.locusAt n e = some t ↔ FirstMarkedWithin O n e t := by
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
      rcases hc : O.containerOf e with _|c
      · dsimp only
        constructor
        · intro h; exact absurd h (by simp)
        · rintro ⟨m, _hm, ham, _, _⟩
          have hz : O.ancestor (m + 1) e = none :=
            O.ancestor_pos_eq_none hc (by omega)
          exact absurd (hz.symm.trans ham) (by rintro ⟨⟩)
      · dsimp only
        have h1 : O.ancestor 1 e = some c := hc
        by_cases hm : O.componentRead O.marker c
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
                have hu1 : O.ancestor 1 e = some u := hu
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
              have ham1 : O.ancestor 1 e = some t := ham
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
    (h : O.ancestor (n + 1) e = some t) :
    ∀ k, k ≤ n + 1 → ∃ v, O.ancestor k e = some v := by
  have aux : ∀ (j : Nat), ∀ m, ∀ {v}, O.ancestor (j + m) e = some v →
      ∃ w, O.ancestor j e = some w := by
    intro j m
    induction m with
    | zero => intro v hv; exact ⟨v, hv⟩
    | succ m ih =>
        intro v hv
        rw [show j + (m + 1) = (j + m) + 1 from by omega] at hv
        rw [ancestor_succ_eq] at hv
        cases h2 : O.ancestor (j + m) e with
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
theorem Observation.ancestor_distinct (O : Observation R C) (hO : O.Valid) {n e}
    (hs : ∀ k, k ≤ n → ∃ v, O.ancestor k e = some v) :
    ∀ i j, i < j → j ≤ n → O.ancestor i e ≠ O.ancestor j e := by
  have reach : ∀ m, ∀ k, k ≤ n → k + m ≤ n → ∀ (x y : Entity),
      O.ancestor k e = some x → O.ancestor (k + m) e = some y → 1 ≤ m →
      ContReach O x y := by
    intro m
    induction m with
    | zero => intro k _ _ _ _ _ _ hm; omega
    | succ m ih =>
        intro k hk hn x y hx hy hm
        obtain ⟨d, hdk⟩ := hs (k + 1) (by omega)
        have hcd : O.containerOf x = some d := by
          rw [ancestor_succ_eq, hx] at hdk
          exact hdk
        rcases Nat.eq_zero_or_pos m with rfl | _
        · have hy' : O.ancestor (k + 1) e = some y := hy
          exact ContReach.edge (hcd.trans (hdk.symm.trans hy'))
        · refine ContReach.trans (ContReach.edge hcd)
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
  have hjm : O.ancestor (i + (j - i)) e = some y := by
    rw [show i + (j - i) = j from by omega]
    exact hy
  have : ContReach O y y :=
    hxy ▸ reach (j - i) i (by omega) (by omega) x y hx hjm (by omega)
  exact hO.acyclic _ this

/--
The fuel bound implements the spec's "first marked ancestor". Every strict
ancestor of a valid observation is live and pairwise distinct, so a chain of
`m + 2` levels fits below the live cardinality, which the fuel then covers.
-/
theorem locus_correct {R C : Type} (O : Observation R C) (hO : O.Valid) (e t) :
    O.locus e = some t ↔ IsFirstMarkedAncestor O e t := by
  unfold Observation.locus
  rw [IsFirstMarkedAncestor_iff, locusAt_iff_firstWithin O]
  unfold FirstMarkedWithin
  constructor
  · rintro ⟨m, hm, ham, hmt, hb⟩
    exact ⟨_, m, hm, ham, hmt, hb⟩
  · rintro ⟨nN, m, hmN, ham, hmt, hb⟩
    have hs : ∀ k, k ≤ m + 1 → ∃ v, O.ancestor k e = some v :=
      O.ancestor_defined ham
    have hl : ∀ k, k ≤ m + 1 → ∃ v, O.ancestor k e = some v ∧ v ∈ O.live := by
      intro k hk
      obtain ⟨v, hv⟩ := hs k hk
      refine ⟨v, hv, ?_⟩
      cases k with
      | zero =>
          have he : e = v := Option.some_inj.mp hv
          rw [← he]
          by_contra hne
          obtain ⟨c, hc⟩ := hs 1 (by omega)
          have hce : O.containerOf e = some c := hc
          have hnone : O.containerOf e = none := hO.deadSource O.containment e hne
          exact absurd hce (by rw [hnone]; simp)
      | succ k' =>
          rw [O.ancestor_succ_eq (n := k')] at hv
          obtain ⟨d, hd⟩ := hs k' (by omega)
          rw [hd] at hv
          have hcd : O.containerOf d = some v := by simpa using hv
          exact hO.liveTargets O.containment d v hcd
    have hdistinct : ∀ {i j}, i ≤ m + 1 → j ≤ m + 1 →
        O.ancestor i e = O.ancestor j e → i = j := by
      intro i j hi hj hij
      rcases Nat.lt_trichotomy i j with hlt | heq | hgt
      · exact absurd hij (O.ancestor_distinct hO hs i j hlt (by omega))
      · exact heq
      · exact absurd hij.symm (O.ancestor_distinct hO hs j i hgt (by omega))
    have hcard : m + 2 ≤ O.live.card := by
      let f : Fin (m + 2) → Entity :=
        fun k => Classical.choose (hl k.1 (by omega))
      have hf : ∀ k : Fin (m + 2), O.ancestor k.1 e = some (f k) ∧ f k ∈ O.live :=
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
inductive InArea {R C : Type} : Observation R C → Entity → Entity → Prop where
  | root (O e) : InArea O e e
  | descend {O e c t} (hc : InArea O e c) (hct : O.containerOf t = some c)
      (hmark : ¬ O.componentRead O.marker c) : InArea O e t

/--
The covariant transport of an identity renaming (C-T1.4). The vocabulary is
unchanged; only identities move.
-/
def Observation.map (p : Entity ≃ Entity) (O : Observation R C) :
    Observation R C where
  live := O.live.image p
  relTarget r j := (O.relTarget r (p.symm j)).map p
  componentRead c j := O.componentRead c (p.symm j)
  containment := O.containment
  marker := O.marker

@[simp]
theorem Observation.containerOf_map (p : Entity ≃ Entity) (O : Observation R C) (e) :
    (O.map p).containerOf (p e) = (O.containerOf e).map p := by
  simp [Observation.containerOf, Observation.map]

@[simp]
theorem Observation.containerOf_map' (p : Entity ≃ Entity) (O : Observation R C) (j) :
    (O.map p).containerOf j = (O.containerOf (p.symm j)).map p := rfl

@[simp]
theorem Observation.relation_map (p : Entity ≃ Entity) (O : Observation R C) (r e) :
    (O.map p).relTarget r (p e) = (O.relTarget r e).map p := by
  simp [Observation.map]

@[simp]
theorem Observation.component_map (p : Entity ≃ Entity) (O : Observation R C) (c e) :
    (O.map p).componentRead c (p e) = O.componentRead c e := by
  simp [Observation.map]

@[simp]
theorem Observation.marker_map (p : Entity ≃ Entity) (O : Observation R C) :
    (O.map p).marker = O.marker := rfl

@[simp]
theorem Observation.containment_map (p : Entity ≃ Entity) (O : Observation R C) :
    (O.map p).containment = O.containment := rfl

/-- Fuel-covariance of the locus walk; drives the `Locus` atom case of C-T1.4. -/
theorem Observation.locusAt_map (p : Entity ≃ Entity) (O : Observation R C) :
    ∀ n e, (O.map p).locusAt n (p e) = (O.locusAt n e).map p
  | 0, _ => rfl
  | fuel + 1, e => by
      rw [locusAt_succ, locusAt_succ, containerOf_map]
      cases h : O.containerOf e with
      | none => simp
      | some c =>
          by_cases hm : O.componentRead O.marker c
          · simp [hm]
          · simp [hm, locusAt_map p O fuel]

/-- Fuel-covariance of the full locus read: renaming preserves live cardinality. -/
theorem Observation.locus_map (p : Entity ≃ Entity) (O : Observation R C) (e) :
    (O.map p).locus (p e) = (O.locus e).map p := by
  have hc : (O.map p).live.card = O.live.card := Finset.card_image_of_injective _ p.injective
  show (O.map p).locusAt ((O.map p).live.card) (p e) = (O.locus e).map p
  rw [hc]
  exact Observation.locusAt_map p O _ _

/-- Containment reach inverts along an identity renaming. -/
theorem contReach_map_inv {R C : Type} (p : Entity ≃ Entity) (O : Observation R C) :
    ∀ x y, ContReach (O.map p) x y → ContReach O (p.symm x) (p.symm y)
  | x, y, ContReach.edge h => by
      refine ContReach.edge ?_
      rcases h' : O.containerOf (p.symm x) with _|w
      · rw [Observation.containerOf_map', h'] at h
        simp at h
      · have h2 := h
        rw [Observation.containerOf_map', h'] at h2
        have hwy : p w = y := Option.some_inj.mp h2
        have : p.symm y = w := by rw [← hwy, Equiv.symm_apply_apply]
        rw [this]
  | x, y, ContReach.trans h₁ h₂ =>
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
theorem Observation.ext {R C : Type} {O₁ O₂ : Observation R C}
    (h1 : O₁.live = O₂.live) (h2 : O₁.relTarget = O₂.relTarget)
    (h3 : O₁.componentRead = O₂.componentRead)
    (h4 : O₁.containment = O₂.containment) (h5 : O₁.marker = O₂.marker) :
    O₁ = O₂ := by
  cases O₁ with | mk l₁ rt₁ cr₁ cn₁ mk₁ =>
  cases O₂ with | mk l₂ rt₂ cr₂ cn₂ mk₂ =>
  subst h1; subst h2; subst h3; subst h4; subst h5
  rfl

/-- The transport of a valid observation is valid. -/
theorem Observation.map_valid (p : Entity ≃ Entity) (O : Observation R C)
    (hO : O.Valid) : (O.map p).Valid where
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
def Observation.unmarkedUpTo (O : Observation R C) (e : Entity) (n : Nat) : Prop :=
  ∀ u m, m < n → O.ancestor (m + 1) e = some u → ¬ O.componentRead O.marker u

theorem Observation.unmarkedUpTo_mono (O : Observation R C) {e : Entity} {n k : Nat}
    (h : O.unmarkedUpTo e n) (hk : k ≤ n) : O.unmarkedUpTo e k :=
  fun u m hm hu => h u m (by omega) hu

/-- One more unmarked level extends `unmarkedUpTo` by one. -/
theorem Observation.unmarkedUpTo_succ (O : Observation R C) {e : Entity} {n : Nat}
    (h : O.unmarkedUpTo e n)
    (hn : ∀ u, O.ancestor (n + 1) e = some u → ¬ O.componentRead O.marker u) :
    O.unmarkedUpTo e (n + 1) := by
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
def Observation.lookupAgrees (O O' : Observation R C) (e : Entity) : Prop :=
  (∀ k v, O.ancestor k e = some v → O.unmarkedUpTo e k →
      O'.containerOf v = O.containerOf v) ∧
    ∀ k v, O.ancestor (k + 1) e = some v → O.unmarkedUpTo e k →
      O'.componentRead O'.marker v = O.componentRead O.marker v

/-- Under lookup agreement, the two ancestor chains agree one level past every
unmarked prefix. -/
theorem Observation.ancestor_lookupAgrees {O O' : Observation R C} {e : Entity}
    (h : O.lookupAgrees O' e) :
    ∀ k, O.unmarkedUpTo e k → O'.ancestor (k + 1) e = O.ancestor (k + 1) e := by
  intro k
  induction k with
  | zero =>
      intro hu
      exact h.1 0 e rfl hu
  | succ k ih =>
      intro hu
      rw [O'.ancestor_succ_eq (k + 1), O.ancestor_succ_eq (k + 1),
        ih (O.unmarkedUpTo_mono hu (by omega))]
      rcases hkv : O.ancestor (k + 1) e with _|v
      · rfl
      · exact h.1 (k + 1) v hkv hu

/-- Under lookup agreement, the two lookups stop at the same level. -/
theorem Observation.unmarkedUpTo_lookupAgrees {O O' : Observation R C} {e : Entity}
    (h : O.lookupAgrees O' e) : ∀ n, O'.unmarkedUpTo e n ↔ O.unmarkedUpTo e n := by
  intro n
  induction n with
  | zero => exact ⟨fun _ u m hm => absurd hm (by omega), fun _ u m hm => absurd hm (by omega)⟩
  | succ n ih =>
      constructor
      · intro h'
        have hn : O.unmarkedUpTo e n := ih.mp (O'.unmarkedUpTo_mono h' (by omega))
        refine O.unmarkedUpTo_succ hn fun u hu hmark => h' u n (by omega) ?_ ?_
        · rw [Observation.ancestor_lookupAgrees h n hn]
          exact hu
        · rw [h.2 n u hu hn]
          exact hmark
      · intro hO
        have hn : O.unmarkedUpTo e n := O.unmarkedUpTo_mono hO (by omega)
        refine O'.unmarkedUpTo_succ (ih.mpr hn) fun u hu hmark => hO u n (by omega) ?_ ?_
        · rw [← Observation.ancestor_lookupAgrees h n hn]
          exact hu
        · have hu' : O.ancestor (n + 1) e = some u := by
            rw [← Observation.ancestor_lookupAgrees h n hn]
            exact hu
          rw [← h.2 n u hu' hn]
          exact hmark

/-- C-D2.10 (sparse locus frame): if the primitive reads the original lookup
traverses from `e`, up to its first marker, agree in `O'`, then the derived
locus of `e` is unchanged. -/
theorem locus_frame_sparse {R C : Type} (O O' : Observation R C)
    (hO : O.Valid) (hO' : O'.Valid) {e : Entity} (h : O.lookupAgrees O' e) :
    O'.locus e = O.locus e := by
  have ifma : ∀ t, IsFirstMarkedAncestor O' e t ↔ IsFirstMarkedAncestor O e t := by
    intro t
    constructor
    · rintro ⟨han, hmt, hb⟩
      have hn : O.unmarkedUpTo e _ := (Observation.unmarkedUpTo_lookupAgrees h _).mp hb
      have han' := (Observation.ancestor_lookupAgrees h _ hn).symm.trans han
      refine ⟨han', ?_, hn⟩
      rw [← h.2 _ t han' hn]
      exact hmt
    · rintro ⟨han, hmt, hb⟩
      refine ⟨(Observation.ancestor_lookupAgrees h _ hb).trans han, ?_,
        (Observation.unmarkedUpTo_lookupAgrees h _).mpr hb⟩
      rw [h.2 _ t han hb]
      exact hmt
  rcases hl : O.locus e with _|t
  · rcases hp : O'.locus e with _|t'
    · rfl
    · exfalso
      have h2 : O.locus e = some t' :=
        (locus_correct O hO e t').mpr (ifma t' |>.mp ((locus_correct O' hO' e t').mp hp))
      exact absurd h2 (by rw [hl]; simp)
  · apply (locus_correct O' hO' e t).mpr
    exact ifma t |>.mpr ((locus_correct O hO e t).mp hl)

/-- C-T2.3 (locus clause): a locus change requires a change of a primitive
read the original lookup traverses before it stops at its first marker. -/
theorem locus_change_read_change {R C : Type} (O O' : Observation R C)
    (hO : O.Valid) (hO' : O'.Valid) {e : Entity}
    (h : O'.locus e ≠ O.locus e) :
    (∃ k v, O.ancestor k e = some v ∧ O.unmarkedUpTo e k ∧
        O'.containerOf v ≠ O.containerOf v) ∨
      ∃ k v, O.ancestor (k + 1) e = some v ∧ O.unmarkedUpTo e k ∧
        O'.componentRead O'.marker v ≠ O.componentRead O.marker v := by
  by_contra hcon
  push Not at hcon
  exact h (locus_frame_sparse O O' hO hO' ⟨hcon.1, hcon.2⟩)

end L0

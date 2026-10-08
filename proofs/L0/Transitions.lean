/-
  The freshness-independent core of `docs/proofs/affordance-planning/
  02-native-closure.md` and `docs/proofs/affordance-planning/
  02-transition-proof.md`: the death-closure operator, its bounded
  fixed-point characterization, and the C-D2.7 worklist that computes it
  (C-T2.1), and the per-slot target repair
  with endpoint safety, order independence, and acyclicity preservation
  (C-T2.2).

  A disagreement between these definitions and
  `docs/proofs/affordance-planning/` is a bug in this file; the specification
  is ground truth.
-/
import L0.Observation

/-! # Death closure (C-D2.7) and target repair (C-D2.8): C-T2.1, C-T2.2 -/

namespace L0

/-- `despawnRel mt r`: relation kind `r` cascades death to its sources. The
metadata map is bound as `mt`; the spec name `meta` is reserved in Lean. -/
def despawnRel {R : Type} (mt : R → RelMeta) (r : R) : Prop :=
  (mt r).cascade = Cascade.despawnSources

/-- `reparentRel mt r`: relation kind `r` repairs by following dead targets. -/
def reparentRel {R : Type} (mt : R → RelMeta) (r : R) : Prop :=
  (mt r).cascade = Cascade.reparent

instance reparentRel.decidable {R : Type} (mt : R → RelMeta) (r : R) :
    Decidable (reparentRel mt r) :=
  inferInstanceAs (Decidable ((mt r).cascade = Cascade.reparent))

theorem ite_pos' {c : Prop} [inst : Decidable c] (hc : c) {α : Sort u} {t e : α} :
    (if c then t else e) = t := by simp [hc]

theorem ite_neg' {c : Prop} [inst : Decidable c] (hnd : ¬c) {α : Sort u} {t e : α} :
    (if c then t else e) = e := by simp [hnd]

/--
One step of the death-closure operator `F` of C-D2.7, with the despawn-source
kinds enumerated by the finite set `rs` and predecessor enumeration `preds`
exact on `U` (hypothesis `h_preds` at the theorems below).
-/
def closeStep {R : Type} (rs : Finset R) (preds : R → Entity → Finset Entity)
    (D0 : Finset Entity) (D : Finset Entity) : Finset Entity :=
  D0 ∪ D ∪ D.biUnion (fun t => rs.biUnion (fun r => preds r t))

theorem mem_closeStep {R : Type} {rs : Finset R} {preds : R → Entity → Finset Entity}
    {D0 D : Finset Entity} {x : Entity} :
    x ∈ closeStep rs preds D0 D ↔ x ∈ D0 ∨ x ∈ D ∨ ∃ t ∈ D, ∃ r ∈ rs, x ∈ preds r t := by
  simp [closeStep, Finset.mem_union, Finset.mem_biUnion]

/-- Reachability reference: the identities reachable from `D0` by traversing
incoming despawn-source edges of the patched graph. -/
inductive Reach {R : Type} (D0 : Finset Entity) (rs : Finset R)
    (preds : R → Entity → Finset Entity) : Entity → Prop where
  | root {s} (h : s ∈ D0) : Reach D0 rs preds s
  | step {t s r} (ht : Reach D0 rs preds t) (hr : r ∈ rs) (h : s ∈ preds r t) :
      Reach D0 rs preds s

theorem iterate_succ_apply {α : Type} (f : α → α) (n) (x) :
    Nat.iterate f (n + 1) x = f (Nat.iterate f n x) :=
  congrFun (Function.iterate_succ' f n) x

/-- C-T2.1 (inflation): every step of the closure operator grows the set. -/
theorem cT2_1_infl {R : Type} (rs : Finset R)
    (preds : R → Entity → Finset Entity) (D0 D : Finset Entity) :
    D ⊆ closeStep rs preds D0 D :=
  Finset.subset_union_right.trans Finset.subset_union_left

/-- C-T2.1 (monotonicity): the closure operator is monotone in its input. -/
theorem cT2_1_mono {R : Type} (rs : Finset R)
    (preds : R → Entity → Finset Entity) (D0 D D' : Finset Entity)
    (h : D ⊆ D') : closeStep rs preds D0 D ⊆ closeStep rs preds D0 D' := by
  refine Finset.union_subset_union (Finset.union_subset_union_right h) ?_
  intro x hx
  rw [Finset.mem_biUnion] at hx ⊢
  obtain ⟨t, htD, hr⟩ := hx
  exact ⟨t, h htD, hr⟩

/-- An inflation makes the bounded iterate chain ascending. -/
theorem subset_iterate_of_infl {F : Finset Entity → Finset Entity}
    (hinfl : ∀ D, D ⊆ F D) : ∀ {n m}, n ≤ m →
    Nat.iterate F n ∅ ⊆ Nat.iterate F m ∅ := by
  intro n m hnm
  obtain ⟨d, rfl⟩ : ∃ d, m = n + d := ⟨m - n, by omega⟩
  clear hnm
  induction d with
  | zero => exact Finset.Subset.rfl
  | succ d ih =>
      refine ih.trans ?_
      show Nat.iterate F (n + d) ∅ ⊆ Nat.iterate F (n + d + 1) ∅
      rw [iterate_succ_apply]
      exact hinfl _

/-- Every iterate of the exact closure operator from the empty set lies in `U`. -/
theorem close_iterate_subset {R : Type} (rs : Finset R)
    (P : R → Entity → Option Entity) (preds : R → Entity → Finset Entity)
    (U : Finset Entity) (h_preds : ∀ r t s, s ∈ preds r t ↔ s ∈ U ∧ P r s = some t)
    (D0 : Finset Entity) (hD0 : D0 ⊆ U) : ∀ n,
    Nat.iterate (closeStep rs preds D0) n ∅ ⊆ U := by
  intro n
  induction n with
  | zero => intro x hx; exact absurd hx (by simp)
  | succ n ih =>
      rw [iterate_succ_apply]
      intro x hx
      rcases (mem_closeStep (D := Nat.iterate (closeStep rs preds D0) n ∅)).mp hx
        with h | h | ⟨t, ht, r, hr, hs⟩
      · exact hD0 h
      · exact ih h
      · exact (h_preds r t x).mp hs |>.1

/-- C-T2.1 (soundness of the iteration): every iterated identity is reachable. -/
theorem reach_of_iterate {R : Type} (rs : Finset R)
    (preds : R → Entity → Finset Entity) (D0 : Finset Entity) :
    ∀ n s, s ∈ Nat.iterate (closeStep rs preds D0) n ∅ → Reach D0 rs preds s := by
  intro n
  induction n with
  | zero => intro s h; exact absurd h (by simp)
  | succ n ih =>
      intro s h
      rw [iterate_succ_apply] at h
      rcases (mem_closeStep (D := Nat.iterate (closeStep rs preds D0) n ∅)).mp h
        with h | h | ⟨t, ht, r, hr, hs⟩
      · exact Reach.root h
      · exact ih _ h
      · exact Reach.step (ih _ ht) hr hs

/--
C-T2.1 (termination and fixed point): the bounded iteration of C-D2.7's
operator reaches a fixed point within `U.card` steps. All iterates stay
inside `U` (predecessors are bounded by `h_preds` and roots by `hD0`), and
each unfixed step strictly raises the cardinality, so `U.card` steps cannot
all be strict.

The model-faithfulness parameter `h_rs : ∀ r, r ∈ rs ↔ despawnRel mt r`
appears nowhere in the closure theorems: C-T2.1 is independent of relation
metadata, which is the freshness-independence the nominal construction relies
on.
-/
theorem cT2_1_fix {R : Type} (rs : Finset R) (P : R → Entity → Option Entity)
    (preds : R → Entity → Finset Entity) (U : Finset Entity)
    (h_preds : ∀ r t s, s ∈ preds r t ↔ s ∈ U ∧ P r s = some t)
    (D0 : Finset Entity) (hD0 : D0 ⊆ U) :
    Nat.iterate (closeStep rs preds D0) U.card ∅
      = closeStep rs preds D0 (Nat.iterate (closeStep rs preds D0) U.card ∅) := by
  have hinfl : ∀ D, D ⊆ closeStep rs preds D0 D := cT2_1_infl rs preds D0
  have hXU := close_iterate_subset rs P preds U h_preds D0 hD0
  have hplateau : ∀ k, Nat.iterate (closeStep rs preds D0) k ∅ =
      Nat.iterate (closeStep rs preds D0) (k + 1) ∅ →
      ∀ m, k ≤ m → Nat.iterate (closeStep rs preds D0) m ∅ =
        Nat.iterate (closeStep rs preds D0) k ∅ := by
    intro k hk m hm
    obtain ⟨d, rfl⟩ : ∃ d, m = k + d := ⟨m - k, by omega⟩
    clear hm
    induction d with
    | zero => rfl
    | succ d ih =>
        rw [show k + (d + 1) = k + d + 1 from by omega, iterate_succ_apply, ih]
        exact (iterate_succ_apply (closeStep rs preds D0) k ∅).symm.trans hk.symm
  have cardgrow : ∀ n, (∀ j, j < n → Nat.iterate (closeStep rs preds D0) j ∅ ≠
      Nat.iterate (closeStep rs preds D0) (j + 1) ∅) →
      n ≤ (Nat.iterate (closeStep rs preds D0) n ∅).card := by
    intro n
    induction n with
    | zero => intro _; omega
    | succ n ih =>
        intro hstrict
        have hs : ∀ j, j < n → Nat.iterate (closeStep rs preds D0) j ∅ ≠
            Nat.iterate (closeStep rs preds D0) (j + 1) ∅ := fun j hj => hstrict j (by omega)
        have sub : Nat.iterate (closeStep rs preds D0) n ∅ ⊆
            Nat.iterate (closeStep rs preds D0) (n + 1) ∅ := by
          rw [iterate_succ_apply]
          exact hinfl _
        have hlt : Nat.iterate (closeStep rs preds D0) n ∅ <
            Nat.iterate (closeStep rs preds D0) (n + 1) ∅ :=
          ⟨sub, fun hsup => hstrict n (by omega) (Finset.Subset.antisymm sub hsup)⟩
        have hcard := Finset.card_lt_card hlt
        have hib := ih hs
        omega
  by_contra hne
  have hne' : Nat.iterate (closeStep rs preds D0) U.card ∅ ≠
      Nat.iterate (closeStep rs preds D0) (U.card + 1) ∅ := by
    intro hkeq
    exact hne (hkeq.trans (iterate_succ_apply (closeStep rs preds D0) U.card ∅))
  have hstrict : ∀ j, j < U.card + 1 → Nat.iterate (closeStep rs preds D0) j ∅ ≠
      Nat.iterate (closeStep rs preds D0) (j + 1) ∅ := by
    intro j hj hkeq
    exact hne' ((hplateau j hkeq U.card (by omega)).trans
      (hplateau j hkeq (U.card + 1) (by omega)).symm)
  have hbig : U.card + 1 ≤ (Nat.iterate (closeStep rs preds D0) (U.card + 1) ∅).card :=
    cardgrow (U.card + 1) hstrict
  have hsmall : (Nat.iterate (closeStep rs preds D0) (U.card + 1) ∅).card ≤ U.card :=
    Finset.card_le_card (hXU _)
  omega

/--
C-T2.1 (exactness): the bounded iteration returns exactly the identities
reachable from `D0` by traversing incoming DespawnSources edges of the patched
graph, matching the reachability reference of the C-T2.1 proof.
-/
theorem cT2_1_reach {R : Type} (rs : Finset R) (P : R → Entity → Option Entity)
    (preds : R → Entity → Finset Entity) (U : Finset Entity)
    (h_preds : ∀ r t s, s ∈ preds r t ↔ s ∈ U ∧ P r s = some t)
    (D0 : Finset Entity) (hD0 : D0 ⊆ U) (s : Entity) :
    s ∈ Nat.iterate (closeStep rs preds D0) U.card ∅ ↔ Reach D0 rs preds s := by
  constructor
  · intro h
    exact reach_of_iterate rs preds D0 _ s h
  · intro h
    have hinfl : ∀ D, D ⊆ closeStep rs preds D0 D := cT2_1_infl rs preds D0
    induction h with
    | root hd =>
        refine subset_iterate_of_infl (n := 1) hinfl ?_ ?_
        · exact Finset.card_pos.mpr ⟨_, hD0 hd⟩
        · rw [iterate_succ_apply]
          exact mem_closeStep.mpr (Or.inl hd)
    | step _ hr hs ih =>
        have hmem : _ ∈ closeStep rs preds D0 (Nat.iterate (closeStep rs preds D0) U.card ∅) :=
          mem_closeStep.mpr (Or.inr (Or.inr ⟨_, ih, _, hr, hs⟩))
        rw [← cT2_1_fix rs P preds U h_preds D0 hD0] at hmem
        exact hmem

/--
C-T2.1 (minimality, with `cT2_1_reach`): the closure is the least set
containing `D0` and closed under the despawn-source edges. This uniqueness is
why root order and worklist order cannot change the result: the worklist
returns this set for every order of its pending roots and of each target's
candidates (`cT2_1_worklist`).
-/
theorem cT2_1_least {R : Type} (rs : Finset R)
    (preds : R → Entity → Finset Entity) (D0 D : Finset Entity)
    (hroots : D0 ⊆ D)
    (hclosed : closeStep rs preds D0 D ⊆ D) :
    ∀ s, Reach D0 rs preds s → s ∈ D := by
  intro s h
  induction h with
  | root hd => exact hroots hd
  | step _ hr hs ih =>
      refine hclosed ?_
      exact mem_closeStep.mpr (Or.inr (Or.inr ⟨_, ih, _, hr, hs⟩))

section Worklist

/-- One push of C-D2.7's worklist: `s` joins `D` and the pending list unless
it is already in `D`. -/
def pushNew (st : Finset Entity × List Entity) (s : Entity) : Finset Entity × List Entity :=
  if s ∈ st.1 then st else (insert s st.1, s :: st.2)

/-- The worklist loop of C-D2.7 with fuel: pop a target from the pending list,
then push each identity of `cands t` not yet in `D`. With exact candidates
`U.card` pops suffice, since each identity is pushed at most once
(`cT2_1_worklist`). -/
def worklist (cands : Entity → List Entity) : Nat → Finset Entity × List Entity → Finset Entity
  | 0, st => st.1
  | _ + 1, (D, []) => D
  | n + 1, (D, t :: pend) => worklist cands n ((cands t).foldl pushNew (D, pend))

/-- Pushing a list adds exactly its members not yet in `D`, each once, ahead
of the old pending list. -/
theorem foldl_pushNew : ∀ (l : List Entity) (D : Finset Entity) (pend : List Entity),
    ∃ new : List Entity, l.foldl pushNew (D, pend) = (D ∪ new.toFinset, new ++ pend) ∧
      new.Nodup ∧ (∀ x ∈ new, x ∉ D) ∧ (∀ x ∈ new, x ∈ l) ∧
      ∀ x ∈ l, x ∈ D ∪ new.toFinset
  | [], D, pend => ⟨[], by simp⟩
  | s :: l, D, pend => by
      by_cases hs : s ∈ D
      · obtain ⟨new, h, hnd, hnD, hnl, hl⟩ := foldl_pushNew l D pend
        refine ⟨new, ?_, hnd, hnD, fun x hx => List.mem_cons_of_mem s (hnl x hx), ?_⟩
        · rw [List.foldl_cons, pushNew, ite_eq_left hs]
          exact h
        · intro x hx
          rcases List.mem_cons.mp hx with rfl | hx
          · exact Finset.mem_union_left _ hs
          · exact hl x hx
      · obtain ⟨new, h, hnd, hnD, hnl, hl⟩ := foldl_pushNew l (insert s D) (s :: pend)
        refine ⟨new ++ [s], ?_, ?_, ?_, ?_, ?_⟩
        · rw [List.foldl_cons, pushNew, ite_eq_right hs, h]
          simp only [Prod.mk.injEq, List.append_assoc, List.cons_append, List.nil_append,
            and_true]
          ext x
          simp only [Finset.mem_union, Finset.mem_insert, List.mem_toFinset, List.mem_append,
            List.mem_singleton]
          tauto
        · refine List.nodup_append.mpr ⟨hnd, List.nodup_singleton s, ?_⟩
          intro x hx y hy
          rw [List.mem_singleton] at hy
          subst hy
          intro hxs
          subst hxs
          exact hnD x hx (Finset.mem_insert_self x D)
        · intro x hx
          rcases List.mem_append.mp hx with hx | hx
          · exact fun h => hnD x hx (Finset.mem_insert_of_mem h)
          · rw [List.mem_singleton.mp hx]; exact hs
        · intro x hx
          rcases List.mem_append.mp hx with hx | hx
          · exact List.mem_cons_of_mem s (hnl x hx)
          · rw [List.mem_singleton.mp hx]; exact List.mem_cons_self
        · intro x hx
          have hx' : x ∈ insert s D ∪ new.toFinset := by
            rcases List.mem_cons.mp hx with rfl | hx
            · exact Finset.mem_union_left _ (Finset.mem_insert_self x D)
            · exact hl x hx
          simp only [Finset.mem_union, Finset.mem_insert, List.mem_toFinset,
            List.mem_append, List.mem_singleton] at hx' ⊢
          tauto

variable {R : Type} (rs : Finset R) (P : R → Entity → Option Entity)
  (preds : R → Entity → Finset Entity) (U : Finset Entity)
  (h_preds : ∀ r t s, s ∈ preds r t ↔ s ∈ U ∧ P r s = some t)
  (D0 : Finset Entity) (hD0 : D0 ⊆ U)

include h_preds hD0 in
/-- A set between `D0` and the closure that is closed under predecessors is the
closure. -/
theorem eq_closure_of_closed {D : Finset Entity} (hroots : D0 ⊆ D)
    (hsub : D ⊆ Nat.iterate (closeStep rs preds D0) U.card ∅)
    (hclosed : ∀ t ∈ D, ∀ r ∈ rs, ∀ s ∈ preds r t, s ∈ D) :
    D = Nat.iterate (closeStep rs preds D0) U.card ∅ := by
  refine Finset.Subset.antisymm hsub fun s hs => ?_
  refine cT2_1_least rs preds D0 D hroots (fun x hx => ?_) s
    ((cT2_1_reach rs P preds U h_preds D0 hD0 s).mp hs)
  rcases mem_closeStep.mp hx with h | h | ⟨t, ht, r, hr, hx⟩
  · exact hroots h
  · exact h
  · exact hclosed t ht r hr x hx

include h_preds hD0 in
/-- The loop invariant of C-D2.7's worklist: `D` lies between `D0` and the
closure, the pending list is duplicate free inside `D`, every popped member of
`D` has its predecessors in `D`, and the fuel covers one pop per identity of
`U` not yet popped. -/
theorem worklist_inv (cands : Entity → List Entity)
    (h_cands : ∀ t s, s ∈ cands t ↔ ∃ r ∈ rs, s ∈ preds r t) :
    ∀ (n : Nat) (D : Finset Entity) (pend : List Entity), D0 ⊆ D →
      D ⊆ Nat.iterate (closeStep rs preds D0) U.card ∅ → pend.Nodup →
      (∀ x ∈ pend, x ∈ D) → (∀ t ∈ D, t ∉ pend → ∀ r ∈ rs, ∀ s ∈ preds r t, s ∈ D) →
      U.card + pend.length ≤ n + D.card →
      worklist cands n (D, pend) = Nat.iterate (closeStep rs preds D0) U.card ∅ := by
  have hfix := cT2_1_fix rs P preds U h_preds D0 hD0
  have hXU := close_iterate_subset rs P preds U h_preds D0 hD0 U.card
  intro n
  induction n with
  | zero =>
      intro D pend hroots hsub hnd hpD hclosed hfuel
      have hDU : D.card ≤ U.card := Finset.card_le_card (hsub.trans hXU)
      have hnil : pend = [] := List.eq_nil_of_length_eq_zero (by omega)
      subst hnil
      exact eq_closure_of_closed rs P preds U h_preds D0 hD0 hroots hsub
        fun t ht => hclosed t ht List.not_mem_nil
  | succ n ih =>
      intro D pend hroots hsub hnd hpD hclosed hfuel
      cases pend with
      | nil =>
          exact eq_closure_of_closed rs P preds U h_preds D0 hD0 hroots hsub
            fun t ht => hclosed t ht List.not_mem_nil
      | cons t pend =>
          show worklist cands n ((cands t).foldl pushNew (D, pend)) = _
          obtain ⟨new, h, hnnd, hnD, hnl, hl⟩ := foldl_pushNew (cands t) D pend
          rw [h]
          have htD : t ∈ D := hpD t List.mem_cons_self
          have hpend : pend.Nodup := (List.nodup_cons.mp hnd).2
          have htp : t ∉ pend := (List.nodup_cons.mp hnd).1
          have hdisj : Disjoint D new.toFinset := by
            rw [Finset.disjoint_left]
            exact fun x hxD hxn => hnD x (List.mem_toFinset.mp hxn) hxD
          refine ih _ _ (hroots.trans Finset.subset_union_left) ?_ ?_ ?_ ?_ ?_
          · refine Finset.union_subset hsub fun x hx => ?_
            obtain ⟨r, hr, hxp⟩ := (h_cands t x).mp (hnl x (List.mem_toFinset.mp hx))
            rw [hfix]
            exact mem_closeStep.mpr (Or.inr (Or.inr ⟨t, hsub htD, r, hr, hxp⟩))
          · refine List.nodup_append.mpr ⟨hnnd, hpend, ?_⟩
            intro x hx y hy hxy
            subst hxy
            exact hnD x hx (hpD x (List.mem_cons_of_mem t hy))
          · intro x hx
            rcases List.mem_append.mp hx with hx | hx
            · exact Finset.mem_union_right _ (List.mem_toFinset.mpr hx)
            · exact Finset.mem_union_left _ (hpD x (List.mem_cons_of_mem t hx))
          · intro t' ht' ht'p r hr s hs
            have ht'D : t' ∈ D := by
              rcases Finset.mem_union.mp ht' with h | h
              · exact h
              · exact absurd (List.mem_append_left pend (List.mem_toFinset.mp h)) ht'p
            by_cases htt : t' = t
            · subst htt
              exact hl s ((h_cands t' s).mpr ⟨r, hr, hs⟩)
            · refine Finset.mem_union_left _ (hclosed t' ht'D ?_ r hr s hs)
              rintro (_ | ⟨_, hmem⟩)
              · exact htt rfl
              · exact ht'p (List.mem_append_right new hmem)
          · rw [Finset.card_union_of_disjoint hdisj, List.toFinset_card_of_nodup hnnd,
              List.length_append]
            simp only [List.length_cons] at hfuel
            omega

include h_preds hD0 in
/--
C-T2.1 (the worklist): C-D2.7's worklist, started from `D0` with its members
pending once each and run with exact predecessor candidates, halts within
`U.card` pops and returns exactly the closure: any fuel from `U.card` on gives
the same result.
-/
theorem cT2_1_worklist (cands : Entity → List Entity)
    (h_cands : ∀ t s, s ∈ cands t ↔ ∃ r ∈ rs, s ∈ preds r t)
    (l0 : List Entity) (hl0 : l0.Nodup) (hl0D : ∀ x, x ∈ l0 ↔ x ∈ D0)
    {n : Nat} (hn : U.card ≤ n) :
    worklist cands n (D0, l0) = Nat.iterate (closeStep rs preds D0) U.card ∅ := by
  refine worklist_inv rs P preds U h_preds D0 hD0 cands h_cands n D0 l0 Finset.Subset.rfl
    ?_ hl0 (fun x hx => (hl0D x).mp hx) (fun t ht htl => absurd ((hl0D t).mpr ht) htl) ?_
  · intro x hx
    rw [cT2_1_fix rs P preds U h_preds D0 hD0]
    exact mem_closeStep.mpr (Or.inl hx)
  · have : l0.length = D0.card := by
      rw [← List.toFinset_card_of_nodup hl0]
      congr 1
      ext x
      rw [List.mem_toFinset]
      exact hl0D x
    omega

end Worklist

/-- The live set `L' = U minus D` of C-D2.7. -/
def live' (U D : Finset Entity) : Finset Entity := U \ D

/--
The bounded `reparent(target, P*, D)` loop of C-D2.8, given fuel instead of a
seen set: each step consumes one unit of fuel and follows the relation through
one member of `D`. The spec's `seen`-set loop agrees with this fuel form on
the outcome by `cT2_2_walk_some` and `cT2_2_walk_first`.
-/
def reparentWalk (f : Entity → Option Entity) (D : Finset Entity) :
    Nat → Entity → Option Entity
  | 0, _ => none
  | n + 1, t =>
      if t ∉ D then some t
      else match f t with
      | none => none
      | some t' => reparentWalk f D n t'

theorem reparentWalk_succ (f : Entity → Option Entity) (D : Finset Entity) (n t) :
    reparentWalk f D (n + 1) t =
      if t ∉ D then some t
      else match f t with
      | none => none
      | some t' => reparentWalk f D n t' := rfl

/-- `ReparentPath f D t v`: following `f` from `t` through zero or more
members of `D`, all with defined targets, reaches `v` outside `D`: the first
survivor of the C-D2.8 walk. -/
inductive ReparentPath (f : Entity → Option Entity) (D : Finset Entity) :
    Entity → Entity → Prop where
  | nil {t} (ht : t ∉ D) : ReparentPath f D t t
  | cons {t t' v} (ht : t ∈ D) (hf : f t = some t') (h : ReparentPath f D t' v) :
      ReparentPath f D t v

/-- The functional graph has at most one first survivor, by determinism. -/
theorem ReparentPath.unique {f : Entity → Option Entity} {D : Finset Entity}
    {t v} (h : ReparentPath f D t v) : ∀ {v'}, ReparentPath f D t v' → v = v' := by
  induction h with
  | nil ht =>
      intro v' h'
      cases h' with
      | nil _ => rfl
      | cons ht' _ _ => exact absurd ht' ht
  | cons ht hf _ ih =>
      intro v' h'
      cases h' with
      | nil ht' => exact absurd ht ht'
      | cons _ hf' hp' =>
          have ht2 : _ = _ := Option.some_inj.mp (hf.symm.trans hf')
          subst ht2
          exact ih hp'

/-- Soundness of the walk: any value it returns is a first survivor. -/
theorem cT2_2_walk_some {f : Entity → Option Entity} {D : Finset Entity} :
    ∀ n t v, reparentWalk f D n t = some v → ReparentPath f D t v ∧ v ∉ D := by
  intro n
  induction n with
  | zero => intro t v h; exact absurd h (by simp [reparentWalk])
  | succ n ih =>
      intro t v h
      rw [reparentWalk_succ] at h
      by_cases hd : t ∈ D
      · rw [ite_neg' (by simpa using hd)] at h
        rcases hf : f t with _|t'
        · rw [hf] at h
          exact absurd h (by simp)
        · rw [hf] at h
          obtain ⟨hp, hv⟩ := ih t' v h
          exact ⟨ReparentPath.cons hd hf hp, hv⟩
      · rw [ite_pos' hd] at h
        have htt : _ = _ := Option.some_inj.mp h
        subst htt
        exact ⟨ReparentPath.nil hd, hd⟩

/-- The `n`-th iterate of `f` from `t`: `nth 0 t = t`, and each further step
applies `f` to the previous value. -/
def nth (f : Entity → Option Entity) : Nat → Entity → Option Entity
  | 0, t => some t
  | n + 1, t => (nth f n t).bind f

theorem nth_succ {f : Entity → Option Entity} (n t) :
    nth f (n + 1) t = (nth f n t).bind f := rfl

/-- Once `f` steps from `t` to `t'`, the chains from `t` and `t'` coincide up
to a one-step shift. -/
theorem nth_step {f : Entity → Option Entity} {t t'} (hf : f t = some t') :
    ∀ n, nth f (n + 1) t = nth f n t' := by
  intro n
  induction n with
  | zero => exact hf
  | succ n ih =>
      show (nth f (n + 1) t).bind f = (nth f n t').bind f
      rw [ih]

/-- Iteration through a fixed `f` commutes with one application of `f`. -/
theorem nth_swap {f : Entity → Option Entity} : ∀ (j : Nat) (x : Entity),
    (nth f j x).bind f = (f x).bind (nth f j) := by
  intro j
  induction j with
  | zero => intro x; cases h : f x <;> simp [nth, h]
  | succ j ih =>
      intro x
      rw [nth_succ]
      rw [show nth f (j + 1) = fun y => (nth f j y).bind f from funext fun y => nth_succ j y]
      have bas : ∀ (X : Option Entity), (X.bind (nth f j)).bind f =
          X.bind (fun y => (nth f j y).bind f) := by
        intro X
        cases X <;> rfl
      rw [← bas, ← ih x]

/-- `nth` composes by addition of the step count. -/
theorem nth_add {f : Entity → Option Entity} : ∀ (i j : Nat) (t : Entity),
    nth f (i + j) t = (nth f i t).bind (nth f j) := by
  intro i
  induction i with
  | zero =>
      intro j t
      rw [Nat.zero_add]
      cases j <;> rfl
  | succ i ih =>
      intro j t
      rw [show i + 1 + j = i + j + 1 from by omega, nth_succ, nth_succ, ih]
      rcases hz : nth f i t with _|z
      · rfl
      · exact nth_swap j z

/-- If step `m + 1` lands on `v`, step `m` landed on some `x` with `f x = v`. -/
theorem nth_succ_bind {f : Entity → Option Entity} {n t v}
    (h : nth f (n + 1) t = some v) : ∃ x, nth f n t = some x ∧ f x = some v := by
  rw [nth_succ, Option.bind_eq_some_iff] at h
  obtain ⟨x, h1, h2⟩ := h
  exact ⟨x, h1, h2⟩

/-- `WalkChain f D m t`: the first `m` `f`-steps from `t` are defined and land
in `D`, and the value at step `m` is defined: the configuration the C-D2.8
loop reaches when it stops. -/
def WalkChain (f : Entity → Option Entity) (D : Finset Entity) (m : Nat)
    (t : Entity) : Prop :=
  ∀ i, i ≤ m → ∃ d, nth f i t = some d ∧ (i < m → d ∈ D)

/-- A first-survivor path is a chain of some length ending outside `D`. -/
theorem ReparentPath.chain {f : Entity → Option Entity} {D : Finset Entity} :
    ∀ {t v}, ReparentPath f D t v →
      ∃ m, nth f m t = some v ∧ v ∉ D ∧ WalkChain f D m t := by
  intro t v h
  induction h with
  | @nil a ha =>
      refine ⟨0, rfl, ha, ?_⟩
      intro i hi
      cases i with
      | zero => exact ⟨a, rfl, fun h => absurd h (by omega)⟩
      | succ i' => exact absurd hi (by omega)
  | @cons a b c ha hab hrec ih =>
      obtain ⟨m, hm, hv, hc⟩ := ih
      refine ⟨m + 1, ?_, hv, ?_⟩
      · rw [nth_step hab m]
        exact hm
      · intro i hi
        cases i with
        | zero => exact ⟨a, rfl, fun _ => ha⟩
        | succ i' =>
            obtain ⟨d, hd, hD⟩ := hc i' (by omega)
            exact ⟨d, by rw [nth_step hab]; exact hd, fun hlt' => hD (by omega)⟩

/-- A chain whose end leaves `D` has length at most `D.card`: a repeat among
the in-`D` steps cycles forever and never reaches the outside end. -/
theorem WalkChain.le_card {f : Entity → Option Entity} {D : Finset Entity}
    {m : Nat} {t : Entity} (hc : WalkChain f D m t)
    (hv : ∃ v, nth f m t = some v ∧ v ∉ D) :
    m ≤ D.card := by
  obtain ⟨v, hv, hvD⟩ := hv
  have hmem : ∀ i, i < m → ∃ d, nth f i t = some d ∧ d ∈ D := by
    intro i hi
    obtain ⟨d, hd, hD⟩ := hc i (Nat.le_of_lt hi)
    exact ⟨d, hd, hD hi⟩
  let g : Fin m → Entity := fun i => Classical.choose (hmem i.1 i.2)
  have hg : ∀ i : Fin m, nth f i.1 t = some (g i) ∧ g i ∈ D :=
    fun i => Classical.choose_spec (hmem i.1 i.2)
  have hrepeat : ∀ i j (hi : i < m) (hj : j < m), i < j →
      Classical.choose (hmem i hi) ≠ Classical.choose (hmem j hj) := by
    intro i j hi hj hij heq
    let x := Classical.choose (hmem i hi)
    have hbx : nth f j t = some x := by
      obtain ⟨h1, _⟩ := Classical.choose_spec (hmem j hj)
      rw [show Classical.choose (hmem j hj) = x from heq.symm] at h1
      exact h1
    have hmv : nth f (m - j) x = some v := by
      have hb : j ≤ m := by omega
      have hrew : nth f m t = nth f (j + (m - j)) t :=
        (congrArg (fun q => nth f q t) (Nat.add_sub_cancel' hb)).symm
      rw [← hv, hrew, nth_add, hbx]
      rfl
    have hinD : ∀ r d, r < m - i → nth f r x = some d → d ∈ D := by
      intro r d hr hrd
      have h1 : nth f (i + r) t = some d := by
        obtain ⟨hx, _⟩ := Classical.choose_spec (hmem i hi)
        rw [nth_add, hx]
        exact hrd
      obtain ⟨y, hy, hyD⟩ := hmem (i + r) (by omega)
      have hyd : y = d := Option.some_inj.mp (hy.symm.trans h1)
      rw [← hyd]
      exact hyD
    exact absurd (hinD (m - j) v (by omega) hmv) hvD
  have hinj : Function.Injective g := by
    intro a b hab
    apply Fin.eq_of_val_eq
    rcases Nat.lt_trichotomy a.1 b.1 with hlt | heq | hgt
    · exact absurd hab (hrepeat a.1 b.1 a.2 b.2 hlt)
    · exact heq
    · exact absurd hab.symm (hrepeat b.1 a.1 b.2 a.2 hgt)
  have hsub : Finset.image g Finset.univ ⊆ D := by
    intro x hx
    obtain ⟨i, _, rfl⟩ := Finset.mem_image.mp hx
    obtain ⟨_, hxD⟩ := hg i
    exact hxD
  have hcard : (Finset.image g Finset.univ).card = m := by
    rw [Finset.card_image_of_injective _ hinj, Finset.card_univ, Fintype.card_fin]
  rw [← hcard]
  exact Finset.card_le_card hsub

/-- `D.card + 1` fuel suffices for the walk to reach any first survivor: the
walk consumes one fuel unit per member of `D`, and a path uses at most
`D.card` of them. -/
theorem WalkChain.walk {f : Entity → Option Entity} {D : Finset Entity} :
    ∀ m t v, WalkChain f D m t → nth f m t = some v → v ∉ D →
      reparentWalk f D (m + 1) t = some v := by
  intro m
  induction m with
  | zero =>
      intro t v hc hn hv
      have hvt : _ = _ := Option.some_inj.mp hn
      subst hvt
      rw [reparentWalk_succ, ite_pos' hv]
  | succ m ih =>
      intro t v hc hn hv
      obtain ⟨e, he, _⟩ := hc 1 (by omega)
      have h1 : nth f 1 t = f t := rfl
      have hf : f t = some e := h1.trans he
      have ht : t ∈ D := by
        obtain ⟨d, hd, hD⟩ := hc 0 (by omega)
        have htd : _ = _ := Option.some_inj.mp hd
        subst htd
        exact hD (by omega)
      have hc' : WalkChain f D m e := by
        intro i hi
        obtain ⟨d, hd, hD⟩ := hc (i + 1) (by omega)
        exact ⟨d, by rw [← nth_step hf]; exact hd, fun hlt => hD (by omega)⟩
      have hn' : nth f m e = some v := by
        rw [← nth_step hf m]
        exact hn
      have hw : reparentWalk f D (m + 1) e = some v := ih e v hc' hn' hv
      rw [reparentWalk_succ, ite_neg' (by simpa using ht), hf]
      exact hw

/-- Once a walk succeeds, extra fuel keeps the result. -/
theorem reparentWalk_some_succ {f : Entity → Option Entity} {D : Finset Entity} :
    ∀ {n t v}, reparentWalk f D n t = some v → reparentWalk f D (n + 1) t = some v := by
  intro n
  induction n with
  | zero => intro t v h; exact absurd h (by simp [reparentWalk])
  | succ n ih =>
      intro t v h
      rw [reparentWalk_succ] at h ⊢
      by_cases hd : t ∈ D
      · rw [ite_neg' (by simpa using hd)] at h ⊢
        rcases hf : f t with _|t'
        · rw [hf] at h
          exact absurd h (by simp)
        · rw [hf] at h
          exact ih h
      · rw [ite_pos' hd] at h ⊢
        exact h

/-- More fuel still keeps the result. -/
theorem reparentWalk_le {f : Entity → Option Entity} {D : Finset Entity} :
    ∀ {n m t v}, n ≤ m → reparentWalk f D n t = some v →
      reparentWalk f D m t = some v := by
  intro n m t v hnm h
  obtain ⟨d, rfl⟩ : ∃ d, m = n + d := ⟨m - n, (Nat.add_sub_cancel' hnm).symm⟩
  induction d with
  | zero => exact h
  | succ d ih =>
      rw [show n + (d + 1) = n + d + 1 from by omega]
      exact reparentWalk_some_succ (ih (by omega))

/--
C-T2.2 (completeness of the fuel walk): with `D.card + 1` fuel the walk
returns the first survivor of the original same-relation path.
-/
theorem cT2_2_walk_first {f : Entity → Option Entity} {D : Finset Entity} {t v}
    (h : ReparentPath f D t v) : reparentWalk f D (D.card + 1) t = some v := by
  obtain ⟨m, hm, hv, hc⟩ := h.chain
  have hm' : m ≤ D.card := hc.le_card ⟨v, hm, hv⟩
  have hw : reparentWalk f D (m + 1) t = some v := hc.walk m t v hm hv
  exact reparentWalk_le (by omega) hw

/--
C-T2.2 (the `none` case): the walk fails exactly when no survivor occurs on
the path. Walking more than `D.card` times without exiting `D` repeats an
identity, and in a functional graph the repeated suffix never exits; the
pigeonhole bound is `WalkChain.le_card`.
-/
theorem cT2_2_walk_none {f : Entity → Option Entity} {D : Finset Entity} {t : Entity}
    (h : ∀ v, ¬ ReparentPath f D t v) : reparentWalk f D (D.card + 1) t = none := by
  rcases h' : reparentWalk f D (D.card + 1) t with _|v
  · rfl
  · exact absurd (cT2_2_walk_some _ _ _ h').1 (h v)

/--
The per-slot repair of C-D2.8, from `P r s`, `D`, and the cascade of `mt r`:
retain a live target, follow a reparent target through `D` to its first
survivor, and clear a detach target in `D`. A DespawnSources survivor cannot
point into `D` by C-D2.7 (`cT2_2_despawn_survivor`), so the despawn branch
cannot fire on the death closure; its `none` keeps the function total.
`repairTarget` is a pure function of `P r s`, `D`, and `mt r` (C-T2.2: each
repair reads only `P*` and `D`), so its result cannot depend on repair
iteration order.
-/
def repairTarget {R : Type} (mt : R → RelMeta)
    (P : R → Entity → Option Entity)
    (D L' : Finset Entity) (r : R) (s : Entity) : Option Entity :=
  match P r s with
    | none => none
    | some t =>
        if t ∈ L' then some t
        else if reparentRel mt r then reparentWalk (P r) D (D.card + 1) t
        else none

/--
C-T2.2 (endpoint safety): every repaired target is a survivor of `live' U D`,
given the C-T2.1 assumption that patched targets lie in `U`.
-/
theorem cT2_2_endpoint {R : Type} (mt : R → RelMeta) (r : R)
    (P : R → Entity → Option Entity) (U D : Finset Entity)
    (hP : ∀ x y, P r x = some y → y ∈ U) (s v : Entity)
    (h : repairTarget mt P D (live' U D) r s = some v) : v ∈ live' U D := by
  classical
  simp only [repairTarget] at h
  rcases h' : P r s with _|t
  · exact absurd h (by simp [h'])
  · rw [h'] at h
    simp only at h
    by_cases hL : t ∈ live' U D
    · rw [ite_pos' hL] at h
      rw [← Option.some_inj.mp h]
      exact hL
    · rw [ite_neg' hL] at h
      by_cases hrr : reparentRel mt r
      · rw [ite_pos' hrr] at h
        obtain ⟨hp, hv⟩ := cT2_2_walk_some _ _ _ h
        obtain ⟨m, hm, _, _⟩ := hp.chain
        have hU : v ∈ U := by
          rcases m with _|k
          · rw [← Option.some_inj.mp hm]
            exact hP s t h'
          · obtain ⟨x, _, hfx⟩ := nth_succ_bind hm
            exact hP x v hfx
        exact Finset.mem_sdiff.mpr ⟨hU, hv⟩
      · rw [ite_neg' hrr] at h
        exact absurd h (by simp)

/-- C-T2.2: the repair reads only `P r`, so equal reads of the fixed patched
graph give equal repairs. -/
theorem cT2_2_congr {R : Type} (mt : R → RelMeta) (r : R)
    (P P' : R → Entity → Option Entity) (D L' : Finset Entity) (s : Entity)
    (h : ∀ x, P r x = P' r x) :
    repairTarget mt P D L' r s = repairTarget mt P' D L' r s := by
  classical
  unfold repairTarget
  rcases h1 : P r s with _|t
  · rw [show P' r s = none by rw [← h s, h1]]
  · rw [show P' r s = some t by rw [← h s, h1]]
    simp only
    by_cases hL : t ∈ L'
    · rw [ite_pos' hL, ite_pos' hL]
    · rw [ite_neg' hL, ite_neg' hL]
      by_cases hrr : reparentRel mt r
      · rw [ite_pos' hrr, ite_pos' hrr]
        exact congrArg (fun g => reparentWalk g D (D.card + 1) t) (funext h)
      · rw [ite_neg' hrr, ite_neg' hrr]

/-- Any map sending each `f`-edge to a `g`-walk sends each `f`-walk to a
`g`-walk. -/
theorem GraphReach.lift {f g : Entity → Option Entity}
    (h : ∀ a b, f a = some b → GraphReach g a b) :
    ∀ {a b}, GraphReach f a b → GraphReach g a b := by
  intro a b hr
  induction hr with
  | edge hab => exact h _ _ hab
  | trans _ _ ih1 ih2 => exact GraphReach.trans ih1 ih2

/-- Every first-survivor path is a functional-graph walk, or trivial. -/
theorem ReparentPath.graphReach {f : Entity → Option Entity} {D : Finset Entity} :
    ∀ {t v}, ReparentPath f D t v → GraphReach f t v ∨ t = v := by
  intro t v h
  induction h with
  | nil _ => exact Or.inr rfl
  | cons _ hf _ ih =>
      rcases ih with hgr | heq
      · exact Or.inl (GraphReach.trans (GraphReach.edge hf) hgr)
      · rw [← heq]
        exact Or.inl (GraphReach.edge hf)

/--
Expanding every repaired edge into its nonempty original path: a repaired
edge is a directed walk in `P*` (C-T2.2).
-/
theorem repairTarget.graphReach {R : Type} (mt : R → RelMeta) (r : R)
    (P : R → Entity → Option Entity) (D L' : Finset Entity) {s v}
    (h : repairTarget mt P D L' r s = some v) : GraphReach (P r) s v := by
  classical
  unfold repairTarget at h
  rcases h' : P r s with _|t
  · exact absurd h (by simp [h'])
  · rw [h'] at h
    simp only at h
    by_cases hL : t ∈ L'
    · rw [ite_pos' hL] at h
      exact GraphReach.edge (h'.trans h)
    · rw [ite_neg' hL] at h
      by_cases hrr : reparentRel mt r
      · rw [ite_pos' hrr] at h
        obtain ⟨hp, _⟩ := cT2_2_walk_some _ _ _ h
        rcases hp.graphReach with hgr | heq
        · exact GraphReach.trans (GraphReach.edge h') hgr
        · rw [← heq]
          exact GraphReach.edge h'
      · rw [ite_neg' hrr] at h
        exact absurd h (by simp)

/--
C-T2.2 (acyclicity preservation): if the patched relation graph is acyclic,
the repaired graph has no cycle. A repaired cycle expands into a closed
directed walk in `P*`, contradicting acyclicity. The statement covers the
unrepaired-target branches too, and restricting the repaired graph to
survivors only removes edges. The registered `acyclic` flag enters at the
C-D2.8 final validation, not here.
-/
theorem cT2_2_acyclic {R : Type} (mt : R → RelMeta) (r : R)
    (P : R → Entity → Option Entity) (D L' : Finset Entity)
    (hP : GraphAcyclic (P r)) : GraphAcyclic (repairTarget mt P D L' r) := by
  intro e hreach
  have : GraphReach (P r) e e :=
    GraphReach.lift (fun a b hh => repairTarget.graphReach mt r P D L' hh) hreach
  exact hP e this

/-! ## Bounded walks: deciding reachability on a finite domain -/

/-- A defined step `n` of a walk has every earlier step defined. -/
theorem nth_some_of_le {f : Entity → Option Entity} {n : Nat} {a b : Entity}
    (h : nth f n a = some b) : ∀ i, i ≤ n → ∃ x, nth f i a = some x := by
  intro i hi
  obtain ⟨d, rfl⟩ : ∃ d, n = i + d := ⟨n - i, by omega⟩
  rw [nth_add] at h
  rcases hx : nth f i a with _ | x
  · rw [hx] at h
    exact absurd h (by simp)
  · exact ⟨x, rfl⟩

/-- Shortest walks: when `f` steps only out of `S`, a walk of `n` steps from
`a` to `b` whose stops after the start satisfy `P` has a counterpart of at
most `S.card` steps, positive when `n` is, whose stops after the start also
satisfy `P`. A longer walk visits some member of `S` twice before its end,
and cutting the loop between the two visits keeps every remaining stop. -/
theorem nth_shortcut {f : Entity → Option Entity} {S : Finset Entity}
    (hS : ∀ s, s ∉ S → f s = none) (P : Entity → Prop) :
    ∀ n a b, nth f n a = some b →
      (∀ k u, 0 < k → k ≤ n → nth f k a = some u → P u) →
      ∃ n', n' ≤ S.card ∧ (0 < n → 0 < n') ∧ nth f n' a = some b ∧
        ∀ k u, 0 < k → k ≤ n' → nth f k a = some u → P u := by
  intro n
  induction n using Nat.strong_induction_on with
  | _ n ih =>
  intro a b hn hP
  by_cases hle : n ≤ S.card
  · exact ⟨n, hle, id, hn, hP⟩
  have hstop : ∀ i, i < n → ∃ x, nth f i a = some x ∧ x ∈ S := by
    intro i hi
    obtain ⟨x, hx⟩ := nth_some_of_le hn i (by omega)
    obtain ⟨y, hy⟩ := nth_some_of_le hn (i + 1) (by omega)
    refine ⟨x, hx, ?_⟩
    by_contra hxS
    rw [nth_succ, hx] at hy
    have hfx : f x = some y := hy
    rw [hS x hxS] at hfx
    exact absurd hfx (by simp)
  have key : ∀ i j, i < j → j < n → nth f i a = nth f j a →
      ∃ n', n' ≤ S.card ∧ (0 < n → 0 < n') ∧ nth f n' a = some b ∧
        ∀ k u, 0 < k → k ≤ n' → nth f k a = some u → P u := by
    intro i j hij hjn heq
    obtain ⟨x, hx, -⟩ := hstop i (by omega)
    have hjx : nth f j a = some x := heq ▸ hx
    have hbn : nth f (n - j) x = some b := by
      have h0 : nth f (j + (n - j)) a = some b := by
        rw [Nat.add_sub_cancel' (by omega)]
        exact hn
      rw [nth_add, hjx] at h0
      exact h0
    have hn'' : nth f (i + (n - j)) a = some b := by
      rw [nth_add, hx]
      exact hbn
    have hP'' : ∀ k u, 0 < k → k ≤ i + (n - j) → nth f k a = some u → P u := by
      intro k u hk hkn hu
      by_cases hki : k ≤ i
      · exact hP k u hk (by omega) hu
      · have h1 : nth f (i + (k - i)) a = nth f (k - i) x := by
          rw [nth_add, hx]
          rfl
        rw [Nat.add_sub_cancel' (by omega)] at h1
        have h2 : nth f (j + (k - i)) a = nth f (k - i) x := by
          rw [nth_add, hjx]
          rfl
        exact hP (j + (k - i)) u (by omega) (by omega) (by rw [h2, ← h1]; exact hu)
    obtain ⟨n', h1, h2, h3, h4⟩ := ih (i + (n - j)) (by omega) a b hn'' hP''
    exact ⟨n', h1, fun _ => h2 (by omega), h3, h4⟩
  have hmaps : ∀ i ∈ Finset.range n, (nth f i a).getD 0 ∈ S := by
    intro i hi
    obtain ⟨x, hx, hxS⟩ := hstop i (Finset.mem_range.mp hi)
    rw [hx]
    exact hxS
  obtain ⟨i, hi, j, hj, hij, hg⟩ := Finset.exists_ne_map_eq_of_card_lt_of_maps_to
    (by rw [Finset.card_range]; omega) hmaps
  have hi' := Finset.mem_range.mp hi
  have hj' := Finset.mem_range.mp hj
  obtain ⟨x, hx, -⟩ := hstop i hi'
  obtain ⟨y, hy, -⟩ := hstop j hj'
  have hxy : nth f i a = nth f j a := by
    rw [hx, hy] at hg ⊢
    exact congrArg some hg
  rcases Nat.lt_or_gt_of_ne hij with h | h
  · exact key i j h hj' hxy
  · exact key j i h hi' hxy.symm

/-- A walk is a positive number of steps of `f`. -/
theorem graphReach_iff_nth {f : Entity → Option Entity} {a b : Entity} :
    GraphReach f a b ↔ ∃ n, 0 < n ∧ nth f n a = some b := by
  constructor
  · intro h
    induction h with
    | edge hab => exact ⟨1, by omega, hab⟩
    | @trans a b c _ _ ih1 ih2 =>
        obtain ⟨n1, h1, hn1⟩ := ih1
        obtain ⟨n2, _, hn2⟩ := ih2
        refine ⟨n1 + n2, by omega, ?_⟩
        rw [nth_add, hn1]
        exact hn2
  · rintro ⟨n, hn, h⟩
    induction n generalizing b with
    | zero => exact absurd hn (by omega)
    | succ m ih =>
        obtain ⟨x, hx, hfx⟩ := nth_succ_bind h
        rcases Nat.eq_zero_or_pos m with rfl | hm
        · have hax : a = x := Option.some_inj.mp hx
          subst hax
          exact GraphReach.edge hfx
        · exact GraphReach.trans (ih hm hx) (GraphReach.edge hfx)

/-- A walk from `a` whose first step is `a -> c` ends at `c` or continues
from `c`: `f` is functional. -/
theorem GraphReach.step_inv {f : Entity → Option Entity} {a b c : Entity}
    (hr : GraphReach f a b) (hc : f a = some c) : c = b ∨ GraphReach f c b := by
  obtain ⟨n, hn, h⟩ := graphReach_iff_nth.mp hr
  obtain ⟨m, rfl⟩ : ∃ m, n = m + 1 := ⟨n - 1, by omega⟩
  rw [nth_step hc m] at h
  rcases Nat.eq_zero_or_pos m with rfl | hm
  · exact Or.inl (Option.some_inj.mp h)
  · exact Or.inr (graphReach_iff_nth.mpr ⟨m, hm, h⟩)

/-- A walk from a fixed point of `f` stays there. -/
theorem GraphReach.eq_of_fixed {f : Entity → Option Entity} {a b : Entity}
    (hf : f a = some a) (hr : GraphReach f a b) : b = a := by
  obtain ⟨n, -, h⟩ := graphReach_iff_nth.mp hr
  have hfix : ∀ k, nth f k a = some a := by
    intro k
    induction k with
    | zero => rfl
    | succ k ih => rw [nth_step hf k, ih]
  exact Option.some_inj.mp (h.symm.trans (hfix n))

/-- Reachability on a finite domain: when `f` steps only out of `S`, a walk
exists exactly when one of between 1 and `S.card` steps does. -/
theorem graphReach_iff_bounded {f : Entity → Option Entity} {S : Finset Entity}
    (hS : ∀ s, s ∉ S → f s = none) {a b : Entity} :
    GraphReach f a b ↔ ∃ n ∈ Finset.Icc 1 S.card, nth f n a = some b := by
  rw [graphReach_iff_nth]
  constructor
  · rintro ⟨n, hn, h⟩
    obtain ⟨n', h1, h2, h3, -⟩ :=
      nth_shortcut hS (fun _ => True) n a b h (fun _ _ _ _ _ => trivial)
    exact ⟨n', Finset.mem_Icc.mpr ⟨h2 hn, h1⟩, h3⟩
  · rintro ⟨n, hn, h⟩
    exact ⟨n, (Finset.mem_Icc.mp hn).1, h⟩

/-- Acyclicity on a finite domain: when `f` steps only out of `S`, no member
of `S` returns to itself within `S.card` steps. -/
theorem graphAcyclic_iff_bounded {f : Entity → Option Entity} {S : Finset Entity}
    (hS : ∀ s, s ∉ S → f s = none) :
    GraphAcyclic f ↔ ∀ e ∈ S, ∀ n ∈ Finset.Icc 1 S.card, nth f n e ≠ some e := by
  constructor
  · intro h e _ n hn he
    exact h e ((graphReach_iff_bounded hS).mpr ⟨n, hn, he⟩)
  · intro h e hr
    obtain ⟨n, hn, he⟩ := (graphReach_iff_bounded hS).mp hr
    have heS : e ∈ S := by
      by_contra heS
      obtain ⟨x, hx⟩ := nth_some_of_le he 1 (Finset.mem_Icc.mp hn).1
      have hfe : f e = some x := hx
      rw [hS e heS] at hfe
      exact absurd hfe (by simp)
    exact h e heS n hn he

end L0

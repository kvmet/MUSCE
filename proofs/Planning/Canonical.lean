import Planning.Transport

/-! X1-T2.4. Compact every allocation interval with a single permutation. -/

noncomputable section
namespace Planning.Search.Transport
open L0 Transition
set_option linter.unusedSectionVars false

variable {G R C A P L : Type} {V F : C → Type} {S : G → Scale}
  [DecidableEq C] [DecidableEq P] [DecidableEq R] [DecidableEq A] [DecidableEq L]
  [Fintype R] [Fintype C] [Fintype P] [LinearOrder G] (q : Query A P L R V F S)

abbrev scene (p : Point q) := Point.scene q p
abbrev front (p : Point q) := (scene q p).frontier

def block (p : Point q) (l : Label A P) (r : Point q) (ids : List Entity) : Prop :=
  let s := scene q p
  let t := scene q r
  ∃ x b, ((∀ e ∈ s.trace, e.1.affordance.2 = []) ∧ allowed q s l x ∧
    pinned (step q l x) q.model.native) ∧ (requested q s x ↔ r.incoming) ∧
    within (q.schemas x.schema).ordinary t ∧ predicts q.model (step q l x) s t ∧
    t.trace = s.trace ++ [(l, b)] ∧
    offered (step q l x) (predecessor q.model (step q l x) s)
      (q.schemas x.schema).ordinary (q.schemas x.schema).provide b ∧
    ids = (edits q s l x b).slots

def canonical (p : Point q) (l : Label A P) (r : Point q) : Prop :=
  ∃ n, front q r = front q p + n ∧ block q p l r (List.range' (front q p) n)

theorem block_iff (p : Point q) (l : Label A P) (r : Point q) :
    edge q p l r ↔ ∃ ids, block q p l r ids := by
  constructor
  · rintro ⟨x, ok, hit, below, pred, b, ext, provider⟩
    exact ⟨_, x, b, ok, hit, below, pred, ext, provider, rfl⟩
  · rintro ⟨_, x, b, ok, hit, below, pred, ext, provider, _⟩
    exact ⟨x, ok, hit, below, pred, b, ext, provider⟩

theorem bounded {p r : Point q} {l ids} (ok : block q p l r ids) :
    ids.Nodup ∧ front q p ≤ front q r ∧ ∀ e ∈ ids, front q p ≤ e ∧ e < front q r := by
  obtain ⟨x, b, _, _, _, ⟨c, _, _, _, _, _, cert, _, trace⟩, ext, _, rfl⟩ := ok
  have same : c = b := by simpa [step] using trace.symm.trans ext
  subst c
  exact ⟨List.nodup_dedup _, cert.2.1.1, fun e he =>
    Finset.mem_Ico.mp (cert.2.2.1 (List.mem_toFinset.mpr (List.mem_dedup.mp he)))⟩

variable (σ : Entity ≃ Entity) (field : (c : C) → F c → F c)

structure Related (p t : Point q) : Prop where
  node : Renaming q σ field (scene q p).node (scene q t).node
  trace : (scene q t).trace = history σ (scene q p).trace
  hit : t.incoming = p.incoming
  le : front q t ≤ front q p
  floor : q.root.frontier ≤ front q t

variable {q σ field}

theorem representative {u : Scene R A P F S} (ready : Ready q u) (hit : Bool) :
    observable q.model (scene q (point q u ready hit)) = observable q.model u :=
  (point q u ready hit).represented.choose_spec.2

theorem same_node {a b d : Modeled.Node R F S} (ren : Renaming q σ field a b)
    (same : view q.model d = view q.model b) : Renaming q σ field a d := by
  refine ⟨(congrArg View.core same).trans ren.1, ?_, ?_⟩
  · intro c hc e
    have eq := congrArg (fun v => v.fixed c (σ e)) same
    simpa [view, hc, ren.2.1 c hc] using eq
  · intro g hg e
    have eq := congrArg (fun v => v.opaqueValues g (σ e)) same
    simpa [view, hg, ren.2.2 g hg] using eq

theorem compact_edge (reg : Registered q) (h : Laws q σ field)
    {p t r : Point q} {l ids} (rel : Related q σ field p t)
    (ok : block q p l r ids)
    (order : ids.map σ = List.range' (front q t) ids.length) :
    ∃ u, Related q σ field r u ∧ canonical q t l u ∧ front q u = front q t + ids.length := by
  obtain ⟨x, b, ⟨terminal, allowedX, pin⟩, hit, below, ⟨c, exactB, valid, decl, req, links, cert, fr, tr⟩,
    ext, offeredB, rfl⟩ := ok
  have same : c = b := by simpa [step] using tr.symm.trans ext
  subst c
  let s := scene q p
  let a := scene q t
  let z := scene q r
  let d := edits q s l x b
  have fixed : Patch.Links σ d := by
    intro i temp ht
    obtain ⟨role, given⟩ := template_source s l x b i temp ht
    exact h.links _ _ _ given
  have pre : Ready q a := t.represented.choose_spec.1
  have safe : FrontierAt a.frontier (d.before.map σ) := by
    change FrontierAt _ (s.node.core.map σ)
    rw [← rel.node.1]
    exact pre.frontier
  have cert0 : d.certified q.model.native s.frontier z.frontier z.node.core := cert
  obtain ⟨newCert, le⟩ := Patch.compact σ d _ fixed cert0 safe rel.le order
  let y : Scene R A P F S := ⟨moveNode σ field z.node, a.frontier + d.slots.length,
    a.trace ++ [(l, bind σ b)]⟩
  have frame := frame_move h rel.node l x b z.node fr
  have ready : Ready q y :=
    ⟨⟨pre.frame.readers, pre.frame.stored, fun c hc e _ => (frame.1 c hc e).1⟩,
      Patch.coherent _ _ newCert (Check.all_cons.mp reg.nativeKinds).1 reg.aliases,
      (Patch.live _ _ newCert).2.2⟩
  let u := point q y ready r.incoming
  have obs : observable q.model (scene q u) = observable q.model y := representative ready _
  have parts := obs
  simp only [observable, Prod.mk.injEq] at parts
  have predict : predicts q.model (step q l (act σ x)) a y := by
    refine ⟨bind σ b, ?_, ?_, filters h rel.node l x b _ (h.decl _) decl,
      filters h rel.node l x b _ (h.request _) req, ?_, ?_, ?_, rfl⟩
    · intro i
      simpa only [bind, Option.isSome_map, step, act] using exactB i
    · intro i e he
      obtain ⟨v, hv, rfl⟩ := Option.map_eq_some_iff.mp he
      exact mem_identities_map h.upper (valid i v hv)
    · intro i temp given j e he
      have fixedLink := h.links x.schema i temp given j
      rw [he, Option.map_some, Option.some.injEq] at fixedLink
      have live := Finset.mem_image_of_mem σ (links i temp given j e he)
      rw [fixedLink] at live
      rw [show a.node.core = _ from rel.node.1]
      exact live
    · change (edits q a l (act σ x) (bind σ b)).certified _ _ _ _
      rw [edits_move h rel.node]
      exact newCert
    · have eq := edits_move h rel.node l x b
      rw [← eq] at frame
      exact frame
  have frontier : front q u = front q t + d.slots.length := parts.2.1
  have movedDomain (i : P) (hi : i ∈ (q.schemas x.schema).ordinary) :
      ∃ e, b i = some e ∧ σ e ∈ (q.schemas x.schema).provide
        (predecessor q.model (step q l (act σ x)) a) (bind σ (seedOf (step q l x) b)) i ∧
        σ e < a.frontier + d.slots.length := by
    obtain ⟨e, mem, eq⟩ := offeredB i hi
    have small := (within_iff _ ext).mp below i hi e eq
    have transfer := h.provider s a rel.node pre.frontier rel.floor rel.le l x b _ _
      (allow h rel.node rel.trace allowedX) exactB cert0 order i hi e mem small
    exact Exists.intro e (And.intro eq transfer)
  refine ⟨u, ⟨same_node (moved q σ field z.node) parts.1, ?_, rfl, frontier.le.trans le,
    rel.floor.trans ((Nat.le_add_right _ _).trans frontier.ge)⟩,
    ⟨d.slots.length, frontier, act σ x, bind σ b, ⟨?_, allow h rel.node rel.trace allowedX, pin⟩,
      (request h rel.node x).trans hit, ?_, (equivalent q.model _ rfl obs).mpr predict,
      parts.2.2, ?_, ?_⟩, frontier⟩
  · rw [parts.2.2, ext]
    simp only [y, a, rel.trace, history, List.map_append, List.map_cons, List.map_nil]
  · rw [rel.trace]
    intro e he
    obtain ⟨v, hv, rfl⟩ := List.mem_map.mp he
    exact terminal v hv
  · apply (within_iff _ (show (scene q u).trace = a.trace ++ [(l, bind σ b)] from parts.2.2)).mpr
    intro i hi e he
    obtain ⟨v, hv, _, lt⟩ := movedDomain i hi
    simp only [bind, hv, Option.map_some, Option.some.injEq] at he
    rw [← he, parts.2.1]
    exact lt
  · intro i hi
    obtain ⟨e, eq, mem, _⟩ := movedDomain i hi
    have seed : seedOf (step q l (act σ x)) (bind σ b) = bind σ (seedOf (step q l x) b) := by
      funext j
      change seedOf (step q l x) (bind σ b) j = _
      simp only [seedOf, bind]
      split <;> rfl
    rw [seed]
    exact ⟨σ e, mem, by simp [bind, eq]⟩
  · rw [edits_move h rel.node, Patch.slots_move]
    exact order.symm

variable (q)
  (price : Price R A P F S)

def compactModel := {model q price with edge := canonical q}

def Stable (σ : Entity ≃ Entity) (field : (c : C) → F c → F c) : Prop :=
  ∀ p t r u l, Related q σ field p t → Related q σ field r u →
    edge q p l r → canonical q t l u →
    (model q price).weight t l u = (model q price).weight p l r

/-- The app supplies transport of fixed fields and the callback laws for each permitted permutation. -/
def Invariant : Prop :=
  ∀ σ : Entity ≃ Entity, (∀ e, e < q.root.frontier ∨ maxIdentity ≤ e → σ e = e) →
    ∃ field, Laws q σ field ∧ Stable q price σ field

variable {q price}

theorem collect (reg : Registered q) (p : Point q) (xs : Trace (Point q) (Label A P))
    (path : Guided.route (model q price) p xs)
    (win : (model q price).goal (endOf p xs)) :
    ∃ ids : List Entity, ids.Nodup ∧ (∀ e ∈ ids, front q p ≤ e ∧ e < maxIdentity) ∧
      ∀ σ field, Laws q σ field → Stable q price σ field →
      ∀ t, Related q σ field p t → ids.map σ = List.range' (front q t) ids.length →
      ∃ ys, Guided.route (compactModel q price) t ys ∧
        ys.map Prod.fst = xs.map Prod.fst ∧
        (compactModel q price).goal (endOf t ys) ∧
        Guided.cost (compactModel q price) t ys = Guided.cost (model q price) p xs := by
  induction xs generalizing p with
  | nil =>
    refine ⟨[], List.nodup_nil, by simp, ?_⟩
    intro σ field laws _ t rel _
    refine ⟨[], trivial, rfl, ?_, rfl⟩
    change achieved q (scene q t) t.incoming
    rw [rel.hit]
    exact (goal laws rel.node _).mpr win
  | cons a xs ih =>
    obtain ⟨l,r⟩ := a
    obtain ⟨ids, step⟩ := (block_iff q p l r).mp path.1
    obtain ⟨nd, le, span⟩ := bounded q step
    obtain ⟨rest, unique, later, tail⟩ := ih r path.2 win
    refine ⟨ids ++ rest, List.nodup_append.mpr ⟨nd, unique, ?_⟩, ?_, ?_⟩
    · intro e he j hj eq
      subst j
      exact (span e he).2.not_ge (later e hj).1
    · intro e he
      rcases List.mem_append.mp he with left | right
      · exact ⟨(span e left).1, (span e left).2.trans_le r.represented.choose_spec.1.frontier.2.1⟩
      · exact ⟨le.trans (later e right).1, (later e right).2⟩
    · intro σ field laws priceLaw t rel order
      rw [List.map_append, List.length_append, ← List.range'_append] at order
      obtain ⟨first, restOrder⟩ := List.append_inj order (by simp)
      obtain ⟨u, next, canon, frontier⟩ := compact_edge reg laws rel step first
      rw [Nat.one_mul, ← frontier] at restOrder
      obtain ⟨ys, route, key, goalY, cost⟩ := tail σ field laws priceLaw u next restOrder
      refine ⟨(l,u) :: ys, ⟨canon, route⟩, by simp [key], goalY, ?_⟩
      exact congrArg₂ Nat.add (priceLaw p t r u l rel next path.1 canon) cost

theorem exact_route (p : Point q) (xs : Trace (Point q) (Label A P))
    (path : Guided.route (compactModel q price) p xs) :
    Guided.route (model q price) p xs ∧
      Guided.cost (model q price) p xs = Guided.cost (compactModel q price) p xs := by
  induction xs generalizing p with
  | nil => exact ⟨trivial,rfl⟩
  | cons a xs ih =>
    obtain ⟨l,r⟩ := a
    obtain ⟨n, _, step⟩ := (show canonical q p l r from path.1)
    obtain ⟨route, cost⟩ := ih r path.2
    exact ⟨⟨(block_iff q p l r).mpr ⟨_,step⟩, route⟩, congrArg ((model q price).weight p l r + ·) cost⟩

theorem x1_t2_4 (reg : Registered q) (inv : Invariant q price)
    (labels : List (Label A P)) (cost : Nat) :
    let root := point q q.root reg.root false
    (∃ xs, Guided.success (model q price) root q.horizon (xs,cost) ∧ xs.map Prod.fst = labels) ↔
    (∃ xs, Guided.success (compactModel q price) root q.horizon (xs,cost) ∧ xs.map Prod.fst = labels) := by
  let root := point q q.root reg.root false
  have obs := representative reg.root false
  simp only [observable, Prod.mk.injEq] at obs
  have init : front q root = q.root.frontier := obs.2.1
  constructor
  · rintro ⟨xs, ⟨route, horizon, hit, total⟩, key⟩
    obtain ⟨ids, unique, span, move⟩ := collect reg root xs route hit
    have cap : front q root + ids.length ≤ maxIdentity := by
      apply Nat.add_le_of_le_sub' root.represented.choose_spec.1.frontier.2.1
      rw [← List.toFinset_card_of_nodup unique, ← Nat.card_Ico]
      exact Finset.card_le_card fun i hi => Finset.mem_Ico.mpr (span i (List.mem_toFinset.mp hi))
    obtain ⟨σ, order, outside⟩ := exists_equiv_map_eq ids (List.range' (front q root) ids.length)
      unique List.nodup_range' (by simp)
    have fixed : ∀ e, e < q.root.frontier ∨ maxIdentity ≤ e → σ e = e := by
      intro e he
      rw [← init] at he
      apply outside
      · intro mem
        exact he.elim (span e mem).1.not_gt (span e mem).2.not_ge
      · intro mem
        obtain ⟨lo, hi⟩ := List.mem_range'_1.mp mem
        exact he.elim lo.not_gt (hi.trans_le cap).not_ge
    obtain ⟨field, laws, stable⟩ := inv σ fixed
    have related : Related q σ field root root := by
      refine ⟨?_, ?_, rfl, Nat.le_refl _, init.ge⟩
      · apply same_node _ obs.1
        have eq := obs.1
        have core : (scene q root).node.core = q.root.node.core := congrArg View.core eq
        refine ⟨by rw [core]; exact laws.root.1, ?_, ?_⟩
        · intro c hc e
          have same := congrArg (fun v => v.fixed c e) eq
          simp only [view, hc, ite_true] at same
          rw [same]; exact laws.root.2.1 c hc e
        · intro g hg e
          have same := congrArg (fun v => v.opaqueValues g e) eq
          simp only [view, hg, ite_true] at same
          rw [same]; exact laws.root.2.2 g hg e
      · have empty : (scene q root).trace = [] := obs.2.2.trans reg.empty
        rw [empty]; rfl
    obtain ⟨ys, valid, same, goalY, paid⟩ := move σ field laws stable root related order
    have len := congrArg List.length same
    simp only [List.length_map] at len
    exact ⟨ys, ⟨valid, len.le.trans horizon, goalY, paid.trans total⟩, same.trans key⟩
  · rintro ⟨xs, ⟨route, horizon, hit, total⟩, key⟩
    obtain ⟨valid, same⟩ := exact_route root xs route
    exact ⟨xs, ⟨valid, horizon, hit, same.trans total⟩, key⟩

end Planning.Search.Transport

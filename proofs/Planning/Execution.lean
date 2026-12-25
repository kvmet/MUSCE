import Planning.Observation
import Planning.Exclusions

/-! X1-T3.2. A suffix keeps its own planning context across live checks. -/

noncomputable section
namespace Planning.Search.Execution
open L0 Transition Transport
open scoped Classical
set_option linter.unusedSectionVars false

variable {G R C A P L N : Type} {V F : C → Type} {S : G → Scale}
  [DecidableEq C] [DecidableEq P] [DecidableEq R] [DecidableEq A] [DecidableEq L]
  [Fintype R] [Fintype C] [Fintype P] [LinearOrder G]

abbrev Annotations (R A P : Type) (F : C → Type) (S : G → Scale) :=
  List (Label A P × Observed R A P F S)

inductive Cursor (R A P N : Type) (F : C → Type) (S : G → Scale) where
  | waiting
  | stopped
  | following (root : Observed R A P F S) (info : List (Option N × Entity))
      (tail : Annotations R A P F S)

variable (base q : Query A P L R V F S)

def annotate (xs : Path q) : Annotations R A P F S :=
  xs.map fun e => (e.1, e.2.state)

def request : Goal S A P L R C :=
  match q.goal with
  | .state b inputs c => .state b inputs {c with mask := none}
  | .perform a fixed payload c => .perform a fixed payload {c with mask := none}

def sameRequest : Prop :=
  q.actor = base.actor ∧ request q = request base ∧
  q.model = base.model ∧ q.vocab = base.vocab ∧
  ∀ a,
    let s := q.schemas a
    let b := base.schemas a
    s.inputs = b.inputs ∧ s.payload = b.payload ∧ s.mode = b.mode ∧
    s.guards.map (fun c => c.formula) = b.guards.map (fun c => c.formula) ∧
    s.prediction = b.prediction ∧ s.templates = b.templates ∧
    s.ordinary = b.ordinary ∧ s.declarationFilter = b.declarationFilter

def witnessed (root : Observed R A P F S) (tail : Annotations R A P F S) : Prop :=
  ∃ (planQ : Query A P L R V F S) (p : Point planQ) (xs : Path planQ),
    sameRequest base planQ ∧ p.state = root ∧ annotate planQ xs = tail ∧
    Guided.route (model planQ Revalidation.free) p xs ∧
    Search.achieved planQ (scene planQ (endOf p xs)) (endOf p xs).incoming

def safe : Cursor R A P N F S → Prop
  | .following root _ tail => witnessed base root tail
  | _ => True

theorem suffix {root child : Observed R A P F S} {l : Label A P}
    {tail : Annotations R A P F S} (h : witnessed base root ((l, child) :: tail)) :
    witnessed base child tail := by
  obtain ⟨u, p, xs, same, _, eq, path, hit⟩ := h
  cases xs with
  | nil => simp [annotate] at eq
  | cons e xs =>
    simp only [annotate, List.map_cons, List.cons.injEq, Prod.mk.injEq] at eq
    exact ⟨u, e.2, xs, same, eq.1.2, eq.2, path.2, hit⟩

theorem unpriced (price : Price R A P F S) (p : Point q) (xs : Path q) :
    Guided.route (model q price) p xs → Guided.route (model q Revalidation.free) p xs := by
  induction xs generalizing p with
  | nil => exact fun _ => trivial
  | cons e xs ih => exact fun h => ⟨h.1, ih e.2 h.2⟩

theorem planned (reg : Registered q) (price : Price R A P F S)
    (estimate : Guided.Entry (Point q) (Label A P) → Nat)
    (improve : Nat) (lim : Guided.Limits) (fault : Guided.Fault Diagnostic) (ok : validate q)
    (w : Guided.Witness (Point q) (Label A P)) (why : Guided.Stop)
    (found : Guided.answer (plan q reg price estimate improve lim fault) = .route w why) :
    Guided.success (model q price) (point q q.root reg.root false) q.horizon w :=
  (Guided.returned (x1_t2_5 q reg price estimate improve lim fault ok).1 found).1

theorem canonical_success (reg : Registered q) (price : Price R A P F S)
    (w : Guided.Witness (Point q) (Label A P))
    (good : Guided.success (compactModel q price) (point q q.root reg.root false) q.horizon w) :
    Guided.success (model q price) (point q q.root reg.root false) q.horizon w := by
  obtain ⟨path, cost⟩ := exact_route (q := q) (price := price) _ _ good.1
  exact ⟨path, good.2.1, good.2.2.1, cost.trans good.2.2.2⟩

private theorem same_earliest (xs : Path q) :
    Replay.earliest (compactModel q Revalidation.free) xs →
    Replay.earliest (model q Revalidation.free) xs := by
  induction xs with
  | nil => exact id
  | cons e xs ih =>
    cases xs with
    | nil => exact id
    | cons b ys => exact fun h => ⟨h.1, ih h.2⟩

variable [DecidableEq N] (ctx : Context q N)

def postGoal (s t : Scene R A P F S) (x : Action A) : Prop :=
  match q.goal with
  | .state bindings _ c =>
    satisfies q t ⟨q.actor, bindings, fun _ => q.actor⟩ {c with mask := ctx.postMask}
  | .perform .. => requested q s x

theorem post_truth (s t : Scene R A P F S) (x : Action A)
    (h : achieved q ctx t (matchesRequest q s x)) : postGoal q ctx s t x := by
  have good := (validated q ctx.valid).2.1
  cases hg : q.goal with
  | perform a f vs c =>
    simp only [achieved, hg] at h
    simp only [postGoal, hg]
    exact (request_iff q s ctx.valid x).mp h
  | state b inputs c =>
    simp only [goalChecks, hg, allC_snd, List.all_cons, List.all_nil, Bool.and_eq_true,
      and_true, conditionChecks] at good
    have sc := filter_admitted q (Part.mk (E := Unit) ∅ []) inputs c.formula good.2.1
    simp only [postGoal, achieved, hg, satisfies, test] at h ⊢
    exact (x1_t1_2 _ _ _ _ _ _ _ sc.1 sc.2.1 (fun _ => 0)).mp h

def resume (child : Point q) (info : List (Option N × Entity))
    (tail : Annotations R A P F S) : Continuation (Path ctx.replay) → Cursor R A P N F S
  | .keep => .following child.state info tail
  | .replay (.witness xs) => .following child.state info (annotate ctx.replay xs)
  | .error _ | .achieved | .replay .error => .stopped
  | _ => .waiting

def Certified (root : Point ctx.replay) (info : List (Option N × Entity))
    (m : Guided.Model (Point ctx.replay) (Label A P) := model ctx.replay Revalidation.free) : Prop :=
  Revalidation.Valid ctx.replay ctx.decl root info ctx.remaining →
    ∀ left, Replay.correct m root ctx.remaining
      (Revalidation.check ctx.replay ctx.decl ctx.replayReg root info ctx.remaining
        left ctx.allowance (ctx.replayFault.map Prod.fst) (ctx.replayTrial root))

theorem reference_replay (root : Point ctx.replay) (info : List (Option N × Entity))
    (ref : ctx.replayTrial root = fun ok =>
      Replay.visit (Revalidation.traversal ctx.replay ctx.replayReg ok) ctx.remaining root) :
    Certified q ctx root info := by
  intro valid left
  rw [ref]
  exact Revalidation.x1_t2_6 ctx.replay ctx.decl root info ctx.remaining ctx.replayReg valid
    left ctx.allowance (ctx.replayFault.map Prod.fst)

theorem canonical_replay (reg : Registered q)
    (decl : A → Declaration P (Clause S P L R C) N)
    (root : Point q) (info : List (Option N × Entity)) (ls : List (Label A P))
    (valid : Revalidation.Valid q decl root info ls) (inv : Revalidation.invariant q root)
    (answer : Replay.Answer (Path q))
    (good : Replay.correct (compactModel q Revalidation.free) root ls answer) :
    Replay.correct (model q Revalidation.free) root ls answer := by
  cases answer with
  | witness xs =>
    obtain ⟨⟨ne, labels, path, hit⟩, first⟩ := good
    exact ⟨⟨ne, labels, (exact_route (q := q) (price := Revalidation.free) root xs path).1,
      hit⟩, same_earliest q xs first⟩
  | unsupported =>
    intro xs h
    obtain ⟨ys, found⟩ :=
      (Revalidation.canonical_iff q decl root info ls reg valid inv).mp ⟨xs, h⟩
    exact good ys found
  | _ => trivial

theorem canonical_certified (root : Point ctx.replay) (info : List (Option N × Entity))
    (inv : Revalidation.invariant ctx.replay root)
    (good : Certified q ctx root info (compactModel ctx.replay Revalidation.free)) :
    Certified q ctx root info := by
  intro valid left
  exact canonical_replay ctx.replay ctx.replayReg ctx.decl root info ctx.remaining valid inv _
    (good valid left)

def certifiedNext (child : Point q) (name : Option N) : Continuation (Path ctx.replay) → Prop
  | .replay _ => Certified q ctx (replayRoot q ctx child) (ctx.info ++ [(name, front q child)])
  | _ => True

theorem replay_sound (child : Point q) (info : List (Option N × Entity))
    (cert : Certified q ctx (replayRoot q ctx child) info) (left : Nat) (xs : Path ctx.replay)
    (got : replayAt q ctx (replayRoot q ctx child) info left = .replay (.witness xs)) :
    Replay.supports (model ctx.replay Revalidation.free) (replayRoot q ctx child) ctx.remaining xs := by
  let r := replayRoot q ctx child
  have out : Revalidation.check ctx.replay ctx.decl ctx.replayReg r info ctx.remaining left
      ctx.allowance (ctx.replayFault.map Prod.fst) (ctx.replayTrial r) = .witness xs := by
    unfold replayAt at got
    simp only at got
    split at got
    · split at got <;> contradiction
    · contradiction
    · exact Continuation.replay.inj got
  by_cases valid : Revalidation.Valid ctx.replay ctx.decl r info ctx.remaining
  · have h := cert valid left
    rw [out] at h
    exact h.1
  · have h := Revalidation.invalid ctx.replay ctx.decl r info ctx.remaining ctx.replayReg
      valid left ctx.allowance (ctx.replayFault.map Prod.fst) (ctx.replayTrial r)
    simp [out] at h

theorem continuation (replaySame : sameRequest base ctx.replay)
    (s : Scene R A P F S) (child : Point q) (x : Action A) (name : Option N)
    (left : Nat) (tail : Annotations R A P F S) (old : witnessed base ctx.chosen tail) :
    let next := continueAt q ctx child (matchesRequest q s x) name left
    let info := ctx.info ++ [(name, front q child)]
    certifiedNext q ctx child name next →
    safe base (resume q ctx child info tail next) ∧
    (next = .achieved → postGoal q ctx s (scene q child) x) := by
  simp only [continueAt]
  split
  · exact fun _ => ⟨trivial, by simp⟩
  split
  next h => exact fun _ => ⟨trivial, fun _ => post_truth q ctx s _ x h⟩
  split
  · exact fun _ => ⟨trivial, by simp⟩
  split
  next eq =>
    exact fun _ => ⟨show witnessed base child.state tail from eq.symm ▸ old, by simp⟩
  intro cert
  let info := ctx.info ++ [(name, front q child)]
  have root : (replayRoot q ctx child).state = child.state := by
    change observable ctx.replay.model (scene q child) = _
    rw [ctx.sameModel]
    exact child.represented.choose_spec.2
  have never : replayAt q ctx (replayRoot q ctx child) info left ≠ .achieved := by
    simp only [replayAt]
    split
    · split <;> simp
    · simp
    · simp
  refine ⟨?_, fun h => False.elim (never h)⟩
  cases h : replayAt q ctx (replayRoot q ctx child) (ctx.info ++ [(name, front q child)]) left with
  | replay a =>
    cases a with
    | witness xs =>
      rw [h] at cert
      have ok := replay_sound q ctx child info cert left xs h
      exact ⟨ctx.replay, _, xs, replaySame, root, rfl, ok.2.2⟩
    | _ => trivial
  | keep =>
    simp only [replayAt] at h
    split at h <;> try contradiction
    split at h <;> contradiction
  | _ => trivial

abbrev Result (ctx : Context q N) := Decision A P N (Path ctx.replay)

variable (pre post : Scene R A P F S) (start : Ready q pre) (finish : Ready q post)
  (report : Report N P) (tail : Annotations R A P F S)

def certifiedTurn (finish : Ready q post) : Result q ctx → Prop
  | .dispatched _ (.ok (some (name, xs, next))) =>
    certifiedNext q ctx (atTrace q post finish xs) name next
  | _ => True

def advance (finish : Ready q post) (tail : Annotations R A P F S) :
    Result q ctx → Cursor R A P N F S
  | .dispatched _ (.ok (some (name, xs, next))) =>
    let child := atTrace q post finish xs
    resume q ctx child (ctx.info ++ [(name, front q child)]) tail next
  | .blocked | .stale | .exhausted | .dispatched _ (.ok none) => .waiting
  | _ => .stopped

def justified (p : Point q) (finish : Ready q post) (report : Report N P) :
    Result q ctx → Prop
  | .achieved => Search.achieved q (scene q p) false
  | .dispatched x result =>
    allowed q (scene q p) ctx.label x ∧ (∃ r, edge q p ctx.label r) ∧
    List.Forall₂ (Revalidation.actual q ctx.decl (front q p)) (scene q p).trace ctx.info ∧
    (ctx.remaining = [] → (∀ b inputs c, q.goal ≠ .state b inputs c) →
      requested q (scene q p) x) ∧
    match result with
    | .ok (some (name, xs, next)) =>
      ∃ b, report = .commit name b ∧ contract q ctx (scene q p) post x name b ∧
        xs = ctx.prior ++ [(ctx.label, b)] ∧
        (next = .achieved → postGoal q ctx (scene q p) (scene q (atTrace q post finish xs)) x)
    | _ => True
  | _ => True

include start finish in
theorem turn_sound (same : sameRequest base ctx.replay) (old : witnessed base ctx.chosen tail) :
    let out := decideTurn q ctx pre post start finish report
    certifiedTurn q ctx post finish out →
    justified q ctx post (atTrace q pre start ctx.prior) finish report out ∧
    safe base (advance q ctx post finish tail out) := by
  let p := atTrace q pre start ctx.prior
  let x := Revalidation.action q p ctx.label
  let checks := dispatchChecks q ctx p
  let admit := Revalidation.direct q p ctx.label
  let terminal := match q.goal with
    | .perform .. => ctx.remaining.isEmpty
    | .state .. => false
  let permitted := admit.2 && (!terminal || matchesRequest q (scene q p) x)
  simp only [decideTurn]
  generalize hw : checks.1 + (if checks.2 then admit.1 +
    (if permitted then ctx.probeWork p ctx.label else 0) else 0) = cost
  generalize hp : (admit.2 && (!terminal || matchesRequest q (scene q p) x)) = pass
  split
  · exact fun _ => ⟨trivial, trivial⟩
  split
  next hit => exact fun _ => ⟨(reached_iff q _ ctx.valid false).mp hit, trivial⟩
  split
  · exact fun _ => ⟨trivial, trivial⟩
  split
  · exact fun _ => ⟨trivial, trivial⟩
  split
  · exact fun _ => ⟨trivial, trivial⟩
  next checked =>
    split
    · exact fun _ => ⟨trivial, trivial⟩
    next accepted =>
      split
      · exact fun _ => ⟨trivial, trivial⟩
      next nonempty =>
        rw [← hp] at accepted
        simp at checked accepted
        have member := (Revalidation.direct_iff q p ctx.label).mp accepted.1
        have action := ((admitted_iff q ctx.valid _ _ _).mp member).2.1
        have existsChild : ∃ r, edge q p ctx.label r := by
          have ne : Revalidation.children q ctx.reg ctx.valid p ctx.label ≠ [] := by
            intro eq
            exact nonempty (by change (Revalidation.children q ctx.reg ctx.valid p ctx.label).isEmpty = true; simp [eq])
          obtain ⟨r, hr⟩ := List.exists_mem_of_ne_nil _ ne
          exact ⟨r, (Revalidation.children_iff q ctx.reg ctx.valid p ctx.label r).mp hr⟩
        have last : ctx.remaining = [] → (∀ b inputs c, q.goal ≠ .state b inputs c) →
            requested q (scene q p) x := by
          intro empty isAction
          cases hg : q.goal with
          | state b inputs c => exact False.elim (isAction b inputs c hg)
          | perform a f vs c =>
            apply (request_iff q _ ctx.valid _).mp
            simpa [terminal, hg, empty] using accepted.2
        have store := dispatch_store q ctx p checked
        cases report with
        | failed => exact fun _ => ⟨⟨action, existsChild, store, last, trivial⟩, trivial⟩
        | refused wrote =>
          simp only [settle]
          split <;> exact fun _ => ⟨⟨action, existsChild, store, last, trivial⟩, trivial⟩
        | commit name b =>
          simp only [settle]
          split
          · exact fun _ => ⟨⟨action, existsChild, store, last, trivial⟩, trivial⟩
          split
          next ok =>
            let child := atTrace q post finish (ctx.prior ++ [(ctx.label, b)])
            intro cert
            have cont := continuation base q ctx same (scene q p) child x name (ctx.engine - cost)
              tail old cert
            exact ⟨⟨action, existsChild, store, last, ⟨b, rfl, ok, rfl, cont.2⟩⟩, cont.1⟩
          · exact fun _ => ⟨⟨action, existsChild, store, last, trivial⟩, trivial⟩

inductive Event (A P L R N : Type) (V F : C → Type) (S : G → Scale)
    [DecidableEq C] [DecidableEq P] [DecidableEq R] [DecidableEq A] [DecidableEq L]
    [Fintype R] [Fintype C] [Fintype P] [LinearOrder G] where
  | install (u : Query A P L R V F S) (reg : Registered u) (price : Price R A P F S)
      (w : Guided.Witness (Point u) (Label A P))
  | check (u : Query A P L R V F S) (p : Point u)
  | turn (u : Query A P L R V F S) (c : Context u N) (p : Point u)
      (after : Scene R A P F S) (ok : Ready u after) (raw : Report N P) (out : Result u c)

def sound : Event A P L R N V F S → Prop
  | .install u reg price w =>
    sameRequest base u ∧ Guided.success (model u price) (point u u.root reg.root false) u.horizon w
  | .check u p => sameRequest base u ∧ Search.achieved u (scene u p) false
  | .turn u c p after ok raw out =>
    sameRequest base u ∧ (∀ a, ∀ g ∈ (u.schemas a).guards, g.mask = none) ∧
    justified u c after p ok raw out

variable (decl : A → Declaration P (Clause S P L R C) N)

inductive Run : Cursor R A P N F S → List (Event A P L R N V F S) → Prop where
  | start : Run .waiting []
  | discard {st log} : Run st log → st ≠ .stopped → Run .waiting log
  | check {st log} (run : Run st log) (active : st ≠ .stopped)
      (u : Query A P L R V F S) (same : sameRequest base u) (ok : validate u) (p : Point u)
      (hit : reached u (scene u p) false) : Run .stopped (.check u p :: log)
  | install {st log} (run : Run st log) (active : st ≠ .stopped)
      (u : Query A P L R V F S) (same : sameRequest base u) (reg : Registered u) (ok : validate u)
      (price : Price R A P F S) (w : Guided.Witness (Point u) (Label A P))
      (good : Guided.success (model u price) (point u u.root reg.root false) u.horizon w) :
      Run (.following (observable u.model u.root) [] (annotate u w.1)) (.install u reg price w :: log)
  | turn {root log} (u : Query A P L R V F S) (c : Context u N)
      (same : sameRequest base u) (replaySame : sameRequest base c.replay)
      (registry : c.decl = decl ∧ ∀ a, (decl a).prediction = (u.schemas a).prediction)
      (live : ∀ a, ∀ guard ∈ (u.schemas a).guards, guard.mask = none)
      (rest : Annotations R A P F S)
      (run : Run (.following root c.info ((c.label,c.chosen) :: rest)) log)
      (store : c.prior = root.2.2) (labels : c.remaining = rest.map Prod.fst)
      (before after : Scene R A P F S) (ha : Ready u before) (hb : Ready u after)
      (raw : Report N P)
      (cert : certifiedTurn u c after hb (decideTurn u c before after ha hb raw)) :
      Run (advance u c after hb rest (decideTurn u c before after ha hb raw))
        (.turn u c (atTrace u before ha c.prior) after hb raw
          (decideTurn u c before after ha hb raw) :: log)

theorem x1_t3_2 {st log} (run : Run base decl st log) :
    safe base st ∧ ∀ event ∈ log, sound base event := by
  induction run with
  | start => exact ⟨trivial, by simp⟩
  | discard _ _ ih => exact ⟨trivial, ih.2⟩
  | check _ _ u same ok p hit ih =>
    rw [List.forall_mem_cons]
    exact ⟨trivial, ⟨same, (reached_iff u _ ok false).mp hit⟩, ih.2⟩
  | install _ _ u same reg _ price w good ih =>
    rw [List.forall_mem_cons]
    exact ⟨⟨u, point u u.root reg.root false, w.1, same, rfl, rfl,
      unpriced u price _ _ good.1, good.2.2.1⟩, ⟨same, good⟩, ih.2⟩
  | turn u c same replaySame _ live rest _ _ _ before after ha hb raw cert ih =>
    have ok := turn_sound base u c before after ha hb raw rest replaySame (suffix base ih.1) cert
    rw [List.forall_mem_cons]
    exact ⟨ok.2, ⟨same, live, ok.1⟩, ih.2⟩

end Planning.Search.Execution

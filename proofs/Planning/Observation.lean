import Planning.Revalidation

/-! X1-T3.1. Compare observations at the validator boundary. -/

noncomputable section
namespace Planning.Search.Execution
open L0 Transition Transport
open scoped Classical
set_option linter.unusedSectionVars false

variable {G R C A P L N : Type} {V F : C → Type} {S : G → Scale}
  [DecidableEq C] [DecidableEq P] [DecidableEq R] [DecidableEq A] [DecidableEq L]
  [Fintype R] [Fintype C] [Fintype P] [LinearOrder G] (q : Query A P L R V F S)

/-- Agreement ignores the split between inherited readings and edits. -/
structure Agree (a b : Scene R A P F S) : Prop where
  native : a.node.core = b.node.core
  fixed : ∀ c ∈ q.model.tracked, a.node.fixed c = b.node.fixed c
  projections : ∀ g, q.model.isOpaque g → Modeled.projection a.node g = Modeled.projection b.node g
  frontier : a.frontier = b.frontier

theorem same_view {a b : Scene R A P F S} (h : Agree q a b) :
    view q.model a.node = view q.model b.node := by
  unfold view
  congr 1
  · exact h.native
  · funext c e
    split
    next hc => rw [h.fixed c hc]
    next => rfl
  · funext g e
    split
    next hg => rw [h.projections g hg]
    next => rfl

def atTrace (s : Scene R A P F S) (ok : Ready q s)
    (xs : List (Label A P × Results.Binding P)) : Point q :=
  point q {s with trace := xs}
    ⟨⟨ok.frame.readers, ok.frame.stored, ok.frame.available⟩, ok.coherent, ok.frontier⟩ false

theorem same_point {a b : Scene R A P F S} (h : Agree q a b)
    (ha : Ready q a) (hb : Ready q b) (xs : List (Label A P × Results.Binding P)) :
    atTrace q a ha xs = atTrace q b hb xs := by
  have v := same_view q h
  simp [atTrace, point, observable, v, h.frontier]

abbrev Path (q : Query A P L R V F S) := Trace (Point q) (Label A P)

inductive Report (N P : Type) where
  | failed (diagnostic : String)
  | refused (wrote : Bool)
  | commit (name : Option N) (tuple : Results.Binding P)

/-- The stale probe stops at its first child. Its work depends on the enumeration algorithm. -/
structure Context (q : Query A P L R V F S) (N : Type) where
  reg : Registered q
  valid : validate q
  postMask : Option (Finset Entity)
  replay : Query A P L R V F S
  sameModel : replay.model = q.model
  replayReg : Registered replay
  decl : A → Declaration P (Clause S P L R C) N
  prior : List (Label A P × Results.Binding P)
  info : List (Option N × Entity)
  label : Label A P
  remaining : List (Label A P)
  replayTrial : Point replay → validate replay → Replay.Trial (Path replay) :=
    fun root ok => Replay.visit (Revalidation.traversal replay replayReg ok) remaining root
  chosen : Observed R A P F S
  probeWork : Point q → Label A P → Nat
  engine : Nat
  allowance : Nat
  dispatchFault : Option (Nat × String)
  replayFault : Option (Nat × String)
  startError : Option String
  contractError : Option String
  goalError : Option String

variable [DecidableEq N] (ctx : Context q N)

def contract (s t : Scene R A P F S) (x : Action A) (name : Option N)
    (b : Results.Binding P) : Prop :=
  let d := ctx.decl x.schema
  let r : Resolution S P R C := ⟨q.actor, (env q x.schema x.values).inputVal, b,
    t.node.core, readings q.model s.node, readings q.model t.node⟩
  d.accepts name q.model.native r ∧ s.frontier ≤ t.frontier ∧
    (∀ p e, b p = some e → e < t.frontier) ∧
    (∃ part, d.resolution name = some part ∧
      let born := {p | Clause.core (.create p) ∈ part.effects}
      (∀ p ∈ born, s.frontier ≤ r.env.resultVal p) ∧ Set.InjOn r.env.resultVal born) ∧
    ∀ c ∈ q.model.tracked, ∀ e ∈ s.node.core.live, e ∈ t.node.core.live →
      (view q.model s.node).fixed c e = (view q.model t.node).fixed c e

inductive Continuation (W : Type) where
  | error (diagnostic : String)
  | achieved
  | replan
  | keep
  | replay (answer : Replay.Answer W)

inductive Decision (A P N W : Type) where
  | error (diagnostic : String)
  | achieved
  | blocked
  | stale
  | exhausted
  | dispatched (action : Action A) (result : Except String (Option
      (Option N × List (Label A P × Results.Binding P) × Continuation W)))

def achieved (s : Scene R A P F S) (matched : Bool) :=
  match q.goal with
  | .state bindings _ c =>
    test q s ⟨q.actor, bindings, fun _ => q.actor⟩ {c with mask := ctx.postMask}
  | .perform .. => matched

def replayRoot (p : Point q) : Point ctx.replay :=
  let s := scene q p
  have ready : Ready q s := p.represented.choose_spec.1
  point ctx.replay s
    ⟨by rw [ctx.sameModel]; exact ready.frame,
     by rw [ctx.sameModel]; exact ready.coherent, ready.frontier⟩ false

def replayAt (root : Point ctx.replay) (info : List (Option N × Entity)) (left : Nat) :
    Continuation (Path ctx.replay) :=
  let answer := Revalidation.check ctx.replay ctx.decl ctx.replayReg root info ctx.remaining
    left ctx.allowance (ctx.replayFault.map Prod.fst) (ctx.replayTrial root)
  match answer, ctx.replayFault with
  | .error, some (i, err) =>
    if Revalidation.Valid ctx.replay ctx.decl root info ctx.remaining ∨
        i < Revalidation.validationCost ctx.replay ctx.decl root info ctx.remaining then
      .error err
    else .error "invalid replay"
  | .error, none => .error "invalid replay"
  | other, _ => .replay other

theorem invalid_before_fault (root : Point ctx.replay) (info : List (Option N × Entity))
    (left i : Nat) (err : String)
    (bad : ¬ Revalidation.Valid ctx.replay ctx.decl root info ctx.remaining)
    (paid : Revalidation.validationCost ctx.replay ctx.decl root info ctx.remaining ≤ min left ctx.allowance)
    (fault : ctx.replayFault = some (i, err))
    (late : Revalidation.validationCost ctx.replay ctx.decl root info ctx.remaining ≤ i) :
    replayAt q ctx root info left = .error "invalid replay" := by
  simp [replayAt, Revalidation.check, bad, Replay.run, fault, min_eq_left paid,
    Nat.not_lt.mpr paid, Nat.not_lt.mpr late]

def continueAt (p : Point q) (matched : Bool) (name : Option N) (left : Nat) :
    Continuation (Path ctx.replay) :=
  if let some err := ctx.goalError then .error err
  else if achieved q ctx (scene q p) matched then .achieved
  else if ctx.remaining.isEmpty then .replan
  else if p.state = ctx.chosen then .keep
  else replayAt q ctx (replayRoot q ctx p) (ctx.info ++ [(name, front q p)]) left

def settle (p : Point q) (post : Scene R A P F S) (ok : Ready q post)
    (x : Action A) (matched : Bool) (left : Nat) (report : Report N P) :
    Except String (Option (Option N × List (Label A P × Results.Binding P) × Continuation (Path ctx.replay))) :=
  match report with
  | .failed err => .error err
  | .refused wrote =>
    if wrote || (q.schemas x.schema).mode == .deterministic then .error "invalid refusal"
    else .ok none
  | .commit name b =>
    if let some err := ctx.contractError then .error err
    else if contract q ctx (scene q p) post x name b then
      let xs := ctx.prior ++ [(ctx.label, b)]
      let child := atTrace q post ok xs
      .ok (some (name, xs, continueAt q ctx child matched name left))
    else .error "contract violation"

def dispatchChecks (p : Point q) :=
  let trace := (scene q p).trace
  allC [Revalidation.labelChecks q [] (trace.map Prod.fst ++ [ctx.label]),
    (1, ctx.label.affordance.2.isEmpty || ctx.remaining.isEmpty),
    Revalidation.orderedChecks ctx.info,
    Revalidation.pairChecks (Revalidation.actualChecks q ctx.decl (front q p)) trace ctx.info]

theorem dispatch_store (p : Point q) (ok : (dispatchChecks q ctx p).2) :
    List.Forall₂ (Revalidation.actual q ctx.decl (front q p)) (scene q p).trace ctx.info := by
  simp only [dispatchChecks, allC_snd, List.all_cons, List.all_nil, Bool.and_eq_true,
    and_true, Revalidation.pairChecks_iff _ _ (Revalidation.actualChecks_iff q ctx.decl (front q p))] at ok
  exact ok.2.2.2

def decideTurn (pre post : Scene R A P F S) (start : Ready q pre) (finish : Ready q post)
    (report : Report N P) : Decision A P N (Path ctx.replay) :=
  let p := atTrace q pre start ctx.prior
  let s := scene q p
  let l := ctx.label
  let x := Revalidation.action q p l
  let matched := matchesRequest q s x
  let checks := dispatchChecks q ctx p
  let admit := Revalidation.direct q p l
  let terminal := match q.goal with
    | .perform .. => ctx.remaining.isEmpty
    | .state .. => false
  let allowed := admit.2 && (!terminal || matched)
  let work := checks.1 + if checks.2 then admit.1 + (if allowed then ctx.probeWork p l else 0) else 0
  if let some err := ctx.startError then .error err
  else if reached q s false then .achieved
  else if ctx.dispatchFault.any (fun f => decide (f.1 < min work ctx.engine)) then
    .error ((ctx.dispatchFault.map Prod.snd).getD "dispatch failed")
  else if ctx.engine < work then .exhausted
  else if !checks.2 then .error "invalid label or committed store"
  else if !allowed then .blocked
  else if (Revalidation.children q ctx.reg ctx.valid p l).isEmpty then .stale
  else .dispatched x (settle q ctx p post finish x matched (ctx.engine - work) report)

theorem same_contract {s a b : Scene R A P F S} (h : Agree q a b)
    (x : Action A) (name : Option N) (tuple : Results.Binding P) :
    contract q ctx s a x name tuple ↔ contract q ctx s b x name tuple := by
  have readingsEq := same_readings q.model (same_view q h)
  unfold contract
  simp only [h.native, h.frontier, readingsEq, same_view q h]

theorem same_settlement (p : Point q) {a b : Scene R A P F S} (h : Agree q a b)
    (ha : Ready q a) (hb : Ready q b) (x : Action A) (matched : Bool)
    (left : Nat) (report : Report N P) :
    settle q ctx p a ha x matched left report = settle q ctx p b hb x matched left report := by
  cases report with
  | failed | refused => rfl
  | commit name tuple =>
    simp only [settle, same_contract q ctx (s := scene q p) h x name tuple,
      same_point q h ha hb (ctx.prior ++ [(ctx.label, tuple)])]

theorem initial {a b : Scene R A P F S} (before : Agree q a b)
    (ha : Ready q a) (hb : Ready q b) (xs : List (Label A P × Results.Binding P)) :
    reached q (scene q (atTrace q a ha xs)) false =
      reached q (scene q (atTrace q b hb xs)) false := by
  rw [same_point q before ha hb]

theorem x1_t3_1 {a b c d : Scene R A P F S} (before : Agree q a b) (after : Agree q c d)
    (ha : Ready q a) (hb : Ready q b) (hc : Ready q c) (hd : Ready q d) (report : Report N P) :
    decideTurn q ctx a c ha hc report = decideTurn q ctx b d hb hd report := by
  simp only [decideTurn, same_point q before ha hb ctx.prior,
    same_settlement q ctx _ after hc hd]

/-- A reduced validator exists on the image of the legal inputs exactly under invariance. -/
theorem reduce_iff {I O D : Type} (legal : I → Prop) (observe : I → O) (run : I → D) :
    (∃ f : O → Option D, ∀ i, legal i → f (observe i) = some (run i)) ↔
    ∀ i j, legal i → legal j → observe i = observe j → run i = run j := by
  constructor
  · rintro ⟨f, correct⟩ i j hi hj eq
    exact Option.some.inj ((correct i hi).symm.trans (eq ▸ correct j hj))
  · intro invariant
    let member (o : O) := ∃ i, legal i ∧ observe i = o
    refine ⟨fun o => if h : member o then some (run (Classical.choose h)) else none, ?_⟩
    intro i hi
    have h : member (observe i) := ⟨i, hi, rfl⟩
    simp only [dite_eq_left h]
    exact congrArg some (invariant _ i (Classical.choose_spec h).1 hi (Classical.choose_spec h).2)

/-- The inner option can clear a slot. A missing edit inherits its baseline value. -/
theorem delta_exact {K T : Type} (base target : K → Option T) (edits : K → Option (Option T)) :
    (fun k => (edits k).getD (base k)) = target ↔
      ∀ k, (edits k = none → base k = target k) ∧
        ∀ v, edits k = some v → v = target k := by
  rw [funext_iff]
  apply forall_congr'
  intro k
  cases e : edits k <;> simp

end Planning.Search.Execution

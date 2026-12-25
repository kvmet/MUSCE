import Planning.Edges

/-! D4.5 work for the reference traversal. Each sum is expanded into unit charges by Guided.charge. -/

noncomputable section
namespace Planning.Search
open L0 Transition

variable {G R C A P L : Type} {V F : C → Type} {S : G → Scale}

def each {α : Type} (xs : List α) (f : α → Nat) := (xs.map fun x => 1 + f x).sum

def productWork : List Nat → Nat
  | [] => 0
  | n :: rest => n * (1 + productWork rest)

variable [DecidableEq C] [DecidableEq P] [DecidableEq L] [DecidableEq A] [DecidableEq R]
    [Fintype P] [Fintype C] [Fintype R] [LinearOrder G] (q : Query A P L R V F S)
    (s : Scene R A P F S)

/-- Read each declared dependency on its live domain before invoking the app reader. -/
def readWork (g : G) (e : Entity) : Nat :=
  if e ∈ s.node.core.live then
    2 + each (q.model.readers.deps g).attach.toList fun d =>
      each s.node.core.live.toList fun x => readWork d.val x
  else 1
termination_by q.model.readers.rank g
decreasing_by exact q.model.readers.earlier g _ d.property

def evalWork (η : Env P) (domain : Finset Entity) (atoms : List (Test S P L R C)) :
    List L → (L → Entity) → Nat
  | [], ρ => (allC (atoms.map fun a =>
      let reads := match a with
        | .core atom => atomReads q.model.native.containment q.model.native.marker s.node.core η ρ atom
        | .unary g t _ => readWork q s g (resolve t η ρ)
        | .compare g u v _ => readWork q s g (resolve u η ρ) + readWork q s g (resolve v η ρ)
      (1 + reads, decide (holds q.model.native.containment q.model.native.marker s.node.core
        (readings q.model s.node) η ρ a)))).1
  | x :: xs, ρ => (anyC ((domain.sort (· ≤ ·)).map fun v =>
      let σ := Function.update ρ x v
      (1 + evalWork η domain atoms xs σ,
        evaluate q.model.native.containment q.model.native.marker s.node.core
          (readings q.model s.node) η domain atoms xs σ))).1

def formulaWork (η : Env P) (domain : Finset Entity) (f : Planning.Formula S P L R C) :=
  evalWork q s η domain f.atoms f.locals (fun _ => 0)

def testWork (η : Env P) (c : Condition S P L R C) :=
  formulaWork q s η (maskDom s.node.core c.mask) c.formula

def goalWork :=
  match q.goal with
  | .state bindings _ c => testWork q s ⟨q.actor, bindings, fun _ => q.actor⟩ c
  | .perform .. => 0

def ruleDecision (x : Action A) :=
  anyC (q.rules.map fun r =>
    let inputs := ruleInputs q x r
    let work := if inputs.2 then testWork q s (env q x.schema x.values) r.condition else 0
    (inputs.1 + work, matchesRule q s x r))

omit [Fintype C] [Fintype R] [LinearOrder G] in
theorem ruleDecision_exact (ok : validate q) (x : Action A) :
    (!(ruleDecision q s x).2) = true ↔ ∀ r ∈ q.rules, ¬ forbids q s x r := by
  rw [ruleDecision, anyC_snd, List.any_map]
  exact rules_iff q s ok x

def candidateWork (l : Label A P) :=
  l.inputs.length + match resolveAction l (Core.store s.trace) with
  | none => 0
  | some vs =>
    let a := l.affordance.1
    let x : Action A := ⟨a, vs, l.affordance.2⟩
    let η := env q a vs
    let α := q.schemas a
    let request := match q.goal with
      | .state .. => 0
      | .perform b fixed payload c =>
        if a = b ∧ l.affordance.2 = payload then
          let checks := allC (fixed.map fun (p, e) => (1, decide (η.inputVal p = e)))
          1 + checks.1 + if checks.2 then testWork q s η c else 0
        else 1
    let excluded := checks q.excluded fun y => (1, decide ((q.actor, x) ≠ y))
    let rules := ruleDecision q s x
    (allC ([(1, decide (α.mode ≠ .opaque ∧ α.mode ∈ q.policy)),
      (1, decide (q.actor ∈ s.node.core.live))] ++
      vs.map (fun e => (1, decide (e ∈ s.node.core.live))) ++
      [(1, q.gate q.actor x), excluded] ++
      α.guards.map (fun c => (1 + testWork q s η c, test q s η c)) ++
      [(rules.1, !rules.2), (request, true)])).1

variable (act : Step (A × List Payload) P L R V S)

def changeChecks {scale : Scale} (prior final : Option scale.Value) (ops : List (Change scale)) :=
  checks ops fun op => (1, op.test prior final)

def opaqueChecks {scale : Scale} (live : Bool) (prior initial final : Option scale.Value)
    (ops : List (Change scale)) :=
  allC [(1, live || final.isNone),
    if ops.isEmpty then (1, final == (if live then initial else none))
    else changeChecks prior final ops]

theorem opaqueChecks_exact {scale : Scale} (live : Bool) (prior initial final : Option scale.Value)
    (ops : List (Change scale)) :
    (opaqueChecks live prior initial final ops).2 = Modeled.accepts live prior initial final ops := by
  cases ops <;> simp [opaqueChecks, Modeled.accepts, changeChecks, checks, allC_snd,
    List.all_map, Function.comp_def]

def opaqueWork (η : Env P) (base : Modeled.Node R F S) (k : Entity × G) :=
  let ops := changes act η k.2 k.1
  let prior := Modeled.projection s.node k.2 k.1
  let initial := Gauges.initial act η s k
  let live := decide (k.1 ∈ base.core.live)
  let direction := anyC (ops.map fun op => (1, match op with
    | .down _ => true
    | _ => false))
  act.prediction.effects.length + 3 + direction.1 +
    each (none :: (Modeled.ranks ops).map some) fun v => (opaqueChecks live prior initial v ops).1

def fixedReads (tracked : Finset C) (before core : Observation R C) :
    ResolvedEffect R C P → Nat
  | .setComponent e c | .removeComponent e c =>
    if c ∉ tracked then 0 else
      let field := if e ∈ before.live then 1 else 1 + if core.componentRead c e then 1 else 0
      2 + if e ∈ core.live then 1 + field else 0
  | _ => 0

def frameWork (η : Env P) (core : Observation R C) :=
  let m := q.model
  let p := patch act s η
  (checks p.effects fun e =>
    (1 + fixedReads m.tracked s.node.core core e, fixedEdit p m s.node core e)).1 +
    match constructFixed p m s.node core with
    | none => 0
    | some fixed =>
      let base := {s.node with core, fixed}
      let slots := Gauges.slots act η m
      act.prediction.effects.length + each slots (opaqueWork s act η base) +
        productWork (slots.map fun k => (Gauges.domain act η s base k).length) +
        each (Gauges.assignments act η m s base) fun f =>
          let after := Gauges.materialize base f
          (checks (Gauges.mentioned act η) fun k =>
            if m.isOpaque k.2 then (1, true) else
              let ops := changes act η k.2 k.1
              let checked := changeChecks (readings m s.node k.2 k.1)
                (readings m after k.2 k.1) ops
              (1 + act.prediction.effects.length + readWork q s k.2 k.1 +
                readWork q {s with node := after} k.2 k.1 + checked.1, checked.2)).1

/-- Build the birth table once. Each search stops at its first matching Create. -/
def templateWork (p : Patch R P V S) :=
  each p.births.toList fun e =>
    (anyC (p.effects.map fun ef => (1, (owner p.results e ef).isSome))).1

def nativeWork (η : Env P) :=
  let n := q.model.native
  let p := patch act s η
  let u := Uset p.seed p.births
  let v := Vset p.seed p.births p.effects
  let rs := q.vocab.relations
  let cs := q.vocab.components
  let components := fun c (e : ↥v) => compVals n.idComp n.alias_of p.effects p.seed u c e
  let widths := rs.flatMap (fun r => (finList u).map fun e => (p.targets n r e).length) ++
    cs.flatMap (fun c => (finList v).map fun e => (components c e).length)
  let relationReads := each rs fun r => each (finList u) fun e =>
    if (p.pin n r e).isSome then 1 + p.effects.length else
      (relValsC n.alias_of p.effects p.seed u r e).1
  let componentReads := each cs fun c => each (finList v) fun e =>
    (compValsC n.idComp n.alias_of rs p.effects p.seed u c e).1
  act.prediction.effects.length + p.effects.length + templateWork p +
    relationReads + componentReads + productWork widths +
    each (tabsGen rs cs u v (p.targets n) components) fun t =>
      let cand := Tabulated.ofTab u v t
      let checks := validTabChecks n.idComp n.alias_of rs cs n.controls n.focus n.containment
        n.marker p.effects n.mt p.seed p.births p.results cand
      closureWork n.idComp rs n.mt p.effects p.seed p.births cand +
        repairWork n.idComp rs n.controls n.focus p.effects n.mt p.seed p.births cand +
        (allC checks).1 +
        if validTab n.idComp n.alias_of n.controls n.focus n.containment n.marker
            p.effects n.mt p.seed p.births p.results cand then
          1 + frameWork q s act η (projC n.idComp n.alias_of n.controls n.focus
            p.effects n.mt p.seed p.births cand)
        else 0

def targetChecks :=
  checks (created act) fun role =>
    match act.templates role with
    | none => (1, true)
    | some t => allC [(1, true), checks q.vocab.relations fun r =>
      (if (t.link r).isSome then 2 else 1,
        (t.link r).all fun e => decide (e ∈ s.node.core.live))]

omit [DecidableEq C] [DecidableEq A] [DecidableEq L] [DecidableEq R] [Fintype P]
    [Fintype C] [Fintype R] [LinearOrder G] in
theorem targetChecks_exact : (targetChecks q s act).2 ↔ liveTargets act s q.vocab := by
  rw [targetChecks, checks_pass, liveTargets, List.all_eq_true]
  refine forall_congr' fun role => forall_congr' fun _ => ?_
  cases act.templates role <;> simp [allC_snd, checks_pass, List.all_eq_true]

def bindingWork (α : Schema P L R V S) :=
  let pre := predecessor q.model act s
  let targets := targetChecks q s act
  act.prediction.effects.length + targets.1 +
    if targets.2 && decide (FrontierAt s.frontier s.node.core) then
      each (frontiers s.frontier maxIdentity) fun finish =>
        let roles := created act
        productWork (roles.map fun _ => finish - s.frontier) +
          each (Results.tuples (fun _ => List.range' s.frontier (finish - s.frontier))
            roles (fun _ => none)) fun seed =>
            roles.length + if (roles.map fun p => (seed p).getD 0).Nodup then
              let raw := α.provide pre seed
              let domain := restrictDomain finish raw
              each α.ordinary (fun p => (raw p).length) + productWork (α.ordinary.map fun p => (domain p).length) +
                each (Results.tuples domain α.ordinary seed) fun b =>
                  let η := Results.env pre b
                  formulaWork q s η pre.witnesses act.declarationFilter +
                  if Results.test pre b act.declarationFilter then
                    formulaWork q s η pre.witnesses act.requestFilter +
                    if Results.test pre b act.requestFilter then nativeWork q s act η else 0
                  else 0
            else 0
    else 0

def expansionWork :=
  s.trace.length * (1 + Fintype.card P) +
    each q.order (fun a => (payloads q a).length *
      productWork ((choices q s a).map List.length)) +
    each (candidates q s) (candidateWork q s) +
    (applicable q s).length +
    each (admitted q s) fun (l, x) => bindingWork q s (step q l x) (q.schemas x.schema)

end Planning.Search

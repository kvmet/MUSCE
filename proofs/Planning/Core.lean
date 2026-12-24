import L0.Plan
import Planning.Successors

/-! X1-T2.2. Embed Layer 0 with no tracked fields, gauges or templates. -/

namespace Planning.Core
open L0 Transition Results Modeled

variable {R C P L A Au : Type}

abbrev scales : Fin 0 → Scale := Fin.elim0
abbrev fields (C : Type) := fun _ : C => Empty
abbrev Scene (R C P A : Type) := State R A P (fields C) scales

def model (n : Native R C) : Transition.Model R (fields C) (fields C) scales where
  native := n
  tracked := ∅
  project _ := id
  isOpaque := Fin.elim0
  readers := {
    Base _ := Unit
    rank := Fin.elim0
    deps := Fin.elim0
    earlier := fun g => Fin.elim0 g
    Input _ := Unit
    gather := fun g => Fin.elim0 g
    run := fun g => Fin.elim0 g }
  base _ _ := ()

theorem scene_eq {s t : Scene R C P A} (core : s.node.core = t.node.core)
    (frontier : s.frontier = t.frontier) (trace : s.trace = t.trace) : s = t := by
  obtain ⟨⟨_, f, i, e⟩, _, _⟩ := s
  obtain ⟨⟨_, f', i', e'⟩, _, _⟩ := t
  have hf : f = f' := Subsingleton.elim _ _
  have hi : i = i' := Subsingleton.elim _ _
  have he : e = e' := Subsingleton.elim _ _
  dsimp only at core frontier trace
  rw [core, frontier, trace, hf, hi, he]

variable [DecidableEq P]

def binding (sig : List P) (β : P → Entity) : Binding P :=
  fun q => if q ∈ sig then some (β q) else none

def total (b : Binding P) : P → Entity := fun q => (b q).getD canonVal

theorem total_binding (sig : List P) (β : P → Entity) :
    total (binding sig β) = canonExt sig β := by
  funext q
  by_cases h : q ∈ sig <;> simp [total, binding, canonExt, canonVal, h]

theorem tuple_binding (sig : List P) (β : P → Entity) :
    tupleVal sig (sig.map β) = binding sig β := by
  funext q
  induction sig with
  | nil => simp [tupleVal, binding]
  | cons p ps ih =>
    by_cases h : p = q
    · subst p
      simp [tupleVal, binding]
    · simp [tupleVal, binding, h, Ne.symm h] at ih ⊢
      exact ih

def store (tr : List (PlannedAction A P × Binding P)) : Bnd P :=
  fun i q => tr[i]?.bind fun entry => entry.2 q

variable (Q : PlanQuery R C P L A Au)

def embed (x : PNode R C P A) : Scene R C P A where
  node := ⟨Q.curO x, fun _ _ => none, fun _ _ => none, fun _ _ => none⟩
  frontier := Q.curF x
  trace := x.map fun s => (s.act, binding (Q.schemas s.act.affordance).resultOrder s.β)

theorem store_embed [Fintype P] (x : PNode R C P A) : store (embed Q x).trace = Q.bnd x := by
  induction x using List.reverseRecOn with
  | nil => rfl
  | append_singleton x s ih =>
    simp only [PlanQuery.bnd, storeOfSteps, List.take_length] at ih ⊢
    rw [List.map_append, List.map_singleton, occOf, storeOf_snoc_publish, List.length_map, ← ih]
    funext i q
    by_cases h : i = x.length
    · subst i
      simp [store, embed, publish, tuple_binding, PlanQuery.reg, registryOf]
    · simp only [publish, h, ite_false, store, embed, List.getElem?_map]
      by_cases hi : i < x.length
      · rw [List.getElem?_append_left hi]
      · rw [List.getElem?_eq_none (by simp; omega), List.getElem?_eq_none (by omega)]

def prediction (α : Schema R C P L Au) (a : PlannedAction A P) (actor : Entity)
    (vs : List Entity) : Step A P L R (fields C) scales where
  label := a
  actor := actor
  inputs := (schemaEnv α actor vs (fun _ => 0)).inputVal
  known := ∅
  witnesses := ∅
  prediction := ⟨α.resultOrder.toFinset, α.effectList.map Clause.core⟩
  templates _ := none
  declarationFilter := ⟨[], []⟩
  requestFilter := ⟨[], []⟩

variable [DecidableEq R] [DecidableEq C] [DecidableEq L]
    (α : Schema R C P L Au) (a : PlannedAction A P) (actor : Entity) (vs : List Entity)

def ordinary : List P :=
  α.resultOrder.filter fun q => q ∉ created (prediction α a actor vs)

theorem scope (ok : α.Admitted) :
    BindingScope (prediction α a actor vs) (ordinary α a actor vs) := by
  have nd : α.resultOrder.Nodup := (all_nodupConds _).mp (ok.mono fun _ h => by
    simp only [Schema.admitConds, Multiset.mem_add, h, true_or, or_true])
  refine ⟨?_, nd.filter _, ?_, ?_, ?_⟩
  · intro q hq
    rw [mem_created] at hq
    simp only [prediction, List.mem_map, Clause.core.injEq, exists_eq_right,
      List.mem_toFinset] at hq ⊢
    exact schema_sig_covers ok actor vs (fun _ => 0) q
      (List.mem_map.mpr ⟨_, hq, rfl⟩)
  · intro q
    simp only [ordinary, List.mem_filter, prediction, List.mem_toFinset]
    exact and_congr_right' decide_eq_true_iff
  · simp [Results.admitted, Planning.Formula.Scoped, prediction]
  · simp [Results.admitted, Planning.Formula.Scoped, prediction]

theorem effects (ok : α.Admitted) (β : P → Entity) :
    nativeEffects (prediction α a actor vs) (schemaEnv α actor vs β) =
      resolveEffects α actor vs β := by
  let η := schemaEnv α actor vs β
  have term (t : Term P L) (ht : t.AdmittedAt α.ctx .effect) :
      resolve t η (fun _ => 0) = resolve t η (fun _ => actor) := by
    cases t <;> first | rfl | exact ht.elim
  simp only [nativeEffects, prediction, List.filterMap_map, Function.comp_def, resolveEffects]
  rw [List.filterMap_eq_map']
  apply List.map_congr_left
  intro ef hef
  have had := ok.effects ef hef
  cases ef <;>
    simp only [Effect.Admitted, Check.All, Effect.admitConds, Multiset.insert_eq_cons,
      Multiset.forall_mem_cons, Multiset.mem_singleton, forall_eq] at had <;>
    simp only [resolveEffect]
  case setRelation => rw [term _ had.2.1, term _ had.2.2]
  case clearRelation | setComponent | removeComponent => rw [term _ had.2]
  case setLocus => rw [term _ had.1, term _ had.2]
  case clearLocus | destroy => rw [term _ had]

variable [Fintype R] (n : Native R C) (before after : Scene R C P A)

theorem certified (ok : α.Admitted) (b : Binding P) :
    let step := prediction α a actor vs
    let η := env (predecessor (model n) step before) b
    let es := resolveEffects α actor vs (total b)
    (patch step before η).certified n before.frontier after.frontier after.node.core ↔
      NominalCertified n.idComp n.alias_of n.controls n.focus n.containment n.marker es n.mt
        before.node.core (traceBOf es (total b)) (total b) after.node.core
        before.frontier after.frontier := by
  intro step η es
  have empty (e : Entity) : (patch step before η).template e = none := by
    simp [patch, step, prediction]
  rw [Patch.empty_iff _ _ empty]
  have he : nativeEffects step η = es := effects α a actor vs ok (total b)
  simp only [patch, he]
  rfl

theorem predicts_iff (ok : α.Admitted) :
    predicts (model n) (prediction α a actor vs) before after ↔
      ∃ β : P → Entity,
        (∀ q ∈ α.resultOrder, β q ∈ identities) ∧ canonExt α.resultOrder β = β ∧
        (let es := resolveEffects α actor vs β
         NominalCertified n.idComp n.alias_of n.controls n.focus n.containment n.marker es n.mt
           before.node.core (traceBOf es β) β after.node.core before.frontier after.frontier) ∧
        after.trace = before.trace ++ [(a, binding α.resultOrder β)] := by
  constructor
  · rintro ⟨b, roles, ids, _, _, _, cert, _, tr⟩
    have exactRoles (q : P) : (b q).isSome = true ↔ q ∈ α.resultOrder := by
      simpa only [prediction, List.mem_toFinset] using roles q
    have back : binding α.resultOrder (total b) = b := by
      funext q
      simp only [binding, ← exactRoles, total]
      cases b q <;> rfl
    refine ⟨total b, ?_, ?_, (certified α a actor vs n before after ok b).mp cert, ?_⟩
    · intro q hq
      apply ids q
      simpa only [binding, ite_eq_left hq] using (congrFun back q).symm
    · rw [← total_binding, back]
    · rw [back]
      exact tr
  · rintro ⟨β, ids, canon, cert, tr⟩
    refine ⟨binding α.resultOrder β, ?_, ?_, ?_, ?_, ?_, ?_, ?_, tr⟩
    · simp [Part.exact, prediction, binding]
    · intro q e he
      simp [binding] at he
      exact he.2 ▸ ids q he.1
    · exact ⟨fun _ => 0, by simp [prediction], by simp [prediction]⟩
    · exact ⟨fun _ => 0, by simp [prediction], by simp [prediction]⟩
    · simp [prediction]
    · apply (certified α a actor vs n before after ok _).mpr
      rw [total_binding, canon]
      exact cert
    · exact ⟨by simp [fixedFrame, model], fun g => Fin.elim0 g⟩

end Planning.Core

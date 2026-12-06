/-
  The affordance layer above the structural mutations, per
  `docs/architecture/affordances.md` and the performer's validate -> mutate ->
  narrate shape. Deliberately a SEPARATE judgment from `Exec`: a contested
  affordance may resolve a valid attempt as failure before the first mutation,
  so this layer is nondeterministic on the failure side and deterministic on
  the success side. Collapsing the two layers into one judgment would hide
  exactly that split.

  Contract facts being modeled: the gate and the declarative guards are the
  complete gameplay validation for a deterministic affordance (a refusal after
  guards pass violates the contract, so it is simply not expressible here); a
  contested one resolves inside the commit function. Narration is outside the
  model: it mutates nothing, so no rule here references it.
-/

import MusceProofs.Execute

/-! # Affordance judgment -/

/-- A rejected attempt, with the stage that refused it. -/
inductive Stage where
  | gate
  | guard
  | resolve
  deriving Inhabited

/--
An affordance contract, kept to what the rules depend on: who performs it,
whether resolution is contested (opaque affordances are excluded from planning,
so they need no rule here), the gate and guard predicates, and a total commit
function, because an affordance that begins mutating has no permitted failure
left.
-/
structure Affordance where
  actor : Entity
  /-- The account-floor verdict check. -/
  gate : World → Prop
  /-- The declarative guard conjunction. -/
  guards : World → Prop
  contested : Bool
  commit : World → World

/-- The affordance judgment. No rule mutates partially: each is all-or-nothing. -/
inductive Afford : Affordance → World → World ⊕ Stage → Prop where
  | deniedGate {af : Affordance} {w} (h : ¬ af.gate w) : Afford af w (.inr .gate)
  | deniedGuard {af : Affordance} {w} (hg : af.gate w) (h : ¬ af.guards w) :
      Afford af w (.inr .guard)
  /-- A contested attempt that passed gate and guards may resolve to failure,
  and this is the only nondeterminism in either judgment. -/
  | resolveLose {af : Affordance} {w} (hg : af.gate w) (hgr : af.guards w)
      (hc : af.contested = true) : Afford af w (.inr .resolve)
  /-- A deterministic affordance whose gate and guards passed must commit: a
  post-guard refusal has no constructor, which is the contract made syntax. -/
  | commit {af : Affordance} {w} (hg : af.gate w) (hgr : af.guards w)
      (hc : af.contested = false) : Afford af w (.inl (af.commit w))
  | resolveWin {af : Affordance} {w} (hg : af.gate w) (hgr : af.guards w)
      (hc : af.contested = true) : Afford af w (.inl (af.commit w))

/--
A committed affordance leaves an ordinary world, the same claim as
`inv_preserved` one layer up: no partial mutation is ever visible, because the
only rules that touch the world hand back a whole `af.commit w`. The success
cases also need that commit to preserve `Invariant`, which is a hypothesis about
the affordance's commit function that the structural `inv_preserved` supplies
once a commit is shown to ride valid structural actions; hence the stub.
-/
theorem afford_commit_whole {af : Affordance} {w r}
    (h : Afford af w r) (hw : World.Invariant w) :
    (∃ w', r = .inl w' ∧ World.Invariant w') ∨ (∃ s : Stage, r = .inr s) := by
  cases h
  · exact Or.inr ⟨.gate, rfl⟩
  · exact Or.inr ⟨.guard, rfl⟩
  · exact Or.inr ⟨.resolve, rfl⟩
  · -- both success rules: the result is a whole committed world; the invariant
    -- part needs `World.Invariant (af.commit w)`.
    sorry
  · sorry

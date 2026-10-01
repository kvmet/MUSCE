/-
  The cold model of the `World` that the executor rules quantify over, standing
  for `musce_core::World`. Deliberately minimal: identities, containment, a
  kind-indexed relation registry, a component store, and the registry facts a
  mutator can observe (reserved tags, acyclicity, exhausted id space).
  Components are an opaque tag->value store because the executor treats them
  type-erased, as `SetComponent` does.

  Core-only, so membership is a `Prop`-valued predicate and a relation's target
  is an `Option` (a cleared link is `none`), matching the Rust `Option` target
  rather than a total map.

  If a theorem here disagrees with `musce_core/src/world.rs`, the Rust is
  ground truth and this file is the bug.
-/

/-! # World model -/

/-- Entity identities, as opaque indices. -/
abbrev Entity := Nat

/-- Relation kinds, the `kind: String` argument of `Relate`/`Unrelate`. -/
abbrev Kind := String

/-- Component tags, the `tag: String` argument of the component actions. -/
abbrev Tag := String

/-- Component values, standing for `musce_core::Value`, kept opaque. -/
abbrev Value := String

/--
The model world. Containment and each relation kind are functional maps to an
optional target (a source has at most one target); `none` is no target. The
reverse index the Rust stores is derived here from the forward map, so nothing
must keep two copies in agreement.
-/
structure World where
  /-- Membership as a predicate. -/
  live : Entity → Prop
  /-- Containment: each entity's optional container. -/
  container : Entity → Option Entity
  /-- Each relation kind's forward link, functional and optional. -/
  rels : Kind → Entity → Option Entity
  components : Entity → Tag → Option Value
  /-- Forward-link and identity tags, rejected by `SetComponent` (the Rust
  `RelationTag`/`IdentityTag` mutate errors). -/
  reservedTags : Tag → Prop
  /-- Registered relation/component tags; unregistered ones fail. -/
  registered : Tag → Prop
  /-- Kinds registered acyclic, i.e. Rust `AcyclicRelation`. -/
  acyclicKinds : Kind → Prop
  /-- Set once the id space cannot hand out another identity. -/
  capacityExhausted : Bool

/-- One entity reaches another through one relation kind's forward links. -/
inductive World.Reach : World → Kind → Entity → Entity → Prop where
  | step {w : World} {k a b} (h : w.rels k a = some b) : World.Reach w k a b
  | trans {w : World} {k a b c} (hab : World.Reach w k a b) (hbc : World.Reach w k b c) :
      World.Reach w k a c

/--
The structural invariants `execute` must preserve: containment and relation
edges only point at live entities, acyclic kinds have no cycle, reserved tags
never appear in the component store, and containment never points an entity into
itself. (The cascade's reparenting obligations on `Destroy` are not yet fully
stated; see the `TODO(model)` in `Execute.commit`.)
-/
def World.Invariant (w : World) : Prop :=
  (∀ e c, w.live e → w.container e = some c → w.live c) ∧
  (∀ k s t, w.live s → w.rels k s = some t → w.live t) ∧
  (∀ k, w.acyclicKinds k → ∀ e, w.live e → ¬ World.Reach w k e e) ∧
  (∀ e t v, w.components e t = some v → ¬ w.reservedTags t) ∧
  (∀ e, w.live e → w.container e ≠ some e)

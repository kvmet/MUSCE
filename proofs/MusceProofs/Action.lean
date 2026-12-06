/-
  The structural mutation vocabulary and its error, mirroring `Mutation`,
  `MutationKind`, and `ApplyError` in `musce_action/src/mutation.rs`.

  The model is pure, so `Create` carries the identity it will hand out as
  `fresh`, which the validator checks against capacity. The Rust signature
  `apply(&mut World, Mutation) -> Result<EntityId, ApplyError>` becomes
  `Action → World → Result World` in `Execute.lean`; the returned subject
  identity is recoverable as `Action.subject`.
-/

import MusceProofs.World

/-! # Actions -/

/-- One constructor per mutation primitive, same shapes as the Rust `Mutation`. -/
inductive Action where
  | move (entity into : Entity)
  | create (fresh : Entity) (components : Value)
  | destroy (entity : Entity)
  | setComponent (entity : Entity) (tag : Tag) (value : Value)
  | removeComponent (entity : Entity) (tag : Tag)
  | relate (source target : Entity) (kind : Kind)
  | unrelate (source : Entity) (kind : Kind)
  deriving Inhabited

/-- Which `apply` arm ran, standing for `MutationKind`, tagged onto errors. -/
def Action.kind (a : Action) : String :=
  match a with
  | .move .. => "Move"
  | .create .. => "Create"
  | .destroy .. => "Destroy"
  | .setComponent .. => "SetComponent"
  | .removeComponent .. => "RemoveComponent"
  | .relate .. => "Relate"
  | .unrelate .. => "Unrelate"

/--
The identity `execute` returns: the action's subject. For `Create` it is only
meaningful once the action is valid in that world (`fresh` must be fresh
there), which is what the `subject_create` theorem in `Execute.lean` pins.
-/
def Action.subject (a : Action) : Entity :=
  match a with
  | .move e _ => e
  | .create e _ => e
  | .destroy e => e
  | .setComponent e _ _ => e
  | .removeComponent e _ => e
  | .relate e _ _ => e
  | .unrelate e _ => e

/--
A structural violation, standing for `ApplyError`. The Rust error retains the
operation, the offending entity, and a reason (missing endpoint role, the pair
closing a cycle, `UnknownKind`, `IdSpaceExhausted`, a reserved tag); the model
keeps operation, entity, and the reason as a message. Distinguishing reasons
structurally is deferred until a theorem needs to branch on one.
-/
structure Error where
  operation : String
  entity : Entity
  message : String

//! The executor: the single structural mutation path. `execute` applies one
//! typed `Action` to the world and enforces only the invariants that hold for
//! every source (the entity exists, the containment graph stays acyclic). It runs
//! no gameplay rules and emits no perception events; those live one layer up in
//! the affordance handlers. See `docs/architecture/actions.md`.

use std::fmt;

use musce_core::{EntityId, MutateError, RelationError, Value, World};

/// The structural mutation vocabulary: the typed reflection of the bucket-1
/// `World` mutators. Movement, lifecycle, and type-erased component edits. The
/// executor stays this small; gameplay rules and perception live one layer up.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// Move an entity into a container (a room, a pack, another container).
    Move { entity: EntityId, into: EntityId },
    /// Spawn a root entity from a tag->value component blob. Location-less:
    /// placement is a separate `Move` the caller composes when it makes sense.
    Create { components: Value },
    /// Despawn an entity. Its contents reparent up per the containment cascade.
    Destroy { entity: EntityId },
    /// Deserialize-and-overwrite one component on a live entity (whole-component).
    SetComponent {
        entity: EntityId,
        tag: String,
        value: Value,
    },
    /// Remove one component by tag from a live entity.
    RemoveComponent { entity: EntityId, tag: String },
    /// Wire a non-containment relation: point `source` at `target` under the
    /// relation registered as `kind` (its forward-link tag). The typed face of
    /// World::relate; Move is the containment-specific face.
    Relate {
        source: EntityId,
        target: EntityId,
        kind: String,
    },
    /// Clear `source`'s link in the relation registered as `kind`.
    Unrelate { source: EntityId, kind: String },
}

/// Stable operation context attached to executor errors that are not naturally
/// owned by a component or relation subsystem.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionKind {
    Move,
    Create,
    Destroy,
    SetComponent,
    RemoveComponent,
    Relate,
    Unrelate,
}

impl fmt::Display for ActionKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

/// A structural violation from `execute`. A correct handler validates its rules
/// before committing, so an `ExecError` signals a bug (a handler skipped a check
/// or computed a bad destination), not ordinary rejected play. Thin wrapper over
/// the core mutation errors.
#[derive(Debug)]
pub enum ExecError {
    NoSuchEntity {
        operation: ActionKind,
        entity: EntityId,
    },
    Relation(RelationError),
    Mutate(MutateError),
}

impl From<RelationError> for ExecError {
    fn from(e: RelationError) -> Self {
        ExecError::Relation(e)
    }
}

impl From<MutateError> for ExecError {
    fn from(e: MutateError) -> Self {
        ExecError::Mutate(e)
    }
}

impl fmt::Display for ExecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ExecError::NoSuchEntity { operation, entity } => {
                write!(f, "structural error: {operation} has no entity {entity:?}")
            }
            ExecError::Relation(e) => write!(f, "structural error: {e}"),
            ExecError::Mutate(e) => write!(f, "structural error: {e}"),
        }
    }
}

impl std::error::Error for ExecError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ExecError::NoSuchEntity { .. } => None,
            ExecError::Relation(e) => Some(e),
            ExecError::Mutate(e) => Some(e),
        }
    }
}

/// Apply one action to the world. Returns the action's **subject** (the
/// moved/created/destroyed/edited entity); for `Create` that is the only way the
/// caller learns the new id. Returns `ExecError` only on a structural violation,
/// which the action's source is expected to have already ruled out.
///
/// Structural facts are not emitted here. A mutation can cascade through the
/// relation layer *below* `execute` (a despawn may take related entities with it),
/// so facts are emitted at the `World` mutator layer (`despawn`), which is the only
/// place that observes those cascade removals; `execute` stays untouched. A fact
/// is a typed observation (`Fact::Destroyed`), **not** a perception `Event`, read
/// by reaction systems via `SystemCtx::facts`. See `docs/architecture/actions.md`.
pub fn execute(world: &mut World, action: Action) -> Result<EntityId, ExecError> {
    match action {
        Action::Move { entity, into } => {
            world.move_entity(entity, into)?;
            Ok(entity)
        }
        Action::Create { components } => Ok(world.create(&components)?),
        Action::Destroy { entity } => {
            if !world.contains(entity) {
                return Err(ExecError::NoSuchEntity {
                    operation: ActionKind::Destroy,
                    entity,
                });
            }
            world.despawn(entity);
            Ok(entity)
        }
        Action::SetComponent { entity, tag, value } => {
            world.set_component(entity, &tag, value)?;
            Ok(entity)
        }
        Action::RemoveComponent { entity, tag } => {
            world.remove_component(entity, &tag)?;
            Ok(entity)
        }
        Action::Relate {
            source,
            target,
            kind,
        } => {
            world.relate_tag(source, target, &kind)?;
            Ok(source)
        }
        Action::Unrelate { source, kind } => {
            world.unrelate_tag(source, &kind)?;
            Ok(source)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use musce_core::EntityBuilder;
    use musce_core::{Controls, Description, Locus, Map, MutateError};

    fn locus(w: &mut World) -> EntityId {
        let mut b = EntityBuilder::new();
        b.add(Locus);
        w.spawn(b).unwrap()
    }

    // Container/item are app kinds, not engine machinery, so these executor tests
    // (which exercise the kind-agnostic structural actions) use bare entities: a
    // "container" is just something other things get moved into.
    fn container(w: &mut World) -> EntityId {
        w.spawn(EntityBuilder::new()).unwrap()
    }

    fn item(w: &mut World) -> EntityId {
        w.spawn(EntityBuilder::new()).unwrap()
    }

    /// A component blob `{ "locus": null, "description": <desc> }`, built through
    /// the re-exported JSON types (the action layer has no serde_json of its own).
    /// `locus` stands in as a core-registered marker so `create` accepts the blob.
    fn locus_blob(desc: &str) -> Value {
        let mut m = Map::new();
        m.insert("locus".into(), Value::Null);
        m.insert("description".into(), Value::String(desc.into()));
        Value::Object(m)
    }

    #[test]
    fn create_reports_id_exhaustion() {
        let mut world = World::new();
        world.load(&[], u64::MAX).unwrap();
        let result = execute(
            &mut world,
            Action::Create {
                components: locus_blob("full"),
            },
        );
        assert!(matches!(
            result,
            Err(ExecError::Mutate(MutateError::IdSpaceExhausted))
        ));
        assert_eq!(world.entity_count(), 0);
        assert_eq!(world.next_id(), u64::MAX);
    }

    #[test]
    fn move_commits() {
        let mut w = World::new();
        let hall = locus(&mut w);
        let sword = item(&mut w);

        execute(
            &mut w,
            Action::Move {
                entity: sword,
                into: hall,
            },
        )
        .unwrap();

        assert_eq!(w.container_of(sword), Some(hall));
        assert_eq!(w.contents(hall), &[sword]);
    }

    #[test]
    fn move_cycle_is_exec_error() {
        let mut w = World::new();
        let a = container(&mut w);
        let b = container(&mut w);
        execute(&mut w, Action::Move { entity: b, into: a }).unwrap();

        // a into b would close a loop; the executor reflects the structural reject.
        let err = execute(&mut w, Action::Move { entity: a, into: b });
        assert!(matches!(
            err,
            Err(ExecError::Relation(RelationError::Cycle { .. }))
        ));
    }

    #[test]
    fn move_missing_entity_is_exec_error() {
        let mut w = World::new();
        let hall = locus(&mut w);
        let ghost = EntityId(9999); // never spawned

        let err = execute(
            &mut w,
            Action::Move {
                entity: ghost,
                into: hall,
            },
        );
        assert!(matches!(
            err,
            Err(ExecError::Relation(RelationError::NoSuchEntity { .. }))
        ));
    }

    #[test]
    fn move_returns_its_subject() {
        let mut w = World::new();
        let hall = locus(&mut w);
        let sword = item(&mut w);
        let subject = execute(
            &mut w,
            Action::Move {
                entity: sword,
                into: hall,
            },
        )
        .unwrap();
        assert_eq!(subject, sword);
    }

    #[test]
    fn create_returns_new_id_with_components() {
        let mut w = World::new();
        let id = execute(
            &mut w,
            Action::Create {
                components: locus_blob("a torch"),
            },
        )
        .unwrap();

        assert!(w.has::<Locus>(id));
        assert_eq!(w.get::<Description>(id).unwrap().0, "a torch");
    }

    #[test]
    fn destroy_removes_entity_and_reparents_contents() {
        let mut w = World::new();
        let hall = locus(&mut w);
        let bag = container(&mut w);
        let coin = item(&mut w);
        w.move_entity(bag, hall).unwrap();
        w.move_entity(coin, bag).unwrap();

        let subject = execute(&mut w, Action::Destroy { entity: bag }).unwrap();

        assert_eq!(subject, bag);
        assert!(!w.contains(bag));
        // The Reparent cascade spills the bag's contents up to the hall.
        assert_eq!(w.container_of(coin), Some(hall));
    }

    #[test]
    fn destroy_rejects_a_missing_subject_with_operation_context() {
        let mut w = World::new();
        let missing = EntityId(99_999);
        let error = execute(&mut w, Action::Destroy { entity: missing });
        assert!(matches!(
            error,
            Err(ExecError::NoSuchEntity {
                operation: ActionKind::Destroy,
                entity,
            }) if entity == missing
        ));
    }

    #[test]
    fn set_and_remove_component_apply() {
        let mut w = World::new();
        let it = item(&mut w);

        execute(
            &mut w,
            Action::SetComponent {
                entity: it,
                tag: "description".into(),
                value: Value::String("a worn map".into()),
            },
        )
        .unwrap();
        assert_eq!(
            w.component_value(it, "description").unwrap(),
            Some(Value::String("a worn map".into()))
        );

        execute(
            &mut w,
            Action::RemoveComponent {
                entity: it,
                tag: "description".into(),
            },
        )
        .unwrap();
        assert_eq!(w.component_value(it, "description").unwrap(), None);
    }

    #[test]
    fn structural_violations_surface_as_exec_error() {
        let mut w = World::new();
        let it = item(&mut w);

        // Relation tag on Create.
        let mut m = Map::new();
        m.insert("contained_by".into(), Value::from(1u64));
        let err = execute(
            &mut w,
            Action::Create {
                components: Value::Object(m),
            },
        );
        assert!(matches!(
            err,
            Err(ExecError::Mutate(MutateError::RelationTag(_)))
        ));

        // Identity tag on SetComponent.
        let err = execute(
            &mut w,
            Action::SetComponent {
                entity: it,
                tag: "id".into(),
                value: Value::from(7u64),
            },
        );
        assert!(matches!(
            err,
            Err(ExecError::Mutate(MutateError::IdentityTag(_)))
        ));
    }

    #[test]
    fn relate_and_unrelate_wire_a_relation_through_execute() {
        let mut w = World::new();
        let controller = item(&mut w);
        let puppet = item(&mut w);

        let subject = execute(
            &mut w,
            Action::Relate {
                source: puppet,
                target: controller,
                kind: "controlled_by".into(),
            },
        )
        .unwrap();
        assert_eq!(subject, puppet);
        assert_eq!(w.target_of::<Controls>(puppet), Some(controller));
        assert_eq!(w.sources_of::<Controls>(controller), &[puppet]);

        execute(
            &mut w,
            Action::Unrelate {
                source: puppet,
                kind: "controlled_by".into(),
            },
        )
        .unwrap();
        assert_eq!(w.target_of::<Controls>(puppet), None);
    }

    #[test]
    fn relate_unknown_kind_is_exec_error() {
        let mut w = World::new();
        let a = item(&mut w);
        let b = item(&mut w);
        let err = execute(
            &mut w,
            Action::Relate {
                source: a,
                target: b,
                kind: "no_such_relation".into(),
            },
        );
        assert!(matches!(
            err,
            Err(ExecError::Relation(RelationError::UnknownKind(_)))
        ));
    }

    #[test]
    fn unrelate_unknown_kind_is_exec_error() {
        let mut w = World::new();
        let a = item(&mut w);
        let err = execute(
            &mut w,
            Action::Unrelate {
                source: a,
                kind: "no_such_relation".into(),
            },
        );
        assert!(matches!(
            err,
            Err(ExecError::Relation(RelationError::UnknownKind(_)))
        ));
    }

    #[test]
    fn unrelate_rejects_a_missing_source_with_relation_context() {
        let mut w = World::new();
        let missing = EntityId(99_999);
        let error = execute(
            &mut w,
            Action::Unrelate {
                source: missing,
                kind: "controlled_by".into(),
            },
        );
        assert!(matches!(
            error,
            Err(ExecError::Relation(RelationError::NoSuchEntity {
                kind,
                role: musce_core::RelationRole::Source,
                entity,
            })) if kind == "controlled_by" && entity == missing
        ));
    }
}

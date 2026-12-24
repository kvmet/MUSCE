//! The single structural mutation path. `apply` writes one typed `Mutation` to
//! the world and enforces only the invariants that hold for every source (the
//! entity exists, the containment graph stays acyclic). It runs no gameplay rules
//! and emits no perception events; those live one layer up in the affordance
//! handlers. See `docs/architecture/mutations.md`.

use std::fmt;

use musce_core::{EntityId, Json, MutateError, RelationError, World};

/// The structural mutation vocabulary: the typed reflection of the bucket-1
/// `World` mutators. Movement, lifecycle, and type-erased component edits. The
/// mutation path stays this small; gameplay rules and perception live one layer up.
#[derive(Debug, Clone, PartialEq)]
pub enum Mutation {
    /// Move an entity into a container (a room, a pack, another container).
    Move { entity: EntityId, into: EntityId },
    /// Spawn a root entity from a tag->value component blob. Location-less:
    /// placement is a separate `Move` the caller composes when it makes sense.
    Create { components: Json },
    /// Despawn an entity. Its contents reparent up per the containment cascade.
    Destroy { entity: EntityId },
    /// Deserialize-and-overwrite one component on a live entity (whole-component).
    SetComponent {
        entity: EntityId,
        tag: String,
        value: Json,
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

/// Stable operation context attached to apply errors that are not naturally
/// owned by a component or relation subsystem.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MutationKind {
    Move,
    Create,
    Destroy,
    SetComponent,
    RemoveComponent,
    Relate,
    Unrelate,
}

impl fmt::Display for MutationKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

/// A structural violation from `apply`. A correct handler validates its rules
/// before committing, so an `ApplyError` signals a bug (a handler skipped a check
/// or computed a bad destination), not an ordinary refusal. Thin wrapper over
/// the core mutation errors.
#[derive(Debug)]
pub enum ApplyError {
    MissingTemplate(String),
    NoSuchEntity {
        operation: MutationKind,
        entity: EntityId,
    },
    Relation(RelationError),
    Mutate(MutateError),
}

impl From<RelationError> for ApplyError {
    fn from(e: RelationError) -> Self {
        ApplyError::Relation(e)
    }
}

impl From<MutateError> for ApplyError {
    fn from(e: MutateError) -> Self {
        ApplyError::Mutate(e)
    }
}

impl fmt::Display for ApplyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ApplyError::NoSuchEntity { operation, entity } => {
                write!(f, "structural error: {operation} has no entity {entity:?}")
            }
            ApplyError::MissingTemplate(role) => write!(f, "no creation template for role {role}"),
            ApplyError::Relation(e) => write!(f, "structural error: {e}"),
            ApplyError::Mutate(e) => write!(f, "structural error: {e}"),
        }
    }
}

impl std::error::Error for ApplyError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ApplyError::NoSuchEntity { .. } | ApplyError::MissingTemplate(_) => None,
            ApplyError::Relation(e) => Some(e),
            ApplyError::Mutate(e) => Some(e),
        }
    }
}

/// Apply one mutation to the world. Returns the mutation's **subject** (the
/// moved/created/destroyed/edited entity); for `Create` that is the only way the
/// caller learns the new id. Returns `ApplyError` only on a structural violation,
/// which the mutation's source is expected to have already ruled out.
///
/// Structural facts are not emitted here. A mutation can cascade through the
/// relation layer *below* `apply` (a despawn may take related entities with it),
/// so facts are emitted at the `World` mutator layer (`despawn`), which is the only
/// place that observes those cascade removals; `apply` stays untouched. A fact
/// is a typed observation (`Fact::Destroyed`), **not** a perception `Event`, read
/// by reaction systems via `SystemCtx::facts`. See `docs/architecture/mutations.md`.
pub fn apply(world: &mut World, action: Mutation) -> Result<EntityId, ApplyError> {
    match action {
        Mutation::Move { entity, into } => {
            world.move_entity(entity, into)?;
            Ok(entity)
        }
        Mutation::Create { components } => Ok(world.create(&components)?),
        Mutation::Destroy { entity } => {
            if !world.contains(entity) {
                return Err(ApplyError::NoSuchEntity {
                    operation: MutationKind::Destroy,
                    entity,
                });
            }
            world.despawn(entity);
            Ok(entity)
        }
        Mutation::SetComponent { entity, tag, value } => {
            world.set_component(entity, &tag, value)?;
            Ok(entity)
        }
        Mutation::RemoveComponent { entity, tag } => {
            world.remove_component(entity, &tag)?;
            Ok(entity)
        }
        Mutation::Relate {
            source,
            target,
            kind,
        } => {
            world.relate_tag(source, target, &kind)?;
            Ok(source)
        }
        Mutation::Unrelate { source, kind } => {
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

    // Container/item are app kinds, not engine machinery, so these mutation tests
    // (which exercise the kind-agnostic structural mutations) use bare entities: a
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
    fn locus_blob(desc: &str) -> Json {
        let mut m = Map::new();
        m.insert("locus".into(), Json::Null);
        m.insert("description".into(), Json::String(desc.into()));
        Json::Object(m)
    }

    #[test]
    fn create_reports_id_exhaustion() {
        let mut world = World::new();
        world.load(&[], u64::MAX).unwrap();
        let result = apply(
            &mut world,
            Mutation::Create {
                components: locus_blob("full"),
            },
        );
        assert!(matches!(
            result,
            Err(ApplyError::Mutate(MutateError::IdSpaceExhausted))
        ));
        assert_eq!(world.entity_count(), 0);
        assert_eq!(world.next_id(), u64::MAX);
    }

    #[test]
    fn move_commits() {
        let mut w = World::new();
        let hall = locus(&mut w);
        let sword = item(&mut w);

        apply(
            &mut w,
            Mutation::Move {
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
        apply(&mut w, Mutation::Move { entity: b, into: a }).unwrap();

        // a into b would close a loop; `apply` reflects the structural reject.
        let err = apply(&mut w, Mutation::Move { entity: a, into: b });
        assert!(matches!(
            err,
            Err(ApplyError::Relation(RelationError::Cycle { .. }))
        ));
    }

    #[test]
    fn move_missing_entity_is_exec_error() {
        let mut w = World::new();
        let hall = locus(&mut w);
        let ghost = EntityId(9999); // never spawned

        let err = apply(
            &mut w,
            Mutation::Move {
                entity: ghost,
                into: hall,
            },
        );
        assert!(matches!(
            err,
            Err(ApplyError::Relation(RelationError::NoSuchEntity { .. }))
        ));
    }

    #[test]
    fn move_returns_its_subject() {
        let mut w = World::new();
        let hall = locus(&mut w);
        let sword = item(&mut w);
        let subject = apply(
            &mut w,
            Mutation::Move {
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
        let id = apply(
            &mut w,
            Mutation::Create {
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

        let subject = apply(&mut w, Mutation::Destroy { entity: bag }).unwrap();

        assert_eq!(subject, bag);
        assert!(!w.contains(bag));
        // The Reparent cascade spills the bag's contents up to the hall.
        assert_eq!(w.container_of(coin), Some(hall));
    }

    #[test]
    fn destroy_rejects_a_missing_subject_with_operation_context() {
        let mut w = World::new();
        let missing = EntityId(99_999);
        let error = apply(&mut w, Mutation::Destroy { entity: missing });
        assert!(matches!(
            error,
            Err(ApplyError::NoSuchEntity {
                operation: MutationKind::Destroy,
                entity,
            }) if entity == missing
        ));
    }

    #[test]
    fn set_and_remove_component_apply() {
        let mut w = World::new();
        let it = item(&mut w);

        apply(
            &mut w,
            Mutation::SetComponent {
                entity: it,
                tag: "description".into(),
                value: Json::String("a worn map".into()),
            },
        )
        .unwrap();
        assert_eq!(
            w.component_value(it, "description").unwrap(),
            Some(Json::String("a worn map".into()))
        );

        apply(
            &mut w,
            Mutation::RemoveComponent {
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
        m.insert("contained_by".into(), Json::from(1u64));
        let err = apply(
            &mut w,
            Mutation::Create {
                components: Json::Object(m),
            },
        );
        assert!(matches!(
            err,
            Err(ApplyError::Mutate(MutateError::RelationTag(_)))
        ));

        // Identity tag on SetComponent.
        let err = apply(
            &mut w,
            Mutation::SetComponent {
                entity: it,
                tag: "id".into(),
                value: Json::from(7u64),
            },
        );
        assert!(matches!(
            err,
            Err(ApplyError::Mutate(MutateError::IdentityTag(_)))
        ));
    }

    #[test]
    fn relate_and_unrelate_wire_a_relation_through_execute() {
        let mut w = World::new();
        let controller = item(&mut w);
        let puppet = item(&mut w);

        let subject = apply(
            &mut w,
            Mutation::Relate {
                source: puppet,
                target: controller,
                kind: "controlled_by".into(),
            },
        )
        .unwrap();
        assert_eq!(subject, puppet);
        assert_eq!(w.target_of::<Controls>(puppet), Some(controller));
        assert_eq!(w.sources_of::<Controls>(controller), &[puppet]);

        apply(
            &mut w,
            Mutation::Unrelate {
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
        let err = apply(
            &mut w,
            Mutation::Relate {
                source: a,
                target: b,
                kind: "no_such_relation".into(),
            },
        );
        assert!(matches!(
            err,
            Err(ApplyError::Relation(RelationError::UnknownKind(_)))
        ));
    }

    #[test]
    fn unrelate_unknown_kind_is_exec_error() {
        let mut w = World::new();
        let a = item(&mut w);
        let err = apply(
            &mut w,
            Mutation::Unrelate {
                source: a,
                kind: "no_such_relation".into(),
            },
        );
        assert!(matches!(
            err,
            Err(ApplyError::Relation(RelationError::UnknownKind(_)))
        ));
    }

    #[test]
    fn unrelate_rejects_a_missing_source_with_relation_context() {
        let mut w = World::new();
        let missing = EntityId(99_999);
        let error = apply(
            &mut w,
            Mutation::Unrelate {
                source: missing,
                kind: "controlled_by".into(),
            },
        );
        assert!(matches!(
            error,
            Err(ApplyError::Relation(RelationError::NoSuchEntity {
                kind,
                role: musce_core::RelationRole::Source,
                entity,
            })) if kind == "controlled_by" && entity == missing
        ));
    }
}

//! The per-relation handlers `register_relation` stores as fn pointers, one
//! monomorphized copy per relation kind.

use std::collections::{HashMap, HashSet};

use super::World;
use crate::component::Id;
use crate::fact::DestroyCause;
use crate::id::EntityId;
use crate::relation::{Cascade, RelTarget, Relation, RelationError};
use crate::snapshot::LoadError;

pub(super) fn despawn_relation<R: Relation>(world: &mut World, id: EntityId) {
    // As a source: detach from its current target's reverse list.
    if let Some(t) = world.target_of::<R>(id) {
        world.remove_source::<R>(t, id);
    }
    // As a target: apply the cascade to its sources.
    // The cascade mutates the same reverse index, so take ownership at this
    // mutation boundary rather than making every read-only caller clone.
    let sources = world.sources_of::<R>(id).to_vec();
    if sources.is_empty() {
        return;
    }
    match R::ON_TARGET_DESPAWN {
        Cascade::DespawnSources => {
            for s in sources {
                // Cascade-removed, not directly targeted: a `@destroy <room>` skips
                // its collateral exits; a `@purge` reacts to each Direct removal.
                world.despawn_with_cause(s, DestroyCause::Cascade);
            }
        }
        Cascade::Detach => {
            for s in sources {
                world.unrelate::<R>(s);
            }
        }
        Cascade::Reparent => {
            let mut up = world.target_of::<R>(id);
            // A path through active removals must exit or repeat within this bound.
            for _ in 0..world.destroying.len() {
                let Some(target) = up else { break };
                if !world.destroying.contains(&target) {
                    break;
                }
                up = world.target_of::<R>(target);
            }
            if up.is_some_and(|target| world.destroying.contains(&target)) {
                up = None;
            }
            for s in sources {
                match up {
                    Some(u) => world.relate::<R>(s, u).expect(
                        "reparenting onto a live ancestor outside the destroying set cannot fail",
                    ),
                    None => world.unrelate::<R>(s),
                }
            }
        }
    }
}

pub(super) fn relate_by_tag<R: Relation>(
    world: &mut World,
    source: EntityId,
    target: EntityId,
) -> Result<(), RelationError> {
    world.relate::<R>(source, target)
}

pub(super) fn unrelate_by_tag<R: Relation>(world: &mut World, source: EntityId) {
    world.unrelate::<R>(source);
}

pub(super) fn validate_relation<R: Relation>(world: &World) -> Result<(), LoadError> {
    let mut edges = HashMap::new();
    let mut q = world.ecs.query::<(&Id, &RelTarget<R>)>();
    for (id, target) in q.iter() {
        if !world.contains(target.0) {
            return Err(LoadError::DanglingRelation {
                kind: R::TARGET_TAG.to_string(),
                source: id.0,
                target: target.0,
            });
        }
        edges.insert(id.0, target.0);
    }
    drop(q);

    if !R::ACYCLIC {
        return Ok(());
    }

    // A relation has at most one outgoing edge, so a color/path traversal visits every
    // source at most once overall. `positions` identifies the exact cycle suffix.
    let mut finished = HashSet::new();
    for start in edges.keys().copied() {
        if finished.contains(&start) {
            continue;
        }
        let mut path = Vec::new();
        let mut positions = HashMap::new();
        let mut current = start;
        while edges.contains_key(&current) && !finished.contains(&current) {
            if let Some(&cycle_start) = positions.get(&current) {
                return Err(LoadError::RelationCycle {
                    kind: R::TARGET_TAG.to_string(),
                    cycle: path[cycle_start..].to_vec(),
                });
            }
            positions.insert(current, path.len());
            path.push(current);
            current = edges[&current];
        }
        finished.extend(path);
    }
    Ok(())
}

pub(super) fn rebuild_relation<R: Relation>(world: &mut World) {
    // Group sources by target, then write each list once. O(n) overall: a
    // source has exactly one RelTarget, so it appears exactly once.
    let mut by_target: HashMap<EntityId, Vec<EntityId>> = HashMap::new();
    {
        let mut q = world.ecs.query::<(&Id, &RelTarget<R>)>();
        for (id, t) in q.iter() {
            by_target.entry(t.0).or_default().push(id.0);
        }
    }
    for (target, sources) in by_target {
        world.set_sources::<R>(target, sources);
    }
}

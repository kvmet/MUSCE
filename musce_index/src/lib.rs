//! `musce_index`: a typed secondary index over one component. An [`Index<C, K>`]
//! maps each entity holding component `C` to the key `K` its key closure computes,
//! and answers "which entities key to X" without scanning the world. The index
//! never learns what a key means, so a spatial cell hash is just a key closure.
//!
//! An index is derived, in-memory state, never persisted. The app owns its indexes
//! as typed fields of a struct it stores as a [`World`] resource, builds them from
//! a full scan, and keeps them current by applying each tick's facts:
//! `Fact::ComponentChanged` (per `World::track_component`) and `Fact::Destroyed`.
//! See `docs/architecture/indexes.md`.

use std::collections::HashMap;
use std::hash::Hash;

use musce_core::{EntityId, Fact, Id, NamedComponent, World};

/// [`Index::build`] was called for a component the world has not registered, so
/// it can neither be tracked nor scanned.
#[derive(Debug, PartialEq, Eq)]
pub struct UnregisteredSource {
    pub tag: &'static str,
}

impl std::fmt::Display for UnregisteredSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "index source component {:?} is not registered in the world",
            self.tag
        )
    }
}

impl std::error::Error for UnregisteredSource {}

/// A `key -> entities` index over component `C`.
pub struct Index<C, K> {
    key: Box<dyn Fn(&C) -> K + Send + Sync>,
    forward: HashMap<K, Vec<EntityId>>,
    reverse: HashMap<EntityId, K>,
}

impl<C: NamedComponent, K: Eq + Hash + Clone> Index<C, K> {
    /// Track `C`, then scan every entity holding it. Update indexed state through
    /// `World` mutators. Writes through shared reads or aliases bypass tracking
    /// and leave the index stale.
    pub fn build(
        world: &mut World,
        key: impl Fn(&C) -> K + Send + Sync + 'static,
    ) -> Result<Self, UnregisteredSource> {
        if !world.is_component_registered::<C>() {
            return Err(UnregisteredSource { tag: C::TAG });
        }
        world.track_component::<C>();
        let mut index = Index {
            key: Box::new(key),
            forward: HashMap::new(),
            reverse: HashMap::new(),
        };
        for (id, component) in world.query::<(&Id, &C)>().iter() {
            let key = (index.key)(component);
            index.insert(id.0, key);
        }
        Ok(index)
    }

    /// Apply a tick's fact batch: reread `C` for each `ComponentChanged` whose tag is
    /// `C::TAG`, and evict on each `Destroyed`. Order within a batch is irrelevant,
    /// because a reread reconciles against the live world and eviction against the
    /// reverse map.
    pub fn apply(&mut self, world: &World, facts: &[Fact]) {
        for fact in facts {
            match fact {
                Fact::ComponentChanged { entity, tag } if *tag == C::TAG => {
                    self.place(world, *entity)
                }
                Fact::Destroyed { entity, .. } => self.evict(*entity),
                _ => {}
            }
        }
    }

    /// The entities keyed to `key`, in arbitrary order; empty if none. Range or
    /// neighborhood queries union the `get`s of the keys the region covers.
    pub fn get(&self, key: &K) -> &[EntityId] {
        self.forward.get(key).map(Vec::as_slice).unwrap_or(&[])
    }

    /// Reread one entity's key and move it between buckets if the key changed. A
    /// missing component (removed, or the entity despawned) drops the entity.
    /// Idempotent, so a duplicate trigger is harmless.
    fn place(&mut self, world: &World, entity: EntityId) {
        let new = world.get::<C>(entity).map(|c| (self.key)(&c));
        if self.reverse.get(&entity) == new.as_ref() {
            return;
        }
        self.evict(entity);
        if let Some(key) = new {
            self.insert(entity, key);
        }
    }

    fn insert(&mut self, entity: EntityId, key: K) {
        self.forward.entry(key.clone()).or_default().push(entity);
        self.reverse.insert(entity, key);
    }

    /// Drop an entity with no reread, recovering its key from the reverse map. A
    /// despawn emits only `Destroyed`, so this is the sole signal for a gone entity.
    fn evict(&mut self, entity: EntityId) {
        let Some(key) = self.reverse.remove(&entity) else {
            return;
        };
        if let Some(bucket) = self.forward.get_mut(&key) {
            bucket.retain(|e| *e != entity);
            if bucket.is_empty() {
                self.forward.remove(&key);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use musce_core::DestroyCause;
    use musce_core::EntityBuilder;
    use serde::{Deserialize, Serialize};

    #[derive(Debug, Clone, Copy, Serialize, Deserialize)]
    struct Cell(i64);

    impl NamedComponent for Cell {
        const TAG: &'static str = "cell";
    }

    #[derive(Debug, Clone, Copy, Serialize, Deserialize)]
    struct Level(i64);

    impl NamedComponent for Level {
        const TAG: &'static str = "level";
    }

    fn test_world() -> World {
        let mut world = World::new();
        world.register_component::<Cell>();
        world.register_component::<Level>();
        world
    }

    fn spawn_cell(world: &mut World, c: i64) -> EntityId {
        let mut b = EntityBuilder::new();
        b.add(Cell(c));
        world.spawn(b).unwrap()
    }

    fn changed(entity: EntityId, tag: &'static str) -> Fact {
        Fact::ComponentChanged { entity, tag }
    }

    fn destroyed(entity: EntityId) -> Fact {
        Fact::Destroyed {
            entity,
            last_locus: None,
            name: None,
            cause: DestroyCause::Direct,
        }
    }

    fn cell_index(world: &mut World) -> Index<Cell, i64> {
        Index::build(world, |c: &Cell| c.0).unwrap()
    }

    fn sorted(entities: &[EntityId]) -> Vec<EntityId> {
        let mut out = entities.to_vec();
        out.sort_by_key(|e| e.0);
        out
    }

    #[test]
    fn build_indexes_existing_entities() {
        let mut world = test_world();
        let a = spawn_cell(&mut world, 1);
        let b = spawn_cell(&mut world, 1);
        let c = spawn_cell(&mut world, 2);

        let idx = cell_index(&mut world);

        assert_eq!(sorted(idx.get(&1)), [a, b]);
        assert_eq!(idx.get(&2), &[c]);
        assert!(idx.get(&3).is_empty());
    }

    #[test]
    fn build_rejects_an_unregistered_source_by_tag() {
        let mut world = World::new();
        assert_eq!(
            Index::build(&mut world, |c: &Cell| c.0).err(),
            Some(UnregisteredSource { tag: Cell::TAG })
        );
    }

    #[test]
    fn build_tracks_later_mutator_writes() {
        let mut world = test_world();
        let entity = spawn_cell(&mut world, 1);
        let mut idx = cell_index(&mut world);
        let _ = world.take_facts();

        world.insert(entity, Cell(2)).unwrap();
        let facts = world.take_facts();
        assert!(matches!(
            facts.as_slice(),
            [Fact::ComponentChanged { entity: changed, tag: "cell" }] if *changed == entity
        ));
        idx.apply(&world, &facts);
        assert_eq!(idx.get(&2), &[entity]);
    }

    #[test]
    fn a_runtime_spawn_appears_after_apply() {
        let mut world = test_world();
        let mut idx = cell_index(&mut world);

        let entity = spawn_cell(&mut world, 4);
        let facts = world.take_facts();
        idx.apply(&world, &facts);

        assert_eq!(idx.get(&4), &[entity]);
    }

    #[test]
    fn changed_moves_between_buckets() {
        let mut world = test_world();
        let a = spawn_cell(&mut world, 1);
        let mut idx = cell_index(&mut world);

        world.insert(a, Cell(2)).unwrap();
        idx.apply(&world, &[changed(a, "cell")]);

        assert!(idx.get(&1).is_empty());
        assert_eq!(idx.get(&2), &[a]);
    }

    #[test]
    fn duplicate_triggers_are_idempotent() {
        let mut world = test_world();
        let a = spawn_cell(&mut world, 1);
        let mut idx = cell_index(&mut world);

        world.insert(a, Cell(2)).unwrap();
        idx.apply(&world, &[changed(a, "cell"), changed(a, "cell")]);

        assert_eq!(idx.get(&2), &[a]);
        assert!(idx.get(&1).is_empty());
    }

    #[test]
    fn removed_component_drops_entity() {
        let mut world = test_world();
        let a = spawn_cell(&mut world, 1);
        let mut idx = cell_index(&mut world);

        world.remove::<Cell>(a).unwrap();
        idx.apply(&world, &[changed(a, "cell")]);

        assert!(idx.get(&1).is_empty());
    }

    #[test]
    fn destroyed_evicts_from_index() {
        let mut world = test_world();
        let a = spawn_cell(&mut world, 1);
        let mut idx = cell_index(&mut world);

        idx.apply(&world, &[destroyed(a)]);

        assert!(idx.get(&1).is_empty());
    }

    #[test]
    fn change_then_destroy_same_batch_converges() {
        let mut world = test_world();
        let a = spawn_cell(&mut world, 1);
        let mut idx = cell_index(&mut world);

        world.despawn(a);
        idx.apply(&world, &[changed(a, "cell"), destroyed(a)]);

        assert!(idx.get(&1).is_empty());
        assert!(idx.reverse.is_empty());
    }

    #[test]
    fn destroy_then_change_same_batch_converges() {
        let mut world = test_world();
        let a = spawn_cell(&mut world, 1);
        let mut idx = cell_index(&mut world);

        world.despawn(a);
        idx.apply(&world, &[destroyed(a), changed(a, "cell")]);

        assert!(idx.get(&1).is_empty());
        assert!(idx.reverse.is_empty());
    }

    #[test]
    fn two_indexes_over_one_component_stay_independent() {
        let mut world = test_world();
        let a = spawn_cell(&mut world, 1);
        let mut exact = cell_index(&mut world);
        let mut band = Index::build(&mut world, |c: &Cell| c.0 / 10).unwrap();

        world.insert(a, Cell(25)).unwrap();
        let facts = world.take_facts();
        exact.apply(&world, &facts);
        band.apply(&world, &facts);

        assert_eq!(exact.get(&25), &[a]);
        assert!(exact.get(&2).is_empty());
        assert_eq!(band.get(&2), &[a]);
        assert!(band.get(&25).is_empty());
    }

    #[test]
    fn indexes_over_distinct_components_do_not_cross_react() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicUsize, Ordering};

        let mut world = test_world();
        let mut b = EntityBuilder::new();
        b.add(Cell(1));
        b.add(Level(7));
        let a = world.spawn(b).unwrap();
        let mut cells = cell_index(&mut world);
        let calls = Arc::new(AtomicUsize::new(0));
        let level_calls = Arc::clone(&calls);
        let mut levels = Index::build(&mut world, move |l: &Level| {
            level_calls.fetch_add(1, Ordering::Relaxed);
            l.0
        })
        .unwrap();
        calls.store(0, Ordering::Relaxed);

        world.insert(a, Cell(9)).unwrap();
        let facts = world.take_facts();
        cells.apply(&world, &facts);
        levels.apply(&world, &facts);

        assert_eq!(cells.get(&9), &[a]);
        assert_eq!(levels.get(&7), &[a]);
        assert_eq!(calls.load(Ordering::Relaxed), 0);

        assert!(world.modify::<Level>(a, |level| level.0 = 8).unwrap());
        let facts = world.take_facts();
        levels.apply(&world, &facts);
        assert_eq!(calls.load(Ordering::Relaxed), 1);
        assert!(levels.get(&7).is_empty());
        assert_eq!(levels.get(&8), &[a]);
    }

    #[test]
    fn a_key_closure_can_capture_configuration() {
        let mut world = test_world();
        let a = spawn_cell(&mut world, 25);
        let size = 10;
        let idx = Index::build(&mut world, move |c: &Cell| c.0.div_euclid(size)).unwrap();

        assert_eq!(idx.get(&2), &[a]);
    }
}

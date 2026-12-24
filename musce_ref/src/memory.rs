//! What a creature remembers seeing, and the knowledge rung built from it. A
//! creature records where it sees each shiny thing, the only things the
//! reference drives look for, and forgets a sighting when it
//! looks into that place and the entity is gone. It still knows the entity
//! exists, but no memory places it. It also orders the rooms it has searched,
//! so a creature that has lost track of what it wants can look in the room it
//! searched longest ago. See `docs/architecture/agency/movement.md`.

use musce::action::SystemCtx;
use musce::action::schema::RelationId;
use musce::action::state::{Belief, Reading, Slot};
use musce::agency::plan::Rung;
use musce::world::{Containment, EntityId, Id, NamedComponent, Relation, World};
use serde::{Deserialize, Serialize};

use crate::agency::{known, map, rooms, watched};
use crate::hoard::Nest;
use crate::kinds::Shiny;

/// That `entity` was directly inside `place` when the creature last saw it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sighting {
    pub entity: EntityId,
    pub place: EntityId,
}

/// What a creature remembers seeing. Its presence opts a creature into
/// [`remember`] and adds a memory rung to its planning. Persisted, so a
/// creature keeps its memory across a reboot.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Memory {
    pub sightings: Vec<Sighting>,
    /// The rooms the creature has entered or found no way to, least recent
    /// first.
    pub searched: Vec<EntityId>,
}

impl Memory {
    /// Make `room` the most recently searched.
    fn search(&mut self, room: EntityId) {
        self.searched.retain(|&searched| searched != room);
        self.searched.push(room);
    }
}

impl NamedComponent for Memory {
    const TAG: &'static str = "memory";
}

/// Register [`Memory`] so it persists and reloads. Called from the game's
/// `register` hook before load.
pub fn register(world: &mut World) {
    world.register_component::<Memory>();
}

/// Each creature with a [`Memory`] looks around. Runs every tick before
/// pursuit, because a refused turn replans on the next tick from memory.
pub fn remember(ctx: &mut SystemCtx) {
    let creatures: Vec<EntityId> = ctx
        .world
        .query::<(&Id, &Memory)>()
        .iter()
        .map(|(id, _)| id.0)
        .collect();
    for creature in creatures {
        look(ctx.world, creature);
    }
}

/// Update `creature`'s memory from what it perceives now. It records where it
/// sees each shiny thing, forgets one missing from a place it sees into, and
/// drops a sighting whose entity or place is dead or whose entity lost its
/// shine. A room it has just entered
/// becomes the most recently searched. Writes only on a change, so an
/// unchanged memory does not dirty the next save.
pub(crate) fn look(world: &mut World, creature: EntityId) {
    let Some(before) = world
        .get::<Memory>(creature)
        .map(|memory| Memory::clone(&memory))
    else {
        return;
    };
    let seen = known(world, creature);
    let watched = watched(world, creature);
    let mut after = before.clone();
    after.sightings.retain(|sighting| {
        worth_remembering(world, sighting.entity)
            && world.contains(sighting.place)
            && !seen.contains(&sighting.entity)
            && !watched.contains(&sighting.place)
    });
    after.sightings.extend(seen.iter().filter_map(|&entity| {
        if !worth_remembering(world, entity) {
            return None;
        }
        let place = world.target_of::<Containment>(entity)?;
        Some(Sighting { entity, place })
    }));
    if let Some(room) = world.enclosing_locus(creature)
        && after.searched.last() != Some(&room)
    {
        after.search(room);
    }
    if after != before {
        world
            .insert(creature, after)
            .expect("a read Memory belongs to a live creature");
    }
}

/// Whether `entity` is a live shiny thing. Remembering only these keeps a
/// passing creature from rewriting the memory and dirtying the next save.
fn worth_remembering(world: &World, entity: EntityId) -> bool {
    world.has::<Shiny>(entity)
}

/// Make `room` the one `creature` searched most recently, as when it finds no
/// way there.
pub(crate) fn give_up(world: &mut World, creature: EntityId, room: EntityId) {
    let Some(mut memory) = world
        .get::<Memory>(creature)
        .map(|memory| Memory::clone(&memory))
    else {
        return;
    };
    memory.search(room);
    world
        .insert(creature, memory)
        .expect("a read Memory belongs to a live creature");
}

/// The room other than its own that `creature` searched longest ago: one it
/// never searched first, then the earliest in [`Memory::searched`]. Ties go to
/// the lowest id. `None` for a creature with no [`Memory`] or no other room.
pub fn least_searched(world: &World, creature: EntityId) -> Option<EntityId> {
    let memory = world.get::<Memory>(creature)?;
    let here = world.enclosing_locus(creature);
    let rank = |room: &EntityId| memory.searched.iter().position(|searched| searched == room);
    rooms(world)
        .into_iter()
        .filter(|&room| Some(room) != here)
        .min_by_key(|room| (rank(room), *room))
}

/// The rung `creature` plans from memory: the map, its nest, each remembered
/// entity and its place, and a belief that each entity is where it was last
/// seen. `None` for a creature with no [`Memory`].
pub fn remembered(world: &World, creature: EntityId) -> Option<Rung> {
    let memory = world.get::<Memory>(creature)?;
    let contained = RelationId::new(Containment::TARGET_TAG).expect("static relation id");
    let mut known = map(world);
    known.extend(world.target_of::<Nest>(creature));
    let mut beliefs = Vec::new();
    for sighting in &memory.sightings {
        known.extend([sighting.entity, sighting.place]);
        beliefs.push(Belief::Slot(
            Slot::Relation(sighting.entity, contained.clone()),
            Reading::Target(Some(sighting.place)),
        ));
    }
    Some(Rung { known, beliefs })
}

#[cfg(test)]
mod tests {
    use musce::world::{EntityBuilder, Json};

    use super::*;

    fn tagged(world: &mut World, tags: &[&str]) -> EntityId {
        let entity = world.spawn(EntityBuilder::new()).unwrap();
        for tag in tags {
            world.set_component(entity, tag, Json::Null).unwrap();
        }
        entity
    }

    /// A magpie with an empty memory and a bead, both in the loft, and two
    /// more rooms.
    struct Scene {
        world: World,
        magpie: EntityId,
        bead: EntityId,
        rooms: [EntityId; 3],
    }

    fn scene() -> Scene {
        let mut world = World::new();
        (crate::app().register)(&mut world);
        let rooms = [(); 3].map(|()| tagged(&mut world, &["locus"]));
        let magpie = tagged(&mut world, &["creature"]);
        world.insert(magpie, Memory::default()).unwrap();
        world.move_entity(magpie, rooms[0]).unwrap();
        let bead = tagged(&mut world, &["item", "shiny"]);
        world.move_entity(bead, rooms[0]).unwrap();
        Scene {
            world,
            magpie,
            bead,
            rooms,
        }
    }

    fn sightings(scene: &Scene) -> Vec<Sighting> {
        scene
            .world
            .get::<Memory>(scene.magpie)
            .unwrap()
            .sightings
            .clone()
    }

    /// The magpie remembers the bead in the loft while it cannot see the
    /// loft, and forgets it when it looks there and the bead is gone.
    #[test]
    fn a_creature_forgets_an_entity_missing_where_it_looks() {
        let mut scene = scene();
        let [loft, roost, den] = scene.rooms;
        let seen_in_loft = Sighting {
            entity: scene.bead,
            place: loft,
        };
        look(&mut scene.world, scene.magpie);
        assert_eq!(sightings(&scene), [seen_in_loft]);

        scene.world.move_entity(scene.magpie, den).unwrap();
        scene.world.move_entity(scene.bead, roost).unwrap();
        look(&mut scene.world, scene.magpie);
        assert_eq!(sightings(&scene), [seen_in_loft]);

        scene.world.move_entity(scene.magpie, loft).unwrap();
        look(&mut scene.world, scene.magpie);
        assert_eq!(sightings(&scene), []);
    }

    /// A mouse walking into the loft is not shiny, so the magpie does not
    /// remember it, and its memory stays out of the next save.
    #[test]
    fn a_creature_passing_by_leaves_the_memory_unwritten() {
        let mut scene = scene();
        look(&mut scene.world, scene.magpie);
        scene.world.snapshot();

        let mouse = tagged(&mut scene.world, &["creature"]);
        scene.world.move_entity(mouse, scene.rooms[0]).unwrap();
        look(&mut scene.world, scene.magpie);
        let saved = scene.world.snapshot();
        assert!(saved.entities.iter().all(|blob| blob.id != scene.magpie));
        assert_eq!(
            sightings(&scene),
            [Sighting {
                entity: scene.bead,
                place: scene.rooms[0],
            }]
        );
    }

    /// Seeing the bead in another room replaces the old sighting.
    #[test]
    fn a_creature_moves_a_sighting_where_it_sees_the_entity() {
        let mut scene = scene();
        let den = scene.rooms[2];
        look(&mut scene.world, scene.magpie);
        scene.world.move_entity(scene.magpie, den).unwrap();
        scene.world.move_entity(scene.bead, den).unwrap();
        look(&mut scene.world, scene.magpie);
        assert_eq!(
            sightings(&scene),
            [Sighting {
                entity: scene.bead,
                place: den,
            }]
        );
    }

    /// Entering a room makes it the most recently searched.
    #[test]
    fn entering_a_room_makes_it_the_most_recently_searched() {
        let mut scene = scene();
        let [loft, _, den] = scene.rooms;
        look(&mut scene.world, scene.magpie);
        scene.world.move_entity(scene.magpie, den).unwrap();
        look(&mut scene.world, scene.magpie);
        scene.world.move_entity(scene.magpie, loft).unwrap();
        look(&mut scene.world, scene.magpie);
        let searched = scene
            .world
            .get::<Memory>(scene.magpie)
            .unwrap()
            .searched
            .clone();
        assert_eq!(searched, [den, loft]);
    }

    /// A room never searched comes first, then the one searched longest ago;
    /// giving a room up puts it last.
    #[test]
    fn the_least_searched_room_is_unsearched_then_oldest() {
        let mut scene = scene();
        let [loft, roost, den] = scene.rooms;
        look(&mut scene.world, scene.magpie);
        assert_eq!(least_searched(&scene.world, scene.magpie), Some(roost));
        for room in [roost, den] {
            scene.world.move_entity(scene.magpie, room).unwrap();
            look(&mut scene.world, scene.magpie);
        }
        assert_eq!(least_searched(&scene.world, scene.magpie), Some(loft));
        give_up(&mut scene.world, scene.magpie, loft);
        assert_eq!(least_searched(&scene.world, scene.magpie), Some(roost));
    }

    /// A sighting of a destroyed entity is dropped, even from a place the
    /// magpie cannot see into.
    #[test]
    fn a_creature_forgets_a_destroyed_entity() {
        let mut scene = scene();
        look(&mut scene.world, scene.magpie);
        scene
            .world
            .move_entity(scene.magpie, scene.rooms[2])
            .unwrap();
        scene.world.despawn(scene.bead);
        look(&mut scene.world, scene.magpie);
        assert_eq!(sightings(&scene), []);
    }

    /// The memory rung believes the bead is where the magpie last saw it,
    /// not where it is.
    #[test]
    fn the_memory_rung_believes_the_last_sighting() {
        let mut scene = scene();
        let [loft, roost, den] = scene.rooms;
        look(&mut scene.world, scene.magpie);
        scene.world.move_entity(scene.magpie, den).unwrap();
        scene.world.move_entity(scene.bead, roost).unwrap();
        let rung = remembered(&scene.world, scene.magpie).unwrap();
        assert!(rung.known.contains(&scene.bead));
        let [Belief::Slot(slot, reading)] = rung.beliefs.as_slice() else {
            panic!("expected one remembered slot");
        };
        assert_eq!(
            slot,
            &Slot::Relation(
                scene.bead,
                RelationId::new(Containment::TARGET_TAG).unwrap()
            )
        );
        assert_eq!(*reading, Reading::Target(Some(loft)));
    }

    #[test]
    fn memory_survives_a_reload() {
        let mut scene = scene();
        look(&mut scene.world, scene.magpie);
        let snap = scene.world.snapshot();
        let mut reloaded = World::new();
        (crate::app().register)(&mut reloaded);
        reloaded.load(&snap.entities, snap.next_id).unwrap();
        assert_eq!(
            reloaded.get::<Memory>(scene.magpie).unwrap().sightings,
            sightings(&scene)
        );
    }
}

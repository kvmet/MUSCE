//! Reference-game perception policy and planning limits.

use musce::action::schema::{Condition, Formula, OptionalEntity, Term};
use musce::action::{SystemCtx, Verdict};
use musce::agency::Manager;
use musce::agency::manager::Config;
use musce::agency::plan::{KnowledgePolicy, Rung, Unit};
use musce::world::{Controls, EntityId, Id, Locus, World};

use crate::hoard::Nest;
use crate::kinds::Exit;
use crate::perception::Sight;

/// Two levels allow a take followed by a put or an eat, with a walk before each.
pub const HORIZON: usize = 2;

/// The meter units one planning run may spend. A planning run over the
/// reference vocabulary spends about 950 units at 5 items and 5,700 at 40; a
/// unit costs about 100 ns in a release build.
pub const BUDGET: u64 = 100_000;

/// Planning spends about 20 ms of each 100 ms tick, and a route goes stale
/// after 30 s.
pub const CONFIG: Config = Config {
    budget: 200_000,
    cutoff: BUDGET,
    horizon: HORIZON,
    stale_after: 300,
};

/// The actor's enclosing locus and the entities directly in it. The locus
/// witnesses every `same_locus` guard. The app decides this knowledge scope;
/// the generic planner never broadens it.
pub fn known_here(world: &World, actor: EntityId) -> Vec<EntityId> {
    let sight = Sight::new(world, actor);
    match sight.room() {
        Some(locus) => std::iter::once(locus)
            .chain(world.contents(locus).iter().copied())
            .filter(|&entity| entity != actor && sight.visible(entity))
            .collect(),
        None => Vec::new(),
    }
}

/// The places whose direct contents a creature sees: its room, itself, and
/// the nest it owns, because those are its own state. A creature is not
/// assumed to see into every container it carries.
pub fn watched(world: &World, actor: EntityId) -> Vec<EntityId> {
    watched_places(world, actor, &Sight::new(world, actor))
}

fn watched_places(world: &World, actor: EntityId, sight: &Sight<'_>) -> Vec<EntityId> {
    let inventory = (actor == sight.root() || !world.has::<Locus>(actor)).then_some(actor);
    // Nest ownership extends range, but never opens a nested locus.
    let nest = world.target_of::<Nest>(actor).filter(|&nest| {
        if world.has::<Locus>(nest) || !sight.visible_in_place(nest) {
            return false;
        }
        world
            .enclosing_locus(nest)
            .is_none_or(|room| room == sight.root() || world.enclosing_locus(room).is_none())
    });
    sight
        .room()
        .into_iter()
        .chain(inventory)
        .chain(nest)
        .collect()
}

/// What a creature can perceive for planning: its room and the direct
/// contents of each [`watched`] place.
pub fn known(world: &World, actor: EntityId) -> Vec<EntityId> {
    let sight = Sight::new(world, actor);
    let mut known: Vec<EntityId> = sight.room().into_iter().collect();
    for place in watched_places(world, actor, &sight) {
        known.extend(
            world
                .contents(place)
                .iter()
                .filter(|&&entity| entity != actor && sight.visible_in_place(entity)),
        );
    }
    known
}

/// Every room.
pub fn rooms(world: &World) -> Vec<EntityId> {
    world
        .query::<(&Id, &Locus)>()
        .iter()
        .map(|(id, _)| id.0)
        .collect()
}

/// Every room and exit. Every creature knows the whole map, which holds
/// while the world is a few rooms.
pub fn map(world: &World) -> Vec<EntityId> {
    let mut map = rooms(world);
    map.extend(world.query::<(&Id, &Exit)>().iter().map(|(id, _)| id.0));
    map
}

/// The map and what each room holds directly: a rung for a creature that
/// keeps no memory.
pub fn contents(world: &World) -> Rung {
    let mut known = map(world);
    for room in rooms(world) {
        known.extend_from_slice(world.contents(room));
    }
    Rung {
        known,
        beliefs: Vec::new(),
    }
}

/// A creature's knowledge: what it perceives ([`known`]), then its
/// [memory](crate::memory::remembered) if it keeps one, else what every room
/// holds ([`contents`]). A creature with a memory finds what it has not seen
/// only by going to look.
pub struct Perception;

impl KnowledgePolicy for Perception {
    fn here(&self, world: &World, actor: EntityId) -> Vec<EntityId> {
        known(world, actor)
    }

    fn rungs(&self, world: &World, actor: EntityId) -> Vec<Rung> {
        vec![crate::memory::remembered(world, actor).unwrap_or_else(|| contents(world))]
    }
}

/// Insert the planning manager. Called from the game's `register` hook, so the
/// manager exists before the first tick.
pub fn register(world: &mut World) {
    world.insert_resource(Manager::new(CONFIG));
}

/// The actor is in `room`.
pub(crate) fn in_room(room: EntityId) -> Formula {
    Formula::all(vec![Condition::LocusOf {
        entity: Term::Actor,
        locus: OptionalEntity::Is(Term::Constant(room.into())),
    }])
}

/// End the trips home that are over, run each pursuit one turn, and run the
/// queued replans. A controller halts a creature's own pursuit mid-route, as it
/// halts a wanderer, and leaves the pursuit a player started.
pub fn pursue(ctx: &mut SystemCtx) {
    crate::home::end_trips(ctx);
    Manager::scoped(ctx.world, |manager, world| {
        let players: Vec<EntityId> = manager.principals().map(|(actor, _)| actor).collect();
        manager.retain(|actor| {
            players.contains(&actor) || world.target_of::<Controls>(actor).is_none()
        });
    });
    Manager::run(ctx, &Verdict::guest(), &Unit, &Perception);
}

/// Run [`remember`](crate::memory::remember) then [`pursue`] at each of
/// `ticks` ticks from `from`, as the app orders them, returning the output.
#[cfg(test)]
pub(crate) fn pursue_for(
    world: &mut World,
    affordances: &musce::action::AffordanceRegistry,
    from: u64,
    ticks: u64,
) -> musce::action::EventBatch {
    let mut out = musce::action::EventBatch::default();
    for tick in from..from + ticks {
        let mut ctx = SystemCtx::new(
            world,
            affordances,
            tick,
            std::time::SystemTime::UNIX_EPOCH,
            &[],
            &mut out,
        );
        crate::memory::remember(&mut ctx);
        pursue(&mut ctx);
    }
    out
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use musce::action::PerformOutcome;
    use musce::action::schema::{
        ComponentId, Condition, Formula, Local, LocalId, OptionalEntity, RelationId, Term,
        ValueSort,
    };
    use musce::agency::plan::Knowledge;
    use musce::agency::{Driver, Next, Progress};
    use musce::world::{Containment, EntityBuilder, Json, Relation};

    use super::*;
    use crate::memory::{Memory, Sighting, look, remembered};

    fn tagged(world: &mut World, tags: &[&str]) -> EntityId {
        let entity = world.spawn(EntityBuilder::new()).unwrap();
        for tag in tags {
            world.set_component(entity, tag, Json::Null).unwrap();
        }
        entity
    }

    /// A magpie in a loft, with two-way exits to a roost that holds its nest
    /// and to a den that holds a shiny bead.
    struct Scene {
        world: World,
        magpie: EntityId,
        nest: EntityId,
        bead: EntityId,
        map: Vec<EntityId>,
    }

    fn scene() -> Scene {
        let mut world = World::new();
        (crate::app().register)(&mut world);
        let [loft, roost, den] = [(); 3].map(|()| tagged(&mut world, &["locus"]));
        let mut map = vec![loft, roost, den];
        for (from, to) in [(loft, roost), (roost, loft), (loft, den), (den, loft)] {
            let exit = tagged(&mut world, &["exit"]);
            world.relate_tag(exit, from, "leads_from").unwrap();
            world.relate_tag(exit, to, "leads_to").unwrap();
            map.push(exit);
        }
        let magpie = tagged(&mut world, &["creature"]);
        world.move_entity(magpie, loft).unwrap();
        let nest = tagged(&mut world, &["container"]);
        world.move_entity(nest, roost).unwrap();
        world.relate::<Nest>(magpie, nest).unwrap();
        let bead = tagged(&mut world, &["item", "shiny"]);
        world.move_entity(bead, den).unwrap();
        Scene {
            world,
            magpie,
            nest,
            bead,
            map,
        }
    }

    /// Some shiny thing in `nest`.
    fn stowed(nest: EntityId) -> Formula {
        let x = LocalId::new("x").unwrap();
        Formula::new(
            vec![Local::new(x.clone(), ValueSort::Entity)],
            vec![
                Condition::RelationTarget {
                    source: Term::Local(x.clone()),
                    relation: RelationId::new(Containment::TARGET_TAG).unwrap(),
                    target: OptionalEntity::Is(Term::Constant(nest.into())),
                },
                Condition::ComponentPresent {
                    entity: Term::Local(x),
                    component: ComponentId::new("shiny").unwrap(),
                    present: true,
                },
            ],
        )
    }

    /// Give the magpie a memory of its nest and of the bead, both in the
    /// roost. The bead is in the den, so the bead's sighting is wrong.
    fn misremember(scene: &mut Scene) {
        let roost = scene.map[1];
        let sightings = [scene.nest, scene.bead].map(|entity| Sighting {
            entity,
            place: roost,
        });
        scene
            .world
            .insert(
                scene.magpie,
                Memory {
                    sightings: sightings.to_vec(),
                    searched: Vec::new(),
                },
            )
            .unwrap();
    }

    /// Run the magpie's pursuit of a stowed bead to its end, looking around
    /// before each turn and planning from `rungs`: the progress, the
    /// blocked takes, and the rooms it entered.
    fn pursue_from(
        scene: &mut Scene,
        rungs: impl Fn(&World, EntityId) -> Vec<Rung>,
    ) -> (Progress, usize, Vec<EntityId>) {
        let app = crate::app();
        let registry = (app.affordances)(&scene.world, &app.caps).unwrap();
        let verdict = Verdict::guest();
        let mut driver = Driver::new(scene.magpie, stowed(scene.nest), HORIZON, BUDGET);
        let (mut entered, mut blocked) = (Vec::new(), 0);
        loop {
            look(&mut scene.world, scene.magpie);
            let knowledge = Knowledge {
                here: known(&scene.world, scene.magpie),
                rungs: rungs(&scene.world, scene.magpie),
            };
            let action = match driver.next(&registry, &verdict, &Unit, &knowledge, &scene.world) {
                Next::Action(action) => action,
                Next::Complete(progress) => return (progress, blocked, entered),
                Next::Blocked(_) => {
                    blocked += 1;
                    continue;
                }
                Next::Stale(_) | Next::Excluded(_) => continue,
            };
            let before = scene.world.enclosing_locus(scene.magpie);
            let mut out = musce::action::EventBatch::default();
            let result = SystemCtx::new(
                &mut scene.world,
                &registry,
                0,
                SystemTime::UNIX_EPOCH,
                &[],
                &mut out,
            )
            .perform(&verdict, &action);
            assert!(matches!(result, Ok(PerformOutcome::Committed(_))));
            driver.record(&registry, &scene.world, &result);
            let after = scene.world.enclosing_locus(scene.magpie);
            if after != before {
                entered.extend(after);
            }
        }
    }

    /// The memory rung plans from the wrong belief: fly to the roost and take
    /// the bead there. The take is blocked, the magpie forgets where the bead
    /// is, and the replan climbs to the rung that knows every room's contents.
    #[test]
    fn a_wrong_memory_costs_one_blocked_take_then_the_plan_climbs() {
        let mut scene = scene();
        misremember(&mut scene);
        let (progress, blocked, entered) = pursue_from(&mut scene, |world, actor| {
            remembered(world, actor)
                .into_iter()
                .chain([contents(world)])
                .collect()
        });
        let [loft, roost, den] = [scene.map[0], scene.map[1], scene.map[2]];
        assert_eq!(progress, Progress::Achieved);
        assert_eq!(blocked, 1);
        assert_eq!(entered, [roost, loft, den, loft, roost]);
        assert_eq!(
            scene.world.target_of::<Containment>(scene.bead),
            Some(scene.nest)
        );
    }

    /// A creature that keeps a memory plans from it alone, so it does not know
    /// what a room it never saw holds.
    #[test]
    fn a_creature_with_a_memory_plans_from_it_alone() {
        let mut scene = scene();
        misremember(&mut scene);
        let slots = |rung: Rung| {
            let beliefs = rung
                .beliefs
                .into_iter()
                .map(|belief| match belief {
                    musce::action::state::Belief::Slot(slot, reading) => (slot, reading),
                    _ => panic!("expected a remembered slot"),
                })
                .collect::<Vec<_>>();
            (rung.known, beliefs)
        };
        let actual: Vec<_> = Perception
            .rungs(&scene.world, scene.magpie)
            .into_iter()
            .map(slots)
            .collect();
        assert_eq!(
            actual,
            [slots(remembered(&scene.world, scene.magpie).unwrap())]
        );
    }

    /// With no wider rung, the forgotten bead cannot be located, so the
    /// pursuit ends in the roost after one blocked take.
    #[test]
    fn a_forgotten_item_with_no_wider_rung_abandons_the_pursuit() {
        let mut scene = scene();
        misremember(&mut scene);
        let (progress, blocked, entered) = pursue_from(&mut scene, |world, actor| {
            remembered(world, actor).into_iter().collect()
        });
        assert_eq!(progress, Progress::Abandoned);
        assert_eq!(blocked, 1);
        assert_eq!(entered, [scene.map[1]]);
    }
}

//! Reference-game perception policy and planning limits.

use musce::action::{SystemCtx, Verdict};
use musce::agency::Manager;
use musce::agency::manager::Config;
use musce::agency::plan::{KnowledgePolicy, Rung, Unit};
use musce::world::{Controls, EntityId, Id, Locus, World};

use crate::hoard::Nest;
use crate::kinds::Exit;

/// The most actions one replan searches: a take, then a put or an eat.
pub const HORIZON: usize = 2;

/// The meter units one replan may spend. A replan over the reference
/// vocabulary spends about 950 units at 5 items and 5,700 at 40; a unit
/// costs about 100 ns in a release build.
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
    match world.enclosing_locus(actor) {
        Some(locus) => std::iter::once(locus)
            .chain(world.contents(locus).iter().copied())
            .filter(|&entity| entity != actor)
            .collect(),
        None => Vec::new(),
    }
}

/// What a creature can perceive for planning: its surroundings, what it
/// holds, and what sits in the nest it owns, because those are its own state.
/// A creature is not assumed to see into every container it carries.
pub fn known(world: &World, actor: EntityId) -> Vec<EntityId> {
    let mut known = known_here(world, actor);
    known.extend_from_slice(world.contents(actor));
    if let Some(nest) = world.target_of::<Nest>(actor) {
        known.extend_from_slice(world.contents(nest));
    }
    known
}

/// A creature's knowledge: what it perceives ([`known`]), then one rung that
/// knows every room and exit and what each room holds directly. A creature
/// knows the whole map, which holds while the world is a few rooms.
pub struct Perception;

impl KnowledgePolicy for Perception {
    fn here(&self, world: &World, actor: EntityId) -> Vec<EntityId> {
        known(world, actor)
    }

    fn rungs(&self, world: &World, _actor: EntityId) -> Vec<Rung> {
        let rooms: Vec<EntityId> = world
            .query::<(&Id, &Locus)>()
            .iter()
            .map(|(id, _)| id.0)
            .collect();
        let mut known = rooms.clone();
        known.extend(world.query::<(&Id, &Exit)>().iter().map(|(id, _)| id.0));
        for room in rooms {
            known.extend_from_slice(world.contents(room));
        }
        vec![Rung {
            known,
            beliefs: Vec::new(),
        }]
    }
}

/// Insert the planning manager. Called from the game's `register` hook, so the
/// manager exists before the first tick.
pub fn register(world: &mut World) {
    world.insert_resource(Manager::new(CONFIG));
}

/// Run each committed creature's pursuit one beat, and plan the queued
/// replans. A controller halts a creature mid-route, as it halts a wanderer.
pub fn pursue(ctx: &mut SystemCtx) {
    Manager::scoped(ctx.world, |manager, world| {
        manager.retain(|actor| world.target_of::<Controls>(actor).is_none());
    });
    Manager::run(ctx, &Verdict::guest(), &Unit, &Perception);
}

/// Run [`pursue`] at each of `ticks` ticks from `from`, returning the output.
#[cfg(test)]
pub(crate) fn pursue_for(
    world: &mut World,
    affordances: &musce::action::AffordanceRegistry,
    from: u64,
    ticks: u64,
) -> Vec<musce::action::Outbound> {
    let mut out = Vec::new();
    for tick in from..from + ticks {
        let mut ctx = SystemCtx::new(
            world,
            affordances,
            tick,
            std::time::SystemTime::UNIX_EPOCH,
            &[],
            &mut out,
        );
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
    use musce::action::state::{Reading, Slot};
    use musce::agency::plan::Knowledge;
    use musce::agency::{Driver, Next, Progress};
    use musce::world::{Containment, EntityBuilder, Relation, Value};

    use super::*;

    fn tagged(world: &mut World, tags: &[&str]) -> EntityId {
        let entity = world.spawn(EntityBuilder::new()).unwrap();
        for tag in tags {
            world.set_component(entity, tag, Value::Null).unwrap();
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

    /// The magpie's memory: the map, its nest, and the bead, which it believes
    /// is in the roost. Standing in the roost without seeing the bead, it
    /// forgets where the bead is: the bead leaves the memory rung with the
    /// belief.
    struct Memory {
        rung: Rung,
        roost: EntityId,
    }

    impl Memory {
        fn new(scene: &Scene) -> Self {
            let roost = scene.map[1];
            let mut known = scene.map.clone();
            known.extend([scene.nest, scene.bead]);
            let belief = (
                Slot::Relation(
                    scene.bead,
                    RelationId::new(Containment::TARGET_TAG).unwrap(),
                ),
                Reading::Target(Some(roost)),
            );
            Self {
                rung: Rung {
                    known,
                    beliefs: vec![belief],
                },
                roost,
            }
        }

        fn perceive(&mut self, world: &World, actor: EntityId) {
            if world.enclosing_locus(actor) != Some(self.roost) {
                return;
            }
            let seen = known(world, actor);
            let absent = |entity: &EntityId| !seen.contains(entity);
            let forgotten: Vec<EntityId> = self
                .rung
                .beliefs
                .iter()
                .map(|(slot, _)| slot.entity())
                .filter(absent)
                .collect();
            self.rung
                .beliefs
                .retain(|(slot, _)| !forgotten.contains(&slot.entity()));
            self.rung.known.retain(|entity| !forgotten.contains(entity));
        }
    }

    /// Run the magpie's pursuit of a stowed bead from `memory`, then from
    /// `wider` rungs, to its end: the progress, the refusals, and the rooms
    /// it entered.
    fn pursue_from(
        scene: &mut Scene,
        mut memory: Memory,
        wider: impl Fn(&World) -> Vec<Rung>,
    ) -> (Progress, usize, Vec<EntityId>) {
        let app = crate::app();
        let registry = (app.affordances)(&scene.world, &app.caps).unwrap();
        let verdict = Verdict::guest();
        let mut driver = Driver::new(scene.magpie, stowed(scene.nest), HORIZON, BUDGET);
        let (mut entered, mut refused) = (Vec::new(), 0);
        loop {
            memory.perceive(&scene.world, scene.magpie);
            let mut rungs = vec![memory.rung.clone()];
            rungs.extend(wider(&scene.world));
            let knowledge = Knowledge {
                here: known(&scene.world, scene.magpie),
                rungs,
            };
            let action = match driver.next(&registry, &verdict, &Unit, &knowledge, &scene.world) {
                Next::Action(action) => action,
                Next::Complete(progress) => return (progress, refused, entered),
            };
            let before = scene.world.enclosing_locus(scene.magpie);
            let mut out = Vec::new();
            let result = SystemCtx::new(
                &mut scene.world,
                &registry,
                0,
                SystemTime::UNIX_EPOCH,
                &[],
                &mut out,
            )
            .perform(&verdict, &action);
            refused += usize::from(matches!(result, Ok(PerformOutcome::Refused(_))));
            driver.record(&registry, &scene.world, &result);
            let after = scene.world.enclosing_locus(scene.magpie);
            if after != before {
                entered.extend(after);
            }
        }
    }

    /// The memory rung plans from the wrong belief: fly to the roost and take
    /// the bead there. The take is refused, the magpie forgets where the bead
    /// is, and the replan climbs to the rung that knows every room's contents.
    #[test]
    fn a_wrong_memory_costs_one_refusal_then_the_plan_climbs() {
        let mut scene = scene();
        let memory = Memory::new(&scene);
        let magpie = scene.magpie;
        let (progress, refused, entered) =
            pursue_from(&mut scene, memory, |world| Perception.rungs(world, magpie));
        let [loft, roost, den] = [scene.map[0], scene.map[1], scene.map[2]];
        assert_eq!(progress, Progress::Achieved);
        assert_eq!(refused, 1);
        assert_eq!(entered, [roost, loft, den, loft, roost]);
        assert_eq!(
            scene.world.target_of::<Containment>(scene.bead),
            Some(scene.nest)
        );
    }

    /// With no wider rung, the forgotten bead cannot be located, so the
    /// pursuit ends in the roost after one refusal.
    #[test]
    fn a_forgotten_item_with_no_wider_rung_abandons_the_pursuit() {
        let mut scene = scene();
        let memory = Memory::new(&scene);
        let (progress, refused, entered) = pursue_from(&mut scene, memory, |_| Vec::new());
        assert_eq!(progress, Progress::Abandoned);
        assert_eq!(refused, 1);
        assert_eq!(entered, [scene.map[1]]);
    }
}

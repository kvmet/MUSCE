//! Reference-game perception policy and planning limits.

use std::collections::BTreeMap;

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
/// vocabulary spends about 1,000 units at 5 items and 6,500 at 40; a unit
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

/// A creature's knowledge: what it perceives ([`known`]), then the way to
/// its nest when the nest is in another room. A creature knows every room
/// and exit, which holds while the world is a few rooms.
pub struct Perception;

impl KnowledgePolicy for Perception {
    fn here(&self, world: &World, actor: EntityId) -> Vec<EntityId> {
        known(world, actor)
    }

    /// One rung whose only room is the nest's, where the creature knows the
    /// room's contents, the nest's, and its own.
    fn rungs(&self, world: &World, actor: EntityId) -> Vec<Rung> {
        let Some(nest) = world.target_of::<Nest>(actor) else {
            return Vec::new();
        };
        let Some(home) = world.enclosing_locus(nest) else {
            return Vec::new();
        };
        if world.enclosing_locus(actor) == Some(home) {
            return Vec::new();
        }
        let mut map: Vec<EntityId> = world
            .query::<(&Id, &Locus)>()
            .iter()
            .map(|(id, _)| id.0)
            .collect();
        map.extend(world.query::<(&Id, &Exit)>().iter().map(|(id, _)| id.0));
        let mut there = vec![home];
        there.extend_from_slice(world.contents(home));
        there.extend_from_slice(world.contents(nest));
        there.extend_from_slice(world.contents(actor));
        vec![Rung {
            map,
            rooms: BTreeMap::from([(home, there)]),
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

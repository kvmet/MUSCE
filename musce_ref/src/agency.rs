//! Reference-game perception policy for planning candidates.

use musce::world::{EntityId, World};

/// The most actions one replan searches: a take, then a put or an eat.
pub const HORIZON: usize = 2;

/// The meter units one replan may spend. A replan over seven known entities
/// spends about 13,000 units; a unit costs 100 to 400 ns in a release build.
pub const BUDGET: u64 = 100_000;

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

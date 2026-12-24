//! The reference game's second autonomous agent: a hungry creature that eats. Its
//! one drive is **hunger**, relieved by consuming something edible, and it is the
//! content slice that exercises the planner's *mid-search binding*: unlike the
//! magpie's place-drives (`take`/`put`, whose goal names the thing to move), a
//! consume goal is `fed(actor)`, about the eater, so the food it must find never
//! appears in the goal at all. The planner tries `eat` with each food the
//! creature knows, and `eat`'s guard holds only after a `take` of it. See
//! `docs/architecture/agency/drives.md` and `planner.md`.
//!
//! The loop, once per scheduled tick per uncontrolled hungry creature: a
//! **metabolism** moves the pang (up while unmet, down while fed); the **drive**
//! reads the pang and, past a threshold, emits the `fed(actor)` goal; the planning
//! **manager** plans `take -> eat` and runs it a turn per tick through the same
//! `perform` a player's verb hits. There is no arbiter here: one drive has nothing to contend with (the
//! arbiter earns its keep on the magpie's two competing drives). Everything is game
//! content over `musce_agency`'s generic mechanism; the mid-search binding it leans
//! on is the one new engine-side capability.

use musce::action::SystemCtx;
use musce::action::schema::{ComponentId, Condition, Formula, Term};
use musce::agency::{Goal, Manager};
use musce::world::{Controls, EntityId, Id, NamedComponent, World};
use serde::{Deserialize, Serialize};

/// A creature that gets hungry, carrying its current pang. Its presence opts a
/// creature into the [`consume_drive`], exactly as [`Hoarder`](crate::hoard::Hoarder)
/// opts one into hoarding; the `pang` is the need-state the drive reads. Persisted,
/// so a hungry creature stays hungry across a reboot.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct Hunger {
    pub pang: u32,
}

impl NamedComponent for Hunger {
    const TAG: &'static str = "hunger";
}

/// Sated: the marker `eat` grants the eater, and the goal `fed(actor)` the consume
/// drive chains toward. A satisfied need reads this back through the metabolism, so
/// a fed creature's pang cools; the drive itself reads only its own [`Hunger`]. A
/// zero-sized marker, so it persists and reloads as plain presence.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct Fed;

impl NamedComponent for Fed {
    const TAG: &'static str = "fed";
}

/// Register the need and the sated marker so both persist and reload. Called from
/// the game's `register` hook before load.
pub fn register(world: &mut World) {
    world.register_component::<Hunger>();
    world.register_component::<Fed>();
}

/// How often, in ticks, a hungry creature's pang advances and it gets a chance to
/// eat. Sized like the seed's `PATROL_BEAT` and the magpie's `HOARD_EVERY`, so a
/// creature seeded into a room a player-session test walks through does not act
/// before that test finishes and does not starve the e2e's response-burst gap.
pub const CONSUME_EVERY: u64 = 40;

/// The pang at which the drive starts seeking food. Below it the creature is content
/// and the drive stays quiet; the metabolism climbs it there over a few scheduled
/// ticks so an idle creature visibly grows hungry before it eats.
const THRESHOLD: u32 = 3;

/// The ceiling a pang saturates at, so a creature with nothing to eat does not count
/// up forever.
const NEED_MAX: u32 = 10;

/// How far the pang moves each scheduled tick: up by [`WARM`] while hungry, down by
/// [`COOL`] once fed. Relief is gradual (the pang does not snap to zero on eating)
/// and floored at zero, below [`THRESHOLD`], so a fed creature retires from the
/// running rather than deadlocking, mirroring the magpie's needs.
const WARM: u32 = 1;
const COOL: u32 = 1;

/// The consume drive: read the creature's own pang and, past the threshold, turn it
/// into a goal to be *fed*. The goal is `fed(actor)`, a fact about the eater, not
/// about any food; the food is the planner's mid-search binding, drawn from what the
/// creature knows, not the drive's concern. Returns `None` when the creature is
/// content, which is how a met need loses the drive without the drive ever reading
/// the world.
///
/// The drive reads only the creature's own pang, never the world's contents.
/// Whether anything edible is within reach is the planner's feasibility question:
/// an unreachable goal simply abandons.
pub fn consume_drive(world: &World, eater: EntityId) -> Option<Goal> {
    let pang = world.get::<Hunger>(eater)?.pang;
    if pang < THRESHOLD {
        return None;
    }
    let predicate = Formula::all(vec![Condition::ComponentPresent {
        entity: Term::Actor,
        component: ComponentId::new(Fed::TAG).expect("static component id"),
        present: true,
    }]);
    Some(Goal {
        predicate,
        urgency: pang,
    })
}

/// Run every uncontrolled hungry creature one turn of the consume loop, on ticks
/// that are a non-zero multiple of [`CONSUME_EVERY`]. A controlled creature (someone
/// piloting it) is left alone, mirroring [`wander`](crate::systems::wander) and
/// [`hoard`](crate::hoard::hoard). The creature is keyed by its [`Hunger`] need.
pub fn consume(ctx: &mut SystemCtx) {
    // Tick 0 is boot; only act on later scheduled ticks.
    if ctx.tick == 0 || !ctx.tick.is_multiple_of(CONSUME_EVERY) {
        return;
    }

    // Collect first: pursuing a goal below mutates the same world we would otherwise
    // be iterating.
    let eaters: Vec<EntityId> = ctx
        .world
        .query::<(&Id, &Hunger)>()
        .iter()
        .map(|(id, _)| id.0)
        .collect();

    for eater in eaters {
        // A controller halts it, exactly as it halts a wanderer or a magpie.
        if ctx.world.target_of::<Controls>(eater).is_some() {
            continue;
        }

        // Metabolism moves the pang from the current world state: up while hungry,
        // down once fed, so relief is a property of the world (read here), never of
        // the drive or the driver.
        metabolize(ctx.world, eater);

        let Some(goal) = consume_drive(ctx.world, eater) else {
            Manager::scoped(ctx.world, |manager, _| manager.release(eater));
            continue;
        };
        Manager::scoped(ctx.world, |manager, _| {
            manager.pursue(eater, goal.predicate)
        });
    }
}

/// Move a creature's pang one scheduled tick: up while hungry, down once fed.
/// Satisfaction is read from the world here (the [`Fed`] marker `eat` grants); the
/// drive itself reads only the resulting [`Hunger`]. A pang at its floor or ceiling
/// is not rewritten, so a settled creature does not dirty the next save.
fn metabolize(world: &mut World, eater: EntityId) {
    if let Some(pang) = world.get::<Hunger>(eater).map(|h| h.pang) {
        let stepped = step_need(pang, world.has::<Fed>(eater));
        if stepped != pang {
            world
                .insert(eater, Hunger { pang: stepped })
                .expect("a read Hunger belongs to a live eater");
        }
    }
}

/// One tick of the pang's curve: cool toward zero while fed, warm toward the ceiling
/// while hungry.
fn step_need(level: u32, satisfied: bool) -> u32 {
    if satisfied {
        level.saturating_sub(COOL)
    } else {
        (level + WARM).min(NEED_MAX)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kinds::{Creature, Edible, Item};
    use musce::world::EntityBuilder;
    use musce::world::{Description, Locus, Name};
    use std::time::SystemTime;

    struct Fixture {
        world: World,
        mouse: EntityId,
        bread: EntityId,
    }

    /// A pantry holding a hungry field mouse and a loose crust of bread, co-located
    /// so the mouse knows the bread.
    fn fixture() -> Fixture {
        let mut world = World::new();
        crate::systems::register(&mut world);

        let room = spawn(&mut world, |b| {
            b.add(Locus);
            b.add(Description("a stone pantry".into()));
        });
        let bread = spawn(&mut world, |b| {
            b.add(Item);
            b.add(Edible);
            b.add(Name("a crust of bread".into()));
            b.add(Description("a dry crust of bread".into()));
        });
        world.move_entity(bread, room).unwrap();
        let mouse = spawn(&mut world, |b| {
            b.add(Creature);
            b.add(Hunger { pang: 0 });
            b.add(Name("a field mouse".into()));
            b.add(Description(
                "a small brown field mouse, whiskers twitching".into(),
            ));
        });
        world.move_entity(mouse, room).unwrap();

        Fixture {
            world,
            mouse,
            bread,
        }
    }

    fn spawn(w: &mut World, f: impl FnOnce(&mut EntityBuilder)) -> EntityId {
        let mut b = EntityBuilder::new();
        f(&mut b);
        w.spawn(b).unwrap()
    }

    /// Run `consume` at `tick`, then the pursuits through the cadence period it
    /// starts, returning the output.
    fn tick(world: &mut World, tick: u64) -> musce::action::EventBatch {
        let affordances =
            crate::affordances::build(world, &musce::action::CapRegistry::new()).unwrap();
        let mut out = musce::action::EventBatch::default();
        let mut ctx = SystemCtx::new(
            world,
            &affordances,
            tick,
            SystemTime::UNIX_EPOCH,
            &[],
            &mut out,
        );
        consume(&mut ctx);
        out.append(crate::agency::pursue_for(
            world,
            &affordances,
            tick,
            CONSUME_EVERY,
        ));
        out
    }

    fn pang_of(w: &World, eater: EntityId) -> u32 {
        w.get::<Hunger>(eater).map(|h| h.pang).unwrap_or(0)
    }

    /// The consume drive, live and exercising mid-search binding: an idle mouse grows
    /// hungry over scheduled ticks, then at the threshold the planner binds the
    /// unnamed food by `eat`'s guard against what the mouse knows and runs
    /// `take -> eat` through the real `perform`. The mouse ends fed, the bread ends
    /// eaten (no longer edible), and the pang is relieved as it rests fed.
    #[test]
    fn a_hungry_mouse_finds_and_eats_the_bread() {
        let mut f = fixture();
        let room = f.world.enclosing_locus(f.mouse).unwrap();
        let witness = crate::witness(&mut f.world, room);

        // One sub-threshold tick: the pang rose but the mouse has not eaten yet.
        tick(&mut f.world, CONSUME_EVERY);
        assert_eq!(pang_of(&f.world, f.mouse), 1);
        assert!(f.world.has::<Edible>(f.bread), "still uneaten");
        assert!(!f.world.has::<Fed>(f.mouse));

        // Advance to the threshold tick. The mouse eats: it is now fed and the bread
        // is spent (no longer edible). The pang peaked at the meal (relief is
        // gradual, not an instant reset).
        let mut out = musce::action::EventBatch::default();
        for n in 2..=THRESHOLD as u64 {
            out = tick(&mut f.world, CONSUME_EVERY * n);
        }
        assert!(f.world.has::<Fed>(f.mouse), "the mouse is fed");
        assert!(
            !f.world.has::<Edible>(f.bread),
            "the bread is eaten down, no longer edible"
        );
        assert_eq!(
            pang_of(&f.world, f.mouse),
            THRESHOLD,
            "pang peaked at the meal"
        );
        assert!(
            crate::heard(&out, witness)
                .iter()
                .any(|t| t.contains("a field mouse eats a crust of bread")),
            "eating narration, got: {:?}",
            crate::heard(&out, witness)
        );

        // State-based relief: fed, the next scheduled tick cools the pang, and the
        // mouse does not eat again (the bread is spent and it is already fed).
        let out = tick(&mut f.world, CONSUME_EVERY * (THRESHOLD as u64 + 1));
        assert!(
            pang_of(&f.world, f.mouse) < THRESHOLD,
            "the fed mouse's pang cools over ticks"
        );
        assert!(
            crate::heard(&out, witness).is_empty(),
            "an already-fed mouse eats nothing more"
        );
    }

    /// The room hears *every* turn, not just the last. The mouse must take the loose
    /// crust before it can eat it, so the two-step route narrates the take and the eat
    /// in order, the same lines a player would produce. Both steps are the canonical
    /// affordance prose.
    #[test]
    fn the_room_hears_each_turn_of_the_meal() {
        let mut f = fixture();
        let room = f.world.enclosing_locus(f.mouse).unwrap();
        let witness = crate::witness(&mut f.world, room);

        let mut out = musce::action::EventBatch::default();
        for n in 1..=THRESHOLD as u64 {
            out = tick(&mut f.world, CONSUME_EVERY * n);
        }

        let lines = crate::heard(&out, witness);
        assert!(
            lines
                .iter()
                .any(|t| t == "a field mouse takes a crust of bread."),
            "the take turn narrates, got: {lines:?}"
        );
        assert!(
            lines
                .iter()
                .any(|t| t == "a field mouse eats a crust of bread."),
            "the eat turn narrates, got: {lines:?}"
        );
    }

    /// A controller halts the drive: piloting the mouse stops it eating, its pang
    /// frozen, exactly as controlling a wanderer stops it moving.
    #[test]
    fn a_controller_halts_it() {
        let mut f = fixture();
        let keeper = spawn(&mut f.world, |b| {
            b.add(Creature);
            b.add(Description("a mouser".into()));
        });
        f.world.relate::<Controls>(f.mouse, keeper).unwrap();

        for n in 1..=THRESHOLD as u64 + 1 {
            tick(&mut f.world, CONSUME_EVERY * n);
        }

        assert_eq!(
            pang_of(&f.world, f.mouse),
            0,
            "a piloted mouse's pang is frozen"
        );
        assert!(!f.world.has::<Fed>(f.mouse));
        assert!(f.world.has::<Edible>(f.bread)); // untouched
    }

    /// With nothing edible, a hungry mouse stays hungry: the drive still emits the
    /// fed goal past the threshold, but the planner finds no food to bind, so the
    /// pursuit abandons and the pang keeps climbing (the world never satisfies it).
    #[test]
    fn nothing_edible_leaves_it_hungry() {
        let mut f = fixture();
        f.world.remove::<Edible>(f.bread).unwrap(); // the only food loses its edibility

        for n in 1..=THRESHOLD as u64 + 1 {
            tick(&mut f.world, CONSUME_EVERY * n);
        }

        assert!(
            pang_of(&f.world, f.mouse) >= THRESHOLD,
            "no food within reach, so the pang is never relieved"
        );
        assert!(!f.world.has::<Fed>(f.mouse), "never fed");
    }

    /// A starving mouse, its pang at the ceiling and nothing to eat, is not
    /// rewritten by a consume tick, so it stays out of the next save.
    #[test]
    fn a_settled_mouse_stays_out_of_the_save() {
        let mut f = fixture();
        f.world.remove::<Edible>(f.bread).unwrap();
        f.world.insert(f.mouse, Hunger { pang: NEED_MAX }).unwrap();
        tick(&mut f.world, CONSUME_EVERY);
        f.world.snapshot();

        tick(&mut f.world, CONSUME_EVERY * 2);
        let saved = f.world.snapshot();
        assert!(
            saved.entities.iter().all(|blob| blob.id != f.mouse),
            "an unchanged mouse was saved again"
        );
    }
}

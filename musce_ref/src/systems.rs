//! The reference game's tick-loop systems: simulation that runs on its own,
//! without a command driving it. Where a verb is "a player did X", a
//! system is "the world does X every tick". Each is `fn(&mut SystemCtx)`, mutating
//! through `apply` or `perform` and emitting third-person narration, which the runtime
//! resolves to connections the same way it does a verb's output. See
//! `docs/architecture/concurrency.md` and `docs/architecture/engine-and-app.md`.

use musce::action::{Mutation, PerformOutcome, SystemCtx, Verdict};
use musce::world::{Controls, DestroyCause, EntityId, Fact, Id, NamedComponent, World};

use crate::apply_or_log;
use crate::exits::ExitQueries;
use crate::verbs::{Health, Locked, Special};
use musce::wire::EventKind;
use serde::{Deserialize, Serialize};

/// Marks a creature that drifts between rooms on its own. A game-defined component
/// (the engine has no notion of wandering): registered and persisted via
/// [`register`], so a wanderer survives a reboot still wandering. Opt-in, so a
/// plain creature stays put.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct Wander;

impl NamedComponent for Wander {
    const TAG: &'static str = "wander";
}

/// Register this game's own world types on a fresh world, before it loads or
/// seeds. The runtime calls this through `App.register`.
pub fn register(world: &mut World) {
    world.register_component::<Wander>();
    world.register_component::<Locked>();
    world.register_component::<Special>();
    world.register_component::<Health>();
    world.register_component::<crate::inventory::Mass>();
    world.register_component::<crate::verbs::Readable>();
    crate::kinds::register(world);
    crate::exits::register(world);
    crate::hoard::register(world);
    crate::home::register(world);
    crate::consume::register(world);
    crate::memory::register(world);
    crate::names::register(world);
    crate::sequences::register(world);
    crate::spatial::register(world);
    crate::agency::register(world);
}

/// How often, in ticks, a wanderer takes a step. Small, so the runtime demo and
/// the e2e see movement quickly; a per-creature cadence can come later.
pub const WANDER_EVERY: u64 = 5;

/// Move every uncontrolled [`Wander`] creature one room along an exit, on ticks
/// that are a non-zero multiple of [`WANDER_EVERY`]. A creature someone is
/// controlling (a `Controls` edge onto it) is left alone, so possessing a
/// wanderer halts it. The exit is chosen deterministically (lowest-id usable
/// exit) so the simulation is reproducible across runs.
pub fn wander(ctx: &mut SystemCtx) {
    // Tick 0 is boot; only act on later scheduled ticks.
    if ctx.tick == 0 || !ctx.tick.is_multiple_of(WANDER_EVERY) {
        return;
    }

    // Collect the wanderers first: the moves below mutate the same world we would
    // otherwise be iterating.
    let wanderers: Vec<EntityId> = ctx
        .world
        .query::<(&Id, &Wander)>()
        .iter()
        .map(|(id, _)| id.0)
        .collect();

    for creature in wanderers {
        // A controller halts it: piloting a wanderer should stop it in its tracks.
        if ctx.world.target_of::<Controls>(creature).is_some() {
            continue;
        }
        let Some(room) = ctx.world.enclosing_locus(creature) else {
            continue;
        };

        // `exits_of` is a reverse index rebuilt on load with no guaranteed order,
        // so sort by id and take the lowest exit with a destination for a
        // deterministic step. The canonical affordance applies the same traversal
        // contract and narration used for every other initiator.
        let mut exits = ctx.world.exits_of(room).to_vec();
        exits.sort();
        let Some(exit) = exits
            .into_iter()
            .find(|&e| ctx.world.exit_destination(e).is_some())
        else {
            continue; // no exit out of here, or every exit is half-wired
        };

        let destination = ctx
            .world
            .exit_destination(exit)
            .expect("the selected exit was filtered for a destination");
        let action = crate::affordances::go_action(creature, exit, destination);
        match ctx.perform(&Verdict::guest(), &action) {
            Ok(PerformOutcome::Committed(_)) | Ok(PerformOutcome::Refused(_)) => {}
            Err(error) => tracing::error!(error = %error, "wander action failed"),
        }
    }
}

/// Destroy entities whose app-owned health gauge has reached its `depleted`
/// region. Gauge effects remain immediate state transitions; destruction is the
/// threshold reaction, so `attack` never advertises a conditional `Destroy`.
pub fn reap_depleted(ctx: &mut SystemCtx) {
    let depleted: Vec<EntityId> = ctx
        .world
        .query::<(&Id, &Health)>()
        .iter()
        .filter(|(_, health)| health.current == 0)
        .map(|(id, _)| id.0)
        .collect();
    for entity in depleted {
        apply_or_log(
            ctx.world,
            Mutation::Destroy { entity },
            "health: destroy depleted entity",
        );
    }
}

/// Destruction facts contain only the ordinary name. Custom perception
/// needs evidence from before the entity disappeared.
pub fn death_cry(ctx: &mut SystemCtx) {
    use crate::perception::{Recognition, Visibility};
    use musce::action::{Event, StagedEvent};

    if ctx.world.resource::<Visibility>().is_some() || ctx.world.resource::<Recognition>().is_some()
    {
        return;
    }
    let facts = ctx.facts;
    let (world, out) = ctx.world_and_out();
    for fact in facts {
        if let Fact::Destroyed {
            cause: DestroyCause::Direct,
            last_locus: Some(room),
            name: Some(name),
            ..
        } = fact
        {
            crate::narration::visit_witnesses(world, *room, |body| {
                out.push(StagedEvent::new(Event::to_entity(
                    body,
                    EventKind::Narration,
                    format!("{name} crumbles to dust."),
                )));
                !out.overflowed()
            });
            if out.overflowed() {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exits::{LeadsFrom, LeadsTo};
    use crate::kinds::{Creature, Exit, Player};
    use musce::world::EntityBuilder;
    use musce::world::{Description, DestroyCause, Fact, Locus, Name};
    use std::time::SystemTime;

    struct Fixture {
        world: World,
        rat: EntityId,
        a: EntityId,
        b: EntityId,
    }

    /// Room A with a single north exit to room B, a `Wander` rat standing in A.
    fn fixture() -> Fixture {
        let mut world = World::new();
        register(&mut world);

        let a = spawn(&mut world, |b| {
            b.add(Locus);
            b.add(Description("room A".into()));
        });
        let b = spawn(&mut world, |b| {
            b.add(Locus);
            b.add(Description("room B".into()));
        });
        link(&mut world, a, b, "north");

        let rat = spawn(&mut world, |b| {
            b.add(Creature);
            b.add(Wander);
            b.add(Description("a sewer rat".into()));
        });
        world.move_entity(rat, a).unwrap();

        Fixture { world, rat, a, b }
    }

    fn spawn(w: &mut World, f: impl FnOnce(&mut EntityBuilder)) -> EntityId {
        let mut b = EntityBuilder::new();
        f(&mut b);
        w.spawn(b).unwrap()
    }

    fn link(w: &mut World, from: EntityId, to: EntityId, dir: &str) {
        let exit = spawn(w, |b| {
            b.add(Exit);
            b.add(Name(dir.into()));
        });
        w.relate::<LeadsFrom>(exit, from).unwrap();
        w.relate::<LeadsTo>(exit, to).unwrap();
    }

    /// Run `wander` at an explicit tick, returning its staged events.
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
        wander(&mut ctx);
        out
    }

    /// Run `death_cry` against a given fact batch, returning its staged events.
    fn cry(world: &mut World, facts: &[Fact]) -> musce::action::EventBatch {
        let affordances =
            crate::affordances::build(world, &musce::action::CapRegistry::new()).unwrap();
        let mut out = musce::action::EventBatch::default();
        let mut ctx = SystemCtx::new(
            world,
            &affordances,
            1,
            SystemTime::UNIX_EPOCH,
            facts,
            &mut out,
        );
        death_cry(&mut ctx);
        out
    }

    #[test]
    fn moves_on_a_scheduled_tick_and_narrates() {
        let mut f = fixture();
        let before = crate::witness(&mut f.world, f.a);
        let after = crate::witness(&mut f.world, f.b);
        let out = tick(&mut f.world, WANDER_EVERY);

        // It stepped from A into B.
        assert_eq!(f.world.enclosing_locus(f.rat), Some(f.b));

        let lines = crate::heard(&out, before);
        assert!(
            lines.iter().any(|t| t.contains("a sewer rat leaves north")),
            "departure narration, got: {lines:?}"
        );
        assert!(
            crate::heard(&out, after)
                .iter()
                .any(|t| t.contains("a sewer rat arrives")),
            "arrival narration, got: {lines:?}"
        );
    }

    #[test]
    fn stays_on_a_non_scheduled_tick() {
        let mut f = fixture();
        // A genuine non-multiple of WANDER_EVERY: nothing happens.
        let out = tick(&mut f.world, WANDER_EVERY + 1);

        assert_eq!(f.world.enclosing_locus(f.rat), Some(f.a));
        assert!(out.is_empty());
    }

    #[test]
    fn stays_on_tick_zero() {
        let mut f = fixture();
        // Tick 0 is a multiple of WANDER_EVERY but is boot, explicitly excluded.
        let out = tick(&mut f.world, 0);

        assert_eq!(f.world.enclosing_locus(f.rat), Some(f.a));
        assert!(out.is_empty());
    }

    #[test]
    fn a_controller_halts_it() {
        let mut f = fixture();
        let keeper = spawn(&mut f.world, |b| {
            b.add(Player);
            b.add(Description("a rat keeper".into()));
        });
        f.world.relate::<Controls>(f.rat, keeper).unwrap();

        let out = tick(&mut f.world, WANDER_EVERY);

        // Controlled: it stays put and says nothing.
        assert_eq!(f.world.enclosing_locus(f.rat), Some(f.a));
        assert!(out.is_empty());
    }

    #[test]
    fn a_room_with_no_exit_keeps_it_put() {
        let mut f = fixture();
        // B has no outgoing exit; a rat there has nowhere to go.
        f.world.move_entity(f.rat, f.b).unwrap();

        let out = tick(&mut f.world, WANDER_EVERY);

        assert_eq!(f.world.enclosing_locus(f.rat), Some(f.b));
        assert!(out.is_empty());
    }

    /// The other half of the shared-rule guarantee (the player twin is
    /// `go_through_a_locked_exit_rejects` in verbs.rs): a locked exit stops the
    /// ambient wanderer exactly as it stops a player because both perform the same
    /// canonical `go` affordance.
    #[test]
    fn a_locked_exit_keeps_it_put() {
        let mut f = fixture();
        let north = f.world.exits_of(f.a)[0]; // the single A->B exit
        f.world
            .set_component(north, "locked", musce::world::Json::Null)
            .unwrap();

        let out = tick(&mut f.world, WANDER_EVERY);

        assert_eq!(f.world.enclosing_locus(f.rat), Some(f.a)); // didn't move
        assert!(out.is_empty());
    }

    /// A wanderer survives a reboot still wandering: because `Wander` is a
    /// registered component it serializes, so after a snapshot/load round-trip the
    /// reloaded rat still carries it and still steps on a scheduled tick. The fresh
    /// world registers the game's types before load, mirroring the runtime's
    /// register-before-load contract; without that the `wander` tag would fail to
    /// deserialize.
    #[test]
    fn wander_survives_a_reload() {
        let mut f = fixture();
        let witness = crate::witness(&mut f.world, f.a);
        let snap = f.world.snapshot();

        let mut reloaded = World::new();
        register(&mut reloaded);
        reloaded.load(&snap.entities, snap.next_id).unwrap();

        // Ids round-trip, so the original rat/room handles still address the
        // reloaded world.
        let out = tick(&mut reloaded, WANDER_EVERY);
        assert_eq!(reloaded.enclosing_locus(f.rat), Some(f.b));
        assert!(
            crate::heard(&out, witness)
                .iter()
                .any(|t| t.contains("a sewer rat leaves north")),
            "reloaded rat should still wander, got: {:?}",
            crate::heard(&out, witness)
        );
    }

    #[test]
    fn death_cry_narrates_a_direct_named_destruction() {
        let mut f = fixture();
        let witness = crate::witness(&mut f.world, f.a);
        let fact = Fact::Destroyed {
            entity: f.rat,
            last_locus: Some(f.a),
            name: Some("a sewer rat".into()),
            cause: DestroyCause::Direct,
        };
        let out = cry(&mut f.world, &[fact]);

        let lines = crate::heard(&out, witness);
        assert!(
            lines
                .iter()
                .any(|t| t.contains("a sewer rat crumbles to dust")),
            "death cry, got: {lines:?}"
        );
    }

    #[test]
    fn destruction_does_not_broadcast_a_private_name() {
        let mut f = fixture();
        crate::witness(&mut f.world, f.a);
        f.world
            .insert_resource(crate::perception::Visibility(|_, _, _| false));
        f.world.despawn(f.rat);
        let facts = f.world.take_facts();
        assert!(cry(&mut f.world, &facts).is_empty());
    }

    #[test]
    fn death_cry_ignores_a_cascade_fact() {
        let mut f = fixture();
        let fact = Fact::Destroyed {
            entity: f.rat,
            last_locus: Some(f.a),
            name: Some("a sewer rat".into()),
            cause: DestroyCause::Cascade,
        };
        let out = cry(&mut f.world, &[fact]);

        assert!(out.is_empty(), "a cascade removal is collateral, not a cry");
    }

    #[test]
    fn death_cry_ignores_unnamed_or_unlocated_facts() {
        let mut f = fixture();
        let unnamed = Fact::Destroyed {
            entity: f.rat,
            last_locus: Some(f.a),
            name: None,
            cause: DestroyCause::Direct,
        };
        let unlocated = Fact::Destroyed {
            entity: f.rat,
            last_locus: None,
            name: Some("a sewer rat".into()),
            cause: DestroyCause::Direct,
        };
        let out = cry(&mut f.world, &[unnamed, unlocated]);

        assert!(out.is_empty(), "no name and no room each yield silence");
    }
}

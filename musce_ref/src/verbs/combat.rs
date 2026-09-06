//! Combat: the `attack` command parser and the app-owned state its canonical
//! affordance consumes. `Special` is the character's stat block; `Health` backs
//! the app's qualitative health gauge. A strike guarantees movement to a lower
//! health region. Reaching `depleted` leaves the target for the death reaction to
//! destroy, keeping the directional effect immediate and unconditional. See
//! `docs/architecture/engine-and-app.md` (the component boundary),
//! `docs/architecture/gauges.md`, and `docs/architecture/facts.md`.

use musce::action::schema::GaugeRegionId;
use musce::action::state::{GaugeRegion, StateRegistrationError, StateRegistry};
use musce::action::{Ctx, GaugeId, GaugeLevel, GaugeTarget};
use musce::wire::EventKind;
use musce::world::{NamedComponent, World};
use serde::{Deserialize, Serialize};

use crate::affordances::{attack_action, perform_command};
use crate::names::{self, Scope};

/// The canonical seven-stat block, taken as one whole even though combat reads
/// only Strength today: the tuple is the character sheet, and future consumers
/// (perception checks, agility dodges) read the same struct rather than each
/// bolting on a field. Stamina and Mana are deliberately *not* here; they are
/// their own components, added with their own consumers (sprinting, spells), so a
/// thing that has neither does not carry them.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub(crate) struct Special {
    pub strength: u8,
    pub perception: u8,
    pub endurance: u8,
    pub charisma: u8,
    pub intelligence: u8,
    pub agility: u8,
    pub luck: u8,
}

impl NamedComponent for Special {
    const TAG: &'static str = "special";
}

/// A living thing's hit points. Having `Health` is what makes a thing fightable:
/// `attack` refuses anything without it, so rooms, items, and exits are inert.
/// `max` is carried from the start (healing and the Endurance-derived cap read it)
/// though nothing spends it up yet.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub(crate) struct Health {
    pub current: u16,
    pub max: u16,
}

impl NamedComponent for Health {
    const TAG: &'static str = "health";
}

pub(crate) const HEALTH_GAUGE: &str = "health";
pub(crate) const DEPLETED: &str = "depleted";
pub(crate) const CRITICAL: &str = "critical";
pub(crate) const HURT: &str = "hurt";
pub(crate) const SOUND: &str = "sound";

pub(crate) fn register_health_gauge(
    state: &mut StateRegistry,
) -> Result<(), StateRegistrationError> {
    state.register_gauge(
        GaugeId::new(HEALTH_GAUGE),
        vec![
            GaugeRegion::new(
                GaugeRegionId::new(DEPLETED).expect("static region id"),
                GaugeTarget::at(GaugeLevel::MIN),
            ),
            GaugeRegion::new(
                GaugeRegionId::new(CRITICAL).expect("static region id"),
                GaugeTarget::between(GaugeLevel::new(1), GaugeLevel::new(63))
                    .expect("ordered static region"),
            ),
            GaugeRegion::new(
                GaugeRegionId::new(HURT).expect("static region id"),
                GaugeTarget::between(GaugeLevel::new(64), GaugeLevel::new(254))
                    .expect("ordered static region"),
            ),
            GaugeRegion::new(
                GaugeRegionId::new(SOUND).expect("static region id"),
                GaugeTarget::at(GaugeLevel::MAX),
            ),
        ],
        |world, entity| {
            world
                .get::<Health>(entity)
                .as_deref()
                .and_then(health_level)
        },
    )
}

pub(crate) fn health_level(health: &Health) -> Option<GaugeLevel> {
    if health.max == 0 || health.current > health.max {
        return None;
    }
    let normalized = u32::from(health.current) * u32::from(u8::MAX) / u32::from(health.max);
    let normalized = normalized.max(u32::from(health.current > 0));
    Some(GaugeLevel::new(normalized as u8))
}

/// Apply at least the actor's Strength while guaranteeing a transition into a
/// lower registered health region. The region boundary, not raw damage distance,
/// is the canonical effect contract.
pub(crate) fn strike_health(health: Health, strength: u8) -> u16 {
    let level = health_level(&health).expect("the health gauge guard admitted this target");
    let boundary: u8 = match level.get() {
        u8::MAX => 254,
        64..=254 => 63,
        1..=63 => 0,
        0 => return 0,
    };
    let boundary_hp = if boundary == 0 {
        0
    } else {
        ((u32::from(boundary) + 1) * u32::from(health.max) - 1) / u32::from(u8::MAX)
    };
    health
        .current
        .saturating_sub(u16::from(strength.max(1)))
        .min(boundary_hp as u16)
}

/// `attack <target>` (also `kill`): parse a visible target into the app's canonical
/// combat affordance. Applicability, health movement, and narration live with the
/// affordance shared by every initiator.
pub fn attack(ctx: &mut Ctx, args: &str) {
    let query = args.trim();
    if query.is_empty() {
        ctx.emit_self(EventKind::Feedback, "Attack what?");
        return;
    }
    // `resolve` never returns the actor, so there is no self-attack case to guard.
    let Some(target) = names::resolve(ctx.world, ctx.actor(), Scope::Room, query) else {
        ctx.emit_self(
            EventKind::Feedback,
            format!("You don't see \"{query}\" here."),
        );
        return;
    };
    perform_command(
        ctx,
        &attack_action(ctx.actor(), target),
        "The attack fails unexpectedly.",
    );
}

/// The attacker's Strength, or 0 for a thing with no stat block (the caller floors
/// damage at 1, so a statless attacker still lands a blow).
pub(crate) fn attacker_strength(world: &World, actor: musce::world::EntityId) -> u8 {
    world.get::<Special>(actor).map(|s| s.strength).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kinds::{Creature, Item, Player};
    use musce::action::schema::{Condition, Formula, Term, Value};
    use musce::action::{Audience, Ctx, Outbound};
    use musce::agency::{Beat, Driver, Next, Planner, Progress, UnitCost};
    use musce::wire::ConnectionId;
    use musce::world::hecs::EntityBuilder;
    use musce::world::{Description, EntityId, Fact, Locus, Name, World};

    struct Fixture {
        world: World,
        actor: EntityId,
        rat: EntityId,
        room: EntityId,
    }

    /// One room, a Strength-5 attacker, and a giant rat with 8 HP standing in it.
    fn fixture() -> Fixture {
        let mut world = World::new();
        // Register the game's component types, as a real world does, so combat
        // components (`Health`, `Special`) serialize and the persistence test can
        // reload them.
        crate::systems::register(&mut world);

        let room = spawn(&mut world, |b| {
            b.add(Locus);
            b.add(Description("a bare room".into()));
        });
        let actor = spawn(&mut world, |b| {
            b.add(Player);
            b.add(Name("a fighter".into()));
            b.add(Special {
                strength: 5,
                ..Default::default()
            });
        });
        world.move_entity(actor, room).unwrap();
        let rat = spawn(&mut world, |b| {
            b.add(Creature);
            b.add(Name("a giant rat".into()));
            b.add(Health { current: 8, max: 8 });
        });
        world.move_entity(rat, room).unwrap();

        Fixture {
            world,
            actor,
            rat,
            room,
        }
    }

    fn spawn(w: &mut World, f: impl FnOnce(&mut EntityBuilder)) -> EntityId {
        let mut b = EntityBuilder::new();
        f(&mut b);
        w.spawn(b).unwrap()
    }

    fn run(world: &mut World, actor: EntityId, f: impl FnOnce(&mut Ctx)) -> Vec<Outbound> {
        use musce::action::{Caller, Verdict};

        let mut out = Vec::new();
        let verdict = Verdict::guest();
        let caps = musce::action::CapRegistry::new();
        let affordances = crate::affordances::build(world, &caps).unwrap();
        let mut ctx = Ctx::new(
            world,
            &affordances,
            Caller::new(actor, ConnectionId(1), &verdict),
            &mut out,
        );
        f(&mut ctx);
        out
    }

    fn hp(world: &World, e: EntityId) -> u16 {
        world
            .get::<Health>(e)
            .map(|h| h.current)
            .expect("has Health")
    }

    fn feedback(out: &[Outbound]) -> Vec<String> {
        out.iter()
            .filter(|o| matches!(o.event.to, Audience::Connection(_) | Audience::Entity(_)))
            .map(|o| o.event.text.clone())
            .collect()
    }

    fn reap(world: &mut World) {
        let caps = musce::action::CapRegistry::new();
        let affordances = crate::affordances::build(world, &caps).unwrap();
        let mut out = Vec::new();
        let mut ctx = musce::action::SystemCtx::new(
            world,
            &affordances,
            1,
            std::time::SystemTime::UNIX_EPOCH,
            &[],
            &mut out,
        );
        crate::systems::reap_depleted(&mut ctx);
    }

    #[test]
    fn a_hit_drains_health_and_narrates_three_ways() {
        let mut f = fixture();
        let out = run(&mut f.world, f.actor, |c| attack(c, "rat"));

        // Strength 5 off 8 HP leaves the rat alive at 3.
        assert_eq!(hp(&f.world, f.rat), 3);
        assert!(f.world.contains(f.rat));

        // Actor feedback, a line directed at the target, and a room line.
        assert!(
            feedback(&out)
                .iter()
                .any(|t| t.contains("You hit a giant rat for 5"))
        );
        assert!(
            out.iter()
                .any(|o| matches!(o.event.to, Audience::Entity(e) if e == f.rat)
                    && o.event.text.contains("hits you for 5"))
        );
        assert!(
            out.iter()
                .any(|o| matches!(o.event.to, Audience::Locus(r) if r == f.room)
                    && o.event.text.contains("a fighter hits a giant rat"))
        );
    }

    #[test]
    fn a_non_lethal_hit_persists_across_a_reload() {
        let mut f = fixture();
        // Simulate a prior save: draining the snapshot clears the spawn-dirty set, so
        // the next delta reflects only what the attack changes. Without this the rat
        // would ride the delta from its spawn and the test could not see the bug.
        let initial = f.world.snapshot();
        assert!(
            f.world.snapshot().entities.is_empty(),
            "the world is clean after a save"
        );

        run(&mut f.world, f.actor, |c| attack(c, "rat")); // 8 -> 3, non-lethal
        assert_eq!(hp(&f.world, f.rat), 3, "the hit landed in memory");

        // The reduced HP must survive a reload: the attack has to mark the target
        // dirty so it rides the next delta. A raw `ecs().get::<&mut Health>()` write
        // would leave the delta empty and the rat would reload absent (this `hp`
        // lookup would then panic), i.e. the damage silently lost across a restart.
        let delta = f.world.snapshot();
        let mut stored = initial.entities;
        for changed in delta.entities {
            let slot = stored
                .iter_mut()
                .find(|blob| blob.id == changed.id)
                .expect("the changed rat exists in the stored full snapshot");
            *slot = changed;
        }
        let mut reloaded = World::new();
        crate::systems::register(&mut reloaded);
        reloaded.load(&stored, delta.next_id).unwrap();
        assert_eq!(
            hp(&reloaded, f.rat),
            3,
            "the non-lethal hit persisted through the delta snapshot"
        );
    }

    #[test]
    fn a_lethal_blow_destroys_the_target_and_emits_the_death_fact() {
        let mut f = fixture();
        run(&mut f.world, f.actor, |c| attack(c, "rat")); // 8 -> 3
        run(&mut f.world, f.actor, |c| attack(c, "rat")); // 3 -> 0
        reap(&mut f.world); // threshold reaction destroys the depleted target

        // The rat is gone, and a Destroyed fact for it is on the channel for the
        // death_cry reaction to narrate.
        assert!(!f.world.contains(f.rat));
        let facts = f.world.take_facts();
        assert!(
            facts.iter().any(|fact| matches!(
                fact,
                Fact::Destroyed { name: Some(n), .. } if n.contains("giant rat")
            )),
            "a lethal blow emits the death fact"
        );
    }

    #[test]
    fn a_thing_without_health_is_not_attackable() {
        let mut f = fixture();
        let key = spawn(&mut f.world, |b| {
            b.add(Item);
            b.add(Name("a brass key".into()));
        });
        f.world.move_entity(key, f.room).unwrap();
        let _ = f.world.take_facts(); // discard the setup move; the attack's facts are what matter

        let out = run(&mut f.world, f.actor, |c| attack(c, "key"));
        assert!(
            feedback(&out)
                .iter()
                .any(|t| t.contains("can't attack that"))
        );
        // Nothing was destroyed.
        assert!(f.world.contains(key));
        assert!(f.world.take_facts().is_empty());
    }

    #[test]
    fn a_statless_attacker_still_lands_one_damage() {
        let mut f = fixture();
        // A brawler with no `Special`: the Strength floor of 1 still lands a blow,
        // so the damage formula never zeroes out.
        let brawler = spawn(&mut f.world, |b| {
            b.add(Player);
            b.add(Name("a brawler".into()));
        });
        f.world.move_entity(brawler, f.room).unwrap();

        let out = run(&mut f.world, brawler, |c| attack(c, "rat"));
        assert_eq!(hp(&f.world, f.rat), 7); // 8 - 1
        assert!(feedback(&out).iter().any(|t| t.contains("for 1 damage")));
    }

    #[test]
    fn positive_health_never_projects_as_depleted() {
        for max in [255, 256, 1000, 65535] {
            assert!(health_level(&Health { current: 1, max }).unwrap().get() > 0);
            assert!(
                health_level(&Health {
                    current: max - 1,
                    max
                })
                .unwrap()
                    < GaugeLevel::MAX
            );
            assert_eq!(
                health_level(&Health { current: max, max }).unwrap(),
                GaugeLevel::MAX
            );
        }
    }

    #[test]
    fn attack_reaches_zero_and_reaper_removes_large_health_targets() {
        for (current, max) in [(1, 255), (2, 256), (4, 1000), (258, 65535)] {
            let mut f = fixture();
            f.world
                .insert(
                    f.actor,
                    Special {
                        strength: 1,
                        ..Default::default()
                    },
                )
                .unwrap();
            f.world.insert(f.rat, Health { current, max }).unwrap();

            run(&mut f.world, f.actor, |ctx| attack(ctx, "rat"));
            assert_eq!(hp(&f.world, f.rat), 0, "max health {max}");
            reap(&mut f.world);
            assert!(!f.world.contains(f.rat), "max health {max}");
        }
    }

    #[test]
    fn planner_drives_attack_to_the_depleted_health_region() {
        let mut f = fixture();
        let caps = musce::action::CapRegistry::new();
        let registry = crate::affordances::build(&f.world, &caps).unwrap();
        let goal = Formula::all(vec![Condition::GaugeAtMost {
            entity: Term::Constant(Value::Entity(f.rat)),
            gauge: GaugeId::new(HEALTH_GAUGE),
            region: GaugeRegionId::new(DEPLETED).unwrap(),
        }]);
        let planner = Planner::new(&UnitCost);
        let mut driver = Driver::new(f.actor, goal);
        let mut attacks = 0;

        let progress = loop {
            match driver.next(&planner, &registry, &[f.rat], &f.world) {
                Next::Action(action) => {
                    assert_eq!(action.affordance().as_str(), "attack");
                    attacks += 1;
                    let mut out = Vec::new();
                    let outcome = {
                        let mut ctx = musce::action::SystemCtx::new(
                            &mut f.world,
                            &registry,
                            1,
                            std::time::SystemTime::UNIX_EPOCH,
                            &[],
                            &mut out,
                        );
                        ctx.perform(&musce::action::Verdict::guest(), &action)
                            .unwrap()
                    };
                    assert!(matches!(
                        outcome,
                        musce::action::PerformOutcome::Committed(_)
                    ));
                    driver.record(Beat::Committed);
                }
                Next::Complete(progress) => break progress,
            }
        };

        assert_eq!(progress, Progress::Achieved);
        assert_eq!(attacks, 2, "a large shift may satisfy the goal early");
        assert_eq!(hp(&f.world, f.rat), 0);
    }
}

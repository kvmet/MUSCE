//! A body's home and the trip there: `sethome` records the room, and `go home`
//! hands the route to the planning manager under the player's verdict. See
//! `docs/architecture/agency/goal-commands.md`.

use musce::action::{Ctx, Event, StagedEvent, SystemCtx};
use musce::agency::{Manager, PursuitState};
use musce::wire::EventKind;
use musce::world::{Cascade, EntityId, Relation, World};

use crate::agency::in_room;

/// A body's home: source = the body, target = the room. One home per body. A
/// destroyed room leaves the body homeless, so this is `Detach`.
pub struct Home;

impl Relation for Home {
    const ACYCLIC: bool = false;
    const ON_TARGET_DESPAWN: Cascade = Cascade::Detach;
    const TARGET_TAG: &'static str = "home";
}

/// Register [`Home`] so it persists and reloads.
pub fn register(world: &mut World) {
    world.register_relation::<Home>();
}

/// `sethome`: make the room the actor stands in its home.
pub fn sethome(ctx: &mut Ctx, _args: &str) {
    let actor = ctx.actor();
    let Some(room) = ctx.world.enclosing_locus(actor) else {
        ctx.refuse("You are nowhere.");
        return;
    };
    ctx.world
        .relate::<Home>(actor, room)
        .expect("a played actor and its room are live");
    ctx.feedback("This is your home now.");
}

/// `go home`: pursue being in the actor's home under the command's connection.
/// Performs no action, so it spends no turn.
pub(crate) fn set_off(ctx: &mut Ctx) {
    let actor = ctx.actor();
    let Some(home) = ctx.world.target_of::<Home>(actor) else {
        ctx.refuse("You have no home.");
        return;
    };
    if ctx.world.enclosing_locus(actor) == Some(home) {
        ctx.refuse("You are already home.");
        return;
    }
    let conn = ctx.conn();
    Manager::scoped(ctx.world, |manager, _| {
        manager.pursue_as(actor, in_room(home), conn)
    });
    ctx.feedback("You set off for home.");
}

/// End each trip home that is over, and tell the player why. Every pursuit with
/// a principal is a trip home, because `go home` is the only player goal. Runs
/// before the manager's tick.
pub(crate) fn end_trips(ctx: &mut SystemCtx) {
    let trips: Vec<EntityId> = ctx
        .world
        .resource::<Manager>()
        .expect("the app inserts the planning manager before the first tick")
        .principals()
        .map(|(actor, _)| actor)
        .collect();
    for actor in trips {
        let Some(reason) = trip_over(ctx, actor) else {
            continue;
        };
        Manager::scoped(ctx.world, |manager, _| manager.release(actor));
        ctx.world_and_out()
            .1
            .push(StagedEvent::new(Event::to_entity(
                actor,
                EventKind::Feedback,
                reason,
            )));
    }
}

/// Why `actor`'s trip home is over, or `None` while it goes on.
fn trip_over(ctx: &SystemCtx, actor: EntityId) -> Option<&'static str> {
    if ctx.acted(actor) {
        return Some("You stop heading home.");
    }
    let home = ctx.world.target_of::<Home>(actor);
    if home.is_some() && ctx.world.enclosing_locus(actor) == home {
        return Some("You are home.");
    }
    let state = ctx
        .world
        .resource::<Manager>()
        .and_then(|manager| manager.state(actor));
    match state {
        Some(PursuitState::Abandoned) => Some("You can't find your way home."),
        Some(PursuitState::Exhausted) => Some("You run out of time to plan your way home."),
        Some(PursuitState::ReplanLimit) => Some("You give up trying to get home."),
        Some(PursuitState::Stopped) => Some("Something stops you on your way home."),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use musce::action::{Audience, Caller, CapRegistry, SessionView, Verdict};
    use musce::wire::ConnectionId;
    use musce::world::{Controls, Description, EntityBuilder, Locus, Name};

    use super::*;
    use crate::exits::{LeadsFrom, LeadsTo};
    use crate::kinds::{Exit, Player};
    use crate::verbs::Locked;

    const CONN: ConnectionId = ConnectionId(1);

    /// The cellar, the hall above it, and the garden north of the hall; the
    /// player in the garden.
    struct Fixture {
        world: World,
        player: EntityId,
        cellar: EntityId,
        hall: EntityId,
        garden: EntityId,
    }

    fn fixture() -> Fixture {
        let mut world = World::new();
        crate::systems::register(&mut world);
        let [cellar, hall, garden] =
            ["a damp cellar", "a stone hall", "a quiet garden"].map(|description| {
                spawn(&mut world, |b| {
                    b.add(Locus);
                    b.add(Description(description.into()));
                })
            });
        link(&mut world, cellar, hall, "up");
        link(&mut world, hall, cellar, "down");
        link(&mut world, hall, garden, "north");
        link(&mut world, garden, hall, "south");
        let player = spawn(&mut world, |b| {
            b.add(Player);
            b.add(Description("a brave adventurer".into()));
        });
        world.move_entity(player, garden).unwrap();
        Fixture {
            world,
            player,
            cellar,
            hall,
            garden,
        }
    }

    fn spawn(w: &mut World, f: impl FnOnce(&mut EntityBuilder)) -> EntityId {
        let mut b = EntityBuilder::new();
        f(&mut b);
        w.spawn(b).unwrap()
    }

    fn link(w: &mut World, from: EntityId, to: EntityId, dir: &str) -> EntityId {
        let exit = spawn(w, |b| {
            b.add(Exit);
            b.add(Name(dir.into()));
        });
        w.relate::<LeadsFrom>(exit, from).unwrap();
        w.relate::<LeadsTo>(exit, to).unwrap();
        exit
    }

    /// The player's connection is open, and `acted` performed an action this
    /// tick if set.
    struct Floor {
        acted: Option<EntityId>,
    }

    impl SessionView for Floor {
        fn acted(&self, actor: EntityId) -> bool {
            self.acted == Some(actor)
        }

        fn verdict_of(&self, conn: ConnectionId) -> Option<Verdict> {
            (conn == CONN).then(Verdict::guest)
        }
    }

    /// Run `line` for `actor` from the player's connection, returning the lines
    /// addressed to it.
    fn command(world: &mut World, actor: EntityId, line: &str) -> Vec<String> {
        let affordances = crate::affordances::build(world, &CapRegistry::new()).unwrap();
        let verdict = Verdict::guest();
        let mut replies = Vec::new();
        musce::action::dispatch_command(
            &crate::verbs::commands(),
            world,
            &affordances,
            &Default::default(),
            Caller::new(actor, CONN, &verdict),
            line,
            musce::action::Output::new(&mut Default::default(), &mut |d| {
                replies.push(d.body.text(&Default::default()).unwrap());
            }),
        );
        replies
    }

    /// Run the reference app's `pursue` at `tick` over `floor`, returning the
    /// lines addressed to an entity.
    fn tick(world: &mut World, tick: u64, floor: &Floor) -> Vec<String> {
        let affordances = crate::affordances::build(world, &CapRegistry::new()).unwrap();
        let mut out = musce::action::EventBatch::default();
        let mut ctx = SystemCtx::new(
            world,
            &affordances,
            tick,
            SystemTime::UNIX_EPOCH,
            &[],
            &mut out,
        )
        .with_sessions(floor);
        crate::agency::pursue(&mut ctx);
        texts(&out)
    }

    fn texts(out: &[StagedEvent]) -> Vec<String> {
        out.iter()
            .filter(|o| matches!(o.event.to, Audience::Connection(_) | Audience::Entity(_)))
            .map(crate::event_text)
            .collect()
    }

    const IDLE: Floor = Floor { acted: None };

    fn trips(world: &World) -> Vec<(EntityId, ConnectionId)> {
        world.resource::<Manager>().unwrap().principals().collect()
    }

    /// A player homed in the garden goes home from the cellar: the trip plans
    /// on the first tick, climbs to the hall and walks north to the garden one
    /// step per tick, and ends on the next.
    #[test]
    fn go_home_walks_home_one_step_per_tick() {
        let mut f = fixture();
        command(&mut f.world, f.player, "sethome");
        f.world.move_entity(f.player, f.cellar).unwrap();
        assert_eq!(
            command(&mut f.world, f.player, "go home"),
            ["You set off for home."]
        );

        tick(&mut f.world, 1, &IDLE);
        assert_eq!(f.world.enclosing_locus(f.player), Some(f.cellar));
        tick(&mut f.world, 2, &IDLE);
        assert_eq!(f.world.enclosing_locus(f.player), Some(f.hall));
        tick(&mut f.world, 3, &IDLE);
        assert_eq!(f.world.enclosing_locus(f.player), Some(f.garden));
        assert!(tick(&mut f.world, 4, &IDLE).contains(&"You are home.".to_string()));
        assert_eq!(trips(&f.world), []);
    }

    #[test]
    fn stop_releases_the_active_route_before_the_next_step() {
        let mut f = fixture();
        command(&mut f.world, f.player, "sethome");
        f.world.move_entity(f.player, f.cellar).unwrap();
        command(&mut f.world, f.player, "go home");
        tick(&mut f.world, 1, &IDLE);
        tick(&mut f.world, 2, &IDLE);
        assert_eq!(f.world.enclosing_locus(f.player), Some(f.hall));
        assert_eq!(
            command(&mut f.world, f.player, "stop"),
            ["You stop heading home."]
        );
        assert_eq!(trips(&f.world), []);
        tick(&mut f.world, 3, &IDLE);
        assert_eq!(f.world.enclosing_locus(f.player), Some(f.hall));
    }

    #[test]
    fn an_action_of_the_players_own_stops_the_trip() {
        let mut f = fixture();
        command(&mut f.world, f.player, "sethome");
        f.world.move_entity(f.player, f.cellar).unwrap();
        command(&mut f.world, f.player, "go home");
        tick(&mut f.world, 1, &IDLE);

        let acted = Floor {
            acted: Some(f.player),
        };
        assert_eq!(tick(&mut f.world, 2, &acted), ["You stop heading home."]);
        assert_eq!(f.world.enclosing_locus(f.player), Some(f.cellar));
        assert_eq!(trips(&f.world), []);
    }

    #[test]
    fn go_home_without_a_home_refuses() {
        let mut f = fixture();
        assert_eq!(
            command(&mut f.world, f.player, "go home"),
            ["You have no home."]
        );
        assert_eq!(trips(&f.world), []);
    }

    #[test]
    fn a_cutoff_ends_the_trip_without_claiming_no_route() {
        let mut f = fixture();
        f.world
            .insert_resource(Manager::new(musce::agency::manager::Config {
                cutoff: 1,
                ..crate::agency::CONFIG
            }));
        command(&mut f.world, f.player, "sethome");
        f.world.move_entity(f.player, f.hall).unwrap();
        command(&mut f.world, f.player, "go home");
        tick(&mut f.world, 1, &IDLE);
        assert_eq!(
            tick(&mut f.world, 2, &IDLE),
            ["You run out of time to plan your way home."]
        );
        assert_eq!(trips(&f.world), []);
    }

    #[test]
    fn a_home_behind_a_locked_exit_reports_no_route() {
        let mut f = fixture();
        command(&mut f.world, f.player, "sethome");
        f.world.move_entity(f.player, f.hall).unwrap();
        let north = f
            .world
            .query::<(&musce::world::Id, &Exit)>()
            .iter()
            .map(|(id, _)| id.0)
            .find(|&exit| f.world.target_of::<LeadsTo>(exit) == Some(f.garden))
            .unwrap();
        f.world.insert(north, Locked).unwrap();
        command(&mut f.world, f.player, "go home");

        tick(&mut f.world, 1, &IDLE);
        assert_eq!(
            tick(&mut f.world, 2, &IDLE),
            ["You can't find your way home."]
        );
        assert_eq!(trips(&f.world), []);
    }

    /// A drone the player pilots keeps its trip home, though a controller halts
    /// a creature's own pursuit.
    #[test]
    fn a_piloted_body_keeps_its_trip_home() {
        let mut f = fixture();
        let drone = spawn(&mut f.world, |b| {
            b.add(Description("a patrol drone".into()));
        });
        f.world.move_entity(drone, f.garden).unwrap();
        f.world.relate::<Controls>(drone, f.player).unwrap();
        command(&mut f.world, drone, "sethome");
        f.world.move_entity(drone, f.hall).unwrap();
        command(&mut f.world, drone, "go home");

        tick(&mut f.world, 1, &IDLE);
        tick(&mut f.world, 2, &IDLE);
        assert_eq!(f.world.enclosing_locus(drone), Some(f.garden));
    }

    #[test]
    fn a_home_survives_a_reload() {
        let mut f = fixture();
        command(&mut f.world, f.player, "sethome");
        let snap = f.world.snapshot();
        let mut reloaded = World::new();
        (crate::app().register)(&mut reloaded);
        reloaded.load(&snap.entities, snap.next_id).unwrap();
        assert_eq!(reloaded.target_of::<Home>(f.player), Some(f.garden));
    }
}

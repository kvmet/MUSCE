mod audience;
mod authentication;
mod disclosure;
mod lifecycle;
mod queue;
mod settings;
mod systems;

use super::*;
use crate::accounts::Authorization;
use musce_action::schema::{
    Action, ActionResults, AffordanceId, AffordanceSchema, PartialAction, Resolution,
};
use musce_action::state::StateRegistry;
use musce_action::{
    AffordanceRegistryBuilder, CapId, CapRegistry, CapSet, Ctx, Gate, HandlerOutcome, OfferProposal,
};
use musce_auth::AccountId;
use musce_core::EntityBuilder;
use musce_core::{Description, EntityId, Id, Locus};
use musce_proto::{Capabilities, OfferStatus as WireOfferStatus, Output, Performed, WireId};
use std::net::SocketAddr;
use std::sync::Arc;

musce_core::marker!(
    /// A local stand-in for an app's player kind: the engine has no `Player`
    /// concept, so the router test defines its own marker to pick an actor by.
    Avatar,
    "avatar"
);

fn test_world() -> World {
    let mut world = World::new();
    world.register_component::<Avatar>();
    world
}

/// An engine-only `App` so the router can be exercised without a real app. Its
/// seed makes one described room with a player avatar in it, `choose_actor`
/// selects that avatar, `look` echoes the room description, and the admin table
/// holds a capability-gated `poke`.
fn test_app() -> App {
    fn seed(world: &mut World, _operator: Option<AccountId>) -> Result<(), String> {
        let room = {
            let mut b = EntityBuilder::new();
            b.add(Locus);
            b.add(Description("a test chamber".into()));
            world.spawn(b).unwrap()
        };
        let avatar = {
            let mut b = EntityBuilder::new();
            b.add(Avatar);
            b.add(Description("a tester".into()));
            world.spawn(b).unwrap()
        };
        world.move_entity(avatar, room).unwrap();
        Ok(())
    }

    fn choose_actor(world: &World, _account: Option<AccountId>) -> Option<EntityId> {
        world
            .query::<(&Id, &Avatar)>()
            .iter()
            .next()
            .map(|(id, _)| id.0)
    }

    fn look(ctx: &mut Ctx, _args: &str) {
        let text = ctx
            .world
            .enclosing_locus(ctx.actor())
            .and_then(|r| ctx.world.get::<Description>(r).map(|d| d.0.clone()))
            .unwrap_or_else(|| "nowhere".into());
        ctx.emit_self(EventKind::Narration, text);
    }

    fn poke(ctx: &mut Ctx, _args: &str) {
        ctx.emit_self(EventKind::Feedback, "poked");
    }

    fn affordances(
        world: &World,
        _caps: &CapRegistry,
    ) -> Result<AffordanceRegistry, RegistryError> {
        let mut builder = AffordanceRegistryBuilder::new(StateRegistry::new());
        builder.register(
            AffordanceSchema::guaranteed(
                AffordanceId::new("ping").expect("static affordance id"),
                "Ping",
                Vec::new(),
                Vec::new(),
                Vec::new(),
                Gate::Open,
                Resolution::Deterministic,
            ),
            |_, _| HandlerOutcome::committed(ActionResults::empty()),
        )?;
        builder.register(
            AffordanceSchema::guaranteed(
                AffordanceId::new("hidden").expect("static affordance id"),
                "Hidden",
                Vec::new(),
                Vec::new(),
                Vec::new(),
                Gate::Open,
                Resolution::Deterministic,
            ),
            |_, _| HandlerOutcome::committed(ActionResults::empty()),
        )?;
        builder.build(world)
    }

    fn offers(_ctx: &InteractionCtx<'_>, _clicked: EntityId) -> Vec<OfferProposal> {
        vec![OfferProposal::new(
            PartialAction::new(
                AffordanceId::new("ping").expect("static affordance id"),
                Vec::new(),
            ),
            Vec::new(),
        )]
    }

    fn validate(_ctx: &InteractionCtx<'_>, action: &Action) -> Result<(), String> {
        (action.affordance().as_str() == "ping")
            .then_some(())
            .ok_or_else(|| "not exposed".into())
    }

    let mut commands = CommandTable::new();
    commands.register("look", Gate::Open, look);
    let mut caps = CapRegistry::new();
    let poke_cap = caps.register("poke");
    let mut admin = CommandTable::new();
    admin.register("poke", Gate::Cap(poke_cap), poke);
    App {
        commands,
        admin,
        seed,
        choose_actor,
        systems: vec![],
        register: |_| {},
        affordances,
        caps: Arc::new(caps),
        settings: Default::default(),
        login_veto: |_| Ok(()),
        decode_cold: |_| Ok(String::new()),
        // Echo the resolved actor so a lookup test can assert `@play` resolution.
        snapshot: |_, actor| musce_proto::SnapshotData {
            root: WireId(0),
            actor: WireId(actor.0),
            entities: Vec::new(),
        },
        interactions: crate::InteractionPolicy {
            can_reference: |ctx, entity| ctx.actor() == entity,
            offers,
            validate,
            ..crate::InteractionPolicy::none()
        },
    }
}

fn client_caps() -> Capabilities {
    Capabilities {
        structured_output: false,
        color: false,
        line_mode_only: true,
        size: None,
    }
}

fn loopback() -> Option<SocketAddr> {
    Some("127.0.0.1:9000".parse().unwrap())
}

fn connect_from(d: &mut Dispatch, world: &mut World, id: ConnectionId, peer: Option<SocketAddr>) {
    d.handle(
        Incoming {
            connection: id,
            input: Input::Connected {
                caps: client_caps(),
                security: musce_proto::ConnectionSecurity::plaintext(
                    peer,
                    musce_proto::TransportKind::RawTcp,
                ),
            },
        },
        world,
        &mut |_| {},
    );
}

fn connect(d: &mut Dispatch, world: &mut World, id: ConnectionId) {
    connect_from(d, world, id, loopback());
}

/// Drive one line and collect the connection-facing output.
fn line(d: &mut Dispatch, world: &mut World, id: ConnectionId, s: &str) -> Vec<Outgoing> {
    let mut out = Vec::new();
    d.handle(
        Incoming {
            connection: id,
            input: Input::Client(ClientMsg::Line { line: s.into() }),
        },
        world,
        &mut |o| out.push(o),
    );
    out
}

/// Drive one lookup and collect the connection-facing output.
fn lookup(d: &mut Dispatch, world: &mut World, id: ConnectionId, q: Lookup) -> Vec<Outgoing> {
    let mut out = Vec::new();
    d.handle(
        Incoming {
            connection: id,
            input: Input::Client(ClientMsg::Lookup(q)),
        },
        world,
        &mut |o| out.push(o),
    );
    out
}

/// Drive one `Perform` message and collect connection-facing output.
fn perform(d: &mut Dispatch, world: &mut World, id: ConnectionId, p: Perform) -> Vec<Outgoing> {
    let mut out = Vec::new();
    d.handle(
        Incoming {
            connection: id,
            input: Input::Client(ClientMsg::Perform(p)),
        },
        world,
        &mut |o| out.push(o),
    );
    out
}

/// Drive one line and return the host ops it raised (dropping the output).
fn ops(d: &mut Dispatch, world: &mut World, id: ConnectionId, s: &str) -> Vec<HostOp> {
    d.handle(
        Incoming {
            connection: id,
            input: Input::Client(ClientMsg::Line { line: s.into() }),
        },
        world,
        &mut |_| {},
    )
}

/// Bind a connection to a fresh superuser account, simulating a completed login
/// (the account task normally hands this back as an `Authenticated` outcome).
fn bind_su(d: &mut Dispatch, id: ConnectionId) {
    d.floor.bind(
        id,
        Authorization {
            account: AccountId::generate(),
            caps: CapSet::new(),
            su: true,
        },
    );
}

/// Bind a connection to a fresh plain account holding exactly `cap`.
fn bind_capped(d: &mut Dispatch, id: ConnectionId, cap: CapId) {
    d.floor.bind(
        id,
        Authorization {
            account: AccountId::generate(),
            caps: [cap].into_iter().collect(),
            su: false,
        },
    );
}

fn conn_texts(out: &[Outgoing]) -> Vec<String> {
    out.iter()
        .filter_map(|o| match o {
            Outgoing {
                output: Output::Server(ServerMsg::Event { text, .. }),
                ..
            } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

/// The `@`-namespace still reaches the floor: connect then `@quit` closes.
#[test]
fn at_command_routes_to_floor() {
    let mut world = test_world();
    let mut d = Dispatch::new(test_app(), &world).unwrap();
    let id = ConnectionId(1);
    connect(&mut d, &mut world, id);

    let out = line(&mut d, &mut world, id, "@quit");
    assert!(
        out.iter()
            .any(|o| matches!(o, Outgoing { to: c, output: Output::Close } if *c == id))
    );
}

/// A bare command before `@play` reports having no character.
#[test]
fn bare_without_actor_reports_no_character() {
    let mut world = test_world();
    let mut d = Dispatch::new(test_app(), &world).unwrap();
    let id = ConnectionId(1);
    connect(&mut d, &mut world, id);

    let out = line(&mut d, &mut world, id, "look");
    assert!(matches!(
        out.as_slice(),
        [Outgoing {
            output: Output::Server(ServerMsg::Event {
                kind: EventKind::Feedback,
                ..
            }),
            ..
        }]
    ));
}

/// End to end through the router: `@play` then a bare command acts through the
/// injected app's table against its seeded world.
#[test]
fn play_then_bare_command_acts_through_the_game() {
    let app = test_app();
    let mut world = test_world();
    (app.seed)(&mut world, None).unwrap();
    let mut d = Dispatch::new(app, &world).unwrap();
    let id = ConnectionId(1);
    connect(&mut d, &mut world, id);

    line(&mut d, &mut world, id, "@play");
    let out = line(&mut d, &mut world, id, "look");
    assert!(
        conn_texts(&out)
            .iter()
            .any(|t| t.contains("a test chamber"))
    );
}

/// A lookup before `@play` has no actor to read from: no reply, and the
/// same `@play` hint a bare command gets.
#[test]
fn a_lookup_without_a_character_is_refused_with_a_play_hint() {
    let mut world = test_world();
    let mut d = Dispatch::new(test_app(), &world).unwrap();
    let id = ConnectionId(1);
    connect(&mut d, &mut world, id);

    let out = lookup(&mut d, &mut world, id, Lookup::Snapshot);
    assert!(
        out.iter().all(|o| !matches!(
            o,
            Outgoing {
                output: Output::Server(ServerMsg::Snapshot(_)),
                ..
            }
        )),
        "no reply without a character"
    );
    assert!(conn_texts(&out).iter().any(|t| t.contains("@play")));
}

/// A snapshot lookup after `@play` replies for the resolved actor: the router
/// resolved the connection's character to its avatar and handed it to the app's
/// snapshot seam.
#[test]
fn a_snapshot_lookup_replies_for_the_played_actor() {
    let app = test_app();
    let mut world = test_world();
    (app.seed)(&mut world, None).unwrap();
    let mut d = Dispatch::new(app, &world).unwrap();
    let id = ConnectionId(1);
    connect(&mut d, &mut world, id);
    line(&mut d, &mut world, id, "@play");

    let out = lookup(&mut d, &mut world, id, Lookup::Snapshot);
    let avatar = world
        .query::<(&Id, &Avatar)>()
        .iter()
        .next()
        .map(|(id, _)| id.0)
        .unwrap();
    let reply = out
        .iter()
        .find_map(|o| match o {
            Outgoing {
                output: Output::Server(ServerMsg::Snapshot(data)),
                ..
            } => Some(data),
            _ => None,
        })
        .expect("a snapshot reply");
    assert_eq!(reply.actor, WireId(avatar.0));
}

/// An offers lookup echoes the clicked id (host-set, so the client can match the
/// reply to its lookup) and carries the app policy's offers.
#[test]
fn an_offers_lookup_echoes_the_clicked_id_and_carries_the_offers() {
    let app = test_app();
    let mut world = test_world();
    (app.seed)(&mut world, None).unwrap();
    let mut d = Dispatch::new(app, &world).unwrap();
    let id = ConnectionId(1);
    connect(&mut d, &mut world, id);
    line(&mut d, &mut world, id, "@play");
    let clicked_id = world
        .query::<(&Id, &Avatar)>()
        .iter()
        .next()
        .map(|(id, _)| WireId(id.0.0))
        .unwrap();

    let out = lookup(
        &mut d,
        &mut world,
        id,
        Lookup::Offers {
            clicked: clicked_id,
        },
    );
    let (clicked, offers) = out
        .iter()
        .find_map(|o| match o {
            Outgoing {
                output: Output::Server(ServerMsg::Offers { clicked, offers }),
                ..
            } => Some((*clicked, offers)),
            _ => None,
        })
        .expect("an offers reply");
    assert_eq!(clicked, clicked_id);
    assert_eq!(offers.len(), 1);
    assert_eq!(offers[0].affordance, "ping");
    assert!(matches!(offers[0].status, WireOfferStatus::Available));
}

/// A `Perform` message before `@play` has no actor to act through: the same `@play`
/// hint a bare command gets, and nothing routed to the seam.
#[test]
fn a_perform_without_a_character_is_refused_with_a_play_hint() {
    let mut world = test_world();
    let mut d = Dispatch::new(test_app(), &world).unwrap();
    let id = ConnectionId(1);
    connect(&mut d, &mut world, id);

    let out = perform(
        &mut d,
        &mut world,
        id,
        Perform {
            affordance: "ping".into(),
            inputs: Vec::new(),
        },
    );
    assert!(conn_texts(&out).iter().any(|t| t.contains("@play")));
}

/// A `Perform` message after `@play` is validated by the app policy, run by
/// the canonical performer, and acknowledged with typed results.
#[test]
fn a_perform_executes_through_the_canonical_registry() {
    let app = test_app();
    let mut world = test_world();
    (app.seed)(&mut world, None).unwrap();
    let mut d = Dispatch::new(app, &world).unwrap();
    let id = ConnectionId(1);
    connect(&mut d, &mut world, id);
    line(&mut d, &mut world, id, "@play");

    let out = perform(
        &mut d,
        &mut world,
        id,
        Perform {
            affordance: "ping".into(),
            inputs: Vec::new(),
        },
    );
    assert!(
        matches!(
            out.as_slice(),
            [Outgoing { output: Output::Server(ServerMsg::Performed(Performed { affordance, results })), .. }]
                if affordance == "ping" && results.is_empty()
        ),
        "got: {out:?}"
    );
}

#[test]
fn a_registered_but_unexposed_affordance_is_refused_by_app_policy() {
    let app = test_app();
    let mut world = test_world();
    (app.seed)(&mut world, None).unwrap();
    let mut dispatch = Dispatch::new(app, &world).unwrap();
    let id = ConnectionId(1);
    connect(&mut dispatch, &mut world, id);
    line(&mut dispatch, &mut world, id, "@play");

    let out = perform(
        &mut dispatch,
        &mut world,
        id,
        Perform {
            affordance: "hidden".into(),
            inputs: Vec::new(),
        },
    );
    assert!(conn_texts(&out).iter().any(|text| text == "not exposed"));
    assert!(out.iter().all(|outgoing| !matches!(
        outgoing,
        Outgoing {
            output: Output::Server(ServerMsg::Performed(_)),
            ..
        }
    )));
}

/// `App.systems` is a `Vec`, so the pipeline runs every registered system in
/// one tick. Two distinct systems each leave a mark; both present proves both ran.
#[test]
fn run_systems_runs_every_registered_system() {
    use musce_action::SystemCtx;
    use std::time::SystemTime;

    musce_core::marker!(MarkA, "mark_a");
    musce_core::marker!(MarkB, "mark_b");

    fn add_a(ctx: &mut SystemCtx) {
        let mut b = EntityBuilder::new();
        b.add(MarkA);
        ctx.world.spawn(b).unwrap();
    }
    fn add_b(ctx: &mut SystemCtx) {
        let mut b = EntityBuilder::new();
        b.add(MarkB);
        ctx.world.spawn(b).unwrap();
    }

    let app = App {
        commands: CommandTable::new(),
        admin: CommandTable::new(),
        seed: |_, _| Ok(()),
        choose_actor: |_, _| None,
        systems: vec![add_a, add_b],
        register: |_| {},
        affordances: |world, _| AffordanceRegistry::empty(world),
        caps: Arc::new(CapRegistry::new()),
        settings: Default::default(),
        login_veto: |_| Ok(()),
        decode_cold: |_| Ok(String::new()),
        snapshot: |_, _| musce_proto::SnapshotData {
            root: WireId(0),
            actor: WireId(0),
            entities: Vec::new(),
        },
        interactions: crate::InteractionPolicy::none(),
    };
    let mut world = World::new();
    world.register_component::<MarkA>();
    world.register_component::<MarkB>();
    let mut dispatch = Dispatch::new(app, &world).unwrap();
    let ctx = TickCtx {
        tick: 1,
        now: SystemTime::UNIX_EPOCH,
    };

    dispatch.run_systems(&mut world, &ctx, &mut |_| {});

    assert_eq!(world.query::<&MarkA>().iter().count(), 1);
    assert_eq!(world.query::<&MarkB>().iter().count(), 1);
}

use super::*;
use musce_action::{Audience, Event, Present, RenderNode, Settings, StagedEvent};
use musce_core::Controls;
use musce_proto::CredentialKind;

fn session() -> (World, Dispatch, ConnectionId) {
    let app = test_app();
    let mut world = test_world();
    (app.seed)(&mut world, None).unwrap();
    let mut d = Dispatch::new(app, &world).unwrap();
    let id = ConnectionId(1);
    connect(&mut d, &mut world, id);
    line(&mut d, &mut world, id, "@play");
    (world, d, id)
}

fn disconnect(d: &mut Dispatch, world: &mut World, connection: ConnectionId) {
    let ops = d.handle(
        Incoming {
            connection,
            input: Input::Disconnected,
        },
        world,
        &mut |o| panic!("unexpected disconnect output: {o:?}"),
    );
    assert!(ops.is_empty());
}

fn ping() -> Perform {
    Perform {
        affordance: "ping".into(),
        inputs: Vec::new(),
    }
}

#[test]
fn quit_preserves_only_writes_accepted_before_it() {
    let (mut world, mut d, id) = session();
    d.app.commands.register("write", Gate::Open, |ctx, key| {
        ctx.cold_write(key, Vec::new());
    });

    let mut batch = ops(&mut d, &mut world, id, "write before");
    let out = line(&mut d, &mut world, id, "@quit");
    batch.extend(ops(&mut d, &mut world, id, "write after"));
    assert!(matches!(
        batch.as_slice(),
        [HostOp::Cold(conn, writes)] if *conn == id
            && matches!(writes.as_slice(), [ColdOp::Write { key, .. }] if key == "before")
    ));
    assert_eq!(conn_texts(&out), ["Goodbye."]);
    assert_eq!(out.len(), 2);
    assert!(out.iter().all(|o| o.to == id));
    assert!(matches!(out[1].output, Output::Close));
    assert!(!d.floor.is_live(id));
    disconnect(&mut d, &mut world, id);
}

#[test]
fn quit_discards_waiting_commands_before_transport_disconnect() {
    let (mut world, mut d, id) = session();
    perform(&mut d, &mut world, id, ping());
    assert!(line(&mut d, &mut world, id, "look").is_empty());
    assert_eq!(d.queues[&id].len(), 1);

    line(&mut d, &mut world, id, "@quit");
    assert!(!d.queues.contains_key(&id));
    assert!(line(&mut d, &mut world, id, "@who").is_empty());
    let ops = d.start_tick(&mut world, &mut |o| panic!("output after quit: {o:?}"));
    assert!(ops.is_empty());
}

#[test]
fn losing_the_character_ends_control_even_when_the_puppet_survives() {
    let (mut world, mut d, id) = session();
    let character = d.floor.character_of(id).unwrap();
    let puppet = world.spawn(EntityBuilder::new()).unwrap();
    world.relate::<Controls>(puppet, character).unwrap();
    world.set_focus(character, puppet).unwrap();
    assert_eq!(
        d.floor.audience_index(&world).bindings().next(),
        Some((id, puppet))
    );
    d.app
        .commands
        .register("act", Gate::Open, |_, _| panic!("bare command"));
    d.app
        .commands
        .register_cancel("stop", |_, _| panic!("cancel"));
    d.app
        .admin
        .register("check", Gate::Open, |_, _| panic!("admin command"));
    perform(&mut d, &mut world, id, ping());
    for _ in 0..2 {
        assert!(line(&mut d, &mut world, id, "act").is_empty());
    }

    world.despawn(character);
    assert!(world.contains(puppet));
    assert_eq!(d.floor.audience_index(&world).bindings().next(), None);
    d.app.snapshot = |_, _| panic!("snapshot");
    d.app.interactions.can_reference = |_, _| panic!("offers");
    d.app.interactions.validate = |_, _| panic!("perform");

    let mut out = Vec::new();
    d.start_tick(&mut world, &mut |o| out.push(o));
    let replies = conn_texts(&out);
    assert!(replies[0].contains("@play"));
    assert_eq!(replies[1..], ["Dropped 1 waiting command."]);
    assert!(!d.queues.contains_key(&id));

    let clicked = WireId(puppet.0);
    for out in [
        lookup(&mut d, &mut world, id, Lookup::Snapshot),
        lookup(&mut d, &mut world, id, Lookup::Offers { clicked }),
        line(&mut d, &mut world, id, "@check"),
        line(&mut d, &mut world, id, "stop"),
        perform(&mut d, &mut world, id, ping()),
    ] {
        assert_eq!(out.len(), 1);
        assert!(conn_texts(&out)[0].contains("@play"), "{out:?}");
    }
}

#[test]
fn a_late_grant_updates_the_target_without_replying_to_the_departed_admin() {
    let (mut world, mut d, admin) = session();
    let target = ConnectionId(2);
    connect(&mut d, &mut world, target);
    let account = AccountId::generate();
    let cap = d.app.caps.resolve("poke").unwrap();
    d.floor.bind(
        target,
        Authorization {
            account,
            caps: CapSet::new(),
            su: false,
        },
    );
    disconnect(&mut d, &mut world, admin);
    d.apply_account_outcome(
        AccountOutcome {
            conn: admin,
            line: "Granted.".into(),
            accepted: true,
            response: AccountResponse::Event,
            effect: AccountEffect::Refresh(Authorization {
                account,
                caps: [cap].into_iter().collect(),
                su: false,
            }),
        },
        &mut |o| panic!("unexpected reply: {o:?}"),
    );
    assert!(d.floor.verdict_of(target).permits(cap));
}

#[test]
fn a_late_password_change_only_notifies_the_remaining_session() {
    let (mut world, mut d, changer) = session();
    let peer = ConnectionId(2);
    connect(&mut d, &mut world, peer);
    let account = AccountId::generate();
    for id in [changer, peer] {
        d.floor.bind(
            id,
            Authorization {
                account,
                caps: CapSet::new(),
                su: true,
            },
        );
    }
    disconnect(&mut d, &mut world, changer);
    let mut out = Vec::new();
    d.apply_account_outcome(
        AccountOutcome {
            conn: changer,
            line: "Password changed.".into(),
            accepted: true,
            response: AccountResponse::Credential(CredentialKind::ChangePassword),
            effect: AccountEffect::PasswordChanged(account),
        },
        &mut |o| out.push(o),
    );
    assert!(!d.floor.verdict_of(peer).is_su());
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].to, peer);
    assert!(conn_texts(&out)[0].contains("Log in again"));
}

#[test]
fn direct_text_and_views_reach_only_live_connections_even_before_play() {
    struct Notice;
    impl Present for Notice {
        fn render(&self, _: &Settings) -> RenderNode {
            RenderNode::Text("view".into())
        }
    }

    let (mut world, mut d, gone) = session();
    disconnect(&mut d, &mut world, gone);
    let live = ConnectionId(2);
    connect(&mut d, &mut world, live);
    d.app.systems.push(|ctx| {
        for to in [ConnectionId(1), ConnectionId(2)] {
            let text = Event::to_connection(to, EventKind::Feedback, "text");
            let view = Event::present(Audience::Connection(to), EventKind::Feedback, Notice);
            ctx.world_and_out()
                .1
                .extend([StagedEvent::new(text), StagedEvent::new(view)]);
        }
    });
    let mut out = Vec::new();
    let tick = TickCtx {
        tick: 1,
        now: std::time::SystemTime::UNIX_EPOCH,
    };
    d.run_systems(&mut world, &tick, &mut |o| out.push(o));
    assert_eq!(conn_texts(&out), ["text", "view"]);
    assert!(out.iter().all(|o| o.to == live));
}

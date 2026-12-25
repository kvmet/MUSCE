use super::*;

#[test]
fn guests_can_change_and_reset_preferences_before_play() {
    let mut world = test_world();
    let mut d = Dispatch::new(test_app(), &world).unwrap();
    let a = ConnectionId(1);
    let b = ConnectionId(2);
    connect(&mut d, &mut world, a);
    connect(&mut d, &mut world, b);
    let mut ask = |id, command: &str| {
        let out = line(&mut d, &mut world, id, command);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].to, id);
        conn_texts(&out).pop().unwrap()
    };
    assert!(ask(a, "@help").contains("@settings"));
    assert!(ask(a, "@settings").contains("screenreader: off (default)"));
    assert!(ask(a, "@settings screenreader on").contains("on (temporary)"));
    for bad in [
        "screenreader bogus",
        "screenreader off extra",
        "unknown",
        "reset",
        "reset screenreader more",
    ] {
        assert!(!ask(a, &format!("@settings {bad}")).contains("(temporary)"));
    }
    assert!(ask(a, "@settings screenreader").contains("on (temporary)"));
    assert!(ask(b, "@settings").contains("off (default)"));
    assert!(ask(a, "@settings reset screenreader").contains("off (default)"));
}

use crate::accounts::{Login, account_task};
use musce_action::{Present, RenderNode, SCREENREADER, Setting, Settings};
use musce_persistence::{AccountStore, WorldStore};

fn login(
    d: &mut Dispatch,
    conn: ConnectionId,
    account: AccountId,
    rows: &[(&str, &str)],
) -> String {
    let mut out = Vec::new();
    d.apply_account_outcome(
        AccountOutcome {
            conn,
            line: "Logged in.".into(),
            accepted: true,
            response: AccountResponse::Event,
            effect: AccountEffect::Authentication(Some(Login {
                authz: Authorization {
                    account,
                    caps: CapSet::default(),
                    su: false,
                },
                preferences: rows
                    .iter()
                    .map(|(k, v)| (k.to_string(), v.to_string()))
                    .collect(),
            })),
        },
        &mut |o| out.push(o),
    );
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].to, conn);
    conn_texts(&out).pop().unwrap()
}

fn edit(d: &mut Dispatch, world: &mut World, conn: ConnectionId, cmd: &str) -> AccountOp {
    let mut raised = ops(d, world, conn, cmd);
    assert_eq!(raised.len(), 1);
    let HostOp::Account(op) = raised.pop().unwrap() else {
        panic!()
    };
    op
}

async fn save(store: &WorldStore, op: AccountOp) -> AccountOutcome {
    let (tx, rx) = tokio::sync::mpsc::channel(1);
    tx.try_send(op).unwrap();
    drop(tx);
    let (results, replies) = crossbeam_channel::unbounded();
    account_task(store.clone(), Default::default(), |_| Ok(()), rx, results).await;
    replies.try_recv().unwrap()
}

#[tokio::test]
async fn saves_refresh_all_sessions_even_after_a_switch_or_disconnect() {
    let store = WorldStore::connect("sqlite::memory:", "test", 1)
        .await
        .unwrap();
    store.accounts_init().await.unwrap();
    let account = musce_auth::Account::new("alice".parse().unwrap());
    store.account_upsert(&account).await.unwrap();
    let mut world = test_world();
    let mut d = Dispatch::new(test_app(), &world).unwrap();
    let (a, b) = (ConnectionId(1), ConnectionId(2));
    for id in [a, b] {
        connect(&mut d, &mut world, id);
        login(&mut d, id, account.id, &[]);
    }
    let on = edit(&mut d, &mut world, a, "@settings screenreader on");
    let result = save(&store, on).await;
    assert!(result.accepted);
    assert!(!d.floor.settings(a).get(&SCREENREADER));
    login(&mut d, a, AccountId::generate(), &[]);
    d.apply_account_outcome(result, &mut |_| panic!("stale acknowledgement"));
    assert!(!d.floor.settings(a).get(&SCREENREADER));
    assert!(d.floor.settings(b).get(&SCREENREADER));

    login(&mut d, a, account.id, &[("screenreader", "on")]);
    let reset = edit(&mut d, &mut world, a, "@settings reset screenreader");
    d.floor.disconnect(a);
    d.apply_account_outcome(save(&store, reset).await, &mut |_| panic!("disconnected"));
    assert!(!d.floor.settings(b).get(&SCREENREADER));
    assert!(store.preferences(&account.id).await.unwrap().is_empty());
}

#[tokio::test]
async fn rejected_and_failed_saves_leave_active_preferences_intact() {
    let mut world = test_world();
    let mut d = Dispatch::new(test_app(), &world).unwrap();
    let id = ConnectionId(1);
    connect(&mut d, &mut world, id);
    login(&mut d, id, AccountId::generate(), &[("screenreader", "on")]);
    let store = WorldStore::connect("sqlite::memory:", "test", 1)
        .await
        .unwrap();
    let (cold, _) = tokio::sync::mpsc::channel(1);
    let (tx, _rx) = tokio::sync::mpsc::channel(1);
    tx.try_send(edit(&mut d, &mut world, id, "@settings screenreader on"))
        .unwrap();
    let full = ops(&mut d, &mut world, id, "@settings screenreader off");
    let mut out = Vec::new();
    crate::route_host_ops(full, &mut d, &cold, &tx, &mut |o| out.push(o));
    assert!(conn_texts(&out)[0].contains("busy"));
    let failed = save(
        &store,
        edit(&mut d, &mut world, id, "@settings reset screenreader"),
    )
    .await;
    assert!(!failed.accepted);
    d.apply_account_outcome(failed, &mut |o| out.push(o));
    assert!(conn_texts(&out)[1].contains("Could not save"));
    assert!(d.floor.settings(id).get(&SCREENREADER));
}

#[test]
fn overrides_survive_first_login_and_reauthentication_until_an_account_edit() {
    let mut world = test_world();
    let mut d = Dispatch::new(test_app(), &world).unwrap();
    let (a, b) = (ConnectionId(1), ConnectionId(2));
    let account = AccountId::generate();
    connect(&mut d, &mut world, a);
    connect(&mut d, &mut world, b);
    line(&mut d, &mut world, a, "@settings screenreader on");
    for _ in 0..2 {
        login(&mut d, a, account, &[("screenreader", "off")]);
        let reply = line(&mut d, &mut world, a, "@settings");
        assert!(conn_texts(&reply)[0].contains("on (temporary), account: off"));
    }
    login(&mut d, b, account, &[]);
    let change = d
        .app
        .settings
        .get("screenreader")
        .unwrap()
        .parse("off")
        .unwrap();
    d.floor.refresh_preference(account, &change);
    assert!(!d.floor.settings(a).get(&SCREENREADER));
    assert!(!d.floor.verdict_of(a).is_su());
    let change = d
        .app
        .settings
        .get("screenreader")
        .unwrap()
        .parse("on")
        .unwrap();
    d.floor.refresh_preference(account, &change);
    d.floor.end_sessions(account, Some(b));
    assert!(!d.floor.settings(a).get(&SCREENREADER));
    assert!(d.floor.settings(b).get(&SCREENREADER));
    login(&mut d, b, AccountId::generate(), &[]);
    assert!(!d.floor.settings(b).get(&SCREENREADER));
}

#[test]
fn unknown_keys_stay_private_and_malformed_values_are_reported_without_payloads() {
    let mut world = test_world();
    let mut d = Dispatch::new(test_app(), &world).unwrap();
    let id = ConnectionId(1);
    connect(&mut d, &mut world, id);
    let reply = login(
        &mut d,
        id,
        AccountId::generate(),
        &[("retired", "old"), ("screenreader", "broken")],
    );
    assert!(reply.contains("Invalid saved setting screenreader"));
    assert!(!reply.contains("broken") && !reply.contains("retired"));
    let list = conn_texts(&line(&mut d, &mut world, id, "@settings"));
    assert!(list[0].contains("off (default)") && !list[0].contains("retired"));
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Length {
    Short,
    Long,
}

static LENGTH: Setting<Length> = Setting::new(
    "length",
    Length::Short,
    "Choose short or long.",
    |s| match s {
        "short" => Some(Length::Short),
        "long" | "l" => Some(Length::Long),
        _ => None,
    },
    |v| match v {
        Length::Short => "short".into(),
        Length::Long => "long".into(),
    },
);

struct Report;
impl Present for Report {
    fn render(&self, settings: &Settings) -> RenderNode {
        RenderNode::Text(match settings.get(&LENGTH) {
            Length::Short => "short report".into(),
            Length::Long => "x".repeat(65537),
        })
    }
}

#[test]
fn app_settings_reach_the_command_and_each_recipient_independently() {
    let mut app = test_app();
    let mut registry = musce_action::SettingRegistry::default();
    registry.register(&LENGTH);
    app.settings = Arc::new(registry);
    app.commands.register("report", Gate::Open, |ctx, _| {
        assert!(ctx.settings().get(&LENGTH) == Length::Long);
        let to = musce_action::Audience::Entity(ctx.actor());
        let event = musce_action::Event::present(to, EventKind::Narration, Report);
        ctx.world_and_out()
            .1
            .push(musce_action::StagedEvent::new(event));
    });
    let mut world = test_world();
    (app.seed)(&mut world, None).unwrap();
    let mut d = Dispatch::new(app, &world).unwrap();
    let (a, b) = (ConnectionId(1), ConnectionId(2));
    connect(&mut d, &mut world, b);
    d.handle(
        Incoming {
            connection: a,
            input: Input::Connected {
                caps: Capabilities {
                    structured_output: true,
                    ..client_caps()
                },
                security: musce_proto::ConnectionSecurity::plaintext(
                    loopback(),
                    musce_proto::TransportKind::WebSocket,
                ),
            },
        },
        &mut world,
        &mut |_| {},
    );
    for id in [a, b] {
        line(&mut d, &mut world, id, "@play");
    }
    let reply = line(&mut d, &mut world, a, "@settings length l");
    assert!(conn_texts(&reply)[0].contains("long (temporary)"));
    let out = line(&mut d, &mut world, a, "report");
    assert_eq!(out.len(), 2);
    assert!(out.iter().any(|o| o.to == a && matches!(&o.output, Output::Server(ServerMsg::Event { kind: EventKind::Feedback, text, node: None }) if text.contains("too large"))));
    assert!(out.iter().any(|o| o.to == b && matches!(&o.output, Output::Server(ServerMsg::Event { kind: EventKind::Narration, text, node: None }) if text == "short report")));
}

#[test]
fn structure_and_screenreader_layout_are_independent_for_a_shared_body() {
    struct Greeting {
        public: String,
        private: String,
    }
    impl Present for Greeting {
        fn render(&self, settings: &Settings) -> RenderNode {
            assert_eq!(self.private, "hidden");
            let mut label = self.public.clone();
            if settings.get(&SCREENREADER) {
                label.push('.');
            }
            RenderNode::Heading(label)
        }
    }
    let mut app = test_app();
    app.commands.register("greet", Gate::Open, |ctx, _| {
        ctx.present_entity(
            ctx.actor(),
            EventKind::Narration,
            Greeting {
                public: "Red".into(),
                private: "hidden".into(),
            },
        );
    });
    let mut world = test_world();
    (app.seed)(&mut world, None).unwrap();
    let mut dispatch = Dispatch::new(app, &world).unwrap();
    for id in 0..4 {
        let conn = ConnectionId(id);
        let caps = Capabilities {
            structured_output: id >= 2,
            ..client_caps()
        };
        let security = musce_proto::ConnectionSecurity::plaintext(
            loopback(),
            musce_proto::TransportKind::WebSocket,
        );
        dispatch.handle(
            Incoming {
                connection: conn,
                input: Input::Connected { caps, security },
            },
            &mut world,
            &mut |_| {},
        );
        line(&mut dispatch, &mut world, conn, "@play");
        if id % 2 == 1 {
            let reply = line(&mut dispatch, &mut world, conn, "@settings screenreader on");
            assert!(matches!(
                reply[0].output,
                Output::Server(ServerMsg::Event { node: None, .. })
            ));
        }
    }
    let events = line(&mut dispatch, &mut world, ConnectionId(0), "greet");
    assert_eq!(events.len(), 4);
    for id in 0..4 {
        let event = events.iter().find(|ev| ev.to == ConnectionId(id)).unwrap();
        let Output::Server(ServerMsg::Event { text, node, .. }) = &event.output else {
            panic!()
        };
        let expected = if id % 2 == 1 { "Red." } else { "Red" };
        assert_eq!(text, expected);
        assert_eq!(
            *node,
            (id >= 2).then(|| RenderNode::Heading(expected.into()))
        );
    }
}

use super::*;
use musce_core::EntityBuilder;
use musce_core::{Controls, Description, EntityId, Id};
use musce_proto::Output;

musce_core::marker!(Avatar, "avatar");

fn test_world() -> World {
    let mut world = World::new();
    world.register_component::<Avatar>();
    world
}

fn loopback() -> ConnectionSecurity {
    ConnectionSecurity::plaintext(
        Some("127.0.0.1:9000".parse().unwrap()),
        TransportKind::RawTcp,
    )
}

fn untrusted() -> ConnectionSecurity {
    ConnectionSecurity::plaintext(None, TransportKind::RawTcp)
}

fn websocket_loopback() -> ConnectionSecurity {
    ConnectionSecurity::plaintext(
        Some("127.0.0.1:9000".parse().unwrap()),
        TransportKind::WebSocket,
    )
}

fn first_player_choose(world: &World, _account: Option<AccountId>) -> Option<EntityId> {
    world
        .query::<(&Id, &Avatar)>()
        .iter()
        .next()
        .map(|(id, _)| id.0)
}

fn authenticated_player_choose(world: &World, account: Option<AccountId>) -> Option<EntityId> {
    account.and_then(|account| first_player_choose(world, Some(account)))
}

fn spawn_avatar(world: &mut World) -> EntityId {
    let mut b = EntityBuilder::new();
    b.add(Avatar);
    b.add(Description("a tester".into()));
    world.spawn(b).unwrap()
}

/// Drive one account command, returning both the connection output and the ops
/// it raised.
fn cmd(
    s: &mut Sessions,
    world: &World,
    id: ConnectionId,
    rest: &str,
) -> (Vec<Outgoing>, Vec<AccountOp>) {
    let mut out = Vec::new();
    let mut ops = Vec::new();
    s.account_command(id, rest, world, first_player_choose, &mut ops, &mut |o| {
        out.push(o)
    });
    (out, ops)
}

fn su_authz() -> Authorization {
    Authorization {
        account: AccountId::generate(),
        caps: CapSet::new(),
        su: true,
    }
}

#[test]
fn connect_greets() {
    let mut s = Sessions::default();
    let id = ConnectionId(1);
    let mut out = Vec::new();
    s.connect(id, untrusted(), Capabilities::default(), &mut |o| {
        out.push(o)
    });
    assert!(matches!(
        out.as_slice(),
        [Outgoing { to: c, output: Output::Server(ServerMsg::Event { kind: EventKind::System, .. }) }] if *c == id
    ));
    assert!(s.is_live(id));
}

#[test]
fn quit_says_goodbye_closes_and_ends_the_session() {
    let mut s = Sessions::default();
    let world = test_world();
    let id = ConnectionId(7);
    s.connect(id, untrusted(), Capabilities::default(), &mut |_| {});
    let (out, _) = cmd(&mut s, &world, id, "quit");
    assert!(matches!(
        out.as_slice(),
        [Outgoing { to, output: Output::Server(ServerMsg::Event { kind: EventKind::Feedback, text, .. }) },
         Outgoing { to: closed, output: Output::Close }]
            if *to == id && *closed == id && text == "Goodbye."
    ));
    assert!(!s.is_live(id));
}

#[test]
fn play_attaches_through_the_injected_policy() {
    let mut s = Sessions::default();
    let mut world = test_world();
    let avatar = spawn_avatar(&mut world);
    let id = ConnectionId(3);
    s.connect(id, untrusted(), Capabilities::default(), &mut |_| {});
    cmd(&mut s, &world, id, "play");
    assert_eq!(s.character_of(id), Some(avatar));
    assert!(s.audience_index(&world).conns_for(avatar).any(|c| c == id));
}

#[test]
fn play_refuses_a_missing_character() {
    let (mut sessions, id) = bound_session(loopback());
    let mut out = Vec::new();
    sessions.account_command(
        id,
        "play",
        &test_world(),
        |_, _| Some(EntityId(9999)),
        &mut Vec::new(),
        &mut |event| out.push(event),
    );
    assert_eq!(sessions.character_of(id), None);
    assert_eq!(conn_texts(&out), ["There is no character to play yet."]);
}

#[test]
fn play_passes_the_authenticated_account_to_app_policy() {
    let mut sessions = Sessions::default();
    let mut world = test_world();
    let avatar = spawn_avatar(&mut world);
    let conn = ConnectionId(4);
    sessions.connect(conn, loopback(), Capabilities::default(), &mut |_| {});

    let mut out = Vec::new();
    let mut ops = Vec::new();
    sessions.account_command(
        conn,
        "play",
        &world,
        authenticated_player_choose,
        &mut ops,
        &mut |event| out.push(event),
    );
    assert_eq!(sessions.character_of(conn), None, "guest has no character");

    sessions.bind(conn, su_authz());
    sessions.account_command(
        conn,
        "play",
        &world,
        authenticated_player_choose,
        &mut ops,
        &mut |event| out.push(event),
    );
    assert_eq!(sessions.character_of(conn), Some(avatar));
}

#[test]
fn unknown_at_command_is_unhandled_and_silent() {
    let mut s = Sessions::default();
    let world = test_world();
    let id = ConnectionId(2);
    s.connect(id, untrusted(), Capabilities::default(), &mut |_| {});
    let mut out = Vec::new();
    let mut ops = Vec::new();
    let handled = s.account_command(
        id,
        "bogus",
        &world,
        first_player_choose,
        &mut ops,
        &mut |o| out.push(o),
    );
    assert!(!handled);
    assert!(out.is_empty() && ops.is_empty());
}

#[test]
fn login_raises_an_auth_op_with_username_and_password() {
    let mut s = Sessions::default();
    let world = test_world();
    let id = ConnectionId(1);
    s.connect(id, loopback(), Capabilities::default(), &mut |_| {});
    let (_, ops) = cmd(&mut s, &world, id, "login builder secret");
    assert!(matches!(
        ops.as_slice(),
        [AccountOp::Authenticate { username, password: pw, .. }]
            if username.as_str() == "builder" && pw == "secret"
    ));
    assert!(s.is_pending(id));
}

#[test]
fn typed_login_preserves_password_spaces_and_folds_username_case() {
    let mut sessions = Sessions::default();
    let id = ConnectionId(1);
    sessions.connect(
        id,
        websocket_loopback(),
        Capabilities::default(),
        &mut |_| {},
    );
    let mut ops = Vec::new();
    sessions.credentials(
        id,
        CredentialOp::Login {
            username: "Builder".into(),
            password: musce_proto::Secret::new("  two words  "),
        },
        &mut ops,
        &mut |_| {},
    );
    assert!(matches!(
        ops.as_slice(),
        [AccountOp::Authenticate {
            username,
            password,
            response: AccountResponse::Credential(CredentialKind::Login),
            ..
        }] if username.as_str() == "builder" && password == "  two words  "
    ));
    assert!(sessions.is_pending(id));
}

#[test]
fn typed_login_rejects_oversized_credentials_before_queueing() {
    let mut sessions = Sessions::new(CredentialLimits { password_bytes: 8 }, Default::default());
    let id = ConnectionId(1);
    sessions.connect(
        id,
        websocket_loopback(),
        Capabilities::default(),
        &mut |_| {},
    );
    let mut ops = Vec::new();
    let mut out = Vec::new();
    sessions.credentials(
        id,
        CredentialOp::Login {
            username: "x".repeat(Username::MAX_BYTES + 1),
            password: musce_proto::Secret::new("secret"),
        },
        &mut ops,
        &mut |message| out.push(message),
    );
    assert!(ops.is_empty());
    assert!(!sessions.is_pending(id));
    assert!(matches!(
        out.as_slice(),
        [Outgoing { to: target, output: Output::Server(ServerMsg::Credentials(CredentialReply { accepted: false, .. })) }] if *target == id
    ));

    out.clear();
    sessions.credentials(
        id,
        CredentialOp::Login {
            username: "ok".into(),
            password: musce_proto::Secret::new("123456789"),
        },
        &mut ops,
        &mut |message| out.push(message),
    );
    assert!(ops.is_empty());
    assert!(!sessions.is_pending(id));
    assert!(matches!(
        out.as_slice(),
        [Outgoing { to: target, output: Output::Server(ServerMsg::Credentials(CredentialReply { accepted: false, .. })) }] if *target == id
    ));
}

#[test]
fn login_requires_a_password_and_a_local_connection() {
    let mut s = Sessions::default();
    let world = test_world();

    // No password: refused with usage, no op, regardless of peer.
    let bare = ConnectionId(1);
    s.connect(bare, loopback(), Capabilities::default(), &mut |_| {});
    let (out, ops) = cmd(&mut s, &world, bare, "login builder");
    assert!(ops.is_empty() && !s.is_pending(bare));
    assert!(
        conn_texts(&out)
            .iter()
            .any(|t| t.contains("@login <username> <password>"))
    );

    // Inline credentials are refused outside local raw TCP.
    let remote = ConnectionId(2);
    s.connect(remote, untrusted(), Capabilities::default(), &mut |_| {});
    let (out, ops) = cmd(&mut s, &world, remote, "login builder secret");
    assert!(ops.is_empty());
    assert!(!s.is_pending(remote));
    assert!(
        conn_texts(&out)
            .iter()
            .any(|text| text.contains("private credential form"))
    );
}

#[test]
fn account_admin_and_grant_require_the_operator() {
    let mut s = Sessions::default();
    let world = test_world();
    let id = ConnectionId(1);
    s.connect(id, loopback(), Capabilities::default(), &mut |_| {});

    // A guest (never bound to su) raises no op.
    let (_, ops) = cmd(&mut s, &world, id, "account new builder pw");
    assert!(ops.is_empty(), "a guest cannot create accounts");
    let (_, ops) = cmd(&mut s, &world, id, "grant builder build");
    assert!(ops.is_empty(), "a guest cannot grant");

    // Bound to su, the ops flow.
    s.bind(id, su_authz());
    let (_, ops) = cmd(&mut s, &world, id, "account new builder pw");
    assert!(matches!(
        ops.as_slice(),
        [AccountOp::Create { username, password, .. }] if username.as_str() == "builder" && password == "pw"
    ));
    let (_, ops) = cmd(&mut s, &world, id, "grant builder build");
    assert!(matches!(
        ops.as_slice(),
        [AccountOp::Grant { target, cap, add: true, .. }] if target.as_str() == "builder" && cap == "build"
    ));
}

#[test]
fn grant_and_revoke_refuse_a_word_after_the_capability() {
    let mut s = Sessions::default();
    let world = test_world();
    let id = ConnectionId(1);
    s.connect(id, loopback(), Capabilities::default(), &mut |_| {});
    s.bind(id, su_authz());

    for line in ["grant builder build admin", "revoke builder build admin"] {
        let (_, ops) = cmd(&mut s, &world, id, line);
        assert!(ops.is_empty(), "{line:?} raised an op");
    }
}

#[test]
fn password_change_raises_a_set_password_op_for_the_bound_account() {
    let mut s = Sessions::default();
    let world = test_world();
    let id = ConnectionId(1);
    s.connect(id, loopback(), Capabilities::default(), &mut |_| {});

    // Unauthenticated: refused, no op.
    let (out, ops) = cmd(&mut s, &world, id, "password old new");
    assert!(ops.is_empty() && !out.is_empty());
    assert!(conn_texts(&out).iter().any(|t| t.contains("Log in")));

    // Bound to an account: the op carries that account and both passwords.
    let authz = su_authz();
    let account = authz.account;
    s.bind(id, authz);
    let (_, ops) = cmd(&mut s, &world, id, "password set new");
    assert!(matches!(
        ops.as_slice(),
        [AccountOp::SetPassword { account: a, old, new, .. }]
            if *a == account && old == "set" && new == "new"
    ));

    // `@pw` is the same verb.
    let (_, ops) = cmd(&mut s, &world, id, "pw old new");
    assert!(matches!(ops.as_slice(), [AccountOp::SetPassword { .. }]));
}

#[test]
fn password_change_without_both_arguments_shows_usage() {
    let mut s = Sessions::default();
    let world = test_world();
    let id = ConnectionId(1);
    s.connect(id, loopback(), Capabilities::default(), &mut |_| {});
    s.bind(id, su_authz());

    let (out, ops) = cmd(&mut s, &world, id, "password only-old");
    assert!(ops.is_empty(), "a missing new password raises no op");
    assert!(
        conn_texts(&out)
            .iter()
            .any(|t| t.contains("@password <old> <new>"))
    );
}

#[test]
fn bind_caches_authorization_and_clears_pending() {
    let mut s = Sessions::default();
    let id = ConnectionId(1);
    s.connect(id, loopback(), Capabilities::default(), &mut |_| {});
    // Simulate an in-flight auth, then a completed one.
    s.map.get_mut(&id).unwrap().pending_auth = true;
    s.bind(id, su_authz());
    assert!(!s.is_pending(id));
    assert!(
        s.verdict_of(id).is_su(),
        "the cached authorization is in force"
    );
}

#[test]
fn refresh_updates_every_session_on_that_account() {
    let mut s = Sessions::default();
    let a = ConnectionId(1);
    let b = ConnectionId(2);
    s.connect(a, loopback(), Capabilities::default(), &mut |_| {});
    s.connect(b, loopback(), Capabilities::default(), &mut |_| {});
    let authz = su_authz();
    let account = authz.account;
    s.bind(a, authz);
    // b binds to the same account.
    s.bind(
        b,
        Authorization {
            account,
            caps: CapSet::new(),
            su: false,
        },
    );

    // Refresh that account to su: both sessions on it update.
    s.refresh(Authorization {
        account,
        caps: CapSet::new(),
        su: true,
    });
    assert!(s.verdict_of(a).is_su());
    assert!(s.verdict_of(b).is_su());
}

#[test]
fn quell_toggles_suppression() {
    // Observed through the verdict: an su session quelled drops to guest, and
    // un-quelling restores su.
    let mut s = Sessions::default();
    let world = test_world();
    let id = ConnectionId(1);
    s.connect(id, loopback(), Capabilities::default(), &mut |_| {});
    s.bind(id, su_authz());
    assert!(s.verdict_of(id).is_su());
    cmd(&mut s, &world, id, "quell");
    assert!(!s.verdict_of(id).is_su(), "quelled su is not in force");
    cmd(&mut s, &world, id, "quell");
    assert!(s.verdict_of(id).is_su(), "un-quelled, su is back");
}

#[test]
fn actor_follows_focus_only_while_the_character_lives() {
    let (mut sessions, id) = bound_session(loopback());
    let mut world = test_world();
    let character = spawn_avatar(&mut world);
    let robot = spawn_avatar(&mut world);
    sessions.attach(id, character);
    assert_eq!(sessions.actor_of(&world, id), Some(character));
    world.relate::<Controls>(robot, character).unwrap();
    world.set_focus(character, robot).unwrap();
    assert_eq!(sessions.actor_of(&world, id), Some(robot));
    world.despawn(robot);
    assert_eq!(sessions.actor_of(&world, id), Some(character));
    world.despawn(character);
    assert_eq!(sessions.actor_of(&world, id), None);
    assert!(
        sessions
            .audience_index(&world)
            .conns_for(character)
            .next()
            .is_none()
    );
}

#[test]
fn load_rejects_dangling_focus_before_actor_resolution() {
    use musce_core::{EntityBlob, Json, LoadError, Map};

    let character = EntityId(1);
    let ghost = EntityId(9999);
    let mut data = Map::new();
    data.insert("id".into(), Json::from(1u64));
    data.insert("description".into(), Json::from("a pilot"));
    data.insert("focus".into(), Json::from(9999u64));

    let mut world = test_world();
    let error = world
        .load(
            &[EntityBlob {
                id: character,
                zone: None,
                data: Json::Object(data),
            }],
            10_000,
        )
        .unwrap_err();

    assert!(matches!(
        error,
        LoadError::DanglingRelation {
            kind,
            source,
            target,
        } if kind == "focus" && source == character && target == ghost
    ));
    assert_eq!(world.entity_count(), 0);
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

#[test]
fn same_account_reauthentication_preserves_attachment_and_quell() {
    let mut sessions = Sessions::default();
    let id = ConnectionId(1);
    let account = AccountId::generate();
    let mut world = test_world();
    let actor = spawn_avatar(&mut world);
    sessions.connect(id, loopback(), Capabilities::default(), &mut |_| {});
    sessions.bind(
        id,
        Authorization {
            account,
            caps: CapSet::new(),
            su: true,
        },
    );
    sessions.attach(id, actor);
    cmd(&mut sessions, &world, id, "quell");
    sessions.bind(
        id,
        Authorization {
            account,
            caps: CapSet::new(),
            su: true,
        },
    );
    assert_eq!(sessions.character_of(id), Some(actor));
    assert!(!sessions.verdict_of(id).is_su());
}

#[test]
fn guest_attachment_is_cleared_on_authentication() {
    let mut sessions = Sessions::default();
    let id = ConnectionId(1);
    let mut world = test_world();
    let actor = spawn_avatar(&mut world);
    sessions.connect(id, loopback(), Capabilities::default(), &mut |_| {});
    sessions.attach(id, actor);
    sessions.bind(id, su_authz());
    assert_eq!(sessions.character_of(id), None);
}

const USERNAME_RULE: &str = "Usernames use 1 to 32 of the characters a-z, 0-9, _ and -.";

/// The username a typed login queues, or the refusal the connection is sent.
fn typed_login_username(text: &str) -> Result<Username, String> {
    let mut sessions = Sessions::default();
    let id = ConnectionId(1);
    sessions.connect(
        id,
        websocket_loopback(),
        Capabilities::default(),
        &mut |_| {},
    );
    let mut ops = Vec::new();
    let mut out = Vec::new();
    sessions.credentials(
        id,
        CredentialOp::Login {
            username: text.into(),
            password: musce_proto::Secret::new("secret"),
        },
        &mut ops,
        &mut |message| out.push(message),
    );
    match (ops.pop(), out.pop()) {
        (Some(AccountOp::Authenticate { username, .. }), None) => Ok(username),
        (
            None,
            Some(Outgoing {
                output:
                    Output::Server(ServerMsg::Credentials(CredentialReply {
                        accepted: false,
                        message,
                        ..
                    })),
                ..
            }),
        ) => Err(message),
        _ => panic!("a typed login either queues one op or sends one refusal"),
    }
}

/// The username an operator's inline command queues, or the refusal it is sent.
fn inline_username(command: &str) -> Result<Username, String> {
    let mut sessions = Sessions::default();
    let world = test_world();
    let id = ConnectionId(1);
    sessions.connect(id, loopback(), Capabilities::default(), &mut |_| {});
    sessions.bind(id, su_authz());
    let (out, mut ops) = cmd(&mut sessions, &world, id, command);
    match (ops.pop(), conn_texts(&out).pop()) {
        (
            Some(
                AccountOp::Authenticate { username, .. }
                | AccountOp::Create { username, .. }
                | AccountOp::Grant {
                    target: username, ..
                },
            ),
            None,
        ) => Ok(username),
        (None, Some(text)) => Err(text),
        _ => panic!("{command:?} either queues one op or sends one refusal"),
    }
}

#[test]
fn every_path_that_names_an_account_applies_the_one_username_rule() {
    let too_long = "x".repeat(Username::MAX_BYTES + 1);
    let longest = "x".repeat(Username::MAX_BYTES);
    for text in [
        "builder",
        "Builder",
        "a-b_9",
        longest.as_str(),
        too_long.as_str(),
        "dot.name",
        "caf\u{e9}",
        "bell\u{7}",
        "\u{ff21}lice",
    ] {
        let expected = text
            .parse::<Username>()
            .map_err(|_| USERNAME_RULE.to_string());
        assert_eq!(typed_login_username(text), expected, "typed login {text:?}");
        for command in [
            format!("login {text} secret"),
            format!("account new {text} secret"),
            format!("grant {text} build"),
            format!("revoke {text} build"),
        ] {
            assert_eq!(inline_username(&command), expected, "{command:?}");
        }
    }
}

#[test]
fn typed_login_refuses_a_padded_or_empty_username() {
    for text in ["", " builder ", "two words", "tab\tbed"] {
        assert_eq!(typed_login_username(text), Err(USERNAME_RULE.to_string()));
    }
}

#[test]
fn inline_credential_commands_refuse_a_word_after_the_last_argument() {
    let world = test_world();
    for (command, usage) in [
        ("login builder secret extra", "@login <username> <password>"),
        ("password old new extra", "@password <old> <new>"),
        ("pw old new extra", "@password <old> <new>"),
        (
            "account new builder secret extra",
            "@account new <username> <password>",
        ),
    ] {
        let mut sessions = Sessions::default();
        let id = ConnectionId(1);
        sessions.connect(id, loopback(), Capabilities::default(), &mut |_| {});
        sessions.bind(id, su_authz());
        let (out, ops) = cmd(&mut sessions, &world, id, command);
        assert!(ops.is_empty(), "{command:?} raised an op");
        assert!(
            !sessions.is_pending(id),
            "{command:?} left the session pending"
        );
        assert!(
            conn_texts(&out).iter().any(|text| text.contains(usage)),
            "{command:?} replied {:?}",
            conn_texts(&out)
        );
    }
}

const EMPTY_PASSWORD: &str = "A new password cannot be empty.";

/// A bound loopback session, ready to raise a credential op.
fn bound_session(security: ConnectionSecurity) -> (Sessions, ConnectionId) {
    let mut sessions = Sessions::default();
    let id = ConnectionId(1);
    sessions.connect(id, security, Capabilities::default(), &mut |_| {});
    sessions.bind(id, su_authz());
    (sessions, id)
}

#[test]
fn typed_password_change_refuses_an_empty_new_password() {
    let request = CredentialOp::ChangePassword {
        current_password: musce_proto::Secret::new("old"),
        new_password: musce_proto::Secret::new(""),
    };
    let (mut sessions, id) = bound_session(websocket_loopback());
    let mut ops = Vec::new();
    let mut out = Vec::new();
    sessions.credentials(id, request, &mut ops, &mut |message| out.push(message));
    assert!(ops.is_empty());
    assert!(!sessions.is_pending(id));
    assert!(matches!(
        out.as_slice(),
        [Outgoing { output: Output::Server(ServerMsg::Credentials(CredentialReply { accepted: false, message, .. })), .. }]
            if message == EMPTY_PASSWORD
    ));
}

/// Whitespace splitting never yields an empty word, so these call each inline
/// setter directly: the rule holds at the setter, whatever parses its arguments.
#[test]
fn inline_setters_refuse_an_empty_new_password() {
    let limits = CredentialLimits::default();
    type Setter = fn(&mut Sessions, ConnectionId, &mut Vec<AccountOp>, &mut Vec<Outgoing>);
    let setters: [Setter; 2] = [
        |sessions, id, ops, out| {
            sessions.account_admin(id, "new", "builder", Some(""), ops, &mut |o| out.push(o))
        },
        |sessions, id, ops, out| {
            let limits = CredentialLimits::default();
            sessions.change_password(id, Some("old"), Some(""), limits, ops, &mut |o| out.push(o))
        },
    ];
    for setter in setters {
        let (mut sessions, id) = bound_session(loopback());
        let mut ops = Vec::new();
        let mut out = Vec::new();
        setter(&mut sessions, id, &mut ops, &mut out);
        assert!(ops.is_empty());
        assert!(!sessions.is_pending(id));
        assert_eq!(conn_texts(&out), [EMPTY_PASSWORD]);
    }
    // An empty login attempt is still queued: it fails verification like any miss.
    let (mut sessions, id) = bound_session(loopback());
    let mut ops = Vec::new();
    sessions.login(id, "builder", Some(""), limits, &mut ops, &mut |_| {});
    assert!(matches!(ops.as_slice(), [AccountOp::Authenticate { .. }]));
}

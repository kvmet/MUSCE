use super::*;
use musce_proto::{CredentialKind, CredentialOp, CredentialReply, Secret};

/// A superuser session passes a capability-gated admin verb by su bypass.
#[test]
fn su_session_passes_a_gated_verb() {
    let app = test_app();
    let mut world = test_world();
    (app.seed)(&mut world, None).unwrap();
    let mut d = Dispatch::new(app, &world).unwrap();
    let id = ConnectionId(1);
    connect(&mut d, &mut world, id);
    bind_su(&mut d, id);
    line(&mut d, &mut world, id, "@play");

    let out = line(&mut d, &mut world, id, "@poke");
    assert!(
        conn_texts(&out).iter().any(|t| t.contains("poked")),
        "got: {out:?}"
    );
}

/// A plain account holding the cap passes it, without su.
#[test]
fn capped_session_passes_its_granted_verb() {
    let app = test_app();
    let poke = app.caps.resolve("poke").unwrap();
    let mut world = test_world();
    (app.seed)(&mut world, None).unwrap();
    let mut d = Dispatch::new(app, &world).unwrap();
    let id = ConnectionId(1);
    connect(&mut d, &mut world, id);
    bind_capped(&mut d, id, poke);
    line(&mut d, &mut world, id, "@play");

    let out = line(&mut d, &mut world, id, "@poke");
    assert!(
        conn_texts(&out).iter().any(|t| t.contains("poked")),
        "got: {out:?}"
    );
}

/// A guest (a connection bound to no account) is refused a gated verb.
#[test]
fn guest_is_refused_a_gated_verb() {
    let app = test_app();
    let mut world = test_world();
    (app.seed)(&mut world, None).unwrap();
    let mut d = Dispatch::new(app, &world).unwrap();
    let id = ConnectionId(1);
    connect(&mut d, &mut world, id);
    line(&mut d, &mut world, id, "@play");

    let out = line(&mut d, &mut world, id, "@poke");
    assert!(
        conn_texts(&out)
            .iter()
            .any(|t| t.contains("aren't allowed")),
        "a guest should be refused, got: {out:?}"
    );
}

/// `@quell` drops a superuser session to its character: the gated verb is then
/// refused, and un-quelling restores it.
#[test]
fn quell_drops_su_to_the_character() {
    let app = test_app();
    let mut world = test_world();
    (app.seed)(&mut world, None).unwrap();
    let mut d = Dispatch::new(app, &world).unwrap();
    let id = ConnectionId(1);
    connect(&mut d, &mut world, id);
    bind_su(&mut d, id);
    line(&mut d, &mut world, id, "@play");

    line(&mut d, &mut world, id, "@quell");
    let refused = line(&mut d, &mut world, id, "@poke");
    assert!(
        conn_texts(&refused)
            .iter()
            .any(|t| t.contains("aren't allowed")),
        "quelled su holds nothing, got: {refused:?}"
    );

    line(&mut d, &mut world, id, "@quell");
    let allowed = line(&mut d, &mut world, id, "@poke");
    assert!(
        conn_texts(&allowed).iter().any(|t| t.contains("poked")),
        "un-quelled, su is back, got: {allowed:?}"
    );
}

#[test]
fn quell_restores_only_the_permissions_the_connection_had() {
    let app = test_app();
    let poke = app.caps.resolve("poke").unwrap();
    let mut world = test_world();
    (app.seed)(&mut world, None).unwrap();
    let mut d = Dispatch::new(app, &world).unwrap();
    for (id, granted) in [(ConnectionId(1), false), (ConnectionId(2), true)] {
        connect(&mut d, &mut world, id);
        if granted {
            bind_capped(&mut d, id, poke);
        }
        line(&mut d, &mut world, id, "@play");
        let suppressed = line(&mut d, &mut world, id, "@quell");
        assert_eq!(
            conn_texts(&suppressed),
            ["Account permissions suppressed for this connection. Repeat @quell to restore."]
        );
        let refused = line(&mut d, &mut world, id, "@poke");
        assert!(conn_texts(&refused)[0].contains("aren't allowed"));

        let restored = line(&mut d, &mut world, id, "@quell");
        assert_eq!(
            conn_texts(&restored),
            ["Account permissions restored for this connection."]
        );
        assert!(!d.floor.verdict_of(id).is_su());
        let reply = line(&mut d, &mut world, id, "@poke");
        let expected = if granted { "poked" } else { "aren't allowed" };
        assert!(conn_texts(&reply)[0].contains(expected));
    }
}

/// `@login` (from loopback) raises an authenticate op and marks the connection
/// pending; a line arriving before the result lands is rejected, not run.
#[test]
fn login_marks_pending_and_rejects_in_flight_lines() {
    let mut world = test_world();
    let mut d = Dispatch::new(test_app(), &world).unwrap();
    let id = ConnectionId(1);
    connect(&mut d, &mut world, id);

    let raised = ops(&mut d, &mut world, id, "@login builder secret");
    assert!(
        matches!(
            raised.as_slice(),
            [HostOp::Account(AccountOp::Authenticate { .. })]
        ),
        "@login raises exactly one authenticate op"
    );

    let out = line(&mut d, &mut world, id, "look");
    assert!(
        conn_texts(&out)
            .iter()
            .any(|t| t.contains("Still authenticating")),
        "a line mid-auth is rejected, got: {out:?}"
    );

    // A perform mid-auth is rejected the same way: it mutates, so it must not run
    // before the connection's authority is settled.
    let acted = perform(
        &mut d,
        &mut world,
        id,
        Perform {
            affordance: "ping".into(),
            inputs: Vec::new(),
        },
    );
    assert!(
        conn_texts(&acted)
            .iter()
            .any(|t| t.contains("Still authenticating")),
        "a perform mid-auth is rejected, got: {acted:?}"
    );
}

/// Applying an `Authenticated` outcome binds the connection and feeds its line
/// back; the bound authority then passes a gated verb.
#[test]
fn apply_outcome_binds_the_connection() {
    let app = test_app();
    let mut world = test_world();
    (app.seed)(&mut world, None).unwrap();
    let mut d = Dispatch::new(app, &world).unwrap();
    let id = ConnectionId(1);
    connect(&mut d, &mut world, id);

    let mut out = Vec::new();
    d.apply_account_outcome(
        AccountOutcome {
            conn: id,
            line: "You are now logged in as operator.".into(),
            effect: AccountEffect::Authentication(Some(crate::accounts::Login {
                authz: Authorization {
                    account: AccountId::generate(),
                    caps: CapSet::new(),
                    su: true,
                },
                preferences: vec![],
            })),
            response: AccountResponse::Event,
            accepted: true,
        },
        &mut |o| out.push(o),
    );
    assert!(conn_texts(&out).iter().any(|t| t.contains("logged in")));

    line(&mut d, &mut world, id, "@play");
    let poke = line(&mut d, &mut world, id, "@poke");
    assert!(
        conn_texts(&poke).iter().any(|t| t.contains("poked")),
        "bound su passes"
    );
}

/// A refused authentication (no binding) still clears the pending flag, or the
/// connection would be wedged, rejecting every retry.
#[test]
fn refused_auth_outcome_clears_pending() {
    let mut world = test_world();
    let mut d = Dispatch::new(test_app(), &world).unwrap();
    let id = ConnectionId(1);
    connect(&mut d, &mut world, id);

    // Enter pending via a login, then apply a refusal.
    ops(&mut d, &mut world, id, "@login builder secret");
    d.apply_account_outcome(
        AccountOutcome {
            conn: id,
            line: "Incorrect password.".into(),
            effect: AccountEffect::Authentication(None),
            response: AccountResponse::Event,
            accepted: false,
        },
        &mut |_| {},
    );

    // The next line runs (reporting no character) rather than being rejected as
    // still-authenticating.
    let out = line(&mut d, &mut world, id, "look");
    assert!(
        !conn_texts(&out)
            .iter()
            .any(|t| t.contains("Still authenticating")),
        "pending cleared after a refusal, got: {out:?}"
    );
}

#[test]
fn prior_account_reply_does_not_finish_login() {
    let mut world = test_world();
    let mut d = Dispatch::new(test_app(), &world).unwrap();
    let id = ConnectionId(1);
    connect(&mut d, &mut world, id);
    let account = AccountId::generate();
    d.floor.bind(
        id,
        Authorization {
            account,
            caps: CapSet::default(),
            su: false,
        },
    );
    assert_eq!(
        ops(&mut d, &mut world, id, "@login builder secret").len(),
        1
    );
    assert!(d.floor.is_pending(id));
    d.apply_account_outcome(
        AccountOutcome {
            conn: id,
            line: "Password changed.".into(),
            effect: AccountEffect::Feedback,
            response: AccountResponse::Event,
            accepted: true,
        },
        &mut |_| {},
    );
    assert!(
        d.floor.is_pending(id),
        "password reply cleared a pending login"
    );
    assert!(ops(&mut d, &mut world, id, "@login another secret").is_empty());
    d.apply_account_outcome(
        AccountOutcome {
            conn: id,
            line: "Granted.".into(),
            effect: AccountEffect::Refresh(Authorization {
                account,
                caps: CapSet::default(),
                su: true,
            }),
            response: AccountResponse::Event,
            accepted: true,
        },
        &mut |_| {},
    );
    assert!(
        d.floor.is_pending(id),
        "grant reply cleared a pending login"
    );
    assert!(
        d.floor.verdict_of(id).is_su(),
        "refresh updates authorization during login"
    );
}

fn begin_typed_login(d: &mut Dispatch, world: &mut World, id: ConnectionId) {
    let request = Incoming {
        connection: id,
        input: Input::Client(ClientMsg::Credentials(CredentialOp::Login {
            username: "other".into(),
            password: Secret::new("secret"),
        })),
    };
    let raised = d.handle(request.clone(), world, &mut |_| {});
    assert!(matches!(
        raised.as_slice(),
        [HostOp::Account(AccountOp::Authenticate {
            response: AccountResponse::Credential(CredentialKind::Login),
            ..
        })]
    ));
    assert!(d.floor.is_pending(id));
    let mut out = Vec::new();
    assert!(d.handle(request, world, &mut |o| out.push(o)).is_empty());
    assert!(matches!(
        out.as_slice(),
        [Outgoing { output: Output::Server(ServerMsg::Credentials(CredentialReply { accepted: false, message, .. })), .. }]
            if message.contains("already pending")
    ));
}

fn only_su_can_see_self(ctx: &InteractionCtx<'_>, target: EntityId) -> bool {
    ctx.actor() == target && ctx.verdict().is_su()
}

fn assert_pending_reads(
    d: &mut Dispatch,
    world: &mut World,
    id: ConnectionId,
    actor: EntityId,
    expected_offers: usize,
) {
    let clicked = WireId(actor.0);
    let snapshot = lookup(d, world, id, Lookup::Snapshot);
    assert!(matches!(
        snapshot.as_slice(),
        [Outgoing { output: Output::Server(ServerMsg::Snapshot(data)), .. }] if data.actor == clicked
    ));
    let reply = lookup(d, world, id, Lookup::Offers { clicked });
    assert!(matches!(
        reply.as_slice(),
        [Outgoing { output: Output::Server(ServerMsg::Offers { offers, .. }), .. }]
            if offers.len() == expected_offers
    ));
    assert!(d.floor.is_pending(id));
}

#[test]
fn account_switch_reads_as_the_owner_until_success_then_drops_the_character() {
    let mut world = test_world();
    let actor = world.spawn(EntityBuilder::new()).unwrap();
    let owner = AccountId::generate();
    world.insert_resource((owner, actor));
    let mut app = test_app();
    app.interactions.can_reference = only_su_can_see_self;
    app.choose_actor = |world, account| {
        let &(owner, actor) = world.resource::<(AccountId, EntityId)>().unwrap();
        (account == Some(owner)).then_some(actor)
    };
    let mut d = Dispatch::new(app, &world).unwrap();
    let id = ConnectionId(1);
    connect(&mut d, &mut world, id);
    d.floor.bind(
        id,
        Authorization {
            account: owner,
            caps: CapSet::default(),
            su: true,
        },
    );
    line(&mut d, &mut world, id, "@play");
    assert_eq!(d.floor.character_of(id), Some(actor));
    begin_typed_login(&mut d, &mut world, id);
    assert_pending_reads(&mut d, &mut world, id, actor, 1);
    d.apply_account_outcome(
        AccountOutcome {
            conn: id,
            line: "Logged in.".into(),
            effect: AccountEffect::Authentication(Some(crate::accounts::Login {
                authz: Authorization {
                    account: AccountId::generate(),
                    caps: CapSet::default(),
                    su: false,
                },
                preferences: vec![],
            })),
            response: AccountResponse::Credential(CredentialKind::Login),
            accepted: true,
        },
        &mut |_| {},
    );
    assert!(!d.floor.is_pending(id));
    assert!(!d.floor.verdict_of(id).is_su());
    assert_eq!(d.floor.character_of(id), None);
    assert!(
        d.floor
            .audience_index(&world)
            .conns_for(actor)
            .next()
            .is_none()
    );
    line(&mut d, &mut world, id, "@play");
    assert_eq!(
        d.floor.character_of(id),
        None,
        "new account retains an actor its chooser rejects"
    );
}

#[test]
fn refused_reauthentication_preserves_account_attachment_and_quell() {
    let mut world = test_world();
    let mut app = test_app();
    app.interactions.can_reference = only_su_can_see_self;
    (app.seed)(&mut world, None).unwrap();
    let mut d = Dispatch::new(app, &world).unwrap();
    let id = ConnectionId(1);
    let account = AccountId::generate();
    connect(&mut d, &mut world, id);
    d.floor.bind(
        id,
        Authorization {
            account,
            caps: CapSet::default(),
            su: true,
        },
    );
    line(&mut d, &mut world, id, "@play");
    let actor = d.floor.character_of(id).unwrap();
    line(&mut d, &mut world, id, "@quell");
    perform(
        &mut d,
        &mut world,
        id,
        Perform {
            affordance: "ping".into(),
            inputs: vec![],
        },
    );
    assert!(line(&mut d, &mut world, id, "look").is_empty());
    begin_typed_login(&mut d, &mut world, id);
    assert_pending_reads(&mut d, &mut world, id, actor, 0);
    let mut out = Vec::new();
    d.start_tick(&mut world, &mut |o| out.push(o));
    assert!(out.is_empty());
    d.apply_account_outcome(
        AccountOutcome {
            conn: id,
            line: "Incorrect password.".into(),
            effect: AccountEffect::Authentication(None),
            response: AccountResponse::Credential(CredentialKind::Login),
            accepted: false,
        },
        &mut |_| {},
    );
    assert!(!d.floor.is_pending(id));
    assert_eq!(d.floor.character_of(id), Some(actor));
    assert!(!d.floor.verdict_of(id).is_su());
    d.start_tick(&mut world, &mut |o| out.push(o));
    assert_eq!(conn_texts(&out), ["a test chamber"]);
    let raised = ops(&mut d, &mut world, id, "@password old new");
    assert!(
        matches!(raised.as_slice(), [HostOp::Account(AccountOp::SetPassword { account: bound, .. })] if *bound == account)
    );
    assert_pending_reads(&mut d, &mut world, id, actor, 0);
    d.apply_account_outcome(
        AccountOutcome {
            conn: id,
            line: "Password changed.".into(),
            effect: AccountEffect::ClearPending,
            response: AccountResponse::Event,
            accepted: true,
        },
        &mut |_| {},
    );
    line(&mut d, &mut world, id, "@quell");
    assert!(d.floor.verdict_of(id).is_su());
}

/// A password change ends every other session of that account, so a connection
/// opened with the old password loses its authority.
#[test]
fn password_change_ends_the_other_sessions_of_the_account() {
    let app = test_app();
    let mut world = test_world();
    (app.seed)(&mut world, None).unwrap();
    let mut d = Dispatch::new(app, &world).unwrap();
    let (changer, other, bystander) = (ConnectionId(1), ConnectionId(2), ConnectionId(3));
    let account = AccountId::generate();
    for (id, account) in [
        (changer, account),
        (other, account),
        (bystander, AccountId::generate()),
    ] {
        connect(&mut d, &mut world, id);
        d.floor.bind(
            id,
            Authorization {
                account,
                caps: CapSet::new(),
                su: true,
            },
        );
    }
    line(&mut d, &mut world, other, "@play");
    assert!(d.floor.character_of(other).is_some());

    let mut out = Vec::new();
    d.apply_account_outcome(
        AccountOutcome {
            conn: changer,
            line: "Password changed.".into(),
            effect: AccountEffect::PasswordChanged(account),
            response: AccountResponse::Event,
            accepted: true,
        },
        &mut |o| out.push(o),
    );

    assert!(
        d.floor.verdict_of(changer).is_su(),
        "the changer stays bound"
    );
    assert!(
        d.floor.verdict_of(bystander).is_su(),
        "another account is untouched"
    );
    assert!(
        !d.floor.verdict_of(other).is_su(),
        "the other session lost su"
    );
    assert!(
        d.floor.character_of(other).is_none(),
        "the other session lost its character"
    );
    let told: Vec<_> = out.iter().filter(|o| o.to == other).collect();
    assert_eq!(told.len(), 1, "the other session is told once");
    assert!(out.iter().all(|o| o.to != bystander));
}

use super::*;

fn ping(ctx: &mut Ctx, _args: &str) {
    let action = Action::new(
        AffordanceId::new("ping").expect("static affordance id"),
        ctx.actor(),
        Vec::new(),
    );
    if let Ok(PerformOutcome::Committed(_)) = ctx.perform(&action) {
        ctx.feedback("pinged");
    }
}

fn balk(ctx: &mut Ctx, _args: &str) {
    ctx.refuse("You balk.");
}

fn note(ctx: &mut Ctx, _args: &str) {
    ctx.feedback("noted");
}

/// A played session whose table has `ping` (performs an action), `balk` (refuses),
/// and `note` (neither).
fn session() -> (World, Dispatch, ConnectionId) {
    session_with(Vec::new())
}

/// [`session`], running `systems` each tick.
fn session_with(systems: Vec<musce_action::System>) -> (World, Dispatch, ConnectionId) {
    let mut app = test_app();
    app.systems = systems;
    let mut commands = CommandTable::new();
    commands.register("ping", Gate::Open, ping);
    commands.register("balk", Gate::Open, balk);
    commands.register("note", Gate::Open, note);
    commands.register_sequence(
        "walk",
        Gate::Open,
        |args| Ok(args.split_whitespace().map(str::to_owned).collect()),
        |ctx, step| {
            if step == "blocked" {
                ctx.refuse("Blocked.");
            } else {
                ctx.feedback(step);
                ping(ctx, "");
            }
        },
    );
    commands.register_cancel("stop", |_, _| "Stopped.");
    commands.register("listen", Gate::Open, |ctx, _| {
        ctx.observe_entity(ctx.actor(), EventKind::Narration, Bell);
    });
    app.commands = commands;
    let mut world = test_world();
    (app.seed)(&mut world, None).unwrap();
    let mut dispatch = Dispatch::new(app, &world).unwrap();
    let id = ConnectionId(1);
    connect(&mut dispatch, &mut world, id);
    line(&mut dispatch, &mut world, id, "@play");
    (world, dispatch, id)
}

fn lines(
    dispatch: &mut Dispatch,
    world: &mut World,
    id: ConnectionId,
    sent: &[&str],
) -> Vec<String> {
    sent.iter()
        .flat_map(|sent| conn_texts(&line(dispatch, world, id, sent)))
        .collect()
}

fn start_tick(dispatch: &mut Dispatch, world: &mut World) -> Vec<Outgoing> {
    let mut out = Vec::new();
    dispatch.start_tick(world, &mut |o| out.push(o));
    out
}

#[test]
fn an_actor_performs_one_action_per_tick() {
    let (mut world, mut dispatch, id) = session();

    assert_eq!(
        lines(&mut dispatch, &mut world, id, &["ping", "ping"]),
        ["pinged"]
    );
    assert_eq!(
        conn_texts(&start_tick(&mut dispatch, &mut world)),
        ["pinged"]
    );
    assert!(start_tick(&mut dispatch, &mut world).is_empty());
}

#[test]
fn waiting_connections_take_turns_on_a_shared_actor() {
    let (mut world, mut dispatch, first) = session();
    let independent = ConnectionId(2);
    let second = ConnectionId(3);
    let third = ConnectionId(4);
    for id in [second, third] {
        connect(&mut dispatch, &mut world, id);
        line(&mut dispatch, &mut world, id, "@play");
    }
    let other = world.spawn(EntityBuilder::new()).unwrap();
    world.insert_resource(other);
    dispatch.app.choose_actor = |world, _| world.resource::<EntityId>().copied();
    connect(&mut dispatch, &mut world, independent);
    line(&mut dispatch, &mut world, independent, "@play");

    for id in [first, independent] {
        assert_eq!(lines(&mut dispatch, &mut world, id, &["ping"]), ["pinged"]);
    }
    assert!(line(&mut dispatch, &mut world, second, "note").is_empty());
    for turn in 0..9 {
        for id in [first, independent, second, third] {
            assert!(line(&mut dispatch, &mut world, id, "ping").is_empty());
        }
        let out = start_tick(&mut dispatch, &mut world);
        let (solo, shared): (Vec<_>, Vec<_>) = out.into_iter().partition(|o| o.to == independent);
        assert_eq!(conn_texts(&solo), ["pinged"]);
        let next = [second, third, first][turn % 3];
        assert!(
            shared.iter().all(|o| o.to == next),
            "expected {next:?} on turn {turn}, got {shared:?}"
        );
        if turn == 0 {
            assert_eq!(conn_texts(&shared), ["noted", "pinged"]);
        } else {
            assert_eq!(conn_texts(&shared), ["pinged"]);
        }
    }
}

#[test]
fn a_command_waits_behind_an_earlier_action() {
    let (mut world, mut dispatch, id) = session();

    let sent = ["ping", "ping", "note"];
    assert_eq!(lines(&mut dispatch, &mut world, id, &sent), ["pinged"]);
    assert_eq!(
        conn_texts(&start_tick(&mut dispatch, &mut world)),
        ["pinged"]
    );
    assert_eq!(
        conn_texts(&start_tick(&mut dispatch, &mut world)),
        ["noted"]
    );
}

#[test]
fn a_sequence_appends_before_any_of_its_steps_run() {
    let (mut world, mut dispatch, id) = session();
    assert_eq!(
        lines(&mut dispatch, &mut world, id, &["walk a b", "WALK c d"]),
        ["a", "pinged"]
    );
    for step in ["b", "c", "d"] {
        assert_eq!(
            conn_texts(&start_tick(&mut dispatch, &mut world)),
            [step, "pinged"]
        );
    }
    assert_eq!(
        lines(&mut dispatch, &mut world, id, &["walk blocked e f"]),
        Vec::<String>::new()
    );
    assert_eq!(
        conn_texts(&start_tick(&mut dispatch, &mut world)),
        ["Blocked.", "Dropped 2 waiting commands."]
    );
    assert!(start_tick(&mut dispatch, &mut world).is_empty());
    assert_eq!(
        lines(&mut dispatch, &mut world, id, &["walk blocked g"]),
        ["Blocked.", "Dropped 1 waiting command."]
    );
}

#[test]
fn a_sequence_must_fit_in_full_without_disturbing_the_queue() {
    let (mut world, mut dispatch, id) = session();
    dispatch.max_queued = 2;
    let reply = lines(&mut dispatch, &mut world, id, &["walk a b", "walk c d"]);
    assert_eq!(&reply[..2], ["a", "pinged"]);
    assert!(reply[2].contains("too many"));
    assert_eq!(
        conn_texts(&start_tick(&mut dispatch, &mut world)),
        ["b", "pinged"]
    );
    assert!(start_tick(&mut dispatch, &mut world).is_empty());
}

#[test]
fn cancellation_bypasses_a_full_queue_and_preserves_the_spent_turn() {
    let (mut world, mut dispatch, id) = session();
    dispatch.max_queued = 2;
    assert_eq!(
        lines(&mut dispatch, &mut world, id, &["walk a b"]),
        ["a", "pinged"]
    );
    let click = Perform {
        affordance: "ping".into(),
        inputs: Vec::new(),
    };
    assert!(perform(&mut dispatch, &mut world, id, click).is_empty());
    assert_eq!(
        lines(&mut dispatch, &mut world, id, &["stop later"]),
        ["Use stop by itself."]
    );
    assert_eq!(dispatch.queues[&id].len(), 2);
    assert_eq!(
        lines(&mut dispatch, &mut world, id, &["STOP", "note"]),
        ["Stopped."]
    );
    assert_eq!(
        conn_texts(&start_tick(&mut dispatch, &mut world)),
        ["noted"]
    );
    assert!(start_tick(&mut dispatch, &mut world).is_empty());
}

#[test]
fn a_refusal_drops_the_commands_behind_it() {
    let (mut world, mut dispatch, id) = session();

    let sent = ["ping", "balk", "ping", "ping"];
    assert_eq!(lines(&mut dispatch, &mut world, id, &sent), ["pinged"]);
    assert_eq!(
        conn_texts(&start_tick(&mut dispatch, &mut world)),
        ["You balk.", "Dropped 2 waiting commands."]
    );
    assert!(start_tick(&mut dispatch, &mut world).is_empty());
}

#[test]
fn a_full_queue_drops_the_new_command() {
    let (mut world, mut dispatch, id) = session();

    // The first ping runs at once; the next sixteen fill the queue.
    let sent = ["ping"; 17];
    assert_eq!(lines(&mut dispatch, &mut world, id, &sent), ["pinged"]);
    assert_eq!(
        lines(&mut dispatch, &mut world, id, &["note"]),
        ["You have too many commands waiting, so that one was dropped."]
    );
}

#[test]
fn a_click_waits_behind_a_typed_action() {
    let (mut world, mut dispatch, id) = session();
    let click = || Perform {
        affordance: "ping".into(),
        inputs: Vec::new(),
    };

    lines(&mut dispatch, &mut world, id, &["ping"]);
    assert!(perform(&mut dispatch, &mut world, id, click()).is_empty());
    assert!(matches!(
        start_tick(&mut dispatch, &mut world).as_slice(),
        [Outgoing {
            output: Output::Server(ServerMsg::Performed(_)),
            ..
        }]
    ));
}

#[test]
fn a_disconnect_drops_the_queue() {
    let (mut world, mut dispatch, id) = session();

    lines(&mut dispatch, &mut world, id, &["ping", "ping"]);
    dispatch.handle(
        Incoming {
            connection: id,
            input: Input::Disconnected,
        },
        &mut world,
        &mut |_| {},
    );
    assert!(dispatch.queues.is_empty());
}

/// What a system saw of the session floor: whether the played body acted, and
/// whether connection 1 is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Seen {
    acted: bool,
    open: bool,
}

/// The played body, for [`observe`].
#[derive(Clone, Copy)]
struct Played(EntityId);

fn observe(ctx: &mut musce_action::SystemCtx) {
    let Played(actor) = *ctx.world.resource::<Played>().unwrap();
    let seen = Seen {
        acted: ctx.acted(actor),
        open: ctx.verdict_of(ConnectionId(1)).is_some(),
    };
    ctx.world.insert_resource(seen);
}

fn seen(dispatch: &mut Dispatch, world: &mut World) -> Seen {
    dispatch.run_systems(
        world,
        &TickCtx {
            tick: 1,
            now: std::time::SystemTime::UNIX_EPOCH,
        },
        &mut |_| {},
    );
    *world.resource::<Seen>().unwrap()
}

fn admin_session(name: &'static str, run: musce_action::VerbFn) -> (World, Dispatch, ConnectionId) {
    let (mut world, mut dispatch, id) = session_with(vec![observe]);
    let cap = dispatch.app.caps.resolve("poke").unwrap();
    dispatch.app.admin.register(name, Gate::Cap(cap), run);
    bind_capped(&mut dispatch, id, cap);
    line(&mut dispatch, &mut world, id, "@play");
    (world, dispatch, id)
}

#[test]
fn a_performed_admin_action_spends_the_turn_but_builders_stay_immediate() {
    let (mut world, mut dispatch, id) = admin_session("commit", ping);
    world.insert_resource(Played(dispatch.floor.character_of(id).unwrap()));

    assert_eq!(lines(&mut dispatch, &mut world, id, &["@poke"]), ["poked"]);
    assert!(!seen(&mut dispatch, &mut world).acted);
    assert_eq!(
        lines(&mut dispatch, &mut world, id, &["@commit"]),
        ["pinged"]
    );
    assert!(seen(&mut dispatch, &mut world).acted);
    assert_eq!(
        lines(&mut dispatch, &mut world, id, &["ping", "@poke"]),
        ["poked"]
    );
    assert_eq!(
        conn_texts(&start_tick(&mut dispatch, &mut world)),
        ["pinged"]
    );
}

#[test]
fn a_refused_admin_perform_counts_for_the_original_actor_after_focus_changes() {
    let (mut world, mut dispatch, id) = admin_session("eject", |ctx, _| {
        let actor = ctx.actor();
        ctx.world.despawn(actor);
        let action = Action::new(AffordanceId::new("ping").unwrap(), actor, Vec::new());
        assert!(matches!(
            ctx.perform(&action),
            Ok(PerformOutcome::Refused(_))
        ));
    });
    let character = dispatch.floor.character_of(id).unwrap();
    let puppet = world.spawn(EntityBuilder::new()).unwrap();
    world
        .relate::<musce_core::Controls>(puppet, character)
        .unwrap();
    world.set_focus(character, puppet).unwrap();

    line(&mut dispatch, &mut world, id, "@eject");
    assert_eq!(world.focus_of(character), None);
    world.insert_resource(Played(puppet));
    assert!(seen(&mut dispatch, &mut world).acted);
    world.insert_resource(Played(character));
    assert!(!seen(&mut dispatch, &mut world).acted);
}

#[test]
fn systems_see_who_acted_this_tick_and_which_connections_are_open() {
    let (mut world, mut dispatch, id) = session_with(vec![observe]);
    let played = Played(dispatch.floor.character_of(id).unwrap());
    world.insert_resource(played);
    let idle = Seen {
        acted: false,
        open: true,
    };
    assert_eq!(seen(&mut dispatch, &mut world), idle);

    line(&mut dispatch, &mut world, id, "note");
    assert_eq!(seen(&mut dispatch, &mut world), idle);

    line(&mut dispatch, &mut world, id, "ping");
    assert_eq!(
        seen(&mut dispatch, &mut world),
        Seen {
            acted: true,
            open: true,
        }
    );

    start_tick(&mut dispatch, &mut world);
    assert_eq!(seen(&mut dispatch, &mut world), idle);

    dispatch.handle(
        Incoming {
            connection: id,
            input: Input::Disconnected,
        },
        &mut world,
        &mut |_| {},
    );
    assert!(!seen(&mut dispatch, &mut world).open);
}

struct Bell;

impl musce_action::Present for Bell {
    fn render(&self, _: &musce_action::Settings) -> musce_action::RenderNode {
        musce_action::RenderNode::Text("ring".into())
    }
}

#[test]
fn a_waiting_command_publishes_for_the_tick_after_it_runs() {
    fn count(ctx: &mut musce_action::SystemCtx) {
        let n = ctx.observations::<Bell>().count();
        ctx.world.insert_resource(n);
    }
    let (mut world, mut dispatch, id) = session_with(vec![count]);
    assert_eq!(
        lines(&mut dispatch, &mut world, id, &["ping", "listen"]),
        ["pinged"]
    );
    for (tick, expected) in [(1, 0), (2, 1), (3, 0)] {
        let out = start_tick(&mut dispatch, &mut world);
        if tick == 1 {
            assert_eq!(conn_texts(&out), ["ring"]);
        } else {
            assert!(out.is_empty());
        }
        dispatch.run_systems(
            &mut world,
            &TickCtx {
                tick,
                now: std::time::SystemTime::UNIX_EPOCH,
            },
            &mut |_| {},
        );
        dispatch.check_output().unwrap();
        assert_eq!(world.resource::<usize>(), Some(&expected));
    }
}

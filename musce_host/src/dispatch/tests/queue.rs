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
    app.commands = commands;
    let mut world = test_world();
    (app.seed)(&mut world);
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

fn seen(dispatch: &Dispatch, world: &mut World) -> Seen {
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

#[test]
fn systems_see_who_acted_this_tick_and_which_connections_are_open() {
    let (mut world, mut dispatch, id) = session_with(vec![observe]);
    let played = Played(dispatch.floor.character_of(id).unwrap());
    world.insert_resource(played);
    let idle = Seen {
        acted: false,
        open: true,
    };
    assert_eq!(seen(&dispatch, &mut world), idle);

    line(&mut dispatch, &mut world, id, "note");
    assert_eq!(seen(&dispatch, &mut world), idle);

    line(&mut dispatch, &mut world, id, "ping");
    assert_eq!(
        seen(&dispatch, &mut world),
        Seen {
            acted: true,
            open: true,
        }
    );

    start_tick(&mut dispatch, &mut world);
    assert_eq!(seen(&dispatch, &mut world), idle);

    dispatch.handle(
        Incoming {
            connection: id,
            input: Input::Disconnected,
        },
        &mut world,
        &mut |_| {},
    );
    assert!(!seen(&dispatch, &mut world).open);
}

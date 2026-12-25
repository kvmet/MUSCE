//! End-to-end command-dispatch latency against the reference game's real command
//! table and seeded world. Unlike the core microbenches, this runs a whole line
//! through the engine: parse the verb, gate-check it, run the handler (rule
//! checks, world mutation, output emission), and audience-resolve the events. It
//! measures a read path (`look`, which queries the room and names its contents)
//! and a write path (`go`, a rule-checked move that emits movement facts),
//! bounding both ends of a player's typical latency.

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use musce::action::{Actors, AffordanceRegistry, Caller, CommandTable, Verdict, dispatch_command};
use musce::wire::ConnectionId;
use musce::world::{EntityId, World};
use musce::{ChooseActor, Register, Seed};

const CONN: ConnectionId = ConnectionId(1);

/// The reference game's real command table, seeded world, and the avatar its
/// `@play` policy picks, bound to one connection: everything `dispatch_command`
/// needs to run a line as a player.
struct Bench {
    commands: CommandTable,
    affordances: AffordanceRegistry,
    world: World,
    actor: EntityId,
    actors: Actors,
    observations: musce::action::ObservationQueue,
}

fn setup() -> Bench {
    let app = musce_ref::app();
    let register: Register = app.register;
    let seed: Seed = app.seed;
    let choose: ChooseActor = app.choose_actor;

    let mut world = World::new();
    register(&mut world);
    seed(&mut world, None).unwrap();
    let actor = choose(&world, None).expect("the seed places a player avatar");
    let affordances = (app.affordances)(&world, &app.caps).unwrap();

    let mut actors = Actors::default();
    actors.bind(CONN, actor);
    Bench {
        commands: app.commands,
        affordances,
        world,
        actor,
        actors,
        observations: Default::default(),
    }
}

/// Run one command line as the bound actor under a guest verdict (every reference
/// verb is `Gate::Open`), dropping the resolved output.
fn run(bench: &mut Bench, line: &str) {
    let verdict = Verdict::guest();
    let caller = Caller::new(bench.actor, CONN, &verdict);
    bench.observations.advance();
    dispatch_command(
        &bench.commands,
        &mut bench.world,
        &bench.affordances,
        &bench.actors,
        caller,
        line,
        musce::action::Output::new(&mut bench.observations, &mut |o| {
            black_box(o);
        }),
    );
    bench.observations.check().unwrap();
}

fn look(c: &mut Criterion) {
    // Read-only, so one world serves every iteration.
    let mut bench = setup();
    c.bench_function("dispatch/look", |b| {
        b.iter(|| run(&mut bench, "look"));
    });
}

fn go(c: &mut Criterion) {
    // `go` mutates (the avatar changes rooms), so a fresh seed per batch keeps
    // every measured move identical: hall -> garden, never garden -> onward.
    c.bench_function("dispatch/go", |b| {
        b.iter_batched_ref(
            setup,
            |bench| run(bench, "go north"),
            criterion::BatchSize::SmallInput,
        );
    });
}

fn say(c: &mut Criterion) {
    let mut bench = setup();
    let room = bench.world.enclosing_locus(bench.actor).unwrap();
    for i in 2..=129 {
        let witness = bench
            .world
            .spawn(musce::world::EntityBuilder::new())
            .unwrap();
        bench.world.move_entity(witness, room).unwrap();
        bench
            .world
            .relate::<musce::world::Controls>(witness, bench.actor)
            .unwrap();
        bench.actors.bind(ConnectionId(i), witness);
    }
    c.bench_function("dispatch/say_128", |b| {
        b.iter(|| run(&mut bench, "say hello"));
    });
    let mut npcs = setup();
    let room = npcs.world.enclosing_locus(npcs.actor).unwrap();
    for _ in 0..128 {
        let body = npcs
            .world
            .spawn(musce::world::EntityBuilder::new())
            .unwrap();
        npcs.world
            .set_component(body, "creature", musce::world::Json::Null)
            .unwrap();
        npcs.world.move_entity(body, room).unwrap();
    }
    c.bench_function("dispatch/say_npc_128", |b| {
        b.iter(|| run(&mut npcs, "say hello"));
    });
}

criterion_group!(benches, look, go, say);
criterion_main!(benches);

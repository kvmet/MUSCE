//! Per-tick simulation cost: the work the tick loop does every tick when no
//! player is typing. It runs the reference game's real system set (`wander`, the
//! sequence sweep, and the `death_cry` reaction) through the engine's own
//! `run_systems`, the same function the host's tick step calls, so the bench
//! cannot drift from the real per-tick loop. Each iteration runs a fixed span of
//! ticks over a fresh seed and reports per-tick throughput, so the number is a
//! representative sim-second rather than the anomalously light first tick.
//!
//! The crowded case adds 128 controlled bodies without connections to isolate
//! the cost of gathering witnesses and staging observations.

use std::hint::black_box;
use std::time::SystemTime;

use criterion::{BatchSize, Criterion, Throughput, criterion_group, criterion_main};
use musce::action::{Actors, AffordanceRegistry, NoSessions, System, run_systems};
use musce::world::World;
use musce::{Register, Seed};

/// How many ticks one measured iteration advances. Long enough to cover the
/// sentry's patrol cadence and the torch's burn-out, so the average blends the
/// active and idle ticks of a real sim second.
const TICKS: u64 = 100;

/// A freshly registered and seeded reference world, plus the game's systems.
fn setup(crowd: usize) -> (World, AffordanceRegistry, Vec<System>) {
    let app = musce_ref::app();
    let register: Register = app.register;
    let seed: Seed = app.seed;
    let mut world = World::new();
    register(&mut world);
    seed(&mut world, None).unwrap();
    let actor = (app.choose_actor)(&world, None).unwrap();
    let room = world.enclosing_locus(actor).unwrap();
    for _ in 0..crowd {
        let witness = world.spawn(musce::world::EntityBuilder::new()).unwrap();
        world.move_entity(witness, room).unwrap();
        world
            .relate::<musce::world::Controls>(witness, actor)
            .unwrap();
    }
    world.take_facts();
    let affordances = (app.affordances)(&world, &app.caps).unwrap();
    (world, affordances, app.systems)
}

fn tick_work(c: &mut Criterion) {
    // No connections: audience resolution is exercised but drops every event,
    // isolating the systems' world work from delivery.
    let mut group = c.benchmark_group("tick_work");
    group.throughput(Throughput::Elements(TICKS));
    for (label, crowd) in [("seed_world", 0), ("crowd_128", 128)] {
        group.bench_function(label, |b| {
            b.iter_batched_ref(
                || setup(crowd),
                |(world, affordances, systems)| {
                    let mut queue = musce::action::ObservationQueue::default();
                    for t in 1..=TICKS {
                        queue.advance();
                        run_systems(
                            world,
                            affordances,
                            systems,
                            |_| Actors::default(),
                            &NoSessions,
                            t,
                            SystemTime::UNIX_EPOCH,
                            musce::action::Output::new(&mut queue, &mut |o| {
                                black_box(o);
                            }),
                        );
                        queue.check().unwrap();
                    }
                },
                BatchSize::SmallInput,
            );
        });
    }
    group.finish();
}

criterion_group!(benches, tick_work);
criterion_main!(benches);

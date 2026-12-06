//! Planner cost by axis. Each group moves one axis of the forward search (Known
//! values, horizon, schemas the goal cannot use, independent subgoals) over a
//! synthetic vocabulary, so the growth it shows belongs to that axis alone. The
//! `support` group measures one turn as the world grows, which isolates the
//! full-world commit check.
//!
//! Each point prints its meter units once, outside the timer: units count
//! search work exactly and do not depend on the machine. Throughput is set to
//! those units, so the report's elements per second is the machine's units per
//! second.

use std::collections::BTreeMap;
use std::hint::black_box;
use std::time::SystemTime;

use criterion::{BatchSize, BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use musce_action::schema::{
    ActionResults, AffordanceId, AffordanceSchema, ComponentId, Condition, Effect, Formula, Guard,
    OptionalEntity, Parameter, ParameterId, ParameterMode, RelationId, Resolution, Term, ValueSort,
};
use musce_action::state::{StateRegistry, WitnessDomain};
use musce_action::{
    AffordanceRegistry, AffordanceRegistryBuilder, Gate, HandlerOutcome, Meter, StagedEvent,
    SystemCtx, Verdict,
};
use musce_agency::plan::{Knowledge, Query, ResolutionPolicy, Route, Unit};
use musce_agency::{Driver, Next};
use musce_core::{Containment, EntityBuilder, EntityId, NamedComponent, Relation, World, marker};

marker!(Key, "bench_key");
marker!(Noise, "bench_noise");
marker!(Done0, "bench_done0");
marker!(Done1, "bench_done1");
marker!(Done2, "bench_done2");
marker!(Done3, "bench_done3");

const DONE: [&str; 4] = [Done0::TAG, Done1::TAG, Done2::TAG, Done3::TAG];

/// The vocabulary a point plans over.
///
/// - `grab(item)` puts `item` in the actor.
/// - `put(item, into)`, when `binary`, moves a held `item` into `into`.
/// - `finish_i(item)`, for each subgoal, marks the actor `Done_i` while it
///   holds a `Key`.
/// - `noise_j(item)`, for each distractor, marks `item` with `Noise`, which no
///   guard or goal reads.
struct Vocab {
    binary: bool,
    subgoals: usize,
    distractors: usize,
}

fn id(name: &str) -> ParameterId {
    ParameterId::new(name).unwrap()
}

fn input(name: &str, slot: u16) -> Parameter {
    Parameter::new(
        id(name),
        name,
        ValueSort::Entity,
        ParameterMode::Input,
        slot,
    )
    .unwrap()
}

fn containment() -> RelationId {
    RelationId::new(Containment::TARGET_TAG).unwrap()
}

fn component(tag: &str) -> ComponentId {
    ComponentId::new(tag).unwrap()
}

fn held(item: &str) -> Condition {
    Condition::RelationTarget {
        source: Term::Input(id(item)),
        relation: containment(),
        target: OptionalEntity::Is(Term::Actor),
    }
}

fn schema(
    name: &str,
    inputs: Vec<Parameter>,
    guards: Vec<Condition>,
    effects: Vec<Effect>,
) -> AffordanceSchema {
    AffordanceSchema::new(
        AffordanceId::new(name).unwrap(),
        name,
        inputs,
        guards
            .into_iter()
            .map(|guard| Guard::new(Formula::all(vec![guard]), "no"))
            .collect::<Vec<_>>(),
        effects,
        Gate::Open,
        Resolution::Deterministic,
    )
}

fn insert_done(world: &mut World, actor: EntityId, subgoal: usize) {
    match subgoal {
        0 => world.insert(actor, Done0),
        1 => world.insert(actor, Done1),
        2 => world.insert(actor, Done2),
        _ => world.insert(actor, Done3),
    }
    .unwrap();
}

fn registry(world: &World, vocab: &Vocab) -> AffordanceRegistry {
    let mut state = StateRegistry::new();
    state.register_component::<Key>().unwrap();
    state.register_component::<Noise>().unwrap();
    state.register_component::<Done0>().unwrap();
    state.register_component::<Done1>().unwrap();
    state.register_component::<Done2>().unwrap();
    state.register_component::<Done3>().unwrap();
    let mut builder = AffordanceRegistryBuilder::new(state);
    let grab = schema(
        "grab",
        vec![input("item", 0)],
        Vec::new(),
        vec![Effect::SetRelation {
            source: Term::Input(id("item")),
            relation: containment(),
            target: Term::Actor,
        }],
    );
    builder
        .register(grab, |ctx, action| {
            let item = action.inputs()[0].as_entity().unwrap();
            ctx.world.move_entity(item, ctx.actor()).unwrap();
            HandlerOutcome::committed(ActionResults::empty())
        })
        .unwrap();
    if vocab.binary {
        let put = schema(
            "put",
            vec![input("item", 0), input("into", 1)],
            vec![held("item")],
            vec![Effect::SetRelation {
                source: Term::Input(id("item")),
                relation: containment(),
                target: Term::Input(id("into")),
            }],
        );
        builder
            .register(put, |_, _| unreachable!("no measured route puts"))
            .unwrap();
    }
    for (subgoal, done) in DONE.iter().enumerate().take(vocab.subgoals) {
        let finish = schema(
            &format!("finish_{subgoal}"),
            vec![input("item", 0)],
            vec![
                held("item"),
                Condition::ComponentPresent {
                    entity: Term::Input(id("item")),
                    component: component(Key::TAG),
                    present: true,
                },
            ],
            vec![Effect::SetComponent {
                entity: Term::Actor,
                component: component(done),
            }],
        );
        builder
            .register(finish, move |ctx, _| {
                let actor = ctx.actor();
                insert_done(ctx.world, actor, subgoal);
                HandlerOutcome::committed(ActionResults::empty())
            })
            .unwrap();
    }
    for distractor in 0..vocab.distractors {
        let noise = schema(
            &format!("noise_{distractor}"),
            vec![input("item", 0)],
            Vec::new(),
            vec![Effect::SetComponent {
                entity: Term::Input(id("item")),
                component: component(Noise::TAG),
            }],
        );
        builder
            .register(noise, |_, _| unreachable!("no measured route makes noise"))
            .unwrap();
    }
    builder.build(world).unwrap()
}

fn goal(subgoals: usize) -> Formula {
    Formula::all(
        DONE[..subgoals]
            .iter()
            .map(|tag| Condition::ComponentPresent {
                entity: Term::Actor,
                component: component(tag),
                present: true,
            })
            .collect::<Vec<_>>(),
    )
}

/// An actor, `things` plain entities, and `padding` more the actor does not
/// know. With `key`, the first thing carries the `Key`.
struct Scene {
    world: World,
    actor: EntityId,
    things: Vec<EntityId>,
}

fn scene(things: usize, key: bool, padding: usize) -> Scene {
    let mut world = World::new();
    world.register_component::<Key>();
    world.register_component::<Noise>();
    world.register_component::<Done0>();
    world.register_component::<Done1>();
    world.register_component::<Done2>();
    world.register_component::<Done3>();
    let actor = world.spawn(EntityBuilder::new()).unwrap();
    let things: Vec<EntityId> = (0..things)
        .map(|_| world.spawn(EntityBuilder::new()).unwrap())
        .collect();
    if key {
        world.insert(things[0], Key).unwrap();
    }
    for _ in 0..padding {
        world.spawn(EntityBuilder::new()).unwrap();
    }
    Scene {
        world,
        actor,
        things,
    }
}

/// One planning point: a scene, its vocabulary, its goal, and its horizon.
struct Point {
    scene: Scene,
    registry: AffordanceRegistry,
    goal: Formula,
    horizon: usize,
}

impl Point {
    fn new(things: usize, key: bool, vocab: Vocab, horizon: usize) -> Self {
        let scene = scene(things, key, 0);
        let registry = registry(&scene.world, &vocab);
        Point {
            scene,
            registry,
            goal: goal(vocab.subgoals),
            horizon,
        }
    }

    fn plan(&self, verdict: &Verdict) -> (Option<Route>, u64) {
        let known = &self.scene.things;
        let query = Query {
            registry: &self.registry,
            world: &self.scene.world,
            goal: &self.goal,
            horizon: self.horizon,
            weights: &Unit,
            actor: self.scene.actor,
            verdict,
            policy: ResolutionPolicy {
                deterministic: true,
                contested: true,
            },
            known: known_inputs(&self.registry, known),
            witness: WitnessDomain::LiveKnown(known),
            excluded: Vec::new(),
        };
        let mut meter = Meter::new(u64::MAX);
        let route = query.plan(&mut meter).unwrap();
        (route, u64::MAX - meter.remaining())
    }
}

fn known_inputs(
    registry: &AffordanceRegistry,
    known: &[EntityId],
) -> BTreeMap<(AffordanceId, ParameterId), Vec<EntityId>> {
    registry
        .schemas()
        .flat_map(|schema| {
            schema
                .inputs()
                .map(|input| ((schema.id().clone(), input.id().clone()), known.to_vec()))
        })
        .collect()
}

/// Time `point`'s planning run under `name/label`, after printing its units and
/// checking it reaches the goal exactly when `reachable`.
fn bench_point(
    group: &mut criterion::BenchmarkGroup<'_, criterion::measurement::WallTime>,
    label: &str,
    parameter: usize,
    point: &Point,
    reachable: bool,
) {
    let verdict = Verdict::guest();
    let (route, units) = point.plan(&verdict);
    assert_eq!(route.is_some(), reachable, "{label} {parameter}");
    eprintln!("units {label}/{parameter}: {units}");
    group.throughput(Throughput::Elements(units));
    group.bench_with_input(BenchmarkId::new(label, parameter), point, |b, point| {
        b.iter(|| black_box(point.plan(&verdict)));
    });
}

fn unary(subgoals: usize, distractors: usize) -> Vocab {
    Vocab {
        binary: false,
        subgoals,
        distractors,
    }
}

fn binary() -> Vocab {
    Vocab {
        binary: true,
        subgoals: 1,
        distractors: 0,
    }
}

fn known(c: &mut Criterion) {
    let mut group = c.benchmark_group("known");
    group.sample_size(10);
    for things in [4, 8, 16, 32, 64, 128, 256] {
        for (label, key) in [("unary_reach", true), ("unary_none", false)] {
            bench_point(
                &mut group,
                label,
                things,
                &Point::new(things, key, unary(1, 0), 2),
                key,
            );
        }
    }
    for things in [4, 8, 16, 32, 64] {
        for (label, key) in [("binary_reach", true), ("binary_none", false)] {
            bench_point(
                &mut group,
                label,
                things,
                &Point::new(things, key, binary(), 2),
                key,
            );
        }
    }
    group.finish();
}

fn horizon(c: &mut Criterion) {
    let mut group = c.benchmark_group("horizon");
    group.sample_size(10);
    for horizon in 1..=4 {
        let point = Point::new(8, false, unary(1, 0), horizon);
        bench_point(&mut group, "unary_none", horizon, &point, false);
    }
    for horizon in 1..=3 {
        let point = Point::new(8, false, binary(), horizon);
        bench_point(&mut group, "binary_none", horizon, &point, false);
    }
    group.finish();
}

fn distractors(c: &mut Criterion) {
    let mut group = c.benchmark_group("distractors");
    group.sample_size(10);
    for distractors in [0, 4, 16, 64] {
        for (label, key) in [("reach", true), ("none", false)] {
            let point = Point::new(8, key, unary(1, distractors), 2);
            bench_point(&mut group, label, distractors, &point, key);
        }
    }
    group.finish();
}

fn interleave(c: &mut Criterion) {
    let mut group = c.benchmark_group("interleave");
    group.sample_size(10);
    for subgoals in 1..=4 {
        let point = Point::new(8, true, unary(subgoals, 0), subgoals + 1);
        bench_point(&mut group, "reach", subgoals, &point, true);
    }
    group.finish();
}

/// One turn (`next`, `perform`, `record`) of a one-subgoal pursuit
/// that knows only the key, in a world of `padding` more entities.
fn support(c: &mut Criterion) {
    let mut group = c.benchmark_group("support");
    group.sample_size(10);
    for padding in [100, 1_000, 10_000, 100_000] {
        group.throughput(Throughput::Elements(padding as u64));
        group.bench_function(BenchmarkId::new("turn", padding), |b| {
            b.iter_batched(
                || {
                    let scene = scene(1, true, padding);
                    let registry = registry(&scene.world, &unary(1, 0));
                    (scene, registry)
                },
                |(mut scene, registry)| {
                    let known = scene.things.clone();
                    let mut driver = Driver::new(scene.actor, goal(1), 2, u64::MAX);
                    let verdict = Verdict::guest();
                    let Next::Action(action) = driver.next(
                        &registry,
                        &verdict,
                        &Unit,
                        &Knowledge::here(known.to_vec()),
                        &scene.world,
                    ) else {
                        panic!("the key is in reach");
                    };
                    let mut out: Vec<StagedEvent> = Vec::new();
                    let result = SystemCtx::new(
                        &mut scene.world,
                        &registry,
                        0,
                        SystemTime::UNIX_EPOCH,
                        &[],
                        &mut out,
                    )
                    .perform(&verdict, &action);
                    driver.record(&registry, &scene.world, &result);
                    // Returned so criterion drops the world outside the timing.
                    black_box((driver, scene, registry))
                },
                BatchSize::LargeInput,
            );
        });
    }
    group.finish();
}

criterion_group!(benches, known, horizon, distractors, interleave, support);
criterion_main!(benches);

//! Agency cost over the reference vocabulary: one replan of a hungry mouse as
//! its room fills with items, one replan of a magpie fetching a bead across
//! rooms as the rooms fill, and one whole pursuit as the world around the
//! room grows. The reference schemas, guards, and knowledge policy are the real
//! ones, so this shows the branching a game sees; `plan_search` in
//! `musce_agency` isolates each axis on a synthetic vocabulary.

use std::hint::black_box;
use std::time::SystemTime;

use criterion::{BatchSize, BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use musce::action::schema::{
    ComponentId, Condition, Formula, Local, LocalId, OptionalEntity, RelationId, Term, ValueSort,
};
use musce::action::state::WitnessDomain;
use musce::action::{AffordanceRegistry, Meter, StagedEvent, SystemCtx, Verdict};
use musce::agency::plan::{Knowledge, KnowledgePolicy, Query, Request, ResolutionPolicy, Unit};
use musce::agency::{Driver, Next, Progress};
use musce::world::{Containment, EntityBuilder, EntityId, Json, Locus, Relation, World};
use musce_ref::agency::{BUDGET, HORIZON, Perception, known_here};

/// A registered reference world with a room holding a mouse, one crust of
/// bread, and `items - 1` other items, plus `padding` entities outside it.
struct Scene {
    world: World,
    registry: AffordanceRegistry,
    mouse: EntityId,
}

fn tagged(world: &mut World, tags: &[&str]) -> EntityId {
    let entity = world.spawn(EntityBuilder::new()).unwrap();
    for tag in tags {
        world.set_component(entity, tag, Json::Null).unwrap();
    }
    entity
}

fn scene(items: usize, padding: usize) -> Scene {
    let app = musce_ref::app();
    let mut world = World::new();
    (app.register)(&mut world);
    let room = world
        .spawn({
            let mut builder = EntityBuilder::new();
            builder.add(Locus);
            builder
        })
        .unwrap();
    let mouse = tagged(&mut world, &["creature"]);
    world.move_entity(mouse, room).unwrap();
    let bread = tagged(&mut world, &["item", "edible"]);
    world.move_entity(bread, room).unwrap();
    for _ in 1..items {
        let item = tagged(&mut world, &["item"]);
        world.move_entity(item, room).unwrap();
    }
    for _ in 0..padding {
        world.spawn(EntityBuilder::new()).unwrap();
    }
    let registry = (app.affordances)(&world, &app.caps).unwrap();
    Scene {
        world,
        registry,
        mouse,
    }
}

fn fed() -> Formula {
    Formula::all(vec![Condition::ComponentPresent {
        entity: Term::Actor,
        component: ComponentId::new("fed").unwrap(),
        present: true,
    }])
}

fn known(world: &World, mouse: EntityId) -> Vec<EntityId> {
    let mut known = known_here(world, mouse);
    known.extend_from_slice(world.contents(mouse));
    known
}

/// The query the mouse's driver plans on the first turn of a fresh pursuit.
fn query<'q>(
    scene: &'q Scene,
    goal: &'q Formula,
    known: &'q [EntityId],
    verdict: &'q Verdict,
) -> Query<'q> {
    Query {
        registry: &scene.registry,
        world: &scene.world,
        goal,
        horizon: HORIZON,
        weights: &Unit,
        actor: scene.mouse,
        verdict,
        policy: ResolutionPolicy {
            deterministic: true,
            contested: true,
        },
        known: scene
            .registry
            .schemas()
            .flat_map(|schema| {
                schema
                    .inputs()
                    .filter(|input| *input.sort() == ValueSort::Entity)
                    .map(|input| ((schema.id().clone(), input.id().clone()), known.to_vec()))
            })
            .collect(),
        witness: WitnessDomain::LiveKnown(known),
        excluded: Vec::new(),
    }
}

/// One full replan as the mouse's room fills. Each point prints its meter
/// units once, outside the timer, and sets them as throughput. The meter is
/// unbounded so the time is the whole search; the game's `BUDGET` abandons
/// this replan at 20 items.
fn replan(c: &mut Criterion) {
    let mut group = c.benchmark_group("replan");
    group.sample_size(10);
    let goal = fed();
    let verdict = Verdict::guest();
    for items in [5, 10, 20, 40] {
        let scene = scene(items, 0);
        let known = known(&scene.world, scene.mouse);
        let query = query(&scene, &goal, &known, &verdict);
        let mut meter = Meter::new(u64::MAX);
        let route = query.plan(&mut meter).unwrap();
        assert!(route.is_some(), "{items} items: no route");
        let units = u64::MAX - meter.remaining();
        eprintln!("units mouse/{items}: {units} (BUDGET {BUDGET})");
        group.throughput(Throughput::Elements(units));
        group.bench_with_input(BenchmarkId::new("mouse", items), &query, |b, query| {
            b.iter(|| black_box(query.plan(&mut Meter::new(u64::MAX)).unwrap()));
        });
    }
    group.finish();
}

/// A magpie in a loft with exits up to a roost, which holds its nest, and east
/// to a den, which holds a glass bead; `items - 1` plain items lie spread over
/// the three rooms.
fn magpie_scene(items: usize) -> (Scene, EntityId) {
    let app = musce_ref::app();
    let mut world = World::new();
    (app.register)(&mut world);
    let [loft, roost, den] = [(); 3].map(|()| {
        let mut builder = EntityBuilder::new();
        builder.add(Locus);
        world.spawn(builder).unwrap()
    });
    for (from, to) in [(loft, roost), (loft, den), (den, loft)] {
        let exit = tagged(&mut world, &["exit"]);
        world.relate_tag(exit, from, "leads_from").unwrap();
        world.relate_tag(exit, to, "leads_to").unwrap();
    }
    let magpie = tagged(&mut world, &["creature"]);
    world.move_entity(magpie, loft).unwrap();
    let nest = tagged(&mut world, &["container"]);
    world.move_entity(nest, roost).unwrap();
    world.relate_tag(magpie, nest, "nest").unwrap();
    let bead = tagged(&mut world, &["item", "shiny"]);
    world.move_entity(bead, den).unwrap();
    for room in [loft, roost, den].into_iter().cycle().take(items - 1) {
        let item = tagged(&mut world, &["item"]);
        world.move_entity(item, room).unwrap();
    }
    let registry = (app.affordances)(&world, &app.caps).unwrap();
    let scene = Scene {
        world,
        registry,
        mouse: magpie,
    };
    (scene, nest)
}

/// The hoarding drive's goal: some shiny thing in `nest`.
fn stowed(nest: EntityId) -> Formula {
    let x = LocalId::new("x").unwrap();
    Formula::new(
        vec![Local::new(x.clone(), ValueSort::Entity)],
        vec![
            Condition::RelationTarget {
                source: Term::Local(x.clone()),
                relation: RelationId::new(Containment::TARGET_TAG).unwrap(),
                target: OptionalEntity::Is(Term::Constant(nest.into())),
            },
            Condition::ComponentPresent {
                entity: Term::Local(x),
                component: ComponentId::new("shiny").unwrap(),
                present: true,
            },
        ],
    )
}

/// One full request as the magpie's three rooms fill: the query over what it
/// perceives finds no route, and the query over the flat rung walks to the den,
/// takes the bead, walks to the roost, and stows it. Units print as in
/// [`replan`].
fn fetch(c: &mut Criterion) {
    let mut group = c.benchmark_group("replan");
    group.sample_size(10);
    let verdict = Verdict::guest();
    for items in [5, 10, 20, 40] {
        let (scene, nest) = magpie_scene(items);
        let goal = stowed(nest);
        let knowledge = Perception.knowledge(&scene.world, scene.mouse);
        let request = Request {
            registry: &scene.registry,
            world: &scene.world,
            goal: &goal,
            horizon: HORIZON,
            weights: &Unit,
            actor: scene.mouse,
            verdict: &verdict,
            policy: ResolutionPolicy {
                deterministic: true,
                contested: true,
            },
            excluded: Vec::new(),
        };
        let mut meter = Meter::new(u64::MAX);
        let route = request.plan(&knowledge, &mut meter).unwrap();
        assert!(route.is_some(), "{items} items: no route");
        let units = u64::MAX - meter.remaining();
        eprintln!("units magpie/{items}: {units} (BUDGET {BUDGET})");
        group.throughput(Throughput::Elements(units));
        group.bench_with_input(BenchmarkId::new("magpie", items), &request, |b, request| {
            b.iter(|| black_box(request.plan(&knowledge, &mut Meter::new(u64::MAX)).unwrap()));
        });
    }
    group.finish();
}

/// A whole `take -> eat` pursuit, planned and performed with every commit
/// checked, in a world of `padding` entities beyond the room.
fn pursuit(c: &mut Criterion) {
    let mut group = c.benchmark_group("pursuit");
    group.sample_size(10);
    for padding in [100, 1_000, 10_000] {
        group.throughput(Throughput::Elements(padding as u64));
        group.bench_function(BenchmarkId::new("mouse", padding), |b| {
            b.iter_batched(
                || scene(10, padding),
                |mut scene| {
                    let mut driver = Driver::new(scene.mouse, fed(), HORIZON, BUDGET);
                    let verdict = Verdict::guest();
                    let progress = loop {
                        let known = known(&scene.world, scene.mouse);
                        let action = match driver.next(
                            &scene.registry,
                            &verdict,
                            &Unit,
                            &Knowledge::here(known.to_vec()),
                            &scene.world,
                        ) {
                            Next::Action(action) => action,
                            Next::Complete(progress) => break progress,
                            other => panic!("unexpected {other:?}"),
                        };
                        let mut out: Vec<StagedEvent> = Vec::new();
                        let result = SystemCtx::new(
                            &mut scene.world,
                            &scene.registry,
                            0,
                            SystemTime::UNIX_EPOCH,
                            &[],
                            &mut out,
                        )
                        .perform(&verdict, &action);
                        driver.record(&scene.registry, &scene.world, &result);
                    };
                    assert_eq!(progress, Progress::Achieved);
                    // Returned so criterion drops the world outside the timing.
                    black_box((progress, scene))
                },
                BatchSize::LargeInput,
            );
        });
    }
    group.finish();
}

criterion_group!(benches, replan, fetch, pursuit);
criterion_main!(benches);

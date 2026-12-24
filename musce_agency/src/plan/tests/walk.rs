//! D4.13's request over a room graph: rooms A, B, and C, exits `ab` and `bc`,
//! and a barred exit `ac`. `go(exit, to)` moves the actor through an exit out
//! of its room, and `take(item)` holds an item in the actor's room. The goal
//! is to hold a marked item.

use musce_core::{Cascade, Component, Id, marker};

use super::*;

mod belief;
mod travel;
use crate::plan::estimate::Filter;
use crate::plan::guided::Edges;
use crate::plan::walk::Walk;
use crate::plan::{Knowledge, Request, Rung};

marker!(Barred, "walk_barred");
marker!(Marked, "walk_marked");

/// An exit's origin.
struct LeadsFrom;

impl Relation for LeadsFrom {
    const ACYCLIC: bool = false;
    const ON_TARGET_DESPAWN: Cascade = Cascade::DespawnSources;
    const TARGET_TAG: &'static str = "walk_leads_from";
}

/// An exit's destination.
struct LeadsTo;

impl Relation for LeadsTo {
    const ACYCLIC: bool = false;
    const ON_TARGET_DESPAWN: Cascade = Cascade::DespawnSources;
    const TARGET_TAG: &'static str = "walk_leads_to";
}

struct Map {
    world: World,
    registry: AffordanceRegistry,
    goal: Formula,
    actor: EntityId,
    rooms: [EntityId; 3],
    ab: EntityId,
    bc: EntityId,
    ac: EntityId,
}

fn local(name: &str) -> Term {
    Term::Local(LocalId::new(name).unwrap())
}

fn relation<R: Relation>() -> RelationId {
    RelationId::new(R::TARGET_TAG).unwrap()
}

fn component_id<C: Component>() -> ComponentId {
    ComponentId::new(C::STORED_AS).unwrap()
}

/// The actor in room A, with `marked[r]` marked items in each room `r`.
fn map(marked: [usize; 3]) -> Map {
    map_with(marked, Vec::new())
}

/// `map` with `extra` registered after `go` and `take`.
fn map_with(marked: [usize; 3], extra: Vec<AffordanceSchema>) -> Map {
    let mut world = World::new();
    world.register_relation::<LeadsFrom>();
    world.register_relation::<LeadsTo>();
    world.register_component::<Barred>();
    world.register_component::<Marked>();
    let spawn = |world: &mut World, build: fn(&mut EntityBuilder)| {
        let mut entity = EntityBuilder::new();
        build(&mut entity);
        world.spawn(entity).unwrap()
    };
    let rooms = [(); 3].map(|_| {
        spawn(&mut world, |entity| {
            entity.add(Locus);
        })
    });
    let actor = spawn(&mut world, |_| {});
    world.move_entity(actor, rooms[0]).unwrap();
    for (room, count) in rooms.iter().zip(marked) {
        for _ in 0..count {
            let item = spawn(&mut world, |entity| {
                entity.add(Marked);
            });
            world.move_entity(item, *room).unwrap();
        }
    }
    let mut exit = |from: usize, to: usize| {
        let exit = spawn(&mut world, |_| {});
        world.relate::<LeadsFrom>(exit, rooms[from]).unwrap();
        world.relate::<LeadsTo>(exit, rooms[to]).unwrap();
        exit
    };
    let (ab, bc, ac) = (exit(0, 1), exit(1, 2), exit(0, 2));
    world.insert(ac, Barred).unwrap();

    let entity = |name| Term::Input(param(name));
    let here = || Local::new(LocalId::new("here").unwrap(), ValueSort::Entity);
    let go = schema(
        "go",
        vec![input("exit", 0), input("to", 1)],
        vec![
            Guard::new(
                Formula::all(vec![Condition::RelationTarget {
                    source: entity("exit"),
                    relation: relation::<LeadsTo>(),
                    target: OptionalEntity::Is(entity("to")),
                }]),
                "goes elsewhere",
            ),
            Guard::new(
                Formula::new(
                    vec![here()],
                    vec![
                        Condition::LocusOf {
                            entity: Term::Actor,
                            locus: OptionalEntity::Is(local("here")),
                        },
                        Condition::RelationTarget {
                            source: entity("exit"),
                            relation: relation::<LeadsFrom>(),
                            target: OptionalEntity::Is(local("here")),
                        },
                    ],
                ),
                "not here",
            ),
            Guard::new(
                Formula::all(vec![Condition::ComponentPresent {
                    entity: entity("exit"),
                    component: component_id::<Barred>(),
                    present: false,
                }]),
                "barred",
            ),
        ],
        vec![
            Effect::SetRelation {
                source: Term::Actor,
                relation: containment(),
                target: entity("to"),
            },
            Effect::SetLocus {
                entity: Term::Actor,
                locus: entity("to"),
            },
        ],
        Gate::Open,
        Resolution::Contested,
    );
    let take = schema(
        "take",
        vec![input("item", 0)],
        vec![Guard::new(
            Formula::new(
                vec![here()],
                vec![
                    Condition::LocusOf {
                        entity: Term::Actor,
                        locus: OptionalEntity::Is(local("here")),
                    },
                    Condition::RelationTarget {
                        source: entity("item"),
                        relation: containment(),
                        target: OptionalEntity::Is(local("here")),
                    },
                ],
            ),
            "not here",
        )],
        vec![Effect::SetRelation {
            source: entity("item"),
            relation: containment(),
            target: Term::Actor,
        }],
        Gate::Open,
        Resolution::Deterministic,
    );

    let mut state = StateRegistry::new();
    state.register_relation::<Containment>().unwrap();
    state.register_relation::<LeadsFrom>().unwrap();
    state.register_relation::<LeadsTo>().unwrap();
    state.register_component::<Locus>().unwrap();
    state.register_component::<Barred>().unwrap();
    state.register_component::<Marked>().unwrap();
    state.register_component::<Id>().unwrap();
    state
        .register_component::<RelTarget<Containment>>()
        .unwrap();
    state.register_component::<RelTarget<LeadsFrom>>().unwrap();
    state.register_component::<RelTarget<LeadsTo>>().unwrap();
    let mut builder = AffordanceRegistryBuilder::new(state);
    for schema in [go, take].into_iter().chain(extra) {
        builder
            .register(schema, |_, _| {
                HandlerOutcome::committed(ActionResults::empty())
            })
            .unwrap();
    }
    let registry = builder.build(&world).unwrap();
    let thing = || Local::new(LocalId::new("thing").unwrap(), ValueSort::Entity);
    let goal = Formula::new(
        vec![thing()],
        vec![
            Condition::RelationTarget {
                source: local("thing"),
                relation: containment(),
                target: OptionalEntity::Is(Term::Actor),
            },
            Condition::ComponentPresent {
                entity: local("thing"),
                component: component_id::<Marked>(),
                present: true,
            },
        ],
    );
    Map {
        world,
        registry,
        goal,
        actor,
        rooms,
        ab,
        bc,
        ac,
    }
}

impl Map {
    /// The entities each room contains.
    fn contents(&self, room: EntityId) -> Vec<EntityId> {
        self.world.sources_of::<Containment>(room).to_vec()
    }

    /// What the actor perceives: room A and its contents.
    fn here(&self) -> Vec<EntityId> {
        let mut here = vec![self.rooms[0]];
        here.extend(self.contents(self.rooms[0]));
        here
    }

    /// What the actor perceives, and one rung that knows every room and
    /// exit and the contents of each of `rooms`.
    fn knowledge(&self, rooms: &[usize]) -> Knowledge {
        let mut known = self.rooms.to_vec();
        known.extend([self.ab, self.bc, self.ac]);
        for &room in rooms {
            known.extend(self.contents(self.rooms[room]));
        }
        Knowledge {
            here: self.here(),
            rungs: vec![Rung {
                known,
                beliefs: Vec::new(),
            }],
        }
    }

    fn request<'q>(
        &'q self,
        weights: &'q dyn Weights,
        verdict: &'q Verdict,
        excluded: Vec<Action>,
    ) -> Request<'q> {
        Request {
            registry: &self.registry,
            world: &self.world,
            goal: &self.goal,
            horizon: 1,
            weights,
            actor: self.actor,
            verdict,
            policy: BOTH,
            excluded,
        }
    }

    /// The request's route over `knowledge`, with no exclusions.
    fn plan(&self, weights: &dyn Weights, knowledge: &Knowledge) -> Option<Route> {
        let guest = Verdict::guest();
        self.request(weights, &guest, Vec::new())
            .plan(knowledge, &mut Meter::new(u64::MAX))
            .unwrap()
    }

    fn go(&self, exit: EntityId, to: usize) -> Action {
        ground("go", self.actor, &[exit, self.rooms[to]])
    }

    fn take(&self, room: usize) -> Action {
        let item = self
            .contents(self.rooms[room])
            .into_iter()
            .find(|&entity| self.world.get::<Marked>(entity).is_some())
            .expect("the room holds a marked item");
        ground("take", self.actor, &[item])
    }
}

fn route_actions(route: &Route) -> Vec<Action> {
    route.steps.iter().map(|step| step.action.clone()).collect()
}

/// A step through `toll` weighs 5, and every other step 1.
struct Toll(EntityId);

impl Weights for Toll {
    fn weight(&self, _: &World, _: &[PlannedAction], action: &PlannedAction) -> u64 {
        if action.inputs.contains(&PlanArgument::Known(self.0)) {
            5
        } else {
            1
        }
    }
}

#[test]
fn a_route_walks_to_the_room_that_holds_the_goal_past_a_barred_exit() {
    let map = map([0, 0, 1]);
    let route = map.plan(&Unit, &map.knowledge(&[1, 2])).unwrap();
    assert_eq!(
        route_actions(&route),
        [map.go(map.ab, 1), map.go(map.bc, 2), map.take(2)]
    );
    assert_eq!(route.cost, 3);
}

#[test]
fn an_unbarred_exit_is_an_edge() {
    let mut map = map([0, 0, 1]);
    map.world.remove::<Barred>(map.ac).unwrap();
    let route = map.plan(&Unit, &map.knowledge(&[1, 2])).unwrap();
    assert_eq!(route_actions(&route), [map.go(map.ac, 2), map.take(2)]);
}

#[test]
fn rooms_are_planned_in_order_of_walk_cost() {
    let mut map = map([0, 1, 1]);
    map.world.remove::<Barred>(map.ac).unwrap();
    let knowledge = map.knowledge(&[1, 2]);
    let route = map.plan(&Toll(map.ab), &knowledge).unwrap();
    assert_eq!(route_actions(&route), [map.go(map.ac, 2), map.take(2)]);
    assert_eq!(route.cost, 2);
    let route = map.plan(&Toll(map.ac), &knowledge).unwrap();
    assert_eq!(route_actions(&route), [map.go(map.ab, 1), map.take(1)]);
}

#[test]
fn fixed_costs_choose_a_cheaper_walk_to_the_same_room() {
    let mut map = map([0, 0, 1]);
    map.world.remove::<Barred>(map.ac).unwrap();
    let route = map.plan(&Toll(map.ac), &map.knowledge(&[2])).unwrap();
    assert_eq!(
        route_actions(&route),
        [map.go(map.ab, 1), map.go(map.bc, 2), map.take(2)]
    );
    assert_eq!(route.cost, 3);
}

#[test]
fn the_first_plan_takes_what_the_actor_perceives() {
    let map = map([1, 1, 0]);
    let route = map.plan(&Unit, &map.knowledge(&[1])).unwrap();
    assert_eq!(route_actions(&route), [map.take(0)]);
}

#[test]
fn an_item_no_rung_knows_is_not_planned() {
    let map = map([0, 0, 1]);
    assert!(map.plan(&Unit, &map.knowledge(&[1])).is_none());
    assert!(map.plan(&Unit, &Knowledge::here(map.here())).is_none());
}

#[test]
fn an_excluded_step_is_not_an_edge() {
    let map = map([0, 0, 1]);
    let guest = Verdict::guest();
    let request = map.request(&Unit, &guest, vec![map.go(map.ab, 1)]);
    let found = request
        .plan(&map.knowledge(&[1, 2]), &mut Meter::new(u64::MAX))
        .unwrap();
    assert!(found.is_none());
}

#[test]
fn the_request_charges_one_meter() {
    let map = map([0, 0, 1]);
    let knowledge = map.knowledge(&[1, 2]);
    let guest = Verdict::guest();
    let request = map.request(&Unit, &guest, Vec::new());
    let mut meter = Meter::new(u64::MAX);
    request.plan(&knowledge, &mut meter).unwrap().unwrap();
    let spent = u64::MAX - meter.remaining();
    assert!(
        request
            .plan(&knowledge, &mut Meter::new(spent))
            .unwrap()
            .is_some()
    );
    assert!(matches!(
        request.plan(&knowledge, &mut Meter::new(spent - 1)),
        Err(Abort::Exhausted)
    ));
}

/// The rung knows a marked item in C, so the goal holds at the rung's root,
/// but the driver checks the goal over what the actor perceives, which does
/// not witness it: the rung's empty route is no route.
#[test]
fn a_rung_where_the_goal_already_holds_is_no_route() {
    let mut map = map([0, 0, 1]);
    let item = map.contents(map.rooms[2])[0];
    let x = LocalId::new("x").unwrap();
    map.goal = Formula::new(
        vec![Local::new(x.clone(), ValueSort::Entity)],
        vec![
            Condition::RelationTarget {
                source: Term::Local(x.clone()),
                relation: containment(),
                target: OptionalEntity::Is(Term::Constant(Value::Entity(map.rooms[2]))),
            },
            Condition::ComponentPresent {
                entity: Term::Local(x),
                component: component_id::<Marked>(),
                present: true,
            },
        ],
    );
    let knowledge = map.knowledge(&[2]);
    assert!(knowledge.rungs[0].known.contains(&item));
    assert!(map.plan(&Unit, &knowledge).is_none());
}

/// Under travel, a pure movement label is no edge of its own: a walk before
/// a step takes its place.
#[test]
fn travel_offers_no_pure_movement_label() {
    let map = map([0, 0, 1]);
    let knowledge = map.knowledge(&[2]);
    let guest = Verdict::guest();
    let request = map.request(&Unit, &guest, Vec::new());
    let query = request.query(&knowledge.rungs[0].known, 1);
    let mut meter = Meter::new(u64::MAX);
    let table = query.table(&mut meter).unwrap();
    let root = Node::new(&map.world);
    let mut edges = |edges| {
        let mut estimate = query.estimate(&table, &root, 1, &mut meter).unwrap();
        query
            .filtered_labels(
                &table,
                &mut Filter::default(),
                &mut estimate,
                &root,
                &[],
                &Bindings::default(),
                edges,
                &mut meter,
            )
            .unwrap()
    };
    assert_eq!(actions(&edges(Edges::Labels)), [map.go(map.ab, 1)]);
    assert!(edges(Edges::Travel).is_empty());
}

/// The actor sits in a box in room A, so its locus is the room and its
/// container is the box.
#[test]
fn exits_bind_by_guard_in_known_order() {
    let mut map = map([0, 0, 0]);
    map.world.remove::<Barred>(map.ac).unwrap();
    let boxed = map.world.spawn(EntityBuilder::new()).unwrap();
    map.world.move_entity(boxed, map.rooms[0]).unwrap();
    map.world.move_entity(map.actor, boxed).unwrap();
    let knowledge = map.knowledge(&[1, 2]);
    let guest = Verdict::guest();
    let request = map.request(&Unit, &guest, Vec::new());
    let query = request.query(&knowledge.rungs[0].known, 1);
    let root = Node::new(&map.world);
    let labels = labels_at(&query, &root);
    assert_eq!(
        labels,
        unbound_labels(&query, &root, &[], &Bindings::default())
    );
    assert_eq!(actions(&labels), [map.go(map.ab, 1), map.go(map.ac, 2)]);
}

/// D4.10.2 leaves the actor's containment free, in both of its forms, so the
/// estimate is the same wherever the actor stands.
#[test]
fn the_estimate_reads_no_actor_containment() {
    let mut map = map([0, 0, 0]);
    let room = Term::Constant(Value::Entity(map.rooms[2]));
    let goals = [
        Condition::RelationTarget {
            source: Term::Actor,
            relation: containment(),
            target: OptionalEntity::Is(room),
        },
        Condition::ComponentPresent {
            entity: Term::Actor,
            component: component_id::<RelTarget<Containment>>(),
            present: false,
        },
    ];
    for goal in goals {
        map.goal = Formula::all(vec![goal]);
        let knowledge = map.knowledge(&[1, 2]);
        let guest = Verdict::guest();
        let request = map.request(&Unit, &guest, Vec::new());
        let query = request.query(&knowledge.rungs[0].known, 2);
        let mut meter = Meter::new(u64::MAX);
        let table = query.table(&mut meter).unwrap();
        let root = Node::new(&map.world);
        let go = map.go(map.ab, 1);
        let schema = map.registry.schema(go.affordance()).unwrap();
        let moved = map
            .registry
            .state()
            .successors(&root, schema, &go, &mut meter)
            .unwrap()
            .remove(0)
            .node;
        for node in [&root, &moved] {
            let estimate = query.estimate(&table, node, 2, &mut meter).unwrap();
            assert!(!estimate.dead && estimate.key == 0, "{:?}", map.goal);
        }
    }
}

/// A step weighs one more than the steps before it.
struct Mounting;

impl Weights for Mounting {
    fn weight(&self, _: &World, prefix: &[PlannedAction], _: &PlannedAction) -> u64 {
        1 + prefix.len() as u64
    }
}

#[test]
fn a_walk_weight_reads_the_whole_prefix() {
    let map = map([0, 0, 1]);
    let route = map.plan(&Mounting, &map.knowledge(&[2])).unwrap();
    assert_eq!(
        route_actions(&route),
        [map.go(map.ab, 1), map.go(map.bc, 2), map.take(2)]
    );
    assert_eq!(route.cost, 1 + 2 + 3);
}

/// The goal names the item in C, so the root estimate reads the horizon: a
/// horizon of one step after a two-step walk leaves the take.
#[test]
fn the_horizon_counts_the_steps_after_the_walk() {
    let mut map = map([0, 0, 1]);
    let item = map.contents(map.rooms[2])[0];
    map.goal = Formula::all(vec![Condition::RelationTarget {
        source: Term::Constant(Value::Entity(item)),
        relation: containment(),
        target: OptionalEntity::Is(Term::Actor),
    }]);
    let route = map.plan(&Unit, &map.knowledge(&[2])).unwrap();
    assert_eq!(
        route_actions(&route),
        [map.go(map.ab, 1), map.go(map.bc, 2), map.take(2)]
    );
}

/// The rooms each walk from `start` reaches, in order, with the steps it adds
/// to `start`.
fn walked(query: &Query<'_>, start: Walk<'_>) -> Vec<(EntityId, Vec<Action>)> {
    let from = start.steps.len();
    let mut rooms = Vec::new();
    query
        .walks(start, &mut Meter::new(u64::MAX), |room, walk, _| {
            let steps = walk.steps[from..].iter().map(|step| step.action.clone());
            rooms.push((room, steps.collect()));
            Ok(std::ops::ControlFlow::<()>::Continue(()))
        })
        .unwrap();
    rooms
}

fn input(name: &str, slot: u16) -> Parameter {
    Parameter::new(
        param(name),
        name,
        ValueSort::Entity,
        ParameterMode::Input,
        slot,
    )
    .unwrap()
}

/// An open, input-only schema over `to` with `effects`.
fn mover(name: &str, effects: Vec<Effect>) -> AffordanceSchema {
    schema(
        name,
        vec![parameter("to", ValueSort::Entity, ParameterMode::Input)],
        Vec::new(),
        effects,
        Gate::Open,
        Resolution::Deterministic,
    )
}

fn moves_to(place: &str) -> Vec<Effect> {
    vec![
        Effect::SetRelation {
            source: Term::Actor,
            relation: containment(),
            target: Term::Input(param(place)),
        },
        Effect::SetLocus {
            entity: Term::Actor,
            locus: Term::Input(param(place)),
        },
    ]
}

#[test]
fn arrival_can_establish_the_containment_link() {
    let mut map = map_with([0; 3], vec![mover("enter", moves_to("to"))]);
    map.world.unrelate::<Containment>(map.actor);
    let destination = map.rooms[1];
    let knowledge = Knowledge::here(vec![destination]);
    map.goal = Formula::all(vec![Condition::ComponentPresent {
        entity: Term::Actor,
        component: component_id::<RelTarget<Containment>>(),
        present: true,
    }]);
    let route = map.plan(&Unit, &knowledge).unwrap();
    assert_eq!(
        route_actions(&route),
        [ground("enter", map.actor, &[destination])]
    );
}

#[test]
fn an_arrival_cannot_start_another_walk() {
    let mut map = map_with([0; 3], vec![mover("enter", moves_to("to"))]);
    let [a, b, _] = map.rooms;
    let boxed = map.world.spawn(EntityBuilder::new()).unwrap();
    map.world.move_entity(boxed, a).unwrap();
    map.world.move_entity(map.actor, boxed).unwrap();
    // Leaving and returning would put the actor directly in its starting room.
    map.goal = Formula::all(vec![Condition::RelationTarget {
        source: Term::Actor,
        relation: containment(),
        target: OptionalEntity::Is(Term::Constant(Value::Entity(a))),
    }]);
    let guest = Verdict::guest();
    let request = map.request(&Unit, &guest, vec![]);
    let known = [a, b];
    let query = request.query(&known, 2);
    let root = Node::new(&map.world);
    assert!(!travel::reaches(
        &query,
        &root,
        &mut vec![],
        &Bindings::default(),
        2,
        None
    ));
    assert_eq!(query.travel(root, &mut Meter::new(u64::MAX)), Ok(None));
}

#[test]
fn a_walk_from_a_modeled_node_reads_its_doors() {
    let unbar = schema(
        "unbar",
        vec![parameter("exit", ValueSort::Entity, ParameterMode::Input)],
        Vec::new(),
        vec![Effect::RemoveComponent {
            entity: Term::Input(param("exit")),
            component: component_id::<Barred>(),
        }],
        Gate::Open,
        Resolution::Deterministic,
    );
    let map = map_with([0, 0, 0], vec![unbar]);
    let knowledge = map.knowledge(&[]);
    let guest = Verdict::guest();
    let request = map.request(&Unit, &guest, Vec::new());
    let query = request.query(&knowledge.rungs[0].known, 1);
    let [a, b, c] = map.rooms;
    assert_eq!(
        walked(&query, Walk::root(Node::new(&map.world))),
        [
            (a, vec![]),
            (b, vec![map.go(map.ab, 1)]),
            (c, vec![map.go(map.ab, 1), map.go(map.bc, 2)]),
        ]
    );
    let opened = ground("unbar", map.actor, &[map.ac]);
    let schema = map.registry.schema(opened.affordance()).unwrap();
    let mut meter = Meter::new(u64::MAX);
    let node = map
        .registry
        .state()
        .successors(&Node::new(&map.world), schema, &opened, &mut meter)
        .unwrap()
        .remove(0);
    let planned = PlannedAction {
        step: StepId(0),
        affordance: id("unbar"),
        inputs: vec![PlanArgument::Known(map.ac)].into(),
    };
    let start = Walk {
        node: node.node,
        prefix: vec![planned.clone()],
        bindings: Bindings::default(),
        steps: vec![RouteStep {
            planned,
            action: opened,
            results: node.results,
        }],
        cost: 1,
    };
    let walks = walked(&query, start);
    assert!(walks.contains(&(c, vec![map.go(map.ac, 2)])), "{walks:?}");
}

#[test]
fn only_a_pure_movement_schema_is_a_walk_edge() {
    let mut adorn = moves_to("to");
    adorn.push(Effect::SetComponent {
        entity: Term::Actor,
        component: component_id::<Marked>(),
    });
    let aside = schema(
        "aside",
        vec![input("to", 0), input("via", 1)],
        Vec::new(),
        vec![
            Effect::SetLocus {
                entity: Term::Actor,
                locus: Term::Input(param("to")),
            },
            Effect::SetRelation {
                source: Term::Actor,
                relation: containment(),
                target: Term::Input(param("via")),
            },
        ],
        Gate::Open,
        Resolution::Deterministic,
    );
    let awake = schema(
        "awake",
        vec![
            input("to", 0),
            parameter("made", ValueSort::Entity, ParameterMode::Result),
        ],
        Vec::new(),
        moves_to("to"),
        Gate::Open,
        Resolution::Deterministic,
    );
    let map = map_with(
        [0, 0, 0],
        vec![
            mover("adorn", adorn),
            aside,
            awake,
            mover("blink", moves_to("to")),
        ],
    );
    let knowledge = map.knowledge(&[]);
    let guest = Verdict::guest();
    let request = map.request(&Unit, &guest, Vec::new());
    let query = request.query(&knowledge.rungs[0].known, 1);
    let blink = |room: usize| ground("blink", map.actor, &[map.rooms[room]]);
    let reached: Vec<_> = walked(&query, Walk::root(Node::new(&map.world)))
        .into_iter()
        .map(|(_, steps)| steps)
        .collect();
    assert_eq!(reached, [vec![], vec![blink(1)], vec![blink(2)]]);
}

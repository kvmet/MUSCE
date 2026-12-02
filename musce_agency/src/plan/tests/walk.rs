//! D4.13's request over a room graph: rooms A, B, and C, exits `ab` and `bc`,
//! and a barred exit `ac`. `go(exit, to)` moves the actor through an exit out
//! of its room, and `take(item)` holds an item in the actor's room. The goal
//! is to hold a marked item.

use std::collections::BTreeMap;

use musce_core::{Cascade, Component, Id, marker};

use super::*;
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

    let input = |name, slot| {
        Parameter::new(
            param(name),
            name,
            ValueSort::Entity,
            ParameterMode::Input,
            slot,
        )
        .unwrap()
    };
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
    for schema in [go, take] {
        builder
            .register(schema, |_, _| {
                HandlerOutcome::committed(ActionOutcome::empty())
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
    /// exit, with each of `rooms` known down to its contents.
    fn knowledge(&self, rooms: &[usize]) -> Knowledge {
        let mut map = self.rooms.to_vec();
        map.extend([self.ab, self.bc, self.ac]);
        Knowledge {
            here: self.here(),
            rungs: vec![Rung {
                map,
                rooms: rooms
                    .iter()
                    .map(|&room| (self.rooms[room], self.contents(self.rooms[room])))
                    .collect::<BTreeMap<_, _>>(),
            }],
        }
    }

    fn request<'q>(
        &'q self,
        weights: &'q dyn Weights,
        verdict: &'q Verdict,
        excluded: Vec<GroundAction>,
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

    fn go(&self, exit: EntityId, to: usize) -> GroundAction {
        ground("go", self.actor, &[exit, self.rooms[to]])
    }

    fn take(&self, room: usize) -> GroundAction {
        let item = self
            .contents(self.rooms[room])
            .into_iter()
            .find(|&entity| self.world.get::<Marked>(entity).is_some())
            .expect("the room holds a marked item");
        ground("take", self.actor, &[item])
    }
}

fn route_actions(route: &Route) -> Vec<GroundAction> {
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
fn the_first_plan_takes_what_the_actor_perceives() {
    let map = map([1, 1, 0]);
    let route = map.plan(&Unit, &map.knowledge(&[1])).unwrap();
    assert_eq!(route_actions(&route), [map.take(0)]);
}

#[test]
fn a_room_the_rung_does_not_name_is_not_planned() {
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
    let query = request.query(&knowledge.rungs[0].map, 1);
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
        let query = request.query(&knowledge.rungs[0].map, 2);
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

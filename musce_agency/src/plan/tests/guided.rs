//! D4.11 against D4.8's search: the guided search finds a route exactly when
//! the reference search does, and every route it returns replays. Each scene
//! below has a route only through one row of D4.10.2's achiever table, so a
//! table missing that row cuts the route as a dead end.

use musce_core::{Cascade, Component, Controls, Focus, Id, marker};

use super::*;

mod differential;

marker!(Mark, "guided_mark");

/// A relation whose target's death destroys its sources.
struct Bound;

impl Relation for Bound {
    const ACYCLIC: bool = false;
    const ON_TARGET_DESPAWN: Cascade = Cascade::DespawnSources;
    const TARGET_TAG: &'static str = "bound_to";
}

struct Scene {
    world: World,
    registry: AffordanceRegistry,
    actor: EntityId,
    first: EntityId,
    second: EntityId,
}

/// The actor and two plain entities, set up by `build`, under `schemas`.
fn scene(schemas: Vec<AffordanceSchema>, build: impl FnOnce(&mut World, [EntityId; 3])) -> Scene {
    let mut world = World::new();
    world.register_relation::<Bound>();
    world.register_component::<Mark>();
    let [actor, first, second] =
        std::array::from_fn(|_| world.spawn(EntityBuilder::new()).unwrap());
    build(&mut world, [actor, first, second]);
    let registry = registry(&world, schemas).expect("the scene's schemas register");
    Scene {
        world,
        registry,
        actor,
        first,
        second,
    }
}

fn registry(world: &World, schemas: Vec<AffordanceSchema>) -> Option<AffordanceRegistry> {
    let mut state = StateRegistry::new();
    state.register_relation::<Controls>().unwrap();
    state.register_relation::<Focus>().unwrap();
    state.register_relation::<Bound>().unwrap();
    state.register_component::<Mark>().unwrap();
    state.register_component::<Id>().unwrap();
    state
        .register_component::<RelTarget<Containment>>()
        .unwrap();
    state.register_component::<RelTarget<Controls>>().unwrap();
    state.register_component::<RelTarget<Focus>>().unwrap();
    let mut builder = AffordanceRegistryBuilder::new(state);
    for schema in schemas {
        builder
            .register(schema, |_, _| {
                HandlerOutcome::committed(ActionResults::empty())
            })
            .ok()?;
    }
    builder.build(world).ok()
}

/// Every input of every schema knows the actor and both entities.
fn guided_query<'q>(
    scene: &'q Scene,
    goal: &'q Formula,
    horizon: usize,
    verdict: &'q Verdict,
) -> Query<'q> {
    let everyone = vec![scene.actor, scene.first, scene.second];
    Query {
        registry: &scene.registry,
        world: &scene.world,
        goal,
        horizon,
        weights: &Unit,
        actor: scene.actor,
        verdict,
        policy: BOTH,
        known: scene
            .registry
            .schemas()
            .flat_map(|schema| {
                schema
                    .inputs()
                    .map(|input| ((schema.id().clone(), input.id().clone()), everyone.clone()))
                    .collect::<Vec<_>>()
            })
            .collect(),
        witness: WitnessDomain::Live,
        excluded: Vec::new(),
    }
}

/// Asserts that `plan` finds a route exactly when `search` does and that its
/// route replays, and returns the route.
fn agrees(query: &Query<'_>) -> Option<Route> {
    let reference = query.search(&mut Meter::new(u64::MAX)).unwrap();
    let guided = query.plan(&mut Meter::new(u64::MAX)).unwrap();
    assert_eq!(guided.is_some(), reference.is_some(), "{guided:?}");
    if let Some(route) = &guided {
        replay(query, route);
    }
    guided
}

/// Each step is a label at its node with that successor, the goal holds at
/// the end, and the cost is the sum of the step weights.
fn replay(query: &Query<'_>, route: &Route) {
    let mut meter = Meter::new(u64::MAX);
    let mut node = Node::new(query.world);
    let mut prefix = Vec::new();
    let mut bindings = Bindings::default();
    let mut cost = 0u64;
    assert!(route.steps.len() <= query.horizon);
    for step in &route.steps {
        let label = Label {
            planned: step.planned.clone(),
            action: step.action.clone(),
        };
        let labels = query.labels(&node, &prefix, &bindings, &mut meter).unwrap();
        assert!(labels.contains(&label), "{label:?} is not a label");
        cost += query.weights.weight(query.world, &prefix, &step.planned);
        let schema = query.registry.schema(&step.planned.affordance).unwrap();
        let successor = query
            .registry
            .state()
            .successors(&node, schema, &step.action, &mut meter)
            .unwrap()
            .into_iter()
            .find(|successor| successor.results == step.results)
            .expect("the step's outcome is a successor");
        bindings.record(step.planned.step, schema, &successor.results);
        prefix.push(step.planned.clone());
        node = successor.node;
    }
    let reached = goal_holds(
        query.registry,
        query.actor,
        query.goal,
        &node,
        query.witness,
        &mut meter,
    )
    .unwrap();
    assert!(reached, "the route ends where the goal fails");
    assert_eq!(cost, route.cost);
}

fn item(name: &str) -> Parameter {
    parameter(name, ValueSort::Entity, ParameterMode::Input)
}

fn open(name: &str, parameters: Vec<Parameter>, effects: Vec<Effect>) -> AffordanceSchema {
    schema(
        name,
        parameters,
        Vec::new(),
        effects,
        Gate::Open,
        Resolution::Deterministic,
    )
}

fn constant(entity: EntityId) -> Term {
    Term::Constant(Value::Entity(entity))
}

fn component_id<C: Component>() -> ComponentId {
    ComponentId::new(C::STORED_AS).unwrap()
}

fn relation<R: Relation>() -> RelationId {
    RelationId::new(R::TARGET_TAG).unwrap()
}

fn gone(entity: EntityId) -> Formula {
    Formula::all(vec![Condition::Exists {
        entity: constant(entity),
        exists: false,
    }])
}

fn routed(query: &Query<'_>) -> Route {
    agrees(query).expect("the scene has a route")
}

#[test]
fn each_goal_assignment_costs_budget_even_without_conditions() {
    let scene = scene(vec![], |_, _| {});
    let goal = Formula::new(
        ["a", "b"]
            .map(|name| Local::new(LocalId::new(name).unwrap(), ValueSort::Entity))
            .to_vec(),
        vec![],
    );
    let guest = Verdict::guest();
    let mut query = guided_query(&scene, &goal, 1, &guest);
    let known = [scene.first, scene.second];
    query.witness = WitnessDomain::LiveKnown(&known);
    assert!(matches!(
        query.table(&mut Meter::new(3)),
        Err(Abort::Exhausted)
    ));
    assert!(query.table(&mut Meter::new(4)).is_ok());
}

#[test]
fn destroying_a_created_entity_gives_what_its_cascade_changes() {
    let made = parameter("made", ValueSort::Entity, ParameterMode::Result);
    let scene = scene(
        vec![
            open(
                "make",
                vec![made],
                vec![Effect::Create {
                    result: param("made"),
                }],
            ),
            open(
                "bind",
                vec![item("item")],
                vec![Effect::SetRelation {
                    source: Term::Actor,
                    relation: relation::<Bound>(),
                    target: Term::Input(param("item")),
                }],
            ),
            open(
                "smash",
                vec![item("item")],
                vec![Effect::Destroy {
                    entity: Term::Input(param("item")),
                }],
            ),
        ],
        |_, _| {},
    );
    let goal = gone(scene.actor);
    let guest = Verdict::guest();
    let mut query = guided_query(&scene, &goal, 3, &guest);
    query.known.clear();
    assert_eq!(routed(&query).steps.len(), 3);
}

#[test]
fn a_destruction_gives_what_its_cascade_changes() {
    let scene = scene(
        vec![open(
            "smash",
            vec![item("item")],
            vec![Effect::Destroy {
                entity: Term::Input(param("item")),
            }],
        )],
        |world, [_, first, second]| world.relate::<Bound>(second, first).unwrap(),
    );
    let goal = gone(scene.second);
    let guest = Verdict::guest();
    let mut query = guided_query(&scene, &goal, 1, &guest);
    query.known = [((id("smash"), param("item")), vec![scene.first])].into();
    routed(&query);
}

#[test]
fn removing_the_identity_component_is_a_destruction() {
    let scene = scene(
        vec![open(
            "vanish",
            vec![item("item")],
            vec![Effect::RemoveComponent {
                entity: Term::Input(param("item")),
                component: component_id::<Id>(),
            }],
        )],
        |_, _| {},
    );
    let goal = gone(scene.first);
    let guest = Verdict::guest();
    routed(&guided_query(&scene, &goal, 1, &guest));
}

#[test]
fn removing_a_link_component_clears_its_relation() {
    let scene = scene(
        vec![open(
            "loosen",
            vec![item("item")],
            vec![Effect::RemoveComponent {
                entity: Term::Input(param("item")),
                component: component_id::<RelTarget<Containment>>(),
            }],
        )],
        |world, [actor, first, _]| world.relate::<Containment>(first, actor).unwrap(),
    );
    let goal = Formula::all(vec![Condition::RelationTarget {
        source: constant(scene.first),
        relation: containment(),
        target: OptionalEntity::IsUnset,
    }]);
    let guest = Verdict::guest();
    routed(&guided_query(&scene, &goal, 1, &guest));
}

#[test]
fn a_controls_change_gives_focus_cleanup_on_another_source() {
    let scene = scene(
        vec![open(
            "release",
            vec![item("item")],
            vec![Effect::ClearRelation {
                source: Term::Input(param("item")),
                relation: relation::<Controls>(),
            }],
        )],
        |world, [actor, first, _]| {
            world.relate::<Controls>(first, actor).unwrap();
            world.relate::<Focus>(actor, first).unwrap();
        },
    );
    let goal = Formula::all(vec![Condition::RelationTarget {
        source: Term::Actor,
        relation: relation::<Focus>(),
        target: OptionalEntity::IsUnset,
    }]);
    let guest = Verdict::guest();
    routed(&guided_query(&scene, &goal, 1, &guest));
}

#[test]
fn a_goal_out_of_reach_is_no_route_without_expansion() {
    let scene = scene(
        vec![open(
            "mark",
            vec![item("item")],
            vec![Effect::SetComponent {
                entity: Term::Input(param("item")),
                component: component_id::<Mark>(),
            }],
        )],
        |_, _| {},
    );
    let goal = gone(scene.first);
    let guest = Verdict::guest();
    let query = guided_query(&scene, &goal, 3, &guest);
    assert_eq!(agrees(&query), None);
    let mut guided = Meter::new(u64::MAX);
    query.plan(&mut guided).unwrap();
    let mut reference = Meter::new(u64::MAX);
    query.search(&mut reference).unwrap();
    assert!(guided.remaining() > reference.remaining());
}

#[test]
fn every_budget_short_of_the_run_is_exhausted() {
    let scene = scene(
        vec![
            open(
                "mark",
                vec![item("item")],
                vec![Effect::SetComponent {
                    entity: Term::Input(param("item")),
                    component: component_id::<Mark>(),
                }],
            ),
            open(
                "smash",
                vec![item("item")],
                vec![Effect::Destroy {
                    entity: Term::Input(param("item")),
                }],
            ),
        ],
        |_, _| {},
    );
    let goal = Formula::all(vec![
        Condition::ComponentPresent {
            entity: constant(scene.first),
            component: component_id::<Mark>(),
            present: true,
        },
        Condition::Exists {
            entity: constant(scene.second),
            exists: false,
        },
    ]);
    let guest = Verdict::guest();
    let query = guided_query(&scene, &goal, 2, &guest);
    let answer = routed(&query);
    let mut full = Meter::new(u64::MAX);
    query.plan(&mut full).unwrap();
    let needed = u64::MAX - full.remaining();
    for budget in 0..needed {
        assert_eq!(query.plan(&mut Meter::new(budget)), Err(Abort::Exhausted));
    }
    assert_eq!(query.plan(&mut Meter::new(needed)), Ok(Some(answer)));
}

/// Under a `LiveKnown` domain the estimate steers by the witness in best
/// reach: with `first` marked, only binding `first` is helpful, and with no
/// known witness the root is dead.
#[test]
fn the_estimate_steers_by_the_nearest_known_witness() {
    use crate::plan::estimate::INF;

    let target = |input: &str| Term::Input(param(input));
    let scene = scene(
        vec![
            open(
                "mark",
                vec![item("item")],
                vec![Effect::SetComponent {
                    entity: target("item"),
                    component: component_id::<Mark>(),
                }],
            ),
            open(
                "bind",
                vec![item("item")],
                vec![Effect::SetRelation {
                    source: Term::Actor,
                    relation: relation::<Bound>(),
                    target: target("item"),
                }],
            ),
        ],
        |world, [_, first, _]| world.insert(first, Mark).unwrap(),
    );
    let witness = LocalId::new("w").unwrap();
    let goal = Formula::new(
        vec![Local::new(witness.clone(), ValueSort::Entity)],
        vec![
            Condition::ComponentPresent {
                entity: Term::Local(witness.clone()),
                component: component_id::<Mark>(),
                present: true,
            },
            Condition::RelationTarget {
                source: Term::Actor,
                relation: relation::<Bound>(),
                target: OptionalEntity::Is(Term::Local(witness)),
            },
        ],
    );
    let guest = Verdict::guest();
    let helpful = |witnesses: &[EntityId]| {
        let mut query = guided_query(&scene, &goal, 2, &guest);
        query.witness = WitnessDomain::LiveKnown(witnesses);
        agrees(&query);
        let mut meter = Meter::new(u64::MAX);
        let node = Node::new(query.world);
        let table = query.table(&mut meter).unwrap();
        let root = query.estimate(&table, &node, 2, &mut meter).unwrap();
        let labels = query
            .labels(&node, &[], &Bindings::default(), &mut meter)
            .unwrap();
        let mut named: Vec<(String, EntityId)> = labels
            .iter()
            .filter(|label| root.helpful(&table, &label.planned))
            .map(|label| match label.planned.inputs[..] {
                [PlanArgument::Known(entity)] => (label.planned.affordance.to_string(), entity),
                _ => unreachable!("each schema takes one known input"),
            })
            .collect();
        named.sort();
        (root.dead, root.key, named)
    };
    let (first, second) = (scene.first, scene.second);
    assert_eq!(
        helpful(&[second, first]),
        (false, 1, vec![("bind".to_string(), first)])
    );
    assert_eq!(
        helpful(&[second]),
        (
            false,
            2,
            vec![("bind".to_string(), second), ("mark".to_string(), second)]
        )
    );
    assert_eq!(helpful(&[]), (true, INF, Vec::new()));
}

/// Two schemas that each mark an item tie as achievers of the goal's atom, so
/// both are helpful.
#[test]
fn every_tied_achiever_is_helpful() {
    let marks = |id: &str| {
        open(
            id,
            vec![item("item")],
            vec![Effect::SetComponent {
                entity: Term::Input(param("item")),
                component: component_id::<Mark>(),
            }],
        )
    };
    let scene = scene(vec![marks("mark"), marks("stamp")], |_, _| {});
    let goal = Formula::all(vec![Condition::ComponentPresent {
        entity: Term::Constant(scene.first.into()),
        component: component_id::<Mark>(),
        present: true,
    }]);
    let guest = Verdict::guest();
    let query = guided_query(&scene, &goal, 1, &guest);
    agrees(&query);
    let mut meter = Meter::new(u64::MAX);
    let node = Node::new(query.world);
    let table = query.table(&mut meter).unwrap();
    let root = query.estimate(&table, &node, 1, &mut meter).unwrap();
    let mut helpful: Vec<String> = query
        .labels(&node, &[], &Bindings::default(), &mut meter)
        .unwrap()
        .iter()
        .filter(|label| root.helpful(&table, &label.planned))
        .map(|label| label.planned.affordance.to_string())
        .collect();
    helpful.sort();
    assert_eq!(helpful, ["mark", "stamp"]);
}

/// In table order `slow` first marks the item at cost 2, after `bind`; then
/// `mark` marks it at cost 1, so `slow` stops being an achiever and `bind`,
/// which only `slow` needs, is not helpful.
#[test]
fn a_cheaper_achiever_replaces_the_tied_ones() {
    let target = |input: &str| Term::Input(param(input));
    let marks = |item: &str| Effect::SetComponent {
        entity: target(item),
        component: component_id::<Mark>(),
    };
    let scene = scene(
        vec![
            open(
                "a_bind",
                vec![item("item")],
                vec![Effect::SetRelation {
                    source: Term::Actor,
                    relation: relation::<Bound>(),
                    target: target("item"),
                }],
            ),
            schema(
                "b_slow",
                vec![item("item")],
                vec![Guard::new(
                    Formula::all(vec![Condition::RelationTarget {
                        source: Term::Actor,
                        relation: relation::<Bound>(),
                        target: OptionalEntity::Is(target("item")),
                    }]),
                    "not bound",
                )],
                vec![marks("item")],
                Gate::Open,
                Resolution::Deterministic,
            ),
            open("c_mark", vec![item("item")], vec![marks("item")]),
        ],
        |_, _| {},
    );
    let goal = Formula::all(vec![Condition::ComponentPresent {
        entity: Term::Constant(scene.first.into()),
        component: component_id::<Mark>(),
        present: true,
    }]);
    let guest = Verdict::guest();
    let query = guided_query(&scene, &goal, 2, &guest);
    agrees(&query);
    let mut meter = Meter::new(u64::MAX);
    let node = Node::new(query.world);
    let table = query.table(&mut meter).unwrap();
    let root = query.estimate(&table, &node, 2, &mut meter).unwrap();
    let helpful: Vec<String> = query
        .labels(&node, &[], &Bindings::default(), &mut meter)
        .unwrap()
        .iter()
        .filter(|label| root.helpful(&table, &label.planned))
        .map(|label| label.planned.affordance.to_string())
        .collect();
    assert_eq!((root.key, helpful), (1, vec!["c_mark".to_string()]));
}

/// Each rung's mark needs both marks of the rung below, so `add` doubles per
/// rung and the goal's atom saturates at 64 rungs while its `max` stays 64.
/// The estimate is live with a saturated key, and `helpful` does not panic.
#[test]
fn a_saturated_add_is_live_and_guides_nothing() {
    const RUNGS: usize = 64;
    let mut world = World::new();
    world.register_relation::<Bound>();
    world.register_component::<Mark>();
    let actor = world.spawn(EntityBuilder::new()).unwrap();
    let rungs: Vec<[EntityId; 2]> = (0..=RUNGS)
        .map(|_| std::array::from_fn(|_| world.spawn(EntityBuilder::new()).unwrap()))
        .collect();
    for &entity in &rungs[0] {
        world.insert(entity, Mark).unwrap();
    }
    let marked = |entity: EntityId| Condition::ComponentPresent {
        entity: Term::Constant(entity.into()),
        component: component_id::<Mark>(),
        present: true,
    };
    let schemas = (1..=RUNGS)
        .flat_map(|rung| {
            let below = rungs[rung - 1];
            rungs[rung]
                .into_iter()
                .enumerate()
                .map(move |(side, entity)| {
                    schema(
                        &format!("rung_{rung:02}_{side}"),
                        Vec::new(),
                        vec![Guard::new(
                            Formula::all(below.map(marked).to_vec()),
                            "rung below unmarked",
                        )],
                        vec![Effect::SetComponent {
                            entity: Term::Constant(entity.into()),
                            component: component_id::<Mark>(),
                        }],
                        Gate::Open,
                        Resolution::Deterministic,
                    )
                })
        })
        .collect();
    let registry = registry(&world, schemas).expect("the rungs register");
    let scene = Scene {
        world,
        registry,
        actor,
        first: rungs[0][0],
        second: rungs[0][1],
    };
    let goal = Formula::all(vec![marked(rungs[RUNGS][0])]);
    let guest = Verdict::guest();
    let query = guided_query(&scene, &goal, RUNGS, &guest);
    let mut meter = Meter::new(u64::MAX);
    let node = Node::new(query.world);
    let table = query.table(&mut meter).unwrap();
    let root = query.estimate(&table, &node, RUNGS, &mut meter).unwrap();
    assert_eq!((root.dead, root.key), (false, crate::plan::estimate::INF));
}

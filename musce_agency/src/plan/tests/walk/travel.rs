//! Drawn maps of two to four rooms, planned over travel steps (D4.13) and
//! against a search over every label: a route of at most `H` levels exists
//! exactly when the travel search finds one, and every route it returns
//! replays label by label.

use std::collections::BTreeSet;

use musce_action::state::{Reading, Slot, StateReads};

use super::*;
use crate::plan::walk::pure_movement;

/// A drawn map: rooms, exits, items, a box, and the schemas drawn for it.
struct Drawn {
    world: World,
    registry: AffordanceRegistry,
    actor: EntityId,
    rooms: Vec<EntityId>,
    items: Vec<EntityId>,
    boxed: EntityId,
    known: Vec<EntityId>,
    /// The goal's witness domain: `known`, and the actor half the time.
    witnesses: Vec<EntityId>,
}

fn same_locus(subject: Term) -> Guard {
    let here = LocalId::new("here").unwrap();
    Guard::new(
        Formula::new(
            vec![Local::new(here.clone(), ValueSort::Entity)],
            vec![
                Condition::LocusOf {
                    entity: Term::Actor,
                    locus: OptionalEntity::Is(Term::Local(here.clone())),
                },
                Condition::LocusOf {
                    entity: subject,
                    locus: OptionalEntity::Is(Term::Local(here)),
                },
            ],
        ),
        "not here",
    )
}

fn held(item: Term) -> Guard {
    Guard::new(
        Formula::all(vec![Condition::RelationTarget {
            source: item,
            relation: containment(),
            target: OptionalEntity::Is(Term::Actor),
        }]),
        "not held",
    )
}

fn entity(name: &str) -> Term {
    Term::Input(param(name))
}

/// The schemas a map may draw, beside `go` and `take`. Each but `polish`
/// places the actor through a guard whose target the station read can find;
/// `polish` needs a marked room, which only the test at the walk's end checks.
fn pool() -> Vec<AffordanceSchema> {
    let here = LocalId::new("here").unwrap();
    let put = |item: Term, target: Term| Effect::SetRelation {
        source: item,
        relation: containment(),
        target,
    };
    vec![
        schema(
            "grab",
            vec![input("item", 0)],
            vec![same_locus(entity("item"))],
            vec![put(entity("item"), Term::Actor)],
            Gate::Open,
            Resolution::Deterministic,
        ),
        schema(
            "stow",
            vec![input("item", 0), input("into", 1)],
            vec![held(entity("item")), same_locus(entity("into"))],
            vec![put(entity("item"), entity("into"))],
            Gate::Open,
            Resolution::Deterministic,
        ),
        schema(
            "drop",
            vec![input("item", 0), input("at", 1)],
            vec![
                held(entity("item")),
                Guard::new(
                    Formula::all(vec![Condition::LocusOf {
                        entity: Term::Actor,
                        locus: OptionalEntity::Is(entity("at")),
                    }]),
                    "not there",
                ),
            ],
            vec![put(entity("item"), entity("at"))],
            Gate::Open,
            Resolution::Deterministic,
        ),
        schema(
            "mark",
            vec![input("item", 0)],
            vec![Guard::new(
                Formula::new(
                    vec![Local::new(here.clone(), ValueSort::Entity)],
                    vec![
                        Condition::RelationTarget {
                            source: Term::Actor,
                            relation: containment(),
                            target: OptionalEntity::Is(Term::Local(here.clone())),
                        },
                        Condition::RelationTarget {
                            source: entity("item"),
                            relation: containment(),
                            target: OptionalEntity::Is(Term::Local(here.clone())),
                        },
                    ],
                ),
                "not beside it",
            )],
            vec![Effect::SetComponent {
                entity: entity("item"),
                component: component_id::<Marked>(),
            }],
            Gate::Open,
            Resolution::Deterministic,
        ),
        schema(
            "unbar",
            vec![input("exit", 0)],
            vec![Guard::new(
                Formula::new(
                    vec![Local::new(here.clone(), ValueSort::Entity)],
                    vec![
                        Condition::RelationTarget {
                            source: entity("exit"),
                            relation: relation::<LeadsFrom>(),
                            target: OptionalEntity::Is(Term::Local(here.clone())),
                        },
                        Condition::LocusOf {
                            entity: Term::Actor,
                            locus: OptionalEntity::Is(Term::Local(here.clone())),
                        },
                    ],
                ),
                "not at that exit",
            )],
            vec![Effect::RemoveComponent {
                entity: entity("exit"),
                component: component_id::<Barred>(),
            }],
            Gate::Open,
            Resolution::Deterministic,
        ),
        schema(
            "polish",
            vec![input("item", 0)],
            vec![
                held(entity("item")),
                Guard::new(
                    Formula::new(
                        vec![Local::new(here.clone(), ValueSort::Entity)],
                        vec![
                            Condition::LocusOf {
                                entity: Term::Actor,
                                locus: OptionalEntity::Is(Term::Local(here.clone())),
                            },
                            Condition::ComponentPresent {
                                entity: Term::Local(here),
                                component: component_id::<Marked>(),
                                present: true,
                            },
                        ],
                    ),
                    "not in a marked room",
                ),
            ],
            vec![Effect::SetComponent {
                entity: entity("item"),
                component: component_id::<Marked>(),
            }],
            Gate::Open,
            Resolution::Deterministic,
        ),
    ]
}

fn drawn_map(draw: &mut Draw) -> Drawn {
    let schemas: Vec<AffordanceSchema> = pool().into_iter().filter(|_| !draw.one_in(3)).collect();
    let base = map_with([0, 0, 0], schemas);
    let mut world = base.world;
    let mut rooms = base.rooms.to_vec();
    if draw.one_in(2) {
        let mut room = EntityBuilder::new();
        room.add(Locus);
        rooms.push(world.spawn(room).unwrap());
    }
    for exit in [base.ab, base.bc, base.ac] {
        if draw.one_in(5) {
            world.despawn(exit);
        } else if draw.one_in(4) {
            world.insert(exit, Barred).unwrap();
        } else {
            world.remove::<Barred>(exit).ok();
        }
    }
    for _ in 0..1 + draw.below(4) {
        let exit = world.spawn(EntityBuilder::new()).unwrap();
        world.relate::<LeadsFrom>(exit, draw.pick(&rooms)).unwrap();
        world.relate::<LeadsTo>(exit, draw.pick(&rooms)).unwrap();
        if draw.one_in(3) {
            world.insert(exit, Barred).unwrap();
        }
    }
    for &room in &rooms {
        if draw.one_in(2) {
            world.insert(room, Marked).unwrap();
        }
    }
    let actor = base.actor;
    world.move_entity(actor, draw.pick(&rooms)).unwrap();
    let boxed = world.spawn(EntityBuilder::new()).unwrap();
    world.move_entity(boxed, draw.pick(&rooms)).unwrap();
    let items: Vec<EntityId> = (0..1 + draw.below(2))
        .map(|_| {
            let item = world.spawn(EntityBuilder::new()).unwrap();
            let place = match draw.below(4) {
                0 => actor,
                1 => boxed,
                _ => draw.pick(&rooms),
            };
            world.move_entity(item, place).unwrap();
            if draw.one_in(2) {
                world.insert(item, Marked).unwrap();
            }
            item
        })
        .collect();
    let registry = base.registry;
    let mut known: Vec<EntityId> = rooms.clone();
    known.extend(world.query::<(&Id,)>().iter().map(|(id,)| id.0));
    known.retain(|&entity| entity != actor);
    known.sort();
    known.dedup();
    let mut witnesses = known.clone();
    if draw.one_in(2) {
        witnesses.push(actor);
    }
    Drawn {
        world,
        registry,
        actor,
        rooms,
        items,
        boxed,
        known,
        witnesses,
    }
}

/// A goal over the drawn map: an item held, boxed, in a room, or marked;
/// some marked item held or boxed; the actor in a room, named as the actor
/// or by its identity; or some witness directly in a room, which the actor
/// can be.
fn drawn_goal(draw: &mut Draw, map: &Drawn) -> Formula {
    let x = LocalId::new("x").unwrap();
    let constant = |entity: EntityId| Term::Constant(Value::Entity(entity));
    let item = constant(draw.pick(&map.items));
    let room = constant(draw.pick(&map.rooms));
    let some_marked = |target: Term| {
        Formula::new(
            vec![Local::new(x.clone(), ValueSort::Entity)],
            vec![
                Condition::RelationTarget {
                    source: Term::Local(x.clone()),
                    relation: containment(),
                    target: OptionalEntity::Is(target),
                },
                Condition::ComponentPresent {
                    entity: Term::Local(x.clone()),
                    component: component_id::<Marked>(),
                    present: true,
                },
            ],
        )
    };
    let condition = match draw.below(8) {
        7 => {
            return Formula::new(
                vec![Local::new(x.clone(), ValueSort::Entity)],
                vec![Condition::RelationTarget {
                    source: Term::Local(x.clone()),
                    relation: containment(),
                    target: OptionalEntity::Is(room),
                }],
            );
        }
        0 => return some_marked(Term::Actor),
        1 => return some_marked(constant(map.boxed)),
        2 => Condition::RelationTarget {
            source: item,
            relation: containment(),
            target: OptionalEntity::Is(constant(map.boxed)),
        },
        3 => Condition::LocusOf {
            entity: item,
            locus: OptionalEntity::Is(room),
        },
        4 => Condition::ComponentPresent {
            entity: item,
            component: component_id::<Marked>(),
            present: true,
        },
        5 => Condition::LocusOf {
            entity: Term::Actor,
            locus: OptionalEntity::Is(room),
        },
        _ => Condition::RelationTarget {
            source: if draw.one_in(2) {
                Term::Actor
            } else {
                constant(map.actor)
            },
            relation: containment(),
            target: OptionalEntity::Is(room),
        },
    };
    Formula::all(vec![condition])
}

/// Whether some route from `node` reaches the goal within `levels` levels,
/// where a level is one label other than pure movement after a walk of pure
/// movement labels, or a final walk alone. A walk visits each room at most once.
pub(super) fn reaches(
    query: &Query<'_>,
    node: &Node<'_>,
    prefix: &mut Vec<PlannedAction>,
    bindings: &Bindings,
    levels: usize,
    walked: Option<BTreeSet<EntityId>>,
) -> bool {
    let mut meter = Meter::new(u64::MAX);
    let holds = goal_holds(
        query.registry,
        query.actor,
        query.goal,
        node,
        query.witness,
        &mut meter,
    )
    .unwrap();
    if holds && (walked.is_none() || levels > 0) {
        return true;
    }
    let state = query.registry.state();
    for label in query.labels(node, prefix, bindings, &mut meter).unwrap() {
        let schema = query.registry.schema(&label.planned.affordance).unwrap();
        let movement = pure_movement(query, schema);
        if !movement && levels == 0 {
            continue;
        }
        for successor in state
            .successors(node, schema, &label.action, &mut meter)
            .unwrap()
        {
            let mut after = bindings.clone();
            after.record(label.planned.step, schema, &successor.results);
            prefix.push(label.planned.clone());
            let found = if movement {
                let mut rooms = walked.clone().unwrap_or_else(|| {
                    node.locus(state, query.actor)
                        .unwrap()
                        .into_iter()
                        .collect()
                });
                let room = successor.node.locus(state, query.actor).unwrap();
                room.is_some_and(|room| rooms.insert(room))
                    && reaches(query, &successor.node, prefix, &after, levels, Some(rooms))
            } else {
                reaches(query, &successor.node, prefix, &after, levels - 1, None)
            };
            prefix.pop();
            if found {
                return true;
            }
        }
    }
    false
}

/// The live world half the time; otherwise up to three drawn beliefs over it,
/// each on the actor's, an item's, or the box's place, or an item's or a
/// room's mark, skipping those the node refuses as stale; and how many it
/// accepted.
fn drawn_root<'w>(draw: &mut Draw, map: &'w Drawn) -> (Node<'w>, usize) {
    let mut node = Node::new(&map.world);
    let mut accepted = 0;
    if draw.one_in(2) {
        return (node, accepted);
    }
    let mut placed = map.items.clone();
    placed.extend([map.actor, map.boxed]);
    let mut places = map.rooms.clone();
    places.extend(&placed);
    let mut marked = map.items.clone();
    marked.extend(&map.rooms);
    for _ in 0..1 + draw.below(3) {
        let (slot, reading) = if draw.one_in(3) {
            (
                Slot::Component(draw.pick(&marked), component_id::<Marked>()),
                Reading::Present(draw.one_in(2)),
            )
        } else {
            (
                Slot::Relation(draw.pick(&placed), containment()),
                Reading::Target(Some(draw.pick(&places))),
            )
        };
        match node.believe(
            map.registry.state(),
            slot,
            reading,
            &mut Meter::new(u64::MAX),
        ) {
            Ok(()) => accepted += 1,
            Err(Abort::Error(error)) => assert!(error.stale(), "{error:?}"),
            Err(Abort::Exhausted) => unreachable!("an unbounded meter"),
        }
    }
    (node, accepted)
}

/// Each step is a label at its node with that successor, the goal holds at
/// the end, the cost is the sum of the step weights, and the route takes at
/// most the horizon's levels.
fn replays(query: &Query<'_>, root: &Node<'_>, route: &Route) {
    let mut meter = Meter::new(u64::MAX);
    let mut node = root.clone();
    let mut prefix = Vec::new();
    let mut bindings = Bindings::default();
    let (mut cost, mut levels) = (0u64, 0);
    let mut walked = BTreeSet::new();
    let state = query.registry.state();
    for step in &route.steps {
        let label = Label {
            planned: step.planned.clone(),
            action: step.action.clone(),
        };
        let labels = query.labels(&node, &prefix, &bindings, &mut meter).unwrap();
        assert!(labels.contains(&label), "{label:?} is not a label");
        cost += query.weights.weight(query.world, &prefix, &step.planned);
        let schema = query.registry.schema(&step.planned.affordance).unwrap();
        let successor = state
            .successors(&node, schema, &step.action, &mut meter)
            .unwrap()
            .into_iter()
            .find(|successor| successor.results == step.results)
            .expect("the step's outcome is a successor");
        bindings.record(step.planned.step, schema, &successor.results);
        prefix.push(step.planned.clone());
        if pure_movement(query, schema) {
            if walked.is_empty() {
                walked.extend(node.locus(state, query.actor).unwrap());
            }
            let room = successor.node.locus(state, query.actor).unwrap().unwrap();
            assert!(walked.insert(room), "walk revisits {room:?}");
        } else {
            levels += 1;
            walked.clear();
        }
        node = successor.node;
    }
    levels += usize::from(!walked.is_empty());
    assert!(levels <= query.horizon, "{levels} levels");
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

#[test]
fn drawn_maps_agree_with_a_search_over_every_label() {
    let mut draw = Draw(0x9E37_79B9_7F4A_7C15);
    let mut beliefs = Draw(0xC2B2_AE3D_27D4_EB4F);
    let (mut routed, mut walked, mut none, mut believed) = (0, 0, 0, 0);
    for _ in 0..1000 {
        let map = drawn_map(&mut draw);
        let (root, accepted) = drawn_root(&mut beliefs, &map);
        let goal = drawn_goal(&mut draw, &map);
        let horizon = 1 + draw.below(2);
        let toll = map.known[draw.below(map.known.len())];
        let tolled = Toll(toll);
        let weights: &dyn Weights = if draw.one_in(2) {
            &Unit
        } else if horizon == 1 {
            &tolled
        } else {
            &Mounting
        };
        let guest = Verdict::guest();
        let query = Query {
            registry: &map.registry,
            world: &map.world,
            goal: &goal,
            horizon,
            weights,
            actor: map.actor,
            verdict: &guest,
            policy: BOTH,
            known: known_inputs(&map.registry, &map.known),
            witness: WitnessDomain::LiveKnown(&map.witnesses),
            excluded: Vec::new(),
        };
        let reference = reaches(
            &query,
            &root,
            &mut Vec::new(),
            &Bindings::default(),
            horizon,
            None,
        );
        let travel = query
            .travel(root.clone(), &mut Meter::new(u64::MAX))
            .unwrap();
        assert_eq!(
            travel.is_some(),
            reference,
            "{goal:?} at horizon {horizon}: {travel:?}"
        );
        match travel {
            Some(route) => {
                replays(&query, &root, &route);
                routed += 1;
                believed += usize::from(accepted > 0);
                let moved = route.steps.iter().any(|step| {
                    let schema = query.registry.schema(&step.planned.affordance).unwrap();
                    pure_movement(&query, schema)
                });
                walked += usize::from(moved);
            }
            None => none += 1,
        }
    }
    assert!(
        routed >= 400 && walked >= 120 && none >= 400 && believed >= 150,
        "{routed} routed, {walked} with a walk, {none} without a route, \
         {believed} routed from a belief"
    );
}

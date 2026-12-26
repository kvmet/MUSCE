//! Guard reads against literal readings over drawn worlds: evaluation with
//! locals fixed by a read against every assignment of the locals over the
//! witness domain (C-D1.5), and binding by guards against every value tested.

use super::*;
use std::collections::BTreeSet;

use crate::schema::{Guard, Local};

mod prefix;

/// An acyclic, detaching relation beside containment.
pub(super) struct Likes;

impl Relation for Likes {
    const ACYCLIC: bool = false;
    const ON_TARGET_DESPAWN: Cascade = Cascade::Detach;
    const TARGET_TAG: &'static str = "locals_likes";
}

/// A xorshift stream, so every run draws the same cases.
pub(super) struct Draw(pub(super) u64);

impl Draw {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    pub(super) fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    pub(super) fn one_in(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }

    pub(super) fn pick<T: Clone>(&mut self, items: &[T]) -> T {
        items[self.below(items.len())].clone()
    }
}

pub(super) const ENTITIES: usize = 6;

/// A world of `ENTITIES` entities, some loci, each contained by a lower one
/// or by nothing, and some liking another.
pub(super) fn world(draw: &mut Draw) -> (World, Vec<EntityId>) {
    let mut world = World::new();
    world.register_relation::<Likes>();
    let entities: Vec<EntityId> = (0..ENTITIES)
        .map(|_| {
            let mut builder = EntityBuilder::new();
            if draw.one_in(3) {
                builder.add(Locus);
            }
            world.spawn(builder).unwrap()
        })
        .collect();
    for at in 1..ENTITIES {
        if !draw.one_in(4) {
            let container = entities[draw.below(at)];
            world.move_entity(entities[at], container).unwrap();
        }
        if draw.one_in(3) {
            let liked = draw.pick(&entities);
            world.relate::<Likes>(entities[at], liked).unwrap();
        }
    }
    (world, entities)
}

fn condition(draw: &mut Draw, terms: &[Term], state: &Registered) -> Condition {
    let subject = draw.pick(terms);
    let other = draw.pick(terms);
    let target = match draw.below(4) {
        0 | 1 => OptionalEntity::Is(other.clone()),
        2 => OptionalEntity::IsNot(other.clone()),
        _ => OptionalEntity::IsUnset,
    };
    match draw.below(7) {
        0 | 1 => Condition::LocusOf {
            entity: subject,
            locus: target,
        },
        2 => Condition::RelationTarget {
            source: subject,
            relation: state.containment.clone(),
            target,
        },
        3 => Condition::RelationTarget {
            source: subject,
            relation: state.likes.clone(),
            target,
        },
        4 => Condition::ComponentPresent {
            entity: subject,
            component: state.locus.clone(),
            present: draw.one_in(2),
        },
        5 => Condition::Exists {
            entity: subject,
            exists: !draw.one_in(4),
        },
        _ => Condition::Distinct {
            left: subject,
            right: other,
        },
    }
}

pub(super) struct Registered {
    pub(super) state: StateRegistry,
    pub(super) containment: RelationId,
    pub(super) likes: RelationId,
    pub(super) locus: ComponentId,
}

pub(super) fn registered() -> Registered {
    let mut state = StateRegistry::new();
    let containment = state.register_relation::<Containment>().unwrap();
    let likes = state.register_relation::<Likes>().unwrap();
    let locus = state.register_component::<Locus>().unwrap();
    Registered {
        state,
        containment,
        likes,
        locus,
    }
}

/// `term` with each local replaced by its value in `assignment`.
fn substitute(term: &Term, assignment: &HashMap<LocalId, Value>) -> Term {
    match term {
        Term::Local(id) => Term::Constant(assignment[id].clone()),
        other => other.clone(),
    }
}

fn substituted(condition: &Condition, assignment: &HashMap<LocalId, Value>) -> Condition {
    let optional = |target: &OptionalEntity| match target {
        OptionalEntity::Is(term) => OptionalEntity::Is(substitute(term, assignment)),
        OptionalEntity::IsNot(term) => OptionalEntity::IsNot(substitute(term, assignment)),
        OptionalEntity::IsUnset => OptionalEntity::IsUnset,
    };
    match condition {
        Condition::LocusOf { entity, locus } => Condition::LocusOf {
            entity: substitute(entity, assignment),
            locus: optional(locus),
        },
        Condition::RelationTarget {
            source,
            relation,
            target,
        } => Condition::RelationTarget {
            source: substitute(source, assignment),
            relation: relation.clone(),
            target: optional(target),
        },
        Condition::ComponentPresent {
            entity,
            component,
            present,
        } => Condition::ComponentPresent {
            entity: substitute(entity, assignment),
            component: component.clone(),
            present: *present,
        },
        Condition::Exists { entity, exists } => Condition::Exists {
            entity: substitute(entity, assignment),
            exists: *exists,
        },
        Condition::Distinct { left, right } => Condition::Distinct {
            left: substitute(left, assignment),
            right: substitute(right, assignment),
        },
        other => other.clone(),
    }
}

/// Whether some assignment of `formula`'s locals over `domain` makes every
/// condition hold, each tried as a formula with no locals.
fn literal<S: StateReads>(
    state: &StateRegistry,
    formula: &Formula,
    schema: &AffordanceSchema,
    action: &Action,
    reads: &S,
    domain: WitnessDomain<'_>,
    assignment: &mut HashMap<LocalId, Value>,
) -> bool {
    let Some(local) = formula.locals().get(assignment.len()) else {
        let conditions: Vec<Condition> = formula
            .conditions()
            .iter()
            .map(|condition| substituted(condition, assignment))
            .collect();
        return state
            .evaluate_metered(
                &Formula::all(conditions),
                schema,
                action,
                None,
                reads,
                domain,
                &mut Meter::new(u64::MAX),
            )
            .unwrap();
    };
    let candidates: Vec<EntityId> = match domain {
        WitnessDomain::Live => reads.live(),
        WitnessDomain::LiveKnown(known) => known
            .iter()
            .copied()
            .filter(|&entity| reads.contains(entity))
            .collect(),
    };
    candidates.into_iter().any(|candidate| {
        assignment.insert(local.id().clone(), Value::Entity(candidate));
        let holds = literal(state, formula, schema, action, reads, domain, assignment);
        assignment.remove(local.id());
        holds
    })
}

/// Whether a condition fixes a local from the actor, an input, a constant, or
/// an earlier local.
fn fixable(formula: &Formula) -> bool {
    formula.locals().iter().enumerate().any(|(at, local)| {
        let known = |term: &Term| match term {
            Term::Local(id) => formula.locals()[..at].iter().any(|earlier| earlier.id() == id),
            _ => true,
        };
        let fixes = |target: &OptionalEntity| {
            matches!(target, OptionalEntity::Is(Term::Local(id)) if id == local.id())
        };
        formula.conditions().iter().any(|condition| match condition {
            Condition::LocusOf { entity, locus } => fixes(locus) && known(entity),
            Condition::RelationTarget { source, target, .. } => fixes(target) && known(source),
            _ => false,
        })
    })
}

#[test]
fn a_fixed_local_gives_the_literal_truth() {
    let registered = registered();
    let state = &registered.state;
    let item = ParameterId::new("item").unwrap();
    let schema = schema(vec![input("item", 0)]);
    let locals = [LocalId::new("a").unwrap(), LocalId::new("b").unwrap()];
    let mut draw = Draw(0x9e37_79b9_7f4a_7c15);
    let mut fixed = [0usize; 2];
    for _ in 0..20_000 {
        let (world, entities) = world(&mut draw);
        let mut node = Node::new(&world);
        if draw.one_in(2) {
            let moved = 1 + draw.below(ENTITIES - 1);
            let container = entities[draw.below(moved)];
            node.set_relation(
                entities[moved],
                registered.containment.clone(),
                Some(container),
            );
        }
        if draw.one_in(3) {
            node.kill(draw.pick(&entities));
        }
        let count = 1 + draw.below(2);
        let mut terms = vec![
            Term::Actor,
            Term::Input(item.clone()),
            Term::Constant(Value::Entity(draw.pick(&entities))),
        ];
        terms.extend(locals[..count].iter().cloned().map(Term::Local));
        let conditions: Vec<Condition> = (0..1 + draw.below(3))
            .map(|_| condition(&mut draw, &terms, &registered))
            .collect();
        let formula = Formula::new(
            locals[..count]
                .iter()
                .map(|id| Local::new(id.clone(), ValueSort::Entity))
                .collect::<Vec<_>>(),
            conditions,
        );
        let action = Action::new(
            AffordanceId::new("test").unwrap(),
            draw.pick(&entities),
            vec![Value::Entity(draw.pick(&entities))],
        );
        let known: Vec<EntityId> = (0..draw.below(ENTITIES + 2))
            .map(|_| draw.pick(&entities))
            .collect();
        let domain = if draw.one_in(2) {
            WitnessDomain::Live
        } else {
            WitnessDomain::LiveKnown(&known)
        };
        let evaluated = state
            .evaluate_metered(
                &formula,
                &schema,
                &action,
                None,
                &node,
                domain,
                &mut Meter::new(u64::MAX),
            )
            .unwrap();
        let expected = literal(
            state,
            &formula,
            &schema,
            &action,
            &node,
            domain,
            &mut HashMap::new(),
        );
        assert_eq!(evaluated, expected, "{formula:?} over {domain:?}");
        if fixable(&formula) {
            fixed[usize::from(evaluated)] += 1;
        }
    }
    assert!(fixed.iter().all(|&cases| cases > 250), "{fixed:?}");
}

#[test]
fn a_fixed_local_charges_its_read_and_one_candidate() {
    let mut world = World::new();
    let room = {
        let mut builder = EntityBuilder::new();
        builder.add(Locus);
        world.spawn(builder).unwrap()
    };
    let actor = entity(&mut world);
    world.move_entity(actor, room).unwrap();
    for _ in 0..4 {
        entity(&mut world);
    }
    let registered = registered();
    let here = LocalId::new("here").unwrap();
    let formula = Formula::new(
        vec![Local::new(here.clone(), ValueSort::Entity)],
        vec![Condition::LocusOf {
            entity: Term::Actor,
            locus: OptionalEntity::Is(Term::Local(here)),
        }],
    );
    let action = Action::new(AffordanceId::new("test").unwrap(), actor, Vec::new());
    let run = |domain, budget| {
        registered.state.evaluate_metered(
            &formula,
            &schema(Vec::new()),
            &action,
            None,
            &world,
            domain,
            &mut Meter::new(budget),
        )
    };
    // The shortcut and the condition each visit the room once.
    assert_eq!(run(WitnessDomain::Live, 5), Ok(true));
    assert_eq!(run(WitnessDomain::Live, 4), Err(Abort::Exhausted));
    let ids = [actor, room];
    let known = WitnessDomain::LiveKnown(&ids);
    assert_eq!(run(known, 7), Ok(true));
    assert_eq!(run(known, 6), Err(Abort::Exhausted));
}

/// A drawn world, the changes a node makes to it, and a one-guard schema
/// over inputs `x` and `y`. With `placed`, the guard places the actor half
/// the time.
struct Scene {
    world: World,
    entities: Vec<EntityId>,
    moved: Option<(EntityId, EntityId)>,
    killed: Option<EntityId>,
    schema: AffordanceSchema,
}

impl Scene {
    fn node(&self, registered: &Registered) -> Node<'_> {
        let mut node = Node::new(&self.world);
        if let Some((moved, container)) = self.moved {
            node.set_relation(moved, registered.containment.clone(), Some(container));
        }
        if let Some(killed) = self.killed {
            node.kill(killed);
        }
        node
    }
}

fn scene(
    draw: &mut Draw,
    registered: &Registered,
    x: &ParameterId,
    y: &ParameterId,
    placed: bool,
) -> Scene {
    let locals = [LocalId::new("a").unwrap(), LocalId::new("b").unwrap()];
    let (world, entities) = world(draw);
    let moved = draw.one_in(2).then(|| {
        let moved = 1 + draw.below(ENTITIES - 1);
        (entities[moved], entities[draw.below(moved)])
    });
    let killed = draw.one_in(3).then(|| draw.pick(&entities));
    let count = draw.below(3);
    let mut terms = vec![
        Term::Actor,
        Term::Input(x.clone()),
        Term::Input(y.clone()),
        Term::Constant(Value::Entity(draw.pick(&entities))),
    ];
    terms.extend(locals[..count].iter().cloned().map(Term::Local));
    let mut conditions: Vec<Condition> = (0..1 + draw.below(3))
        .map(|_| condition(draw, &terms, registered))
        .collect();
    if placed && draw.one_in(2) {
        let target = OptionalEntity::Is(draw.pick(&terms));
        conditions.push(if draw.one_in(2) {
            Condition::LocusOf {
                entity: Term::Actor,
                locus: target,
            }
        } else {
            Condition::RelationTarget {
                source: Term::Actor,
                relation: registered.containment.clone(),
                target,
            }
        });
    }
    let formula = Formula::new(
        locals[..count]
            .iter()
            .map(|id| Local::new(id.clone(), ValueSort::Entity))
            .collect::<Vec<_>>(),
        conditions,
    );
    let schema = AffordanceSchema::guaranteed(
        AffordanceId::new("test").unwrap(),
        "Test",
        vec![input("x", 0), input("y", 1)],
        vec![Guard::new(formula, "no")],
        Vec::new(),
        Gate::Open,
        Resolution::Deterministic,
    );
    Scene {
        world,
        entities,
        moved,
        killed,
        schema,
    }
}

#[test]
fn only_forward_reads_determine_an_input() {
    let registered = registered();
    let mut world = World::new();
    world.register_relation::<Likes>();
    let mut builder = EntityBuilder::new();
    builder.add(Locus);
    let room = world.spawn(builder).unwrap();
    let actor = entity(&mut world);
    let coin = entity(&mut world);
    let key = entity(&mut world);
    world.move_entity(actor, room).unwrap();
    world.move_entity(coin, actor).unwrap();
    world.move_entity(key, actor).unwrap();
    world.relate::<Likes>(actor, coin).unwrap();
    world.relate::<Likes>(coin, actor).unwrap();
    world.relate::<Likes>(room, actor).unwrap();

    let x = ParameterId::new("x").unwrap();
    let bind = |guards: Vec<Vec<Condition>>| {
        let schema = AffordanceSchema::guaranteed(
            AffordanceId::new("test").unwrap(),
            "Test",
            vec![input("x", 0)],
            guards
                .into_iter()
                .map(|conditions| Guard::new(Formula::all(conditions), "no"))
                .collect::<Vec<_>>(),
            Vec::new(),
            Gate::Open,
            Resolution::Deterministic,
        );
        bind_by_guards(
            &registered.state,
            &Node::new(&world),
            &schema,
            actor,
            &[],
            &x,
            ActorPlace::AtNode,
            &mut Meter::new(u64::MAX),
        )
        .unwrap()
    };
    let relation = |source, relation: &RelationId, target| Condition::RelationTarget {
        source,
        relation: relation.clone(),
        target: OptionalEntity::Is(target),
    };
    let input = Term::Input(x.clone());
    let constant = |id| Term::Constant(Value::Entity(id));
    let liked = relation(Term::Actor, &registered.likes, input.clone());
    let held = relation(input.clone(), &registered.containment, Term::Actor);
    let likes_actor = relation(input.clone(), &registered.likes, Term::Actor);
    let here = Condition::LocusOf {
        entity: Term::Actor,
        locus: OptionalEntity::Is(input.clone()),
    };

    use Binding::*;
    assert_eq!(bind(vec![]), Unconstrained);
    assert_eq!(bind(vec![vec![liked.clone()]]), Determined(coin));
    assert_eq!(bind(vec![vec![here.clone()]]), Determined(room));
    let parent = relation(Term::Actor, &registered.containment, input.clone());
    assert_eq!(bind(vec![vec![here.clone(), parent]]), Determined(room));
    let unset = relation(constant(key), &registered.likes, input.clone());
    assert_eq!(bind(vec![vec![unset]]), Impossible);
    let empty = relation(input.clone(), &registered.containment, constant(key));
    assert_eq!(bind(vec![vec![empty]]), Impossible);
    let alone = relation(input, &registered.containment, constant(room));
    assert_eq!(bind(vec![vec![alone]]), Candidates(BTreeSet::from([actor])));
    assert_eq!(
        bind(vec![vec![held.clone(), likes_actor]]),
        Candidates(BTreeSet::from([coin]))
    );
    assert_eq!(
        bind(vec![vec![held.clone()], vec![liked.clone()]]),
        Determined(coin)
    );
    assert_eq!(
        bind(vec![vec![liked.clone(), held.clone()]]),
        Determined(coin)
    );
    assert_eq!(bind(vec![vec![here.clone(), held]]), Impossible);
    assert_eq!(bind(vec![vec![here], vec![liked]]), Impossible);
}

#[test]
fn binding_keeps_every_value_the_guards_allow() {
    let registered = registered();
    let state = &registered.state;
    let [x, y] = ["x", "y"].map(|name| ParameterId::new(name).unwrap());
    let mut draw = Draw(0x2545_f491_4f6c_dd1d);
    let mut narrowed = 0;
    let mut exact_cases = 0;
    for _ in 0..20_000 {
        let scene = scene(&mut draw, &registered, &x, &y, false);
        let (entities, schema) = (&scene.entities, &scene.schema);
        let node = scene.node(&registered);
        let actor = draw.pick(entities);
        let first = draw.pick(entities);
        let (chosen, parameter) = if draw.one_in(2) {
            (vec![(&x, Some(first))], &y)
        } else {
            (Vec::new(), &x)
        };
        let binding = bind_by_guards(
            state,
            &node,
            schema,
            actor,
            &chosen,
            parameter,
            ActorPlace::AtNode,
            &mut Meter::new(u64::MAX),
        )
        .unwrap();
        assert_eq!(
            bind_x1_input(
                state,
                &node,
                schema,
                actor,
                &[Some(first)][..chosen.len()],
                parameter,
                &mut Meter::new(u64::MAX)
            ),
            Ok(binding.clone())
        );
        let Some(bound) = binding.into_candidates() else {
            continue;
        };
        let holds = |left: EntityId, right: EntityId| {
            let action = Action::new(
                AffordanceId::new("test").unwrap(),
                actor,
                vec![Value::Entity(left), Value::Entity(right)],
            );
            state
                .evaluate_metered(
                    schema.guards()[0].formula(),
                    schema,
                    &action,
                    None,
                    &node,
                    WitnessDomain::Live,
                    &mut Meter::new(u64::MAX),
                )
                .unwrap()
        };
        let mut allowed = 0;
        let mut exact = BTreeSet::new();
        for &value in entities {
            let allows = if chosen.is_empty() {
                entities.iter().any(|&second| holds(value, second))
            } else {
                holds(first, value)
            };
            if allows {
                allowed += 1;
                exact.insert(value);
                assert!(
                    bound.contains(&value),
                    "{value:?} holds but is not bound: {:?}",
                    schema.guards()[0].formula()
                );
            }
        }
        if single_binding(schema, parameter) {
            assert_eq!(bound, exact, "{:?}", schema.guards()[0].formula());
            exact_cases += 1;
        }
        if bound.len() < entities.len() && allowed > 0 && locus_binds(schema, parameter) {
            narrowed += 1;
        }
    }
    assert!(
        narrowed > 100 && exact_cases > 300,
        "{narrowed} {exact_cases}"
    );
}

/// Under `ActorPlace::Free`, binding keeps every value the guard allows with
/// the actor at the end of some walk, directly in a room, and `stations`
/// names every such room where the guard holds.
#[test]
fn free_binding_and_stations_cover_every_room_the_actor_can_reach() {
    let registered = registered();
    let state = &registered.state;
    let [x, y] = ["x", "y"].map(|name| ParameterId::new(name).unwrap());
    let mut draw = Draw(0x9e37_79b9_7f4a_7c15);
    let (mut relocated, mut stationed) = (0, 0);
    for _ in 0..6_000 {
        let scene = scene(&mut draw, &registered, &x, &y, true);
        let (entities, schema) = (&scene.entities, &scene.schema);
        let node = scene.node(&registered);
        let actor = draw.pick(entities);
        let first = draw.pick(entities);
        let (chosen, parameter) = if draw.one_in(2) {
            (vec![(&x, Some(first))], &y)
        } else {
            (Vec::new(), &x)
        };
        let meter = &mut Meter::new(u64::MAX);
        let bound = bind_by_guards(
            state,
            &node,
            schema,
            actor,
            &chosen,
            parameter,
            ActorPlace::Free,
            meter,
        )
        .unwrap()
        .into_candidates();
        let rooms = stations(state, &node, schema, actor, &chosen, meter).unwrap();
        if !node.contains(actor) {
            continue;
        }
        for &room in entities {
            let encloses_actor = {
                let mut at = Some(room);
                while let Some(entity) = at.filter(|&entity| entity != actor) {
                    at = node
                        .relation_target(state, &registered.containment, entity)
                        .unwrap();
                }
                at.is_some()
            };
            if encloses_actor
                || !node.contains(room)
                || !node
                    .component_present(state, &registered.locus, room)
                    .unwrap()
            {
                continue;
            }
            let mut there = node.clone();
            there.set_relation(actor, registered.containment.clone(), Some(room));
            let holds = |left: EntityId, right: EntityId| {
                let action = Action::new(
                    AffordanceId::new("test").unwrap(),
                    actor,
                    vec![Value::Entity(left), Value::Entity(right)],
                );
                state
                    .evaluate_metered(
                        schema.guards()[0].formula(),
                        schema,
                        &action,
                        None,
                        &there,
                        WitnessDomain::Live,
                        &mut Meter::new(u64::MAX),
                    )
                    .unwrap()
            };
            let allowed: Vec<EntityId> = entities
                .iter()
                .copied()
                .filter(|&value| {
                    if chosen.is_empty() {
                        entities.iter().any(|&second| holds(value, second))
                    } else {
                        holds(first, value)
                    }
                })
                .collect();
            if allowed.is_empty() {
                continue;
            }
            relocated += 1;
            let formula = schema.guards()[0].formula();
            if let Some(bound) = &bound {
                for value in &allowed {
                    assert!(
                        bound.contains(value),
                        "{value:?} holds in {room:?} but is not bound: {formula:?}"
                    );
                }
            }
            if let Some(rooms) = &rooms {
                assert!(
                    rooms.contains(&room),
                    "the guard holds in {room:?} outside {rooms:?}: {formula:?}"
                );
                stationed += 1;
            }
        }
    }
    assert!(
        relocated > 1200 && stationed > 60,
        "{relocated} {stationed}"
    );
}

/// Whether a `LocusOf` condition has `input` on one side.
fn locus_binds(schema: &AffordanceSchema, input: &ParameterId) -> bool {
    let named = |term: &Term| matches!(term, Term::Input(id) if id == input);
    schema.guards()[0]
        .formula()
        .conditions()
        .iter()
        .any(|condition| {
            matches!(condition, Condition::LocusOf { entity, locus: OptionalEntity::Is(t) }
                if named(entity) || named(t))
        })
}

/// Whether the guard is one `LocusOf` or `RelationTarget` condition between
/// `input` and a term that is neither a local nor `input`, which binds it to
/// exactly the values that make it hold.
fn single_binding(schema: &AffordanceSchema, input: &ParameterId) -> bool {
    let named = |term: &Term| matches!(term, Term::Input(id) if id == input);
    let other = |term: &Term| !named(term) && !matches!(term, Term::Local(_));
    let [condition] = schema.guards()[0].formula().conditions() else {
        return false;
    };
    let (subject, target) = match condition {
        Condition::LocusOf {
            entity,
            locus: OptionalEntity::Is(target),
        } => (entity, target),
        Condition::RelationTarget {
            source,
            target: OptionalEntity::Is(target),
            ..
        } => (source, target),
        _ => return false,
    };
    (named(subject) && other(target)) || (named(target) && other(subject))
}

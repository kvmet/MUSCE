use super::*;
use musce_core::{Cascade, Containment, Description, Locus, NamedComponent};
use musce_core::{EntityBuilder, Id};

use crate::Gate;
use crate::schema::{AffordanceId, Guard, Parameter, Resolution};

mod belief;
mod gauges;
mod guards;

fn schema(parameters: Vec<Parameter>) -> AffordanceSchema {
    AffordanceSchema::guaranteed(
        AffordanceId::new("test").unwrap(),
        "Test",
        parameters,
        Vec::<Guard>::new(),
        Vec::new(),
        Gate::Open,
        Resolution::Deterministic,
    )
}

fn input(name: &str, slot: u16) -> Parameter {
    Parameter::new(
        ParameterId::new(name).unwrap(),
        name,
        ValueSort::Entity,
        Some(slot),
    )
    .unwrap()
}

fn entity(world: &mut World) -> EntityId {
    world.spawn(EntityBuilder::new()).unwrap()
}

#[test]
fn evaluates_relations_components_locus_and_existence() {
    let mut world = World::new();
    let room = {
        let mut builder = EntityBuilder::new();
        builder.add(Locus);
        world.spawn(builder).unwrap()
    };
    let bag = entity(&mut world);
    let coin = entity(&mut world);
    world.move_entity(bag, room).unwrap();
    world.move_entity(coin, bag).unwrap();

    let mut state = StateRegistry::new();
    let containment = state.register_relation::<Containment>().unwrap();
    let locus = state.register_component::<Locus>().unwrap();
    state.validate_world(&world).unwrap();

    let item = ParameterId::new("item").unwrap();
    let schema = schema(vec![input("item", 0)]);
    let action = Action::new(
        AffordanceId::new("test").unwrap(),
        bag,
        vec![Value::Entity(coin)],
    );
    let witness = LocalId::new("room").unwrap();
    let formula = Formula::new(
        vec![crate::schema::Local::new(
            witness.clone(),
            ValueSort::Entity,
        )],
        vec![
            Condition::RelationTarget {
                source: Term::Input(item.clone()),
                relation: containment,
                target: OptionalEntity::Is(Term::Actor),
            },
            Condition::LocusOf {
                entity: Term::Input(item.clone()),
                locus: OptionalEntity::Is(Term::Local(witness.clone())),
            },
            Condition::ComponentPresent {
                entity: Term::Local(witness),
                component: locus,
                present: true,
            },
            Condition::Exists {
                entity: Term::Input(item),
                exists: true,
            },
        ],
    );

    assert!(
        state
            .evaluate(&formula, &schema, &action, None, &world)
            .unwrap()
    );
}

#[test]
fn gauge_thresholds_use_registered_region_order() {
    let mut world = World::new();
    let mut described = |text: &str| {
        let mut builder = EntityBuilder::new();
        builder.add(Description(text.into()));
        world.spawn(builder).unwrap()
    };
    let long_actor = described("1234567890");
    let short_actor = described("1");
    let gauge = GaugeId::new("description_length");
    let short = GaugeRegionId::new("short").unwrap();
    let long = GaugeRegionId::new("long").unwrap();
    let mut state = StateRegistry::new();
    state
        .register_gauge(
            gauge.clone(),
            GaugeKind::Measure,
            [short.clone(), long.clone()],
            |world, entity| {
                Ok(world.get::<Description>(entity).map(|description| {
                    GaugeRegionId::new(if description.0.len() < 10 {
                        "short"
                    } else {
                        "long"
                    })
                    .unwrap()
                }))
            },
        )
        .unwrap();
    let schema = schema(Vec::new());
    let evaluate = |actor, condition| {
        let action = Action::new(AffordanceId::new("test").unwrap(), actor, Vec::new());
        state.evaluate(
            &Formula::all(vec![condition]),
            &schema,
            &action,
            None,
            &world,
        )
    };
    let at_least = |region: &GaugeRegionId| Condition::Gauge {
        entity: Term::Actor,
        gauge: gauge.clone(),
        test: GaugeTest::AtLeast(region.clone()),
    };
    let at_most = |region: &GaugeRegionId| Condition::Gauge {
        entity: Term::Actor,
        gauge: gauge.clone(),
        test: GaugeTest::AtMost(region.clone()),
    };

    assert!(evaluate(long_actor, at_least(&long)).unwrap());
    assert!(!evaluate(long_actor, at_most(&short)).unwrap());
    assert!(!evaluate(short_actor, at_least(&long)).unwrap());
    assert!(evaluate(short_actor, at_most(&short)).unwrap());
    let missing = GaugeRegionId::new("missing").unwrap();
    assert_eq!(
        evaluate(long_actor, at_least(&missing)),
        Err(EvaluationError::UnknownGaugeRegion {
            gauge: gauge.clone(),
            region: missing,
        })
    );
}

#[test]
fn gauge_values_are_nonempty_and_unique() {
    let mut state = StateRegistry::new();
    let value = GaugeRegionId::new("same").unwrap();
    for values in [vec![], vec![value.clone(), value]] {
        let result =
            state.register_gauge("broken".into(), GaugeKind::Measure, values, |_, _| Ok(None));
        assert!(matches!(
            result,
            Err(StateRegistrationError::InvalidGauge { .. })
        ));
    }
}

struct Unregistered;

impl Relation for Unregistered {
    const ACYCLIC: bool = false;
    const ON_TARGET_DESPAWN: Cascade = Cascade::Detach;
    const TARGET_TAG: &'static str = "unregistered";
}

#[test]
fn activation_fails_when_the_world_omits_a_typed_reader() {
    let world = World::new();
    let mut state = StateRegistry::new();
    state.register_relation::<Unregistered>().unwrap();
    let error = state.validate_world(&world).unwrap_err();
    assert!(error.missing()[0].contains("unregistered"));
}

#[test]
fn unknown_vocabulary_is_an_error_not_false() {
    let world = World::new();
    let actor = EntityId(1);
    let schema = schema(Vec::new());
    let action = Action::new(AffordanceId::new("test").unwrap(), actor, Vec::new());
    let formula = Formula::all(vec![Condition::ComponentPresent {
        entity: Term::Actor,
        component: ComponentId::new("typo").unwrap(),
        present: true,
    }]);
    assert!(matches!(
        StateRegistry::new().evaluate(&formula, &schema, &action, None, &world),
        Err(EvaluationError::UnknownComponent(_))
    ));
}

#[test]
fn both_constructors_supply_builtin_structural_readers() {
    for mut state in [StateRegistry::new(), StateRegistry::default()] {
        let mut world = World::new();
        let room = entity(&mut world);
        let item = entity(&mut world);
        world.insert(room, Locus).unwrap();
        world.move_entity(item, room).unwrap();
        let containment = RelationId::new(Containment::TARGET_TAG).unwrap();
        let locus = ComponentId::new(Locus::TAG).unwrap();
        assert!(state.has_relation(&containment));
        assert!(state.has_component(&locus));
        state.validate_world(&world).unwrap();
        let schema = schema(Vec::new());
        let action = Action::new(schema.id().clone(), item, Vec::new());
        let formula = Formula::all(vec![
            Condition::RelationTarget {
                source: Term::Actor,
                relation: containment.clone(),
                target: OptionalEntity::Is(Term::Constant(Value::Entity(room))),
            },
            Condition::ComponentPresent {
                entity: Term::Constant(Value::Entity(room)),
                component: locus.clone(),
                present: true,
            },
            Condition::ComponentPresent {
                entity: Term::Actor,
                component: locus.clone(),
                present: false,
            },
        ]);
        assert!(
            state
                .evaluate(&formula, &schema, &action, None, &world)
                .unwrap()
        );
        assert_eq!(
            state.register_relation::<Containment>().unwrap(),
            containment
        );
        assert_eq!(state.register_component::<Locus>().unwrap(), locus);
        assert!(
            state
                .evaluate(&formula, &schema, &action, None, &world)
                .unwrap()
        );
        world.unrelate::<Containment>(item);
        assert!(
            !state
                .evaluate(&formula, &schema, &action, None, &world)
                .unwrap()
        );
    }
}

struct ContainmentCollision;
impl Relation for ContainmentCollision {
    const ACYCLIC: bool = false;
    const ON_TARGET_DESPAWN: Cascade = Cascade::Detach;
    const TARGET_TAG: &'static str = Containment::TARGET_TAG;
}

struct LocusCollision;
impl Relation for LocusCollision {
    const ACYCLIC: bool = false;
    const ON_TARGET_DESPAWN: Cascade = Cascade::Detach;
    const TARGET_TAG: &'static str = Locus::TAG;
}

#[test]
fn builtin_readers_reject_other_types_with_the_same_ids() {
    for mut state in [StateRegistry::new(), StateRegistry::default()] {
        assert!(matches!(
            state.register_relation::<ContainmentCollision>(),
            Err(StateRegistrationError::IdCollision {
                kind: "relation",
                ..
            })
        ));
        assert!(matches!(
            state.register_component::<musce_core::RelTarget<LocusCollision>>(),
            Err(StateRegistrationError::IdCollision {
                kind: "component",
                ..
            })
        ));
        assert!(state.register_relation::<Containment>().is_ok());
        assert!(state.register_component::<Locus>().is_ok());
    }
}

#[test]
fn builtin_readers_do_not_register_unknown_app_vocabulary() {
    for state in [StateRegistry::new(), StateRegistry::default()] {
        let world = World::new();
        let schema = schema(Vec::new());
        let action = Action::new(schema.id().clone(), EntityId(1), Vec::new());
        let relation = RelationId::new("app_relation").unwrap();
        let component = ComponentId::new("app_component").unwrap();
        assert!(!state.has_relation(&relation));
        assert!(!state.has_component(&component));
        assert_eq!(
            state.evaluate(
                &Formula::all(vec![Condition::RelationTarget {
                    source: Term::Actor,
                    relation: relation.clone(),
                    target: OptionalEntity::IsUnset,
                }]),
                &schema,
                &action,
                None,
                &world
            ),
            Err(EvaluationError::UnknownRelation(relation))
        );
        assert_eq!(
            state.evaluate(
                &Formula::all(vec![Condition::ComponentPresent {
                    entity: Term::Actor,
                    component: component.clone(),
                    present: false,
                }]),
                &schema,
                &action,
                None,
                &world
            ),
            Err(EvaluationError::UnknownComponent(component))
        );
    }
}

#[test]
fn oracle_propagates_gauge_evaluation_errors_in_both_phases() {
    use crate::schema::Effect;
    use crate::{AffordanceRegistryBuilder, EffectContractError, EffectOracle, HandlerOutcome};

    for result_subject in [false, true] {
        for fail_before in [false, true] {
            let mut world = World::new();
            let actor = entity(&mut world);
            if !fail_before {
                world.insert(actor, Description(String::new())).unwrap();
            }
            let gauge = GaugeId::new("health");
            let mut state = StateRegistry::new();
            state
                .register_gauge(
                    gauge.clone(),
                    GaugeKind::Measure,
                    [
                        GaugeRegionId::new("all").unwrap(),
                        GaugeRegionId::new("higher").unwrap(),
                    ],
                    |world, entity| {
                        Ok(Some(
                            GaugeRegionId::new(if world.has::<Description>(entity) {
                                "all"
                            } else {
                                "invalid"
                            })
                            .unwrap(),
                        ))
                    },
                )
                .unwrap();
            let result = ParameterId::new("selected").unwrap();
            let parameters = if result_subject {
                vec![Parameter::new(result.clone(), "selected", ValueSort::Entity, None).unwrap()]
            } else {
                Vec::new()
            };
            let mut builder = AffordanceRegistryBuilder::new(state);
            let schema = AffordanceSchema::guaranteed(
                AffordanceId::new("test").unwrap(),
                "test",
                parameters,
                Vec::new(),
                vec![Effect::ShiftGauge {
                    entity: if result_subject {
                        Term::Result(result)
                    } else {
                        Term::Actor
                    },
                    gauge: gauge.clone(),
                    direction: crate::GaugeDirection::Up,
                }],
                Gate::Open,
                Resolution::Deterministic,
            );
            builder
                .register(schema, |_ctx, _action| {
                    HandlerOutcome::committed(ActionResults::empty())
                })
                .unwrap();
            let registry = builder.build(&world).unwrap();
            let action = Action::new(AffordanceId::new("test").unwrap(), actor, Vec::new());
            let actual = EffectOracle::capture(&registry, &world, &action).and_then(|oracle| {
                world.remove::<Description>(actor).unwrap();
                oracle.verify(
                    &registry,
                    &world,
                    &if result_subject {
                        ActionResults::new(
                            [(ParameterId::new("selected").unwrap(), actor.into())].into(),
                        )
                    } else {
                        ActionResults::empty()
                    },
                )
            });
            assert_eq!(
                actual,
                Err(EffectContractError::Evaluation(
                    EvaluationError::UnknownGaugeRegion {
                        gauge,
                        region: GaugeRegionId::new("invalid").unwrap(),
                    }
                ))
            );
        }
    }
}

#[test]
fn component_ids_are_sorted() {
    let mut state = StateRegistry::new();
    state.register_component::<Description>().unwrap();
    state.register_component::<Id>().unwrap();
    let ids: Vec<&str> = state.component_ids().iter().map(|id| id.as_str()).collect();
    let mut sorted = ids.clone();
    sorted.sort();
    assert_eq!(ids, sorted);
    assert_eq!(ids.len(), 3);
}

#[test]
fn read_component_reads_presence_and_rejects_unknown_ids() {
    let mut world = World::new();
    let room = {
        let mut builder = EntityBuilder::new();
        builder.add(Locus);
        world.spawn(builder).unwrap()
    };
    let coin = entity(&mut world);
    let state = StateRegistry::new();
    let locus = ComponentId::new(Locus::TAG).unwrap();

    assert_eq!(state.read_component(&locus, &world, room), Ok(true));
    assert_eq!(state.read_component(&locus, &world, coin), Ok(false));
    let unknown = ComponentId::new("app_component").unwrap();
    assert_eq!(
        state.read_component(&unknown, &world, room),
        Err(EvaluationError::UnknownComponent(unknown))
    );
}

#[test]
fn component_kinds_match_their_derived_reads() {
    let mut world = World::new();
    let room = entity(&mut world);
    let coin = entity(&mut world);
    world.move_entity(coin, room).unwrap();
    let gone = entity(&mut world);
    world.despawn(gone);

    let mut state = StateRegistry::new();
    let id = state.register_component::<Id>().unwrap();
    let link = state
        .register_component::<musce_core::RelTarget<Containment>>()
        .unwrap();
    let locus = ComponentId::new(Locus::TAG).unwrap();
    state.validate_world(&world).unwrap();

    assert_eq!(state.component_kind(&id), Ok(ComponentKind::Identity));
    assert_eq!(
        state.component_kind(&link),
        Ok(ComponentKind::RelationLink(Containment::TARGET_TAG))
    );
    assert_eq!(state.component_kind(&locus), Ok(ComponentKind::Stored));
    let unknown = ComponentId::new("app_component").unwrap();
    assert_eq!(
        state.component_kind(&unknown),
        Err(EvaluationError::UnknownComponent(unknown))
    );

    for entity in [room, coin, gone] {
        assert_eq!(
            state.read_component(&id, &world, entity),
            Ok(world.contains(entity))
        );
        assert_eq!(
            state.read_component(&link, &world, entity),
            Ok(world.target_of::<Containment>(entity).is_some())
        );
    }
}

#[test]
fn metered_evaluation_charges_each_condition_read_until_the_first_false() {
    let mut world = World::new();
    let actor = entity(&mut world);
    let state = StateRegistry::new();
    let schema = schema(Vec::new());
    let action = Action::new(AffordanceId::new("test").unwrap(), actor, Vec::new());
    let exists = |exists| Condition::Exists {
        entity: Term::Actor,
        exists,
    };
    // Reads true then false and stops: 2 units. A third read would need 3.
    let formula = Formula::all(vec![exists(true), exists(false), exists(true)]);
    let run = |budget| {
        state.evaluate_metered(
            &formula,
            &schema,
            &action,
            None,
            &world,
            WitnessDomain::Live,
            &mut Meter::new(budget),
        )
    };
    assert_eq!(run(2), Ok(false));
    assert_eq!(run(1), Err(Abort::Exhausted));
}

#[test]
fn reverse_binding_charges_rejected_sources_and_keeps_the_candidate_charge() {
    let mut world = World::new();
    let actor = entity(&mut world);
    let item = entity(&mut world);
    world.move_entity(item, actor).unwrap();
    let mut state = StateRegistry::new();
    let relation = state.register_relation::<Containment>().unwrap();
    let x = ParameterId::new("x").unwrap();
    let held = Formula::all(vec![Condition::RelationTarget {
        source: Term::Input(x.clone()),
        relation: relation.clone(),
        target: OptionalEntity::Is(Term::Actor),
    }]);
    let schema = AffordanceSchema::guaranteed(
        AffordanceId::new("use").unwrap(),
        "use",
        vec![input("x", 0)],
        vec![Guard::new(held, "not held")],
        vec![],
        Gate::Open,
        Resolution::Deterministic,
    );
    let bind = |node: &Node<'_>, budget| {
        bind_by_guards(
            &state,
            node,
            &schema,
            actor,
            &[],
            &x,
            ActorPlace::AtNode,
            &mut Meter::new(budget),
        )
    };
    let mut node = Node::new(&world);
    assert_eq!(bind(&node, 2), Err(Abort::Exhausted));
    assert_eq!(bind(&node, 3), Ok(Binding::Candidates([item].into())));
    node.set_relation(item, relation, None);
    assert_eq!(bind(&node, 2), Err(Abort::Exhausted));
    assert_eq!(bind(&node, 3), Ok(Binding::Impossible));
}

#[test]
fn metered_evaluation_charges_each_local_candidate() {
    let mut world = World::new();
    let actor = entity(&mut world);
    entity(&mut world);
    entity(&mut world);
    let state = StateRegistry::new();
    let schema = schema(Vec::new());
    let action = Action::new(AffordanceId::new("test").unwrap(), actor, Vec::new());
    let witness = LocalId::new("dead").unwrap();
    let formula = Formula::new(
        vec![crate::schema::Local::new(
            witness.clone(),
            ValueSort::Entity,
        )],
        vec![Condition::Exists {
            entity: Term::Local(witness),
            exists: false,
        }],
    );
    let run = |domain, budget| {
        state.evaluate_metered(
            &formula,
            &schema,
            &action,
            None,
            &world,
            domain,
            &mut Meter::new(budget),
        )
    };
    // All three identities are scanned, bound and tested.
    assert_eq!(run(WitnessDomain::Live, 9), Ok(false));
    assert_eq!(run(WitnessDomain::Live, 8), Err(Abort::Exhausted));
    let absent = [EntityId(world.next_id())];
    let known = WitnessDomain::LiveKnown(&absent);
    assert_eq!(run(known, 1), Ok(false));
    assert_eq!(run(known, 0), Err(Abort::Exhausted));
}

#[test]
fn dispatch_reports_a_guard_evaluation_error_as_an_error_not_a_refusal() {
    use crate::{AffordanceRegistryBuilder, HandlerOutcome, PerformError, Verdict};

    let mut world = World::new();
    let actor = entity(&mut world);
    let gauge = GaugeId::new("health");
    let mut state = StateRegistry::new();
    let all = GaugeRegionId::new("all").unwrap();
    state
        .register_gauge(gauge.clone(), GaugeKind::Measure, [all.clone()], |_, _| {
            Ok(Some(GaugeRegionId::new("invalid").unwrap()))
        })
        .unwrap();
    let mut builder = AffordanceRegistryBuilder::new(state);
    let schema = AffordanceSchema::guaranteed(
        AffordanceId::new("test").unwrap(),
        "test",
        Vec::new(),
        vec![Guard::new(
            Formula::all(vec![Condition::Gauge {
                entity: Term::Actor,
                gauge: gauge.clone(),
                test: GaugeTest::AtLeast(all),
            }]),
            "too weak",
        )],
        Vec::new(),
        Gate::Open,
        Resolution::Deterministic,
    );
    builder
        .register(schema, |_ctx, _action| {
            HandlerOutcome::committed(ActionResults::empty())
        })
        .unwrap();
    let registry = builder.build(&world).unwrap();
    let action = Action::new(AffordanceId::new("test").unwrap(), actor, Vec::new());
    let actual = registry.perform(
        &mut world,
        &mut crate::EventBatch::default(),
        &Verdict::guest(),
        &action,
    );
    assert!(
        matches!(
            actual,
            Err(PerformError::Evaluation(EvaluationError::UnknownGaugeRegion {
                ref gauge, ..
            })) if *gauge == GaugeId::new("health")
        ),
        "{actual:?}"
    );
}

#[test]
fn x1_charges_one_lookup_per_use_of_an_unbound_input() {
    use crate::schema::Local;
    let state = StateRegistry::new();
    let mut world = World::new();
    let actor = entity(&mut world);
    let name = |i| format!("p{i}");
    let parameters = (0..128)
        .rev()
        .map(|i| input(&name(i), i))
        .collect::<Vec<_>>();
    let slot = ParameterId::new(name(126)).unwrap();
    let local = LocalId::new("container").unwrap();
    let link = |target| Condition::RelationTarget {
        source: Term::Input(ParameterId::new(name(127)).unwrap()),
        relation: RelationId::new(Containment::TARGET_TAG).unwrap(),
        target: OptionalEntity::Is(target),
    };
    let guard = Formula::new(
        vec![Local::new(local.clone(), ValueSort::Entity)],
        vec![link(Term::Local(local)), link(Term::Input(slot.clone()))],
    );
    let schema = AffordanceSchema::guaranteed(
        AffordanceId::new("wide").unwrap(),
        "wide",
        parameters,
        vec![Guard::new(guard, "missing")],
        vec![],
        Gate::Open,
        Resolution::Deterministic,
    );
    let chosen = [Some(actor); 126];
    let bind = |budget| {
        bind_x1_input(
            &state,
            &Node::new(&world),
            &schema,
            actor,
            &chosen,
            &slot,
            &mut Meter::new(budget),
        )
    };
    // One guard, two conditions on each pass and one input lookup per pass.
    let cost = 1 + 2 * 2 + 2;
    assert_eq!(bind(cost - 1), Err(Abort::Exhausted));
    assert_eq!(bind(cost), Ok(Binding::Unconstrained));
}

#[test]
fn x1_charges_each_pass_and_stops_at_the_gauge_boundary() {
    use crate::schema::Local;
    let state = StateRegistry::new();
    let mut world = World::new();
    let relation = RelationId::new(Containment::TARGET_TAG).unwrap();
    let [actor, a, b, target] = [(); 4].map(|_| entity(&mut world));
    world.move_entity(actor, a).unwrap();
    world.move_entity(a, b).unwrap();
    world.move_entity(b, target).unwrap();
    let x = ParameterId::new("x").unwrap();
    let [first, second] = ["first", "second"].map(|name| LocalId::new(name).unwrap());
    let link = |source, target| Condition::RelationTarget {
        source,
        relation: relation.clone(),
        target: OptionalEntity::Is(target),
    };
    let chain = Formula::new(
        vec![
            Local::new(first.clone(), ValueSort::Entity),
            Local::new(second.clone(), ValueSort::Entity),
        ],
        vec![
            link(Term::Local(second.clone()), Term::Input(x.clone())),
            link(Term::Local(first.clone()), Term::Local(second)),
            link(Term::Actor, Term::Local(first)),
        ],
    );
    let mixed = Formula::all(vec![
        link(Term::Actor, Term::Input(x.clone())),
        Condition::Gauge {
            entity: Term::Actor,
            gauge: "health".into(),
            test: GaugeTest::IsSet,
        },
    ]);
    let schema = AffordanceSchema::guaranteed(
        AffordanceId::new("test").unwrap(),
        "Test",
        vec![input("x", 0)],
        vec![Guard::new(chain, "chain"), Guard::new(mixed, "mixed")],
        Vec::new(),
        Gate::Open,
        Resolution::Deterministic,
    );
    let bind = |budget| {
        bind_x1_input(
            &state,
            &Node::new(&world),
            &schema,
            actor,
            &[],
            &x,
            &mut Meter::new(budget),
        )
    };
    // Two guards, three local passes and one binding pass, three reads and one value.
    let cost = 2 + 4 * 3 + 3 + 1;
    assert_eq!(bind(cost - 1), Err(Abort::Exhausted));
    assert_eq!(bind(cost), Ok(Binding::Determined(target)));
}

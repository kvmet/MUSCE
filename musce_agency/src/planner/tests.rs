use super::*;
use crate::UnitCost;
use musce_action::schema::{
    ActionOutcome, ComponentId, Guard, Local, Parameter, ParameterMode, RelationId,
};
use musce_action::state::{GaugeRegion, StateRegistry};
use musce_action::{AffordanceRegistryBuilder, GaugeId, GaugeLevel, GaugeTarget, HandlerOutcome};
use musce_core::EntityBuilder;
use musce_core::{Containment, Locus, NamedComponent, Relation};

fn goal_true(
    registry: &AffordanceRegistry,
    actor: EntityId,
    goal: &Formula,
    known: &[EntityId],
    world: &World,
) -> bool {
    crate::evaluate_goal(
        registry,
        actor,
        goal,
        known,
        world,
        &mut musce_action::Meter::new(u64::MAX),
    )
    .unwrap()
}

#[test]
fn dead_entities_cannot_witness_existential_goals() {
    let mut world = World::new();
    let actor = world.spawn(EntityBuilder::new()).unwrap();
    let dead = world.spawn(EntityBuilder::new()).unwrap();
    world.despawn(dead);
    let registry = AffordanceRegistry::empty(&world).unwrap();
    let local = LocalId::new("witness").unwrap();
    let goal = Formula::new(
        vec![Local::new(local.clone(), ValueSort::Entity)],
        vec![Condition::Exists {
            entity: Term::Local(local),
            exists: false,
        }],
    );
    let planner = Planner::new(&UnitCost);
    let known = [actor, dead];

    assert!(!goal_true(&registry, actor, &goal, &known, &world));
    assert!(
        planner
            .plan(&registry, actor, &goal, &known, &world)
            .is_none()
    );
    let mut driver = crate::Driver::new(actor, goal, 0, u64::MAX);
    assert_eq!(
        driver.next(
            &registry,
            &musce_action::Verdict::guest(),
            &crate::plan::Unit,
            &known,
            &world
        ),
        crate::Next::Complete(crate::Progress::Abandoned)
    );
}

#[test]
fn an_unused_entity_local_still_requires_a_live_known_witness() {
    let mut world = World::new();
    let actor = world.spawn(EntityBuilder::new()).unwrap();
    let dead = world.spawn(EntityBuilder::new()).unwrap();
    world.despawn(dead);
    let registry = AffordanceRegistry::empty(&world).unwrap();
    let goal = Formula::new(
        vec![Local::new(
            LocalId::new("witness").unwrap(),
            ValueSort::Entity,
        )],
        Vec::new(),
    );
    let planner = Planner::new(&UnitCost);

    for known in [&[][..], &[dead][..]] {
        assert!(!goal_true(&registry, actor, &goal, known, &world));
        assert!(
            planner
                .plan(&registry, actor, &goal, known, &world)
                .is_none()
        );
    }
    assert!(goal_true(&registry, actor, &goal, &[dead, actor], &world));
    assert_eq!(
        planner.plan(&registry, actor, &goal, &[dead, actor], &world),
        Some(Vec::new())
    );
    let dead_constant = Formula::all(vec![Condition::Exists {
        entity: Term::Constant(Value::Entity(dead)),
        exists: false,
    }]);
    assert!(goal_true(&registry, actor, &dead_constant, &[], &world));
}

#[test]
fn destruction_cannot_satisfy_an_existential_witness_goal() {
    let mut world = World::new();
    let actor = world.spawn(EntityBuilder::new()).unwrap();
    let witness = world.spawn(EntityBuilder::new()).unwrap();
    let mut builder = AffordanceRegistryBuilder::new(StateRegistry::new());
    builder
        .register(
            AffordanceSchema::new(
                AffordanceId::new("destroy").unwrap(),
                "destroy",
                Vec::new(),
                Vec::new(),
                vec![Effect::Destroy {
                    entity: Term::Constant(Value::Entity(witness)),
                }],
                Gate::Open,
                Resolution::Deterministic,
            ),
            move |ctx, _| {
                ctx.world.despawn(witness);
                HandlerOutcome::committed(ActionOutcome::empty())
            },
        )
        .unwrap();
    let registry = builder.build(&world).unwrap();
    let local = LocalId::new("witness").unwrap();
    let goal = Formula::new(
        vec![Local::new(local.clone(), ValueSort::Entity)],
        vec![Condition::Exists {
            entity: Term::Local(local),
            exists: false,
        }],
    );
    let planner = Planner::new(&UnitCost);
    assert!(
        planner
            .plan(&registry, actor, &goal, &[actor, witness], &world)
            .is_none()
    );
}

struct Fixture {
    world: World,
    registry: AffordanceRegistry,
    actor: EntityId,
    first: EntityId,
    second: EntityId,
    goal: Formula,
}

fn fixture(held: bool) -> Fixture {
    let mut world = World::new();
    let actor = world.spawn(EntityBuilder::new()).unwrap();
    let first = world.spawn(EntityBuilder::new()).unwrap();
    let second = world.spawn(EntityBuilder::new()).unwrap();
    if held {
        world.move_entity(first, actor).unwrap();
        world.move_entity(second, actor).unwrap();
    }

    let relation = RelationId::new(Containment::TARGET_TAG).unwrap();
    let marker = ComponentId::new(Locus::TAG).unwrap();
    let item = ParameterId::new("item").unwrap();
    let food = ParameterId::new("food").unwrap();

    let take = AffordanceSchema::new(
        AffordanceId::new("take").unwrap(),
        "take",
        vec![
            Parameter::new(
                item.clone(),
                "item",
                ValueSort::Entity,
                ParameterMode::Input,
                0,
            )
            .unwrap(),
        ],
        Vec::new(),
        vec![Effect::SetRelation {
            source: Term::Input(item),
            relation: relation.clone(),
            target: Term::Actor,
        }],
        Gate::Open,
        Resolution::Deterministic,
    );
    let eat = AffordanceSchema::new(
        AffordanceId::new("eat").unwrap(),
        "eat",
        vec![
            Parameter::new(
                food.clone(),
                "food",
                ValueSort::Entity,
                ParameterMode::Input,
                0,
            )
            .unwrap(),
        ],
        vec![Guard::new(
            Formula::all(vec![Condition::RelationTarget {
                source: Term::Input(food),
                relation,
                target: OptionalEntity::Is(Term::Actor),
            }]),
            "not held",
        )],
        vec![Effect::SetComponent {
            entity: Term::Actor,
            component: marker.clone(),
        }],
        Gate::Open,
        Resolution::Contested,
    );

    let mut state = StateRegistry::new();
    state.register_relation::<Containment>().unwrap();
    state.register_component::<Locus>().unwrap();
    let mut builder = AffordanceRegistryBuilder::new(state);
    builder
        .register(take, |_, _| {
            HandlerOutcome::committed(ActionOutcome::empty())
        })
        .unwrap();
    builder
        .register(
            eat,
            |_, _| HandlerOutcome::committed(ActionOutcome::empty()),
        )
        .unwrap();
    let registry = builder.build(&world).unwrap();
    let goal = Formula::all(vec![Condition::ComponentPresent {
        entity: Term::Actor,
        component: marker,
        present: true,
    }]);

    Fixture {
        world,
        registry,
        actor,
        first,
        second,
        goal,
    }
}

#[test]
fn regression_emits_canonical_ground_actions() {
    let fixture = fixture(false);
    let costs = UnitCost;
    let plan = Planner::new(&costs)
        .plan(
            &fixture.registry,
            fixture.actor,
            &fixture.goal,
            &[fixture.first],
            &fixture.world,
        )
        .unwrap();

    assert_eq!(plan.len(), 2);
    assert_eq!(plan[0].affordance().as_str(), "take");
    assert_eq!(plan[1].affordance().as_str(), "eat");
    assert_eq!(plan[0].inputs(), &[Value::Entity(fixture.first)]);
    assert_eq!(plan[1].inputs(), &[Value::Entity(fixture.first)]);
}

#[test]
fn excluding_one_grounding_preserves_another() {
    let fixture = fixture(true);
    let costs = UnitCost;
    let planner = Planner::new(&costs);
    let first_plan = planner
        .plan(
            &fixture.registry,
            fixture.actor,
            &fixture.goal,
            &[fixture.first, fixture.second],
            &fixture.world,
        )
        .unwrap();
    let replacement = planner
        .plan_excluding(
            &fixture.registry,
            fixture.actor,
            &fixture.goal,
            &[fixture.first, fixture.second],
            &fixture.world,
            &first_plan,
        )
        .unwrap();

    assert_eq!(replacement.len(), 1);
    assert_ne!(replacement[0].inputs(), first_plan[0].inputs());
}

#[test]
fn side_effect_interference_rejects_a_self_defeating_achiever() {
    let mut world = World::new();
    let actor = world.spawn(EntityBuilder::new()).unwrap();
    let item = world.spawn(EntityBuilder::new()).unwrap();
    let relation = RelationId::new(Containment::TARGET_TAG).unwrap();
    let marker = ComponentId::new(Locus::TAG).unwrap();
    let input = ParameterId::new("item").unwrap();
    let schema = AffordanceSchema::new(
        AffordanceId::new("bad-achiever").unwrap(),
        "bad achiever",
        vec![
            Parameter::new(
                input.clone(),
                "item",
                ValueSort::Entity,
                ParameterMode::Input,
                0,
            )
            .unwrap(),
        ],
        Vec::new(),
        vec![
            Effect::SetComponent {
                entity: Term::Actor,
                component: marker.clone(),
            },
            Effect::SetRelation {
                source: Term::Input(input),
                relation: relation.clone(),
                target: Term::Actor,
            },
        ],
        Gate::Open,
        Resolution::Deterministic,
    );
    let mut state = StateRegistry::new();
    state.register_relation::<Containment>().unwrap();
    state.register_component::<Locus>().unwrap();
    let mut builder = AffordanceRegistryBuilder::new(state);
    builder
        .register(schema, |_, _| {
            HandlerOutcome::committed(ActionOutcome::empty())
        })
        .unwrap();
    let registry = builder.build(&world).unwrap();
    let goal = Formula::all(vec![
        Condition::ComponentPresent {
            entity: Term::Actor,
            component: marker,
            present: true,
        },
        Condition::RelationTarget {
            source: Term::Constant(Value::Entity(item)),
            relation,
            target: OptionalEntity::IsNot(Term::Actor),
        },
    ]);

    assert!(
        Planner::new(&UnitCost)
            .plan(&registry, actor, &goal, &[item], &world)
            .is_none()
    );
}

#[test]
fn a_different_functional_assignment_achieves_inequality() {
    let mut world = World::new();
    let actor = world.spawn(EntityBuilder::new()).unwrap();
    let destination = world.spawn(EntityBuilder::new()).unwrap();
    let item = world.spawn(EntityBuilder::new()).unwrap();
    world.move_entity(item, actor).unwrap();
    let relation = RelationId::new(Containment::TARGET_TAG).unwrap();
    let input = ParameterId::new("item").unwrap();
    let schema = AffordanceSchema::new(
        AffordanceId::new("discard").unwrap(),
        "discard",
        vec![
            Parameter::new(
                input.clone(),
                "item",
                ValueSort::Entity,
                ParameterMode::Input,
                0,
            )
            .unwrap(),
        ],
        Vec::new(),
        vec![Effect::SetRelation {
            source: Term::Input(input),
            relation: relation.clone(),
            target: Term::Constant(Value::Entity(destination)),
        }],
        Gate::Open,
        Resolution::Deterministic,
    );
    let mut state = StateRegistry::new();
    state.register_relation::<Containment>().unwrap();
    let mut builder = AffordanceRegistryBuilder::new(state);
    builder
        .register(schema, |_, _| {
            HandlerOutcome::committed(ActionOutcome::empty())
        })
        .unwrap();
    let registry = builder.build(&world).unwrap();
    let goal = Formula::all(vec![Condition::RelationTarget {
        source: Term::Constant(Value::Entity(item)),
        relation,
        target: OptionalEntity::IsNot(Term::Actor),
    }]);

    let plan = Planner::new(&UnitCost)
        .plan(&registry, actor, &goal, &[item], &world)
        .unwrap();
    assert_eq!(plan.len(), 1);
    assert_eq!(plan[0].affordance().as_str(), "discard");
}

#[test]
fn descendant_locus_regression_can_take_then_move_the_carrier() {
    let mut world = World::new();
    let origin = world
        .spawn({
            let mut builder = EntityBuilder::new();
            builder.add(Locus);
            builder
        })
        .unwrap();
    let destination = world
        .spawn({
            let mut builder = EntityBuilder::new();
            builder.add(Locus);
            builder
        })
        .unwrap();
    let actor = world.spawn(EntityBuilder::new()).unwrap();
    let item = world.spawn(EntityBuilder::new()).unwrap();
    world.move_entity(actor, origin).unwrap();
    world.move_entity(item, origin).unwrap();
    let relation = RelationId::new(Containment::TARGET_TAG).unwrap();
    let item_input = ParameterId::new("item").unwrap();
    let destination_input = ParameterId::new("destination").unwrap();
    let take = AffordanceSchema::new(
        AffordanceId::new("take").unwrap(),
        "take",
        vec![
            Parameter::new(
                item_input.clone(),
                "item",
                ValueSort::Entity,
                ParameterMode::Input,
                0,
            )
            .unwrap(),
        ],
        Vec::new(),
        vec![Effect::SetRelation {
            source: Term::Input(item_input),
            relation,
            target: Term::Actor,
        }],
        Gate::Open,
        Resolution::Deterministic,
    );
    let go = AffordanceSchema::new(
        AffordanceId::new("go").unwrap(),
        "go",
        vec![
            Parameter::new(
                destination_input.clone(),
                "destination",
                ValueSort::Entity,
                ParameterMode::Input,
                0,
            )
            .unwrap(),
        ],
        Vec::new(),
        vec![
            Effect::SetRelation {
                source: Term::Actor,
                relation: RelationId::new(Containment::TARGET_TAG).unwrap(),
                target: Term::Input(destination_input.clone()),
            },
            Effect::SetLocus {
                entity: Term::Actor,
                locus: Term::Input(destination_input),
            },
        ],
        Gate::Open,
        Resolution::Deterministic,
    );
    let mut state = StateRegistry::new();
    state.register_relation::<Containment>().unwrap();
    let mut builder = AffordanceRegistryBuilder::new(state);
    for schema in [take, go] {
        builder
            .register(schema, |ctx, action| {
                let target = action.inputs()[0].as_entity().unwrap();
                if action.affordance().as_str() == "take" {
                    ctx.world.move_entity(target, ctx.actor()).unwrap();
                } else {
                    ctx.world.move_entity(ctx.actor(), target).unwrap();
                }
                HandlerOutcome::committed(ActionOutcome::empty())
            })
            .unwrap();
    }
    let registry = builder.build(&world).unwrap();
    let goal = Formula::all(vec![Condition::LocusOf {
        entity: Term::Constant(Value::Entity(item)),
        locus: OptionalEntity::Is(Term::Constant(Value::Entity(destination))),
    }]);

    let plan = Planner::new(&UnitCost)
        .plan(&registry, actor, &goal, &[item, destination], &world)
        .unwrap();
    assert_eq!(
        plan.iter()
            .map(|action| action.affordance().as_str())
            .collect::<Vec<_>>(),
        ["take", "go"]
    );
    for action in plan {
        let oracle = musce_action::EffectOracle::capture(&registry, &world, &action).unwrap();
        let mut out = Vec::new();
        let outcome = musce_action::SystemCtx::new(
            &mut world,
            &registry,
            1,
            std::time::SystemTime::UNIX_EPOCH,
            &[],
            &mut out,
        )
        .perform(&musce_action::Verdict::guest(), &action)
        .unwrap();
        let musce_action::PerformOutcome::Committed(outcome) = outcome else {
            panic!("planned step refused");
        };
        oracle.verify(&registry, &world, &outcome).unwrap();
    }
    assert_eq!(world.enclosing_locus(item), Some(destination));
}

#[test]
fn gauge_regression_repeats_a_directional_affordance_by_region() {
    let mut world = World::new();
    let actor = world
        .spawn({
            let mut builder = EntityBuilder::new();
            builder.add(musce_core::Description("low".into()));
            builder
        })
        .unwrap();
    let gauge = GaugeId::new("description-length");
    let low = musce_action::schema::GaugeRegionId::new("low").unwrap();
    let middle = musce_action::schema::GaugeRegionId::new("middle").unwrap();
    let high = musce_action::schema::GaugeRegionId::new("high").unwrap();
    let mut state = StateRegistry::new();
    state
        .register_gauge(
            gauge.clone(),
            vec![
                GaugeRegion::new(low, GaugeTarget::at_most(GaugeLevel::new(9))),
                GaugeRegion::new(
                    middle,
                    GaugeTarget::between(GaugeLevel::new(10), GaugeLevel::new(19)).unwrap(),
                ),
                GaugeRegion::new(high.clone(), GaugeTarget::at_least(GaugeLevel::new(20))),
            ],
            |world, entity| {
                world
                    .get::<musce_core::Description>(entity)
                    .map(|value| GaugeLevel::new(value.0.len().min(usize::from(u8::MAX)) as u8))
            },
        )
        .unwrap();
    let schema = AffordanceSchema::new(
        AffordanceId::new("lengthen").unwrap(),
        "lengthen",
        Vec::new(),
        Vec::new(),
        vec![Effect::ShiftGauge {
            entity: Term::Actor,
            gauge: gauge.clone(),
            direction: GaugeDirection::Up,
        }],
        Gate::Open,
        Resolution::Deterministic,
    );
    let mut builder = AffordanceRegistryBuilder::new(state);
    builder
        .register(schema, |_, _| {
            HandlerOutcome::committed(ActionOutcome::empty())
        })
        .unwrap();
    let registry = builder.build(&world).unwrap();
    let goal = Formula::all(vec![Condition::GaugeAtLeast {
        entity: Term::Actor,
        gauge,
        region: high,
    }]);

    let plan = Planner::new(&UnitCost)
        .plan(&registry, actor, &goal, &[], &world)
        .unwrap();
    assert_eq!(plan.len(), 2);
    assert!(
        plan.iter()
            .all(|action| action.affordance().as_str() == "lengthen")
    );
}

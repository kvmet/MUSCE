use super::*;

fn made() -> ParameterId {
    ParameterId::new("made").unwrap()
}

/// `make` creates `made`: it returns `returns` when given, and a fresh entity
/// otherwise. `mark(target)` is Contested and refuses `refused`.
fn result_registry(
    world: &World,
    returns: Option<EntityId>,
    refused: Option<EntityId>,
) -> AffordanceRegistry {
    let mut builder = AffordanceRegistryBuilder::new(StateRegistry::new());
    let make = schema(
        "make",
        vec![entity("made", ParameterMode::Result)],
        Vec::new(),
        vec![Effect::Create { result: made() }],
        Gate::Open,
    );
    builder
        .register(make, move |ctx, _| {
            let made = returns.unwrap_or_else(|| ctx.world.spawn(EntityBuilder::new()).unwrap());
            HandlerOutcome::committed(ActionOutcome::new(vec![Value::Entity(made)]))
        })
        .unwrap();
    let plain = mark(Gate::Open, Vec::new());
    let contested = AffordanceSchema::new(
        plain.id().clone(),
        "mark",
        plain.parameters().to_vec(),
        Vec::new(),
        plain.effects().to_vec(),
        Gate::Open,
        Resolution::Contested,
    );
    builder
        .register(contested, move |ctx, action| {
            if action.inputs()[0].as_entity() == refused {
                return HandlerOutcome::refused("refused");
            }
            ctx.world.insert(ctx.actor(), Locus).unwrap();
            HandlerOutcome::committed(ActionOutcome::empty())
        })
        .unwrap();
    builder.build(world).unwrap()
}

fn make_by(actor: EntityId) -> GroundAction {
    GroundAction::new(AffordanceId::new("make").unwrap(), actor, Vec::new())
}

#[test]
fn a_later_step_takes_the_live_created_result() {
    for interloper in [false, true] {
        let mut world = World::new();
        let actor = world.spawn(EntityBuilder::new()).unwrap();
        let registry = result_registry(&world, None, None);
        let modeled = EntityId(world.next_id());
        let mut driver = Driver::new(actor, marked(), 2, u64::MAX);
        let next = |driver: &mut Driver, world: &World| {
            driver.next(&registry, &Verdict::guest(), &Unit, &[], world)
        };

        assert_eq!(next(&mut driver, &world), Next::Action(make_by(actor)));
        if interloper {
            world.spawn(EntityBuilder::new()).unwrap();
        }
        let result = perform(&mut world, &registry, &make_by(actor));
        let Ok(PerformOutcome::Committed(outcome)) = &result else {
            panic!("make commits");
        };
        let live = outcome.results()[0].as_entity().unwrap();
        assert_eq!(live == modeled, !interloper);
        driver.record(&result);

        let mark = action_by(actor, "mark", live);
        assert_eq!(next(&mut driver, &world), Next::Action(mark.clone()));
        let result = perform(&mut world, &registry, &mark);
        assert!(matches!(result, Ok(PerformOutcome::Committed(_))));
        driver.record(&result);
        assert_eq!(
            next(&mut driver, &world),
            Next::Complete(Progress::Achieved)
        );
    }
}

#[test]
fn a_result_that_resolves_to_an_excluded_action_replans() {
    let mut world = World::new();
    let actor = world.spawn(EntityBuilder::new()).unwrap();
    let old = world.spawn(EntityBuilder::new()).unwrap();
    let registry = result_registry(&world, Some(old), Some(old));
    let known = [old];
    let mut driver = Driver::new(actor, marked(), 2, u64::MAX);
    let beat = |driver: &mut Driver, world: &mut World, expected: GroundAction| {
        let next = driver.next(&registry, &Verdict::guest(), &Unit, &known, world);
        assert_eq!(next, Next::Action(expected.clone()));
        let result = perform(world, &registry, &expected);
        driver.record(&result);
        result
    };

    let refused = beat(&mut driver, &mut world, action_by(actor, "mark", old));
    assert!(matches!(refused, Ok(PerformOutcome::Refused(_))));
    let made = beat(&mut driver, &mut world, make_by(actor));
    assert!(matches!(made, Ok(PerformOutcome::Committed(_))));
    // `make` returned `old`, so its `mark` resolves to the excluded `mark(old)`.
    assert_eq!(
        driver.next(&registry, &Verdict::guest(), &Unit, &known, &world),
        Next::Action(make_by(actor))
    );
}

#[test]
fn a_commit_binds_its_results_unless_the_tuple_misfits() {
    let world = World::new();
    let registry = AffordanceRegistry::empty(&world).unwrap();
    let entity = Value::Entity(EntityId(7));
    for (values, fits) in [
        (vec![entity.clone()], true),
        (Vec::new(), false),
        (vec![Value::text("seven")], false),
        (vec![entity.clone(), entity], false),
    ] {
        let mut pursuit = Driver::new(EntityId(1), marked(), 0, u64::MAX);
        pursuit.pending = Some(Pending {
            step: StepId(2),
            action: make_by(EntityId(1)),
            results: vec![(made(), 0)],
        });
        pursuit
            .remaining
            .push(planned("finish", 3, PlanArgument::Known(EntityId(3))));
        pursuit.record(&Ok(PerformOutcome::Committed(ActionOutcome::new(
            values.clone(),
        ))));

        let bound = pursuit.bindings.get(StepId(2), &made());
        assert_eq!(bound, fits.then_some(EntityId(7)), "{values:?}");
        assert_eq!(pursuit.remaining.is_empty(), !fits, "{values:?}");
        if !fits {
            assert_eq!(
                pursuit.next(&registry, &Verdict::guest(), &Unit, &[], &world),
                Next::Complete(Progress::Failed)
            );
        }
    }
}

#[test]
fn dispatch_stops_on_an_unbound_reference_or_unknown_affordance() {
    let mut world = World::new();
    let actor = world.spawn(EntityBuilder::new()).unwrap();
    let registry = planning_only(&world, vec![mark(Gate::Open, Vec::new())]);
    let reference = PlanArgument::ResultRef {
        step: StepId(0),
        result: made(),
    };
    for (planned, error) in [
        (
            planned("mark", 1, reference),
            PlanError::MissingBinding {
                step: StepId(0),
                result: made(),
            },
        ),
        (
            planned("ghost", 0, PlanArgument::Known(actor)),
            PlanError::UnknownAffordance(AffordanceId::new("ghost").unwrap()),
        ),
    ] {
        let mut driver = Driver::new(actor, marked(), 1, u64::MAX);
        driver.remaining.push(planned);
        let mut next = || driver.next(&registry, &Verdict::guest(), &Unit, &[], &world);
        assert_eq!(next(), Next::Complete(Progress::PlanError(error)));
        assert_eq!(next(), Next::Complete(Progress::Failed));
    }
}

#[test]
fn a_replan_starts_with_an_empty_store() {
    let mut world = World::new();
    let actor = world.spawn(EntityBuilder::new()).unwrap();
    let target = world.spawn(EntityBuilder::new()).unwrap();
    let registry = planning_only(&world, vec![mark(Gate::Open, Vec::new())]);
    let mut driver = Driver::new(actor, marked(), 1, u64::MAX);
    driver.bindings.bind(StepId(0), made(), target);

    assert_eq!(
        driver.next(&registry, &Verdict::guest(), &Unit, &[target], &world),
        Next::Action(action_by(actor, "mark", target))
    );
    assert_eq!(driver.bindings.get(StepId(0), &made()), None);
}

#[test]
fn a_reference_reads_its_own_step_and_result_slot() {
    let mut world = World::new();
    let actor = world.spawn(EntityBuilder::new()).unwrap();
    let first = ParameterId::new("first").unwrap();
    let second = ParameterId::new("second").unwrap();
    let result = |id: &ParameterId, slot| {
        Parameter::new(
            id.clone(),
            id.as_str(),
            ValueSort::Entity,
            ParameterMode::Result,
            slot,
        )
        .unwrap()
    };
    let pair = schema(
        "pair",
        vec![result(&first, 0), result(&second, 1)],
        Vec::new(),
        vec![
            Effect::Create {
                result: first.clone(),
            },
            Effect::Create {
                result: second.clone(),
            },
        ],
        Gate::Open,
    );
    let registry = planning_only(&world, vec![pair, mark(Gate::Open, Vec::new())]);
    let mut driver = Driver::new(actor, marked(), 1, u64::MAX);
    driver.remaining = vec![
        PlannedAction {
            step: StepId(1),
            affordance: AffordanceId::new("pair").unwrap(),
            inputs: Box::new([]),
        },
        planned(
            "mark",
            2,
            PlanArgument::ResultRef {
                step: StepId(1),
                result: second,
            },
        ),
    ];
    let next = |driver: &mut Driver| driver.next(&registry, &Verdict::guest(), &Unit, &[], &world);

    let pair = GroundAction::new(AffordanceId::new("pair").unwrap(), actor, Vec::new());
    assert_eq!(next(&mut driver), Next::Action(pair));
    let (a, b) = (EntityId(10), EntityId(11));
    driver.record(&Ok(PerformOutcome::Committed(ActionOutcome::new(vec![
        Value::Entity(a),
        Value::Entity(b),
    ]))));
    assert_eq!(next(&mut driver), Next::Action(action_by(actor, "mark", b)));
}

#[test]
fn an_excluded_step_discards_the_rest_of_its_route() {
    let mut world = World::new();
    let actor = world.spawn(EntityBuilder::new()).unwrap();
    let old = world.spawn(EntityBuilder::new()).unwrap();
    let other = world.spawn(EntityBuilder::new()).unwrap();
    let registry = planning_only(&world, vec![mark(Gate::Open, Vec::new())]);
    let mut driver = Driver::new(actor, marked(), 1, u64::MAX);
    driver.excluded.push(action_by(actor, "mark", old));
    driver.remaining = vec![
        planned("mark", 0, PlanArgument::Known(old)),
        planned("mark", 1, PlanArgument::Known(other)),
    ];
    // With no known entities the replan finds no route.
    for _ in 0..2 {
        assert_eq!(
            driver.next(&registry, &Verdict::guest(), &Unit, &[], &world),
            Next::Complete(Progress::Abandoned)
        );
    }
}

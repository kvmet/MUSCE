use super::*;

fn made() -> ParameterId {
    ParameterId::new("made").unwrap()
}

/// `enter(room)` puts the actor in `room`. `make` creates `made` once the
/// actor is in a room: it returns `returns` when given, and a fresh entity
/// otherwise. `mark(target)` is Contested, takes no room, and refuses
/// `refused`.
fn result_registry(
    world: &World,
    returns: Option<EntityId>,
    refused: Option<EntityId>,
) -> AffordanceRegistry {
    let containment = musce_action::schema::RelationId::new(Containment::TARGET_TAG).unwrap();
    let locus = ComponentId::new(Locus::TAG).unwrap();
    let mut builder = AffordanceRegistryBuilder::new(StateRegistry::new());
    let enter = schema(
        "enter",
        vec![entity("room", ParameterMode::Input)],
        vec![Guard::new(
            Formula::all(vec![Condition::ComponentPresent {
                entity: Term::Input(ParameterId::new("room").unwrap()),
                component: locus.clone(),
                present: true,
            }]),
            "not a room",
        )],
        vec![Effect::SetRelation {
            source: Term::Actor,
            relation: containment.clone(),
            target: Term::Input(ParameterId::new("room").unwrap()),
        }],
        Gate::Open,
    );
    builder
        .register(enter, |ctx, action| {
            let room = action.inputs()[0].as_entity().unwrap();
            ctx.world.move_entity(ctx.actor(), room).unwrap();
            HandlerOutcome::committed(ActionResults::empty())
        })
        .unwrap();
    let make = schema(
        "make",
        vec![entity("made", ParameterMode::Result)],
        vec![Guard::new(
            Formula::new(
                vec![Local::new(LocalId::new("room").unwrap(), ValueSort::Entity)],
                vec![Condition::LocusOf {
                    entity: Term::Actor,
                    locus: OptionalEntity::Is(Term::Local(LocalId::new("room").unwrap())),
                }],
            ),
            "nowhere",
        )],
        vec![Effect::Create { result: made() }],
        Gate::Open,
    );
    builder
        .register(make, move |ctx, _| {
            let made = returns.unwrap_or_else(|| ctx.world.spawn(EntityBuilder::new()).unwrap());
            HandlerOutcome::committed(ActionResults::new(
                [(ParameterId::new("made").unwrap(), Value::Entity(made))].into(),
            ))
        })
        .unwrap();
    let contested = AffordanceSchema::guaranteed(
        AffordanceId::new("mark").unwrap(),
        "mark",
        vec![entity("target", ParameterMode::Input)],
        vec![Guard::new(
            Formula::all(vec![Condition::ComponentPresent {
                entity: Term::Input(ParameterId::new("target").unwrap()),
                component: locus.clone(),
                present: false,
            }]),
            "a room",
        )],
        vec![Effect::SetComponent {
            entity: Term::Actor,
            component: locus,
        }],
        Gate::Open,
        Resolution::Contested,
    );
    builder
        .register(contested, move |ctx, action| {
            if action.inputs()[0].as_entity() == refused {
                return HandlerOutcome::refused("refused");
            }
            ctx.world.insert(ctx.actor(), Locus).unwrap();
            HandlerOutcome::committed(ActionResults::empty())
        })
        .unwrap();
    builder.build(world).unwrap()
}

fn by(actor: EntityId, name: &str, inputs: Vec<Value>) -> Action {
    Action::new(AffordanceId::new(name).unwrap(), actor, inputs)
}

/// A world with a room and a free actor.
fn room_world() -> (World, EntityId, EntityId) {
    let mut world = World::new();
    let room = world
        .spawn({
            let mut builder = EntityBuilder::new();
            builder.add(Locus);
            builder
        })
        .unwrap();
    let actor = world.spawn(EntityBuilder::new()).unwrap();
    (world, room, actor)
}

/// Ask for the next turn, check it is `expected`, perform it, and record it.
fn turn(
    driver: &mut Driver,
    registry: &AffordanceRegistry,
    world: &mut World,
    known: &[EntityId],
    expected: &Action,
) -> Result<PerformOutcome, PerformError> {
    let next = driver.next(
        registry,
        &Verdict::guest(),
        &Unit,
        &Knowledge::here(known.to_vec()),
        world,
    );
    assert_eq!(next, Next::Action(expected.clone()));
    let result = perform(world, registry, expected);
    driver.record(registry, world, &result);
    result
}

#[test]
fn a_later_step_takes_the_live_created_result() {
    for interloper in [false, true] {
        let (mut world, room, actor) = room_world();
        let registry = result_registry(&world, None, None);
        let planned = EntityId(world.next_id());
        let known = [room];
        let mut driver = Driver::new(actor, marked(), 3, u64::MAX);

        let enter = by(actor, "enter", vec![Value::Entity(room)]);
        turn(&mut driver, &registry, &mut world, &known, &enter).unwrap();
        if interloper {
            world.spawn(EntityBuilder::new()).unwrap();
        }
        let commit = turn(
            &mut driver,
            &registry,
            &mut world,
            &known,
            &by(actor, "make", Vec::new()),
        );
        let Ok(PerformOutcome::Committed(outcome)) = commit else {
            panic!("make commits");
        };
        let live = outcome.bindings()[&made()].as_entity().unwrap();
        assert_eq!(live == planned, !interloper);
        let mark = action_by(actor, "mark", live);
        turn(&mut driver, &registry, &mut world, &known, &mark).unwrap();
        assert_eq!(
            driver.next(
                &registry,
                &Verdict::guest(),
                &Unit,
                &Knowledge::here(known.to_vec()),
                &world
            ),
            Next::Complete(Progress::Achieved)
        );
    }
}

#[test]
fn a_created_result_that_is_not_fresh_is_a_mismatch() {
    let (mut world, room, actor) = room_world();
    let old = world.spawn(EntityBuilder::new()).unwrap();
    let registry = result_registry(&world, Some(old), Some(old));
    world.move_entity(actor, room).unwrap();
    let known = [room, old];
    let mut driver = Driver::new(actor, marked(), 2, u64::MAX);

    let refused = turn(
        &mut driver,
        &registry,
        &mut world,
        &known,
        &action_by(actor, "mark", old),
    );
    assert!(matches!(refused, Ok(PerformOutcome::Refused(_))));
    let commit = turn(
        &mut driver,
        &registry,
        &mut world,
        &known,
        &by(actor, "make", Vec::new()),
    );
    assert!(matches!(commit, Ok(PerformOutcome::Committed(_))));
    assert_eq!(
        driver.next(
            &registry,
            &Verdict::guest(),
            &Unit,
            &Knowledge::here(known.to_vec()),
            &world
        ),
        Next::Complete(Progress::Mismatch(StepId(0)))
    );
    assert_eq!(
        driver.next(
            &registry,
            &Verdict::guest(),
            &Unit,
            &Knowledge::here(known.to_vec()),
            &world
        ),
        Next::Complete(Progress::Failed)
    );
}

#[test]
fn a_result_that_resolves_to_an_excluded_action_replans() {
    let (mut world, room, actor) = room_world();
    let old = world.spawn(EntityBuilder::new()).unwrap();
    world.move_entity(actor, room).unwrap();
    let registry = result_registry(&world, None, None);
    let mut driver = Driver::new(actor, marked(), 2, u64::MAX);
    driver.bindings.bind(StepId(0), made(), old);
    driver.excluded.push(action_by(actor, "mark", old));
    driver.remaining.push(planned(
        "mark",
        1,
        PlanArgument::ResultRef {
            step: StepId(0),
            result: made(),
        },
    ));
    assert_eq!(
        driver.turn(&registry, &Verdict::guest(), &[room, old], &world),
        Some(Next::Excluded(StepId(1)))
    );
    assert_eq!(
        driver.next(
            &registry,
            &Verdict::guest(),
            &Unit,
            &Knowledge::here([room, old].to_vec()),
            &world
        ),
        Next::Action(by(actor, "make", Vec::new()))
    );
}

#[test]
fn a_commit_binds_only_its_modeled_result_tuple() {
    let world = World::new();
    let registry = AffordanceRegistry::empty(&world).unwrap();
    let modeled = ActionResults::new([(made(), EntityId(7).into())].into());
    for (values, supported) in [
        (modeled.clone(), true),
        (
            ActionResults::new([(made(), EntityId(8).into())].into()),
            false,
        ),
        (ActionResults::empty(), false),
        (
            ActionResults::new([(made(), Value::text("seven"))].into()),
            false,
        ),
        (
            ActionResults::new([(ParameterId::new("other").unwrap(), EntityId(7).into())].into()),
            false,
        ),
    ] {
        let mut pursuit = Driver::new(EntityId(1), marked(), 0, u64::MAX);
        let mut turn = pending(&world, by(EntityId(1), "make", Vec::new()), modeled.clone());
        turn.step = StepId(2);
        pursuit.pending = Some(turn);
        pursuit
            .remaining
            .push(planned("finish", 3, PlanArgument::Known(EntityId(3))));
        pursuit.record(
            &registry,
            &world,
            &Ok(PerformOutcome::Committed(values.clone())),
        );

        let bound = pursuit.bindings.get(StepId(2), &made());
        assert_eq!(bound, supported.then_some(EntityId(7)), "{values:?}");
        assert_eq!(pursuit.remaining.is_empty(), !supported, "{values:?}");
        if !supported {
            assert_eq!(
                pursuit.next(
                    &registry,
                    &Verdict::guest(),
                    &Unit,
                    &Knowledge::here([].to_vec()),
                    &world
                ),
                Next::Complete(Progress::Mismatch(StepId(2)))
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
        let mut next = || {
            driver.next(
                &registry,
                &Verdict::guest(),
                &Unit,
                &Knowledge::here([].to_vec()),
                &world,
            )
        };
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
        driver.next(
            &registry,
            &Verdict::guest(),
            &Unit,
            &Knowledge::here([target].to_vec()),
            &world
        ),
        Next::Action(action_by(actor, "mark", target))
    );
    assert_eq!(driver.bindings.get(StepId(0), &made()), None);
}

#[test]
fn a_reference_reads_its_own_step_and_result_role() {
    let mut world = World::new();
    let actor = world.spawn(EntityBuilder::new()).unwrap();
    let first = ParameterId::new("first").unwrap();
    let second = ParameterId::new("second").unwrap();
    let result = |id: &ParameterId| {
        Parameter::new(id.clone(), id.as_str(), ValueSort::Entity, None).unwrap()
    };
    let pair = schema(
        "pair",
        vec![result(&first), result(&second)],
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
                result: second.clone(),
            },
        ),
    ];
    let pair = Action::new(AffordanceId::new("pair").unwrap(), actor, Vec::new());
    assert_eq!(
        driver.next(
            &registry,
            &Verdict::guest(),
            &Unit,
            &Knowledge::here([].to_vec()),
            &world
        ),
        Next::Action(pair)
    );
    let a = world.spawn(EntityBuilder::new()).unwrap();
    let b = world.spawn(EntityBuilder::new()).unwrap();
    driver.record(
        &registry,
        &world,
        &Ok(PerformOutcome::Committed(ActionResults::new(
            [(second, b.into()), (first, a.into())].into(),
        ))),
    );
    assert_eq!(
        driver.next(
            &registry,
            &Verdict::guest(),
            &Unit,
            &Knowledge::here([].to_vec()),
            &world
        ),
        Next::Action(action_by(actor, "mark", b))
    );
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
    assert_eq!(
        driver.turn(&registry, &Verdict::guest(), &[], &world),
        Some(Next::Excluded(StepId(0)))
    );
    // With no known entities the replan finds no route.
    for _ in 0..2 {
        assert_eq!(
            driver.next(
                &registry,
                &Verdict::guest(),
                &Unit,
                &Knowledge::here([].to_vec()),
                &world
            ),
            Next::Complete(Progress::Abandoned)
        );
    }
}

use super::*;
use musce_core::RelTarget;

/// How the `mark` handler commits.
#[derive(Clone, Copy, Debug)]
enum Handler {
    Faithful,
    AlsoSpawns,
    SkipsItsEffect,
}

fn marking(world: &World, handler: Handler) -> AffordanceRegistry {
    let mut builder = AffordanceRegistryBuilder::new(StateRegistry::new());
    builder
        .register(mark(Gate::Open, Vec::new()), move |ctx, _| {
            match handler {
                Handler::Faithful => ctx.world.insert(ctx.actor(), Locus).unwrap(),
                Handler::AlsoSpawns => {
                    ctx.world.insert(ctx.actor(), Locus).unwrap();
                    ctx.world.spawn(EntityBuilder::new()).unwrap();
                }
                Handler::SkipsItsEffect => {}
            }
            HandlerOutcome::committed(ActionResults::empty())
        })
        .unwrap();
    builder.build(world).unwrap()
}

fn some_locus() -> Formula {
    let place = LocalId::new("place").unwrap();
    Formula::new(
        vec![Local::new(place.clone(), ValueSort::Entity)],
        vec![Condition::ComponentPresent {
            entity: Term::Local(place),
            component: ComponentId::new(Locus::TAG).unwrap(),
            present: true,
        }],
    )
}

#[test]
fn a_live_witness_can_replace_the_planned_guard_witness() {
    let mut world = World::new();
    let [actor, known, unseen] = [(); 3].map(|_| world.spawn(EntityBuilder::new()).unwrap());
    world.insert(known, Locus).unwrap();
    let mut builder = AffordanceRegistryBuilder::new(StateRegistry::new());
    let guarded = mark(Gate::Open, vec![Guard::new(some_locus(), "no place")]);
    builder
        .register(guarded, |ctx, _| {
            ctx.world.insert(ctx.actor(), Locus).unwrap();
            HandlerOutcome::committed(ActionResults::empty())
        })
        .unwrap();
    let registry = builder.build(&world).unwrap();
    let mut driver = Driver::new(actor, marked(), 1, u64::MAX);
    let knowledge = Knowledge::here(vec![known]);
    assert_eq!(
        driver.plan(
            &registry,
            &Verdict::guest(),
            &Unit,
            &knowledge,
            &world,
            &mut Meter::new(u64::MAX)
        ),
        None
    );

    world.remove::<Locus>(known).unwrap();
    world.insert(unseen, Locus).unwrap();
    let Some(Next::Action(action)) =
        driver.turn(&registry, &Verdict::guest(), &knowledge.here, &world)
    else {
        panic!("expected the planned action");
    };
    let result = perform(&mut world, &registry, &action);
    assert!(matches!(result, Ok(PerformOutcome::Committed(_))));
    driver.record(&registry, &world, &result);
    assert_eq!(
        driver.turn(&registry, &Verdict::guest(), &knowledge.here, &world),
        Some(Next::Complete(Progress::Achieved))
    );
}

#[test]
fn a_goal_witness_must_be_perceived_on_the_turn_that_finishes() {
    let mut world = World::new();
    let actor = world.spawn(EntityBuilder::new()).unwrap();
    let room = world.spawn(EntityBuilder::new()).unwrap();
    world.insert(room, Locus).unwrap();
    let registry = marking(&world, Handler::Faithful);
    let mut driver = Driver::new(actor, some_locus(), 1, u64::MAX);
    assert_eq!(driver.turn(&registry, &Verdict::guest(), &[], &world), None);
    assert_eq!(
        driver.turn(&registry, &Verdict::guest(), &[room], &world),
        Some(Next::Complete(Progress::Achieved))
    );
}

#[test]
fn a_commit_outside_the_declared_effects_is_a_mismatch() {
    for (handler, after) in [
        (Handler::Faithful, Progress::Achieved),
        (Handler::AlsoSpawns, Progress::Mismatch(StepId(0))),
        (Handler::SkipsItsEffect, Progress::Mismatch(StepId(0))),
    ] {
        let mut world = World::new();
        let actor = world.spawn(EntityBuilder::new()).unwrap();
        let target = world.spawn(EntityBuilder::new()).unwrap();
        let registry = marking(&world, handler);
        let mut driver = Driver::new(actor, marked(), 1, u64::MAX);
        let mark = action_by(actor, "mark", target);
        assert_eq!(
            driver.next(
                &registry,
                &Verdict::guest(),
                &Unit,
                &Knowledge::here([target].to_vec()),
                &world
            ),
            Next::Action(mark.clone())
        );
        let result = perform(&mut world, &registry, &mark);
        assert!(matches!(result, Ok(PerformOutcome::Committed(_))));
        driver.record(&registry, &world, &result);
        assert_eq!(
            driver.next(
                &registry,
                &Verdict::guest(),
                &Unit,
                &Knowledge::here([target].to_vec()),
                &world
            ),
            Next::Complete(after),
            "{handler:?}"
        );
    }
}

/// `stow(item)` puts `item` in some container, unpinned: one successor per
/// live container the move does not make cyclic. The handler puts it in
/// `into`.
fn stowing(world: &World, into: EntityId) -> AffordanceRegistry {
    let mut state = StateRegistry::new();
    let held = state
        .register_component::<RelTarget<Containment>>()
        .unwrap();
    let mut builder = AffordanceRegistryBuilder::new(state);
    let stow = schema(
        "stow",
        vec![entity("item", ParameterMode::Input)],
        Vec::new(),
        vec![Effect::SetComponent {
            entity: Term::Input(ParameterId::new("item").unwrap()),
            component: held,
        }],
        Gate::Open,
    );
    builder
        .register(stow, move |ctx, action| {
            let item = action.inputs()[0].as_entity().unwrap();
            ctx.world.move_entity(item, into).unwrap();
            HandlerOutcome::committed(ActionResults::empty())
        })
        .unwrap();
    builder.build(world).unwrap()
}

#[test]
fn a_commit_matching_any_modeled_successor_is_supported() {
    for choice in 0..2 {
        let mut world = World::new();
        let actor = world.spawn(EntityBuilder::new()).unwrap();
        let item = world.spawn(EntityBuilder::new()).unwrap();
        let boxes = [
            world.spawn(EntityBuilder::new()).unwrap(),
            world.spawn(EntityBuilder::new()).unwrap(),
        ];
        let registry = stowing(&world, boxes[choice]);
        let mut driver = Driver::new(actor, marked(), 1, u64::MAX);
        driver
            .remaining
            .push(planned("stow", 0, PlanArgument::Known(item)));
        let stow = action_by(actor, "stow", item);
        assert_eq!(
            driver.next(
                &registry,
                &Verdict::guest(),
                &Unit,
                &Knowledge::here([].to_vec()),
                &world
            ),
            Next::Action(stow.clone())
        );
        assert!(driver.pending.as_ref().unwrap().successors.len() > 1);
        let result = perform(&mut world, &registry, &stow);
        driver.record(&registry, &world, &result);
        assert!(!driver.failed, "into box {choice}");
    }
}

/// `put(item, into)` sets `item`'s container to `into`.
fn putting(world: &World) -> AffordanceRegistry {
    let containment = musce_action::schema::RelationId::new(Containment::TARGET_TAG).unwrap();
    let input = |name: &str, slot| {
        Parameter::new(
            ParameterId::new(name).unwrap(),
            name,
            ValueSort::Entity,
            ParameterMode::Input,
            slot,
        )
        .unwrap()
    };
    let put = schema(
        "put",
        vec![input("item", 0), input("into", 1)],
        Vec::new(),
        vec![Effect::SetRelation {
            source: Term::Input(ParameterId::new("item").unwrap()),
            relation: containment,
            target: Term::Input(ParameterId::new("into").unwrap()),
        }],
        Gate::Open,
    );
    planning_only(world, vec![put])
}

#[test]
fn a_dead_input_blocks_a_step_even_when_it_has_no_successor() {
    let mut world = World::new();
    let actor = world.spawn(EntityBuilder::new()).unwrap();
    let item = world.spawn(EntityBuilder::new()).unwrap();
    let into = world.spawn(EntityBuilder::new()).unwrap();
    let registry = putting(&world);
    let mut driver = Driver::new(actor, marked(), 1, u64::MAX);
    driver.remaining.push(PlannedAction {
        step: StepId(0),
        affordance: AffordanceId::new("put").unwrap(),
        inputs: Box::new([PlanArgument::Known(item), PlanArgument::Known(into)]),
    });
    world.despawn(into);
    assert_eq!(
        driver.turn(&registry, &Verdict::guest(), &[], &world),
        Some(Next::Blocked(Refusal::DeadInput {
            slot: 1,
            entity: into
        }))
    );
    assert!(driver.pending.is_none());
    assert!(driver.remaining.is_empty());
}

#[test]
fn a_step_with_no_successor_at_dispatch_replans() {
    for drift in [false, true] {
        let mut world = World::new();
        let actor = world.spawn(EntityBuilder::new()).unwrap();
        let item = world.spawn(EntityBuilder::new()).unwrap();
        let into = world.spawn(EntityBuilder::new()).unwrap();
        let registry = putting(&world);
        if drift {
            world.move_entity(into, item).unwrap();
        }
        let mut driver = Driver::new(actor, marked(), 1, u64::MAX);
        driver.remaining.push(PlannedAction {
            step: StepId(0),
            affordance: AffordanceId::new("put").unwrap(),
            inputs: Box::new([PlanArgument::Known(item), PlanArgument::Known(into)]),
        });
        let put = Action::new(
            AffordanceId::new("put").unwrap(),
            actor,
            vec![Value::Entity(item), Value::Entity(into)],
        );
        let expected = if drift {
            Next::Stale(StepId(0))
        } else {
            Next::Action(put)
        };
        assert_eq!(
            driver.next(
                &registry,
                &Verdict::guest(),
                &Unit,
                &Knowledge::here([].to_vec()),
                &world
            ),
            expected,
            "drift {drift}"
        );
    }
}

/// Another commit between two turns moves a tool the route never touches.
/// Each step is checked against the world at its own dispatch, so the pursuit
/// still succeeds (D5.3's rebased witness).
#[test]
fn a_commit_between_turns_leaves_the_route_supported() {
    let mut fixture = execution_fixture(true, false);
    let known = [fixture.item, fixture.bad, fixture.good];
    let mut driver = Driver::new(fixture.actor, fixture.goal.clone(), 2, u64::MAX);
    let mut performed = Vec::new();
    for turn in 0.. {
        if turn == 1 {
            fixture
                .world
                .move_entity(fixture.bad, fixture.good)
                .unwrap();
        }
        match driver.next(
            &fixture.registry,
            &Verdict::guest(),
            &Unit,
            &Knowledge::here(known.to_vec()),
            &fixture.world,
        ) {
            Next::Action(action) => {
                let result = perform(&mut fixture.world, &fixture.registry, &action);
                assert!(matches!(result, Ok(PerformOutcome::Committed(_))));
                driver.record(&fixture.registry, &fixture.world, &result);
                performed.push(action.affordance().as_str().to_owned());
            }
            other @ (Next::Blocked(_) | Next::Stale(_) | Next::Excluded(_)) => {
                panic!("unexpected {other:?}")
            }
            Next::Complete(progress) => {
                assert_eq!(progress, Progress::Achieved);
                break;
            }
        }
    }
    assert_eq!(performed, ["take", "finish"]);
}

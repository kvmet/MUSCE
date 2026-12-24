use super::*;
use musce_action::schema::{
    ActionResults, AffordanceId, AffordanceSchema, ComponentId, Condition, Effect, Guard, Local,
    LocalId, OptionalEntity, Parameter, ParameterId, ParameterMode, Resolution, Term, Value,
    ValueSort,
};
use musce_action::state::StateRegistry;
use musce_action::{
    AffordanceRegistryBuilder, Gate, HandlerOutcome, Refusal, StagedEvent, SystemCtx, Verdict,
};
use musce_core::EntityBuilder;
use musce_core::{Containment, Description, Locus, NamedComponent, Relation};
use std::time::SystemTime;

use crate::plan::Unit;
use musce_action::CapRegistry;

fn action(name: &str, input: EntityId) -> Action {
    Action::new(
        AffordanceId::new(name).unwrap(),
        EntityId(1),
        vec![Value::Entity(input)],
    )
}

/// A turn dispatched at `world` whose one modeled successor writes nothing
/// and returns `results`.
fn pending(world: &World, action: Action, results: Vec<Value>) -> Pending {
    let state = StateRegistry::new();
    Pending {
        step: StepId(0),
        action,
        results: Vec::new(),
        baseline: state.baseline(world),
        successors: vec![(
            ActionResults::new(results),
            Node::new(world).expected(&state).unwrap(),
        )],
    }
}

fn planned(name: &str, step: usize, input: PlanArgument) -> PlannedAction {
    PlannedAction {
        step: StepId(step),
        affordance: AffordanceId::new(name).unwrap(),
        inputs: Box::new([input]),
    }
}

#[test]
fn a_handler_refusal_excludes_the_exact_pending_action_and_discards_the_stale_tail() {
    let world = World::new();
    let registry = AffordanceRegistry::empty(&world).unwrap();
    let refused = action("try", EntityId(2));
    let mut pursuit = Driver::new(EntityId(1), Formula::default(), 0, u64::MAX);
    pursuit.pending = Some(pending(&world, refused.clone(), Vec::new()));
    pursuit
        .remaining
        .push(planned("finish", 1, PlanArgument::Known(EntityId(3))));

    pursuit.record(
        &registry,
        &world,
        &Ok(PerformOutcome::Refused(Refusal::Resolution {
            reason: "declined".into(),
        })),
    );

    assert_eq!(pursuit.excluded, vec![refused]);
    assert!(pursuit.remaining.is_empty());
    assert!(pursuit.pending.is_none());
}

#[test]
fn a_refusal_the_planner_can_read_replans_without_excluding() {
    let world = World::new();
    let registry = AffordanceRegistry::empty(&world).unwrap();
    let refusals = [
        Refusal::DeadActor(EntityId(1)),
        Refusal::DeadInput {
            slot: 0,
            entity: EntityId(2),
        },
        Refusal::Gate,
        Refusal::Guard {
            index: 0,
            reason: "not here".into(),
        },
    ];
    for refusal in refusals {
        let mut pursuit = Driver::new(EntityId(1), Formula::default(), 0, u64::MAX);
        pursuit.pending = Some(pending(&world, action("try", EntityId(2)), Vec::new()));
        pursuit
            .remaining
            .push(planned("finish", 1, PlanArgument::Known(EntityId(3))));

        pursuit.record(&registry, &world, &Ok(PerformOutcome::Refused(refusal)));

        assert!(pursuit.excluded.is_empty());
        assert!(pursuit.remaining.is_empty());
    }
}

#[test]
fn a_commit_preserves_the_remaining_route() {
    let world = World::new();
    let registry = AffordanceRegistry::empty(&world).unwrap();
    let next = planned("finish", 1, PlanArgument::Known(EntityId(3)));
    let mut pursuit = Driver::new(EntityId(1), Formula::default(), 0, u64::MAX);
    pursuit.pending = Some(pending(&world, action("start", EntityId(2)), Vec::new()));
    pursuit.remaining.push(next.clone());

    pursuit.record(
        &registry,
        &world,
        &Ok(PerformOutcome::Committed(ActionResults::empty())),
    );

    assert!(pursuit.excluded.is_empty());
    assert_eq!(pursuit.remaining, vec![next]);
}

#[test]
fn an_error_stops_the_pursuit_without_excluding_the_action() {
    let world = World::new();
    let registry = AffordanceRegistry::empty(&world).unwrap();
    let failing = action("try", EntityId(2));
    let mut pursuit = Driver::new(EntityId(1), Formula::default(), 0, u64::MAX);
    pursuit.pending = Some(pending(&world, failing.clone(), Vec::new()));
    pursuit
        .remaining
        .push(planned("finish", 1, PlanArgument::Known(EntityId(3))));

    pursuit.record(
        &registry,
        &world,
        &Err(PerformError::DeterministicRefusal {
            affordance: failing.affordance().clone(),
            reason: "late refusal".into(),
        }),
    );

    assert!(pursuit.excluded.is_empty());
    assert!(pursuit.remaining.is_empty());
    assert_eq!(
        pursuit.next(
            &registry,
            &Verdict::guest(),
            &Unit,
            &Knowledge::here([].to_vec()),
            &world
        ),
        Next::Complete(Progress::Failed)
    );
}

pub(crate) struct ExecutionFixture {
    pub(crate) world: World,
    pub(crate) registry: AffordanceRegistry,
    pub(crate) actor: EntityId,
    pub(crate) item: EntityId,
    pub(crate) bad: EntityId,
    pub(crate) good: EntityId,
    pub(crate) goal: Formula,
}

pub(crate) fn execution_fixture(with_take: bool, refuse_bad: bool) -> ExecutionFixture {
    gated_fixture(with_take, refuse_bad, Gate::Open)
}

/// [`execution_fixture`] with `finish` behind `finish_gate`.
pub(crate) fn gated_fixture(
    with_take: bool,
    refuse_bad: bool,
    finish_gate: Gate,
) -> ExecutionFixture {
    let mut world = World::new();
    let actor = world.spawn(EntityBuilder::new()).unwrap();
    let item = world.spawn(EntityBuilder::new()).unwrap();
    let bad = world
        .spawn({
            let mut builder = EntityBuilder::new();
            builder.add(Description("bad tool".into()));
            builder
        })
        .unwrap();
    let good = world
        .spawn({
            let mut builder = EntityBuilder::new();
            builder.add(Description("good tool".into()));
            builder
        })
        .unwrap();
    if !with_take {
        world.move_entity(item, actor).unwrap();
    }

    let containment = musce_action::schema::RelationId::new(Containment::TARGET_TAG).unwrap();
    let marker = ComponentId::new(Locus::TAG).unwrap();
    let tool_marker = ComponentId::new(Description::TAG).unwrap();
    let item_parameter = ParameterId::new("item").unwrap();
    let tool_parameter = ParameterId::new("tool").unwrap();
    let mut state = StateRegistry::new();
    state.register_relation::<Containment>().unwrap();
    state.register_component::<Locus>().unwrap();
    state.register_component::<Description>().unwrap();
    let mut builder = AffordanceRegistryBuilder::new(state);

    if with_take {
        let take = AffordanceSchema::new(
            AffordanceId::new("take").unwrap(),
            "take",
            vec![
                Parameter::new(
                    item_parameter.clone(),
                    "item",
                    ValueSort::Entity,
                    ParameterMode::Input,
                    0,
                )
                .unwrap(),
            ],
            Vec::new(),
            vec![Effect::SetRelation {
                source: Term::Input(item_parameter),
                relation: containment.clone(),
                target: Term::Actor,
            }],
            Gate::Open,
            Resolution::Deterministic,
        );
        builder
            .register(take, |ctx, action| {
                let item = action.inputs()[0]
                    .as_entity()
                    .expect("the performer validates the entity input");
                ctx.world.move_entity(item, ctx.actor()).unwrap();
                HandlerOutcome::committed(ActionResults::empty())
            })
            .unwrap();
    }

    let finish = AffordanceSchema::new(
        AffordanceId::new("finish").unwrap(),
        "finish",
        vec![
            Parameter::new(
                tool_parameter.clone(),
                "tool",
                ValueSort::Entity,
                ParameterMode::Input,
                0,
            )
            .unwrap(),
        ],
        vec![
            Guard::new(
                Formula::all(vec![Condition::RelationTarget {
                    source: Term::Constant(Value::Entity(item)),
                    relation: containment,
                    target: OptionalEntity::Is(Term::Actor),
                }]),
                "item is not held",
            ),
            Guard::new(
                Formula::all(vec![Condition::ComponentPresent {
                    entity: Term::Input(tool_parameter),
                    component: tool_marker,
                    present: true,
                }]),
                "not a tool",
            ),
        ],
        vec![Effect::SetComponent {
            entity: Term::Actor,
            component: marker.clone(),
        }],
        finish_gate,
        Resolution::Contested,
    );
    builder
        .register(finish, move |ctx, action| {
            let tool = action.inputs()[0]
                .as_entity()
                .expect("the performer validates the entity input");
            if refuse_bad && tool == bad {
                return HandlerOutcome::refused("bad tool refused");
            }
            ctx.world.insert(ctx.actor(), Locus).unwrap();
            HandlerOutcome::committed(ActionResults::empty())
        })
        .unwrap();
    let registry = builder.build(&world).unwrap();
    let goal = Formula::all(vec![Condition::ComponentPresent {
        entity: Term::Actor,
        component: marker,
        present: true,
    }]);
    ExecutionFixture {
        world,
        registry,
        actor,
        item,
        bad,
        good,
        goal,
    }
}

fn perform(
    world: &mut World,
    registry: &AffordanceRegistry,
    action: &Action,
) -> Result<PerformOutcome, PerformError> {
    let mut out: Vec<StagedEvent> = Vec::new();
    let mut ctx = SystemCtx::new(world, registry, 0, SystemTime::UNIX_EPOCH, &[], &mut out);
    ctx.perform(&Verdict::guest(), action)
}

#[test]
fn real_refusal_replans_from_committed_partial_progress() {
    let mut fixture = execution_fixture(true, true);
    let known = [fixture.item, fixture.bad, fixture.good];
    let mut driver = Driver::new(fixture.actor, fixture.goal.clone(), 2, u64::MAX);

    let Next::Action(take) = driver.next(
        &fixture.registry,
        &Verdict::guest(),
        &Unit,
        &Knowledge::here(known.to_vec()),
        &fixture.world,
    ) else {
        panic!("expected take");
    };
    assert_eq!(take.affordance().as_str(), "take");
    let result = perform(&mut fixture.world, &fixture.registry, &take);
    assert!(matches!(result, Ok(PerformOutcome::Committed(_))));
    driver.record(&fixture.registry, &fixture.world, &result);

    let Next::Action(refused) = driver.next(
        &fixture.registry,
        &Verdict::guest(),
        &Unit,
        &Knowledge::here(known.to_vec()),
        &fixture.world,
    ) else {
        panic!("expected contested finish");
    };
    assert_eq!(refused.inputs(), [Value::Entity(fixture.bad)]);
    let result = perform(&mut fixture.world, &fixture.registry, &refused);
    assert!(matches!(result, Ok(PerformOutcome::Refused(_))));
    driver.record(&fixture.registry, &fixture.world, &result);

    let Next::Action(replacement) = driver.next(
        &fixture.registry,
        &Verdict::guest(),
        &Unit,
        &Knowledge::here(known.to_vec()),
        &fixture.world,
    ) else {
        panic!("expected alternate finish");
    };
    assert_eq!(replacement.affordance().as_str(), "finish");
    assert_eq!(replacement.inputs(), [Value::Entity(fixture.good)]);
    assert_eq!(
        fixture.world.container_of(fixture.item),
        Some(fixture.actor)
    );
    let result = perform(&mut fixture.world, &fixture.registry, &replacement);
    assert!(matches!(result, Ok(PerformOutcome::Committed(_))));
    driver.record(&fixture.registry, &fixture.world, &result);
    assert_eq!(
        driver.next(
            &fixture.registry,
            &Verdict::guest(),
            &Unit,
            &Knowledge::here(known.to_vec()),
            &fixture.world
        ),
        Next::Complete(Progress::Achieved)
    );
}

#[test]
fn a_stale_action_is_refused_then_replanned_to_a_live_entity() {
    let mut fixture = execution_fixture(false, false);
    let known = [fixture.item, fixture.bad, fixture.good];
    let mut driver = Driver::new(fixture.actor, fixture.goal.clone(), 2, u64::MAX);

    let Next::Action(stale) = driver.next(
        &fixture.registry,
        &Verdict::guest(),
        &Unit,
        &Knowledge::here(known.to_vec()),
        &fixture.world,
    ) else {
        panic!("expected first finish");
    };
    assert_eq!(stale.inputs(), [Value::Entity(fixture.bad)]);
    fixture.world.despawn(fixture.bad);
    let result = perform(&mut fixture.world, &fixture.registry, &stale);
    assert!(matches!(
        result,
        Ok(PerformOutcome::Refused(Refusal::DeadInput { slot: 0, entity })) if entity == fixture.bad
    ));
    driver.record(&fixture.registry, &fixture.world, &result);

    let Next::Action(replacement) = driver.next(
        &fixture.registry,
        &Verdict::guest(),
        &Unit,
        &Knowledge::here(known.to_vec()),
        &fixture.world,
    ) else {
        panic!("expected live replacement");
    };
    assert_eq!(replacement.inputs(), [Value::Entity(fixture.good)]);
    let result = perform(&mut fixture.world, &fixture.registry, &replacement);
    assert!(matches!(result, Ok(PerformOutcome::Committed(_))));
    driver.record(&fixture.registry, &fixture.world, &result);
    assert_eq!(
        driver.next(
            &fixture.registry,
            &Verdict::guest(),
            &Unit,
            &Knowledge::here(known.to_vec()),
            &fixture.world
        ),
        Next::Complete(Progress::Achieved)
    );
}

#[test]
fn a_guard_refused_action_commits_once_its_cause_is_fixed() {
    let mut fixture = execution_fixture(false, false);
    let known = [fixture.item, fixture.bad, fixture.good];
    let mut driver = Driver::new(fixture.actor, fixture.goal.clone(), 2, u64::MAX);
    let next = |driver: &mut Driver, world: &World| {
        let Next::Action(action) = driver.next(
            &fixture.registry,
            &Verdict::guest(),
            &Unit,
            &Knowledge::here(known.to_vec()),
            world,
        ) else {
            panic!("expected finish");
        };
        action
    };

    let first = next(&mut driver, &fixture.world);
    assert_eq!(first.inputs(), [Value::Entity(fixture.bad)]);
    fixture
        .world
        .move_entity(fixture.item, fixture.good)
        .unwrap();
    let result = perform(&mut fixture.world, &fixture.registry, &first);
    assert!(matches!(
        result,
        Ok(PerformOutcome::Refused(Refusal::Guard { index: 0, .. }))
    ));
    driver.record(&fixture.registry, &fixture.world, &result);

    fixture
        .world
        .move_entity(fixture.item, fixture.actor)
        .unwrap();
    let retried = next(&mut driver, &fixture.world);
    assert_eq!(retried, first);
    let result = perform(&mut fixture.world, &fixture.registry, &retried);
    assert!(matches!(result, Ok(PerformOutcome::Committed(_))));
}

#[test]
fn dispatch_checks_the_live_gate_and_guard_before_exclusion() {
    let cap = CapRegistry::new().register("build");
    let fx = gated_fixture(true, false, Gate::Cap(cap));
    let mut driver = Driver::new(fx.actor, fx.goal, 1, u64::MAX);
    driver.excluded.push(action_by(fx.actor, "finish", fx.good));
    let mut turn = |verdict: &Verdict| {
        driver
            .remaining
            .push(planned("finish", 1, PlanArgument::Known(fx.good)));
        driver.turn(&fx.registry, verdict, &[], &fx.world)
    };
    assert_eq!(turn(&Verdict::guest()), Some(Next::Blocked(Refusal::Gate)));
    let granted = Verdict::new([cap].into_iter().collect(), false);
    assert!(matches!(
        turn(&granted),
        Some(Next::Blocked(Refusal::Guard { index: 0, .. }))
    ));
    assert!(driver.pending.is_none());
}

#[test]
fn a_belief_the_app_never_corrects_ends_at_the_replan_cap() {
    let mut fixture = execution_fixture(false, false);
    fixture
        .world
        .move_entity(fixture.item, fixture.good)
        .unwrap();
    let containment = musce_action::schema::RelationId::new(Containment::TARGET_TAG).unwrap();
    let knowledge = Knowledge {
        here: Vec::new(),
        rungs: vec![crate::plan::Rung {
            known: vec![fixture.item, fixture.bad, fixture.good],
            beliefs: vec![(
                musce_action::state::Slot::Relation(fixture.item, containment),
                musce_action::state::Reading::Target(Some(fixture.actor)),
            )],
        }],
    };
    let mut driver = Driver::new(fixture.actor, fixture.goal.clone(), 2, u64::MAX);
    let mut refused = 0;
    let progress = loop {
        match driver.next(
            &fixture.registry,
            &Verdict::guest(),
            &Unit,
            &knowledge,
            &fixture.world,
        ) {
            Next::Blocked(Refusal::Guard { index: 0, .. }) => refused += 1,
            Next::Complete(progress) => break progress,
            other => panic!("unexpected {other:?}"),
        }
    };
    assert_eq!(progress, Progress::ReplanLimit);
    assert_eq!(refused, MAX_REPLANS);
}

/// A registry of `schemas`, each Deterministic, whose
/// handlers never run.
fn planning_only(world: &World, schemas: Vec<AffordanceSchema>) -> AffordanceRegistry {
    let mut state = StateRegistry::new();
    state.register_relation::<Containment>().unwrap();
    state.register_component::<Locus>().unwrap();
    let mut builder = AffordanceRegistryBuilder::new(state);
    for schema in schemas {
        builder
            .register(schema, |_, _| unreachable!("planning only"))
            .unwrap();
    }
    builder.build(world).unwrap()
}

fn schema(
    name: &str,
    parameters: Vec<Parameter>,
    guards: Vec<Guard>,
    effects: Vec<Effect>,
    gate: Gate,
) -> AffordanceSchema {
    AffordanceSchema::new(
        AffordanceId::new(name).unwrap(),
        name,
        parameters,
        guards,
        effects,
        gate,
        Resolution::Deterministic,
    )
}

fn entity(name: &str, mode: ParameterMode) -> Parameter {
    Parameter::new(
        ParameterId::new(name).unwrap(),
        name,
        ValueSort::Entity,
        mode,
        0,
    )
    .unwrap()
}

/// `mark(target)` gives the actor `Locus`, the goal `marked` names.
fn mark(gate: Gate, guards: Vec<Guard>) -> AffordanceSchema {
    schema(
        "mark",
        vec![entity("target", ParameterMode::Input)],
        guards,
        vec![Effect::SetComponent {
            entity: Term::Actor,
            component: ComponentId::new(Locus::TAG).unwrap(),
        }],
        gate,
    )
}

fn marked() -> Formula {
    Formula::all(vec![Condition::ComponentPresent {
        entity: Term::Actor,
        component: ComponentId::new(Locus::TAG).unwrap(),
        present: true,
    }])
}

#[test]
fn the_gate_reads_the_callers_verdict() {
    let mut world = World::new();
    let actor = world.spawn(EntityBuilder::new()).unwrap();
    let target = world.spawn(EntityBuilder::new()).unwrap();
    let cap = CapRegistry::new().register("build");
    let registry = planning_only(&world, vec![mark(Gate::Cap(cap), Vec::new())]);
    let su = Verdict::new(Default::default(), true);
    for (verdict, expected) in [
        (Verdict::guest(), Next::Complete(Progress::Abandoned)),
        (su, Next::Action(action_by(actor, "mark", target))),
    ] {
        let mut driver = Driver::new(actor, marked(), 1, u64::MAX);
        assert_eq!(
            driver.next(
                &registry,
                &verdict,
                &Unit,
                &Knowledge::here([target].to_vec()),
                &world
            ),
            expected
        );
    }
}

fn action_by(actor: EntityId, name: &str, input: EntityId) -> Action {
    Action::new(
        AffordanceId::new(name).unwrap(),
        actor,
        vec![Value::Entity(input)],
    )
}

#[test]
fn running_out_of_budget_reports_exhaustion() {
    let fixture = execution_fixture(true, false);
    let known = [fixture.item, fixture.bad, fixture.good];
    for (budget, planned) in [(1, false), (u64::MAX, true)] {
        let mut driver = Driver::new(fixture.actor, fixture.goal.clone(), 2, budget);
        let next = driver.next(
            &fixture.registry,
            &Verdict::guest(),
            &Unit,
            &Knowledge::here(known.to_vec()),
            &fixture.world,
        );
        assert_eq!(matches!(next, Next::Action(_)), planned, "budget {budget}");
        if !planned {
            assert_eq!(next, Next::Complete(Progress::Exhausted));
        }
    }
}

#[test]
fn a_plan_error_stops_the_pursuit() {
    let fixture = execution_fixture(true, false);
    let unallocated = EntityId(fixture.world.next_id());
    let known = [fixture.item, unallocated];
    let mut driver = Driver::new(fixture.actor, fixture.goal.clone(), 2, u64::MAX);
    let mut next = || {
        driver.next(
            &fixture.registry,
            &Verdict::guest(),
            &Unit,
            &Knowledge::here(known.to_vec()),
            &fixture.world,
        )
    };
    assert_eq!(
        next(),
        Next::Complete(Progress::PlanError(PlanError::NamedAboveFrontier(
            unallocated
        )))
    );
    assert_eq!(next(), Next::Complete(Progress::Failed));
}

#[test]
fn a_guard_witness_must_be_known() {
    let mut world = World::new();
    let room = world
        .spawn({
            let mut builder = EntityBuilder::new();
            builder.add(Locus);
            builder
        })
        .unwrap();
    let actor = world.spawn(EntityBuilder::new()).unwrap();
    world.move_entity(actor, room).unwrap();
    let target = world.spawn(EntityBuilder::new()).unwrap();
    let somewhere = LocalId::new("somewhere").unwrap();
    let placed = mark(
        Gate::Open,
        vec![Guard::new(
            Formula::new(
                vec![Local::new(somewhere.clone(), ValueSort::Entity)],
                vec![Condition::LocusOf {
                    entity: Term::Actor,
                    locus: OptionalEntity::Is(Term::Local(somewhere)),
                }],
            ),
            "nowhere",
        )],
    );
    let registry = planning_only(&world, vec![placed]);
    for (known, planned) in [(vec![target], false), (vec![target, room], true)] {
        let mut driver = Driver::new(actor, marked(), 1, u64::MAX);
        let next = driver.next(
            &registry,
            &Verdict::guest(),
            &Unit,
            &Knowledge::here(known.to_vec()),
            &world,
        );
        assert_eq!(matches!(next, Next::Action(_)), planned, "known {known:?}");
    }
}

#[test]
fn a_text_input_takes_no_known_values() {
    let mut world = World::new();
    let actor = world.spawn(EntityBuilder::new()).unwrap();
    let target = world.spawn(EntityBuilder::new()).unwrap();
    let say = schema(
        "say",
        vec![
            Parameter::new(
                ParameterId::new("words").unwrap(),
                "words",
                ValueSort::Text,
                ParameterMode::Input,
                0,
            )
            .unwrap(),
        ],
        Vec::new(),
        Vec::new(),
        Gate::Open,
    );
    let registry = planning_only(&world, vec![say, mark(Gate::Open, Vec::new())]);
    let mut driver = Driver::new(actor, marked(), 1, u64::MAX);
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
}

mod results;

mod support;

use super::*;
use crate::plan::x1::{ReplayLimit, Stop};
use musce_action::schema::{
    ActionResults, AffordanceId, AffordanceSchema, Clauses, Contract, Formula, OutcomeId,
    Parameter, ParameterId, PartialAction, Resolution, Value, ValueSort,
};
use musce_action::state::{
    CandidateContext, Candidates, ResultCandidates, ResultRequest, StateRegistry,
};
use musce_action::{AffordanceRegistryBuilder, HandlerOutcome};

mod progress;
mod witnesses;

fn id(s: &str) -> AffordanceId {
    AffordanceId::new(s).unwrap()
}

fn role(s: &str) -> ParameterId {
    ParameterId::new(s).unwrap()
}

fn perform(name: &str) -> pursuit::Objective {
    pursuit::Objective::Perform {
        action: PartialAction::new(id(name), vec![]),
        constraint: Formula::default(),
    }
}

fn request(goal: pursuit::Objective, policy: impl pursuit::Policy + 'static) -> pursuit::Request {
    pursuit::Request::new(goal, policy, 100_000, 0, 100_000)
}

fn run(m: &mut Manager, fx: &mut ExecutionFixture, at: u64) {
    tick(m, fx, at, &|_: &World, _: EntityId| {
        panic!("used Layer 0 knowledge")
    });
}

struct Tools(Option<EntityId>, Vec<EntityId>);

impl pursuit::Policy for Tools {
    fn known(&self, _: &World, _: EntityId) -> pursuit::Known {
        let mut known = pursuit::Known::from([((id("finish"), role("tool")), self.1.clone())]);
        if let Some(item) = self.0 {
            known.insert((id("take"), role("item")), vec![item]);
        }
        known
    }
}

#[test]
fn equality_keeps_the_chosen_tail_and_achievement_cancels_a_queued_refresh() {
    let mut fx = execution_fixture(true, false);
    let mut m = Manager::new(ROOMY);
    let actor = fx.actor;
    m.pursue_x1(
        actor,
        None,
        request(
            pursuit::Objective::State(fx.goal.clone()),
            Tools(Some(fx.item), vec![fx.good]),
        ),
    );
    run(&mut m, &mut fx, 1);
    assert!(matches!(
        m.x1_updates(),
        [(
            _,
            Update::Planned {
                cost: 2,
                stop: Stop::Improvement
            }
        )]
    ));
    run(&mut m, &mut fx, 2);
    assert!(matches!(
        m.x1_updates(),
        [(
            _,
            Update::Committed {
                next: Continuation::Keep,
                ..
            }
        )]
    ));
    m.replan(actor);
    run(&mut m, &mut fx, 3);
    assert!(matches!(
        m.x1_updates(),
        [(
            _,
            Update::Committed {
                next: Continuation::Achieved,
                ..
            }
        )]
    ));
    assert!(fx.world.has::<Locus>(actor));
    assert_eq!(m.state(actor), None);
    assert!(m.queue.is_empty());
}

#[test]
fn refusal_excludes_only_the_resolved_action_and_refresh_preserves_request_scope() {
    let mut fx = execution_fixture(false, true);
    let mut m = Manager::new(ROOMY);
    let goal = || request(perform("finish"), Tools(None, vec![fx.bad, fx.good]));
    let again = goal();
    m.pursue_x1(fx.actor, None, goal());
    run(&mut m, &mut fx, 1);
    run(&mut m, &mut fx, 2);
    assert!(
        matches!(m.x1_updates(), [(_,Update::Refused(x,_)), (_,Update::Planned {..})] if x.inputs() == [Value::Entity(fx.bad)])
    );
    m.pursue_x1(fx.actor, None, again);
    run(&mut m, &mut fx, 3);
    assert!(
        matches!(m.x1_updates(), [(_,Update::Committed { step, next: Continuation::Achieved, .. })] if step.action.inputs() == [Value::Entity(fx.good)])
    );
}

struct Found(EntityId);

impl ResultCandidates for Found {
    fn candidates<'a>(&'a self, _: CandidateContext<'a>) -> Candidates<'a> {
        Box::new(std::iter::once(Ok(self.0)))
    }
}

impl pursuit::Policy for Found {
    fn inputs<'a>(&'a self, _: &'a World, _: EntityId) -> pursuit::Inputs<'a> {
        pursuit::Inputs {
            results: [(
                id("find"),
                ResultRequest {
                    candidates: Some(self),
                    ..Default::default()
                },
            )]
            .into(),
            ..Default::default()
        }
    }
}

fn surprise(miss: bool) -> ExecutionFixture {
    surprise_with_guards(miss, vec![])
}

fn surprise_with_guards(miss: bool, guards: Vec<musce_action::schema::Guard>) -> ExecutionFixture {
    let mut fx = execution_fixture(false, false);
    let row = OutcomeId::new("found").unwrap();
    let result = Clauses {
        roles: vec![role("item")],
        effects: vec![],
    };
    let mut builder = AffordanceRegistryBuilder::new(StateRegistry::new());
    let actual = fx.good;
    builder
        .register(
            AffordanceSchema::new(
                id("find"),
                "find",
                vec![Parameter::new(role("item"), "item", ValueSort::Entity, None).unwrap()],
                vec![],
                Contract {
                    intent: result.clone(),
                    outcomes: vec![(row.clone(), result)],
                    ..Default::default()
                },
                Gate::Open,
                Resolution::Contested,
            ),
            move |_, _| {
                HandlerOutcome::committed(if miss {
                    ActionResults::empty()
                } else {
                    ActionResults::new([(role("item"), Value::Entity(actual))].into())
                        .with_outcome(Some(row.clone()))
                })
            },
        )
        .unwrap();
    builder
        .register(
            AffordanceSchema::guaranteed(
                id("use"),
                "use",
                vec![Parameter::new(role("item"), "item", ValueSort::Entity, Some(0)).unwrap()],
                guards,
                vec![],
                Gate::Open,
                Resolution::Deterministic,
            ),
            move |_, x| {
                assert_eq!(x.inputs(), [Value::Entity(actual)]);
                HandlerOutcome::committed(ActionResults::empty())
            },
        )
        .unwrap();
    fx.registry = builder.build(&fx.world).unwrap();
    fx
}

#[test]
fn replay_replaces_the_prediction_and_uses_the_actual_binding() {
    let mut fx = surprise(false);
    let mut m = Manager::new(ROOMY);
    m.pursue_x1(fx.actor, None, request(perform("use"), Found(fx.bad)));
    run(&mut m, &mut fx, 1);
    run(&mut m, &mut fx, 2);
    assert!(
        matches!(m.x1_updates(), [(_,Update::Committed { step, next: Continuation::Replayed, .. })]
        if step.results.bindings()[&role("item")] == Value::Entity(fx.good))
    );
    run(&mut m, &mut fx, 3);
    assert!(
        matches!(m.x1_updates(), [(_,Update::Committed { step, next: Continuation::Achieved, .. })]
        if step.label.planned.step.0 == 1)
    );
}

#[test]
fn replay_cutoff_and_absent_role_preserve_publication_and_replan() {
    for miss in [false, true] {
        let mut fx = surprise(miss);
        let mut m = Manager::new(ROOMY);
        let mut req = request(perform("use"), Found(fx.bad));
        if !miss {
            req.replay = 0;
        }
        m.pursue_x1(fx.actor, None, req);
        run(&mut m, &mut fx, 1);
        run(&mut m, &mut fx, 2);
        let [
            (_, Update::Committed { step, next, .. }),
            (_, Update::Planned { .. }),
        ] = m.x1_updates()
        else {
            panic!("{:?}", m.x1_updates())
        };
        assert_eq!(step.results.bindings().is_empty(), miss);
        assert_eq!(
            *next,
            if miss {
                Continuation::Unsupported
            } else {
                Continuation::Exhausted(ReplayLimit::Allowance)
            }
        );
    }
}

#[test]
fn a_valid_miss_completes_only_this_action_request() {
    let mut fx = surprise(true);
    let mut m = Manager::new(ROOMY);
    for at in [1, 3] {
        m.pursue_x1(fx.actor, None, request(perform("find"), Found(fx.bad)));
        run(&mut m, &mut fx, at);
        assert!(matches!(m.x1_updates(), [(_, Update::Planned { .. })]));
        run(&mut m, &mut fx, at + 1);
        assert!(
            matches!(m.x1_updates(), [(_,Update::Committed {step,next:Continuation::Achieved,..})] if step.results.bindings().is_empty())
        );
        assert_eq!(m.state(fx.actor), None);
    }
}

#[test]
fn live_achievement_precedes_the_canonical_frontier_check() {
    let mut fx = execution_fixture(false, false);
    let mut m = Manager::new(ROOMY);
    let next = EntityId(fx.world.next_id());
    let goal = |exists| {
        let formula = Formula::all(vec![Condition::Exists {
            entity: Term::Constant(next.into()),
            exists,
        }]);
        request(pursuit::Objective::State(formula), ())
    };
    m.pursue_x1(fx.actor, None, goal(false));
    run(&mut m, &mut fx, 1);
    assert!(matches!(m.x1_updates(), [(_, Update::Achieved)]));
    assert_eq!(m.state(fx.actor), None);

    m.pursue_x1(fx.actor, None, goal(true));
    run(&mut m, &mut fx, 2);
    assert!(matches!(
        m.x1_updates(),
        [(_, Update::PlanError(crate::plan::PlanError::NamedAboveFrontier(id)))] if *id == next
    ));
}

#[test]
fn a_state_goal_can_finish_after_the_actor_dies_without_a_plan() {
    let mut fx = execution_fixture(false, false);
    let mut m = Manager::new(ROOMY);
    let gone = Formula::all(vec![Condition::Exists {
        entity: Term::Actor,
        exists: false,
    }]);
    m.pursue_x1(fx.actor, None, request(pursuit::Objective::State(gone), ()));
    fx.world.despawn(fx.actor);
    run(&mut m, &mut fx, 1);
    assert!(matches!(m.x1_updates(), [(_, Update::Achieved)]));
}

#[test]
fn dispatch_and_replay_share_the_turn_cutoff() {
    let mut seen = [false; 3];
    for cutoff in 0..500 {
        let mut fx = surprise(false);
        let mut m = Manager::new(ROOMY);
        m.pursue_x1(fx.actor, None, request(perform("use"), Found(fx.bad)));
        run(&mut m, &mut fx, 1);
        m.config.cutoff = cutoff;
        m.config.budget = 0;
        run(&mut m, &mut fx, 2);
        match m.x1_updates() {
            [(_, Update::DispatchExhausted)] => seen[0] = true,
            [
                (
                    _,
                    Update::Committed {
                        next: Continuation::Exhausted(ReplayLimit::Engine),
                        ..
                    },
                ),
            ] => seen[1] = true,
            [
                (
                    _,
                    Update::Committed {
                        next: Continuation::Replayed,
                        ..
                    },
                ),
            ] => {
                seen[2] = true;
                break;
            }
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(seen, [true; 3]);
}

#[test]
fn a_post_goal_error_preserves_the_commit_and_stops_the_request() {
    use musce_action::schema::{Effect, GaugeRegionId, GaugeTest};
    use musce_action::state::{EvaluationError, GaugeKind};
    let mut fx = execution_fixture(false, false);
    let mut state = StateRegistry::new();
    let low = GaugeRegionId::new("low").unwrap();
    let high = GaugeRegionId::new("high").unwrap();
    state
        .register_gauge(
            "level".into(),
            GaugeKind::Measure,
            [low.clone(), high.clone()],
            move |world, e| {
                if world.has::<Locus>(e) {
                    Err(EvaluationError::Reader("post".into()))
                } else {
                    Ok(Some(low.clone()))
                }
            },
        )
        .unwrap();
    let mut builder = AffordanceRegistryBuilder::new(state);
    let intent = Clauses {
        roles: vec![],
        effects: vec![Effect::SetGauge {
            entity: Term::Actor,
            gauge: "level".into(),
            value: high.clone(),
        }],
    };
    builder
        .register(
            AffordanceSchema::new(
                id("raise"),
                "raise",
                vec![],
                vec![],
                Contract {
                    intent,
                    ..Default::default()
                },
                Gate::Open,
                Resolution::Contested,
            ),
            |ctx, _| {
                ctx.world.insert(ctx.actor(), Locus).unwrap();
                HandlerOutcome::committed(ActionResults::empty())
            },
        )
        .unwrap();
    fx.registry = builder.build(&fx.world).unwrap();
    let goal = Formula::all(vec![Condition::Gauge {
        entity: Term::Actor,
        gauge: "level".into(),
        test: GaugeTest::Is(high),
    }]);
    let mut m = Manager::new(ROOMY);
    m.pursue_x1(fx.actor, None, request(pursuit::Objective::State(goal), ()));
    run(&mut m, &mut fx, 1);
    m.replan(fx.actor);
    run(&mut m, &mut fx, 2);
    assert!(
        matches!(m.x1_updates(), [(_, Update::Committed { next: Continuation::Error(crate::plan::PlanError::Evaluation(EvaluationError::Reader(s))), .. })] if s == "post"),
        "{:?}",
        m.x1_updates()
    );
    assert_eq!(m.state(fx.actor), Some(PursuitState::Stopped));
    assert!(m.queue.is_empty());
}

#[test]
fn an_idle_request_observes_another_actors_success() {
    let mut fx = execution_fixture(false, false);
    let mut m = Manager::new(ROOMY);
    m.pursue_x1(
        fx.actor,
        None,
        request(pursuit::Objective::State(fx.goal.clone()), ()),
    );
    run(&mut m, &mut fx, 1);
    assert!(matches!(m.x1_updates(), [(_, Update::NoRoute)]));
    fx.world.insert(fx.actor, Locus).unwrap();
    run(&mut m, &mut fx, 2);
    assert!(matches!(m.x1_updates(), [(_, Update::Achieved)]));
    assert_eq!(m.state(fx.actor), None);
}

#[test]
fn terminal_action_must_still_match_before_dispatch() {
    let mut fx = surprise(false);
    let mut m = Manager::new(ROOMY);
    let goal = pursuit::Objective::Perform {
        action: PartialAction::new(id("find"), vec![]),
        constraint: Formula::all(vec![Condition::Exists {
            entity: Term::Constant(fx.item.into()),
            exists: true,
        }]),
    };
    m.pursue_x1(fx.actor, None, request(goal, Found(fx.good)));
    run(&mut m, &mut fx, 1);
    fx.world.despawn(fx.item);
    run(&mut m, &mut fx, 2);
    assert!(matches!(
        m.x1_updates(),
        [(_, Update::Blocked), (_, Update::NoRoute)]
    ));
}

#[test]
fn a_live_probe_needs_one_successor_and_stops_there() {
    struct Probe(EntityId);
    impl ResultCandidates for Probe {
        fn candidates<'a>(&'a self, _: CandidateContext<'a>) -> Candidates<'a> {
            Box::new(
                std::iter::once(Ok(self.0))
                    .chain(std::iter::once_with(|| panic!("past the first child"))),
            )
        }
    }
    struct Changing(Found, Probe);
    impl pursuit::Policy for Changing {
        fn inputs<'a>(&'a self, world: &'a World, actor: EntityId) -> pursuit::Inputs<'a> {
            if !world.has::<Locus>(actor) {
                return self.0.inputs(world, actor);
            }
            let mut inputs = pursuit::Inputs::default();
            if world.contains(self.1.0) {
                inputs.results.insert(
                    id("find"),
                    ResultRequest {
                        candidates: Some(&self.1),
                        ..Default::default()
                    },
                );
            }
            inputs
        }
    }
    for stale in [false, true] {
        let mut fx = surprise(false);
        let mut m = Manager::new(ROOMY);
        m.pursue_x1(
            fx.actor,
            None,
            request(perform("find"), Changing(Found(fx.good), Probe(fx.bad))),
        );
        run(&mut m, &mut fx, 1);
        fx.world.insert(fx.actor, Locus).unwrap();
        if stale {
            fx.world.despawn(fx.bad);
        }
        run(&mut m, &mut fx, 2);
        if stale {
            assert!(matches!(
                m.x1_updates(),
                [(_, Update::Stale), (_, Update::NoRoute)]
            ));
        } else {
            assert!(matches!(
                m.x1_updates(),
                [(
                    _,
                    Update::Committed {
                        next: Continuation::Achieved,
                        ..
                    }
                )]
            ));
        }
    }
}

#[test]
fn a_believed_goal_never_finishes_a_live_request() {
    use musce_action::state::Belief;
    struct Mistaken;
    impl pursuit::Policy for Mistaken {
        fn beliefs(&self, _: &World, actor: EntityId) -> Vec<Belief> {
            vec![Belief::component(actor, Locus)]
        }
    }
    let mut fx = execution_fixture(false, false);
    let mut m = Manager::new(ROOMY);
    m.pursue_x1(
        fx.actor,
        None,
        request(pursuit::Objective::State(fx.goal.clone()), Mistaken),
    );
    for at in 1..=2 {
        run(&mut m, &mut fx, at);
        assert!(
            matches!(m.x1_updates(), [(_, Update::EmptyBelief(_))]),
            "{:?}",
            m.x1_updates()
        );
        assert_eq!(m.state(fx.actor), Some(PursuitState::Running));
    }
}

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering::Relaxed},
};

struct Counted(Found, Arc<AtomicUsize>);

impl pursuit::Policy for Counted {
    fn known(&self, _: &World, _: EntityId) -> pursuit::Known {
        self.1.fetch_add(1, Relaxed);
        pursuit::Known::new()
    }

    fn beliefs(&self, _: &World, _: EntityId) -> Vec<musce_action::state::Belief> {
        self.1.fetch_add(1, Relaxed);
        vec![]
    }

    fn witnesses(&self, _: &World, _: EntityId) -> Option<Vec<EntityId>> {
        self.1.fetch_add(1, Relaxed);
        None
    }

    fn inputs<'a>(&'a self, world: &'a World, actor: EntityId) -> pursuit::Inputs<'a> {
        self.1.fetch_add(1, Relaxed);
        self.0.inputs(world, actor)
    }
}

#[test]
fn preparation_charges_before_policy_calls_in_each_phase() {
    let calls = Arc::new(AtomicUsize::new(0));
    for units in 1..=5 {
        let mut fx = surprise(false);
        let mut m = Manager::new(Config { budget: 1, ..ROOMY });
        let mut req = request(perform("use"), Counted(Found(fx.bad), calls.clone()));
        req.search = units;
        m.pursue_x1(fx.actor, None, req);
        run(&mut m, &mut fx, 1);
        assert!(matches!(
            m.x1_updates(),
            [(_, Update::SearchExhausted(Stop::Search))]
        ));
        assert_eq!(calls.swap(0, Relaxed) as u64, units - 1);
        assert_eq!(m.debt, units - 1);
    }
    for (cutoff, replay) in [
        (1, 0),
        (2, 0),
        (3, 0),
        (ROOMY.cutoff, 0),
        (ROOMY.cutoff, 1),
        (ROOMY.cutoff, 2),
    ] {
        let mut fx = surprise(false);
        let mut m = Manager::new(ROOMY);
        let mut req = request(perform("use"), Counted(Found(fx.bad), calls.clone()));
        req.replay = replay;
        m.pursue_x1(fx.actor, None, req);
        run(&mut m, &mut fx, 1);
        assert_eq!(calls.swap(0, Relaxed), 4);
        m.config.cutoff = cutoff;
        m.config.budget = 0;
        run(&mut m, &mut fx, 2);
        assert_eq!(calls.swap(0, Relaxed) as u64, (cutoff - 1).min(2) + replay);
        if cutoff <= 3 {
            assert!(matches!(m.x1_updates(), [(_, Update::DispatchExhausted)]));
        } else {
            assert!(matches!(
                m.x1_updates(),
                [(
                    _,
                    Update::Committed {
                        next: Continuation::Exhausted(ReplayLimit::Allowance),
                        ..
                    }
                )]
            ));
        }
    }
}

#[test]
fn reordering_named_bindings_preserves_refusals_and_duplicates_are_invalid() {
    use musce_action::schema::ParameterBinding;
    struct Pair(EntityId);
    impl pursuit::Policy for Pair {
        fn known(&self, _: &World, _: EntityId) -> pursuit::Known {
            ["left", "right"]
                .map(|name| ((id("pair"), role(name)), vec![self.0]))
                .into()
        }
    }
    let mut fx = execution_fixture(false, false);
    let mut b = AffordanceRegistryBuilder::new(StateRegistry::new());
    let params = ["left", "right"]
        .into_iter()
        .enumerate()
        .map(|(i, name)| {
            Parameter::new(role(name), name, ValueSort::Entity, Some(i as u16)).unwrap()
        })
        .collect::<Vec<_>>();
    b.register(
        AffordanceSchema::guaranteed(
            id("pair"),
            "pair",
            params,
            vec![],
            vec![],
            Gate::Open,
            Resolution::Contested,
        ),
        |_, _| HandlerOutcome::refused("no"),
    )
    .unwrap();
    fx.registry = b.build(&fx.world).unwrap();
    let item = fx.item;
    let offer = |a, b| {
        request(
            pursuit::Objective::Perform {
                action: PartialAction::new(
                    id("pair"),
                    [a, b].map(|name| ParameterBinding::new(role(name), item.into())),
                ),
                constraint: Formula::default(),
            },
            Pair(item),
        )
    };
    let mut m = Manager::new(ROOMY);
    m.pursue_x1(fx.actor, None, offer("left", "right"));
    run(&mut m, &mut fx, 1);
    run(&mut m, &mut fx, 2);
    assert!(matches!(
        m.x1_updates(),
        [(_, Update::Refused(..)), (_, Update::NoRoute)]
    ));
    m.pursue_x1(fx.actor, None, offer("right", "left"));
    run(&mut m, &mut fx, 3);
    assert!(m.x1_updates().is_empty());
    m.pursue_x1(fx.actor, None, offer("left", "left"));
    run(&mut m, &mut fx, 4);
    assert!(matches!(m.x1_updates(), [(_, Update::PlanError(_))]));
}

#[test]
fn a_failed_terminal_match_needs_no_successor_budget() {
    use musce_action::schema::{GaugeRegionId, GaugeTest};
    use musce_action::state::GaugeKind;
    let mut fx = execution_fixture(false, false);
    let mut state = StateRegistry::new();
    let low = GaugeRegionId::new("low").unwrap();
    let high = GaugeRegionId::new("high").unwrap();
    let reads = Arc::new(AtomicUsize::new(0));
    let count = reads.clone();
    let initial = low.clone();
    state
        .register_gauge(
            "level".into(),
            GaugeKind::Measure,
            [low.clone(), high.clone()],
            move |w, e| {
                count.fetch_add(1, Relaxed);
                Ok(Some(if w.has::<Locus>(e) {
                    high.clone()
                } else {
                    initial.clone()
                }))
            },
        )
        .unwrap();
    let mut b = AffordanceRegistryBuilder::new(state);
    b.register(
        AffordanceSchema::guaranteed(
            id("act"),
            "act",
            vec![],
            vec![],
            vec![],
            Gate::Open,
            Resolution::Contested,
        ),
        |_, _| panic!("terminal mismatch"),
    )
    .unwrap();
    fx.registry = b.build(&fx.world).unwrap();
    let goal = pursuit::Objective::Perform {
        action: PartialAction::new(id("act"), vec![]),
        constraint: Formula::all(vec![Condition::Gauge {
            entity: Term::Actor,
            gauge: "level".into(),
            test: GaugeTest::Is(low),
        }]),
    };
    for cutoff in 1..500 {
        let mut m = Manager::new(ROOMY);
        m.pursue_x1(fx.actor, None, request(goal.clone(), ()));
        run(&mut m, &mut fx, 1);
        fx.world.insert(fx.actor, Locus).unwrap();
        reads.store(0, Relaxed);
        m.config.cutoff = cutoff;
        m.config.budget = 0;
        run(&mut m, &mut fx, 2);
        fx.world.remove::<Locus>(fx.actor).unwrap();
        if reads.load(Relaxed) > 0 {
            assert!(
                matches!(m.x1_updates(), [(_, Update::Blocked)]),
                "{:?}",
                m.x1_updates()
            );
            return;
        }
    }
    panic!("terminal constraint never read");
}

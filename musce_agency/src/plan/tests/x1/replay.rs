use super::*;
use x1::{Committed, Label, Replay, ReplayLimit};

fn label(index: usize, schema: &str, args: Vec<PlanArgument>) -> Label {
    Label {
        planned: PlannedAction {
            step: StepId(index),
            affordance: id(schema),
            inputs: args.into(),
        },
        payload: Box::default(),
    }
}

fn reference(index: usize, role: &str) -> PlanArgument {
    PlanArgument::ResultRef {
        step: StepId(index),
        result: param(role),
    }
}

fn find() -> AffordanceSchema {
    AffordanceSchema::new(
        id("find"),
        "find",
        vec![parameter("item", ValueSort::Entity, ParameterMode::Result)],
        vec![],
        Contract {
            intent: Clauses {
                roles: vec![param("item")],
                effects: vec![],
            },
            outcomes: vec![(
                musce_action::schema::OutcomeId::new("found").unwrap(),
                Clauses {
                    roles: vec![param("item")],
                    effects: vec![],
                },
            )],
            ..Contract::default()
        },
        Gate::Open,
        Resolution::Contested,
    )
}

fn actual(entity: Option<EntityId>) -> ActionResults {
    ActionResults::new(
        entity
            .into_iter()
            .map(|e| (param("item"), e.into()))
            .collect(),
    )
    .with_outcome(Some(musce_action::schema::OutcomeId::new("found").unwrap()))
}

fn replay<'q>(
    q: &x1::Query<'q>,
    prefix: &[Committed<'_>],
    tail: &[Label],
) -> Result<Replay, PlanError> {
    q.revalidate(prefix, tail, u64::MAX, &mut Meter::new(u64::MAX))
}

#[test]
fn outcome_only_text_results_are_outside_x1() {
    let said = musce_action::schema::OutcomeId::new("said").unwrap();
    let tell = AffordanceSchema::new(
        id("tell"),
        "tell",
        vec![parameter("note", ValueSort::Text, ParameterMode::Result)],
        vec![],
        Contract {
            outcomes: vec![(
                said.clone(),
                Clauses {
                    roles: vec![param("note")],
                    effects: vec![],
                },
            )],
            ..Contract::default()
        },
        Gate::Open,
        Resolution::Contested,
    );
    let fx = fixture_with(vec![tell]);
    let root = observed(&fx);
    let guest = Verdict::guest();
    let mut q = request(&fx, &root, &guest);
    let tell = PartialAction::new(id("tell"), vec![]);
    q.goal = perform(&tell, &fx.always);
    assert_eq!(q.plan(FULL), Ok(Answer::NoRoute));

    let producer = label(0, "tell", vec![]);
    assert!(matches!(
        replay(&q, &[], std::slice::from_ref(&producer)),
        Err(PlanError::InvalidReplay(_))
    ));
    let actual =
        ActionResults::new([(param("note"), Value::text("hello"))].into()).with_outcome(Some(said));
    let make = PartialAction::new(id("make"), vec![]);
    q.goal = perform(&make, &fx.always);
    q.horizon = 2;
    let tail = [label(1, "make", vec![])];
    for results in [&actual, &ActionResults::empty()] {
        let prefix = [Committed {
            label: &producer,
            results,
            frontier: root.frontier(),
        }];
        assert!(matches!(
            replay(&q, &prefix, &tail),
            Err(PlanError::InvalidReplay(_))
        ));
    }
}

#[test]
fn actual_roles_use_their_own_frontier_and_keep_original_numbers() {
    let fx = fixture_with(vec![find()]);
    let guest = Verdict::guest();
    let root = observed(&fx);
    let mut q = request(&fx, &root, &guest);
    let take = PartialAction::new(id("take"), vec![]);
    q.goal = perform(&take, &fx.always);
    q.horizon = 2;
    let producer = label(0, "find", vec![]);
    let tail = [label(1, "take", vec![reference(0, "item")])];
    let run = |results: &ActionResults, frontier| {
        replay(
            &q,
            &[Committed {
                label: &producer,
                results,
                frontier,
            }],
            &tail,
        )
    };
    let Replay::Witness(path) = run(&actual(Some(fx.second)), root.frontier()).unwrap() else {
        panic!("expected actual binding");
    };
    assert_eq!(path[0].0.label, tail[0]);
    assert_eq!(path[0].0.action.inputs(), &[Value::Entity(fx.second)]);
    assert_eq!(
        path[0].1.bindings.get(StepId(0), &param("item")),
        Some(fx.second)
    );
    assert!(matches!(
        run(&actual(Some(fx.dead)), root.frontier()),
        Ok(Replay::Unsupported)
    ));
    assert!(matches!(
        run(&ActionResults::empty(), root.frontier()),
        Ok(Replay::Unsupported)
    ));
    for (tuple, frontier) in [
        (ActionResults::empty(), 0),
        (actual(None), root.frontier()),
        (actual(Some(fx.second)), fx.second.0),
        (actual(Some(EntityId(root.frontier()))), root.frontier()),
        (actual(Some(fx.second)), root.frontier() + 1),
    ] {
        assert!(matches!(
            run(&tuple, frontier),
            Err(PlanError::InvalidReplay(_))
        ));
    }
    q.horizon = 1;
    let prefix = [Committed {
        label: &producer,
        results: &actual(Some(fx.first)),
        frontier: root.frontier(),
    }];
    assert!(matches!(
        replay(&q, &prefix, &tail),
        Err(PlanError::InvalidReplay(_))
    ));
}

struct Choices(Vec<EntityId>);
impl ResultCandidates for Choices {
    fn candidates<'a>(&'a self, _: CandidateContext<'a>) -> Candidates<'a> {
        Box::new(self.0.iter().copied().map(Ok).chain(std::iter::once(Err(
            EvaluationError::InvalidFormula("late error".into()),
        ))))
    }
}

struct Unpriced;
impl Costs for Unpriced {
    fn weight(
        &self,
        _: &Node<'_>,
        _: &[x1::Step],
        _: &Label,
        _: &Point<'_>,
        _: &Point<'_>,
    ) -> Result<u64, String> {
        panic!("replay priced a step")
    }
    fn steps_remaining(&self, _: &[x1::Step], _: &Point<'_>) -> Result<u64, String> {
        panic!("replay used an estimate")
    }
}

#[test]
fn siblings_resolve_independently_and_a_witness_stops_the_provider() {
    let fx = fixture_with(vec![find()]);
    let guest = Verdict::guest();
    let root = observed(&fx);
    let mut q = request(&fx, &root, &guest);
    let take = PartialAction::new(
        id("take"),
        vec![ParameterBinding::new(param("item"), fx.second.into())],
    );
    let free = Formula::all(vec![Condition::RelationTarget {
        source: Term::Input(param("item")),
        relation: containment(),
        target: OptionalEntity::IsUnset,
    }]);
    q.goal = perform(&take, &free);
    q.horizon = 3;
    q.costs = &Unpriced;
    q.max_plans = NonZeroUsize::new(1);
    let candidates = Choices(vec![EntityId(root.frontier()), fx.first, fx.second]);
    q.results.insert(
        id("find"),
        ResultRequest {
            candidates: Some(&candidates),
            ..Default::default()
        },
    );
    let labels = [
        label(0, "find", vec![]),
        label(1, "take", vec![reference(0, "item")]),
        label(2, "make", vec![]),
    ];
    let Replay::Witness(path) = replay(&q, &[], &labels).unwrap() else {
        panic!("missed second branch")
    };
    assert_eq!(path.len(), 2);
    assert_eq!(
        path[0].1.bindings.get(StepId(0), &param("item")),
        Some(fx.second)
    );
    assert_eq!(path[1].0.action.inputs(), &[Value::Entity(fx.second)]);
    q.rules.push(rules::ban(&take));
    assert!(matches!(
        replay(&q, &[], &labels),
        Err(PlanError::Successor(_))
    ));
}

#[test]
fn scope_is_checked_even_after_an_early_hit_but_absence_matters_only_on_use() {
    let fx = fixture_with(vec![find()]);
    let guest = Verdict::guest();
    let root = observed(&fx);
    let mut q = request(&fx, &root, &guest);
    q.horizon = 3;
    let producer = label(0, "find", vec![]);
    let prefix = [Committed {
        label: &producer,
        results: &ActionResults::empty(),
        frontier: root.frontier(),
    }];
    let mut tail = [
        label(1, "make", vec![]),
        label(2, "take", vec![reference(0, "item")]),
    ];
    assert!(matches!(replay(&q, &prefix, &[]), Ok(Replay::Unsupported)));
    assert!(matches!(replay(&q,&prefix,&tail), Ok(Replay::Witness(path)) if path.len() == 1));
    for bad in [
        reference(0, "unknown"),
        reference(2, "item"),
        PlanArgument::Known(fx.first),
    ] {
        tail[1] = label(2, "take", vec![bad]);
        assert!(matches!(
            replay(&q, &prefix, &tail),
            Err(PlanError::InvalidReplay(_))
        ));
    }
    assert!(matches!(
        replay(&q, &prefix, &[label(0, "make", vec![])]),
        Err(PlanError::InvalidReplay(_))
    ));
}

#[test]
fn every_short_budget_discards_the_entire_witness() {
    let fx = fixture();
    let guest = Verdict::guest();
    let root = observed(&fx);
    let mut q = request(&fx, &root, &guest);
    q.horizon = 2;
    let take = PartialAction::new(id("take"), vec![]);
    q.goal = perform(&take, &fx.always);
    let labels = [
        label(0, "make", vec![]),
        label(1, "take", vec![reference(0, "made")]),
    ];
    let mut engine = Meter::new(10000);
    let Replay::Witness(path) = q.revalidate(&[], &labels, 10000, &mut engine).unwrap() else {
        panic!("missing witness")
    };
    assert_eq!(
        path[1].0.action.inputs(),
        &[Value::Entity(EntityId(root.frontier()))]
    );
    let cost = 10000 - engine.remaining();
    for n in 0..cost {
        let mut shared = Meter::new(cost);
        assert!(matches!(
            q.revalidate(&[], &labels, n, &mut shared),
            Ok(Replay::Exhausted(ReplayLimit::Allowance))
        ));
        assert_eq!(shared.remaining(), cost - n);
        let mut tie = Meter::new(n);
        assert!(matches!(
            q.revalidate(&[], &labels, n, &mut tie),
            Ok(Replay::Exhausted(ReplayLimit::Engine))
        ));
        assert_eq!(tie.remaining(), 0);
    }
    assert!(matches!(
        q.revalidate(&[], &labels, cost, &mut Meter::new(cost)),
        Ok(Replay::Witness(_))
    ));
    q.horizon = 0;
    assert!(matches!(
        q.revalidate(&[], &labels, 0, &mut engine),
        Ok(Replay::Exhausted(ReplayLimit::Allowance))
    ));
}

#[test]
fn a_state_goal_checks_each_child_and_stops_at_the_first_hit() {
    let fx = healing();
    let guest = Verdict::guest();
    let root = Node::observed(&fx.world, fx.registry.state(), &mut Meter::new(100)).unwrap();
    let mut q = request(&fx, &root, &guest);
    q.horizon = 2;
    let labels = [label(0, "first", vec![]), label(1, "second", vec![])];
    let Replay::Witness(path) = replay(&q, &[], &labels).unwrap() else {
        panic!("expected mid")
    };
    assert_eq!(path.len(), 1);
    let mut meter = Meter::new(10000);
    let state = fx.registry.state();
    let schema = fx.registry.schema(&id("first")).unwrap();
    let first = state
        .successors(&root, schema, &path[0].0.action, &mut meter)
        .unwrap();
    let mut cache = musce_action::state::Retention::new(state, &root);
    assert_eq!(
        path[0].1.observation,
        cache.capture(&first[0].node, &mut meter).unwrap()
    );
    assert_ne!(
        path[0].1.observation,
        cache.capture(&first[1].node, &mut meter).unwrap()
    );
    let high = Formula::all(vec![Condition::Gauge {
        entity: Term::Actor,
        gauge: "health".into(),
        test: GaugeTest::AtLeast(level("high")),
    }]);
    q.goal = Goal::State(&high);
    assert!(matches!(replay(&q,&[],&labels), Ok(Replay::Witness(path)) if path.len() == 2));
}

#[test]
fn only_the_requested_terminal_payload_is_well_scoped() {
    let say = schema(
        "say",
        vec![parameter("words", ValueSort::Text, ParameterMode::Input)],
        vec![],
        vec![],
        Gate::Open,
        Resolution::Deterministic,
    );
    let fx = fixture_with(vec![say]);
    let root = observed(&fx);
    let guest = Verdict::guest();
    let mut q = request(&fx, &root, &guest);
    let goal = PartialAction::new(
        id("say"),
        vec![ParameterBinding::new(param("words"), Value::text("hi"))],
    );
    q.goal = perform(&goal, &fx.always);
    q.horizon = 2;
    let mut say = label(0, "say", vec![]);
    let run = |label: &Label| replay(&q, &[], std::slice::from_ref(label));
    assert!(matches!(run(&say), Err(PlanError::InvalidReplay(_))));
    say.payload = vec![Value::text("bye")].into();
    assert!(matches!(run(&say), Err(PlanError::InvalidReplay(_))));
    say.payload = vec![Value::text("hi")].into();
    assert!(matches!(run(&say), Ok(Replay::Witness(_))));
    assert!(matches!(
        replay(&q, &[], &[say.clone(), label(1, "make", vec![])]),
        Err(PlanError::InvalidReplay(_))
    ));
    q.policy.deterministic = false;
    assert!(matches!(replay(&q, &[], &[say]), Ok(Replay::Unsupported)));
}

#[test]
fn long_replay_uses_a_bounded_native_stack() {
    std::thread::Builder::new()
        .stack_size(2 * 1024 * 1024)
        .spawn(|| {
            let wait = schema(
                "wait",
                vec![],
                vec![],
                vec![],
                Gate::Open,
                Resolution::Deterministic,
            );
            let fx = fixture_with(vec![wait]);
            let guest = Verdict::guest();
            let root = observed(&fx);
            let mut q = request(&fx, &root, &guest);
            q.horizon = 256;
            let make = PartialAction::new(id("make"), vec![]);
            q.goal = perform(&make, &fx.always);
            let mut tail: Vec<_> = (0..255).map(|i| label(i, "wait", vec![])).collect();
            tail.push(label(255, "make", vec![]));
            let Replay::Witness(path) = q
                .revalidate(&[], &tail, 1_000_000, &mut Meter::new(1_000_000))
                .unwrap()
            else {
                panic!("expected full path")
            };
            assert!(path.iter().map(|(step, _)| &step.label).eq(&tail));

            tail[255] = label(255, "wait", vec![]);
            let mut engine = Meter::new(1_000_000);
            assert!(matches!(
                q.revalidate(&[], &tail, 1_000_000, &mut engine),
                Ok(Replay::Unsupported)
            ));
            let cost = 1_000_000 - engine.remaining();
            assert!(matches!(
                q.revalidate(&[], &tail, cost - 1, &mut engine),
                Ok(Replay::Exhausted(ReplayLimit::Allowance))
            ));
            assert!(matches!(
                q.revalidate(&[], &tail, cost, &mut Meter::new(cost)),
                Ok(Replay::Unsupported)
            ));
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn wide_outcome_and_late_reference_respect_the_cutoff() {
    let ids: Vec<_> = (0..512).map(|i| param(&format!("role{i}"))).collect();
    let row = musce_action::schema::OutcomeId::new("found").unwrap();
    let find = AffordanceSchema::new(
        id("find"),
        "find",
        ids.iter()
            .map(|p| parameter(p.as_str(), ValueSort::Entity, ParameterMode::Result))
            .collect::<Vec<_>>(),
        vec![],
        Contract {
            guarantees: Clauses {
                roles: ids[..256].to_vec(),
                effects: vec![],
            },
            intent: Clauses {
                roles: ids[256..].to_vec(),
                effects: vec![],
            },
            outcomes: vec![(
                row.clone(),
                Clauses {
                    roles: ids[255..].to_vec(),
                    effects: vec![],
                },
            )],
            ..Contract::default()
        },
        Gate::Open,
        Resolution::Contested,
    );
    assert!(find.predicted_roles().iter().eq(&ids));
    let fx = fixture_with(vec![find]);
    let guest = Verdict::guest();
    let root = observed(&fx);
    let mut q = request(&fx, &root, &guest);
    q.horizon = 2;
    let take = PartialAction::new(id("take"), vec![]);
    q.goal = perform(&take, &fx.always);
    let producer = label(0, "find", vec![]);
    let actual = ActionResults::new(
        ids.iter()
            .map(|p| (p.clone(), Value::Entity(fx.second)))
            .collect(),
    )
    .with_outcome(Some(row));
    let prefix = [Committed {
        label: &producer,
        results: &actual,
        frontier: root.frontier(),
    }];
    let tail = [label(1, "take", vec![reference(0, "role511")])];
    let mut engine = Meter::new(100_000);
    assert!(matches!(
        q.revalidate(&prefix, &tail, 100_000, &mut engine),
        Ok(Replay::Witness(_))
    ));
    let cost = 100_000 - engine.remaining();
    assert!(matches!(
        q.revalidate(&prefix, &tail, cost - 1, &mut engine),
        Ok(Replay::Exhausted(ReplayLimit::Allowance))
    ));
    assert!(matches!(
        q.revalidate(&prefix, &tail, cost, &mut engine),
        Ok(Replay::Witness(_))
    ));
}

#[test]
fn replay_requires_an_unedited_live_root_even_for_redundant_beliefs() {
    use musce_action::state::{Reading, Slot};
    use musce_core::NamedComponent;
    let fx = fixture();
    let guest = Verdict::guest();
    let root = observed(&fx);
    let mut edited = root.clone();
    edited
        .believe(
            fx.registry.state(),
            Slot::Component(fx.actor, ComponentId::new(Locus::TAG).unwrap()),
            Reading::Present(false),
            &mut Meter::new(1),
        )
        .unwrap();
    let make = PartialAction::new(id("make"), vec![]);
    let mut q = request(&fx, &root, &guest);
    q.goal = perform(&make, &fx.always);
    let tail = [label(0, "make", vec![])];
    assert!(matches!(replay(&q, &[], &tail), Ok(Replay::Witness(_))));
    q.snapshot = &edited;
    assert!(matches!(
        q.revalidate(&[], &tail, 0, &mut Meter::new(100)),
        Ok(Replay::Exhausted(ReplayLimit::Allowance))
    ));
    assert!(matches!(
        replay(&q, &[], &tail),
        Err(PlanError::InvalidReplay(_))
    ));
}

#[test]
fn publication_cannot_supply_a_missing_modeled_projection() {
    let fx = fixture();
    let root = Node::new(&fx.world);
    let guest = Verdict::guest();
    let make = PartialAction::new(id("make"), vec![]);
    let mut q = request(&fx, &root, &guest);
    q.goal = perform(&make, &fx.always);
    let error = PlanError::Evaluation(EvaluationError::GaugeAtModeledState("health".into()));
    assert_eq!(q.plan(FULL), Err(error.clone()));
    assert_eq!(
        replay(&q, &[], &[label(0, "make", vec![])]).err(),
        Some(error)
    );
}

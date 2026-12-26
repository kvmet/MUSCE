use super::*;
use crate::plan::x1::{self, Answer, Costs, Goal, Limits, Point, Stop};
use musce_action::schema::{
    Clauses, Contract, GaugeRegionId, GaugeTest, ParameterBinding, PartialAction, TemplateId,
};
use musce_action::state::{
    CandidateContext, Candidates, EntityTemplate, GaugeKind, ResultCandidates, ResultRequest,
    StateReads,
};
use std::num::NonZeroUsize;

mod binding;
mod budget;
mod prefix;
mod replay;
mod rules;

const FULL: Limits = Limits {
    search: u64::MAX,
    improvement: u64::MAX,
    engine: u64::MAX,
};

fn observed(fx: &Fixture) -> Node<'_> {
    Node::observed(&fx.world, fx.registry.state(), &mut Meter::new(1)).unwrap()
}

fn request<'a>(fx: &'a Fixture, root: &'a Node<'a>, guest: &'a Verdict) -> x1::Query<'a> {
    x1::Query {
        registry: &fx.registry,
        snapshot: root,
        goal: Goal::State(&fx.always),
        horizon: 1,
        costs: &Unit,
        actor: fx.actor,
        verdict: guest,
        policy: BOTH,
        known: BTreeMap::new(),
        witness: WitnessDomain::Live,
        excluded: vec![],
        rules: vec![],
        results: BTreeMap::new(),
        default_step_cost: 1,
        max_plans: None,
    }
}

fn perform<'a>(action: &'a PartialAction, constraint: &'a Formula) -> Goal<'a> {
    Goal::Perform {
        action,
        constraint,
        witnesses: WitnessDomain::Live,
    }
}

#[test]
fn request_validation_precedes_root_success() {
    let fx = fixture();
    let guest = Verdict::guest();
    let node = Node::new(&fx.world);
    let mut q = request(&fx, &node, &guest);
    q.horizon = 0;
    assert_eq!(
        q.plan(FULL),
        Ok(Answer::Found(x1::Route::default(), Stop::Empty))
    );
    q.results.insert(
        id("make"),
        ResultRequest {
            constraint: Some(&fx.always),
            ..Default::default()
        },
    );
    assert!(matches!(q.plan(FULL), Err(PlanError::InvalidGoal(_))));
    q.results.clear();
    let action = PartialAction::new(id("take"), vec![]);
    q.goal = perform(&action, &fx.always);
    assert_eq!(q.plan(FULL), Ok(Answer::NoRoute));
}

struct Found(EntityId);
impl ResultCandidates for Found {
    fn candidates<'a>(&'a self, _: CandidateContext<'a>) -> Candidates<'a> {
        Box::new(std::iter::once(Ok(self.0)))
    }
}

#[test]
fn supplied_id_matches_an_ordinary_reference_without_widening_known() {
    let search = schema(
        "search",
        vec![parameter("found", ValueSort::Entity, ParameterMode::Result)],
        vec![],
        vec![],
        Gate::Open,
        Resolution::Deterministic,
    );
    let fx = fixture_with(vec![search]);
    let guest = Verdict::guest();
    let node = observed(&fx);
    let take = PartialAction::new(
        id("take"),
        vec![ParameterBinding::new(param("item"), fx.second.into())],
    );
    let free = Formula::all(vec![Condition::RelationTarget {
        source: Term::Input(param("item")),
        relation: containment(),
        target: OptionalEntity::IsUnset,
    }]);
    let found = Found(fx.second);
    let mut q = request(&fx, &node, &guest);
    q.goal = perform(&take, &free);
    q.horizon = 2;
    assert_eq!(q.plan(FULL), Ok(Answer::NoRoute));
    let reject = Formula::all(vec![Condition::Distinct {
        left: Term::Result(param("found")),
        right: Term::Constant(fx.second.into()),
    }]);
    q.results.insert(
        id("search"),
        ResultRequest {
            candidates: Some(&found),
            constraint: Some(&reject),
            ..Default::default()
        },
    );
    assert_eq!(q.plan(FULL), Ok(Answer::NoRoute));
    q.results.get_mut(&id("search")).unwrap().constraint = None;
    let Answer::Found(route, _) = q.plan(FULL).unwrap() else {
        panic!("missing search and take")
    };
    assert_eq!(route.cost, 2);
    assert_eq!(
        *route.steps[1].label.planned.inputs,
        [PlanArgument::ResultRef {
            step: StepId(0),
            result: param("found")
        }]
    );
    q.rules.push(rules::ban(&take));
    assert_eq!(q.plan(FULL), Ok(Answer::NoRoute));
    q.rules.clear();
    q.excluded.push(ground("take", fx.actor, &[fx.second]));
    assert_eq!(q.plan(FULL), Ok(Answer::NoRoute));
}

#[test]
fn payload_is_required_typed_and_part_of_the_excluded_action() {
    let say = schema(
        "say",
        vec![parameter("words", ValueSort::Text, ParameterMode::Input)],
        vec![],
        vec![],
        Gate::Open,
        Resolution::Deterministic,
    );
    let fx = fixture_with(vec![say]);
    let guest = Verdict::guest();
    let node = observed(&fx);
    let mut q = request(&fx, &node, &guest);
    let missing = PartialAction::new(id("say"), vec![]);
    let say = |v| PartialAction::new(id("say"), vec![ParameterBinding::new(param("words"), v)]);
    let bad = say(fx.first.into());
    for a in [&missing, &bad] {
        q.goal = perform(a, &fx.always);
        assert!(matches!(q.plan(FULL), Err(PlanError::InvalidGoal(_))));
    }
    let hello = say(Value::text("hello"));
    q.goal = perform(&hello, &fx.always);
    q.excluded
        .push(Action::new(id("say"), fx.actor, vec![Value::text("bye")]));
    let Answer::Found(route, _) = q.plan(FULL).unwrap() else {
        panic!("missing say")
    };
    assert_eq!(*route.steps[0].label.payload, [Value::text("hello")]);
    assert_eq!(route.steps[0].action.inputs(), &[Value::text("hello")]);
    let bye = say(Value::text("bye"));
    q.rules.push(rules::ban(&bye));
    assert!(matches!(q.plan(FULL), Ok(Answer::Found(..))));
    for action in [&missing, &hello] {
        q.rules = vec![rules::ban(action)];
        assert_eq!(q.plan(FULL), Ok(Answer::NoRoute));
    }
    let words = Formula::all(vec![Condition::Distinct {
        left: Term::Input(param("words")),
        right: Term::Constant(Value::text("bye")),
    }]);
    q.rules[0].condition = Some(&words);
    assert!(matches!(q.plan(FULL), Err(PlanError::InvalidRule { .. })));
    q.rules.clear();
    q.excluded.push(route.steps[0].action.clone());
    assert_eq!(q.plan(FULL), Ok(Answer::NoRoute));
}

#[test]
fn only_the_requested_schema_can_use_payloads_and_still_checks_its_guards() {
    let mut fx = fixture();
    let future = EntityId(fx.world.next_id());
    let guard = Guard::new(
        Formula::all(vec![Condition::Distinct {
            left: Term::Actor,
            right: Term::Constant(future.into()),
        }]),
        "reserved",
    );
    let input = |name, sort, slot| Parameter::new(param(name), name, sort, Some(slot)).unwrap();
    let label = |name, guards| {
        schema(
            name,
            vec![
                input("title", ValueSort::Text, 0),
                input("item", ValueSort::Entity, 1),
                input("body", ValueSort::Text, 2),
            ],
            guards,
            vec![],
            Gate::Open,
            Resolution::Deterministic,
        )
    };
    fx.registry = registry(
        &fx.world,
        StateRegistry::new(),
        vec![label("write", vec![]), label("copy", vec![guard])],
    );
    let guest = Verdict::guest();
    let root = Node::new(&fx.world);
    let mut q = request(&fx, &root, &guest);
    assert_eq!(
        q.plan(FULL),
        Ok(Answer::Found(x1::Route::default(), Stop::Empty))
    );
    let title = ParameterBinding::new(param("title"), Value::text("a"));
    let body = ParameterBinding::new(param("body"), Value::text("b"));
    let write = PartialAction::new(id("write"), vec![body.clone(), title.clone()]);
    q.goal = perform(&write, &fx.always);
    q.known.insert((id("write"), param("item")), vec![fx.first]);
    let Answer::Found(route, _) = q.plan(FULL).unwrap() else {
        panic!("missing write")
    };
    let step = &route.steps[0];
    assert_eq!(*step.label.payload, [Value::text("a"), Value::text("b")]);
    assert_eq!(
        step.action.inputs(),
        &[Value::text("a"), fx.first.into(), Value::text("b")]
    );

    q.horizon = 0;
    let copy = PartialAction::new(id("copy"), vec![body, title.clone()]);
    q.goal = perform(&copy, &fx.always);
    assert_eq!(q.plan(FULL), Err(PlanError::NamedAboveFrontier(future)));
    q.policy.deterministic = false;
    let missing = PartialAction::new(id("copy"), vec![title]);
    q.goal = perform(&missing, &fx.always);
    assert!(matches!(q.plan(FULL), Err(PlanError::InvalidGoal(_))));
}

fn registry(
    world: &World,
    state: StateRegistry,
    schemas: Vec<AffordanceSchema>,
) -> AffordanceRegistry {
    let mut builder = AffordanceRegistryBuilder::new(state);
    for schema in schemas {
        builder
            .register(schema, |_, _| {
                HandlerOutcome::committed(ActionResults::empty())
            })
            .unwrap();
    }
    builder.build(world).unwrap()
}

fn level(label: &str) -> GaugeRegionId {
    GaugeRegionId::new(label).unwrap()
}

fn health() -> StateRegistry {
    let mut state = StateRegistry::new();
    state
        .register_gauge(
            "health".into(),
            GaugeKind::Measure,
            ["low", "mid", "high"].map(level),
            |_, _| Ok(Some(level("low"))),
        )
        .unwrap();
    state
}

fn healing() -> Fixture {
    let mut fx = fixture();
    let heal = |name| {
        schema(
            name,
            vec![],
            vec![],
            vec![Effect::ShiftGauge {
                entity: Term::Actor,
                gauge: "health".into(),
                direction: GaugeDirection::Up,
            }],
            Gate::Open,
            Resolution::Deterministic,
        )
    };
    fx.registry = registry(&fx.world, health(), vec![heal("first"), heal("second")]);
    fx.always = Formula::all(vec![Condition::Gauge {
        entity: Term::Actor,
        gauge: "health".into(),
        test: GaugeTest::AtLeast(level("mid")),
    }]);
    fx
}

struct PreferMid<'a>(&'a Fixture);
impl PreferMid<'_> {
    fn mid(&self, p: &Point<'_>) -> bool {
        p.node
            .gauge(self.0.registry.state(), &"health".into(), self.0.actor)
            .unwrap()
            == Some(level("mid"))
    }
}
impl Costs for PreferMid<'_> {
    fn weight(
        &self,
        _: &Node<'_>,
        _: &[x1::Step],
        label: &x1::Label,
        before: &Point<'_>,
        after: &Point<'_>,
    ) -> Result<u64, String> {
        assert!(!self.mid(before));
        Ok(if label.planned.affordance == id("second") {
            1
        } else if self.mid(after) {
            9
        } else {
            4
        })
    }
    fn steps_remaining(&self, prefix: &[x1::Step], p: &Point<'_>) -> Result<u64, String> {
        Ok(
            if prefix
                .first()
                .is_some_and(|s| s.label.planned.affordance == id("second"))
            {
                100
            } else if self.mid(p) {
                0
            } else {
                10
            },
        )
    }
}

#[test]
fn duplicate_plan_can_improve_the_price_without_using_the_cap() {
    let fx = healing();
    let root = Node::observed(&fx.world, fx.registry.state(), &mut Meter::new(10)).unwrap();
    let guest = Verdict::guest();
    let mut q = request(&fx, &root, &guest);
    let costs = PreferMid(&fx);
    q.costs = &costs;
    let check = |q: &x1::Query<'_>, limits, price, why| {
        let Answer::Found(route, stop) = q.plan(limits).unwrap() else {
            panic!("missing heal")
        };
        assert_eq!((route.cost, stop), (price, why));
        assert_eq!(route.predictions.len(), 1);
        let state = fx.registry.state();
        let mut meter = Meter::new(10000);
        let action = &route.steps[0].action;
        let schema = fx.registry.schema(action.affordance()).unwrap();
        let children = state.successors(&root, schema, action, &mut meter).unwrap();
        assert_eq!(children.len(), 2);
        let mut cache = musce_action::state::Retention::new(state, &root);
        let mid = cache.capture(&children[0].node, &mut meter).unwrap();
        let high = cache.capture(&children[1].node, &mut meter).unwrap();
        assert_ne!(mid, high);
        assert_eq!(
            route.predictions[0].observation,
            if price == 4 { high } else { mid }
        );
    };
    q.max_plans = NonZeroUsize::new(1);
    check(
        &q,
        Limits {
            improvement: 0,
            ..FULL
        },
        9,
        Stop::Cap,
    );
    q.max_plans = None;
    let second = PartialAction::new(id("second"), vec![]);
    q.rules = vec![rules::ban(&second)];
    check(&q, FULL, 4, Stop::Empty);
    q.rules.clear();
    q.max_plans = NonZeroUsize::new(2);
    check(
        &q,
        Limits {
            improvement: 0,
            ..FULL
        },
        9,
        Stop::Improvement,
    );
    check(&q, FULL, 1, Stop::Cap);
    q.max_plans = None;
    check(&q, FULL, 1, Stop::Bound);
    q.default_step_cost = u64::MAX;
    assert_eq!(q.plan(FULL), Err(PlanError::RankOverflow));
}

#[test]
fn template_link_pins_a_newborn_and_its_defaults_feed_the_next_step() {
    for gap in [0, 3] {
        let mut fx = fixture();
        for _ in 0..gap {
            let e = fx.world.spawn(EntityBuilder::new()).unwrap();
            fx.world.despawn(e);
        }
        let mut state = health();
        state.register_relation::<Containment>().unwrap();
        state
            .register_component::<RelTarget<Containment>>()
            .unwrap();
        let book = TemplateId::new("book").unwrap();
        state
            .register_template(
                book.clone(),
                EntityTemplate::new()
                    .link::<Containment>(fx.actor)
                    .opaque("health".into(), level("high")),
            )
            .unwrap();
        let make = AffordanceSchema::new(
            id("make"),
            "make",
            vec![parameter("book", ValueSort::Entity, ParameterMode::Result)],
            vec![],
            Contract {
                intent: Clauses {
                    roles: vec![param("book")],
                    effects: vec![
                        Effect::Create {
                            result: param("book"),
                        },
                        Effect::SetComponent {
                            entity: Term::Result(param("book")),
                            component: ComponentId::new(Containment::TARGET_TAG).unwrap(),
                        },
                    ],
                },
                templates: vec![(param("book"), book)],
                ..Contract::default()
            },
            Gate::Open,
            Resolution::Deterministic,
        );
        let read = schema(
            "read",
            vec![parameter("what", ValueSort::Entity, ParameterMode::Input)],
            vec![Guard::new(
                Formula::all(vec![
                    Condition::Gauge {
                        entity: Term::Input(param("what")),
                        gauge: "health".into(),
                        test: GaugeTest::Is(level("high")),
                    },
                    Condition::RelationTarget {
                        source: Term::Input(param("what")),
                        relation: containment(),
                        target: OptionalEntity::Is(Term::Actor),
                    },
                ]),
                "missing book",
            )],
            vec![],
            Gate::Open,
            Resolution::Deterministic,
        );
        fx.registry = registry(&fx.world, state, vec![make, read]);
        let guest = Verdict::guest();
        let root = Node::observed(&fx.world, fx.registry.state(), &mut Meter::new(10)).unwrap();
        let action = PartialAction::new(id("read"), vec![]);
        let mut q = request(&fx, &root, &guest);
        q.goal = perform(&action, &fx.always);
        q.horizon = 2;
        let Answer::Found(route, _) = q.plan(FULL).unwrap() else {
            panic!("missing read")
        };
        assert_eq!(route.cost, 2);
        assert_eq!(route.predictions.len(), 2);
        for p in &route.predictions {
            assert_eq!(
                p.bindings.get(StepId(0), &param("book")),
                Some(EntityId(root.frontier()))
            );
            assert_eq!(p.observation.frontier(), root.frontier() + 1);
        }
        assert_eq!(
            route.steps[1].action.inputs(),
            &[Value::Entity(EntityId(root.frontier()))]
        );
        assert_eq!(
            *route.steps[1].label.planned.inputs,
            [PlanArgument::ResultRef {
                step: StepId(0),
                result: param("book")
            }]
        );
    }
}

#[test]
fn improvement_errors_replace_a_published_answer() {
    struct Failing;
    impl Costs for Failing {
        fn weight(
            &self,
            _: &Node<'_>,
            prefix: &[x1::Step],
            label: &x1::Label,
            _: &Point<'_>,
            _: &Point<'_>,
        ) -> Result<u64, String> {
            if prefix.is_empty() {
                Ok(u64::from(label.planned.affordance == id("take")))
            } else {
                Err("second step".into())
            }
        }
        fn steps_remaining(&self, prefix: &[x1::Step], _: &Point<'_>) -> Result<u64, String> {
            Ok(
                if prefix
                    .first()
                    .is_some_and(|s| s.label.planned.affordance == id("take"))
                {
                    0
                } else {
                    10
                },
            )
        }
    }
    let fx = fixture();
    let node = observed(&fx);
    let guest = Verdict::guest();
    let take = PartialAction::new(id("take"), vec![]);
    let mut q = request(&fx, &node, &guest);
    q.goal = perform(&take, &fx.always);
    q.horizon = 2;
    q.known.insert((id("take"), param("item")), vec![fx.first]);
    q.costs = &Failing;
    assert!(matches!(
        q.plan(Limits {
            improvement: 0,
            ..FULL
        }),
        Ok(Answer::Found(_, Stop::Improvement))
    ));
    assert_eq!(q.plan(FULL), Err(PlanError::Callback("second step".into())));
}

#[test]
fn only_supplied_registered_symbols_enter_terminal_labels() {
    use musce_action::schema::{SymbolDomainId, SymbolId, SymbolValue};
    let mut fx = fixture();
    let mut state = StateRegistry::new();
    let domain = SymbolDomainId::new("tone").unwrap();
    let quiet = SymbolId::new("quiet").unwrap();
    state
        .register_symbol_domain(domain.clone(), vec![quiet.clone()])
        .unwrap();
    let say = schema(
        "say",
        vec![parameter(
            "tone",
            ValueSort::Symbol(domain.clone()),
            ParameterMode::Input,
        )],
        vec![],
        vec![Effect::Destroy {
            entity: Term::Actor,
        }],
        Gate::Open,
        Resolution::Deterministic,
    );
    fx.registry = registry(&fx.world, state, vec![say]);
    let root = Node::new(&fx.world);
    let guest = Verdict::guest();
    let mut q = request(&fx, &root, &guest);
    let gone = Formula::all(vec![Condition::Exists {
        entity: Term::Actor,
        exists: false,
    }]);
    q.goal = Goal::State(&gone);
    assert_eq!(q.plan(FULL), Ok(Answer::NoRoute));
    let symbol = |s| Value::Symbol(SymbolValue::new(domain.clone(), s));
    let action = |s| {
        PartialAction::new(
            id("say"),
            vec![ParameterBinding::new(param("tone"), symbol(s))],
        )
    };
    let bad = action(SymbolId::new("loud").unwrap());
    q.goal = perform(&bad, &fx.always);
    assert!(matches!(q.plan(FULL), Err(PlanError::InvalidGoal(_))));
    let good = action(quiet.clone());
    q.goal = perform(&good, &fx.always);
    let Answer::Found(route, _) = q.plan(FULL).unwrap() else {
        panic!("missing symbol")
    };
    assert_eq!(*route.steps[0].label.payload, [symbol(quiet)]);
    q.rules.push(rules::ban(&good));
    assert_eq!(q.plan(FULL), Ok(Answer::NoRoute));
    q.rules.push(rules::ban(&bad));
    assert!(matches!(
        q.plan(FULL),
        Err(PlanError::InvalidRule { index: 1, .. })
    ));
}

#[test]
fn named_ids_are_checked_even_when_the_state_goal_holds() {
    let fx = fixture();
    let guest = Verdict::guest();
    let node = Node::new(&fx.world);
    let future = EntityId(node.frontier());
    let mut q = request(&fx, &node, &guest);
    let known = [future];
    q.results.insert(
        id("make"),
        ResultRequest {
            known: &known,
            ..Default::default()
        },
    );
    assert_eq!(q.plan(FULL), Err(PlanError::NamedAboveFrontier(future)));
    q.results.clear();
    let take = PartialAction::new(
        id("take"),
        vec![ParameterBinding::new(param("item"), future.into())],
    );
    q.goal = perform(&take, &fx.always);
    assert_eq!(q.plan(FULL), Err(PlanError::NamedAboveFrontier(future)));
}

#[test]
fn a_valid_request_cannot_bypass_the_gate_or_resolution_policy() {
    let fx = fixture();
    let guest = Verdict::guest();
    let root = Node::new(&fx.world);
    let mut q = request(&fx, &root, &guest);
    let locked = PartialAction::new(id("locked"), vec![]);
    q.goal = perform(&locked, &fx.always);
    q.known
        .insert((id("locked"), param("item")), vec![fx.first]);
    assert_eq!(q.plan(FULL), Ok(Answer::NoRoute));
    let action = PartialAction::new(id("make"), vec![]);
    q.goal = perform(&action, &fx.always);
    q.policy.deterministic = false;
    assert_eq!(q.plan(FULL), Ok(Answer::NoRoute));
}

#[test]
fn known_and_reference_to_the_same_item_count_as_two_plans() {
    struct PreferKnown;
    impl Costs for PreferKnown {
        fn weight(
            &self,
            _: &Node<'_>,
            _: &[x1::Step],
            label: &x1::Label,
            _: &Point<'_>,
            _: &Point<'_>,
        ) -> Result<u64, String> {
            Ok(match label.planned.inputs.first() {
                Some(PlanArgument::Known(_)) => 3,
                Some(PlanArgument::ResultRef { .. }) => 1,
                None => 0,
            })
        }
        fn steps_remaining(&self, prefix: &[x1::Step], _: &Point<'_>) -> Result<u64, String> {
            Ok(
                if prefix.last().is_some_and(|s| {
                    matches!(
                        s.label.planned.inputs.first(),
                        Some(PlanArgument::ResultRef { .. })
                    )
                }) {
                    10
                } else {
                    0
                },
            )
        }
    }
    let find = schema(
        "find",
        vec![parameter("item", ValueSort::Entity, ParameterMode::Result)],
        vec![],
        vec![],
        Gate::Open,
        Resolution::Deterministic,
    );
    let mut fx = fixture();
    let take = fx.registry.schema(&id("take")).unwrap().clone();
    fx.registry = registry(&fx.world, StateRegistry::new(), vec![find, take]);
    let guest = Verdict::guest();
    let node = Node::new(&fx.world);
    let goal = PartialAction::new(id("take"), vec![]);
    let mut q = request(&fx, &node, &guest);
    q.goal = perform(&goal, &fx.always);
    q.horizon = 2;
    q.costs = &PreferKnown;
    q.known.insert((id("take"), param("item")), vec![fx.first]);
    let found = Found(fx.first);
    q.results.insert(
        id("find"),
        ResultRequest {
            candidates: Some(&found),
            ..Default::default()
        },
    );
    q.max_plans = NonZeroUsize::new(2);
    let Answer::Found(first, Stop::Cap) = q.plan(FULL).unwrap() else {
        panic!("two known plans")
    };
    assert_eq!(first.cost, 3);
    assert_eq!(first.steps.len(), 1);
    q.max_plans = NonZeroUsize::new(3);
    let Answer::Found(best, Stop::Cap) = q.plan(FULL).unwrap() else {
        panic!("missing reference")
    };
    assert_eq!(best.cost, 1);
    assert_eq!(best.steps[1].action, first.steps[0].action);
    assert!(matches!(
        best.steps[1].label.planned.inputs[0],
        PlanArgument::ResultRef { .. }
    ));
}

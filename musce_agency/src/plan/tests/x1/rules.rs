use super::*;

pub(super) fn ban(action: &PartialAction) -> x1::Rule<'_> {
    x1::Rule {
        action,
        condition: None,
        witnesses: WitnessDomain::Live,
    }
}

fn check() -> Formula {
    Formula::all(vec![Condition::Gauge {
        entity: Term::Actor,
        gauge: "health".into(),
        test: GaugeTest::AtLeast(level("low")),
    }])
}

fn probe(guards: Vec<Guard>, gate: Gate) -> Fixture {
    let mut fx = fixture();
    let mut state = StateRegistry::new();
    state
        .register_gauge(
            "health".into(),
            GaugeKind::Measure,
            [level("low")],
            |_, _| Err(EvaluationError::Reader("boom".into())),
        )
        .unwrap();
    let probe = schema(
        "probe",
        vec![parameter("item", ValueSort::Entity, ParameterMode::Input)],
        guards,
        vec![],
        gate,
        Resolution::Deterministic,
    );
    fx.registry = registry(&fx.world, state, vec![probe]);
    fx
}

fn item(name: &str, e: EntityId) -> PartialAction {
    PartialAction::new(
        id(name),
        vec![ParameterBinding::new(param("item"), e.into())],
    )
}

#[test]
fn binding_stops_before_the_first_guard_that_reads_a_gauge() {
    let impossible = Condition::RelationTarget {
        source: Term::Actor,
        relation: containment(),
        target: OptionalEntity::Is(Term::Input(param("item"))),
    };
    let mut mixed = check().conditions().to_vec();
    mixed.push(impossible.clone());
    let empty_prefix = Condition::Distinct {
        left: Term::Actor,
        right: Term::Actor,
    };
    mixed.push(empty_prefix.clone());
    for guards in [
        vec![Guard::new(Formula::all(mixed), "mixed")],
        vec![
            Guard::new(check(), "health"),
            Guard::new(Formula::all(vec![impossible, empty_prefix]), "missing"),
        ],
    ] {
        let fx = probe(guards, Gate::Open);
        let root = observed(&fx);
        let guest = Verdict::guest();
        let target = item("probe", fx.first);
        let mut q = request(&fx, &root, &guest);
        q.known.insert((id("probe"), param("item")), vec![fx.first]);
        q.goal = perform(&target, &fx.always);
        assert_eq!(
            q.plan(FULL),
            Err(PlanError::Evaluation(EvaluationError::Reader(
                "boom".into()
            )))
        );
    }
}

#[test]
fn exact_exclusions_precede_guard_reads_and_include_the_actor() {
    let fx = probe(vec![Guard::new(check(), "health")], Gate::Open);
    let root = Node::observed(&fx.world, fx.registry.state(), &mut Meter::new(1)).unwrap();
    let guest = Verdict::guest();
    let target = item("probe", fx.first);
    let mut q = request(&fx, &root, &guest);
    q.known.insert((id("probe"), param("item")), vec![fx.first]);
    q.goal = perform(&target, &fx.always);
    q.rules.push(ban(&target));
    q.excluded.push(ground("probe", fx.second, &[fx.first]));
    assert_eq!(
        q.plan(FULL),
        Err(PlanError::Evaluation(EvaluationError::Reader(
            "boom".into()
        )))
    );
    q.excluded.push(ground("probe", fx.actor, &[fx.first]));
    assert_eq!(q.plan(FULL), Ok(Answer::NoRoute));
}

#[test]
fn failed_guards_skip_rules() {
    let never = Formula::all(vec![Condition::Distinct {
        left: Term::Actor,
        right: Term::Actor,
    }]);
    let fx = probe(vec![Guard::new(never, "stop")], Gate::Open);
    let root = Node::observed(&fx.world, fx.registry.state(), &mut Meter::new(1)).unwrap();
    let guest = Verdict::guest();
    let target = item("probe", fx.first);
    let error = check();
    let mut q = request(&fx, &root, &guest);
    q.known.insert((id("probe"), param("item")), vec![fx.first]);
    q.goal = perform(&target, &fx.always);
    q.rules.push(x1::Rule {
        condition: Some(&error),
        ..ban(&target)
    });
    assert_eq!(q.plan(FULL), Ok(Answer::NoRoute));
}

#[test]
fn mismatches_and_first_match_skip_reads_before_perform() {
    let fx = probe(vec![], Gate::Open);
    let root = Node::observed(&fx.world, fx.registry.state(), &mut Meter::new(1)).unwrap();
    let guest = Verdict::guest();
    let target = item("probe", fx.first);
    let other = item("probe", fx.second);
    let any = PartialAction::new(id("probe"), vec![]);
    let error = check();
    let mut q = request(&fx, &root, &guest);
    q.goal = perform(&target, &error);
    q.rules = vec![
        x1::Rule {
            condition: Some(&error),
            ..ban(&other)
        },
        ban(&any),
        x1::Rule {
            condition: Some(&error),
            ..ban(&target)
        },
    ];
    assert_eq!(q.plan(FULL), Ok(Answer::NoRoute));
    q.known.insert((id("probe"), param("item")), vec![fx.first]);
    assert_eq!(q.plan(FULL), Ok(Answer::NoRoute));
    q.rules.swap(1, 2);
    q.goal = perform(&target, &fx.always);
    let failure = Err(PlanError::Evaluation(EvaluationError::Reader(
        "boom".into(),
    )));
    assert_eq!(q.plan(FULL), failure);
    let first = (1..500)
        .find(|&n| q.plan(Limits { search: n, ..FULL }) == failure)
        .unwrap();
    assert_eq!(
        q.plan(Limits {
            search: first - 1,
            ..FULL
        }),
        Ok(Answer::Exhausted(Stop::Search))
    );
    assert_eq!(
        q.plan(Limits {
            engine: first - 1,
            ..FULL
        }),
        Ok(Answer::Exhausted(Stop::Engine))
    );
}

#[test]
fn predecessor_can_change_whether_a_rule_matches() {
    let fx = fixture();
    let guest = Verdict::guest();
    let root = observed(&fx);
    let target = item("take", fx.first);
    let free = Formula::all(vec![Condition::RelationTarget {
        source: Term::Constant(fx.second.into()),
        relation: containment(),
        target: OptionalEntity::IsUnset,
    }]);
    let mut q = request(&fx, &root, &guest);
    q.goal = perform(&target, &fx.always);
    q.known
        .insert((id("take"), param("item")), vec![fx.first, fx.second]);
    q.rules.push(x1::Rule {
        condition: Some(&free),
        ..ban(&target)
    });
    assert_eq!(q.plan(FULL), Ok(Answer::NoRoute));
    q.horizon = 2;
    let Answer::Found(route, _) = q.plan(FULL).unwrap() else {
        panic!("missing route")
    };
    assert_eq!(route.cost, 2);
    assert_eq!(
        route.steps[0].action,
        ground("take", fx.actor, &[fx.second])
    );
    assert_eq!(route.steps[1].action, ground("take", fx.actor, &[fx.first]));
}

#[test]
fn rules_have_private_witness_domains_and_see_bound_inputs() {
    let fx = fixture();
    let root = observed(&fx);
    let guest = Verdict::guest();
    let target = item("take", fx.first);
    let local = LocalId::new("other").unwrap();
    let different = Formula::new(
        vec![Local::new(local.clone(), ValueSort::Entity)],
        vec![Condition::Distinct {
            left: Term::Local(local),
            right: Term::Input(param("item")),
        }],
    );
    let first = [fx.first, fx.dead];
    let second = [fx.second];
    let mut q = request(&fx, &root, &guest);
    q.goal = perform(&target, &fx.always);
    q.witness = WitnessDomain::LiveKnown(&[]);
    q.known.insert((id("take"), param("item")), vec![fx.first]);
    q.rules.push(x1::Rule {
        action: &target,
        condition: Some(&different),
        witnesses: WitnessDomain::LiveKnown(&first),
    });
    assert!(matches!(q.plan(FULL), Ok(Answer::Found(..))));
    q.rules[0].witnesses = WitnessDomain::LiveKnown(&second);
    assert_eq!(q.plan(FULL), Ok(Answer::NoRoute));
}

#[test]
fn validate_even_unused_rules_and_masks_before_root_success() {
    let fx = fixture();
    let guest = Verdict::guest();
    let root = Node::new(&fx.world);
    let future = EntityId(root.frontier());
    let mask = [future];
    let target = item("take", fx.first);
    let mut q = request(&fx, &root, &guest);
    q.horizon = 0;
    q.policy.deterministic = false;
    let unknown = PartialAction::new(id("unknown"), vec![]);
    q.rules.push(ban(&unknown));
    assert_eq!(
        q.plan(Limits { search: 2, ..FULL }),
        Ok(Answer::Exhausted(Stop::Search))
    );
    assert_eq!(
        q.plan(Limits { search: 3, ..FULL }),
        Err(PlanError::UnknownAffordance(id("unknown")))
    );
    let binding = ParameterBinding::new(param("item"), fx.first.into());
    let bad = [
        PartialAction::new(id("take"), vec![binding.clone(), binding]),
        PartialAction::new(
            id("take"),
            vec![ParameterBinding::new(param("item"), Value::text("bad"))],
        ),
        PartialAction::new(
            id("make"),
            vec![ParameterBinding::new(param("made"), fx.first.into())],
        ),
        item("unpack", fx.first),
    ];
    for action in &bad {
        q.rules = vec![ban(&target), ban(action)];
        assert!(matches!(
            q.plan(FULL),
            Err(PlanError::InvalidRule { index: 1, .. })
        ));
    }
    let make = PartialAction::new(id("make"), vec![]);
    let result = Formula::all(vec![Condition::Exists {
        entity: Term::Result(param("made")),
        exists: true,
    }]);
    q.rules = vec![x1::Rule {
        condition: Some(&result),
        ..ban(&make)
    }];
    assert!(matches!(
        q.plan(FULL),
        Err(PlanError::InvalidRule { index: 0, .. })
    ));
    let named = item("take", future);
    let condition = Formula::all(vec![Condition::Exists {
        entity: Term::Constant(future.into()),
        exists: true,
    }]);
    for rule in [
        ban(&named),
        x1::Rule {
            condition: Some(&condition),
            ..ban(&target)
        },
        x1::Rule {
            witnesses: WitnessDomain::LiveKnown(&mask),
            ..ban(&target)
        },
    ] {
        q.rules = vec![rule];
        assert_eq!(q.plan(FULL), Err(PlanError::NamedAboveFrontier(future)));
    }
}

#[test]
fn rejected_candidates_pay_only_through_the_first_rejection() {
    let cap = CapRegistry::new().register("probe");
    let fx = probe(vec![Guard::new(Formula::default(), "ok")], Gate::Cap(cap));
    let root = Node::new(&fx.world);
    let guest = Verdict::guest();
    let granted = Verdict::new([cap].into_iter().collect(), false);
    let any = PartialAction::new(id("probe"), vec![]);
    let work = |input, verdict: &Verdict| {
        let mut q = request(&fx, &root, verdict);
        q.goal = perform(&any, &fx.always);
        q.known.insert((id("probe"), param("item")), vec![input]);
        q.excluded = vec![
            ground("probe", fx.actor, &[fx.first]),
            ground("probe", fx.actor, &[fx.second]),
        ];
        q.rules = vec![ban(&any), ban(&any)];
        (1..500)
            .find(|&search| q.plan(Limits { search, ..FULL }) == Ok(Answer::NoRoute))
            .unwrap()
    };
    let dead = work(fx.dead, &guest);
    assert_eq!(work(fx.first, &guest), dead + 1);
    assert_eq!(work(fx.first, &granted), dead + 2);
    assert_eq!(work(fx.second, &granted), dead + 3);
    // Both exact actions miss. Pay for one empty guard and the first rule.
    assert_eq!(work(fx.actor, &granted), dead + 5);
}

#[test]
fn wide_rule_validates_by_id_and_compares_in_supplied_order() {
    const N: u16 = 128;
    let name = |i| param(&format!("p{i}"));
    let inputs = (0..N)
        .rev()
        .map(|i| {
            let sort = if i == 1 {
                ValueSort::Text
            } else {
                ValueSort::Entity
            };
            Parameter::new(name(i), "input", sort, Some(i)).unwrap()
        })
        .collect();
    let mut fx = fixture();
    let wide = schema(
        "wide",
        inputs,
        vec![],
        vec![],
        Gate::Open,
        Resolution::Deterministic,
    );
    fx.registry = registry(&fx.world, StateRegistry::new(), vec![wide]);
    let root = Node::new(&fx.world);
    let guest = Verdict::guest();
    let mut q = request(&fx, &root, &guest);
    let mut bindings: Vec<_> = (0..N)
        .map(|i| ParameterBinding::new(name(i), fx.first.into()))
        .collect();
    let words = ParameterBinding::new(name(1), Value::text("hi"));
    bindings[1] = words.clone();
    bindings[N as usize - 1] = ParameterBinding::new(name(N), fx.first.into());
    let invalid = PartialAction::new(id("wide"), bindings.clone());
    q.rules = vec![ban(&invalid)];
    // Actor, goal, schema, one lookup per binding and one name check per bound Entity.
    let last = 3 + u64::from(N) + u64::from(N - 2);
    assert_eq!(
        q.plan(Limits {
            search: last - 1,
            ..FULL
        }),
        Ok(Answer::Exhausted(Stop::Search))
    );
    assert!(matches!(
        q.plan(Limits {
            search: last,
            ..FULL
        }),
        Err(PlanError::InvalidRule { index: 0, .. })
    ));

    let any = PartialAction::new(id("wide"), vec![]);
    let request = PartialAction::new(id("wide"), vec![words]);
    q.goal = perform(&request, &fx.always);
    for i in (0..N).filter(|&i| i != 1) {
        q.known.insert((id("wide"), name(i)), vec![fx.first]);
    }
    q.rules.clear();
    let Answer::Found(route, _) = q.plan(FULL).unwrap() else {
        panic!("missing wide action")
    };
    assert_eq!(route.steps[0].action.inputs()[1], Value::text("hi"));
    bindings[N as usize - 1] = ParameterBinding::new(name(N - 1), fx.second.into());
    let late = PartialAction::new(id("wide"), bindings.clone());
    bindings.reverse();
    let early = PartialAction::new(id("wide"), bindings);
    let mut work = |pattern| {
        q.rules = vec![ban(pattern), ban(&any)];
        let mut lo = 0;
        let mut hi = 4096;
        while lo < hi {
            let search = (lo + hi) / 2;
            match q.plan(Limits { search, ..FULL }).unwrap() {
                Answer::Exhausted(Stop::Search) => lo = search + 1,
                Answer::NoRoute => hi = search,
                other => panic!("{other:?}"),
            }
        }
        assert!(lo < 4096);
        lo
    };
    assert_eq!(work(&late), work(&early) + u64::from(N - 1));
}

use super::*;

fn compare(q: &x1::Query<'_>, after: Option<&AffordanceId>) -> (Vec<x1::Step>, u64, u64) {
    let mut baseline = Meter::new(u64::MAX);
    let expected = q.expansion::<false>(after, &mut baseline).unwrap();
    let mut cut = Meter::new(u64::MAX);
    let actual = q.expansion::<true>(after, &mut cut).unwrap();
    assert_eq!(actual, expected);
    let work = u64::MAX - cut.remaining();
    assert_eq!(
        q.expansion::<true>(after, &mut Meter::new(work - 1)),
        Err(Abort::Exhausted)
    );
    let steps = actual
        .into_iter()
        .map(|(mut route, _)| route.steps.pop().unwrap())
        .collect();
    (steps, u64::MAX - baseline.remaining(), work)
}

fn input(name: &str, slot: u16) -> Parameter {
    Parameter::new(param(name), name, ValueSort::Entity, Some(slot)).unwrap()
}

fn term(name: &str) -> Term {
    Term::Input(param(name))
}

#[test]
fn cuts_save_work_on_rejected_prefixes_and_cost_work_on_survivors() {
    let mut fx = fixture();
    let pair = schema(
        "pair",
        vec![input("left", 0), input("right", 1)],
        vec![Guard::new(
            Formula::all(vec![Condition::Distinct {
                left: term("left"),
                right: Term::Actor,
            }]),
            "self",
        )],
        vec![],
        Gate::Open,
        Resolution::Deterministic,
    );
    fx.registry = registry(&fx.world, StateRegistry::new(), vec![pair]);
    let guest = Verdict::guest();
    let root = Node::new(&fx.world);
    let mut q = request(&fx, &root, &guest);
    q.known
        .insert((id("pair"), param("right")), vec![fx.second; 64]);
    for (left, count, saves) in [
        (vec![fx.actor; 16], 0, true),
        (vec![fx.actor, fx.first, fx.actor], 64, true),
        (vec![fx.first], 64, false),
    ] {
        q.known.insert((id("pair"), param("left")), left);
        let (steps, baseline, cut) = compare(&q, None);
        assert_eq!(steps.len(), count);
        if saves {
            assert!(cut < baseline);
        } else {
            assert!(cut > baseline);
        }
    }
}

#[test]
fn search_cuts_before_binding_owners_across_a_payload() {
    let mut fx = fixture();
    let show = schema(
        "show",
        vec![
            input("item", 0),
            Parameter::new(param("text"), "text", ValueSort::Text, Some(1)).unwrap(),
            input("owner", 2),
        ],
        vec![Guard::new(
            Formula::all(vec![Condition::Distinct {
                left: term("item"),
                right: Term::Actor,
            }]),
            "self",
        )],
        vec![],
        Gate::Open,
        Resolution::Deterministic,
    );
    fx.registry = registry(&fx.world, StateRegistry::new(), vec![show]);
    let guest = Verdict::guest();
    let node = observed(&fx);
    let target = PartialAction::new(
        id("show"),
        vec![ParameterBinding::new(param("text"), Value::text("note"))],
    );
    let mut q = request(&fx, &node, &guest);
    q.goal = perform(&target, &fx.always);
    q.known.insert((id("show"), param("item")), vec![fx.actor]);
    q.known
        .insert((id("show"), param("owner")), vec![fx.second; 64]);

    // Binding alone would exhaust the search during root expansion.
    let mut baseline = Meter::new(u64::MAX);
    assert!(
        q.expansion::<false>(None, &mut baseline)
            .unwrap()
            .is_empty()
    );
    let search = u64::MAX - baseline.remaining() - 1;
    assert_eq!(q.plan(Limits { search, ..FULL }), Ok(Answer::NoRoute));

    q.known.insert((id("show"), param("item")), vec![fx.first]);
    assert!(matches!(q.plan(FULL), Ok(Answer::Found(..))));
}

#[test]
fn empty_prefix_can_reject_before_the_first_slot() {
    let mut fx = fixture();
    let blocked = schema(
        "blocked",
        vec![input("item", 0)],
        vec![Guard::new(
            Formula::all(vec![Condition::Exists {
                entity: Term::Actor,
                exists: false,
            }]),
            "actor",
        )],
        vec![],
        Gate::Open,
        Resolution::Deterministic,
    );
    fx.registry = registry(&fx.world, StateRegistry::new(), vec![blocked]);
    let guest = Verdict::guest();
    let root = Node::new(&fx.world);
    let mut q = request(&fx, &root, &guest);
    q.known
        .insert((id("blocked"), param("item")), vec![fx.first; 32]);
    let (steps, baseline, cut) = compare(&q, None);
    assert!(steps.is_empty());
    assert!(cut < baseline);
}

#[test]
fn ordered_aliases_and_masked_locals_survive_backtracking_across_payloads() {
    let mut fx = fixture();
    let find = schema(
        "find",
        vec![parameter("found", ValueSort::Entity, ParameterMode::Result)],
        vec![],
        vec![],
        Gate::Open,
        Resolution::Deterministic,
    );
    let witness = LocalId::new("witness").unwrap();
    let show = schema(
        "show",
        vec![
            input("extra", 3),
            input("owner", 2),
            Parameter::new(param("text"), "text", ValueSort::Text, Some(1)).unwrap(),
            input("item", 0),
        ],
        vec![Guard::new(
            Formula::new(
                vec![Local::new(witness.clone(), ValueSort::Entity)],
                vec![
                    Condition::Distinct {
                        left: term("item"),
                        right: Term::Actor,
                    },
                    Condition::Distinct {
                        left: term("owner"),
                        right: term("item"),
                    },
                    Condition::Distinct {
                        left: Term::Local(witness),
                        right: term("owner"),
                    },
                ],
            ),
            "wrong owner",
        )],
        vec![],
        Gate::Open,
        Resolution::Deterministic,
    );
    fx.registry = registry(&fx.world, StateRegistry::new(), vec![find, show]);
    let guest = Verdict::guest();
    let node = Node::new(&fx.world);
    let target = PartialAction::new(
        id("show"),
        vec![ParameterBinding::new(param("text"), Value::text("note"))],
    );
    let found = Found(fx.first);
    let mut q = request(&fx, &node, &guest);
    q.goal = perform(&target, &fx.always);
    q.horizon = 2;
    q.results.insert(
        id("find"),
        ResultRequest {
            candidates: Some(&found),
            ..Default::default()
        },
    );
    q.known.insert(
        (id("show"), param("item")),
        vec![fx.actor, fx.first, fx.second, fx.first],
    );
    q.known
        .insert((id("show"), param("owner")), vec![fx.second]);
    q.known.insert((id("show"), param("extra")), vec![fx.actor]);
    let actor = [fx.actor];
    let first = [fx.first];
    for (mask, count) in [(&actor[..], 8), (&first[..], 6), (&[][..], 0)] {
        q.witness = WitnessDomain::LiveKnown(mask);
        let (steps, _, _) = compare(&q, Some(&id("find")));
        let shows: Vec<_> = steps
            .iter()
            .filter(|s| s.action.affordance() == &id("show"))
            .collect();
        assert_eq!(shows.len(), count);
        if count > 0 {
            assert_eq!(shows[0].action.inputs()[1], Value::text("note"));
            assert!(matches!(
                shows[count - 1].label.planned.inputs[0],
                PlanArgument::ResultRef { .. }
            ));
        }
    }

    // The only item and owner are the same reference across a payload gap.
    q.witness = WitnessDomain::Live;
    q.known.clear();
    q.known
        .insert((id("show"), param("extra")), vec![fx.actor; 64]);
    let (steps, baseline, cut) = compare(&q, Some(&id("find")));
    assert!(steps.iter().all(|s| s.action.affordance() != &id("show")));
    assert!(cut < baseline);
}

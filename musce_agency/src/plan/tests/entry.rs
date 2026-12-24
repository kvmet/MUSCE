//! D4.9's entry point: D4.1 validation and the named-below check run before
//! any goal truth is read.

use super::*;

fn plan(query: &Query<'_>) -> Planned<Option<Route>> {
    query.plan(&mut Meter::new(u64::MAX))
}

fn error(query: &Query<'_>) -> PlanError {
    match plan(query) {
        Err(Abort::Error(error)) => error,
        other => panic!("expected an error, got {other:?}"),
    }
}

fn above(fx: &Fixture) -> EntityId {
    EntityId(fx.world.next_id())
}

#[test]
fn a_valid_query_finds_a_route_where_its_search_does() {
    let fx = fixture();
    let guest = Verdict::guest();
    let query = query(&fx, &guest);
    let reference = query.search(&mut Meter::new(u64::MAX)).unwrap();
    assert!(reference.is_some());
    assert!(plan(&query).unwrap().is_some());
}

#[test]
fn an_invalid_goal_is_an_error_even_when_the_goal_holds() {
    let fx = fixture();
    let guest = Verdict::guest();
    let unknown = Formula::all(vec![Condition::ComponentPresent {
        entity: Term::Actor,
        component: ComponentId::new("missing").unwrap(),
        present: true,
    }]);
    let mut query = query(&fx, &guest);
    query.goal = &unknown;
    assert!(matches!(error(&query), PlanError::InvalidGoal(_)));
}

#[test]
fn a_gauge_goal_is_an_error() {
    let fx = fixture();
    let guest = Verdict::guest();
    let healthy = Formula::all(vec![Condition::Gauge {
        entity: Term::Actor,
        gauge: GaugeId::new("health"),
        test: musce_action::schema::GaugeTest::AtLeast(
            musce_action::schema::GaugeRegionId::new("any").unwrap(),
        ),
    }]);
    let mut query = query(&fx, &guest);
    query.goal = &healthy;
    assert!(matches!(error(&query), PlanError::InvalidGoal(_)));
}

#[test]
fn a_known_key_must_name_an_entity_input() {
    let say = schema(
        "say",
        vec![parameter("words", ValueSort::Text, ParameterMode::Input)],
        Vec::new(),
        Vec::new(),
        Gate::Open,
        Resolution::Deterministic,
    );
    let fx = fixture_with(vec![say]);
    let guest = Verdict::guest();
    for (affordance, input) in [
        ("take", "nope"),
        ("make", "made"),
        ("say", "words"),
        ("missing", "item"),
    ] {
        let mut query = query(&fx, &guest);
        query
            .known
            .insert((id(affordance), param(input)), vec![fx.first]);
        assert_eq!(
            error(&query),
            PlanError::InvalidKnown {
                affordance: id(affordance),
                input: param(input),
            }
        );
    }
}

#[test]
fn an_exclusion_must_be_a_well_typed_action() {
    let fx = fixture();
    let guest = Verdict::guest();
    let mut query = query(&fx, &guest);
    query.excluded = vec![ground("take", fx.actor, &[fx.dead])];
    assert!(plan(&query).is_ok(), "a dead input is a valid exclusion");
    for action in [
        ground("take", fx.actor, &[]),
        ground("missing", fx.actor, &[fx.first]),
    ] {
        query.excluded = vec![action.clone()];
        assert!(matches!(
            error(&query),
            PlanError::InvalidExclusion { action: excluded, .. } if excluded == action
        ));
    }
}

#[test]
fn every_named_identity_must_lie_below_the_frontier() {
    let fx = fixture();
    let guest = Verdict::guest();
    let named = above(&fx);
    let expected = PlanError::NamedAboveFrontier(named);

    let mut query = query(&fx, &guest);
    query.actor = named;
    assert_eq!(error(&query), expected, "actor");

    let mut query = self::query(&fx, &guest);
    query.known.insert((id("take"), param("item")), vec![named]);
    assert_eq!(error(&query), expected, "Known value");

    let witnesses = [named];
    let mut query = self::query(&fx, &guest);
    query.witness = WitnessDomain::LiveKnown(&witnesses);
    assert_eq!(error(&query), expected, "witness set");

    let mut query = self::query(&fx, &guest);
    query.excluded = vec![ground("take", fx.actor, &[named])];
    assert_eq!(error(&query), expected, "exclusion input");

    let mut query = self::query(&fx, &guest);
    query.excluded = vec![ground("take", named, &[fx.first])];
    assert_eq!(error(&query), expected, "exclusion actor");

    let goal = Formula::all(vec![Condition::Exists {
        entity: Term::Constant(Value::Entity(named)),
        exists: false,
    }]);
    let mut query = self::query(&fx, &guest);
    query.goal = &goal;
    assert_eq!(error(&query), expected, "goal constant");
}

/// A schema with no inputs whose guard names `named`.
fn naming(named: EntityId, resolution: Resolution) -> AffordanceSchema {
    schema(
        "name",
        Vec::new(),
        vec![Guard::new(
            Formula::all(vec![Condition::Exists {
                entity: Term::Constant(Value::Entity(named)),
                exists: false,
            }]),
            "named",
        )],
        Vec::new(),
        Gate::Open,
        resolution,
    )
}

#[test]
fn only_an_admitted_schema_names_identities() {
    let probe = fixture();
    let named = above(&probe);
    let guest = Verdict::guest();
    let fx = fixture_with(vec![naming(named, Resolution::Deterministic)]);
    assert_eq!(
        error(&query(&fx, &guest)),
        PlanError::NamedAboveFrontier(named)
    );
    let fx = fixture_with(vec![naming(named, Resolution::Opaque)]);
    assert!(plan(&query(&fx, &guest)).is_ok());
}

#[test]
fn an_effect_constant_is_named() {
    let probe = fixture();
    let named = above(&probe);
    let guest = Verdict::guest();
    let destroy = schema(
        "name",
        Vec::new(),
        Vec::new(),
        vec![Effect::Destroy {
            entity: Term::Constant(Value::Entity(named)),
        }],
        Gate::Open,
        Resolution::Deterministic,
    );
    let fx = fixture_with(vec![destroy]);
    assert_eq!(
        error(&query(&fx, &guest)),
        PlanError::NamedAboveFrontier(named)
    );
}

#[test]
fn validation_spends_the_shared_budget() {
    let fx = fixture();
    let guest = Verdict::guest();
    let unknown = Formula::all(vec![Condition::ComponentPresent {
        entity: Term::Actor,
        component: ComponentId::new("missing").unwrap(),
        present: true,
    }]);
    let mut query = query(&fx, &guest);
    query.goal = &unknown;
    assert_eq!(query.plan(&mut Meter::new(0)), Err(Abort::Exhausted));
}

#[test]
fn every_schema_walked_costs_budget() {
    let guest = Verdict::guest();
    let spent = |fx: &Fixture| {
        let mut meter = Meter::new(u64::MAX);
        query(fx, &guest).plan(&mut meter).unwrap();
        u64::MAX - meter.remaining()
    };
    let opaque = (0..4)
        .map(|at| {
            schema(
                &format!("opaque{at}"),
                Vec::new(),
                Vec::new(),
                Vec::new(),
                Gate::Open,
                Resolution::Opaque,
            )
        })
        .collect();
    assert!(spent(&fixture_with(opaque)) >= spent(&fixture()) + 4);
}

#[test]
fn only_schemas_that_create_every_result_supply_labels() {
    let result = |name| Parameter::new(param(name), name, ValueSort::Entity, None).unwrap();
    let fx = fixture_with(vec![
        schema(
            "find",
            vec![result("found")],
            vec![],
            vec![],
            Gate::Open,
            Resolution::Deterministic,
        ),
        schema(
            "repeated",
            vec![result("made"), result("found")],
            vec![],
            vec![
                Effect::Create {
                    result: param("made")
                };
                2
            ],
            Gate::Open,
            Resolution::Deterministic,
        ),
        schema(
            "mixed",
            vec![result("made"), result("found")],
            vec![],
            vec![Effect::Create {
                result: param("made"),
            }],
            Gate::Open,
            Resolution::Contested,
        ),
    ]);
    let guest = Verdict::guest();
    let labels = actions(&labels_at(&query(&fx, &guest), &Node::new(&fx.world)));
    assert!(labels.contains(&ground("make", fx.actor, &[])));
    for name in ["find", "mixed", "repeated"] {
        assert!(fx.registry.schema(&id(name)).is_some());
        assert!(!labels.contains(&ground(name, fx.actor, &[])));
    }
}

#[test]
fn layer_zero_excludes_intent_named_rows_and_gauge_assignments() {
    use musce_action::schema::{Clauses, Contract, GaugeRegionId, OutcomeId};
    let fx = fixture();
    let accepts = |contract| {
        let action = AffordanceSchema::new(
            id("act"),
            "act",
            vec![],
            vec![],
            contract,
            Gate::Open,
            Resolution::Deterministic,
        );
        admitted(fx.registry.state(), &action, BOTH)
    };
    assert!(accepts(Contract::default()));
    let mut contract = Contract::default();
    contract.intent.effects.push(Effect::ClearLocus {
        entity: Term::Actor,
    });
    assert!(!accepts(contract));
    let mut contract = Contract::default();
    contract
        .outcomes
        .push((OutcomeId::new("miss").unwrap(), Clauses::default()));
    assert!(!accepts(contract));
    for effect in [
        Effect::SetGauge {
            entity: Term::Actor,
            gauge: "health".into(),
            value: GaugeRegionId::new("low").unwrap(),
        },
        Effect::ClearGauge {
            entity: Term::Actor,
            gauge: "health".into(),
        },
    ] {
        let mut contract = Contract::default();
        contract.guarantees.effects.push(effect);
        assert!(!accepts(contract));
    }
}

#[test]
fn layer_zero_excludes_even_guaranteed_creations_with_a_template() {
    use musce_action::schema::{Clauses, Contract, TemplateId};
    use musce_action::state::EntityTemplate;

    let mut state = StateRegistry::new();
    let template = TemplateId::new("book").unwrap();
    state
        .register_template(template.clone(), EntityTemplate::new())
        .unwrap();
    let accepts = |templates| {
        let action = AffordanceSchema::new(
            id("make"),
            "make",
            vec![parameter("item", ValueSort::Entity, ParameterMode::Result)],
            vec![],
            Contract {
                guarantees: Clauses {
                    roles: vec![param("item")],
                    effects: vec![Effect::Create {
                        result: param("item"),
                    }],
                },
                templates,
                ..Contract::default()
            },
            Gate::Open,
            Resolution::Deterministic,
        );
        admitted(&state, &action, BOTH)
    };
    assert!(accepts(vec![]));
    assert!(!accepts(vec![(param("item"), template)]));
}

#[test]
fn search_binds_an_unknown_item_from_belief_for_take() {
    use musce_action::state::{
        CandidateContext, Candidates, Reading, ResultCandidates, ResultRequest, Slot, StateReads,
    };
    use std::ops::ControlFlow;
    struct Contents;
    impl ResultCandidates for Contents {
        fn candidates<'a>(&'a self, ctx: CandidateContext<'a>) -> Candidates<'a> {
            assert_eq!(ctx.role, &param("found"));
            assert_eq!(ctx.action.inputs(), &[Value::Entity(ctx.known[0])]);
            Box::new(
                ctx.before
                    .live()
                    .into_iter()
                    .filter(move |e| !ctx.known.contains(e))
                    .map(Ok),
            )
        }
    }
    let search = schema(
        "search",
        vec![
            parameter("chest", ValueSort::Entity, ParameterMode::Input),
            parameter("found", ValueSort::Entity, ParameterMode::Result),
        ],
        vec![],
        vec![],
        Gate::Open,
        Resolution::Deterministic,
    )
    .with_result_constraint(Formula::all(vec![Condition::RelationTarget {
        source: Term::Result(param("found")),
        relation: containment(),
        target: OptionalEntity::Is(Term::Input(param("chest"))),
    }]));
    let fx = fixture_with(vec![search]);
    let state = fx.registry.state();
    let (chest, item) = (fx.first, fx.second);
    let known = [chest, fx.actor];
    let search = fx.registry.schema(&id("search")).unwrap();
    assert!(!admitted(state, search, BOTH));
    let action = Action::new(search.id().clone(), fx.actor, vec![chest.into()]);
    let mut meter = Meter::new(1000);
    let root = Node::observed(&fx.world, state, &mut meter).unwrap();
    let mut mistaken = root.clone();
    let run = |node, meter: &mut Meter| {
        let mut out = Vec::new();
        let _ = state
            .visit_successors(
                node,
                search,
                &action,
                ResultRequest {
                    candidates: Some(&Contents),
                    known: &known,
                    witnesses: WitnessDomain::LiveKnown(&known),
                    constraint: None,
                },
                meter,
                |s, _| {
                    out.push(s);
                    ControlFlow::Continue(())
                },
            )
            .unwrap();
        out
    };
    assert!(run(&root, &mut meter).is_empty());
    mistaken
        .believe(
            state,
            Slot::Relation(item, containment()),
            Reading::Target(Some(chest)),
            &mut meter,
        )
        .unwrap();
    let mut out = run(&mistaken, &mut meter);
    assert_eq!(out.len(), 1);
    let step = out.pop().unwrap();
    let mut bindings = Bindings::default();
    bindings.record(StepId(0), &step.results);
    let found = resolve(
        &PlanArgument::ResultRef {
            step: StepId(0),
            result: param("found"),
        },
        &bindings,
    )
    .unwrap();
    assert_eq!(found, item);
    assert!(!known.contains(&found));
    let take = fx.registry.schema(&id("take")).unwrap();
    let action = Action::new(take.id().clone(), fx.actor, vec![found.into()]);
    let out = state
        .successors(&step.node, take, &action, &mut meter)
        .unwrap();
    assert_eq!(
        out[0].node.relation_target(state, &containment(), item),
        Ok(Some(fx.actor))
    );
    assert_eq!(fx.world.target_of::<Containment>(item), None);
}

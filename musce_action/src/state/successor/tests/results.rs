use super::*;
use crate::schema::{Clauses, Condition, Contract, Formula, GaugeRegionId, GaugeTest, OutcomeId};
use crate::state::{GaugeKind, ResultRequest};
use std::cell::Cell;

fn schema(roles: usize, effects: Vec<Effect>) -> AffordanceSchema {
    let parameters = (0..roles)
        .map(|p| Parameter::new(made(p), "result", ValueSort::Entity, None).unwrap())
        .collect::<Vec<_>>();
    AffordanceSchema::guaranteed(
        AffordanceId::new("find").unwrap(),
        "Find",
        parameters,
        vec![],
        effects,
        Gate::Open,
        Resolution::Deterministic,
    )
}

fn action(schema: &AffordanceSchema, fx: &Fixture) -> Action {
    Action::new(schema.id().clone(), fx.ids[0], vec![])
}

#[test]
fn polling_the_last_successor_still_costs_a_unit() {
    let fx = fixture([None; 3], [None; 3], false);
    let schema = schema(0, vec![]);
    let mut cursor = fx.state.successor_cursor(
        Node::new(&fx.world),
        &schema,
        action(&schema, &fx),
        ResultRequest::default(),
    );
    assert!(cursor.next(&mut Meter::new(100)).unwrap().is_some());
    assert!(matches!(
        cursor.next(&mut Meter::new(0)),
        Err(Abort::Exhausted)
    ));
    let mut last = Meter::new(1);
    assert!(cursor.next(&mut last).unwrap().is_none());
    assert_eq!(last.remaining(), 0);
}

struct Options(Vec<EntityId>);

impl ResultCandidates for Options {
    fn candidates<'a>(&'a self, ctx: CandidateContext<'a>) -> Candidates<'a> {
        Box::new(
            self.0
                .iter()
                .copied()
                .chain(
                    ctx.created
                        .bindings()
                        .values()
                        .map(|v| v.as_entity().unwrap()),
                )
                .map(Ok),
        )
    }
}

#[test]
fn mixed_bindings_allow_aliases_and_apply_both_filters_before_effects() {
    let fx = fixture([None; 3], [None; 3], false);
    let schema = schema(
        3,
        vec![
            Effect::Create { result: made(0) },
            Effect::Destroy {
                entity: Term::Result(made(1)),
            },
        ],
    )
    .with_result_constraint(Formula::all(vec![Condition::Exists {
        entity: Term::Result(made(1)),
        exists: true,
    }]));
    let request = Formula::all(vec![Condition::Exists {
        entity: Term::Result(made(2)),
        exists: false,
    }]);
    let [actor, other, _, dead, born, future] = fx.ids;
    let options = Options(vec![actor, other, actor, dead, future]);
    let root = Node::new(&fx.world);
    let mut pairs = Vec::new();
    let flow = fx
        .state
        .visit_successors(
            &root,
            &schema,
            &action(&schema, &fx),
            ResultRequest {
                candidates: Some(&options),
                constraint: Some(&request),
                ..Default::default()
            },
            &mut Meter::new(3000),
            |step, _| {
                let result = |i| step.results.bindings()[&made(i)].as_entity().unwrap();
                assert_eq!(result(0), born);
                assert!(step.node.contains(born));
                assert!(!step.node.contains(result(1)));
                pairs.push((result(1), result(2)));
                ControlFlow::Continue(())
            },
        )
        .unwrap();
    assert!(flow.is_continue());
    assert_eq!(
        pairs,
        [(actor, dead), (actor, born), (other, dead), (other, born)]
    );
}

#[test]
fn ordinary_domains_and_both_filters_survive_compaction() {
    use crate::schema::{Local, LocalId, OptionalEntity};
    use crate::state::WitnessDomain;

    struct Available;
    impl ResultCandidates for Available {
        fn candidates<'a>(&'a self, ctx: CandidateContext<'a>) -> Candidates<'a> {
            Box::new(
                ctx.before
                    .live()
                    .into_iter()
                    .chain(ctx.known.iter().copied())
                    .chain(
                        ctx.created
                            .bindings()
                            .values()
                            .map(|v| v.as_entity().unwrap()),
                    )
                    .map(Ok),
            )
        }
    }

    let fx = fixture([None; 3], [None; 3], false);
    let [actor, other, third, dead, ..] = fx.ids;
    let create = schema(3, vec![Effect::Create { result: made(0) }]);
    let owner = LocalId::new("owner").unwrap();
    let held = create.clone().with_result_constraint(Formula::new(
        vec![Local::new(owner.clone(), ValueSort::Entity)],
        vec![Condition::RelationTarget {
            source: Term::Result(made(1)),
            relation: rel(CONTAINMENT),
            target: OptionalEntity::Is(Term::Local(owner)),
        }],
    ));
    let absent = Formula::all(vec![Condition::Exists {
        entity: Term::Result(made(2)),
        exists: false,
    }]);

    for with_gap in [false, true] {
        let mut before = Node::new(&fx.world);
        if with_gap {
            let temporary = before.allocate(1).unwrap()[0];
            before.kill(temporary);
        }
        let earlier = before.allocate(1).unwrap()[0];
        before.set_relation(earlier, rel(CONTAINMENT), Some(actor));
        let newborn = EntityId(before.frontier());
        let pairs = |schema: &AffordanceSchema, constraint, witnesses: &[EntityId]| {
            let mut pairs = BTreeSet::new();
            let flow = fx
                .state
                .visit_successors(
                    &before,
                    schema,
                    &action(schema, &fx),
                    ResultRequest {
                        candidates: Some(&Available),
                        known: &[dead],
                        witnesses: WitnessDomain::LiveKnown(witnesses),
                        constraint,
                    },
                    &mut Meter::new(10000),
                    |step, _| {
                        let id = |i| step.results.bindings()[&made(i)].as_entity().unwrap();
                        assert_eq!(id(0), newborn);
                        pairs.insert((id(1), id(2)));
                        ControlFlow::Continue(())
                    },
                )
                .unwrap();
            assert!(flow.is_continue());
            pairs
        };
        let domain = [actor, other, third, dead, earlier, newborn];
        let all = domain.into_iter().flat_map(|a| domain.map(|b| (a, b)));
        assert_eq!(pairs(&create, None, &[actor]), all.collect());
        assert_eq!(
            pairs(&held, Some(&absent), &[actor]),
            BTreeSet::from([(earlier, dead), (earlier, newborn)])
        );
        assert!(pairs(&held, Some(&absent), &[other]).is_empty());
    }
}

#[test]
fn the_same_stream_can_lose_a_temporary_id_at_the_compact_frontier() {
    struct NextId;
    impl ResultCandidates for NextId {
        fn candidates<'a>(&'a self, ctx: CandidateContext<'a>) -> Candidates<'a> {
            Box::new(std::iter::once(Ok(EntityId(ctx.known[0].0 + 1))))
        }
    }

    let fx = fixture([None; 3], [None; 3], false);
    let compact = Node::new(&fx.world);
    let mut advanced = compact.clone();
    let temporary = advanced.allocate(1).unwrap()[0];
    advanced.kill(temporary);
    let find = schema(1, vec![]);
    let offered = |before| {
        fx.state
            .visit_successors(
                before,
                &find,
                &action(&find, &fx),
                ResultRequest {
                    candidates: Some(&NextId),
                    known: &[fx.ids[3]],
                    ..Default::default()
                },
                &mut Meter::new(100),
                |step, _| {
                    assert_eq!(step.results.bindings()[&made(0)], Value::Entity(temporary));
                    ControlFlow::Break(())
                },
            )
            .unwrap()
            .is_break()
    };
    assert!(offered(&advanced));
    assert!(!offered(&compact));
}

#[test]
fn two_ordinary_roles_can_share_an_identity_unless_the_filter_disallows_it() {
    let fx = fixture([None; 3], [None; 3], false);
    let schema = schema(2, vec![]);
    let options = Options(fx.ids[..2].to_vec());
    let distinct = Formula::all(vec![Condition::Distinct {
        left: Term::Result(made(0)),
        right: Term::Result(made(1)),
    }]);
    for (constraint, expected) in [(None, 4), (Some(&distinct), 2)] {
        let mut count = 0;
        let _ = fx
            .state
            .visit_successors(
                &Node::new(&fx.world),
                &schema,
                &action(&schema, &fx),
                ResultRequest {
                    candidates: Some(&options),
                    constraint,
                    ..Default::default()
                },
                &mut Meter::new(500),
                |step, _| {
                    if constraint.is_some() {
                        assert_ne!(
                            step.results.bindings()[&made(0)],
                            step.results.bindings()[&made(1)]
                        );
                    }
                    count += 1;
                    ControlFlow::Continue(())
                },
            )
            .unwrap();
        assert_eq!(count, expected);
    }
}

#[test]
fn an_inactive_result_is_invalid_even_without_candidates() {
    let fx = fixture([None; 3], [None; 3], false);
    let schema = AffordanceSchema::new(
        AffordanceId::new("find").unwrap(),
        "Find",
        schema(2, vec![]).parameters().to_vec(),
        vec![],
        Contract {
            intent: Clauses {
                roles: vec![made(0)],
                effects: vec![],
            },
            outcomes: vec![(
                OutcomeId::new("other").unwrap(),
                Clauses {
                    roles: vec![made(1)],
                    effects: vec![],
                },
            )],
            ..Default::default()
        },
        Gate::Open,
        Resolution::Contested,
    );
    let invalid = Formula::all(vec![Condition::Exists {
        entity: Term::Result(made(1)),
        exists: true,
    }]);
    let run = fx.state.visit_successors(
        &Node::new(&fx.world),
        &schema,
        &action(&schema, &fx),
        ResultRequest {
            constraint: Some(&invalid),
            ..Default::default()
        },
        &mut Meter::new(100),
        |_, _| panic!("invalid result"),
    );
    assert!(matches!(
        run,
        Err(Abort::Error(SuccessorError::Evaluation(
            EvaluationError::InvalidFormula(_)
        )))
    ));
}

struct Stream(Cell<usize>);

impl ResultCandidates for Stream {
    fn candidates<'a>(&'a self, ctx: CandidateContext<'a>) -> Candidates<'a> {
        let values = [
            Ok(ctx.action.actor()),
            Ok(ctx.action.actor()),
            Err(EvaluationError::Reader("provider".into())),
        ];
        Box::new(values.into_iter().inspect(|_| self.0.set(self.0.get() + 1)))
    }
}

#[test]
fn stopping_inside_a_shift_leaves_later_readings_and_candidates_untouched() {
    let mut fx = fixture([None; 3], [None; 3], false);
    let region = |id| GaugeRegionId::new(id).unwrap();
    fx.state
        .register_gauge(
            "level".into(),
            GaugeKind::Measure,
            ["low", "mid", "high"].map(region),
            |_, _| Ok(Some(GaugeRegionId::new("low").unwrap())),
        )
        .unwrap();
    let schema = schema(
        1,
        vec![Effect::ShiftGauge {
            entity: Term::Result(made(0)),
            gauge: "level".into(),
            direction: GaugeDirection::Up,
        }],
    )
    .with_result_constraint(Formula::all(vec![Condition::Gauge {
        entity: Term::Result(made(0)),
        gauge: "level".into(),
        test: GaugeTest::Is(region("low")),
    }]));
    let root = Node::observed(&fx.world, &fx.state, &mut Meter::new(1)).unwrap();
    let stream = Stream(Cell::new(0));
    let run = |budget, stop| {
        stream.0.set(0);
        let mut meter = Meter::new(budget);
        let mut seen = vec![];
        let result = fx.state.visit_successors(
            &root,
            &schema,
            &action(&schema, &fx),
            ResultRequest {
                candidates: Some(&stream),
                ..Default::default()
            },
            &mut meter,
            |step, _| {
                seen.push(
                    step.node
                        .gauge(&fx.state, &"level".into(), fx.ids[0])
                        .unwrap()
                        .unwrap(),
                );
                if stop {
                    ControlFlow::Break(())
                } else {
                    ControlFlow::Continue(())
                }
            },
        );
        (result, seen, budget - meter.remaining())
    };
    let (flow, seen, first) = run(500, true);
    assert_eq!(flow, Ok(ControlFlow::Break(())));
    assert_eq!(seen, [region("mid")]);
    assert_eq!(stream.0.get(), 1);
    assert_eq!(run(first, false).0, Err(Abort::Exhausted));
    assert_eq!(stream.0.get(), 1);
    let (flow, seen, _) = run(500, false);
    assert_eq!(seen, [region("mid"), region("high")]);
    assert_eq!(stream.0.get(), 3);
    assert_eq!(
        flow,
        Err(Abort::Error(SuccessorError::Evaluation(
            EvaluationError::Reader("provider".into())
        )))
    );
}

#[test]
fn duplicate_and_rejected_candidates_consume_budget() {
    let fx = fixture([None; 3], [None; 3], false);
    let schema =
        schema(1, vec![]).with_result_constraint(Formula::all(vec![Condition::Distinct {
            left: Term::Actor,
            right: Term::Result(made(0)),
        }]));
    let options = Options(vec![fx.ids[0]; 100]);
    let run = |budget| {
        fx.state.visit_successors(
            &Node::new(&fx.world),
            &schema,
            &action(&schema, &fx),
            ResultRequest {
                candidates: Some(&options),
                ..Default::default()
            },
            &mut Meter::new(budget),
            |_, _| panic!("rejected"),
        )
    };
    assert_eq!(run(50), Err(Abort::Exhausted));
    assert_eq!(run(500), Ok(ControlFlow::Continue(())));
}

#[test]
fn a_prediction_filter_requires_an_ordinary_role() {
    let fx = fixture([None; 3], [None; 3], false);
    let schema = schema(1, vec![Effect::Create { result: made(0) }]);
    assert!(
        crate::perform::validate_result_constraint(&Formula::default(), &schema, &fx.state)
            .is_err()
    );
}

#[test]
fn local_witnesses_respect_the_mask_while_results_can_be_unknown() {
    use crate::schema::{Local, LocalId, OptionalEntity};
    use crate::state::WitnessDomain;
    let fx = fixture([None, Some(0), None], [None; 3], false);
    let local = LocalId::new("owner").unwrap();
    let schema = schema(1, vec![]).with_result_constraint(Formula::new(
        vec![Local::new(local.clone(), ValueSort::Entity)],
        vec![Condition::RelationTarget {
            source: Term::Result(made(0)),
            relation: rel(CONTAINMENT),
            target: OptionalEntity::Is(Term::Local(local)),
        }],
    ));
    let options = Options(vec![fx.ids[1]]);
    for (known, expected) in [(&fx.ids[..1], 1), (&fx.ids[2..3], 0)] {
        let mut count = 0;
        let _ = fx
            .state
            .visit_successors(
                &Node::new(&fx.world),
                &schema,
                &action(&schema, &fx),
                ResultRequest {
                    candidates: Some(&options),
                    known,
                    witnesses: WitnessDomain::LiveKnown(known),
                    constraint: None,
                },
                &mut Meter::new(100),
                |_, _| {
                    count += 1;
                    ControlFlow::Continue(())
                },
            )
            .unwrap();
        assert_eq!(count, expected);
    }
}

#[test]
fn a_result_filter_charges_each_ancestor_before_emitting() {
    use crate::schema::OptionalEntity;

    let fx = fixture([Some(2), None, Some(1)], [None; 3], false);
    let schema = schema(1, vec![]);
    let constraint = Formula::all(vec![Condition::LocusOf {
        entity: Term::Result(made(0)),
        locus: OptionalEntity::Is(Term::Constant(fx.ids[1].into())),
    }]);
    let run = |id, budget| {
        let mut meter = Meter::new(budget);
        let flow = fx.state.visit_successors(
            &Node::new(&fx.world),
            &schema,
            &action(&schema, &fx),
            ResultRequest {
                candidates: Some(&Options(vec![id])),
                constraint: Some(&constraint),
                ..Default::default()
            },
            &mut meter,
            |_, _| ControlFlow::Break(()),
        );
        (flow, budget - meter.remaining())
    };
    let (flow, direct) = run(fx.ids[2], 100);
    assert_eq!(flow, Ok(ControlFlow::Break(())));
    assert_eq!(run(fx.ids[0], direct).0, Err(Abort::Exhausted));
    assert_eq!(run(fx.ids[0], direct + 1).0, flow);
}

#[test]
fn a_result_filter_can_bind_many_locals_on_a_small_stack() {
    use crate::schema::{Local, LocalId};
    use crate::state::WitnessDomain;

    std::thread::Builder::new()
        .stack_size(2 * 1024 * 1024)
        .spawn(|| {
            let fx = fixture([None; 3], [None; 3], false);
            let schema = schema(1, vec![]);
            let id = |i| LocalId::new(format!("x{i}")).unwrap();
            let constraint = Formula::new(
                (0..1024)
                    .map(|i| Local::new(id(i), ValueSort::Entity))
                    .collect::<Vec<_>>(),
                vec![Condition::Distinct {
                    left: Term::Result(made(0)),
                    right: Term::Local(id(1023)),
                }],
            );
            let flow = fx.state.visit_successors(
                &Node::new(&fx.world),
                &schema,
                &action(&schema, &fx),
                ResultRequest {
                    candidates: Some(&Options(vec![fx.ids[1]])),
                    constraint: Some(&constraint),
                    witnesses: WitnessDomain::LiveKnown(&fx.ids[..1]),
                    ..Default::default()
                },
                &mut Meter::new(5000),
                |_, _| ControlFlow::Break(()),
            );
            assert_eq!(flow, Ok(ControlFlow::Break(())));
        })
        .unwrap()
        .join()
        .unwrap();
}

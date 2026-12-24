use super::*;
use crate::schema::{Comparison, Local};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

fn id(name: &str) -> GaugeRegionId {
    GaugeRegionId::new(name).unwrap()
}

fn condition(test: GaugeTest) -> Condition {
    Condition::Gauge {
        entity: Term::Actor,
        gauge: "g".into(),
        test,
    }
}

fn action(actor: EntityId) -> Action {
    Action::new(AffordanceId::new("test").unwrap(), actor, vec![])
}

#[test]
fn all_optional_readings_agree_with_the_truth_table() {
    use Comparison::*;
    use GaugeTest::*;
    let mut world = World::new();
    let subjects = [entity(&mut world), entity(&mut world), entity(&mut world)];
    let values = [id("z"), id("a")];
    let mut state = StateRegistry::new();
    state
        .register_gauge(
            "g".into(),
            GaugeKind::Measure,
            values.clone(),
            move |_, e| {
                Ok(if e == subjects[0] {
                    Some(id("z"))
                } else if e == subjects[1] {
                    Some(id("a"))
                } else {
                    None
                })
            },
        )
        .unwrap();
    let schema = schema(vec![]);
    for (i, a) in subjects.into_iter().enumerate() {
        let test = |t| {
            state
                .evaluate(
                    &Formula::all(vec![condition(t)]),
                    &schema,
                    &action(a),
                    None,
                    &world,
                )
                .unwrap()
        };
        assert_eq!(test(IsSet), i < 2);
        assert_eq!(test(IsUnset), i == 2);
        for (k, v) in values.iter().enumerate() {
            assert_eq!(test(Is(v.clone())), i == k);
            assert_eq!(test(IsNot(v.clone())), i != k);
            assert_eq!(test(AtLeast(v.clone())), i < 2 && i >= k);
            assert_eq!(test(AtMost(v.clone())), i <= k);
        }
        for (j, b) in subjects.into_iter().enumerate() {
            for (op, truth) in [
                (Eq, i == j),
                (Ne, i != j),
                (Lt, i < j),
                (Le, i <= j),
                (Gt, i > j),
                (Ge, i >= j),
            ] {
                assert_eq!(
                    test(Compare(op, Term::Constant(b.into()))),
                    i < 2 && j < 2 && truth
                );
            }
        }
    }
}

#[test]
fn attributes_reject_order_and_validation_precedes_truth() {
    use GaugeTest::*;
    let mut state = StateRegistry::new();
    let mut world = World::new();
    let actor = entity(&mut world);
    state
        .register_gauge("g".into(), GaugeKind::Attribute, [id("red")], |_, _| {
            Ok(Some(id("red")))
        })
        .unwrap();
    let schema = schema(vec![]);
    let action = action(actor);
    for (op, expected) in [(Comparison::Eq, true), (Comparison::Ne, false)] {
        assert_eq!(
            state.evaluate(
                &Formula::all(vec![condition(Compare(op, Term::Actor))]),
                &schema,
                &action,
                None,
                &world
            ),
            Ok(expected)
        );
    }
    let x = LocalId::new("x").unwrap();
    for bad in [
        AtLeast(id("red")),
        Is(id("unknown")),
        Compare(Comparison::Ge, Term::Actor),
        Compare(
            Comparison::Eq,
            Term::Local(LocalId::new("unbound").unwrap()),
        ),
        Compare(Comparison::Eq, Term::Constant(Value::Text("red".into()))),
    ] {
        let formula = Formula::new(
            vec![Local::new(x.clone(), ValueSort::Entity)],
            vec![condition(IsUnset), condition(bad)],
        );
        assert!(state.validate_formula(&formula, &schema).is_err());
        for domain in [WitnessDomain::Live, WitnessDomain::LiveKnown(&[])] {
            assert!(matches!(
                state.evaluate_metered(
                    &formula,
                    &schema,
                    &action,
                    None,
                    &world,
                    domain,
                    &mut Meter::new(100)
                ),
                Err(Abort::Error(_))
            ));
        }
    }
}

#[test]
fn projections_are_captured_once_and_dead_subjects_never_call_readers() {
    let mut world = World::new();
    let actor = entity(&mut world);
    let count = Arc::new(AtomicUsize::new(0));
    let calls = count.clone();
    let mut state = StateRegistry::new();
    state
        .register_gauge("g".into(), GaugeKind::Measure, [id("up")], move |_, _| {
            calls.fetch_add(1, Ordering::SeqCst);
            Ok(Some(id("up")))
        })
        .unwrap();
    let g = GaugeId::from("g");
    assert_eq!(world.gauge(&state, &g, EntityId(100)), Ok(None));
    assert_eq!(count.load(Ordering::SeqCst), 0);
    let mut node = Node::observed(&world, &state, &mut Meter::new(100)).unwrap();
    assert_eq!(count.load(Ordering::SeqCst), 0);
    let sibling = node.clone();
    assert_eq!(
        sibling.gauge_metered(&state, &g, actor, &mut Meter::new(0)),
        Err(Abort::Exhausted)
    );
    assert_eq!(count.load(Ordering::SeqCst), 0);
    assert_eq!(sibling.gauge(&state, &g, actor), Ok(Some(id("up"))));
    assert_eq!(node.gauge(&state, &g, actor), Ok(Some(id("up"))));
    node.kill(actor);
    assert_eq!(node.gauge(&state, &g, actor), Ok(None));
    assert_eq!(count.load(Ordering::SeqCst), 1);
}

#[test]
fn derived_dependencies_are_checked_and_metered() {
    let mut state = StateRegistry::new();
    let mut world = World::new();
    let actor = entity(&mut world);
    let g = GaugeId::from("g");
    for dep in ["g", "absent"] {
        assert!(
            state
                .register_derived(
                    g.clone(),
                    GaugeKind::Attribute,
                    [id("a")],
                    vec![Dependency::Gauge(dep.into())],
                    |_, _| Ok(None)
                )
                .is_err()
        );
    }
    state
        .register_gauge(g.clone(), GaugeKind::Attribute, [id("a")], |_, _| {
            Ok(Some(id("a")))
        })
        .unwrap();
    for (name, deps) in [("ok", vec![Dependency::Gauge(g.clone())]), ("bad", vec![])] {
        state
            .register_derived(
                name.into(),
                GaugeKind::Attribute,
                [id("a")],
                deps,
                |ctx, e| ctx.gauge(&"g".into(), e),
            )
            .unwrap();
    }
    assert!(matches!(
        world.gauge(&state, &"bad".into(), actor),
        Err(EvaluationError::Reader(_))
    ));
    let node = Node::observed(&world, &state, &mut Meter::new(20)).unwrap();
    for reads in [&world as &dyn StateReads, &node] {
        for budget in 0..=3 {
            let result = reads.gauge_metered(&state, &"ok".into(), actor, &mut Meter::new(budget));
            assert_eq!(
                result,
                if budget < 3 {
                    Err(Abort::Exhausted)
                } else {
                    Ok(Some(id("a")))
                }
            );
        }
    }
}

#[test]
fn a_later_witness_constraint_cannot_skip_an_earlier_reader_error() {
    let mut state = StateRegistry::new();
    let mut world = World::new();
    let actor = entity(&mut world);
    state
        .register_gauge("g".into(), GaugeKind::Measure, [id("a")], |_, _| {
            Err(EvaluationError::Reader("bad observation".into()))
        })
        .unwrap();
    let local = LocalId::new("x").unwrap();
    let guard = Formula::new(
        vec![Local::new(local.clone(), ValueSort::Entity)],
        vec![
            condition(GaugeTest::IsSet),
            Condition::RelationTarget {
                source: Term::Actor,
                relation: RelationId::new(Containment::TARGET_TAG).unwrap(),
                target: OptionalEntity::Is(Term::Local(local)),
            },
        ],
    );
    assert_eq!(
        state.evaluate(&guard, &schema(vec![]), &action(actor), None, &world),
        Err(EvaluationError::Reader("bad observation".into()))
    );
}

#[test]
fn the_whole_gauge_context_is_checked_before_any_read() {
    let mut state = StateRegistry::new();
    let mut world = World::new();
    let actor = entity(&mut world);
    state
        .register_gauge("g".into(), GaugeKind::Measure, [id("v")], |_, _| {
            panic!("invalid context reached a reader")
        })
        .unwrap();
    let formula = Formula::all(vec![condition(GaugeTest::IsUnset)]);
    for (params, values) in [
        (vec![input("x", 0)], vec![]),
        (vec![input("x", 0)], vec![Value::Text("wrong".into())]),
        (
            vec![input("x", 0), input("x", 1)],
            vec![actor.into(), actor.into()],
        ),
        (
            vec![input("x", 0), input("y", 0)],
            vec![actor.into(), actor.into()],
        ),
        (vec![input("x", 1)], vec![actor.into()]),
        (vec![], vec![actor.into()]),
    ] {
        let action = Action::new(AffordanceId::new("test").unwrap(), actor, values);
        assert!(
            state
                .evaluate(&formula, &schema(params), &action, None, &world)
                .is_err()
        );
    }
}

#[test]
fn evaluating_an_input_existence_test_does_not_assume_dispatch() {
    let mut state = StateRegistry::new();
    let mut world = World::new();
    let actor = entity(&mut world);
    let item = entity(&mut world);
    let action = Action::new(AffordanceId::new("test").unwrap(), actor, vec![item.into()]);
    state
        .register_gauge("g".into(), GaugeKind::Measure, [id("v")], |_, _| Ok(None))
        .unwrap();
    let schema = schema(vec![input("item", 0)]);
    let term = Term::Input(ParameterId::new("item").unwrap());
    let formula = Formula::all(vec![
        Condition::Exists {
            entity: term.clone(),
            exists: true,
        },
        Condition::Gauge {
            entity: term,
            gauge: "g".into(),
            test: GaugeTest::IsUnset,
        },
    ]);
    assert_eq!(
        state.evaluate(&formula, &schema, &action, None, &world),
        Ok(true)
    );
    world.despawn(item);
    assert_eq!(
        state.evaluate(&formula, &schema, &action, None, &world),
        Ok(false)
    );
}

#[test]
fn a_callback_cannot_hide_or_fabricate_a_failed_charge() {
    let mut state = StateRegistry::new();
    let mut world = World::new();
    let actor = entity(&mut world);
    state
        .register_derived(
            "g".into(),
            GaugeKind::Measure,
            [id("v")],
            vec![Dependency::Live],
            |ctx, _| {
                let _ = ctx.live();
                Ok(None)
            },
        )
        .unwrap();
    let g = GaugeId::from("g");
    assert_eq!(
        world.gauge_metered(&state, &g, actor, &mut Meter::new(2)),
        Err(Abort::Exhausted)
    );
    assert_eq!(
        world.gauge_metered(&state, &g, actor, &mut Meter::new(3)),
        Ok(None)
    );
    state
        .register_derived(
            "parent".into(),
            GaugeKind::Measure,
            [id("v")],
            vec![Dependency::Gauge(g.clone())],
            move |ctx, e| {
                let _ = ctx.gauge(&g, e);
                Ok(None)
            },
        )
        .unwrap();
    assert_eq!(
        world.gauge_metered(&state, &"parent".into(), actor, &mut Meter::new(4)),
        Err(Abort::Exhausted)
    );
    state
        .register_derived(
            "bad".into(),
            GaugeKind::Measure,
            [id("v")],
            vec![],
            |ctx, _| {
                let _ = ctx.live();
                Ok(None)
            },
        )
        .unwrap();
    assert!(matches!(
        world.gauge(&state, &"bad".into(), actor),
        Err(EvaluationError::Reader(_))
    ));
    state
        .register_derived(
            "fake".into(),
            GaugeKind::Measure,
            [id("v")],
            vec![],
            |_, _| Err(Abort::Exhausted),
        )
        .unwrap();
    assert!(matches!(
        world.gauge_metered(&state, &"fake".into(), actor, &mut Meter::new(3)),
        Err(Abort::Error(EvaluationError::Reader(_)))
    ));
}

#[test]
fn filtering_dead_witnesses_spends_the_scan_budget() {
    let mut state = StateRegistry::new();
    let mut world = World::new();
    let actor = entity(&mut world);
    let dead = entity(&mut world);
    world.despawn(dead);
    state
        .register_gauge("g".into(), GaugeKind::Measure, [id("v")], |_, _| {
            panic!("no live witnesses")
        })
        .unwrap();
    let formula = Formula::new(
        vec![Local::new(LocalId::new("x").unwrap(), ValueSort::Entity)],
        vec![condition(GaugeTest::IsSet)],
    );
    let check = |n| {
        state.evaluate_metered(
            &formula,
            &schema(vec![]),
            &action(actor),
            None,
            &world,
            WitnessDomain::LiveKnown(&[dead]),
            &mut Meter::new(n),
        )
    };
    assert_eq!(check(2), Err(Abort::Exhausted));
    assert_eq!(check(3), Ok(false));
}

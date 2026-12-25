use super::*;

#[test]
fn engine_precedes_phase_exhaustion_and_only_complete_publications_survive() {
    let fx = healing();
    let root = Node::observed(&fx.world, fx.registry.state(), &mut Meter::new(10)).unwrap();
    let guest = Verdict::guest();
    let mut q = request(&fx, &root, &guest);
    let costs = PreferMid(&fx);
    q.costs = &costs;
    q.max_plans = NonZeroUsize::new(2);
    let first = (0..5000)
        .find(|&n| matches!(q.plan(Limits { search: n, ..FULL }), Ok(Answer::Found(..))))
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
            search: first - 1,
            engine: first - 1,
            ..FULL
        }),
        Ok(Answer::Exhausted(Stop::Engine))
    );
    let mut observed = Vec::new();
    for extra in 0..1000 {
        let Answer::Found(route, stop) = q
            .plan(Limits {
                search: first,
                engine: first + extra,
                ..FULL
            })
            .unwrap()
        else {
            panic!("lost first publication")
        };
        if observed.last() != Some(&route.cost) {
            observed.push(route.cost)
        }
        if stop == Stop::Cap {
            break;
        }
        assert_eq!(stop, Stop::Engine);
        let Answer::Found(phase, why) = q
            .plan(Limits {
                improvement: extra,
                ..FULL
            })
            .unwrap()
        else {
            panic!("lost route")
        };
        assert_eq!((phase, why), (route, Stop::Improvement));
    }
    assert_eq!(observed, [9, 4, 1]);
}

#[test]
fn perform_lookup_needs_work_after_actor_validation() {
    let fx = fixture();
    let guest = Verdict::guest();
    let node = Node::new(&fx.world);
    let unknown = PartialAction::new(id("unknown"), vec![]);
    let mut q = request(&fx, &node, &guest);
    q.goal = perform(&unknown, &fx.always);
    assert_eq!(
        q.plan(Limits { search: 1, ..FULL }),
        Ok(Answer::Exhausted(Stop::Search))
    );
    assert_eq!(
        q.plan(Limits { search: 2, ..FULL }),
        Err(PlanError::UnknownAffordance(id("unknown")))
    );
}

#[test]
fn exclusion_lookup_and_arity_have_separate_cutoffs() {
    let fx = fixture();
    let guest = Verdict::guest();
    let node = Node::new(&fx.world);
    let mut q = request(&fx, &node, &guest);
    q.excluded.push(ground("unknown", fx.actor, &[]));
    let exhausted = Ok(Answer::Exhausted(Stop::Search));
    // Actor, state goal and excluded actor consume the first three units.
    assert_eq!(q.plan(Limits { search: 3, ..FULL }), exhausted);
    assert_eq!(
        q.plan(Limits { search: 4, ..FULL }),
        Err(PlanError::UnknownAffordance(id("unknown")))
    );
    q.excluded[0] = ground("unpack", fx.actor, &[fx.first]);
    assert_eq!(q.plan(Limits { search: 4, ..FULL }), exhausted);
    assert!(matches!(
        q.plan(Limits { search: 5, ..FULL }),
        Err(PlanError::InvalidExclusion { .. })
    ));
}

#[test]
fn arithmetic_needs_work_after_the_callback() {
    use std::cell::Cell;

    #[derive(Default)]
    struct Overflow {
        rank: bool,
        called: Cell<bool>,
    }
    impl Costs for Overflow {
        fn weight(
            &self,
            _: &Node<'_>,
            prefix: &[x1::Step],
            _: &x1::Label,
            _: &Point<'_>,
            _: &Point<'_>,
        ) -> Result<u64, String> {
            if prefix.is_empty() {
                return Ok(1);
            }
            self.called.set(true);
            Ok(u64::MAX)
        }

        fn steps_remaining(&self, _: &[x1::Step], _: &Point<'_>) -> Result<u64, String> {
            if self.rank {
                self.called.set(true);
                return Ok(u64::MAX);
            }
            Ok(0)
        }
    }

    let fx = fixture();
    let guest = Verdict::guest();
    let root = Node::new(&fx.world);
    let take = PartialAction::new(id("take"), vec![]);
    for (rank, error) in [
        (true, PlanError::RankOverflow),
        (false, PlanError::CostOverflow),
    ] {
        let costs = Overflow {
            rank,
            ..Default::default()
        };
        let mut q = request(&fx, &root, &guest);
        q.goal = perform(&take, &fx.always);
        q.horizon = 2;
        q.costs = &costs;
        q.default_step_cost = 2;
        let (last, result) = (0..5000)
            .find_map(|search| {
                let result = q.plan(Limits { search, ..FULL });
                costs.called.get().then_some((search, result))
            })
            .unwrap();
        assert_eq!(result, Ok(Answer::Exhausted(Stop::Search)));
        assert_eq!(
            q.plan(Limits {
                search: last + 1,
                ..FULL
            }),
            Err(error)
        );
    }
}

#[test]
fn only_publication_reads_unvisited_opaque_slots_and_reports_errors() {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    let mut fx = fixture();
    let calls = Arc::new(AtomicUsize::new(0));
    let reads = calls.clone();
    let mut state = StateRegistry::new();
    state
        .register_gauge(
            "other".into(),
            GaugeKind::Attribute,
            [level("low")],
            move |_, _| {
                reads.fetch_add(1, Ordering::Relaxed);
                Err(EvaluationError::Reader("unreadable".into()))
            },
        )
        .unwrap();
    let wait = schema(
        "wait",
        vec![],
        vec![],
        vec![],
        Gate::Open,
        Resolution::Deterministic,
    );
    fx.registry = registry(&fx.world, state, vec![wait]);
    let guest = Verdict::guest();
    let root = Node::observed(&fx.world, fx.registry.state(), &mut Meter::new(1)).unwrap();
    let action = PartialAction::new(id("wait"), vec![]);
    let mut q = request(&fx, &root, &guest);
    assert!(matches!(q.plan(FULL), Ok(Answer::Found(_, _))));
    q.goal = perform(&action, &fx.always);
    q.horizon = 0;
    assert_eq!(q.plan(FULL), Ok(Answer::NoRoute));
    q.horizon = 1;
    assert_eq!(calls.load(Ordering::Relaxed), 0);
    for search in 0..1000 {
        match q.plan(Limits { search, ..FULL }) {
            Ok(Answer::Exhausted(Stop::Search)) => assert_eq!(calls.load(Ordering::Relaxed), 0),
            Err(PlanError::Evaluation(EvaluationError::Reader(message))) => {
                assert_eq!(message, "unreadable");
                assert_eq!(calls.load(Ordering::Relaxed), 1);
                return;
            }
            other => panic!("unexpected answer {other:?}"),
        }
    }
    panic!("never reached publication");
}

use super::*;
use musce_action::GaugeDirection::{self, Down, Up};
use musce_action::schema::{Effect, GaugeRegionId, GaugeTest};
use musce_action::state::GaugeKind;
use musce_core::Description;
use std::sync::Mutex;

const LEVELS: [&str; 4] = ["depleted", "critical", "hurt", "sound"];

fn level(name: &str) -> GaugeRegionId {
    GaugeRegionId::new(name).unwrap()
}

fn set(world: &mut World, subject: EntityId, name: &str) {
    world.insert(subject, Description(name.into())).unwrap();
}

fn setup(
    direction: GaugeDirection,
    initial: &str,
    target: &str,
    responses: &'static [(&str, &str)],
) -> (ExecutionFixture, Manager) {
    let mut fx = execution_fixture(false, false);
    let subject = fx.item;
    set(&mut fx.world, subject, initial);
    let mut state = StateRegistry::new();
    state
        .register_gauge(
            "health".into(),
            GaugeKind::Measure,
            LEVELS.map(level),
            move |world, e| {
                if e != subject {
                    return Ok(None);
                }
                Ok(world.get::<Description>(e).map(|v| level(&v.0)))
            },
        )
        .unwrap();
    let mut builder = AffordanceRegistryBuilder::new(state);
    let shift = |direction| Clauses {
        roles: vec![],
        effects: vec![Effect::ShiftGauge {
            entity: Term::Constant(subject.into()),
            gauge: "health".into(),
            direction,
        }],
    };
    let row = |s: &str| OutcomeId::new(s).unwrap();
    let opposite = match direction {
        Up => Down,
        Down => Up,
    };
    let contract = Contract {
        intent: shift(direction),
        outcomes: vec![
            (row("hit"), shift(direction)),
            (row("miss"), Clauses::default()),
            (row("backlash"), shift(opposite)),
        ],
        exhaustive: true,
        ..Default::default()
    };
    let replies = Mutex::new(responses.iter());
    builder
        .register(
            AffordanceSchema::new(
                id("act"),
                "act",
                vec![],
                vec![],
                contract,
                Gate::Open,
                Resolution::Contested,
            ),
            move |ctx, _| {
                let &(outcome, value) =
                    replies.lock().unwrap().next().expect("unexpected dispatch");
                set(ctx.world, subject, value);
                HandlerOutcome::committed(ActionResults::empty().with_outcome(Some(row(outcome))))
            },
        )
        .unwrap();
    fx.registry = builder.build(&fx.world).unwrap();
    let goal = Formula::all(vec![Condition::Gauge {
        entity: Term::Constant(subject.into()),
        gauge: "health".into(),
        test: match direction {
            Up => GaugeTest::AtLeast(level(target)),
            Down => GaugeTest::AtMost(level(target)),
        },
    }]);
    let mut m = Manager::new(Config {
        horizon: 1,
        ..ROOMY
    });
    m.pursue_x1(fx.actor, None, request(pursuit::Objective::State(goal), ()));
    run(&mut m, &mut fx, 1);
    (fx, m)
}

fn reading(fx: &ExecutionFixture) -> Option<GaugeRegionId> {
    fx.registry
        .state()
        .read_gauge(&"health".into(), &fx.world, fx.item)
        .unwrap()
}

#[test]
fn progress_counts_commits_and_charges_both_sources_of_reversal() {
    let (mut fx, mut m) = setup(
        Down,
        "sound",
        "depleted",
        &[
            ("hit", "hurt"),
            ("hit", "hurt"),
            ("miss", "hurt"),
            ("backlash", "sound"),
            ("hit", "hurt"),
            ("hit", "critical"),
            ("hit", "depleted"),
        ],
    );
    let distance = |fx: &ExecutionFixture| {
        let current = reading(fx).unwrap();
        LEVELS.iter().position(|&v| v == current.as_str()).unwrap()
    };
    let initial = distance(&fx);
    let (mut progress, mut reversals) = (0, 0);
    let mut last = initial;
    for tick in 2..=8 {
        if tick == 3 {
            set(&mut fx.world, fx.item, "sound");
        }
        let before = distance(&fx);
        reversals += before.saturating_sub(last);
        run(&mut m, &mut fx, tick);
        let after = distance(&fx);
        let [(_, Update::Committed { next, .. }), rest @ ..] = m.x1_updates() else {
            panic!("{:?}", m.x1_updates());
        };
        progress += usize::from(after < before);
        reversals += after.saturating_sub(before);
        assert!(progress + after <= initial + reversals);
        if tick < 8 {
            assert_eq!(*next, Continuation::Replan);
            assert!(matches!(rest, [(_, Update::Planned { .. })]));
        } else {
            assert_eq!(*next, Continuation::Achieved);
            assert!(rest.is_empty());
        }
        last = after;
    }
    assert_eq!((progress, reversals, last), (5, 2, 0));
    fx.world.despawn(fx.item);
    assert_eq!(reading(&fx), None);
    assert_eq!(m.state(fx.actor), None);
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

#[test]
fn either_direction_can_skip_an_interior_threshold() {
    for (direction, start, target, replies) in [
        (Up, "depleted", "hurt", &[("hit", "sound")][..]),
        (Down, "sound", "critical", &[("hit", "depleted")][..]),
    ] {
        let (mut fx, mut m) = setup(direction, start, target, replies);
        run(&mut m, &mut fx, 2);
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
        assert_eq!(reading(&fx), Some(level(replies[0].1)));
    }
}

#[test]
fn reaching_the_target_cannot_override_the_selected_shift() {
    use musce_action::{EffectContractError, PerformError};

    let (mut fx, mut m) = setup(Up, "critical", "sound", &[("backlash", "sound")]);
    run(&mut m, &mut fx, 2);
    assert_eq!(reading(&fx), Some(level("sound")));
    assert!(matches!(
        m.x1_updates(),
        [(_, Update::PerformError(PerformError::Contract(error)))]
            if matches!(error.as_ref(), EffectContractError::GaugeDirectionNotSatisfied { direction: Down, .. })
    ));
    assert_eq!(m.state(fx.actor), Some(PursuitState::Stopped));
}

#[test]
fn initial_success_and_outside_help_need_no_commit() {
    let (_, m) = setup(Up, "sound", "hurt", &[]);
    assert!(matches!(m.x1_updates(), [(_, Update::Achieved)]));
    let (mut fx, mut m) = setup(Up, "critical", "sound", &[]);
    assert!(matches!(m.x1_updates(), [(_, Update::Planned { .. })]));
    set(&mut fx.world, fx.item, "sound");
    run(&mut m, &mut fx, 2);
    assert!(matches!(m.x1_updates(), [(_, Update::Achieved)]));
}

#[test]
fn neither_loss_of_a_reading_nor_death_establishes_the_lower_endpoint() {
    for destroy in [false, true] {
        let (mut fx, mut m) = setup(Down, "critical", "depleted", &[]);
        if destroy {
            fx.world.despawn(fx.item);
        } else {
            fx.world.remove::<Description>(fx.item).unwrap();
        }
        assert_eq!(reading(&fx), None);
        run(&mut m, &mut fx, 2);
        assert!(
            matches!(m.x1_updates(), [(_, Update::Stale), (_, Update::NoRoute)]),
            "{:?}",
            m.x1_updates()
        );
    }
}

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use musce_core::{Description, EntityBuilder};

use super::*;
use crate::schema::{
    AffordanceSchema, GaugeRegionId, Parameter, ParameterId, ParameterMode, Resolution, Value,
    ValueSort,
};
use crate::state::{GaugeRegion, StateRegistry};
use crate::{
    AffordanceRegistryBuilder, Gate, GaugeLevel, GaugeTarget, HandlerOutcome, PerformOutcome,
    Verdict,
};

fn spawn(world: &mut World, level: Option<u8>) -> EntityId {
    let mut builder = EntityBuilder::new();
    if let Some(level) = level {
        builder.add(Description("x".repeat(level as usize)));
    }
    world.spawn(builder).unwrap()
}

fn set_level(world: &mut World, entity: EntityId, level: Option<u8>) {
    if let Some(level) = level {
        world
            .insert(entity, Description("x".repeat(level as usize)))
            .unwrap();
    } else {
        world.remove::<Description>(entity).unwrap();
    }
}

fn parameter(name: &str, mode: ParameterMode, slot: u16) -> Parameter {
    Parameter::new(
        ParameterId::new(name).unwrap(),
        name,
        ValueSort::Entity,
        mode,
        slot,
    )
    .unwrap()
}

fn result(name: &str) -> Term {
    Term::Result(ParameterId::new(name).unwrap())
}

fn shift(entity: Term, gauge: &str, direction: GaugeDirection) -> Effect {
    Effect::ShiftGauge {
        entity,
        gauge: GaugeId::new(gauge),
        direction,
    }
}

fn registry(
    world: &World,
    parameters: Vec<Parameter>,
    effects: Vec<Effect>,
    gauges: &[(&str, Arc<AtomicUsize>)],
    handler: impl Fn(&mut World) -> ActionResults + Send + Sync + 'static,
) -> AffordanceRegistry {
    let mut state = StateRegistry::new();
    for (name, count) in gauges {
        let count = count.clone();
        state
            .register_gauge(
                GaugeId::new(*name),
                vec![
                    GaugeRegion::new(
                        GaugeRegionId::new("low").unwrap(),
                        GaugeTarget::at_most(GaugeLevel::new(9)),
                    ),
                    GaugeRegion::new(
                        GaugeRegionId::new("middle").unwrap(),
                        GaugeTarget::between(GaugeLevel::new(10), GaugeLevel::new(19)).unwrap(),
                    ),
                    GaugeRegion::new(
                        GaugeRegionId::new("high").unwrap(),
                        GaugeTarget::at_least(GaugeLevel::new(20)),
                    ),
                ],
                move |world, entity| {
                    count.fetch_add(1, Ordering::SeqCst);
                    world
                        .get::<Description>(entity)
                        .map(|value| GaugeLevel::new(value.0.len().min(255) as u8))
                },
            )
            .unwrap();
    }
    let mut builder = AffordanceRegistryBuilder::new(state);
    builder
        .register(
            AffordanceSchema::new(
                AffordanceId::new("shift").unwrap(),
                "shift",
                parameters,
                Vec::new(),
                effects,
                Gate::Open,
                Resolution::Deterministic,
            ),
            move |ctx, _action| HandlerOutcome::committed(handler(ctx.world)),
        )
        .unwrap();
    builder.build(world).unwrap()
}

fn perform(registry: &AffordanceRegistry, world: &mut World, action: &Action) -> ActionResults {
    let PerformOutcome::Committed(outcome) = registry
        .perform(
            world,
            &mut crate::EventBatch::default(),
            &Verdict::guest(),
            action,
        )
        .unwrap()
    else {
        panic!("expected commit");
    };
    outcome
}

fn action(actor: EntityId) -> Action {
    Action::new(AffordanceId::new("shift").unwrap(), actor, Vec::new())
}

#[test]
fn result_gauge_compares_the_returned_existing_identity() {
    for (before, after, direction, satisfied) in [
        (5, 15, GaugeDirection::Up, true),
        (25, 15, GaugeDirection::Down, true),
        (11, 19, GaugeDirection::Up, false),
        (19, 11, GaugeDirection::Down, false),
        (15, 5, GaugeDirection::Up, false),
        (15, 25, GaugeDirection::Down, false),
        (15, 15, GaugeDirection::Up, false),
    ] {
        let mut world = World::new();
        let actor = spawn(&mut world, None);
        let selected = spawn(&mut world, Some(before));
        let unrelated = spawn(&mut world, Some(5));
        let count = Arc::new(AtomicUsize::new(0));
        let registry = registry(
            &world,
            vec![parameter("selected", ParameterMode::Result, 0)],
            vec![shift(result("selected"), "health", direction)],
            &[("health", count.clone())],
            move |world| {
                set_level(world, selected, Some(after));
                set_level(world, unrelated, Some(25));
                ActionResults::new(vec![Value::Entity(selected)])
            },
        );
        let action = action(actor);
        let oracle = EffectOracle::capture(&registry, &world, &action).unwrap();
        assert_eq!(count.load(Ordering::SeqCst), 3);
        let outcome = perform(&registry, &mut world, &action);
        let actual = oracle.verify(&registry, &world, &outcome);
        if satisfied {
            actual.unwrap();
        } else {
            assert_eq!(
                actual,
                Err(EffectContractError::GaugeDirectionNotSatisfied {
                    index: 0,
                    entity: selected,
                    gauge: GaugeId::new("health"),
                    direction,
                    before: (before / 10) as usize,
                    after: (after / 10) as usize,
                })
            );
        }
        assert_eq!(count.load(Ordering::SeqCst), 4);
    }
}

#[test]
fn result_gauge_requires_selected_readings_before_and_after() {
    for (before, after, fresh, phase) in [
        (None, Some(25), false, "before execution"),
        (Some(5), None, false, "after execution"),
        (None, Some(25), true, "before execution"),
    ] {
        let mut world = World::new();
        let actor = spawn(&mut world, None);
        let existing = spawn(&mut world, before);
        let count = Arc::new(AtomicUsize::new(0));
        let registry = registry(
            &world,
            vec![parameter("selected", ParameterMode::Result, 0)],
            vec![shift(result("selected"), "health", GaugeDirection::Up)],
            &[("health", count)],
            move |world| {
                let selected = if fresh {
                    spawn(world, after)
                } else {
                    set_level(world, existing, after);
                    existing
                };
                ActionResults::new(vec![Value::Entity(selected)])
            },
        );
        let action = action(actor);
        let oracle = EffectOracle::capture(&registry, &world, &action).unwrap();
        let outcome = perform(&registry, &mut world, &action);
        assert_eq!(
            oracle.verify(&registry, &world, &outcome),
            Err(EffectContractError::GaugeUnreadable {
                index: 0,
                entity: outcome.results()[0].as_entity().unwrap(),
                gauge: GaugeId::new("health"),
                phase,
            })
        );
    }
}

#[test]
fn result_slots_share_each_gauge_scan_for_distinct_and_aliased_entities() {
    for alias in [false, true] {
        let mut world = World::new();
        let actor = spawn(&mut world, None);
        let first = spawn(&mut world, Some(5));
        let second = if alias {
            first
        } else {
            spawn(&mut world, Some(15))
        };
        let dead = spawn(&mut world, Some(5));
        world.despawn(dead);
        let count = Arc::new(AtomicUsize::new(0));
        let other_count = Arc::new(AtomicUsize::new(0));
        let registry = registry(
            &world,
            vec![
                parameter("first", ParameterMode::Result, 0),
                parameter("second", ParameterMode::Result, 1),
            ],
            vec![
                shift(result("first"), "health", GaugeDirection::Up),
                shift(result("second"), "health", GaugeDirection::Up),
                shift(result("first"), "energy", GaugeDirection::Up),
            ],
            &[("health", count.clone()), ("energy", other_count.clone())],
            move |world| {
                set_level(world, first, Some(25));
                set_level(world, second, Some(25));
                ActionResults::new(vec![Value::Entity(first), Value::Entity(second)])
            },
        );
        let action = action(actor);
        let oracle = EffectOracle::capture(&registry, &world, &action).unwrap();
        let live = if alias { 2 } else { 3 };
        assert_eq!(count.load(Ordering::SeqCst), live);
        assert_eq!(other_count.load(Ordering::SeqCst), live);
        let outcome = perform(&registry, &mut world, &action);
        oracle.verify(&registry, &world, &outcome).unwrap();
        assert_eq!(count.load(Ordering::SeqCst), live + 2);
        assert_eq!(other_count.load(Ordering::SeqCst), live + 1);
    }
}

#[test]
fn direct_gauge_subjects_keep_single_entity_snapshots() {
    let mut world = World::new();
    let actor = spawn(&mut world, Some(5));
    let input = spawn(&mut world, Some(5));
    let constant = spawn(&mut world, Some(5));
    for _ in 0..10 {
        spawn(&mut world, None);
    }
    let count = Arc::new(AtomicUsize::new(0));
    let registry = registry(
        &world,
        vec![parameter("input", ParameterMode::Input, 0)],
        vec![
            shift(Term::Actor, "health", GaugeDirection::Up),
            shift(
                Term::Input(ParameterId::new("input").unwrap()),
                "health",
                GaugeDirection::Up,
            ),
            shift(
                Term::Constant(Value::Entity(constant)),
                "health",
                GaugeDirection::Up,
            ),
        ],
        &[("health", count.clone())],
        move |world| {
            for entity in [actor, input, constant] {
                set_level(world, entity, Some(25));
            }
            ActionResults::empty()
        },
    );
    let action = Action::new(
        AffordanceId::new("shift").unwrap(),
        actor,
        vec![Value::Entity(input)],
    );
    let oracle = EffectOracle::capture(&registry, &world, &action).unwrap();
    assert_eq!(count.load(Ordering::SeqCst), 3);
    let outcome = perform(&registry, &mut world, &action);
    oracle.verify(&registry, &world, &outcome).unwrap();
    assert_eq!(count.load(Ordering::SeqCst), 6);
}

#[test]
fn result_gauge_reports_missing_and_wrong_sort_results() {
    let mut world = World::new();
    let actor = spawn(&mut world, Some(5));
    let registry = registry(
        &world,
        vec![parameter("selected", ParameterMode::Result, 0)],
        vec![shift(result("selected"), "health", GaugeDirection::Up)],
        &[("health", Arc::new(AtomicUsize::new(0)))],
        move |_world| ActionResults::new(vec![Value::Entity(actor)]),
    );
    let oracle = EffectOracle::capture(&registry, &world, &action(actor)).unwrap();
    assert_eq!(
        oracle.verify(&registry, &world, &ActionResults::empty()),
        Err(EffectContractError::Evaluation(
            EvaluationError::MissingParameterValue {
                parameter: ParameterId::new("selected").unwrap(),
                mode: ParameterMode::Result,
                slot: 0
            }
        ))
    );
    assert_eq!(
        oracle.verify(
            &registry,
            &world,
            &ActionResults::new(vec![Value::Text("wrong".into())])
        ),
        Err(EffectContractError::Evaluation(
            EvaluationError::WrongValueSort {
                parameter: ParameterId::new("selected").unwrap(),
                expected: ValueSort::Entity,
                actual: ValueSort::Text
            }
        ))
    );
}

#[test]
fn mixed_direct_and_result_shifts_report_the_failing_result_index() {
    for after in [Some(15), None] {
        let mut world = World::new();
        let actor = spawn(&mut world, Some(5));
        let selected = spawn(&mut world, Some(15));
        spawn(&mut world, None);
        let count = Arc::new(AtomicUsize::new(0));
        let registry = registry(
            &world,
            vec![parameter("selected", ParameterMode::Result, 0)],
            vec![
                shift(Term::Actor, "health", GaugeDirection::Up),
                shift(result("selected"), "health", GaugeDirection::Up),
            ],
            &[("health", count.clone())],
            move |world| {
                set_level(world, actor, Some(25));
                set_level(world, selected, after);
                ActionResults::new(vec![Value::Entity(selected)])
            },
        );
        let action = action(actor);
        let oracle = EffectOracle::capture(&registry, &world, &action).unwrap();
        assert_eq!(count.load(Ordering::SeqCst), 4);
        assert_eq!(oracle.result_gauges[&GaugeId::new("health")].len(), 2);
        let outcome = perform(&registry, &mut world, &action);
        let expected = if after.is_some() {
            EffectContractError::GaugeDirectionNotSatisfied {
                index: 1,
                entity: selected,
                gauge: GaugeId::new("health"),
                direction: GaugeDirection::Up,
                before: 1,
                after: 1,
            }
        } else {
            EffectContractError::GaugeUnreadable {
                index: 1,
                entity: selected,
                gauge: GaugeId::new("health"),
                phase: "after execution",
            }
        };
        assert_eq!(oracle.verify(&registry, &world, &outcome), Err(expected));
        assert_eq!(count.load(Ordering::SeqCst), 6);
    }
}

#[test]
fn direct_subjects_still_require_readings_before_and_after() {
    for before in [None, Some(5)] {
        let mut world = World::new();
        let actor = spawn(&mut world, before);
        let registry = registry(
            &world,
            Vec::new(),
            vec![shift(Term::Actor, "health", GaugeDirection::Up)],
            &[("health", Arc::new(AtomicUsize::new(0)))],
            move |world| {
                set_level(world, actor, None);
                ActionResults::empty()
            },
        );
        let action = action(actor);
        let actual = EffectOracle::capture(&registry, &world, &action).and_then(|oracle| {
            let outcome = perform(&registry, &mut world, &action);
            oracle.verify(&registry, &world, &outcome)
        });
        assert_eq!(
            actual,
            Err(EffectContractError::GaugeUnreadable {
                index: 0,
                entity: actor,
                gauge: GaugeId::new("health"),
                phase: if before.is_some() {
                    "after execution"
                } else {
                    "before execution"
                },
            })
        );
    }
}

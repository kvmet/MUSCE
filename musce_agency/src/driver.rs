//! Scheduler-independent canonical pursuit state.

use musce_action::schema::{Formula, GroundAction};
use musce_action::{Abort, AffordanceRegistry, Meter, PerformError, PerformOutcome};
use musce_core::{EntityId, World};

use crate::{GoalError, Planner, evaluate_goal};

/// `Failed` follows a perform error: the pursuit stopped without excluding the
/// grounding, because an error says nothing about whether it applies.
/// `GoalError` stops the pursuit because its goal cannot be decided; a later
/// beat request reports `Failed`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Progress {
    Achieved,
    Abandoned,
    Failed,
    GoalError(GoalError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Next {
    Action(GroundAction),
    Complete(Progress),
}

const MAX_REPLANS: usize = 64;

/// Persistent logical state for one pursuit. It owns no world or registry borrow,
/// so a scheduler may ask for a beat, execute it through its context, then report
/// the outcome on the same or a later tick.
pub struct Driver {
    actor: EntityId,
    goal: Formula,
    remaining: Vec<GroundAction>,
    excluded: Vec<GroundAction>,
    pending: Option<GroundAction>,
    replans: usize,
    failed: bool,
}

impl Driver {
    pub fn new(actor: EntityId, goal: Formula) -> Self {
        Self {
            actor,
            goal,
            remaining: Vec::new(),
            excluded: Vec::new(),
            pending: None,
            replans: 0,
            failed: false,
        }
    }

    pub fn next(
        &mut self,
        planner: &Planner<'_>,
        registry: &AffordanceRegistry,
        known: &[EntityId],
        world: &World,
    ) -> Next {
        assert!(
            self.pending.is_none(),
            "record the pending beat before requesting another"
        );
        if self.failed {
            return Next::Complete(Progress::Failed);
        }
        let mut unlimited = Meter::new(u64::MAX);
        match evaluate_goal(
            registry,
            self.actor,
            &self.goal,
            known,
            world,
            &mut unlimited,
        ) {
            Ok(true) => {
                self.remaining.clear();
                return Next::Complete(Progress::Achieved);
            }
            Ok(false) => {}
            Err(Abort::Error(error)) => {
                self.remaining.clear();
                self.failed = true;
                return Next::Complete(Progress::GoalError(error));
            }
            Err(Abort::Exhausted) => unreachable!("one goal check cannot charge u64::MAX units"),
        }
        if let Some(action) = self.remaining.first().cloned() {
            self.remaining.remove(0);
            self.pending = Some(action.clone());
            return Next::Action(action);
        }
        if self.replans >= MAX_REPLANS {
            return Next::Complete(Progress::Abandoned);
        }
        self.replans += 1;
        let Some(plan) = planner.plan_excluding(
            registry,
            self.actor,
            &self.goal,
            known,
            world,
            &self.excluded,
        ) else {
            return Next::Complete(Progress::Abandoned);
        };
        if plan.is_empty() {
            tracing::error!("planner returned an empty plan for a false live goal");
            return Next::Complete(Progress::Abandoned);
        }
        self.remaining = plan;
        self.next(planner, registry, known, world)
    }

    /// Classify the pending beat's perform result. A refusal excludes the
    /// grounding and replans; an error stops the pursuit as `Failed`.
    pub fn record(&mut self, result: &Result<PerformOutcome, PerformError>) {
        let action = self.pending.take().expect("no pursuit beat is pending");
        match result {
            Ok(PerformOutcome::Committed(_)) => {}
            Ok(PerformOutcome::Refused(_)) => {
                self.excluded.push(action);
                self.remaining.clear();
            }
            Err(_) => {
                self.remaining.clear();
                self.failed = true;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use musce_action::schema::{
        ActionOutcome, AffordanceId, AffordanceSchema, ComponentId, Condition, Effect, Guard,
        OptionalEntity, Parameter, ParameterId, ParameterMode, Resolution, Term, Value, ValueSort,
    };
    use musce_action::state::StateRegistry;
    use musce_action::{
        AffordanceRegistryBuilder, Gate, HandlerOutcome, Outbound, Refusal, SystemCtx, Verdict,
    };
    use musce_core::EntityBuilder;
    use musce_core::{Containment, Description, Locus, NamedComponent, Relation};
    use std::time::SystemTime;

    use crate::UnitCost;

    fn action(name: &str, input: EntityId) -> GroundAction {
        GroundAction::new(
            AffordanceId::new(name).unwrap(),
            EntityId(1),
            vec![Value::Entity(input)],
        )
    }

    #[test]
    fn refusal_excludes_the_exact_pending_grounding_and_discards_the_stale_tail() {
        let refused = action("try", EntityId(2));
        let stale = action("finish", EntityId(3));
        let mut pursuit = Driver::new(EntityId(1), Formula::default());
        pursuit.pending = Some(refused.clone());
        pursuit.remaining.push(stale);

        pursuit.record(&Ok(PerformOutcome::Refused(Refusal::Gate)));

        assert_eq!(pursuit.excluded, vec![refused]);
        assert!(pursuit.remaining.is_empty());
        assert!(pursuit.pending.is_none());
    }

    #[test]
    fn commitment_preserves_the_remaining_plan() {
        let pending = action("start", EntityId(2));
        let next = action("finish", EntityId(3));
        let mut pursuit = Driver::new(EntityId(1), Formula::default());
        pursuit.pending = Some(pending);
        pursuit.remaining.push(next.clone());

        pursuit.record(&Ok(PerformOutcome::Committed(ActionOutcome::empty())));

        assert!(pursuit.excluded.is_empty());
        assert_eq!(pursuit.remaining, vec![next]);
    }

    #[test]
    fn an_error_stops_the_pursuit_without_excluding_the_grounding() {
        let world = World::new();
        let registry = AffordanceRegistry::empty(&world).unwrap();
        let planner = Planner::new(&UnitCost);
        let failing = action("try", EntityId(2));
        let mut pursuit = Driver::new(EntityId(1), Formula::default());
        pursuit.pending = Some(failing.clone());
        pursuit.remaining.push(action("finish", EntityId(3)));

        pursuit.record(&Err(PerformError::DeterministicRefusal {
            affordance: failing.affordance().clone(),
            reason: "late veto".into(),
        }));

        assert!(pursuit.excluded.is_empty());
        assert!(pursuit.remaining.is_empty());
        assert_eq!(
            pursuit.next(&planner, &registry, &[], &world),
            Next::Complete(Progress::Failed)
        );
    }

    struct ExecutionFixture {
        world: World,
        registry: AffordanceRegistry,
        actor: EntityId,
        item: EntityId,
        bad: EntityId,
        good: EntityId,
        goal: Formula,
    }

    fn execution_fixture(with_take: bool, refuse_bad: bool) -> ExecutionFixture {
        let mut world = World::new();
        let actor = world.spawn(EntityBuilder::new()).unwrap();
        let item = world.spawn(EntityBuilder::new()).unwrap();
        let bad = world
            .spawn({
                let mut builder = EntityBuilder::new();
                builder.add(Description("bad tool".into()));
                builder
            })
            .unwrap();
        let good = world
            .spawn({
                let mut builder = EntityBuilder::new();
                builder.add(Description("good tool".into()));
                builder
            })
            .unwrap();
        if !with_take {
            world.move_entity(item, actor).unwrap();
        }

        let containment = musce_action::schema::RelationId::new(Containment::TARGET_TAG).unwrap();
        let marker = ComponentId::new(Locus::TAG).unwrap();
        let tool_marker = ComponentId::new(Description::TAG).unwrap();
        let item_parameter = ParameterId::new("item").unwrap();
        let tool_parameter = ParameterId::new("tool").unwrap();
        let mut state = StateRegistry::new();
        state.register_relation::<Containment>().unwrap();
        state.register_component::<Locus>().unwrap();
        state.register_component::<Description>().unwrap();
        let mut builder = AffordanceRegistryBuilder::new(state);

        if with_take {
            let take = AffordanceSchema::new(
                AffordanceId::new("take").unwrap(),
                "take",
                vec![
                    Parameter::new(
                        item_parameter.clone(),
                        "item",
                        ValueSort::Entity,
                        ParameterMode::Input,
                        0,
                    )
                    .unwrap(),
                ],
                Vec::new(),
                vec![Effect::SetRelation {
                    source: Term::Input(item_parameter),
                    relation: containment.clone(),
                    target: Term::Actor,
                }],
                Gate::Open,
                Resolution::Deterministic,
            );
            builder
                .register(take, |ctx, action| {
                    let item = action.inputs()[0]
                        .as_entity()
                        .expect("the performer validates the entity input");
                    ctx.world.move_entity(item, ctx.actor()).unwrap();
                    HandlerOutcome::committed(ActionOutcome::empty())
                })
                .unwrap();
        }

        let finish = AffordanceSchema::new(
            AffordanceId::new("finish").unwrap(),
            "finish",
            vec![
                Parameter::new(
                    tool_parameter.clone(),
                    "tool",
                    ValueSort::Entity,
                    ParameterMode::Input,
                    0,
                )
                .unwrap(),
            ],
            vec![
                Guard::new(
                    Formula::all(vec![Condition::RelationTarget {
                        source: Term::Constant(Value::Entity(item)),
                        relation: containment,
                        target: OptionalEntity::Is(Term::Actor),
                    }]),
                    "item is not held",
                ),
                Guard::new(
                    Formula::all(vec![Condition::ComponentPresent {
                        entity: Term::Input(tool_parameter),
                        component: tool_marker,
                        present: true,
                    }]),
                    "not a tool",
                ),
            ],
            vec![Effect::SetComponent {
                entity: Term::Actor,
                component: marker.clone(),
            }],
            Gate::Open,
            Resolution::Contested,
        );
        builder
            .register(finish, move |ctx, action| {
                let tool = action.inputs()[0]
                    .as_entity()
                    .expect("the performer validates the entity input");
                if refuse_bad && tool == bad {
                    return HandlerOutcome::refused("bad tool refused");
                }
                ctx.world.insert(ctx.actor(), Locus).unwrap();
                HandlerOutcome::committed(ActionOutcome::empty())
            })
            .unwrap();
        let registry = builder.build(&world).unwrap();
        let goal = Formula::all(vec![Condition::ComponentPresent {
            entity: Term::Actor,
            component: marker,
            present: true,
        }]);
        ExecutionFixture {
            world,
            registry,
            actor,
            item,
            bad,
            good,
            goal,
        }
    }

    fn perform(
        world: &mut World,
        registry: &AffordanceRegistry,
        action: &GroundAction,
    ) -> Result<PerformOutcome, PerformError> {
        let mut out: Vec<Outbound> = Vec::new();
        let mut ctx = SystemCtx::new(world, registry, 0, SystemTime::UNIX_EPOCH, &[], &mut out);
        ctx.perform(&Verdict::guest(), action)
    }

    #[test]
    fn real_refusal_replans_from_committed_partial_progress() {
        let mut fixture = execution_fixture(true, true);
        let planner = Planner::new(&UnitCost);
        let known = [fixture.item, fixture.bad, fixture.good];
        let mut driver = Driver::new(fixture.actor, fixture.goal.clone());

        let Next::Action(take) = driver.next(&planner, &fixture.registry, &known, &fixture.world)
        else {
            panic!("expected take");
        };
        assert_eq!(take.affordance().as_str(), "take");
        let result = perform(&mut fixture.world, &fixture.registry, &take);
        assert!(matches!(result, Ok(PerformOutcome::Committed(_))));
        driver.record(&result);

        let Next::Action(refused) =
            driver.next(&planner, &fixture.registry, &known, &fixture.world)
        else {
            panic!("expected contested finish");
        };
        assert_eq!(refused.inputs(), [Value::Entity(fixture.bad)]);
        let result = perform(&mut fixture.world, &fixture.registry, &refused);
        assert!(matches!(result, Ok(PerformOutcome::Refused(_))));
        driver.record(&result);

        let Next::Action(replacement) =
            driver.next(&planner, &fixture.registry, &known, &fixture.world)
        else {
            panic!("expected alternate finish");
        };
        assert_eq!(replacement.affordance().as_str(), "finish");
        assert_eq!(replacement.inputs(), [Value::Entity(fixture.good)]);
        assert_eq!(
            fixture.world.container_of(fixture.item),
            Some(fixture.actor)
        );
        let result = perform(&mut fixture.world, &fixture.registry, &replacement);
        assert!(matches!(result, Ok(PerformOutcome::Committed(_))));
        driver.record(&result);
        assert_eq!(
            driver.next(&planner, &fixture.registry, &known, &fixture.world),
            Next::Complete(Progress::Achieved)
        );
    }

    #[test]
    fn stale_grounding_is_refused_then_replanned_to_a_live_entity() {
        let mut fixture = execution_fixture(false, false);
        let planner = Planner::new(&UnitCost);
        let known = [fixture.item, fixture.bad, fixture.good];
        let mut driver = Driver::new(fixture.actor, fixture.goal.clone());

        let Next::Action(stale) = driver.next(&planner, &fixture.registry, &known, &fixture.world)
        else {
            panic!("expected first finish");
        };
        assert_eq!(stale.inputs(), [Value::Entity(fixture.bad)]);
        fixture.world.despawn(fixture.bad);
        let result = perform(&mut fixture.world, &fixture.registry, &stale);
        assert!(matches!(
            result,
            Ok(PerformOutcome::Refused(Refusal::DeadInput { slot: 0, entity })) if entity == fixture.bad
        ));
        driver.record(&result);

        let Next::Action(replacement) =
            driver.next(&planner, &fixture.registry, &known, &fixture.world)
        else {
            panic!("expected live replacement");
        };
        assert_eq!(replacement.inputs(), [Value::Entity(fixture.good)]);
        let result = perform(&mut fixture.world, &fixture.registry, &replacement);
        assert!(matches!(result, Ok(PerformOutcome::Committed(_))));
        driver.record(&result);
        assert_eq!(
            driver.next(&planner, &fixture.registry, &known, &fixture.world),
            Next::Complete(Progress::Achieved)
        );
    }
}

//! Scheduler-independent canonical pursuit state.

use std::collections::BTreeMap;

use musce_action::schema::{AffordanceId, Formula, GroundAction, ParameterId, ValueSort};
use musce_action::state::WitnessDomain;
use musce_action::{Abort, AffordanceRegistry, Meter, PerformError, PerformOutcome, Verdict};
use musce_core::{EntityId, World};

use crate::plan::{PlanArgument, PlanError, Policy, Query, StepId, Weights};
use crate::{GoalError, evaluate_goal};

/// `Abandoned` covers no route within the horizon and a search that ran out
/// of budget. `Failed` follows a perform error: the pursuit stopped without
/// excluding the grounding, because an error says nothing about whether it
/// applies. `GoalError`, `PlanError`, and `UnresolvedResult` stop the pursuit;
/// a later beat request reports `Failed`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Progress {
    Achieved,
    Abandoned,
    Failed,
    GoalError(GoalError),
    PlanError(PlanError),
    /// The route's `step` reads a result an earlier step creates. The driver
    /// runs only routes whose inputs are all Known values.
    UnresolvedResult(StepId),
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
    horizon: usize,
    budget: u64,
    remaining: Vec<GroundAction>,
    excluded: Vec<GroundAction>,
    pending: Option<GroundAction>,
    replans: usize,
    failed: bool,
}

impl Driver {
    /// Each replan searches routes of at most `horizon` actions and spends at
    /// most `budget` meter units.
    pub fn new(actor: EntityId, goal: Formula, horizon: usize, budget: u64) -> Self {
        Self {
            actor,
            goal,
            horizon,
            budget,
            remaining: Vec::new(),
            excluded: Vec::new(),
            pending: None,
            replans: 0,
            failed: false,
        }
    }

    /// The next beat toward the goal. `known` is every entity the actor knows:
    /// the goal's witness domain and every input's Known values. The planner
    /// checks gates against `verdict`, which the caller performs with.
    pub fn next(
        &mut self,
        registry: &AffordanceRegistry,
        verdict: &Verdict,
        weights: &dyn Weights,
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
        let query = Query {
            registry,
            world,
            goal: &self.goal,
            horizon: self.horizon,
            weights,
            actor: self.actor,
            verdict,
            policy: Policy {
                deterministic: true,
                contested: true,
            },
            known: known_inputs(registry, known),
            witness: WitnessDomain::LiveKnown(known),
            excluded: self.excluded.clone(),
        };
        let route = match query.plan(&mut Meter::new(self.budget)) {
            Ok(Some(route)) => route,
            Ok(None) | Err(Abort::Exhausted) => return Next::Complete(Progress::Abandoned),
            Err(Abort::Error(error)) => {
                self.failed = true;
                return Next::Complete(Progress::PlanError(error));
            }
        };
        if route.steps.is_empty() {
            tracing::error!("planner returned an empty route for a false live goal");
            return Next::Complete(Progress::Abandoned);
        }
        let reference = route.steps.iter().find(|step| {
            step.planned
                .inputs
                .iter()
                .any(|input| matches!(input, PlanArgument::ResultRef { .. }))
        });
        if let Some(step) = reference {
            self.failed = true;
            return Next::Complete(Progress::UnresolvedResult(step.planned.step));
        }
        self.remaining = route.steps.into_iter().map(|step| step.action).collect();
        self.next(registry, verdict, weights, known, world)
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

/// `known` as the Known values of every Entity input of every schema.
fn known_inputs(
    registry: &AffordanceRegistry,
    known: &[EntityId],
) -> BTreeMap<(AffordanceId, ParameterId), Vec<EntityId>> {
    registry
        .schemas()
        .flat_map(|schema| {
            schema
                .inputs()
                .filter(|input| *input.sort() == ValueSort::Entity)
                .map(|input| ((schema.id().clone(), input.id().clone()), known.to_vec()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use musce_action::schema::{
        ActionOutcome, AffordanceId, AffordanceSchema, ComponentId, Condition, Effect, Guard,
        Local, LocalId, OptionalEntity, Parameter, ParameterId, ParameterMode, Resolution, Term,
        Value, ValueSort,
    };
    use musce_action::state::StateRegistry;
    use musce_action::{
        AffordanceRegistryBuilder, Gate, HandlerOutcome, Outbound, Refusal, SystemCtx, Verdict,
    };
    use musce_core::EntityBuilder;
    use musce_core::{Containment, Description, Locus, NamedComponent, Relation};
    use std::time::SystemTime;

    use crate::plan::Unit;
    use musce_action::CapRegistry;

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
        let mut pursuit = Driver::new(EntityId(1), Formula::default(), 0, u64::MAX);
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
        let mut pursuit = Driver::new(EntityId(1), Formula::default(), 0, u64::MAX);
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
        let failing = action("try", EntityId(2));
        let mut pursuit = Driver::new(EntityId(1), Formula::default(), 0, u64::MAX);
        pursuit.pending = Some(failing.clone());
        pursuit.remaining.push(action("finish", EntityId(3)));

        pursuit.record(&Err(PerformError::DeterministicRefusal {
            affordance: failing.affordance().clone(),
            reason: "late veto".into(),
        }));

        assert!(pursuit.excluded.is_empty());
        assert!(pursuit.remaining.is_empty());
        assert_eq!(
            pursuit.next(&registry, &Verdict::guest(), &Unit, &[], &world),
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
        let known = [fixture.item, fixture.bad, fixture.good];
        let mut driver = Driver::new(fixture.actor, fixture.goal.clone(), 2, u64::MAX);

        let Next::Action(take) = driver.next(
            &fixture.registry,
            &Verdict::guest(),
            &Unit,
            &known,
            &fixture.world,
        ) else {
            panic!("expected take");
        };
        assert_eq!(take.affordance().as_str(), "take");
        let result = perform(&mut fixture.world, &fixture.registry, &take);
        assert!(matches!(result, Ok(PerformOutcome::Committed(_))));
        driver.record(&result);

        let Next::Action(refused) = driver.next(
            &fixture.registry,
            &Verdict::guest(),
            &Unit,
            &known,
            &fixture.world,
        ) else {
            panic!("expected contested finish");
        };
        assert_eq!(refused.inputs(), [Value::Entity(fixture.bad)]);
        let result = perform(&mut fixture.world, &fixture.registry, &refused);
        assert!(matches!(result, Ok(PerformOutcome::Refused(_))));
        driver.record(&result);

        let Next::Action(replacement) = driver.next(
            &fixture.registry,
            &Verdict::guest(),
            &Unit,
            &known,
            &fixture.world,
        ) else {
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
            driver.next(
                &fixture.registry,
                &Verdict::guest(),
                &Unit,
                &known,
                &fixture.world
            ),
            Next::Complete(Progress::Achieved)
        );
    }

    #[test]
    fn stale_grounding_is_refused_then_replanned_to_a_live_entity() {
        let mut fixture = execution_fixture(false, false);
        let known = [fixture.item, fixture.bad, fixture.good];
        let mut driver = Driver::new(fixture.actor, fixture.goal.clone(), 2, u64::MAX);

        let Next::Action(stale) = driver.next(
            &fixture.registry,
            &Verdict::guest(),
            &Unit,
            &known,
            &fixture.world,
        ) else {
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

        let Next::Action(replacement) = driver.next(
            &fixture.registry,
            &Verdict::guest(),
            &Unit,
            &known,
            &fixture.world,
        ) else {
            panic!("expected live replacement");
        };
        assert_eq!(replacement.inputs(), [Value::Entity(fixture.good)]);
        let result = perform(&mut fixture.world, &fixture.registry, &replacement);
        assert!(matches!(result, Ok(PerformOutcome::Committed(_))));
        driver.record(&result);
        assert_eq!(
            driver.next(
                &fixture.registry,
                &Verdict::guest(),
                &Unit,
                &known,
                &fixture.world
            ),
            Next::Complete(Progress::Achieved)
        );
    }

    /// A registry of `schemas`, each Deterministic, whose
    /// handlers never run.
    fn planning_only(world: &World, schemas: Vec<AffordanceSchema>) -> AffordanceRegistry {
        let mut state = StateRegistry::new();
        state.register_relation::<Containment>().unwrap();
        state.register_component::<Locus>().unwrap();
        let mut builder = AffordanceRegistryBuilder::new(state);
        for schema in schemas {
            builder
                .register(schema, |_, _| unreachable!("planning only"))
                .unwrap();
        }
        builder.build(world).unwrap()
    }

    fn schema(
        name: &str,
        parameters: Vec<Parameter>,
        guards: Vec<Guard>,
        effects: Vec<Effect>,
        gate: Gate,
    ) -> AffordanceSchema {
        AffordanceSchema::new(
            AffordanceId::new(name).unwrap(),
            name,
            parameters,
            guards,
            effects,
            gate,
            Resolution::Deterministic,
        )
    }

    fn entity(name: &str, mode: ParameterMode) -> Parameter {
        Parameter::new(
            ParameterId::new(name).unwrap(),
            name,
            ValueSort::Entity,
            mode,
            0,
        )
        .unwrap()
    }

    /// `mark(target)` gives the actor `Locus`, the goal `marked` names.
    fn mark(gate: Gate, guards: Vec<Guard>) -> AffordanceSchema {
        schema(
            "mark",
            vec![entity("target", ParameterMode::Input)],
            guards,
            vec![Effect::SetComponent {
                entity: Term::Actor,
                component: ComponentId::new(Locus::TAG).unwrap(),
            }],
            gate,
        )
    }

    fn marked() -> Formula {
        Formula::all(vec![Condition::ComponentPresent {
            entity: Term::Actor,
            component: ComponentId::new(Locus::TAG).unwrap(),
            present: true,
        }])
    }

    #[test]
    fn a_route_through_a_created_result_stops_the_pursuit() {
        let mut world = World::new();
        let actor = world.spawn(EntityBuilder::new()).unwrap();
        let make = schema(
            "make",
            vec![entity("made", ParameterMode::Result)],
            Vec::new(),
            vec![Effect::Create {
                result: ParameterId::new("made").unwrap(),
            }],
            Gate::Open,
        );
        let registry = planning_only(&world, vec![make, mark(Gate::Open, Vec::new())]);
        let mut driver = Driver::new(actor, marked(), 2, u64::MAX);
        let next =
            |driver: &mut Driver| driver.next(&registry, &Verdict::guest(), &Unit, &[], &world);
        assert_eq!(
            next(&mut driver),
            Next::Complete(Progress::UnresolvedResult(StepId(1)))
        );
        assert_eq!(next(&mut driver), Next::Complete(Progress::Failed));
    }

    #[test]
    fn the_gate_reads_the_callers_verdict() {
        let mut world = World::new();
        let actor = world.spawn(EntityBuilder::new()).unwrap();
        let target = world.spawn(EntityBuilder::new()).unwrap();
        let cap = CapRegistry::new().register("build");
        let registry = planning_only(&world, vec![mark(Gate::Cap(cap), Vec::new())]);
        let su = Verdict::new(Default::default(), true);
        for (verdict, expected) in [
            (Verdict::guest(), Next::Complete(Progress::Abandoned)),
            (su, Next::Action(action_by(actor, "mark", target))),
        ] {
            let mut driver = Driver::new(actor, marked(), 1, u64::MAX);
            assert_eq!(
                driver.next(&registry, &verdict, &Unit, &[target], &world),
                expected
            );
        }
    }

    fn action_by(actor: EntityId, name: &str, input: EntityId) -> GroundAction {
        GroundAction::new(
            AffordanceId::new(name).unwrap(),
            actor,
            vec![Value::Entity(input)],
        )
    }

    #[test]
    fn running_out_of_budget_abandons_the_pursuit() {
        let fixture = execution_fixture(true, false);
        let known = [fixture.item, fixture.bad, fixture.good];
        for (budget, planned) in [(1, false), (u64::MAX, true)] {
            let mut driver = Driver::new(fixture.actor, fixture.goal.clone(), 2, budget);
            let next = driver.next(
                &fixture.registry,
                &Verdict::guest(),
                &Unit,
                &known,
                &fixture.world,
            );
            assert_eq!(matches!(next, Next::Action(_)), planned, "budget {budget}");
            if !planned {
                assert_eq!(next, Next::Complete(Progress::Abandoned));
            }
        }
    }

    #[test]
    fn a_plan_error_stops_the_pursuit() {
        let fixture = execution_fixture(true, false);
        let unallocated = EntityId(fixture.world.next_id());
        let known = [fixture.item, unallocated];
        let mut driver = Driver::new(fixture.actor, fixture.goal.clone(), 2, u64::MAX);
        let mut next = || {
            driver.next(
                &fixture.registry,
                &Verdict::guest(),
                &Unit,
                &known,
                &fixture.world,
            )
        };
        assert_eq!(
            next(),
            Next::Complete(Progress::PlanError(PlanError::NamedAboveFrontier(
                unallocated
            )))
        );
        assert_eq!(next(), Next::Complete(Progress::Failed));
    }

    #[test]
    fn a_guard_witness_must_be_known() {
        let mut world = World::new();
        let room = world
            .spawn({
                let mut builder = EntityBuilder::new();
                builder.add(Locus);
                builder
            })
            .unwrap();
        let actor = world.spawn(EntityBuilder::new()).unwrap();
        world.move_entity(actor, room).unwrap();
        let target = world.spawn(EntityBuilder::new()).unwrap();
        let somewhere = LocalId::new("somewhere").unwrap();
        let placed = mark(
            Gate::Open,
            vec![Guard::new(
                Formula::new(
                    vec![Local::new(somewhere.clone(), ValueSort::Entity)],
                    vec![Condition::LocusOf {
                        entity: Term::Actor,
                        locus: OptionalEntity::Is(Term::Local(somewhere)),
                    }],
                ),
                "nowhere",
            )],
        );
        let registry = planning_only(&world, vec![placed]);
        for (known, planned) in [(vec![target], false), (vec![target, room], true)] {
            let mut driver = Driver::new(actor, marked(), 1, u64::MAX);
            let next = driver.next(&registry, &Verdict::guest(), &Unit, &known, &world);
            assert_eq!(matches!(next, Next::Action(_)), planned, "known {known:?}");
        }
    }

    #[test]
    fn a_text_input_takes_no_known_values() {
        let mut world = World::new();
        let actor = world.spawn(EntityBuilder::new()).unwrap();
        let target = world.spawn(EntityBuilder::new()).unwrap();
        let say = schema(
            "say",
            vec![
                Parameter::new(
                    ParameterId::new("words").unwrap(),
                    "words",
                    ValueSort::Text,
                    ParameterMode::Input,
                    0,
                )
                .unwrap(),
            ],
            Vec::new(),
            Vec::new(),
            Gate::Open,
        );
        let registry = planning_only(&world, vec![say, mark(Gate::Open, Vec::new())]);
        let mut driver = Driver::new(actor, marked(), 1, u64::MAX);
        assert_eq!(
            driver.next(&registry, &Verdict::guest(), &Unit, &[target], &world),
            Next::Action(action_by(actor, "mark", target))
        );
    }
}

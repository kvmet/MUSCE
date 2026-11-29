//! Scheduler-independent canonical pursuit state.

use std::collections::BTreeMap;

use musce_action::schema::{
    ActionOutcome, AffordanceId, Formula, GroundAction, ParameterId, Value, ValueSort,
};
use musce_action::state::{Expected, Node, Observation, WitnessDomain};
use musce_action::{Abort, AffordanceRegistry, Meter, PerformError, PerformOutcome, Verdict};
use musce_core::{EntityId, World};

use crate::plan::{
    Bindings, PlanArgument, PlanError, PlannedAction, Policy, Query, StepId, Weights,
};
use crate::{GoalError, evaluate_goal};

/// `Abandoned` covers no route within the horizon and a search that ran out
/// of budget. `Failed` follows a perform error: the pursuit stopped without
/// excluding the grounding, because an error says nothing about whether it
/// applies. `GoalError`, `PlanError`, and `Mismatch` stop the pursuit; a
/// later beat request reports `Failed`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Progress {
    Achieved,
    Abandoned,
    Failed,
    GoalError(GoalError),
    PlanError(PlanError),
    /// The committed `step` matches none of its modeled successors from the
    /// world it started in, so its handler broke the effect contract (D5.3).
    Mismatch(StepId),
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
    remaining: Vec<PlannedAction>,
    /// The results the current route's committed steps produced.
    bindings: Bindings,
    excluded: Vec<GroundAction>,
    pending: Option<Pending>,
    replans: usize,
    failed: bool,
    /// What the next beat request reports once the pursuit stops in `record`.
    stopped: Option<Progress>,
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
            bindings: Bindings::default(),
            excluded: Vec::new(),
            pending: None,
            replans: 0,
            failed: false,
            stopped: None,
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
            return Next::Complete(self.stopped.take().unwrap_or(Progress::Failed));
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
        if !self.remaining.is_empty() {
            let planned = self.remaining.remove(0);
            match self.dispatch(registry, &planned, world) {
                Ok(Some(pending)) => {
                    let action = pending.action.clone();
                    self.pending = Some(pending);
                    return Next::Action(action);
                }
                Ok(None) => self.remaining.clear(),
                Err(error) => {
                    self.remaining.clear();
                    self.failed = true;
                    return Next::Complete(Progress::PlanError(error));
                }
            }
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
        self.remaining = route.steps.into_iter().map(|step| step.planned).collect();
        self.bindings = Bindings::default();
        self.next(registry, verdict, weights, known, world)
    }

    /// `planned` as a ground action, each result reference replaced by the
    /// entity its step committed, with the successors its commit is checked
    /// against. `None` when the action is excluded or has no successor at
    /// `world`.
    fn dispatch(
        &self,
        registry: &AffordanceRegistry,
        planned: &PlannedAction,
        world: &World,
    ) -> Result<Option<Pending>, PlanError> {
        let schema = registry
            .schema(&planned.affordance)
            .ok_or_else(|| PlanError::UnknownAffordance(planned.affordance.clone()))?;
        let inputs = planned
            .inputs
            .iter()
            .map(|input| match input {
                PlanArgument::Known(entity) => Ok(Value::Entity(*entity)),
                PlanArgument::ResultRef { step, result } => self
                    .bindings
                    .get(*step, result)
                    .map(Value::Entity)
                    .ok_or_else(|| PlanError::MissingBinding {
                        step: *step,
                        result: result.clone(),
                    }),
            })
            .collect::<Result<Vec<_>, _>>()?;
        let action = GroundAction::new(planned.affordance.clone(), self.actor, inputs);
        if self.excluded.contains(&action) {
            return Ok(None);
        }
        let state = registry.state();
        let successors = state
            .successors(
                &Node::new(world),
                schema,
                &action,
                &mut Meter::new(u64::MAX),
            )
            .map_err(|abort| match abort {
                Abort::Error(error) => PlanError::Successor(error),
                Abort::Exhausted => unreachable!("one step's successors cannot charge u64::MAX"),
            })?
            .into_iter()
            .map(|successor| Ok((successor.outcome, successor.node.expected(state)?)))
            .collect::<Result<Vec<_>, _>>()
            .map_err(PlanError::Evaluation)?;
        if successors.is_empty() {
            return Ok(None);
        }
        Ok(Some(Pending {
            step: planned.step,
            action,
            results: schema
                .results()
                .map(|result| (result.id().clone(), usize::from(result.slot())))
                .collect(),
            baseline: state.observe(world).map_err(PlanError::Evaluation)?,
            successors,
        }))
    }

    /// Classify the pending beat's perform result against `world`, the world
    /// right after the commit. A commit supported by a modeled successor binds
    /// the step's results; any other commit stops the pursuit as `Mismatch`. A
    /// refusal excludes the grounding and replans; an error stops the pursuit
    /// as `Failed`.
    pub fn record(
        &mut self,
        registry: &AffordanceRegistry,
        world: &World,
        result: &Result<PerformOutcome, PerformError>,
    ) {
        let pending = self.pending.take().expect("no pursuit beat is pending");
        match result {
            Ok(PerformOutcome::Committed(outcome)) => {
                let candidates: Vec<&Expected> = pending
                    .successors
                    .iter()
                    .filter(|(modeled, _)| modeled.results() == outcome.results())
                    .map(|(_, expected)| expected)
                    .collect();
                match registry
                    .state()
                    .supporting(&pending.baseline, &candidates, world)
                {
                    Ok(Some(_)) => {
                        for (result, slot) in pending.results {
                            let entity = outcome.results()[slot]
                                .as_entity()
                                .expect("a supported tuple equals a modeled Entity tuple");
                            self.bindings.bind(pending.step, result, entity);
                        }
                    }
                    Ok(None) => self.stop(Progress::Mismatch(pending.step)),
                    Err(error) => self.stop(Progress::PlanError(PlanError::Evaluation(error))),
                }
            }
            Ok(PerformOutcome::Refused(_)) => {
                self.excluded.push(pending.action);
                self.remaining.clear();
            }
            Err(_) => {
                self.remaining.clear();
                self.failed = true;
            }
        }
    }

    fn stop(&mut self, progress: Progress) {
        self.remaining.clear();
        self.failed = true;
        self.stopped = Some(progress);
    }
}

/// A dispatched beat: its route step, its resolved action, the slot of each
/// result its commit binds, the observation of the world it starts in, and
/// each modeled successor's results and writes.
struct Pending {
    step: StepId,
    action: GroundAction,
    results: Vec<(ParameterId, usize)>,
    baseline: Observation,
    successors: Vec<(ActionOutcome, Expected)>,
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
mod tests;

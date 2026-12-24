//! Scheduler-independent canonical pursuit state.

use musce_action::schema::{Action, ActionResults, Formula, ParameterId, Value};
use musce_action::state::{Baseline, Expected, Node, WitnessDomain};
use musce_action::{
    Abort, AffordanceRegistry, Meter, PerformError, PerformOutcome, Refusal, Verdict,
};
use musce_core::{EntityId, World};

use crate::plan::{
    Bindings, Knowledge, PlanArgument, PlanError, PlannedAction, Request, ResolutionPolicy, StepId,
    Weights,
};
use crate::{GoalError, evaluate_goal};

/// `Abandoned` means a completed request found no accepted route.
/// `Failed` follows a perform error: the pursuit stopped without
/// excluding the action, because an error says nothing about whether it
/// applies. `GoalError`, `PlanError`, and `Mismatch` stop the pursuit; a
/// later turn reports `Failed`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Progress {
    Achieved,
    Abandoned,
    Exhausted,
    ReplanLimit,
    Failed,
    GoalError(GoalError),
    PlanError(PlanError),
    /// The committed `step` matches none of its modeled successors from the
    /// world it started in, so its handler broke the effect contract (D5.3).
    Mismatch(StepId),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Next {
    Action(Action),
    /// A live dispatch check failed before the handler could run.
    Blocked(Refusal),
    Excluded(StepId),
    /// Dispatch checks passed, but the live state admits no successor.
    Stale(StepId),
    Complete(Progress),
}

const MAX_REPLANS: usize = 64;

/// Persistent logical state for one pursuit. It owns no world or registry borrow,
/// so it may live across ticks. A turn, its perform, and `record` run back to
/// back: the commit check reads the world as dispatch saw it, so another
/// commit between them reads as a mismatch.
pub struct Driver {
    actor: EntityId,
    goal: Formula,
    horizon: usize,
    budget: u64,
    remaining: Vec<PlannedAction>,
    /// The results the current route's committed steps produced.
    bindings: Bindings,
    excluded: Vec<Action>,
    pending: Option<Pending>,
    replans: usize,
    failed: bool,
    /// What the next turn reports once the pursuit stops in `record`.
    stopped: Option<Progress>,
}

impl Driver {
    /// Each replan searches routes of at most `horizon` levels and spends at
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

    /// The next turn toward the goal, planning first whenever the pursuit has
    /// no route: [`Driver::turn`], then [`Driver::plan`] with this driver's
    /// budget, until one of them decides. The planner checks gates against
    /// `verdict`, which the caller performs with.
    pub fn next(
        &mut self,
        registry: &AffordanceRegistry,
        verdict: &Verdict,
        weights: &dyn Weights,
        knowledge: &Knowledge,
        world: &World,
    ) -> Next {
        loop {
            if let Some(next) = self.turn(registry, verdict, &knowledge.here, world) {
                return next;
            }
            let mut meter = Meter::new(self.budget);
            if let Some(progress) =
                self.plan(registry, verdict, weights, knowledge, world, &mut meter)
            {
                return Next::Complete(progress);
            }
        }
    }

    /// Only `Action` needs a perform and record. A block, exclusion or stale
    /// step drops the route. `None` requests a plan.
    pub fn turn(
        &mut self,
        registry: &AffordanceRegistry,
        verdict: &Verdict,
        known: &[EntityId],
        world: &World,
    ) -> Option<Next> {
        assert!(
            self.pending.is_none(),
            "record the pending turn before requesting another"
        );
        if self.failed {
            return Some(Next::Complete(
                self.stopped.take().unwrap_or(Progress::Failed),
            ));
        }
        if let Some(progress) = self.check_goal(registry, known, world) {
            return Some(Next::Complete(progress));
        }
        if self.remaining.is_empty() {
            return None;
        }
        let planned = self.remaining.remove(0);
        let next = self
            .dispatch(registry, verdict, &planned, world)
            .unwrap_or_else(|error| {
                self.failed = true;
                Next::Complete(Progress::PlanError(error))
            });
        if !matches!(next, Next::Action(_)) {
            self.remaining.clear();
        }
        Some(next)
    }

    /// Replace the route with one planned from `world` over `knowledge`
    /// (D4.13), charging `meter`.
    /// `None` when a route is installed or the goal already holds; otherwise
    /// the reason the attempt ended.
    pub fn plan(
        &mut self,
        registry: &AffordanceRegistry,
        verdict: &Verdict,
        weights: &dyn Weights,
        knowledge: &Knowledge,
        world: &World,
        meter: &mut Meter,
    ) -> Option<Progress> {
        assert!(
            self.pending.is_none(),
            "record the pending turn before planning"
        );
        if self.failed {
            return Some(Progress::Failed);
        }
        match self.check_goal(registry, &knowledge.here, world) {
            Some(Progress::Achieved) => return None,
            Some(progress) => return Some(progress),
            None => {}
        }
        if self.replans >= MAX_REPLANS {
            return Some(Progress::ReplanLimit);
        }
        self.replans += 1;
        let request = Request {
            registry,
            world,
            goal: &self.goal,
            horizon: self.horizon,
            weights,
            actor: self.actor,
            verdict,
            policy: ResolutionPolicy {
                deterministic: true,
                contested: true,
            },
            excluded: self.excluded.clone(),
        };
        let route = match request.plan(knowledge, meter) {
            Ok(Some(route)) => route,
            Ok(None) => return Some(Progress::Abandoned),
            Err(Abort::Exhausted) => return Some(Progress::Exhausted),
            Err(Abort::Error(error)) => {
                self.failed = true;
                return Some(Progress::PlanError(error));
            }
        };
        if route.steps.is_empty() {
            self.failed = true;
            return Some(Progress::PlanError(PlanError::EmptyRoute));
        }
        self.remaining = route.steps.into_iter().map(|step| step.planned).collect();
        self.bindings = Bindings::default();
        None
    }

    /// Forget the refused actions and the replan count, so the next planning
    /// run may try an action refused before.
    pub fn refresh(&mut self) {
        self.excluded.clear();
        self.replans = 0;
    }

    pub fn goal(&self) -> &Formula {
        &self.goal
    }

    /// `Achieved` when the goal holds, `GoalError` when it cannot be read, and
    /// `None` while it is false.
    fn check_goal(
        &mut self,
        registry: &AffordanceRegistry,
        known: &[EntityId],
        world: &World,
    ) -> Option<Progress> {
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
                Some(Progress::Achieved)
            }
            Ok(false) => None,
            Err(Abort::Error(error)) => {
                self.remaining.clear();
                self.failed = true;
                Some(Progress::GoalError(error))
            }
            Err(Abort::Exhausted) => unreachable!("one goal check cannot charge u64::MAX units"),
        }
    }

    /// D5.1 checks the live action before D5.3 tests for a stale step.
    fn dispatch(
        &mut self,
        registry: &AffordanceRegistry,
        verdict: &Verdict,
        planned: &PlannedAction,
        world: &World,
    ) -> Result<Next, PlanError> {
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
        let action = Action::new(planned.affordance.clone(), self.actor, inputs);
        match registry.blocked(
            schema,
            &action,
            verdict,
            world,
            WitnessDomain::Live,
            &mut Meter::new(u64::MAX),
        ) {
            Ok(Some(reason)) => return Ok(Next::Blocked(reason)),
            Ok(None) => {}
            Err(Abort::Error(error)) => return Err(PlanError::Evaluation(error)),
            Err(Abort::Exhausted) => unreachable!("one dispatch cannot charge u64::MAX"),
        }
        if self.excluded.contains(&action) {
            return Ok(Next::Excluded(planned.step));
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
            .map(|successor| Ok((successor.results, successor.node.expected(state)?)))
            .collect::<Result<Vec<_>, _>>()
            .map_err(PlanError::Evaluation)?;
        if successors.is_empty() {
            return Ok(Next::Stale(planned.step));
        }
        self.pending = Some(Pending {
            step: planned.step,
            action: action.clone(),
            results: schema
                .results()
                .map(|result| (result.id().clone(), usize::from(result.slot())))
                .collect(),
            baseline: state.baseline(world),
            successors,
        });
        Ok(Next::Action(action))
    }

    /// Classify the pending turn's perform result against `world`, the world
    /// right after the commit. A commit supported by a modeled successor binds
    /// the step's results; any other commit stops the pursuit as `Mismatch`. A
    /// refusal replans, and a handler's refusal also excludes the action;
    /// an error stops the pursuit as `Failed`.
    pub fn record(
        &mut self,
        registry: &AffordanceRegistry,
        world: &World,
        result: &Result<PerformOutcome, PerformError>,
    ) {
        let pending = self.pending.take().expect("no pursuit turn is pending");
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
            Ok(PerformOutcome::Refused(refusal)) => {
                // The planner reads every other refusal's cause, so a replan
                // from the app's current knowledge sees it. A handler's reason
                // is invisible to the planner, which would propose it again.
                if matches!(refusal, Refusal::Resolution { .. }) {
                    self.excluded.push(pending.action);
                }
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

/// A dispatched turn: its route step, its resolved action, the slot of each
/// result its commit binds, the observation of the world it starts in, and
/// each modeled successor's results and writes.
struct Pending {
    step: StepId,
    action: Action,
    results: Vec<(ParameterId, usize)>,
    baseline: Baseline,
    successors: Vec<(ActionResults, Expected)>,
}

#[cfg(test)]
pub(crate) mod tests;

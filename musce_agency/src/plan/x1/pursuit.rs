//! One request owns its goal. Each installed route owns its occurrence scope.

use super::replay::Dispatch;
use super::*;
use crate::goal::{goal_holds, goal_schema};
use crate::plan::{PlanError, Planned, StepId, Unit, evaluation};
use musce_action::state::Belief;
use musce_action::{Abort, Meter, PerformError, PerformOutcome, Refusal, SystemCtx};
use musce_core::World;
use std::collections::VecDeque;
use std::ops::ControlFlow;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Objective {
    State(Formula),
    Perform {
        action: PartialAction,
        constraint: Formula,
    },
}

impl Objective {
    pub(crate) fn same_request(&self, other: &Self) -> bool {
        if self == other {
            return true;
        }
        let (
            Self::Perform {
                action: a,
                constraint: x,
            },
            Self::Perform {
                action: b,
                constraint: y,
            },
        ) = (self, other)
        else {
            return false;
        };
        if a.affordance() != b.affordance() || x != y || a.bindings().len() != b.bindings().len() {
            return false;
        }
        let mut supplied: BTreeMap<_, _> = a
            .bindings()
            .iter()
            .map(|p| (p.parameter(), p.value()))
            .collect();
        b.bindings()
            .iter()
            .all(|p| supplied.remove(p.parameter()) == Some(p.value()))
    }
}

pub type Known = BTreeMap<(AffordanceId, ParameterId), Vec<EntityId>>;

/// Borrow app callbacks only for the current observation.
pub struct Inputs<'a> {
    pub costs: &'a dyn Costs,
    /// Guard domain for Perform search and replay. None shares the constraint's domain.
    pub perform_guards: Option<WitnessDomain<'a>>,
    pub excluded: Vec<Action>,
    pub rules: Vec<Rule<'a>>,
    pub results: BTreeMap<AffordanceId, ResultRequest<'a>>,
}

impl Default for Inputs<'_> {
    fn default() -> Self {
        Self {
            costs: &Unit,
            perform_guards: None,
            excluded: Vec::new(),
            rules: Vec::new(),
            results: BTreeMap::new(),
        }
    }
}

pub trait Policy: Send + Sync {
    fn known(&self, _world: &World, _actor: EntityId) -> Known {
        Known::new()
    }

    fn beliefs(&self, _world: &World, _actor: EntityId) -> Vec<Belief> {
        Vec::new()
    }

    /// Goal locals range over all live entities for None and no entities for an empty list.
    fn witnesses(&self, _world: &World, _actor: EntityId) -> Option<Vec<EntityId>> {
        None
    }

    fn inputs<'a>(&'a self, _world: &'a World, _actor: EntityId) -> Inputs<'a> {
        Inputs::default()
    }
}

impl Policy for () {}

pub struct Request {
    pub goal: Objective,
    pub policy: Box<dyn Policy>,
    pub resolution: ResolutionPolicy,
    pub search: u64,
    pub improvement: u64,
    pub replay: u64,
    pub default_step_cost: u64,
    pub max_plans: Option<NonZeroUsize>,
}

impl Request {
    fn prepare<'a>(
        &'a self,
        world: &'a World,
        actor: EntityId,
        refusals: &[Action],
        dispatch: bool,
        meter: &mut Meter,
    ) -> Planned<(Option<Vec<EntityId>>, Inputs<'a>)> {
        let mask = if dispatch && matches!(self.goal, Objective::State(_)) {
            None
        } else {
            meter.charge()?;
            self.policy.witnesses(world, actor)
        };
        meter.charge()?;
        let mut inputs = self.policy.inputs(world, actor);
        for action in refusals {
            meter.charge()?;
            meter.charge_n(action.inputs().len() as u64)?;
            inputs.excluded.push(action.clone());
        }
        Ok((mask, inputs))
    }

    pub fn new(
        goal: Objective,
        policy: impl Policy + 'static,
        search: u64,
        improvement: u64,
        replay: u64,
    ) -> Self {
        Self {
            goal,
            policy: Box::new(policy),
            search,
            improvement,
            replay,
            resolution: ResolutionPolicy {
                deterministic: true,
                contested: true,
            },
            default_step_cost: 1,
            max_plans: None,
        }
    }
}

#[derive(Debug)]
pub enum Update {
    Planned {
        cost: u64,
        stop: Stop,
    },
    EmptyBelief(Stop),
    NoRoute,
    SearchExhausted(Stop),
    ReplanLimit,
    Achieved,
    Blocked,
    Stale,
    DispatchExhausted,
    Refused(Action, Box<str>),
    Committed {
        step: Step,
        frontier: u64,
        next: Continuation,
    },
    PlanError(PlanError),
    PerformError(PerformError),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Continuation {
    Achieved,
    Keep,
    Replan,
    Replayed,
    Unsupported,
    Exhausted(ReplayLimit),
    Error(PlanError),
}

struct Actual {
    label: Label,
    results: ActionResults,
    frontier: u64,
}

pub(crate) struct Driver {
    actor: EntityId,
    horizon: usize,
    request: Request,
    known: Known,
    prior: Vec<Actual>,
    tail: VecDeque<(Label, Prediction)>,
    refusals: Vec<Action>,
    attempts: usize,
}

fn domain(mask: &Option<Vec<EntityId>>) -> WitnessDomain<'_> {
    mask.as_deref()
        .map_or(WitnessDomain::Live, WitnessDomain::LiveKnown)
}

fn outside_budget<T>(result: Planned<T>) -> Result<T, PlanError> {
    match result {
        Ok(v) => Ok(v),
        Err(Abort::Error(e)) => Err(e),
        Err(Abort::Exhausted) => Err(PlanError::Callback(
            "observation exceeded the meter range".into(),
        )),
    }
}

impl Driver {
    pub(crate) fn new(actor: EntityId, horizon: usize, request: Request) -> Self {
        Self {
            actor,
            horizon,
            request,
            known: Known::new(),
            prior: Vec::new(),
            tail: VecDeque::new(),
            refusals: Vec::new(),
            attempts: 0,
        }
    }

    pub(crate) fn goal(&self) -> &Objective {
        &self.request.goal
    }

    pub(crate) fn refresh(&mut self) {
        self.attempts = 0;
        self.refusals.clear();
    }

    pub(crate) fn check(&self, registry: &AffordanceRegistry, world: &World) -> Option<Update> {
        match self.satisfied(registry, world) {
            Ok(true) => Some(Update::Achieved),
            Err(e) => Some(Update::PlanError(e)),
            Ok(false) => None,
        }
    }

    fn satisfied(&self, registry: &AffordanceRegistry, world: &World) -> Result<bool, PlanError> {
        let Objective::State(f) = self.goal() else {
            return Ok(false);
        };
        let schema = goal_schema();
        registry
            .state()
            .validate_formula(f, &schema)
            .map_err(PlanError::InvalidGoal)?;
        if !validate::entity_terms(f, &schema) {
            return Err(PlanError::InvalidGoal(
                "formulas require Entity terms".into(),
            ));
        }
        let mask = self.request.policy.witnesses(world, self.actor);
        outside_budget(
            goal_holds(
                registry,
                self.actor,
                f,
                world,
                domain(&mask),
                &mut Meter::new(u64::MAX),
            )
            .map_err(evaluation),
        )
    }

    fn query<'a>(
        &'a self,
        registry: &'a AffordanceRegistry,
        verdict: &'a Verdict,
        root: &'a Node<'a>,
        known: Known,
        witnesses: WitnessDomain<'a>,
        inputs: Inputs<'a>,
    ) -> Query<'a> {
        let (goal, witness) = match self.goal() {
            Objective::State(f) => (Goal::State(f), witnesses),
            Objective::Perform { action, constraint } => (
                Goal::Perform {
                    action,
                    constraint,
                    witnesses,
                },
                inputs.perform_guards.unwrap_or(witnesses),
            ),
        };
        Query {
            registry,
            snapshot: root,
            actor: self.actor,
            horizon: self.horizon,
            verdict,
            costs: inputs.costs,
            policy: self.request.resolution,
            goal,
            known,
            witness,
            excluded: inputs.excluded,
            rules: inputs.rules,
            results: inputs.results,
            default_step_cost: self.request.default_step_cost,
            max_plans: self.request.max_plans,
        }
    }

    fn search(
        &self,
        registry: &AffordanceRegistry,
        world: &World,
        verdict: &Verdict,
        engine: &mut Meter,
    ) -> Result<(Answer, Known), PlanError> {
        let policy = &self.request.policy;
        let budget = self.request.search.min(engine.remaining());
        let mut meter = Meter::new(budget);
        let prepared = (|| {
            let mut root =
                Node::observed(world, registry.state(), &mut meter).map_err(evaluation)?;
            meter.charge()?;
            for belief in policy.beliefs(world, self.actor) {
                belief
                    .apply(&mut root, registry.state(), &mut meter)
                    .map_err(|err| match err {
                        Abort::Exhausted => Abort::Exhausted,
                        Abort::Error(e) => Abort::Error(PlanError::Belief(e)),
                    })?;
            }
            meter.charge()?;
            let known = policy.known(world, self.actor);
            let (mask, inputs) =
                self.request
                    .prepare(world, self.actor, &self.refusals, false, &mut meter)?;
            Ok((root, known, mask, inputs))
        })();
        let spent = budget - meter.remaining();
        engine.charge_n(spent).expect("preparation fits the engine");
        let (root, known, mask, inputs) = match prepared {
            Ok(parts) => parts,
            Err(Abort::Exhausted) => {
                let stop = if engine.remaining() == 0 {
                    Stop::Engine
                } else {
                    Stop::Search
                };
                return Ok((Answer::Exhausted(stop), Known::new()));
            }
            Err(Abort::Error(e)) => return Err(e),
        };
        let query = self.query(registry, verdict, &root, known, domain(&mask), inputs);
        let limits = Limits {
            engine: engine.remaining(),
            search: self.request.search - spent,
            improvement: self.request.improvement,
        };
        Ok((query.plan_metered(limits, engine)?, query.known))
    }

    pub(crate) fn discard_tail(&mut self) {
        self.tail.clear();
    }

    pub(crate) fn plan(
        &mut self,
        registry: &AffordanceRegistry,
        world: &World,
        verdict: &Verdict,
        engine: &mut Meter,
    ) -> Update {
        self.discard_tail();
        if let Some(update) = self.check(registry, world) {
            return update;
        }
        if self.attempts >= crate::driver::MAX_REPLANS {
            return Update::ReplanLimit;
        }
        self.attempts += 1;
        let (outcome, known) = match self.search(registry, world, verdict, engine) {
            Ok(pair) => pair,
            Err(e) => return Update::PlanError(e),
        };
        match outcome {
            Answer::NoRoute => Update::NoRoute,
            Answer::Exhausted(stop) => Update::SearchExhausted(stop),
            Answer::Found(route, stop) => {
                self.prior.clear();
                self.known = known;
                self.tail = route
                    .steps
                    .into_iter()
                    .map(|s| s.label)
                    .zip(route.predictions)
                    .collect();
                if self.tail.is_empty() {
                    Update::EmptyBelief(stop)
                } else {
                    Update::Planned {
                        cost: route.cost,
                        stop,
                    }
                }
            }
        }
    }

    fn prefix(&self) -> impl ExactSizeIterator<Item = Committed<'_>> {
        self.prior.iter().map(|e| Committed {
            label: &e.label,
            results: &e.results,
            frontier: e.frontier,
        })
    }

    fn execute(
        &mut self,
        ctx: &mut SystemCtx<'_>,
        verdict: &Verdict,
        label: &Label,
        meter: &mut Meter,
    ) -> ControlFlow<Update, (Action, ActionResults, bool, Bindings)> {
        let (world, registry) = ctx.planning();
        let dispatch = (|| {
            let root = Node::observed(world, registry.state(), meter).map_err(evaluation)?;
            let (mask, inputs) =
                self.request
                    .prepare(world, self.actor, &self.refusals, true, meter)?;
            let known = std::mem::take(&mut self.known);
            let mut query = self.query(registry, verdict, &root, known, domain(&mask), inputs);
            query.witness = WitnessDomain::Live;
            let result = query.dispatch(self.prefix(), label, self.tail.is_empty(), meter);
            self.known = query.known;
            result
        })();
        let (action, matched, store) = match dispatch {
            Ok(Dispatch::Ready(x, hit, store)) => (x, hit, store),
            Ok(Dispatch::Blocked) => return ControlFlow::Break(Update::Blocked),
            Ok(Dispatch::Stale) => return ControlFlow::Break(Update::Stale),
            Err(Abort::Exhausted) => return ControlFlow::Break(Update::DispatchExhausted),
            Err(Abort::Error(e)) => return ControlFlow::Break(Update::PlanError(e)),
        };
        match ctx.perform_x1(verdict, &action, meter) {
            Ok(PerformOutcome::Committed(results)) => {
                ControlFlow::Continue((action, results, matched, store))
            }
            Ok(PerformOutcome::Refused(Refusal::Resolution { reason })) => {
                self.refusals.push(action.clone());
                ControlFlow::Break(Update::Refused(action, reason))
            }
            Ok(PerformOutcome::Refused(_)) => ControlFlow::Break(Update::Blocked),
            Err(Abort::Exhausted) => ControlFlow::Break(Update::DispatchExhausted),
            Err(Abort::Error(e)) => ControlFlow::Break(Update::PerformError(e)),
        }
    }

    pub(crate) fn turn(
        &mut self,
        ctx: &mut SystemCtx<'_>,
        verdict: &Verdict,
        engine: &mut Meter,
    ) -> Option<Update> {
        let (world, registry) = ctx.planning();
        if let Some(update) = self.check(registry, world) {
            return Some(update);
        }
        let (label, prediction) = self.tail.pop_front()?;
        let (action, results, matched, mut bindings) =
            match self.execute(ctx, verdict, &label, engine) {
                ControlFlow::Continue(commit) => commit,
                ControlFlow::Break(update) => {
                    self.tail.clear();
                    return Some(update);
                }
            };
        let (world, _) = ctx.planning();
        let frontier = world.next_id();
        bindings.record(StepId(self.prior.len()), &results);
        self.prior.push(Actual {
            label: label.clone(),
            results: results.clone(),
            frontier,
        });
        let next = self
            .continue_after(ctx, verdict, matched, &prediction, &bindings, engine)
            .unwrap_or_else(Continuation::Error);
        if !matches!(next, Continuation::Keep | Continuation::Replayed) {
            self.tail.clear();
        }
        Some(Update::Committed {
            step: Step {
                label,
                action,
                results,
            },
            frontier,
            next,
        })
    }

    fn continue_after(
        &mut self,
        ctx: &SystemCtx<'_>,
        verdict: &Verdict,
        matched: bool,
        predicted: &Prediction,
        bindings: &Bindings,
        engine: &mut Meter,
    ) -> Result<Continuation, PlanError> {
        let (world, registry) = ctx.planning();
        if matched || self.satisfied(registry, world)? {
            return Ok(Continuation::Achieved);
        }
        if self.tail.is_empty() {
            return Ok(Continuation::Replan);
        }
        let mut unlimited = Meter::new(u64::MAX);
        let root = outside_budget(
            Node::observed(world, registry.state(), &mut unlimited).map_err(evaluation),
        )?;
        let mut cache = Retention::new(registry.state(), &root);
        let actual = outside_budget(cache.capture(&root, &mut unlimited).map_err(evaluation))?;
        if bindings == &predicted.bindings && actual == predicted.observation {
            return Ok(Continuation::Keep);
        }
        let replay = super::replay::bounded(self.request.replay, engine, |meter| {
            let (mask, inputs) =
                self.request
                    .prepare(world, self.actor, &self.refusals, false, meter)?;
            let known = std::mem::take(&mut self.known);
            let query = self.query(registry, verdict, &root, known, domain(&mask), inputs);
            let result =
                query.replay_steps(self.prefix(), self.tail.iter().map(|s| &s.0), meter, cache);
            self.known = query.known;
            result
        })?;
        Ok(match replay {
            Replay::Unsupported => Continuation::Unsupported,
            Replay::Exhausted(limit) => Continuation::Exhausted(limit),
            Replay::Witness(steps) => {
                self.tail = steps.into_iter().map(|(s, p)| (s.label, p)).collect();
                Continuation::Replayed
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::driver::tests::execution_fixture;

    #[test]
    fn state_dispatch_pays_for_inputs_and_each_refusal_without_a_mask() {
        struct NoMask;
        impl Policy for NoMask {
            fn witnesses(&self, _: &World, _: EntityId) -> Option<Vec<EntityId>> {
                panic!("dispatch uses live guard witnesses")
            }
        }
        let fx = execution_fixture(false, false);
        let request = Request::new(Objective::State(fx.goal), NoMask, 100, 0, 100);
        let refused = [Action::new(
            AffordanceId::new("finish").unwrap(),
            fx.actor,
            [fx.bad.into()],
        )];
        for units in 0..3 {
            assert!(matches!(
                request.prepare(&fx.world, fx.actor, &refused, true, &mut Meter::new(units)),
                Err(Abort::Exhausted)
            ));
        }
        let (mask, inputs) = request
            .prepare(&fx.world, fx.actor, &refused, true, &mut Meter::new(3))
            .unwrap();
        assert!(mask.is_none());
        assert_eq!(inputs.excluded, refused);
    }

    #[test]
    fn a_failed_replacement_releases_the_old_predictions() {
        struct Tool(EntityId);
        impl Policy for Tool {
            fn known(&self, _: &World, _: EntityId) -> Known {
                [(
                    (
                        AffordanceId::new("finish").unwrap(),
                        ParameterId::new("tool").unwrap(),
                    ),
                    vec![self.0],
                )]
                .into()
            }
        }
        let fx = execution_fixture(false, false);
        let request = Request::new(Objective::State(fx.goal), Tool(fx.good), 100_000, 0, 100);
        let mut driver = Driver::new(fx.actor, 2, request);
        let verdict = Verdict::guest();
        assert!(matches!(
            driver.plan(&fx.registry, &fx.world, &verdict, &mut Meter::new(100_000)),
            Update::Planned { .. }
        ));
        assert_eq!(driver.tail.len(), 1);
        assert!(matches!(
            driver.plan(&fx.registry, &fx.world, &verdict, &mut Meter::new(0)),
            Update::SearchExhausted(Stop::Engine)
        ));
        assert!(driver.tail.is_empty());
    }
}

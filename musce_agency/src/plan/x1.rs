//! X1-D2.5 through D2.8. Search over canonical predictions, one occurrence per edge.

use std::collections::BTreeMap;
use std::num::NonZeroUsize;
use std::rc::Rc;

use musce_action::schema::{
    Action, ActionResults, AffordanceId, AffordanceSchema, Formula, ParameterId, PartialAction,
    Value,
};
use musce_action::state::{Node, Observation, ResultRequest, Retention, WitnessDomain};
use musce_action::{AffordanceRegistry, Verdict};
use musce_core::EntityId;

use super::{Bindings, PlannedAction, ResolutionPolicy};

mod edges;
pub mod pursuit;
mod replay;
pub use replay::{Committed, Replay, ReplayLimit};
mod search;
mod validate;

pub enum Goal<'q> {
    State(&'q Formula),
    Perform {
        action: &'q PartialAction,
        constraint: &'q Formula,
        witnesses: WitnessDomain<'q>,
    },
}

/// Omitted inputs match any resolved value. The condition reads the predecessor.
#[derive(Clone, Copy)]
pub struct Rule<'q> {
    pub action: &'q PartialAction,
    pub condition: Option<&'q Formula>,
    pub witnesses: WitnessDomain<'q>,
}

/// Entity arguments and fixed payloads each follow input slot order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Label {
    pub planned: PlannedAction,
    pub payload: Box<[Value]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub label: Label,
    pub action: Action,
    pub results: ActionResults,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Route {
    pub steps: Vec<Step>,
    pub cost: u64,
    pub predictions: Vec<Prediction>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prediction {
    pub observation: Observation,
    pub bindings: Bindings,
}

impl Point<'_> {
    fn retain_observation(
        &self,
        cache: &mut Retention<'_>,
        meter: &mut musce_action::Meter,
    ) -> super::Planned<Observation> {
        let observation = cache
            .capture(&self.node, meter)
            .map_err(super::evaluation)?;
        meter.charge_n(self.bindings.0.len() as u64)?;
        Ok(observation)
    }
}

#[derive(Clone)]
pub struct Point<'w> {
    pub node: Node<'w>,
    pub bindings: Bindings,
}

/// Prices must be invariant under X1-T2.4 relocation. Estimates only affect order.
pub trait Costs {
    fn weight(
        &self,
        snapshot: &Node<'_>,
        prefix: &[Step],
        label: &Label,
        before: &Point<'_>,
        after: &Point<'_>,
    ) -> Result<u64, String>;

    fn steps_remaining(&self, _prefix: &[Step], _point: &Point<'_>) -> Result<u64, String> {
        Ok(0)
    }
}

impl Costs for super::Unit {
    fn weight(
        &self,
        _: &Node<'_>,
        _: &[Step],
        _: &Label,
        _: &Point<'_>,
        _: &Point<'_>,
    ) -> Result<u64, String> {
        Ok(1)
    }
}

pub struct Query<'q> {
    pub registry: &'q AffordanceRegistry,
    pub snapshot: &'q Node<'q>,
    pub goal: Goal<'q>,
    pub horizon: usize,
    pub costs: &'q dyn Costs,
    pub actor: EntityId,
    pub verdict: &'q Verdict,
    pub policy: ResolutionPolicy,
    pub known: BTreeMap<(AffordanceId, ParameterId), Vec<EntityId>>,
    pub witness: WitnessDomain<'q>,
    pub excluded: Vec<Action>,
    pub rules: Vec<Rule<'q>>,
    pub results: BTreeMap<AffordanceId, ResultRequest<'q>>,
    pub default_step_cost: u64,
    pub max_plans: Option<NonZeroUsize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub search: u64,
    pub improvement: u64,
    pub engine: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    Empty,
    Bound,
    Cap,
    Engine,
    Search,
    Improvement,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    Found(Route, Stop),
    NoRoute,
    Exhausted(Stop),
}

struct Pattern<'q> {
    schema: &'q AffordanceSchema,
    bindings: Vec<(usize, &'q Value)>,
    condition: Option<&'q Formula>,
    witnesses: WitnessDomain<'q>,
}

struct Validated<'a, 'q> {
    query: &'a Query<'q>,
    schemas: Vec<&'q AffordanceSchema>,
    perform: Option<Pattern<'q>>,
    payload: BTreeMap<u16, &'q Value>,
    rules: Vec<Pattern<'q>>,
}

struct Entry<'w> {
    point: Rc<Point<'w>>,
    prior: Vec<Rc<Point<'w>>>,
    route: Route,
    incoming: bool,
}

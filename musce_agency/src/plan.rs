//! Planned actions, their result bindings, the labels that may extend a route
//! at a modeled node (C-D3.1 to C-D3.3, D4.2), and the planning entry point
//! (D4.9), which runs the guided search (D4.11) over canonical successors.

use std::collections::{BTreeMap, HashMap};

use musce_action::schema::{
    Action, ActionResults, AffordanceId, AffordanceSchema, Condition, Effect, Formula, ParameterId,
    ParameterMode, Resolution, Term, Value, ValueSort,
};
use musce_action::state::{
    ActorPlace, BeliefError, ComponentKind, EvaluationError, Node, StateRegistry, SuccessorError,
    WitnessDomain, bind_by_guards,
};
use musce_action::{Abort, AffordanceRegistry, Meter, Verdict};
use musce_core::{EntityId, World};

#[cfg(test)]
use crate::goal::goal_holds;
use crate::goal::goal_schema;

mod estimate;
mod guided;
#[cfg(test)]
mod tests;
mod walk;
pub mod x1;

pub use walk::{Knowledge, KnowledgePolicy, Request, Rung};

/// An occurrence's position in its route, from zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StepId(pub usize);

/// One planned input: a value the query supplies, or a result of an earlier
/// occurrence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlanArgument {
    Known(EntityId),
    ResultRef { step: StepId, result: ParameterId },
}

/// An action occurrence of a route. The actor is the query's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlannedAction {
    pub step: StepId,
    pub affordance: AffordanceId,
    /// One argument per input, in slot order.
    pub inputs: Box<[PlanArgument]>,
}

/// The result values of a route's completed occurrences (C-D3.2).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bindings(BTreeMap<(StepId, ParameterId), EntityId>);

impl Bindings {
    pub fn get(&self, step: StepId, result: &ParameterId) -> Option<EntityId> {
        self.0.get(&(step, result.clone())).copied()
    }

    pub(crate) fn bind(&mut self, step: StepId, result: ParameterId, entity: EntityId) {
        self.0.insert((step, result), entity);
    }

    /// Only Entity roles from the validated tuple can be referenced by later steps.
    pub fn record(&mut self, step: StepId, outcome: &ActionResults) {
        for (role, value) in outcome.bindings() {
            if let Value::Entity(entity) = value {
                self.bind(step, role.clone(), *entity);
            }
        }
    }
}

/// The resolution modes a query plans with. Opaque never plans.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResolutionPolicy {
    pub deterministic: bool,
    pub contested: bool,
}

/// A step's weight (C-D3.8). It reads only the query's fixed snapshot, the
/// planned prefix, and the planned action, whose later inputs stay
/// `ResultRef`s. Walks are cheapest only when edge costs are independent of the prefix.
pub trait Weights {
    fn weight(&self, snapshot: &World, prefix: &[PlannedAction], action: &PlannedAction) -> u64;
}

/// Every step weighs 1, so the cheapest route is the shortest.
pub struct Unit;

impl Weights for Unit {
    fn weight(&self, _: &World, _: &[PlannedAction], _: &PlannedAction) -> u64 {
        1
    }
}

/// The fixed context of one planning query.
pub struct Query<'q> {
    pub registry: &'q AffordanceRegistry,
    /// The fixed snapshot the search starts from.
    pub world: &'q World,
    pub goal: &'q Formula,
    /// The most actions a route may take.
    pub horizon: usize,
    pub weights: &'q dyn Weights,
    pub actor: EntityId,
    pub verdict: &'q Verdict,
    pub policy: ResolutionPolicy,
    /// The Known values of each input, by affordance and input parameter
    /// (C-D3.3). An input with no entry has no Known values.
    pub known: BTreeMap<(AffordanceId, ParameterId), Vec<EntityId>>,
    /// The domain of the Entity locals of every guard and of the goal (C-D1.5).
    pub witness: WitnessDomain<'q>,
    pub excluded: Vec<Action>,
}

/// A planned action and the action its arguments resolve to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Label {
    pub planned: PlannedAction,
    pub action: Action,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlanError {
    /// The request returned an empty route for a false live goal.
    EmptyRoute,
    Evaluation(EvaluationError),
    UnknownAffordance(AffordanceId),
    /// A prefix occurrence has no binding for one of its declared results.
    MissingBinding {
        step: StepId,
        result: ParameterId,
    },
    Successor(SuccessorError),
    /// A route's cost does not fit in `u64`.
    CostOverflow,
    /// A goal or prediction filter is invalid for this query.
    InvalidGoal(String),
    InvalidReplay(String),
    RankOverflow,
    Callback(String),
    /// A Known set's key names no Entity input of a registered affordance.
    InvalidKnown {
        affordance: AffordanceId,
        input: ParameterId,
    },
    /// An exclusion is not a well-typed action of a registered affordance.
    InvalidExclusion {
        action: Action,
        reason: String,
    },
    InvalidRule {
        index: usize,
        reason: String,
    },
    /// The query names an identity at or above the world's frontier (C-T3.6
    /// premise 1), which no allocated entity has.
    NamedAboveFrontier(EntityId),
    /// A rung's belief is malformed: it names unknown vocabulary or a slot no
    /// belief may set.
    Belief(BeliefError),
}

/// One action of a route and the result binding its successor took.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RouteStep {
    pub planned: PlannedAction,
    pub action: Action,
    pub results: ActionResults,
}

/// A successful route and its exact cost (D4.3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Route {
    pub steps: Vec<RouteStep>,
    pub cost: u64,
}

type Planned<T> = Result<T, Abort<PlanError>>;

/// Whether the registered `schema` takes part in planning under `policy`
/// (Section 1 preamble): its mode is in the policy, every parameter is an
/// Entity, each result has a Create, guards and effects use Layer 0 vocabulary, and a
/// `SetRelation` pins each relation-presence constraint.
fn admitted(state: &StateRegistry, schema: &AffordanceSchema, policy: ResolutionPolicy) -> bool {
    let mode = match schema.resolution() {
        Resolution::Deterministic => policy.deterministic,
        Resolution::Contested => policy.contested,
        Resolution::Opaque => false,
    };
    let contract = schema.contract();
    let effects = &contract.guarantees.effects;
    mode && contract.templates.is_empty()
        && contract.outcomes.is_empty()
        && contract.intent.roles.is_empty()
        && contract.intent.effects.is_empty()
        && schema
            .parameters()
            .iter()
            .all(|p| p.sort() == &ValueSort::Entity)
        && schema.results().all(|p| {
            effects
                .iter()
                .any(|effect| matches!(effect, Effect::Create {result} if result == p.id()))
        })
        && schema.guards().iter().all(|guard| layer0(guard.formula()))
        && !effects.iter().any(|effect| {
            matches!(
                effect,
                Effect::ShiftGauge { .. } | Effect::SetGauge { .. } | Effect::ClearGauge { .. }
            )
        })
        && pinned(state, schema)
}

/// Whether each relation-presence constraint has a `SetRelation` on the same
/// source term and relation, compared as written.
fn pinned(state: &StateRegistry, schema: &AffordanceSchema) -> bool {
    schema.contract().guarantees.effects.iter().all(|effect| {
        let Effect::SetComponent { entity, component } = effect else {
            return true;
        };
        let kind = state
            .component_kind(component)
            .expect("registration admits only registered components");
        let ComponentKind::RelationLink(tag) = kind else {
            return true;
        };
        schema.contract().guarantees.effects.iter().any(|other| {
            matches!(other, Effect::SetRelation { source, relation, .. }
                if source == entity && relation.as_str() == tag)
        })
    })
}

/// Registration fixes each position's sort, so a non-Entity value can reach a
/// formula only through a local or through either side of `Distinct`.
fn layer0(formula: &Formula) -> bool {
    let entity =
        |term: &Term| !matches!(term, Term::Constant(value) if !matches!(value, Value::Entity(_)));
    formula
        .locals()
        .iter()
        .all(|local| *local.sort() == ValueSort::Entity)
        && formula
            .conditions()
            .iter()
            .all(|condition| match condition {
                Condition::Gauge { .. } => false,
                Condition::Distinct { left, right } => entity(left) && entity(right),
                _ => true,
            })
}

impl Query<'_> {
    /// Every applicable label at `node` after `prefix`, whose results
    /// `bindings` holds: each admitted schema with each input tuple of Known
    /// values and earlier results, resolved, then checked by the performer's
    /// own pre-handler check and against the exclusions.
    pub fn labels(
        &self,
        node: &Node<'_>,
        prefix: &[PlannedAction],
        bindings: &Bindings,
        meter: &mut Meter,
    ) -> Planned<Vec<Label>> {
        self.labels_where(node, prefix, bindings, |_, _, _| Ok(false), meter)
    }

    /// `labels`, enumerating each schema's candidates slot by slot. `cut`
    /// sees each prefix of slot arguments, the empty one included, and
    /// returning `true` rejects every candidate that extends it before any
    /// resolution or applicability check runs.
    fn labels_where(
        &self,
        node: &Node<'_>,
        prefix: &[PlannedAction],
        bindings: &Bindings,
        cut: impl FnMut(&AffordanceSchema, &[PlanArgument], &mut Meter) -> Planned<bool>,
        meter: &mut Meter,
    ) -> Planned<Vec<Label>> {
        let mut labels = Vec::new();
        for label in
            self.candidates_where(node, prefix, bindings, ActorPlace::AtNode, cut, meter)?
        {
            let schema = self.schema(&label.planned.affordance)?;
            if self.applies(schema, &label.action, node, meter)? {
                labels.push(label);
            }
        }
        Ok(labels)
    }

    /// The resolved candidates `labels_where` tests, in its order, before
    /// the applicability test. Each slot binds by its guards as `place`
    /// says (`bind_by_guards`).
    fn candidates_where(
        &self,
        node: &Node<'_>,
        prefix: &[PlannedAction],
        bindings: &Bindings,
        place: ActorPlace,
        mut cut: impl FnMut(&AffordanceSchema, &[PlanArgument], &mut Meter) -> Planned<bool>,
        meter: &mut Meter,
    ) -> Planned<Vec<Label>> {
        let mut references = Vec::new();
        for occurrence in prefix {
            let schema = self.schema(&occurrence.affordance)?;
            for role in schema.contract().prediction().roles() {
                references.push((occurrence.step, role.clone()));
            }
        }
        let step = StepId(prefix.len());
        let mut labels = Vec::new();
        for schema in self.registry.schemas() {
            meter.charge()?;
            if !admitted(self.registry.state(), schema, self.policy) {
                continue;
            }
            let mut inputs: Vec<_> = schema.inputs().collect();
            inputs.sort_by_key(|parameter| parameter.input_slot());
            let knowns: Vec<&[EntityId]> = inputs
                .iter()
                .map(|parameter| {
                    self.known
                        .get(&(schema.id().clone(), parameter.id().clone()))
                        .map(Vec::as_slice)
                        .unwrap_or_default()
                })
                .collect();
            let candidates: Vec<Vec<PlanArgument>> =
                knowns
                    .iter()
                    .map(|known| {
                        known
                            .iter()
                            .map(|&entity| PlanArgument::Known(entity))
                            .chain(references.iter().map(|(step, result)| {
                                PlanArgument::ResultRef {
                                    step: *step,
                                    result: result.clone(),
                                }
                            }))
                            .collect()
                    })
                    .collect();
            if candidates.iter().any(Vec::is_empty) {
                continue;
            }
            let mut found = |inputs: &[PlanArgument], _: &mut Meter| -> Planned<()> {
                let planned = PlannedAction {
                    step,
                    affordance: schema.id().clone(),
                    inputs: inputs.into(),
                };
                let values = planned
                    .inputs
                    .iter()
                    .map(|argument| resolve(argument, bindings).map(Value::Entity))
                    .collect::<Planned<Vec<_>>>()?;
                let action = Action::new(schema.id().clone(), self.actor, values);
                labels.push(Label { planned, action });
                Ok(())
            };
            let mut positions: Vec<Option<HashMap<EntityId, Vec<usize>>>> =
                vec![None; inputs.len()];
            let mut bind = |chosen: &[PlanArgument],
                            meter: &mut Meter|
             -> Planned<Option<Vec<PlanArgument>>> {
                let slot = chosen.len();
                let values: Vec<_> = inputs
                    .iter()
                    .zip(chosen)
                    .map(|(parameter, argument)| {
                        let value = match argument {
                            PlanArgument::Known(entity) => Some(*entity),
                            PlanArgument::ResultRef { step, result } => bindings.get(*step, result),
                        };
                        (parameter.id(), value)
                    })
                    .collect();
                let Some(bound) = bind_by_guards(
                    self.registry.state(),
                    node,
                    schema,
                    self.actor,
                    &values,
                    inputs[slot].id(),
                    place,
                    meter,
                )
                .map_err(evaluation)?
                .into_candidates() else {
                    return Ok(None);
                };
                let known = knowns[slot];
                let positions = positions[slot].get_or_insert_with(|| {
                    let mut positions: HashMap<EntityId, Vec<usize>> = HashMap::new();
                    for (position, entity) in known.iter().enumerate() {
                        positions.entry(*entity).or_default().push(position);
                    }
                    positions
                });
                let mut kept: Vec<usize> = bound
                    .iter()
                    .filter_map(|entity| positions.get(entity))
                    .flatten()
                    .copied()
                    .collect();
                kept.sort_unstable();
                let options = &candidates[slot];
                Ok(Some(
                    kept.into_iter()
                        .map(|position| options[position].clone())
                        .chain(options[known.len()..].iter().cloned())
                        .collect(),
                ))
            };
            let mut chosen = Vec::with_capacity(candidates.len());
            extend(
                schema,
                &candidates,
                &mut chosen,
                &mut cut,
                &mut bind,
                &mut found,
                meter,
            )?;
        }
        Ok(labels)
    }

    /// The planning entry point (D4.9): validate the query (D4.1), require
    /// every identity it names to lie below the world's frontier (C-T3.6
    /// premise 1), build the relaxation's table, then run the guided search.
    /// The answer is a route of at most `horizon` actions to a node where the
    /// goal holds, at its exact cost but not necessarily the cheapest (T4.7),
    /// or `None` when no route exists. Running out of `meter` returns no route.
    pub fn plan(&self, meter: &mut Meter) -> Planned<Option<Route>> {
        self.validate(meter)?;
        self.named_below(meter)?;
        let table = self.table(meter)?;
        self.guided(&table, guided::Edges::Labels, Node::new(self.world), meter)
    }

    /// D4.1's validation, before any goal truth is read.
    fn validate(&self, meter: &mut Meter) -> Planned<()> {
        meter.charge()?;
        self.registry
            .state()
            .validate_formula(self.goal, &goal_schema())
            .map_err(|reason| Abort::Error(PlanError::InvalidGoal(reason)))?;
        if !layer0(self.goal) {
            return Err(Abort::Error(PlanError::InvalidGoal(
                "the goal reads a gauge or a non-Entity value".into(),
            )));
        }
        for (affordance, input) in self.known.keys() {
            meter.charge()?;
            let entity_input = self
                .registry
                .schema(affordance)
                .and_then(|schema| schema.parameter(input))
                .is_some_and(|parameter| {
                    parameter.mode() == ParameterMode::Input
                        && *parameter.sort() == ValueSort::Entity
                });
            if !entity_input {
                return Err(Abort::Error(PlanError::InvalidKnown {
                    affordance: affordance.clone(),
                    input: input.clone(),
                }));
            }
        }
        for action in &self.excluded {
            meter.charge()?;
            let invalid = |reason: String| {
                Abort::Error(PlanError::InvalidExclusion {
                    action: action.clone(),
                    reason,
                })
            };
            let schema = self
                .registry
                .schema(action.affordance())
                .ok_or_else(|| invalid("unknown affordance".into()))?;
            self.registry
                .validate_action(schema, action)
                .map_err(|error| invalid(error.to_string()))?;
        }
        Ok(())
    }

    /// C-T3.6 premise 1 for D4.9: the actor, every Entity constant in the goal
    /// and in each admitted schema, every Known value, every member of a
    /// knowledge-scoped witness domain, and every Entity in an exclusion lie
    /// below the world's frontier. Weights read only the snapshot, whose
    /// entities all lie below it.
    fn named_below(&self, meter: &mut Meter) -> Planned<()> {
        let mut named = vec![self.actor];
        named.extend(constants(self.goal));
        for schema in self.registry.schemas() {
            meter.charge()?;
            if admitted(self.registry.state(), schema, self.policy) {
                for guard in schema.guards() {
                    named.extend(constants(guard.formula()));
                }
                named.extend(
                    schema
                        .contract()
                        .guarantees
                        .effects
                        .iter()
                        .flat_map(Effect::terms)
                        .filter_map(entity_constant),
                );
            }
        }
        named.extend(self.known.values().flatten());
        if let WitnessDomain::LiveKnown(known) = self.witness {
            named.extend(known);
        }
        for action in &self.excluded {
            named.push(action.actor());
            named.extend(action.inputs().iter().filter_map(Value::as_entity));
        }
        let frontier = self.world.next_id();
        for entity in named {
            meter.charge()?;
            if entity.0 >= frontier {
                return Err(Abort::Error(PlanError::NamedAboveFrontier(entity)));
            }
        }
        Ok(())
    }

    /// D4.8's traversal from the world's root node: the cheapest route, the
    /// reference the guided search is tested against.
    #[cfg(test)]
    fn search(&self, meter: &mut Meter) -> Planned<Option<Route>> {
        let mut best = None;
        self.visit(
            &Node::new(self.world),
            0,
            &[],
            &Bindings::default(),
            &[],
            &mut best,
            meter,
        )?;
        Ok(best)
    }

    /// D4.6's `visit` from `node`, reached by `steps` at `cost`.
    #[cfg(test)]
    #[allow(clippy::too_many_arguments)]
    fn visit(
        &self,
        node: &Node<'_>,
        cost: u64,
        prefix: &[PlannedAction],
        bindings: &Bindings,
        steps: &[RouteStep],
        best: &mut Option<Route>,
        meter: &mut Meter,
    ) -> Planned<()> {
        let reached = goal_holds(
            self.registry,
            self.actor,
            self.goal,
            node,
            self.witness,
            meter,
        )
        .map_err(evaluation)?;
        if reached {
            meter.charge()?;
            if best.as_ref().is_none_or(|route| cost < route.cost) {
                *best = Some(Route {
                    steps: steps.to_vec(),
                    cost,
                });
            }
            return Ok(());
        }
        if prefix.len() == self.horizon {
            return Ok(());
        }
        for label in self.labels(node, prefix, bindings, meter)? {
            let schema = self.schema(&label.planned.affordance)?;
            meter.charge()?;
            let weight = self.weights.weight(self.world, prefix, &label.planned);
            let next_cost = cost
                .checked_add(weight)
                .ok_or(Abort::Error(PlanError::CostOverflow))?;
            let successors = self
                .registry
                .state()
                .successors(node, schema, &label.action, meter)
                .map_err(|abort| match abort {
                    Abort::Exhausted => Abort::Exhausted,
                    Abort::Error(error) => Abort::Error(PlanError::Successor(error)),
                })?;
            let next_prefix = [prefix, std::slice::from_ref(&label.planned)].concat();
            for successor in successors {
                let mut next_bindings = bindings.clone();
                next_bindings.record(label.planned.step, &successor.results);
                let next_steps = [
                    steps,
                    &[RouteStep {
                        planned: label.planned.clone(),
                        action: label.action.clone(),
                        results: successor.results,
                    }],
                ]
                .concat();
                self.visit(
                    &successor.node,
                    next_cost,
                    &next_prefix,
                    &next_bindings,
                    &next_steps,
                    best,
                    meter,
                )?;
            }
        }
        Ok(())
    }

    /// D4.2's applicability of a resolved action at `node`.
    fn applies(
        &self,
        schema: &AffordanceSchema,
        action: &Action,
        node: &Node<'_>,
        meter: &mut Meter,
    ) -> Planned<bool> {
        let blocked = self
            .registry
            .blocked(schema, action, self.verdict, node, self.witness, meter)
            .map_err(evaluation)?;
        meter.charge()?;
        Ok(blocked.is_none() && !self.excluded.contains(action))
    }

    fn schema(&self, id: &AffordanceId) -> Planned<&AffordanceSchema> {
        self.registry
            .schema(id)
            .ok_or_else(|| Abort::Error(PlanError::UnknownAffordance(id.clone())))
    }
}

/// Every Entity constant `formula` names.
fn constants(formula: &Formula) -> impl Iterator<Item = EntityId> + '_ {
    formula
        .conditions()
        .iter()
        .flat_map(Condition::terms)
        .filter_map(entity_constant)
}

fn entity_constant(term: &Term) -> Option<EntityId> {
    match term {
        Term::Constant(value) => value.as_entity(),
        _ => None,
    }
}

fn evaluation(abort: Abort<EvaluationError>) -> Abort<PlanError> {
    match abort {
        Abort::Exhausted => Abort::Exhausted,
        Abort::Error(error) => Abort::Error(PlanError::Evaluation(error)),
    }
}

fn resolve(argument: &PlanArgument, bindings: &Bindings) -> Planned<EntityId> {
    match argument {
        PlanArgument::Known(entity) => Ok(*entity),
        PlanArgument::ResultRef { step, result } => bindings.get(*step, result).ok_or_else(|| {
            Abort::Error(PlanError::MissingBinding {
                step: *step,
                result: result.clone(),
            })
        }),
    }
}

/// Every candidate that extends `chosen` and that `cut` does not reject, in
/// slot order, each passed to `found`. A slot that `bind` binds takes only the
/// bound options. Charges one unit per prefix extended.
fn extend(
    schema: &AffordanceSchema,
    candidates: &[Vec<PlanArgument>],
    chosen: &mut Vec<PlanArgument>,
    cut: &mut impl FnMut(&AffordanceSchema, &[PlanArgument], &mut Meter) -> Planned<bool>,
    bind: &mut impl FnMut(&[PlanArgument], &mut Meter) -> Planned<Option<Vec<PlanArgument>>>,
    found: &mut impl FnMut(&[PlanArgument], &mut Meter) -> Planned<()>,
    meter: &mut Meter,
) -> Planned<()> {
    if cut(schema, chosen, meter)? {
        return Ok(());
    }
    let Some(options) = candidates.get(chosen.len()) else {
        return found(chosen, meter);
    };
    let bound = bind(chosen, meter)?;
    for option in bound.as_deref().unwrap_or(options) {
        meter.charge()?;
        chosen.push(option.clone());
        extend(schema, candidates, chosen, cut, bind, found, meter)?;
        chosen.pop();
    }
    Ok(())
}

/// Step `choice` to the next tuple, each position ranging over its candidates.
fn advance<T>(choice: &mut [usize], candidates: &[Vec<T>]) -> bool {
    for (digit, options) in choice.iter_mut().zip(candidates).rev() {
        *digit += 1;
        if *digit < options.len() {
            return true;
        }
        *digit = 0;
    }
    false
}

/// `known` as the Known values of every Entity input of every schema.
pub(crate) fn known_inputs(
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

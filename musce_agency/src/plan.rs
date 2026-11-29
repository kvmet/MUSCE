//! Planned actions, their result bindings, and the labels that may extend a
//! route at a modeled node (C-D3.1 to C-D3.3, D4.2).

use std::collections::BTreeMap;

use musce_action::schema::{
    ActionOutcome, AffordanceId, AffordanceSchema, Condition, Effect, Formula, GroundAction,
    ParameterId, Resolution, Term, Value, ValueSort,
};
use musce_action::state::{EvaluationError, Node, WitnessDomain};
use musce_action::{Abort, AffordanceRegistry, Meter, Verdict};
use musce_core::EntityId;

#[cfg(test)]
mod tests;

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
#[derive(Clone, Debug, Default)]
pub struct Bindings(BTreeMap<(StepId, ParameterId), EntityId>);

impl Bindings {
    pub fn get(&self, step: StepId, result: &ParameterId) -> Option<EntityId> {
        self.0.get(&(step, result.clone())).copied()
    }

    /// Add every declared result of `step`. An admitted schema declares only
    /// Entity results, and `successors` binds every one of them.
    pub fn record(&mut self, step: StepId, schema: &AffordanceSchema, outcome: &ActionOutcome) {
        for result in schema.results() {
            let value = outcome.results()[usize::from(result.slot())]
                .as_entity()
                .expect("an admitted schema's results are Entity values");
            self.0.insert((step, result.id().clone()), value);
        }
    }
}

/// The resolution modes a query plans with. Opaque never plans.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Policy {
    pub deterministic: bool,
    pub contested: bool,
}

/// The fixed context of one planning query.
pub struct Query<'q> {
    pub registry: &'q AffordanceRegistry,
    pub actor: EntityId,
    pub verdict: &'q Verdict,
    pub policy: Policy,
    /// The Known values of each input, by affordance and input parameter
    /// (C-D3.3). An input with no entry has no Known values.
    pub known: BTreeMap<(AffordanceId, ParameterId), Vec<EntityId>>,
    /// The domain of every guard's Entity locals (C-D1.5).
    pub witness: WitnessDomain<'q>,
    pub excluded: Vec<GroundAction>,
}

/// A planned action and the ground action its arguments resolve to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Label {
    pub planned: PlannedAction,
    pub action: GroundAction,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlanError {
    Evaluation(EvaluationError),
    UnknownAffordance(AffordanceId),
    /// A prefix occurrence has no binding for one of its declared results.
    MissingBinding {
        step: StepId,
        result: ParameterId,
    },
}

type Planned<T> = Result<T, Abort<PlanError>>;

/// Whether `schema` takes part in planning under `policy`: its mode is in the
/// policy, every parameter is an Entity, and its guards and effects use only
/// Layer 0 vocabulary (Section 1 preamble).
pub fn admitted(schema: &AffordanceSchema, policy: Policy) -> bool {
    let mode = match schema.resolution() {
        Resolution::Deterministic => policy.deterministic,
        Resolution::Contested => policy.contested,
        Resolution::Opaque => false,
    };
    mode && schema
        .parameters()
        .iter()
        .all(|parameter| *parameter.sort() == ValueSort::Entity)
        && schema.guards().iter().all(|guard| layer0(guard.formula()))
        && !schema
            .effects()
            .iter()
            .any(|effect| matches!(effect, Effect::ShiftGauge { .. }))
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
                Condition::GaugeAtLeast { .. } | Condition::GaugeAtMost { .. } => false,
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
        let mut references = Vec::new();
        for occurrence in prefix {
            let schema = self.schema(&occurrence.affordance)?;
            for result in schema.results() {
                references.push((occurrence.step, result.id().clone()));
            }
        }
        let step = StepId(prefix.len());
        let mut labels = Vec::new();
        for schema in self.registry.schemas() {
            meter.charge()?;
            if !admitted(schema, self.policy) {
                continue;
            }
            let mut inputs: Vec<_> = schema.inputs().collect();
            inputs.sort_by_key(|parameter| parameter.slot());
            let candidates: Vec<Vec<PlanArgument>> =
                inputs
                    .iter()
                    .map(|parameter| {
                        let known = self
                            .known
                            .get(&(schema.id().clone(), parameter.id().clone()))
                            .map(Vec::as_slice)
                            .unwrap_or_default();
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
            let mut choice = vec![0usize; candidates.len()];
            loop {
                meter.charge()?;
                let arguments: Box<[PlanArgument]> = choice
                    .iter()
                    .zip(&candidates)
                    .map(|(&at, options)| options[at].clone())
                    .collect();
                let values = arguments
                    .iter()
                    .map(|argument| resolve(argument, bindings).map(Value::Entity))
                    .collect::<Planned<Vec<_>>>()?;
                let action = GroundAction::new(schema.id().clone(), self.actor, values);
                if self.applies(schema, &action, node, meter)? {
                    labels.push(Label {
                        planned: PlannedAction {
                            step,
                            affordance: schema.id().clone(),
                            inputs: arguments,
                        },
                        action,
                    });
                }
                if !advance(&mut choice, &candidates) {
                    break;
                }
            }
        }
        Ok(labels)
    }

    /// D4.2's applicability of a resolved action at `node`.
    fn applies(
        &self,
        schema: &AffordanceSchema,
        action: &GroundAction,
        node: &Node<'_>,
        meter: &mut Meter,
    ) -> Planned<bool> {
        let blocked = self
            .registry
            .blocked(schema, action, self.verdict, node, self.witness, meter)
            .map_err(|abort| match abort {
                Abort::Exhausted => Abort::Exhausted,
                Abort::Error(error) => Abort::Error(PlanError::Evaluation(error)),
            })?;
        meter.charge()?;
        Ok(blocked.is_none() && !self.excluded.contains(action))
    }

    fn schema(&self, id: &AffordanceId) -> Planned<&AffordanceSchema> {
        self.registry
            .schema(id)
            .ok_or_else(|| Abort::Error(PlanError::UnknownAffordance(id.clone())))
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

/// Step `choice` to the next tuple, each position ranging over its candidates.
fn advance(choice: &mut [usize], candidates: &[Vec<PlanArgument>]) -> bool {
    for (digit, options) in choice.iter_mut().zip(candidates).rev() {
        *digit += 1;
        if *digit < options.len() {
            return true;
        }
        *digit = 0;
    }
    false
}

//! Partial actions and offer classification for examination and pointing.
//!
//! The engine validates canonical ids, modes, sorts, liveness, gates, and every
//! guard whose inputs are bound. The app supplies only exposure policy: which
//! partial actions to propose and which candidate values to present.

use std::collections::HashSet;
use std::fmt;

use musce_core::{EntityId, World};

use crate::caps::Verdict;
use crate::perform::AffordanceRegistry;
use crate::schema::{
    Action, AffordanceId, AffordanceSchema, Condition, Formula, ParameterBinding, ParameterId,
    ParameterMode, PartialAction, Term, Value, ValueSort,
};
use crate::state::{ActorPlace, Binding, EvaluationError, Node, bind_by_guards};
use crate::{Abort, Meter};

/// App-supplied presentation candidates for one unbound input. These are hints,
/// not authority: a `Perform` message is independently validated by app policy and
/// by the canonical performer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputCandidates {
    parameter: ParameterId,
    values: Vec<Value>,
}

impl InputCandidates {
    pub fn new(parameter: ParameterId, values: impl Into<Vec<Value>>) -> Self {
        Self {
            parameter,
            values: values.into(),
        }
    }

    pub fn parameter(&self) -> &ParameterId {
        &self.parameter
    }

    pub fn values(&self) -> &[Value] {
        &self.values
    }
}

/// One app-selected affordance exposure: a partial action plus
/// optional candidate values for its missing inputs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OfferProposal {
    partial: PartialAction,
    candidates: Box<[InputCandidates]>,
}

impl OfferProposal {
    pub fn new(partial: PartialAction, candidates: impl Into<Box<[InputCandidates]>>) -> Self {
        Self {
            partial,
            candidates: candidates.into(),
        }
    }

    pub fn partial(&self) -> &PartialAction {
        &self.partial
    }

    pub fn candidates(&self) -> &[InputCandidates] {
        &self.candidates
    }

    pub fn retain_candidates(&mut self, mut keep: impl FnMut(&Value) -> bool) {
        for set in &mut self.candidates {
            set.values.retain(&mut keep);
        }
    }
}

/// Engine classification of an app proposal under the caller's live authority
/// and world state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OfferStatus {
    Available,
    Needs { parameters: Box<[ParameterId]> },
    Refused { reason: Box<str> },
}

/// A validated proposal and its current classification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClassifiedOffer {
    proposal: OfferProposal,
    status: OfferStatus,
}

impl ClassifiedOffer {
    pub fn proposal(&self) -> &OfferProposal {
        &self.proposal
    }

    pub fn refuse(mut self, reason: impl Into<Box<str>>) -> Self {
        self.status = OfferStatus::Refused {
            reason: reason.into(),
        };
        self
    }

    pub fn status(&self) -> &OfferStatus {
        &self.status
    }
}

/// Invalid app proposal or client partial action. This is structural input drift, not
/// an ordinary guard refusal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BindingError {
    UnknownAffordance(AffordanceId),
    DeadActor(EntityId),
    UnknownParameter(ParameterId),
    NotInput(ParameterId),
    PrivateInput(ParameterId),
    Undetermined(ParameterId),
    DuplicateBinding(ParameterId),
    WrongSort {
        parameter: ParameterId,
        expected: ValueSort,
        actual: ValueSort,
    },
    DeadEntity {
        parameter: ParameterId,
        entity: EntityId,
    },
    UnknownSymbol(ParameterId),
    MissingInputs(Box<[ParameterId]>),
    DuplicateCandidates(ParameterId),
    CandidatesForBoundInput(ParameterId),
    Evaluation(EvaluationError),
}

impl fmt::Display for BindingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownAffordance(id) => write!(f, "unknown affordance {id}"),
            Self::DeadActor(actor) => write!(f, "offer actor {actor:?} is not live"),
            Self::UnknownParameter(id) => write!(f, "unknown parameter {id}"),
            Self::NotInput(id) => write!(f, "parameter {id} is not an input"),
            Self::PrivateInput(id) => write!(f, "input {id} is server supplied"),
            Self::Undetermined(id) => write!(f, "guards do not determine input {id}"),
            Self::DuplicateBinding(id) => write!(f, "input {id} is bound more than once"),
            Self::WrongSort {
                parameter,
                expected,
                actual,
            } => write!(
                f,
                "input {parameter} has sort {actual:?}, expected {expected:?}"
            ),
            Self::DeadEntity { parameter, entity } => {
                write!(f, "input {parameter} names dead entity {entity:?}")
            }
            Self::UnknownSymbol(id) => write!(f, "input {id} names an unknown symbol"),
            Self::MissingInputs(ids) => write!(
                f,
                "partial action is missing inputs {}",
                ids.iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Self::DuplicateCandidates(id) => {
                write!(f, "input {id} has more than one candidate set")
            }
            Self::CandidatesForBoundInput(id) => {
                write!(f, "bound input {id} also supplies candidates")
            }
            Self::Evaluation(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for BindingError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Evaluation(error) => Some(error),
            _ => None,
        }
    }
}

impl From<EvaluationError> for BindingError {
    fn from(value: EvaluationError) -> Self {
        Self::Evaluation(value)
    }
}

struct ValidatedBindings<'a> {
    schema: &'a AffordanceSchema,
    slots: Vec<Value>,
    bound: HashSet<ParameterId>,
    missing: Vec<ParameterId>,
}

impl AffordanceRegistry {
    /// Bind the selected entity once in each advertised entity role.
    pub fn discover(&self, selected: EntityId) -> impl Iterator<Item = PartialAction> + '_ {
        self.schemas()
            .filter(|s| s.discovery().is_some())
            .flat_map(move |schema| {
                schema
                    .inputs()
                    .filter(move |p| p.sort() == &ValueSort::Entity && schema.public_input(p.id()))
                    .map(move |p| {
                        PartialAction::new(
                            schema.id().clone(),
                            vec![ParameterBinding::new(
                                p.id().clone(),
                                Value::Entity(selected),
                            )],
                        )
                    })
            })
    }

    /// Validate and classify an app-selected partial action. The app controls
    /// exposure and candidates; the engine controls canonical interpretation.
    pub fn classify_offer(
        &self,
        world: &World,
        verdict: &Verdict,
        actor: EntityId,
        proposal: OfferProposal,
    ) -> Result<ClassifiedOffer, BindingError> {
        let ValidatedBindings {
            schema,
            slots,
            bound,
            missing,
        } = self.validate_bindings(world, actor, proposal.partial())?;
        validate_candidates(self, world, schema, &bound, proposal.candidates())?;

        let status = if !schema.gate().permits(verdict) {
            OfferStatus::Refused {
                reason: "You aren't allowed to do that.".into(),
            }
        } else {
            let mut refusal = None;
            for guard in schema.guards() {
                if !formula_is_ground(guard.formula(), &bound) {
                    continue;
                }
                let action = Action::new(schema.id().clone(), actor, slots.clone());
                if !self
                    .state()
                    .evaluate(guard.formula(), schema, &action, None, world)?
                {
                    refusal = Some(guard.reason().into());
                    break;
                }
            }
            match refusal {
                Some(reason) => OfferStatus::Refused { reason },
                None => classify_after_guards(missing),
            }
        };

        Ok(ClassifiedOffer { proposal, status })
    }

    /// Bind public inputs and rederive private ones at execution time.
    /// Performer validation still runs immediately before mutation.
    pub fn complete_action(
        &self,
        world: &World,
        actor: EntityId,
        partial: &PartialAction,
    ) -> Result<Action, BindingError> {
        let ValidatedBindings {
            schema,
            slots,
            missing,
            ..
        } = self.validate_bindings(world, actor, partial)?;
        if !missing.is_empty() {
            return Err(BindingError::MissingInputs(missing.into_boxed_slice()));
        }
        Ok(Action::new(schema.id().clone(), actor, slots))
    }

    /// Hidden inputs participate in guard evaluation but never enter the public proposal.
    fn derive_inputs(
        &self,
        world: &World,
        actor: EntityId,
        schema: &AffordanceSchema,
        values: &mut [Option<Value>],
        bound: &mut HashSet<ParameterId>,
    ) -> Result<(), BindingError> {
        let node = Node::new(world);
        let mut meter = Meter::new(u64::MAX);
        loop {
            let mut pending = None;
            let mut changed = false;
            for input in schema.inputs().filter(|p| !schema.public_input(p.id())) {
                let slot = input.input_slot().expect("input parameter") as usize;
                if values[slot].is_some() {
                    continue;
                }
                if input.sort() != &ValueSort::Entity {
                    return Err(BindingError::Undetermined(input.id().clone()));
                }
                let chosen: Vec<_> = schema
                    .inputs()
                    .filter_map(|p| {
                        let entity = values[p.input_slot().expect("input parameter") as usize]
                            .as_ref()?
                            .as_entity()?;
                        Some((p.id(), Some(entity)))
                    })
                    .collect();
                let binding = bind_by_guards(
                    self.state(),
                    &node,
                    schema,
                    actor,
                    &chosen,
                    input.id(),
                    ActorPlace::AtNode,
                    &mut meter,
                );
                match binding {
                    Ok(Binding::Determined(entity)) => {
                        let value = Value::Entity(entity);
                        validate_value(self, world, input.id(), input.sort(), &value)?;
                        values[slot] = Some(value);
                        bound.insert(input.id().clone());
                        changed = true;
                    }
                    Ok(Binding::Impossible) => {
                        return Err(BindingError::Undetermined(input.id().clone()));
                    }
                    Ok(Binding::Unconstrained | Binding::Candidates(_)) => {
                        pending = Some(input.id())
                    }
                    Err(Abort::Error(error)) => return Err(error.into()),
                    Err(Abort::Exhausted) => unreachable!("unlimited binding meter"),
                }
            }
            let Some(id) = pending else {
                return Ok(());
            };
            if !changed {
                return Err(BindingError::Undetermined(id.clone()));
            }
        }
    }

    fn validate_bindings<'a>(
        &'a self,
        world: &World,
        actor: EntityId,
        partial: &PartialAction,
    ) -> Result<ValidatedBindings<'a>, BindingError> {
        if !world.contains(actor) {
            return Err(BindingError::DeadActor(actor));
        }
        let schema = self
            .schema(partial.affordance())
            .ok_or_else(|| BindingError::UnknownAffordance(partial.affordance().clone()))?;
        let input_count = schema.inputs().count();
        let mut values: Vec<Option<Value>> = vec![None; input_count];
        let mut bound = HashSet::new();
        for binding in partial.bindings() {
            let id = binding.parameter();
            let parameter = schema
                .parameter(id)
                .ok_or_else(|| BindingError::UnknownParameter(id.clone()))?;
            if parameter.mode() != ParameterMode::Input {
                return Err(BindingError::NotInput(id.clone()));
            }
            if !schema.public_input(id) {
                return Err(BindingError::PrivateInput(id.clone()));
            }
            if !bound.insert(id.clone()) {
                return Err(BindingError::DuplicateBinding(id.clone()));
            }
            validate_value(self, world, id, parameter.sort(), binding.value())?;
            values[parameter.input_slot().expect("input parameter") as usize] =
                Some(binding.value().clone());
        }

        if schema.discovery().is_some() && schema.inputs().any(|p| !schema.public_input(p.id())) {
            self.derive_inputs(world, actor, schema, &mut values, &mut bound)?;
        }
        let missing: Vec<_> = schema
            .inputs()
            .filter(|parameter| {
                values[parameter.input_slot().expect("input parameter") as usize].is_none()
            })
            .map(|parameter| parameter.id().clone())
            .collect();
        // A guard with bound inputs never reads an unbound parameter. Fill the
        // unused dense slots with a sort-valid value so the existing evaluator can
        // retain its single canonical action input. Dependency analysis below is
        // the proof.
        let slots = (0..input_count)
            .map(|slot| {
                values[slot].clone().unwrap_or_else(|| {
                    let parameter = schema
                        .inputs()
                        .find(|parameter| {
                            parameter.input_slot().expect("input parameter") as usize == slot
                        })
                        .expect("validated input slots are dense");
                    placeholder(parameter.sort(), actor, self)
                })
            })
            .collect();
        Ok(ValidatedBindings {
            schema,
            slots,
            bound,
            missing,
        })
    }
}

fn classify_after_guards(missing: Vec<ParameterId>) -> OfferStatus {
    if missing.is_empty() {
        OfferStatus::Available
    } else {
        OfferStatus::Needs {
            parameters: missing.into_boxed_slice(),
        }
    }
}

fn validate_candidates(
    registry: &AffordanceRegistry,
    world: &World,
    schema: &AffordanceSchema,
    bound: &HashSet<ParameterId>,
    candidates: &[InputCandidates],
) -> Result<(), BindingError> {
    let mut seen = HashSet::new();
    for set in candidates {
        let id = set.parameter();
        let parameter = schema
            .parameter(id)
            .ok_or_else(|| BindingError::UnknownParameter(id.clone()))?;
        if parameter.mode() != ParameterMode::Input {
            return Err(BindingError::NotInput(id.clone()));
        }
        if !seen.insert(id.clone()) {
            return Err(BindingError::DuplicateCandidates(id.clone()));
        }
        if bound.contains(id) {
            return Err(BindingError::CandidatesForBoundInput(id.clone()));
        }
        for value in set.values() {
            validate_value(registry, world, id, parameter.sort(), value)?;
        }
    }
    Ok(())
}

fn validate_value(
    registry: &AffordanceRegistry,
    world: &World,
    parameter: &ParameterId,
    expected: &ValueSort,
    value: &Value,
) -> Result<(), BindingError> {
    let actual = value.sort();
    if actual != *expected {
        return Err(BindingError::WrongSort {
            parameter: parameter.clone(),
            expected: expected.clone(),
            actual,
        });
    }
    match value {
        Value::Entity(entity) if !world.contains(*entity) => Err(BindingError::DeadEntity {
            parameter: parameter.clone(),
            entity: *entity,
        }),
        Value::Symbol(symbol) if !registry.state().has_symbol(symbol) => {
            Err(BindingError::UnknownSymbol(parameter.clone()))
        }
        _ => Ok(()),
    }
}

fn placeholder(sort: &ValueSort, actor: EntityId, registry: &AffordanceRegistry) -> Value {
    match sort {
        ValueSort::Entity => Value::Entity(actor),
        ValueSort::Text => Value::text(""),
        ValueSort::Symbol(domain) => registry
            .state()
            .first_symbol(domain)
            .map(Value::Symbol)
            .expect("activated schema symbol domain is nonempty"),
    }
}

fn formula_is_ground(formula: &Formula, bound: &HashSet<ParameterId>) -> bool {
    formula
        .conditions()
        .iter()
        .flat_map(Condition::terms)
        .all(|term| !matches!(term, Term::Input(id) if !bound.contains(id)))
}

#[cfg(test)]
mod tests;

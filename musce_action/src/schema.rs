//! Canonical affordance schema and action values.
//!
//! Inputs use positional slots. A commit binds only the roles active for its outcome.

use std::collections::{BTreeMap, HashSet};
use std::fmt;

use musce_core::EntityId;

use crate::{Gate, GaugeDirection, GaugeId};

/// A malformed stable symbolic identity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NameError {
    kind: &'static str,
    value: String,
    rule: &'static str,
}

impl NameError {
    fn new(kind: &'static str, value: impl Into<String>, rule: &'static str) -> Self {
        Self {
            kind,
            value: value.into(),
            rule,
        }
    }

    pub fn kind(&self) -> &'static str {
        self.kind
    }

    pub fn value(&self) -> &str {
        &self.value
    }
}

impl fmt::Display for NameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid {} {:?}: {}", self.kind, self.value, self.rule)
    }
}

impl std::error::Error for NameError {}

fn validate_name(kind: &'static str, value: impl Into<String>) -> Result<Box<str>, NameError> {
    let value = value.into();
    if value.is_empty() || value.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(NameError::new(
            kind,
            value,
            "names must be nonempty and contain no whitespace or control characters",
        ));
    }
    Ok(value.into_boxed_str())
}

fn validate_label(value: impl Into<String>) -> Result<Box<str>, NameError> {
    let value = value.into();
    if value.trim().is_empty() || value.chars().any(char::is_control) {
        return Err(NameError::new(
            "parameter label",
            value,
            "labels must contain visible text and no control characters",
        ));
    }
    Ok(value.into_boxed_str())
}

macro_rules! symbolic_id {
    ($name:ident, $kind:literal) => {
        #[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(Box<str>);

        impl $name {
            pub fn new(value: impl Into<String>) -> Result<Self, NameError> {
                validate_name($kind, value).map(Self)
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl std::str::FromStr for $name {
            type Err = NameError;

            fn from_str(value: &str) -> Result<Self, Self::Err> {
                Self::new(value)
            }
        }

        impl TryFrom<&str> for $name {
            type Error = NameError;

            fn try_from(value: &str) -> Result<Self, Self::Error> {
                value.parse()
            }
        }

        impl TryFrom<String> for $name {
            type Error = NameError;

            fn try_from(value: String) -> Result<Self, Self::Error> {
                Self::new(value)
            }
        }
    };
}

symbolic_id!(AffordanceId, "affordance id");
symbolic_id!(OutcomeId, "outcome id");
symbolic_id!(TemplateId, "template id");
symbolic_id!(ParameterId, "parameter id");
symbolic_id!(LocalId, "local id");
symbolic_id!(RelationId, "relation id");
symbolic_id!(ComponentId, "component id");
symbolic_id!(GaugeRegionId, "gauge region id");
symbolic_id!(SymbolDomainId, "symbol domain id");
symbolic_id!(SymbolId, "symbol id");

/// The runtime kind of a canonical affordance value.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ValueSort {
    Entity,
    Text,
    Symbol(SymbolDomainId),
}

/// One member of a registered finite symbolic domain.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SymbolValue {
    domain: SymbolDomainId,
    value: SymbolId,
}

impl SymbolValue {
    pub fn new(domain: SymbolDomainId, value: SymbolId) -> Self {
        Self { domain, value }
    }

    pub fn domain(&self) -> &SymbolDomainId {
        &self.domain
    }

    pub fn value(&self) -> &SymbolId {
        &self.value
    }
}

/// A type-erased input, result, local, or constant value.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Value {
    Entity(EntityId),
    Text(Box<str>),
    Symbol(SymbolValue),
}

impl Value {
    pub fn text(value: impl Into<String>) -> Self {
        Self::Text(value.into().into_boxed_str())
    }

    pub fn sort(&self) -> ValueSort {
        match self {
            Value::Entity(_) => ValueSort::Entity,
            Value::Text(_) => ValueSort::Text,
            Value::Symbol(value) => ValueSort::Symbol(value.domain.clone()),
        }
    }

    pub fn as_entity(&self) -> Option<EntityId> {
        match self {
            Value::Entity(entity) => Some(*entity),
            _ => None,
        }
    }
}

impl From<EntityId> for Value {
    fn from(value: EntityId) -> Self {
        Self::Entity(value)
    }
}

/// Whether a parameter is supplied before execution or produced by it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ParameterMode {
    Input,
    Result,
}

/// One affordance-local input or result declaration.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Parameter {
    id: ParameterId,
    label: Box<str>,
    sort: ValueSort,
    input_slot: Option<u16>,
}

impl Parameter {
    pub fn new(
        id: ParameterId,
        label: impl Into<String>,
        sort: ValueSort,
        input_slot: Option<u16>,
    ) -> Result<Self, NameError> {
        Ok(Self {
            id,
            label: validate_label(label)?,
            sort,
            input_slot,
        })
    }

    pub fn id(&self) -> &ParameterId {
        &self.id
    }

    pub fn label(&self) -> &str {
        &self.label
    }

    pub fn sort(&self) -> &ValueSort {
        &self.sort
    }

    pub fn mode(&self) -> ParameterMode {
        if self.input_slot.is_some() {
            ParameterMode::Input
        } else {
            ParameterMode::Result
        }
    }

    pub fn input_slot(&self) -> Option<u16> {
        self.input_slot
    }
}

/// An existential value declaration scoped to one formula.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Local {
    id: LocalId,
    sort: ValueSort,
}

impl Local {
    pub fn new(id: LocalId, sort: ValueSort) -> Self {
        Self { id, sort }
    }

    pub fn id(&self) -> &LocalId {
        &self.id
    }

    pub fn sort(&self) -> &ValueSort {
        &self.sort
    }
}

/// A value reference inside a condition or effect.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Term {
    Actor,
    Input(ParameterId),
    Result(ParameterId),
    Local(LocalId),
    Constant(Value),
}

/// A constraint on an optional entity-valued functional slot.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum OptionalEntity {
    Is(Term),
    IsUnset,
    IsNot(Term),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Comparison {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum GaugeTest {
    Is(GaugeRegionId),
    IsNot(GaugeRegionId),
    IsSet,
    IsUnset,
    AtLeast(GaugeRegionId),
    AtMost(GaugeRegionId),
    Compare(Comparison, Term),
}

/// One truth-valued member of the closed affordance state algebra.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Condition {
    RelationTarget {
        source: Term,
        relation: RelationId,
        target: OptionalEntity,
    },
    ComponentPresent {
        entity: Term,
        component: ComponentId,
        present: bool,
    },
    LocusOf {
        entity: Term,
        locus: OptionalEntity,
    },
    Gauge {
        entity: Term,
        gauge: GaugeId,
        test: GaugeTest,
    },
    Exists {
        entity: Term,
        exists: bool,
    },
    Distinct {
        left: Term,
        right: Term,
    },
}

impl Condition {
    /// Every term the condition reads.
    pub fn terms(&self) -> Vec<&Term> {
        match self {
            Condition::RelationTarget { source, target, .. } => {
                let mut terms = vec![source];
                terms.extend(target.term());
                terms
            }
            Condition::Gauge {
                entity,
                test: GaugeTest::Compare(_, other),
                ..
            } => vec![entity, other],
            Condition::ComponentPresent { entity, .. }
            | Condition::Gauge { entity, .. }
            | Condition::Exists { entity, .. } => vec![entity],
            Condition::LocusOf { entity, locus } => {
                let mut terms = vec![entity];
                terms.extend(locus.term());
                terms
            }
            Condition::Distinct { left, right } => vec![left, right],
        }
    }
}

impl OptionalEntity {
    /// The term an `Is` or `IsNot` constraint compares against.
    pub fn term(&self) -> Option<&Term> {
        match self {
            OptionalEntity::Is(term) | OptionalEntity::IsNot(term) => Some(term),
            OptionalEntity::IsUnset => None,
        }
    }
}

/// A conjunction with formula-local existential witnesses.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Formula {
    locals: Box<[Local]>,
    conditions: Box<[Condition]>,
    reads_gauge: bool,
}

impl Formula {
    pub fn new(locals: impl Into<Box<[Local]>>, conditions: impl Into<Box<[Condition]>>) -> Self {
        let conditions = conditions.into();
        Self {
            locals: locals.into(),
            reads_gauge: conditions
                .iter()
                .any(|c| matches!(c, Condition::Gauge { .. })),
            conditions,
        }
    }

    pub fn all(conditions: impl Into<Box<[Condition]>>) -> Self {
        Self::new(Vec::new().into_boxed_slice(), conditions)
    }

    pub fn locals(&self) -> &[Local] {
        &self.locals
    }

    pub(crate) fn reads_gauge(&self) -> bool {
        self.reads_gauge
    }

    pub fn conditions(&self) -> &[Condition] {
        &self.conditions
    }
}

/// One constraint on a pair of observations.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Effect {
    SetRelation {
        source: Term,
        relation: RelationId,
        target: Term,
    },
    ClearRelation {
        source: Term,
        relation: RelationId,
    },
    SetComponent {
        entity: Term,
        component: ComponentId,
    },
    RemoveComponent {
        entity: Term,
        component: ComponentId,
    },
    SetLocus {
        entity: Term,
        locus: Term,
    },
    ClearLocus {
        entity: Term,
    },
    SetGauge {
        entity: Term,
        gauge: GaugeId,
        value: GaugeRegionId,
    },
    ClearGauge {
        entity: Term,
        gauge: GaugeId,
    },
    ShiftGauge {
        entity: Term,
        gauge: GaugeId,
        direction: GaugeDirection,
    },
    Create {
        result: ParameterId,
    },
    Destroy {
        entity: Term,
    },
}

impl Effect {
    /// Every term the effect names. A `Create` names its result by parameter,
    /// not by term.
    pub fn terms(&self) -> Vec<&Term> {
        match self {
            Effect::SetRelation { source, target, .. } => vec![source, target],
            Effect::SetLocus { entity, locus } => vec![entity, locus],
            Effect::ClearRelation { source: entity, .. }
            | Effect::SetComponent { entity, .. }
            | Effect::RemoveComponent { entity, .. }
            | Effect::ClearLocus { entity }
            | Effect::SetGauge { entity, .. }
            | Effect::ClearGauge { entity, .. }
            | Effect::ShiftGauge { entity, .. }
            | Effect::Destroy { entity } => vec![entity],
            Effect::Create { .. } => Vec::new(),
        }
    }
}

/// What true guards promise about resolution.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Resolution {
    Deterministic,
    Contested,
    Opaque,
}

/// One ordered player-facing applicability requirement.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Guard {
    formula: Formula,
    reason: Box<str>,
}

impl Guard {
    pub fn new(formula: Formula, reason: impl Into<String>) -> Self {
        Self {
            formula,
            reason: reason.into().into_boxed_str(),
        }
    }

    pub fn formula(&self) -> &Formula {
        &self.formula
    }

    pub fn reason(&self) -> &str {
        &self.reason
    }
}

/// Command usage is split at definition time so player names stay literal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UsagePart {
    Literal(&'static str),
    Input(ParameterId),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Clauses {
    pub roles: Vec<ParameterId>,
    pub effects: Vec<Effect>,
}

#[derive(Clone, Debug, Default)]
pub struct Contract {
    pub guarantees: Clauses,
    pub intent: Clauses,
    pub outcomes: Vec<(OutcomeId, Clauses)>,
    pub exhaustive: bool,
    pub templates: Vec<(ParameterId, TemplateId)>,
}

pub struct Active<'a> {
    guarantees: &'a Clauses,
    extra: Option<&'a Clauses>,
}

impl<'a> Active<'a> {
    pub fn roles(&self) -> impl Iterator<Item = &ParameterId> {
        let guaranteed: HashSet<_> = self.guarantees.roles.iter().collect();
        self.guarantees.roles.iter().chain(
            self.extra
                .into_iter()
                .flat_map(|part| &part.roles)
                .filter(move |id| !guaranteed.contains(id)),
        )
    }

    pub fn effects(&self) -> impl Iterator<Item = &'a Effect> {
        self.guarantees
            .effects
            .iter()
            .chain(self.extra.into_iter().flat_map(|part| &part.effects))
    }
}

impl Contract {
    pub fn template_for(&self, role: &str) -> Option<&TemplateId> {
        self.templates
            .iter()
            .find(|(id, _)| id.as_str() == role)
            .map(|(_, t)| t)
    }

    pub fn prediction(&self) -> Active<'_> {
        self.with(Some(&self.intent))
    }

    fn select<T>(
        &self,
        name: Option<&OutcomeId>,
        project: impl FnOnce(Option<usize>) -> T,
    ) -> Option<T> {
        let row = self.outcomes.iter().position(|(id, _)| Some(id) == name);
        (!self.exhaustive || row.is_some()).then(|| project(row))
    }

    pub fn resolution(&self, name: Option<&OutcomeId>) -> Option<Active<'_>> {
        self.select(name, |row| self.with(row.map(|i| &self.outcomes[i].1)))
    }

    pub(crate) fn with<'a>(&'a self, extra: Option<&'a Clauses>) -> Active<'a> {
        Active {
            guarantees: &self.guarantees,
            extra,
        }
    }
}

/// The declarative, implementation-independent shape of one affordance.
#[derive(Clone, Debug)]
pub struct AffordanceSchema {
    id: AffordanceId,
    display_name: Box<str>,
    parameters: Box<[Parameter]>,
    parameter_index: BTreeMap<ParameterId, usize>,
    predicted_roles: Box<[ParameterId]>,
    predicted_index: HashSet<ParameterId>,
    additional_roles: Vec<Box<[ParameterId]>>,
    pub(crate) has_ordinary_entity: bool,
    guards: Box<[Guard]>,
    contract: Contract,
    result_constraint: Option<Formula>,
    gate: Gate,
    resolution: Resolution,
    discovery: Option<Box<[UsagePart]>>,
}

impl AffordanceSchema {
    pub fn new(
        id: AffordanceId,
        display_name: impl Into<String>,
        parameters: impl Into<Box<[Parameter]>>,
        guards: impl Into<Box<[Guard]>>,
        contract: Contract,
        gate: Gate,
        resolution: Resolution,
    ) -> Self {
        let parameters = parameters.into();
        let mut parameter_index = BTreeMap::new();
        for (index, p) in parameters.iter().enumerate() {
            parameter_index.entry(p.id().clone()).or_insert(index);
        }
        let guaranteed: HashSet<_> = contract.guarantees.roles.iter().collect();
        let additional_roles = contract
            .outcomes
            .iter()
            .map(|(_, part)| {
                part.roles
                    .iter()
                    .filter(|p| !guaranteed.contains(p))
                    .cloned()
                    .collect()
            })
            .collect();
        let prediction = contract.prediction();
        let predicted_roles: Box<[_]> = prediction.roles().cloned().collect();
        let created: HashSet<_> = prediction
            .effects()
            .filter_map(|effect| match effect {
                Effect::Create { result } => Some(result),
                _ => None,
            })
            .collect();
        let has_ordinary_entity = predicted_roles.iter().any(|role| {
            !created.contains(role)
                && parameter_index
                    .get(role)
                    .is_some_and(|&i| parameters[i].sort() == &ValueSort::Entity)
        });
        Self {
            id,
            display_name: display_name.into().into_boxed_str(),
            parameters,
            parameter_index,
            predicted_index: predicted_roles.iter().cloned().collect(),
            additional_roles,
            predicted_roles,
            has_ordinary_entity,
            guards: guards.into(),
            contract,
            result_constraint: None,
            gate,
            resolution,
            discovery: None,
        }
    }

    /// All results and effects apply to every commit.
    pub fn guaranteed(
        id: AffordanceId,
        display_name: impl Into<String>,
        parameters: impl Into<Box<[Parameter]>>,
        guards: impl Into<Box<[Guard]>>,
        effects: Vec<Effect>,
        gate: Gate,
        resolution: Resolution,
    ) -> Self {
        let parameters = parameters.into();
        let roles = parameters
            .iter()
            .filter(|p| p.mode() == ParameterMode::Result)
            .map(|p| p.id().clone())
            .collect();
        let contract = Contract {
            guarantees: Clauses { roles, effects },
            ..Contract::default()
        };
        Self::new(
            id,
            display_name,
            parameters,
            guards,
            contract,
            gate,
            resolution,
        )
    }

    /// Filter predicted bindings against the predecessor. Dispatch uses guards.
    pub fn with_result_constraint(mut self, formula: Formula) -> Self {
        self.result_constraint = Some(formula);
        self
    }

    pub fn result_constraint(&self) -> Option<&Formula> {
        self.result_constraint.as_ref()
    }

    pub fn with_discovery(mut self, parts: impl Into<Box<[UsagePart]>>) -> Self {
        self.discovery = Some(parts.into());
        self
    }

    pub fn discovery(&self) -> Option<&[UsagePart]> {
        self.discovery.as_deref()
    }

    /// Explicit proposals for schemas without discovery keep the complete signature.
    pub fn public_input(&self, id: &ParameterId) -> bool {
        self.discovery().is_none_or(|parts| {
            parts
                .iter()
                .any(|part| matches!(part, UsagePart::Input(input) if input == id))
        })
    }

    pub fn id(&self) -> &AffordanceId {
        &self.id
    }

    pub fn display_name(&self) -> &str {
        &self.display_name
    }

    pub fn parameters(&self) -> &[Parameter] {
        &self.parameters
    }

    pub fn guards(&self) -> &[Guard] {
        &self.guards
    }

    pub(crate) fn resolved_roles(
        &self,
        name: Option<&OutcomeId>,
    ) -> Option<(&[ParameterId], &[ParameterId])> {
        self.contract.select(name, |row| {
            let extra = row.map_or(&[][..], |i| self.additional_roles[i].as_ref());
            (self.contract.guarantees.roles.as_slice(), extra)
        })
    }

    pub fn predicted_roles(&self) -> &[ParameterId] {
        &self.predicted_roles
    }

    pub fn predicts(&self, role: &ParameterId) -> bool {
        self.predicted_index.contains(role)
    }

    pub fn contract(&self) -> &Contract {
        &self.contract
    }

    pub fn gate(&self) -> Gate {
        self.gate
    }

    pub fn resolution(&self) -> Resolution {
        self.resolution
    }

    pub fn parameter(&self, id: &ParameterId) -> Option<&Parameter> {
        self.parameter_index.get(id).map(|&i| &self.parameters[i])
    }

    pub fn inputs(&self) -> impl Iterator<Item = &Parameter> {
        self.parameters
            .iter()
            .filter(|parameter| parameter.mode() == ParameterMode::Input)
    }

    pub fn results(&self) -> impl Iterator<Item = &Parameter> {
        self.parameters
            .iter()
            .filter(|parameter| parameter.mode() == ParameterMode::Result)
    }
}

/// One parameter/value pair used by partial actions and the target wire.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ParameterBinding {
    parameter: ParameterId,
    value: Value,
}

impl ParameterBinding {
    pub fn new(parameter: ParameterId, value: Value) -> Self {
        Self { parameter, value }
    }

    pub fn parameter(&self) -> &ParameterId {
        &self.parameter
    }

    pub fn value(&self) -> &Value {
        &self.value
    }
}

/// An affordance plus any input bindings a front end has supplied so far.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartialAction {
    affordance: AffordanceId,
    bindings: Box<[ParameterBinding]>,
}

impl PartialAction {
    pub fn new(affordance: AffordanceId, bindings: impl Into<Box<[ParameterBinding]>>) -> Self {
        Self {
            affordance,
            bindings: bindings.into(),
        }
    }

    pub fn affordance(&self) -> &AffordanceId {
        &self.affordance
    }

    pub fn bindings(&self) -> &[ParameterBinding] {
        &self.bindings
    }
}

/// A complete action occurrence. Actor is privileged and never an input slot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Action {
    affordance: AffordanceId,
    actor: EntityId,
    inputs: Box<[Value]>,
}

impl Action {
    pub fn new(affordance: AffordanceId, actor: EntityId, inputs: impl Into<Box<[Value]>>) -> Self {
        Self {
            affordance,
            actor,
            inputs: inputs.into(),
        }
    }

    pub fn affordance(&self) -> &AffordanceId {
        &self.affordance
    }

    pub fn actor(&self) -> EntityId {
        self.actor
    }

    pub fn inputs(&self) -> &[Value] {
        &self.inputs
    }
}

/// The outcome is private to the app unless its disclosure policy says otherwise.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ActionResults {
    outcome: Option<OutcomeId>,
    bindings: BTreeMap<ParameterId, Value>,
}

impl ActionResults {
    pub fn new(bindings: BTreeMap<ParameterId, Value>) -> Self {
        Self {
            outcome: None,
            bindings,
        }
    }

    pub fn with_outcome(mut self, outcome: Option<OutcomeId>) -> Self {
        self.outcome = outcome;
        self
    }

    pub fn empty() -> Self {
        Self::default()
    }

    pub fn outcome(&self) -> Option<&OutcomeId> {
        self.outcome.as_ref()
    }

    pub fn bindings(&self) -> &BTreeMap<ParameterId, Value> {
        &self.bindings
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(value: &str) -> ParameterId {
        ParameterId::new(value).unwrap()
    }

    #[test]
    fn stable_ids_reject_ambiguous_names() {
        assert!(AffordanceId::new("").is_err());
        assert!(AffordanceId::new("two words").is_err());
        assert!(AffordanceId::new("core:take").is_ok());
        assert!(ParameterId::new("destination").is_ok());
        for name in ["", "two words", "core:take"] {
            assert_eq!(name.parse::<AffordanceId>(), AffordanceId::new(name));
        }
    }

    #[test]
    fn symbol_values_retain_their_domain() {
        let direction = SymbolDomainId::new("direction").unwrap();
        let north = SymbolId::new("north").unwrap();
        let value = Value::Symbol(SymbolValue::new(direction.clone(), north));
        assert_eq!(value.sort(), ValueSort::Symbol(direction));
    }

    #[test]
    fn actor_is_not_an_input_slot() {
        let action = Action::new(
            AffordanceId::new("take").unwrap(),
            EntityId(7),
            vec![Value::Entity(EntityId(9))],
        );
        assert_eq!(action.actor(), EntityId(7));
        assert_eq!(action.inputs(), [Value::Entity(EntityId(9))]);
    }

    #[test]
    fn parameter_identity_and_dense_slot_are_independent() {
        let parameter = Parameter::new(
            id("destination"),
            "Destination room",
            ValueSort::Entity,
            Some(2),
        )
        .unwrap();
        assert_eq!(parameter.id().as_str(), "destination");
        assert_eq!(parameter.label(), "Destination room");
        assert_eq!(parameter.input_slot(), Some(2));
    }

    #[test]
    fn partial_action_names_each_binding() {
        let partial = PartialAction::new(
            AffordanceId::new("put").unwrap(),
            vec![ParameterBinding::new(
                id("container"),
                Value::Entity(EntityId(4)),
            )],
        );
        assert_eq!(partial.bindings()[0].parameter().as_str(), "container");
    }
}

//! Registered readers and evaluation for the canonical affordance state algebra.
//!
//! Stored components and relations remain world truth. This registry gives their
//! stable schema ids typed evaluators for live and modeled observations.

use std::any::{TypeId, type_name};
use std::collections::{HashMap, HashSet};
use std::fmt;

use musce_core::{Component, ComponentRole, Containment, EntityId, Locus, Relation, World};

use crate::GaugeId;
use crate::meter::{Abort, Meter};
use crate::schema::GaugeTest;
use crate::schema::{
    Action, ActionResults, AffordanceSchema, ComponentId, Condition, Formula, GaugeRegionId,
    LocalId, NameError, OptionalEntity, ParameterId, ParameterMode, RelationId, SymbolDomainId,
    SymbolId, SymbolValue, TemplateId, Term, Value, ValueSort,
};

mod belief;
mod binding;
mod fixed;
mod gauges;
mod observation;
mod reads;
mod successor;
mod templates;
mod validation;
pub use belief::{Belief, BeliefError};
pub use binding::{ActorPlace, Binding, bind_by_guards, stations};
use gauges::GaugeEntry;
pub use gauges::{Dependency, FixedField, GaugeInputs, GaugeKind, GaugeResult};
pub use observation::{Baseline, Expected, Reading, Slot};
pub use reads::{Node, StateReads};
pub use successor::{Successor, SuccessorError};
pub use templates::{EntityTemplate, RegisteredTemplate};

#[cfg(test)]
mod tests;

type RelationReader = Box<dyn Fn(&World, EntityId) -> Option<EntityId> + Send + Sync>;
type ComponentReader = Box<dyn Fn(&World, EntityId) -> bool + Send + Sync>;
type WorldCheck = fn(&World) -> bool;

struct RelationEntry {
    rust_type: TypeId,
    type_name: &'static str,
    read: RelationReader,
    registered: WorldCheck,
}

struct ComponentEntry {
    rust_type: TypeId,
    type_name: &'static str,
    read: ComponentReader,
    registered: WorldCheck,
    kind: ComponentKind,
    has_fixed_fields: bool,
}

/// How a component's presence relates to the other reads of an observation
/// (C-D1.3). Only a `Stored` component is a primitive read; the other two are
/// derived and always equal their derivation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComponentKind {
    /// The identity component: present exactly on live entities.
    Identity,
    /// The forward link of the relation with this tag: present exactly when the
    /// relation's target is set.
    RelationLink(&'static str),
    /// A primitive read: the component is stored on the entity.
    Stored,
}

/// Failure while assembling stable state vocabulary.
#[derive(Debug)]
pub enum StateRegistrationError {
    Name(NameError),
    IdCollision {
        kind: &'static str,
        id: String,
        existing: &'static str,
        attempted: &'static str,
    },
    InvalidTemplate {
        id: TemplateId,
        reason: String,
    },
    DuplicateGauge(String),
    InvalidGauge {
        gauge: String,
        reason: String,
    },
    DuplicateSymbolDomain(String),
    InvalidSymbolDomain {
        domain: String,
        reason: String,
    },
}

impl From<NameError> for StateRegistrationError {
    fn from(value: NameError) -> Self {
        Self::Name(value)
    }
}

impl fmt::Display for StateRegistrationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StateRegistrationError::Name(error) => error.fmt(f),
            StateRegistrationError::IdCollision {
                kind,
                id,
                existing,
                attempted,
            } => write!(
                f,
                "{kind} id {id:?} is already bound to {existing}, not {attempted}"
            ),
            StateRegistrationError::InvalidTemplate { id, reason } => {
                write!(f, "invalid template {id}: {reason}")
            }
            StateRegistrationError::DuplicateGauge(id) => {
                write!(f, "gauge id {id:?} is already registered")
            }
            StateRegistrationError::InvalidGauge { gauge, reason } => {
                write!(f, "invalid gauge {gauge:?}: {reason}")
            }
            StateRegistrationError::DuplicateSymbolDomain(id) => {
                write!(f, "symbol domain {id:?} is already registered")
            }
            StateRegistrationError::InvalidSymbolDomain { domain, reason } => {
                write!(f, "invalid symbol domain {domain:?}: {reason}")
            }
        }
    }
}

impl std::error::Error for StateRegistrationError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            StateRegistrationError::Name(error) => Some(error),
            _ => None,
        }
    }
}

/// State readers whose typed world registration is missing at activation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateActivationError {
    missing: Box<[String]>,
}

impl StateActivationError {
    pub fn missing(&self) -> &[String] {
        &self.missing
    }
}

impl fmt::Display for StateActivationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "affordance state vocabulary is missing world types or link targets: {}",
            self.missing.join(", ")
        )
    }
}

impl std::error::Error for StateActivationError {}

/// A malformed action, term, or state reference during evaluation.
/// The identities a formula's Entity locals range over (C-D1.5): every live
/// entity, or the live members of a supplied knowledge set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WitnessDomain<'a> {
    Live,
    LiveKnown(&'a [EntityId]),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EvaluationError {
    UnknownRelation(RelationId),
    InvalidRelationTag(NameError),
    UnknownComponent(ComponentId),
    UnknownGauge(GaugeId),
    UnknownGaugeRegion {
        gauge: GaugeId,
        region: GaugeRegionId,
    },
    UnknownSymbolDomain(SymbolDomainId),
    UnknownParameter(ParameterId),
    WrongParameterMode {
        parameter: ParameterId,
        expected: ParameterMode,
        actual: ParameterMode,
    },
    MissingParameterValue {
        parameter: ParameterId,
        mode: ParameterMode,
    },
    WrongValueSort {
        parameter: ParameterId,
        expected: ValueSort,
        actual: ValueSort,
    },
    UndeclaredLocal(LocalId),
    NonEnumerableLocal(LocalId),
    ExpectedEntity(ValueSort),
    InvalidFormula(String),
    UnorderedGauge(GaugeId),
    Reader(String),
    GaugeAtModeledState(GaugeId),
}

impl fmt::Display for EvaluationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EvaluationError::InvalidRelationTag(error) => error.fmt(f),
            EvaluationError::UnknownRelation(id) => write!(f, "unknown relation id {id}"),
            EvaluationError::UnknownComponent(id) => write!(f, "unknown component id {id}"),
            EvaluationError::UnknownGauge(id) => write!(f, "unknown gauge id {}", id.as_str()),
            EvaluationError::UnknownGaugeRegion { gauge, region } => {
                write!(f, "unknown region {region} for gauge {}", gauge.as_str())
            }
            EvaluationError::UnknownSymbolDomain(id) => {
                write!(f, "unknown symbol domain {id}")
            }
            EvaluationError::UnknownParameter(id) => write!(f, "unknown parameter id {id}"),
            EvaluationError::WrongParameterMode {
                parameter,
                expected,
                actual,
            } => write!(
                f,
                "parameter {parameter} has mode {actual:?}, expected {expected:?}"
            ),
            EvaluationError::MissingParameterValue { parameter, mode } => {
                write!(f, "missing {mode:?} value for parameter {parameter}")
            }
            EvaluationError::WrongValueSort {
                parameter,
                expected,
                actual,
            } => write!(
                f,
                "parameter {parameter} has value sort {actual:?}, expected {expected:?}"
            ),
            EvaluationError::UndeclaredLocal(id) => write!(f, "undeclared local {id}"),
            EvaluationError::NonEnumerableLocal(id) => {
                write!(f, "local {id} has a non-enumerable Text domain")
            }
            EvaluationError::ExpectedEntity(actual) => {
                write!(f, "state position requires Entity, got {actual:?}")
            }
            EvaluationError::InvalidFormula(message) | EvaluationError::Reader(message) => {
                f.write_str(message)
            }
            EvaluationError::UnorderedGauge(gauge) => {
                write!(f, "gauge {} has no order", gauge.as_str())
            }
            EvaluationError::GaugeAtModeledState(gauge) => {
                write!(f, "missing modeled projection for gauge {}", gauge.as_str())
            }
        }
    }
}

impl std::error::Error for EvaluationError {}

/// The read vocabulary for canonical conditions, including the engine-owned
/// containment relation and locus marker.
pub struct StateRegistry {
    relations: HashMap<RelationId, RelationEntry>,
    components: HashMap<ComponentId, ComponentEntry>,
    gauges: HashMap<GaugeId, GaugeEntry>,
    templates: HashMap<TemplateId, std::sync::Arc<RegisteredTemplate>>,
    symbols: HashMap<SymbolDomainId, Box<[SymbolId]>>,
}

impl Default for StateRegistry {
    fn default() -> Self {
        let mut state = Self {
            relations: HashMap::new(),
            components: HashMap::new(),
            gauges: HashMap::new(),
            templates: HashMap::new(),
            symbols: HashMap::new(),
        };
        state
            .register_relation::<Containment>()
            .expect("valid built-in containment reader");
        state
            .register_component::<Locus>()
            .expect("valid built-in locus reader");
        state
    }
}

impl StateRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a typed relation reader under its stable persisted target tag.
    pub fn register_relation<R: Relation>(&mut self) -> Result<RelationId, StateRegistrationError> {
        let id = RelationId::new(R::TARGET_TAG)?;
        let rust_type = TypeId::of::<R>();
        if let Some(existing) = self.relations.get(&id) {
            if existing.rust_type == rust_type {
                return Ok(id);
            }
            return Err(StateRegistrationError::IdCollision {
                kind: "relation",
                id: id.to_string(),
                existing: existing.type_name,
                attempted: type_name::<R>(),
            });
        }
        self.relations.insert(
            id.clone(),
            RelationEntry {
                rust_type,
                type_name: type_name::<R>(),
                read: Box::new(|world, source| world.target_of::<R>(source)),
                registered: |world| world.is_relation_registered::<R>(),
            },
        );
        Ok(id)
    }

    /// Register a typed component-presence reader under its persisted tag.
    pub fn register_component<C: Component>(
        &mut self,
    ) -> Result<ComponentId, StateRegistrationError> {
        let id = ComponentId::new(C::STORED_AS)?;
        let rust_type = TypeId::of::<C>();
        if let Some(existing) = self.components.get(&id) {
            if existing.rust_type == rust_type {
                return Ok(id);
            }
            return Err(StateRegistrationError::IdCollision {
                kind: "component",
                id: id.to_string(),
                existing: existing.type_name,
                attempted: type_name::<C>(),
            });
        }
        self.components.insert(
            id.clone(),
            ComponentEntry {
                rust_type,
                type_name: type_name::<C>(),
                read: Box::new(|world, entity| world.has::<C>(entity)),
                registered: |world| world.is_component_registered::<C>(),
                has_fixed_fields: false,
                kind: match C::ROLE {
                    ComponentRole::Identity => ComponentKind::Identity,
                    ComponentRole::RelationLink => ComponentKind::RelationLink(C::STORED_AS),
                    ComponentRole::Stored => ComponentKind::Stored,
                },
            },
        );
        Ok(id)
    }

    /// Register a finite symbolic input/local domain.
    pub fn register_symbol_domain(
        &mut self,
        id: SymbolDomainId,
        members: impl Into<Box<[SymbolId]>>,
    ) -> Result<(), StateRegistrationError> {
        if self.symbols.contains_key(&id) {
            return Err(StateRegistrationError::DuplicateSymbolDomain(
                id.to_string(),
            ));
        }
        let members = members.into();
        if members.is_empty() {
            return Err(StateRegistrationError::InvalidSymbolDomain {
                domain: id.to_string(),
                reason: "a finite domain must contain at least one member".into(),
            });
        }
        let mut unique = HashSet::new();
        if let Some(duplicate) = members
            .iter()
            .find(|member| !unique.insert((*member).clone()))
        {
            return Err(StateRegistrationError::InvalidSymbolDomain {
                domain: id.to_string(),
                reason: format!("duplicate member {duplicate}"),
            });
        }
        self.symbols.insert(id, members);
        Ok(())
    }

    pub fn has_relation(&self, id: &RelationId) -> bool {
        self.relations.contains_key(id)
    }

    pub fn has_component(&self, id: &ComponentId) -> bool {
        self.components.contains_key(id)
    }

    /// Every registered relation id, sorted.
    pub fn relation_ids(&self) -> Vec<&RelationId> {
        let mut ids: Vec<_> = self.relations.keys().collect();
        ids.sort();
        ids
    }

    /// Every registered component id, sorted.
    pub fn component_ids(&self) -> Vec<&ComponentId> {
        let mut ids: Vec<_> = self.components.keys().collect();
        ids.sort();
        ids
    }

    /// Whether `entity` has the component registered under `id`.
    pub fn read_component(
        &self,
        id: &ComponentId,
        world: &World,
        entity: EntityId,
    ) -> Result<bool, EvaluationError> {
        let entry = self
            .components
            .get(id)
            .ok_or_else(|| EvaluationError::UnknownComponent(id.clone()))?;
        Ok((entry.read)(world, entity))
    }

    /// The target of `source` in the relation registered under `id`.
    pub fn read_relation(
        &self,
        id: &RelationId,
        world: &World,
        source: EntityId,
    ) -> Result<Option<EntityId>, EvaluationError> {
        let entry = self
            .relations
            .get(id)
            .ok_or_else(|| EvaluationError::UnknownRelation(id.clone()))?;
        Ok((entry.read)(world, source))
    }

    /// The kind of the component registered under `id`.
    pub fn component_kind(&self, id: &ComponentId) -> Result<ComponentKind, EvaluationError> {
        let entry = self
            .components
            .get(id)
            .ok_or_else(|| EvaluationError::UnknownComponent(id.clone()))?;
        Ok(entry.kind)
    }

    pub fn has_symbol_domain(&self, id: &SymbolDomainId) -> bool {
        self.symbols.contains_key(id)
    }

    pub fn has_symbol(&self, value: &SymbolValue) -> bool {
        self.symbols
            .get(value.domain())
            .is_some_and(|members| members.contains(value.value()))
    }

    pub(crate) fn first_symbol(&self, domain: &SymbolDomainId) -> Option<SymbolValue> {
        self.symbols
            .get(domain)
            .and_then(|members| members.first())
            .cloned()
            .map(|member| SymbolValue::new(domain.clone(), member))
    }

    /// Check typed readers and template link targets against the activated world.
    pub fn validate_world(&self, world: &World) -> Result<(), StateActivationError> {
        let mut missing = Vec::new();
        for (id, entry) in &self.relations {
            if !(entry.registered)(world) {
                missing.push(format!("relation {id} ({})", entry.type_name));
            }
        }
        for (id, entry) in &self.components {
            if !(entry.registered)(world) {
                missing.push(format!("component {id} ({})", entry.type_name));
            }
        }
        for (id, template) in &self.templates {
            for (relation, link) in &template.links {
                let target = link.target;
                if !world.contains(target) {
                    missing.push(format!("template {id} link {relation} to {target:?}"));
                }
            }
        }
        if missing.is_empty() {
            Ok(())
        } else {
            missing.sort();
            Err(StateActivationError {
                missing: missing.into_boxed_slice(),
            })
        }
    }

    /// Evaluate a canonical formula against one action and optional
    /// successful results. Formula locals are existentially enumerated from the
    /// live world or their registered finite symbol domain.
    pub fn evaluate(
        &self,
        formula: &Formula,
        schema: &AffordanceSchema,
        action: &Action,
        outcome: Option<&ActionResults>,
        world: &World,
    ) -> Result<bool, EvaluationError> {
        let mut unlimited = Meter::new(u64::MAX);
        match self.evaluate_metered(
            formula,
            schema,
            action,
            outcome,
            world,
            WitnessDomain::Live,
            &mut unlimited,
        ) {
            Ok(holds) => Ok(holds),
            Err(Abort::Error(error)) => Err(error),
            Err(Abort::Exhausted) => unreachable!("one evaluation cannot charge u64::MAX units"),
        }
    }

    /// `evaluate` under a work budget and over a chosen Entity witness domain:
    /// Charge each condition and candidate. Gauge formulas also pay for
    /// validation, reader dependencies and query membership.
    #[allow(clippy::too_many_arguments)]
    pub fn evaluate_metered<S: StateReads + ?Sized>(
        &self,
        formula: &Formula,
        schema: &AffordanceSchema,
        action: &Action,
        outcome: Option<&ActionResults>,
        reads: &S,
        domain: WitnessDomain<'_>,
        meter: &mut Meter,
    ) -> Result<bool, Abort<EvaluationError>> {
        if formula.reads_gauge() {
            self.validate_gauge_formula(formula, schema, action, meter)?;
        }
        let mut locals = HashMap::new();
        self.evaluate_locals(
            0,
            formula,
            schema,
            action,
            outcome,
            reads,
            domain,
            &mut locals,
            meter,
        )
    }

    /// Check a formula against this vocabulary and `schema`'s parameters without
    /// evaluating it: the check registration runs on every guard.
    pub fn validate_formula(
        &self,
        formula: &Formula,
        schema: &AffordanceSchema,
    ) -> Result<(), String> {
        crate::perform::validate_signature(schema, self).map_err(|error| error.to_string())?;
        crate::perform::validate_formula(formula, schema, self)
    }

    /// Resolve a non-local term against one action and optional
    /// successful results. Effect contracts use this to bind the entities named
    /// by a schema without duplicating parameter-slot interpretation.
    pub fn resolve_ground_term(
        &self,
        term: &Term,
        schema: &AffordanceSchema,
        action: &Action,
        outcome: Option<&ActionResults>,
    ) -> Result<Value, EvaluationError> {
        self.resolve(term, schema, action, outcome, &HashMap::new())
    }

    #[allow(clippy::too_many_arguments)]
    fn evaluate_locals<S: StateReads + ?Sized>(
        &self,
        at: usize,
        formula: &Formula,
        schema: &AffordanceSchema,
        action: &Action,
        outcome: Option<&ActionResults>,
        reads: &S,
        domain: WitnessDomain<'_>,
        locals: &mut HashMap<LocalId, Value>,
        meter: &mut Meter,
    ) -> Result<bool, Abort<EvaluationError>> {
        let Some(local) = formula.locals().get(at) else {
            for condition in formula.conditions() {
                meter.charge()?;
                let holds = if let Condition::Gauge {
                    entity,
                    gauge,
                    test,
                } = condition
                {
                    let resolve = |t| {
                        self.entity(t, schema, action, outcome, locals)
                            .map_err(Abort::Error)
                    };
                    let left = reads.gauge_metered(self, gauge, resolve(entity)?, meter)?;
                    let right = if let GaugeTest::Compare(_, other) = test {
                        reads.gauge_metered(self, gauge, resolve(other)?, meter)?
                    } else {
                        None
                    };
                    self.test_gauge(gauge, test, left, right)
                        .map_err(Abort::Error)?
                } else {
                    self.evaluate_condition(condition, schema, action, outcome, reads, locals)
                        .map_err(Abort::Error)?
                };
                if !holds {
                    return Ok(false);
                }
            }
            return Ok(true);
        };

        let candidates = match self.fixed_candidates(
            local, formula, schema, action, outcome, reads, domain, locals, meter,
        )? {
            Some(candidates) => candidates,
            None => {
                if formula.reads_gauge() {
                    meter.charge_n(match domain {
                        WitnessDomain::Live => reads.live_scan_cost(),
                        WitnessDomain::LiveKnown(known) => known.len() as u64,
                    })?;
                }
                self.local_candidates(local.id(), local.sort(), reads, domain)
                    .map_err(Abort::Error)?
            }
        };
        for candidate in candidates {
            meter.charge()?;
            locals.insert(local.id().clone(), candidate);
            if self.evaluate_locals(
                at + 1,
                formula,
                schema,
                action,
                outcome,
                reads,
                domain,
                locals,
                meter,
            )? {
                locals.remove(local.id());
                return Ok(true);
            }
        }
        locals.remove(local.id());
        Ok(false)
    }

    fn local_candidates<S: StateReads + ?Sized>(
        &self,
        id: &LocalId,
        sort: &ValueSort,
        reads: &S,
        domain: WitnessDomain<'_>,
    ) -> Result<Vec<Value>, EvaluationError> {
        match sort {
            ValueSort::Entity => Ok(match domain {
                WitnessDomain::Live => reads.live().into_iter().map(Value::Entity).collect(),
                WitnessDomain::LiveKnown(known) => known
                    .iter()
                    .filter(|&&entity| reads.contains(entity))
                    .map(|&entity| Value::Entity(entity))
                    .collect(),
            }),
            ValueSort::Text => Err(EvaluationError::NonEnumerableLocal(id.clone())),
            ValueSort::Symbol(domain) => self
                .symbols
                .get(domain)
                .map(|members| {
                    members
                        .iter()
                        .cloned()
                        .map(|member| Value::Symbol(SymbolValue::new(domain.clone(), member)))
                        .collect()
                })
                .ok_or_else(|| EvaluationError::UnknownSymbolDomain(domain.clone())),
        }
    }

    fn evaluate_condition<S: StateReads + ?Sized>(
        &self,
        condition: &Condition,
        schema: &AffordanceSchema,
        action: &Action,
        outcome: Option<&ActionResults>,
        reads: &S,
        locals: &HashMap<LocalId, Value>,
    ) -> Result<bool, EvaluationError> {
        match condition {
            Condition::RelationTarget {
                source,
                relation,
                target,
            } => {
                let source = self.entity(source, schema, action, outcome, locals)?;
                let actual = reads.relation_target(self, relation, source)?;
                self.optional_entity(actual, target, schema, action, outcome, locals)
            }
            Condition::ComponentPresent {
                entity,
                component,
                present,
            } => {
                let entity = self.entity(entity, schema, action, outcome, locals)?;
                Ok(reads.component_present(self, component, entity)? == *present)
            }
            Condition::LocusOf { entity, locus } => {
                let entity = self.entity(entity, schema, action, outcome, locals)?;
                self.optional_entity(
                    reads.locus(self, entity)?,
                    locus,
                    schema,
                    action,
                    outcome,
                    locals,
                )
            }
            Condition::Gauge { .. } => unreachable!("gauge reads require the evaluation meter"),
            Condition::Exists { entity, exists } => {
                let entity = self.entity(entity, schema, action, outcome, locals)?;
                Ok(reads.contains(entity) == *exists)
            }
            Condition::Distinct { left, right } => Ok(self
                .resolve(left, schema, action, outcome, locals)?
                != self.resolve(right, schema, action, outcome, locals)?),
        }
    }

    fn optional_entity(
        &self,
        actual: Option<EntityId>,
        constraint: &OptionalEntity,
        schema: &AffordanceSchema,
        action: &Action,
        outcome: Option<&ActionResults>,
        locals: &HashMap<LocalId, Value>,
    ) -> Result<bool, EvaluationError> {
        match constraint {
            OptionalEntity::Is(term) => {
                Ok(actual == Some(self.entity(term, schema, action, outcome, locals)?))
            }
            OptionalEntity::IsUnset => Ok(actual.is_none()),
            OptionalEntity::IsNot(term) => {
                Ok(actual != Some(self.entity(term, schema, action, outcome, locals)?))
            }
        }
    }

    fn entity(
        &self,
        term: &Term,
        schema: &AffordanceSchema,
        action: &Action,
        outcome: Option<&ActionResults>,
        locals: &HashMap<LocalId, Value>,
    ) -> Result<EntityId, EvaluationError> {
        let value = self.resolve(term, schema, action, outcome, locals)?;
        value
            .as_entity()
            .ok_or_else(|| EvaluationError::ExpectedEntity(value.sort()))
    }

    fn resolve(
        &self,
        term: &Term,
        schema: &AffordanceSchema,
        action: &Action,
        outcome: Option<&ActionResults>,
        locals: &HashMap<LocalId, Value>,
    ) -> Result<Value, EvaluationError> {
        match term {
            Term::Actor => Ok(Value::Entity(action.actor())),
            Term::Input(id) => parameter_value(id, ParameterMode::Input, schema, |p| {
                action.inputs().get(p.input_slot()? as usize)
            }),
            Term::Result(id) => parameter_value(id, ParameterMode::Result, schema, |_| {
                outcome?.bindings().get(id)
            }),
            Term::Local(id) => locals
                .get(id)
                .cloned()
                .ok_or_else(|| EvaluationError::UndeclaredLocal(id.clone())),
            Term::Constant(value) => Ok(value.clone()),
        }
    }
}

fn parameter_value<'a>(
    id: &ParameterId,
    expected_mode: ParameterMode,
    schema: &AffordanceSchema,
    value: impl FnOnce(&crate::schema::Parameter) -> Option<&'a Value>,
) -> Result<Value, EvaluationError> {
    let parameter = schema
        .parameter(id)
        .ok_or_else(|| EvaluationError::UnknownParameter(id.clone()))?;
    if parameter.mode() != expected_mode {
        return Err(EvaluationError::WrongParameterMode {
            parameter: id.clone(),
            expected: expected_mode,
            actual: parameter.mode(),
        });
    }
    let value =
        value(parameter)
            .cloned()
            .ok_or_else(|| EvaluationError::MissingParameterValue {
                parameter: id.clone(),
                mode: expected_mode,
            })?;
    if value.sort() != *parameter.sort() {
        return Err(EvaluationError::WrongValueSort {
            parameter: id.clone(),
            expected: parameter.sort().clone(),
            actual: value.sort(),
        });
    }
    Ok(value)
}

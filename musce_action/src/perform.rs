//! Immutable registration and shared execution for canonical affordances.
//!
//! Every caller supplies the same action and account-scoped verdict.
//! The performer validates the action, checks authority and ordered guards, and
//! only then lends the world to the app handler. It never derives authority from
//! the actor entity.

use std::collections::BTreeMap;
use std::fmt;

use musce_core::{EntityId, World};
use musce_proto::EventKind;

use crate::audience::StagedEvent;
use crate::caps::Verdict;
use crate::event::Event;
use crate::meter::{Abort, Meter};
use crate::schema::{
    Action, ActionResults, AffordanceId, AffordanceSchema, OutcomeId, ParameterId, Resolution,
    Value,
};
use crate::state::{
    EvaluationError, StateActivationError, StateReads, StateRegistrationError, StateRegistry,
    WitnessDomain,
};
use crate::{EffectContractError, EffectOracle, EventBatch};

mod validation;

use validation::validate_schema;
pub(crate) use validation::{validate_formula, validate_result_constraint, validate_signature};

#[cfg(test)]
mod tests;

/// One schema defect found while assembling the immutable registry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SchemaError {
    affordance: AffordanceId,
    issue: String,
}

impl SchemaError {
    fn new(affordance: AffordanceId, issue: impl Into<String>) -> Self {
        Self {
            affordance,
            issue: issue.into(),
        }
    }

    pub fn affordance(&self) -> &AffordanceId {
        &self.affordance
    }

    pub fn issue(&self) -> &str {
        &self.issue
    }
}

impl fmt::Display for SchemaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid affordance {}: {}", self.affordance, self.issue)
    }
}

impl std::error::Error for SchemaError {}

/// Failure while registering or activating the canonical affordance set.
#[derive(Debug)]
pub enum RegistryError {
    DuplicateAffordance(AffordanceId),
    InvalidSchema(SchemaError),
    StateRegistration(StateRegistrationError),
    StateActivation(StateActivationError),
}

impl fmt::Display for RegistryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RegistryError::DuplicateAffordance(id) => {
                write!(f, "affordance {id} is already registered")
            }
            RegistryError::InvalidSchema(error) => error.fmt(f),
            RegistryError::StateRegistration(error) => error.fmt(f),
            RegistryError::StateActivation(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for RegistryError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            RegistryError::InvalidSchema(error) => Some(error),
            RegistryError::StateRegistration(error) => Some(error),
            RegistryError::StateActivation(error) => Some(error),
            RegistryError::DuplicateAffordance(_) => None,
        }
    }
}

impl From<SchemaError> for RegistryError {
    fn from(value: SchemaError) -> Self {
        Self::InvalidSchema(value)
    }
}

impl From<StateActivationError> for RegistryError {
    fn from(value: StateActivationError) -> Self {
        Self::StateActivation(value)
    }
}

impl From<StateRegistrationError> for RegistryError {
    fn from(value: StateRegistrationError) -> Self {
        Self::StateRegistration(value)
    }
}

/// A typed adapter failed to decode or encode values matching its own schema.
/// The shared performer validates the canonical values first, so this always
/// signals drift in handwritten or generated adapter code, not ordinary play.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdapterError {
    message: String,
}

impl AdapterError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }

    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for AdapterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for AdapterError {}

/// A typed implementation's result before its generated adapter encodes values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TypedHandlerOutcome<T> {
    Committed(T),
    Refused(Box<str>),
    Failed(Box<str>),
}

impl<T> TypedHandlerOutcome<T> {
    pub fn committed(results: T) -> Self {
        Self::Committed(results)
    }

    pub fn refused(reason: impl Into<String>) -> Self {
        Self::Refused(reason.into().into_boxed_str())
    }

    pub fn failed(diagnostic: impl Into<String>) -> Self {
        Self::Failed(diagnostic.into().into_boxed_str())
    }
}

/// The permanent typed interface emitted for app content by `affordance!`.
/// Inputs decode once; observations are captured before the
/// mutation; narration receives both plus successful typed results afterward.
pub trait AffordanceDefinition: Send + Sync + 'static {
    type Inputs: Send + Sync + 'static;
    type Results: Send + Sync + 'static;
    type Observations: Send + Sync + 'static;

    fn schema(&self) -> AffordanceSchema;

    fn decode_inputs(&self, action: &Action) -> Result<Self::Inputs, AdapterError>;

    fn observe(&self, world: &World, actor: EntityId, inputs: &Self::Inputs) -> Self::Observations;

    fn execute(
        &self,
        ctx: &mut PerformCtx<'_>,
        inputs: &Self::Inputs,
    ) -> TypedHandlerOutcome<Self::Results>;

    fn encode_results(&self, results: &Self::Results) -> Result<ActionResults, AdapterError>;

    fn narrate(
        &self,
        ctx: &mut NarrationCtx<'_>,
        inputs: &Self::Inputs,
        results: &Self::Results,
        observations: &Self::Observations,
    );
}

/// The result returned by an app implementation after all shared checks pass.
/// `Refused` carries player text and is legal only before the first write of a
/// Contested or Opaque handler. `Failed` carries a diagnostic for a commit the
/// handler could not complete; the performer reports it as an error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HandlerOutcome {
    Committed(ActionResults),
    Refused(Box<str>),
    Failed(Box<str>),
}

impl HandlerOutcome {
    pub fn committed(outcome: ActionResults) -> Self {
        Self::Committed(outcome)
    }

    pub fn refused(reason: impl Into<String>) -> Self {
        Self::Refused(reason.into().into_boxed_str())
    }

    pub fn failed(diagnostic: impl Into<String>) -> Self {
        Self::Failed(diagnostic.into().into_boxed_str())
    }
}

/// Type-erased implementation beneath generated typed handler adapters.
pub type AffordanceHandler =
    Box<dyn for<'a> Fn(&mut PerformCtx<'a>, &Action) -> HandlerOutcome + Send + Sync + 'static>;

struct Entry {
    schema: AffordanceSchema,
    implementation: Box<dyn Implementation>,
}

trait Implementation: Send + Sync {
    fn prepare<'a>(
        &'a self,
        world: &World,
        action: &Action,
    ) -> Result<Box<dyn Invocation + 'a>, AdapterError>;
}

trait Invocation {
    fn execute(&mut self, ctx: &mut PerformCtx<'_>) -> Result<HandlerOutcome, AdapterError>;

    fn narrate(
        self: Box<Self>,
        ctx: &mut NarrationCtx<'_>,
        outcome: &ActionResults,
    ) -> Result<(), AdapterError>;
}

struct RawImplementation {
    handler: AffordanceHandler,
}

impl Implementation for RawImplementation {
    fn prepare<'a>(
        &'a self,
        _world: &World,
        action: &Action,
    ) -> Result<Box<dyn Invocation + 'a>, AdapterError> {
        Ok(Box::new(RawInvocation {
            handler: &self.handler,
            action: action.clone(),
        }))
    }
}

struct RawInvocation<'a> {
    handler: &'a AffordanceHandler,
    action: Action,
}

impl Invocation for RawInvocation<'_> {
    fn execute(&mut self, ctx: &mut PerformCtx<'_>) -> Result<HandlerOutcome, AdapterError> {
        Ok((self.handler)(ctx, &self.action))
    }

    fn narrate(
        self: Box<Self>,
        _ctx: &mut NarrationCtx<'_>,
        _outcome: &ActionResults,
    ) -> Result<(), AdapterError> {
        Ok(())
    }
}

struct TypedImplementation<D>(D);

impl<D: AffordanceDefinition> Implementation for TypedImplementation<D> {
    fn prepare<'a>(
        &'a self,
        world: &World,
        action: &Action,
    ) -> Result<Box<dyn Invocation + 'a>, AdapterError> {
        let inputs = self.0.decode_inputs(action)?;
        let observations = self.0.observe(world, action.actor(), &inputs);
        Ok(Box::new(TypedInvocation {
            definition: &self.0,
            inputs,
            observations,
            results: None,
        }))
    }
}

struct TypedInvocation<'a, D: AffordanceDefinition> {
    definition: &'a D,
    inputs: D::Inputs,
    observations: D::Observations,
    results: Option<D::Results>,
}

impl<D: AffordanceDefinition> Invocation for TypedInvocation<'_, D> {
    fn execute(&mut self, ctx: &mut PerformCtx<'_>) -> Result<HandlerOutcome, AdapterError> {
        match self.definition.execute(ctx, &self.inputs) {
            TypedHandlerOutcome::Committed(results) => {
                let outcome = self.definition.encode_results(&results)?;
                self.results = Some(results);
                Ok(HandlerOutcome::Committed(outcome))
            }
            TypedHandlerOutcome::Refused(reason) => Ok(HandlerOutcome::Refused(reason)),
            TypedHandlerOutcome::Failed(diagnostic) => Ok(HandlerOutcome::Failed(diagnostic)),
        }
    }

    fn narrate(
        self: Box<Self>,
        ctx: &mut NarrationCtx<'_>,
        _outcome: &ActionResults,
    ) -> Result<(), AdapterError> {
        let results = self
            .results
            .as_ref()
            .ok_or_else(|| AdapterError::new("typed narrator has no committed results"))?;
        self.definition
            .narrate(ctx, &self.inputs, results, &self.observations);
        Ok(())
    }
}

/// Mutable boot-time assembler. `build` consumes it so the live registry cannot
/// drift after planners, commands, and offers begin sharing it.
pub struct AffordanceRegistryBuilder {
    state: StateRegistry,
    entries: BTreeMap<AffordanceId, Entry>,
}

impl AffordanceRegistryBuilder {
    pub fn new(state: StateRegistry) -> Self {
        Self {
            state,
            entries: BTreeMap::new(),
        }
    }

    /// Validate and register one schema together with its required implementation.
    pub fn register(
        &mut self,
        schema: AffordanceSchema,
        handler: impl for<'a> Fn(&mut PerformCtx<'a>, &Action) -> HandlerOutcome + Send + Sync + 'static,
    ) -> Result<(), RegistryError> {
        self.insert(
            schema,
            Box::new(RawImplementation {
                handler: Box::new(handler),
            }),
        )
    }

    /// Register a typed definition through the same schema validation and
    /// immutable execution table used by raw engine-facing adapters.
    pub fn register_typed<D: AffordanceDefinition>(
        &mut self,
        definition: D,
    ) -> Result<(), RegistryError> {
        let schema = definition.schema();
        self.insert(schema, Box::new(TypedImplementation(definition)))
    }

    fn insert(
        &mut self,
        schema: AffordanceSchema,
        implementation: Box<dyn Implementation>,
    ) -> Result<(), RegistryError> {
        if self.entries.contains_key(schema.id()) {
            return Err(RegistryError::DuplicateAffordance(schema.id().clone()));
        }
        validate_schema(&schema, &self.state)?;
        self.entries.insert(
            schema.id().clone(),
            Entry {
                schema,
                implementation,
            },
        );
        Ok(())
    }

    /// Prove the typed readers are wired into `world` and consume all mutable
    /// registration state.
    pub fn build(self, world: &World) -> Result<AffordanceRegistry, RegistryError> {
        self.state.validate_world(world)?;
        Ok(AffordanceRegistry {
            state: self.state,
            entries: self.entries,
        })
    }
}

/// The app's immutable canonical affordance vocabulary and execution path.
pub struct AffordanceRegistry {
    state: StateRegistry,
    entries: BTreeMap<AffordanceId, Entry>,
}

pub(crate) fn validate_inputs(
    state: &StateRegistry,
    schema: &AffordanceSchema,
    action: &Action,
) -> Result<(), PerformError> {
    let expected = schema.inputs().count();
    if action.inputs().len() != expected {
        return Err(PerformError::InputCount {
            expected,
            actual: action.inputs().len(),
        });
    }
    for parameter in schema.inputs() {
        let slot = parameter.input_slot().expect("input parameter") as usize;
        let value = &action.inputs()[slot];
        if value.sort() != *parameter.sort() {
            return Err(PerformError::WrongInputSort {
                slot,
                expected: parameter.sort().clone(),
                actual: value.sort(),
            });
        }
        if matches!(value, Value::Symbol(symbol) if !state.has_symbol(symbol)) {
            return Err(PerformError::UnknownSymbol { slot });
        }
    }
    Ok(())
}

impl AffordanceRegistry {
    /// Build an activated registry with no affordances. Useful for apps that have
    /// not adopted canonical affordances yet and for focused context tests.
    pub fn empty(world: &World) -> Result<Self, RegistryError> {
        AffordanceRegistryBuilder::new(StateRegistry::new()).build(world)
    }

    pub fn schema(&self, id: &AffordanceId) -> Option<&AffordanceSchema> {
        self.entries.get(id).map(|entry| &entry.schema)
    }

    /// Registered schemas in stable symbolic-id order.
    pub fn schemas(&self) -> impl Iterator<Item = &AffordanceSchema> {
        self.entries.values().map(|entry| &entry.schema)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn state(&self) -> &StateRegistry {
        &self.state
    }

    /// Check `action` against `schema`: its input count, each input's sort,
    /// and each symbol's domain. Liveness is part of `blocked`, not this check.
    pub fn validate_action(
        &self,
        schema: &AffordanceSchema,
        action: &Action,
    ) -> Result<(), PerformError> {
        validate_inputs(&self.state, schema, action)
    }

    /// Check the exact active tuple against the frontier at resolution.
    pub fn validate_results(
        &self,
        id: &AffordanceId,
        outcome: &ActionResults,
        frontier: u64,
    ) -> Result<(), PerformError> {
        let schema = self
            .schema(id)
            .ok_or_else(|| PerformError::UnknownAffordance(id.clone()))?;
        validate_results(schema, &self.state, outcome, frontier)
    }

    /// Return the first refusal in declaration order.
    pub fn blocked<S: StateReads + ?Sized>(
        &self,
        schema: &AffordanceSchema,
        action: &Action,
        verdict: &Verdict,
        reads: &S,
        domain: WitnessDomain<'_>,
        meter: &mut Meter,
    ) -> Result<Option<Refusal>, Abort<EvaluationError>> {
        if let Some(reason) = self.blocked_before_guards(schema, action, verdict, reads, meter)? {
            return Ok(Some(reason));
        }
        self.blocked_by_guards(schema, action, reads, domain, meter)
    }

    /// X1 checks exact exclusions after liveness and authority pass.
    pub fn blocked_before_guards<S: StateReads + ?Sized>(
        &self,
        schema: &AffordanceSchema,
        action: &Action,
        verdict: &Verdict,
        reads: &S,
        meter: &mut Meter,
    ) -> Result<Option<Refusal>, Abort<EvaluationError>> {
        meter.charge()?;
        if !reads.contains(action.actor()) {
            return Ok(Some(Refusal::DeadActor(action.actor())));
        }
        for (slot, value) in action.inputs().iter().enumerate() {
            meter.charge()?;
            if let Value::Entity(entity) = value
                && !reads.contains(*entity)
            {
                return Ok(Some(Refusal::DeadInput {
                    slot,
                    entity: *entity,
                }));
            }
        }
        meter.charge()?;
        if !schema.gate().permits(verdict) {
            return Ok(Some(Refusal::Gate));
        }
        Ok(None)
    }

    pub fn blocked_by_guards<S: StateReads + ?Sized>(
        &self,
        schema: &AffordanceSchema,
        action: &Action,
        reads: &S,
        domain: WitnessDomain<'_>,
        meter: &mut Meter,
    ) -> Result<Option<Refusal>, Abort<EvaluationError>> {
        for (index, guard) in schema.guards().iter().enumerate() {
            meter.charge()?;
            if !self.state.evaluate_metered(
                guard.formula(),
                schema,
                action,
                None,
                reads,
                domain,
                meter,
            )? {
                return Ok(Some(Refusal::Guard {
                    index,
                    reason: guard.reason().into(),
                }));
            }
        }
        Ok(None)
    }

    /// Perform through the one validation/gate/guard/handler contract. Kept inside
    /// the crate so app entry points must borrow it through `Ctx` or `SystemCtx`.
    pub(crate) fn perform(
        &self,
        world: &mut World,
        out: &mut EventBatch,
        verdict: &Verdict,
        action: &Action,
    ) -> Result<PerformOutcome, PerformError> {
        match self.perform_metered(
            world,
            out,
            verdict,
            action,
            &mut Meter::new(u64::MAX),
            false,
        ) {
            Ok(result) => Ok(result),
            Err(Abort::Error(error)) => Err(error),
            Err(Abort::Exhausted) => unreachable!("one check cannot charge u64::MAX units"),
        }
    }

    pub(crate) fn perform_metered(
        &self,
        world: &mut World,
        out: &mut EventBatch,
        verdict: &Verdict,
        action: &Action,
        meter: &mut Meter,
        check_promises: bool,
    ) -> Result<PerformOutcome, Abort<PerformError>> {
        meter.charge()?;
        let entry = self.entries.get(action.affordance()).ok_or_else(|| {
            Abort::Error(PerformError::UnknownAffordance(action.affordance().clone()))
        })?;
        meter.charge_n(entry.schema.parameters().len() as u64)?;
        self.validate_action(&entry.schema, action)
            .map_err(Abort::Error)?;
        match self.blocked(
            &entry.schema,
            action,
            verdict,
            &*world,
            WitnessDomain::Live,
            meter,
        ) {
            Ok(None) => {}
            Ok(Some(refusal)) => return Ok(PerformOutcome::Refused(refusal)),
            Err(Abort::Error(error)) => return Err(Abort::Error(error.into())),
            Err(Abort::Exhausted) => return Err(Abort::Exhausted),
        }
        let oracle = check_promises
            .then(|| EffectOracle::capture(self, world, action))
            .transpose()
            .map_err(|e| Abort::Error(PerformError::Contract(Box::new(e))))?;
        self.invoke(entry, world, out, verdict, action, oracle)
            .map_err(Abort::Error)
    }

    fn invoke(
        &self,
        entry: &Entry,
        world: &mut World,
        out: &mut EventBatch,
        verdict: &Verdict,
        action: &Action,
        oracle: Option<EffectOracle>,
    ) -> Result<PerformOutcome, PerformError> {
        let mut invocation = entry
            .implementation
            .prepare(world, action)
            .map_err(|error| PerformError::Adapter {
                affordance: action.affordance().clone(),
                error,
            })?;
        let before = world.write_revision();
        let outcome = {
            let mut ctx =
                PerformCtx::new(world, verdict, action.actor(), &self.state, &entry.schema);
            invocation
                .execute(&mut ctx)
                .map_err(|error| PerformError::Adapter {
                    affordance: action.affordance().clone(),
                    error,
                })?
        };
        match outcome {
            HandlerOutcome::Committed(outcome) => {
                validate_results(&entry.schema, &self.state, &outcome, world.next_id())?;
                if let Some(check) = oracle {
                    check
                        .verify_promises(self, world, &entry.schema, &outcome)
                        .map_err(|e| PerformError::Contract(Box::new(e)))?;
                }
                let mut pending_out = EventBatch::with_limit(out.limit_remaining());
                let mut ctx = NarrationCtx::new(world, &mut pending_out, action.actor());
                invocation
                    .narrate(&mut ctx, &outcome)
                    .map_err(|error| PerformError::Adapter {
                        affordance: action.affordance().clone(),
                        error,
                    })?;
                out.append(pending_out);
                Ok(PerformOutcome::Committed(outcome))
            }
            HandlerOutcome::Refused(reason) if world.write_revision() != before => {
                Err(PerformError::RefusalAfterWrite {
                    affordance: action.affordance().clone(),
                    reason,
                })
            }
            HandlerOutcome::Refused(reason)
                if entry.schema.resolution() == Resolution::Deterministic =>
            {
                Err(PerformError::DeterministicRefusal {
                    affordance: action.affordance().clone(),
                    reason,
                })
            }
            HandlerOutcome::Refused(reason) => {
                Ok(PerformOutcome::Refused(Refusal::Resolution { reason }))
            }
            HandlerOutcome::Failed(diagnostic) => Err(PerformError::HandlerFailed {
                affordance: action.affordance().clone(),
                diagnostic,
            }),
        }
    }
}

/// The deliberately small capability lent to an app implementation after all
/// shared checks pass. Actor and verdict are read-only; authority is never
/// reconstructed from world components. It has no output capability: narration
/// runs only after a valid commit through [`NarrationCtx`].
pub struct PerformCtx<'a> {
    pub world: &'a mut World,
    verdict: &'a Verdict,
    actor: EntityId,
    state: &'a StateRegistry,
    schema: &'a AffordanceSchema,
}

impl<'a> PerformCtx<'a> {
    fn new(
        world: &'a mut World,
        verdict: &'a Verdict,
        actor: EntityId,
        state: &'a StateRegistry,
        schema: &'a AffordanceSchema,
    ) -> Self {
        Self {
            world,
            verdict,
            actor,
            state,
            schema,
        }
    }

    /// Spawn the role's default entity. The handler owns any further mutations.
    pub fn spawn_result(&mut self, role: &str) -> Result<EntityId, crate::ApplyError> {
        let template = self
            .schema
            .contract()
            .template_for(role)
            .and_then(|id| self.state.template(id))
            .ok_or_else(|| crate::ApplyError::MissingTemplate(role.into()))?;
        template.spawn(self.world)
    }

    pub fn actor(&self) -> EntityId {
        self.actor
    }

    pub fn verdict(&self) -> &Verdict {
        self.verdict
    }

    pub fn permits(&self, cap: crate::CapId) -> bool {
        self.verdict.permits(cap)
    }

    pub fn is_su(&self) -> bool {
        self.verdict.is_su()
    }
}

/// Read-only post-commit world access plus staged semantic output. A typed
/// narrator receives the observations captured before mutation separately, so
/// consumed or moved state never has to be reconstructed from the new world.
pub struct NarrationCtx<'a> {
    pub world: &'a World,
    out: &'a mut EventBatch,
    actor: EntityId,
}

impl<'a> NarrationCtx<'a> {
    fn new(world: &'a World, out: &'a mut EventBatch, actor: EntityId) -> Self {
        Self { world, out, actor }
    }

    pub fn actor(&self) -> EntityId {
        self.actor
    }

    pub fn emit_self(&mut self, kind: EventKind, text: impl Into<String>) {
        self.emit_entity(self.actor, kind, text);
    }

    pub fn present_self(&mut self, kind: EventKind, view: impl crate::Present) {
        self.present_entity(self.actor, kind, view);
    }

    /// Share one filtered value with the listener's systems and its connections.
    pub fn observe_entity(
        &mut self,
        listener: EntityId,
        kind: EventKind,
        view: impl crate::Present,
    ) {
        self.out.observe_entity(listener, kind, view);
    }

    pub fn present_entity(&mut self, target: EntityId, kind: EventKind, view: impl crate::Present) {
        self.out.push(StagedEvent::new(Event::present(
            crate::Audience::Entity(target),
            kind,
            view,
        )));
    }

    pub fn emit_entity(&mut self, entity: EntityId, kind: EventKind, text: impl Into<String>) {
        self.out
            .push(StagedEvent::new(Event::to_entity(entity, kind, text)));
    }

    pub fn emit_locus(&mut self, locus: EntityId, kind: EventKind, text: impl Into<String>) {
        self.out
            .push(StagedEvent::new(Event::to_locus(locus, kind, text)));
    }

    pub fn emit_locus_except(
        &mut self,
        locus: EntityId,
        kind: EventKind,
        text: impl Into<String>,
        exclude: &[EntityId],
    ) {
        self.out.push(StagedEvent::excluding(
            Event::to_locus(locus, kind, text),
            exclude.to_vec(),
        ));
    }
}

/// A normal non-commit. Every variant but `Resolution` is a pre-handler block,
/// checked in declaration order; `Resolution` is a Contested or Opaque handler
/// declining before its first write.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    DeadActor(EntityId),
    DeadInput { slot: usize, entity: EntityId },
    Gate,
    Guard { index: usize, reason: Box<str> },
    Resolution { reason: Box<str> },
}

/// A completed canonical attempt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PerformOutcome {
    Committed(ActionResults),
    Refused(Refusal),
}

/// Malformed action, evaluation failure, handler failure, or handler contract
/// drift.
#[derive(Debug)]
pub enum PerformError {
    Contract(Box<EffectContractError>),
    UnknownAffordance(AffordanceId),
    ActorMismatch {
        caller: EntityId,
        action: EntityId,
    },
    InputCount {
        expected: usize,
        actual: usize,
    },
    WrongInputSort {
        slot: usize,
        expected: crate::schema::ValueSort,
        actual: crate::schema::ValueSort,
    },
    UnknownSymbol {
        slot: usize,
    },
    Evaluation(EvaluationError),
    UnlistedOutcome(Option<OutcomeId>),
    UndeclaredResult(ParameterId),
    MissingResult(ParameterId),
    ResultCount {
        expected: usize,
        actual: usize,
    },
    WrongResultSort {
        role: ParameterId,
        expected: crate::schema::ValueSort,
        actual: crate::schema::ValueSort,
    },
    UnallocatedResult {
        role: ParameterId,
        entity: EntityId,
    },
    UnknownResultSymbol {
        role: ParameterId,
    },
    Adapter {
        affordance: AffordanceId,
        error: AdapterError,
    },
    RefusalAfterWrite {
        affordance: AffordanceId,
        reason: Box<str>,
    },
    DeterministicRefusal {
        affordance: AffordanceId,
        reason: Box<str>,
    },
    HandlerFailed {
        affordance: AffordanceId,
        diagnostic: Box<str>,
    },
}

impl fmt::Display for PerformError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PerformError::Contract(error) => error.fmt(f),
            PerformError::UnknownAffordance(id) => write!(f, "unknown affordance {id}"),
            PerformError::ActorMismatch { caller, action } => {
                write!(f, "caller actor {caller:?} cannot perform as {action:?}")
            }
            PerformError::InputCount { expected, actual } => {
                write!(f, "action has {actual} inputs, expected {expected}")
            }
            PerformError::WrongInputSort {
                slot,
                expected,
                actual,
            } => write!(
                f,
                "input slot {slot} has sort {actual:?}, expected {expected:?}"
            ),
            PerformError::UnknownSymbol { slot } => write!(
                f,
                "symbol input at slot {slot} is not in its registered domain"
            ),
            PerformError::Evaluation(error) => error.fmt(f),
            PerformError::UnlistedOutcome(name) => {
                write!(f, "unlisted outcome {name:?} on an exhaustive table")
            }
            PerformError::UndeclaredResult(role) => write!(f, "undeclared result role {role}"),
            PerformError::MissingResult(role) => write!(f, "missing result for {role}"),
            PerformError::ResultCount { expected, actual } => {
                write!(f, "handler returned {actual} results, expected {expected}")
            }
            PerformError::WrongResultSort {
                role,
                expected,
                actual,
            } => write!(
                f,
                "result {role} has sort {actual:?}, expected {expected:?}"
            ),
            PerformError::UnallocatedResult { role, entity } => {
                write!(f, "result {role} names unallocated entity {entity:?}")
            }
            PerformError::UnknownResultSymbol { role } => {
                write!(f, "symbol result at {role} is not in its registered domain")
            }
            PerformError::Adapter { affordance, error } => {
                write!(
                    f,
                    "affordance {affordance} adapter contract failed: {error}"
                )
            }
            PerformError::RefusalAfterWrite { affordance, reason } => write!(
                f,
                "affordance {affordance} refused after writing to the world: {reason}"
            ),
            PerformError::DeterministicRefusal { affordance, reason } => write!(
                f,
                "deterministic affordance {affordance} refused after its guards passed: {reason}"
            ),
            PerformError::HandlerFailed {
                affordance,
                diagnostic,
            } => write!(f, "affordance {affordance} failed to commit: {diagnostic}"),
        }
    }
}

impl std::error::Error for PerformError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            PerformError::Contract(error) => Some(error),
            PerformError::Evaluation(error) => Some(error),
            PerformError::Adapter { error, .. } => Some(error),
            _ => None,
        }
    }
}

impl From<EvaluationError> for PerformError {
    fn from(value: EvaluationError) -> Self {
        Self::Evaluation(value)
    }
}

pub(crate) fn validate_results(
    schema: &AffordanceSchema,
    state: &StateRegistry,
    outcome: &ActionResults,
    frontier: u64,
) -> Result<(), PerformError> {
    let (guaranteed, additional) = schema
        .resolved_roles(outcome.outcome())
        .ok_or_else(|| PerformError::UnlistedOutcome(outcome.outcome().cloned()))?;
    let expected = guaranteed.len() + additional.len();
    if outcome.bindings().len() != expected {
        return Err(PerformError::ResultCount {
            expected,
            actual: outcome.bindings().len(),
        });
    }
    for role in guaranteed.iter().chain(additional) {
        let parameter = schema
            .parameter(role)
            .ok_or_else(|| PerformError::UndeclaredResult(role.clone()))?;
        let value = outcome
            .bindings()
            .get(role)
            .ok_or_else(|| PerformError::MissingResult(role.clone()))?;
        if value.sort() != *parameter.sort() {
            return Err(PerformError::WrongResultSort {
                role: role.clone(),
                expected: parameter.sort().clone(),
                actual: value.sort(),
            });
        }
        if let Value::Entity(entity) = value
            && entity.0 >= frontier
        {
            return Err(PerformError::UnallocatedResult {
                role: role.clone(),
                entity: *entity,
            });
        }
        if matches!(value, Value::Symbol(symbol) if !state.has_symbol(symbol)) {
            return Err(PerformError::UnknownResultSymbol { role: role.clone() });
        }
    }
    Ok(())
}

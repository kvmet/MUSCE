//! Named projections and derived readings at one observation.

use super::*;
use musce_core::NamedComponent;
use std::sync::{Arc, Mutex, OnceLock};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GaugeKind {
    Measure,
    Attribute,
}

pub type GaugeResult = Result<Option<GaugeRegionId>, EvaluationError>;
type Opaque = dyn Fn(&World, EntityId) -> GaugeResult + Send + Sync;
type Derived = dyn Fn(&mut GaugeInputs<'_>, EntityId) -> Result<Option<GaugeRegionId>, Abort<EvaluationError>>
    + Send
    + Sync;

enum Reader {
    Opaque(Box<Opaque>),
    Derived(Vec<Dependency>, Box<Derived>),
}

pub(super) struct GaugeEntry {
    pub(super) kind: GaugeKind,
    pub(super) values: HashMap<GaugeRegionId, usize>,
    pub(super) regions: Box<[GaugeRegionId]>,
    reader: Reader,
}

impl GaugeEntry {
    pub(super) fn is_opaque(&self) -> bool {
        matches!(self.reader, Reader::Opaque(_))
    }
}

/// The projection type identifies exactly which field the app promises to keep fixed.
pub trait FixedField: 'static {
    type Component: NamedComponent;
    type Value: Eq + Send + Sync + 'static;
    fn project(component: &Self::Component) -> Self::Value;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Dependency {
    Live,
    Component(ComponentId),
    Relation(RelationId),
    Gauge(GaugeId),
    Fixed(FixedDependency),
}

#[derive(Clone, Debug)]
pub struct FixedDependency {
    tag: &'static str,
    component: TypeId,
    field: TypeId,
    projector: retained::Projector,
}

impl PartialEq for FixedDependency {
    fn eq(&self, other: &Self) -> bool {
        self.field == other.field
    }
}
impl Eq for FixedDependency {}

impl Dependency {
    pub fn fixed<F: FixedField>() -> Self {
        Self::Fixed(FixedDependency {
            tag: F::Component::TAG,
            component: TypeId::of::<F::Component>(),
            field: TypeId::of::<F>(),
            projector: retained::Projector::for_field::<F>(),
        })
    }
}

pub struct GaugeInputs<'a> {
    state: &'a StateRegistry,
    reads: &'a dyn StateReads,
    world: &'a World,
    dependencies: &'a [Dependency],
    node: Option<&'a Node<'a>>,
    meter: &'a mut Meter,
    failure: Option<Abort<EvaluationError>>,
}

impl GaugeInputs<'_> {
    fn access<T>(
        &mut self,
        dependency: Dependency,
        read: impl FnOnce(&mut Self) -> Result<T, Abort<EvaluationError>>,
    ) -> Result<T, Abort<EvaluationError>> {
        if let Some(failure) = &self.failure {
            return Err(failure.clone());
        }
        let result = self.meter.charge().map_err(Abort::from).and_then(|()| {
            if !self.dependencies.contains(&dependency) {
                return Err(Abort::Error(EvaluationError::Reader(format!(
                    "undeclared gauge input {dependency:?}"
                ))));
            }
            read(self)
        });
        // The app may discard a failed read. The evaluator still owes the caller that failure.
        if let Err(failure) = &result {
            self.failure = Some(failure.clone());
        }
        result
    }

    pub fn live(&mut self) -> Result<Vec<EntityId>, Abort<EvaluationError>> {
        self.access(Dependency::Live, |ctx| {
            ctx.meter.charge_n(ctx.reads.live_scan_cost())?;
            let mut entities = ctx.reads.live();
            entities.sort_unstable();
            Ok(entities)
        })
    }

    pub fn present(
        &mut self,
        component: &ComponentId,
        entity: EntityId,
    ) -> Result<bool, Abort<EvaluationError>> {
        self.access(Dependency::Component(component.clone()), |ctx| {
            ctx.reads
                .component_present(ctx.state, component, entity)
                .map_err(Abort::Error)
        })
    }

    pub fn target(
        &mut self,
        relation: &RelationId,
        source: EntityId,
    ) -> Result<Option<EntityId>, Abort<EvaluationError>> {
        self.access(Dependency::Relation(relation.clone()), |ctx| {
            ctx.reads
                .relation_target(ctx.state, relation, source)
                .map_err(Abort::Error)
        })
    }

    pub fn fixed<F: FixedField>(
        &mut self,
        entity: EntityId,
    ) -> Result<Option<F::Value>, Abort<EvaluationError>> {
        self.access(Dependency::fixed::<F>(), |ctx| {
            let id = ComponentId::new(F::Component::TAG).expect("registered component");
            if !ctx
                .reads
                .component_present(ctx.state, &id, entity)
                .map_err(Abort::Error)?
            {
                return Ok(None);
            }
            project_fixed::<F>(ctx.world, ctx.node, entity, &id)
                .map(Some)
                .map_err(Abort::Error)
        })
    }

    pub fn gauge(
        &mut self,
        gauge: &GaugeId,
        entity: EntityId,
    ) -> Result<Option<GaugeRegionId>, Abort<EvaluationError>> {
        self.access(Dependency::Gauge(gauge.clone()), |ctx| {
            ctx.reads.gauge_metered(ctx.state, gauge, entity, ctx.meter)
        })
    }
}

pub(super) fn project_fixed<F: FixedField>(
    world: &World,
    node: Option<&Node<'_>>,
    entity: EntityId,
    id: &ComponentId,
) -> Result<F::Value, EvaluationError> {
    let missing = || EvaluationError::Reader(format!("missing fixed input {id} on {entity:?}"));
    if let Some(component) = node.and_then(|n| n.believed.get(&(entity, id.clone()))) {
        return Ok(F::project(component.downcast_ref().ok_or_else(missing)?));
    }
    if let Some(template) = node.and_then(|n| n.templates.get(&entity)) {
        return Ok(F::project(template.component(id).ok_or_else(missing)?));
    }
    let value = world.get::<F::Component>(entity).ok_or_else(missing)?;
    Ok(F::project(&value))
}

type Capture = Arc<OnceLock<GaugeResult>>;

pub(super) struct Projections<'w> {
    state: &'w StateRegistry,
    slots: Mutex<HashMap<(EntityId, GaugeId), Capture>>,
}

impl<'w> Node<'w> {
    /// Branches share the first read of each original slot, including absence and errors.
    pub fn observed(
        world: &'w World,
        state: &'w StateRegistry,
        meter: &mut Meter,
    ) -> Result<Self, Abort<EvaluationError>> {
        meter.charge()?;
        let mut node = Self::new(world);
        node.projections = Some(Arc::new(Projections {
            state,
            slots: Mutex::default(),
        }));
        Ok(node)
    }

    fn opaque_value(
        &self,
        state: &StateRegistry,
        gauge: &GaugeId,
        entity: EntityId,
        read: &Opaque,
    ) -> GaugeResult {
        let key = (entity, gauge.clone());
        if let Some(value) = self.gauge_edits.get(&key) {
            return Ok(value.clone());
        }
        if self.born.contains(&entity) {
            return Ok(self
                .templates
                .get(&entity)
                .and_then(|t| t.opaque.get(gauge))
                .cloned());
        }
        let projections = self
            .projections
            .as_ref()
            .filter(|p| std::ptr::eq(p.state, state))
            .ok_or_else(|| EvaluationError::GaugeAtModeledState(gauge.clone()))?;
        // Release the table lock before calling app code.
        let slot = projections
            .slots
            .lock()
            .expect("projection lock poisoned")
            .entry(key)
            .or_default()
            .clone();
        slot.get_or_init(|| read(self.world(), entity)).clone()
    }
}

impl StateRegistry {
    /// Values of a measure are declared in increasing order.
    pub fn register_gauge(
        &mut self,
        id: GaugeId,
        kind: GaugeKind,
        values: impl IntoIterator<Item = GaugeRegionId>,
        read: impl Fn(&World, EntityId) -> GaugeResult + Send + Sync + 'static,
    ) -> Result<(), StateRegistrationError> {
        self.insert_gauge(id, kind, values, Reader::Opaque(Box::new(read)))
    }

    /// Register dependencies first so every edge points to an earlier reader.
    pub fn register_derived(
        &mut self,
        id: GaugeId,
        kind: GaugeKind,
        values: impl IntoIterator<Item = GaugeRegionId>,
        dependencies: Vec<Dependency>,
        read: impl Fn(
            &mut GaugeInputs<'_>,
            EntityId,
        ) -> Result<Option<GaugeRegionId>, Abort<EvaluationError>>
        + Send
        + Sync
        + 'static,
    ) -> Result<(), StateRegistrationError> {
        for dependency in &dependencies {
            let valid = match dependency {
                Dependency::Live => true,
                Dependency::Component(c) => self.has_component(c),
                Dependency::Relation(r) => self.has_relation(r),
                Dependency::Gauge(g) => self.has_gauge(g),
                Dependency::Fixed(field) => self
                    .components
                    .get(&ComponentId::new(field.tag)?)
                    .is_some_and(|c| c.rust_type == field.component),
            };
            if !valid {
                return Err(StateRegistrationError::InvalidGauge {
                    gauge: id.as_str().into(),
                    reason: format!("unregistered input {dependency:?}"),
                });
            }
        }
        self.insert_gauge(
            id,
            kind,
            values,
            Reader::Derived(dependencies, Box::new(read)),
        )
    }

    fn insert_gauge(
        &mut self,
        id: GaugeId,
        kind: GaugeKind,
        values: impl IntoIterator<Item = GaugeRegionId>,
        reader: Reader,
    ) -> Result<(), StateRegistrationError> {
        super::validation::validate_gauge_name(&id)?;
        if self.has_gauge(&id) {
            return Err(StateRegistrationError::DuplicateGauge(id.as_str().into()));
        }
        let invalid = |reason: String| StateRegistrationError::InvalidGauge {
            gauge: id.as_str().into(),
            reason,
        };
        let mut table = HashMap::new();
        let regions: Box<[_]> = values.into_iter().collect();
        for (i, value) in regions.iter().enumerate() {
            if table.insert(value.clone(), i).is_some() {
                return Err(invalid(format!("duplicate value {value}")));
            }
        }
        if table.is_empty() {
            return Err(invalid("a gauge requires at least one value".into()));
        }
        if let Reader::Derived(dependencies, _) = &reader {
            for dependency in dependencies {
                if let Dependency::Fixed(field) = dependency {
                    let key = ComponentId::new(field.tag)?;
                    self.components
                        .get_mut(&key)
                        .expect("validated dependency")
                        .fields
                        .insert(field.field, field.projector);
                }
            }
        }
        self.gauges.insert(
            id,
            GaugeEntry {
                kind,
                values: table,
                regions,
                reader,
            },
        );
        Ok(())
    }

    pub fn has_gauge(&self, id: &GaugeId) -> bool {
        self.gauges.contains_key(id)
    }

    pub fn read_gauge(&self, gauge: &GaugeId, world: &World, entity: EntityId) -> GaugeResult {
        world.gauge(self, gauge, entity)
    }

    pub(crate) fn gauge_size(&self, gauge: &GaugeId) -> Result<usize, EvaluationError> {
        self.gauges
            .get(gauge)
            .map(|entry| entry.values.len())
            .ok_or_else(|| EvaluationError::UnknownGauge(gauge.clone()))
    }

    pub(crate) fn read_rank(
        &self,
        gauge: &GaugeId,
        world: &World,
        entity: EntityId,
    ) -> Result<Option<usize>, EvaluationError> {
        self.require_measure(gauge)?;
        self.read_gauge(gauge, world, entity)?
            .map(|r| self.value_index(gauge, &r))
            .transpose()
    }

    pub(super) fn project(
        &self,
        gauge: &GaugeId,
        entity: EntityId,
        reads: &dyn StateReads,
        world: &World,
        node: Option<&Node<'_>>,
        meter: &mut Meter,
    ) -> Result<Option<GaugeRegionId>, Abort<EvaluationError>> {
        meter.charge()?;
        let entry = self
            .gauges
            .get(gauge)
            .ok_or_else(|| Abort::Error(EvaluationError::UnknownGauge(gauge.clone())))?;
        if !reads.contains(entity) {
            return Ok(None);
        }
        let value = match &entry.reader {
            Reader::Opaque(read) => match node {
                Some(node) => node
                    .opaque_value(self, gauge, entity, read)
                    .map_err(Abort::Error)?,
                None => read(world, entity).map_err(Abort::Error)?,
            },
            Reader::Derived(dependencies, read) => {
                let mut inputs = GaugeInputs {
                    state: self,
                    reads,
                    world,
                    dependencies,
                    node,
                    meter,
                    failure: None,
                };
                let result = read(&mut inputs, entity);
                if let Some(failure) = inputs.failure {
                    return Err(failure);
                }
                match result {
                    Err(Abort::Exhausted) => {
                        return Err(Abort::Error(EvaluationError::Reader(format!(
                            "{gauge:?} reported exhaustion without a failed charge"
                        ))));
                    }
                    other => other?,
                }
            }
        };
        if let Some(v) = &value {
            self.value_index(gauge, v).map_err(Abort::Error)?;
        }
        Ok(value)
    }
}

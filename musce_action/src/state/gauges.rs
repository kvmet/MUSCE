//! Named projections and derived readings at one observation.

use super::*;
use musce_core::NamedComponent;
use std::sync::Arc;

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
    type Value: Eq;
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FixedDependency {
    tag: &'static str,
    component: TypeId,
    field: TypeId,
}

impl Dependency {
    pub fn fixed<F: FixedField>() -> Self {
        Self::Fixed(FixedDependency {
            tag: F::Component::TAG,
            component: TypeId::of::<F::Component>(),
            field: TypeId::of::<F>(),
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
            let missing = || {
                Abort::Error(EvaluationError::Reader(format!(
                    "missing fixed input {id} on {entity:?}"
                )))
            };
            if let Some(template) = ctx.node.and_then(|n| n.templates.get(&entity)) {
                let value = template
                    .component::<F::Component>(&id)
                    .ok_or_else(missing)?;
                return Ok(Some(F::project(value)));
            }
            let value = ctx.world.get::<F::Component>(entity).ok_or_else(missing)?;
            Ok(Some(F::project(&value)))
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

pub(super) type Projections = HashMap<GaugeId, HashMap<EntityId, Option<GaugeRegionId>>>;

impl<'w> Node<'w> {
    /// Capture opaque readings before any hypothetical edits.
    pub fn observed(
        world: &'w World,
        state: &StateRegistry,
        meter: &mut Meter,
    ) -> Result<Self, Abort<EvaluationError>> {
        let mut node = Self::new(world);
        let mut projections = HashMap::new();
        meter.charge_n(state.gauges.len() as u64)?;
        meter.charge_n(world.live_scan_cost())?;
        let mut live = world.live();
        live.sort_unstable();
        let mut gauges: Vec<_> = state.gauges.iter().collect();
        gauges.sort_by_key(|(id, _)| id.as_str());
        for (id, entry) in gauges {
            if let Reader::Opaque(_) = entry.reader {
                let mut values = HashMap::new();
                for &entity in &live {
                    values.insert(entity, world.gauge_metered(state, id, entity, meter)?);
                }
                projections.insert(id.clone(), values);
            }
        }
        node.projections = Arc::new(projections);
        Ok(node)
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
        for (i, value) in values.into_iter().enumerate() {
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
                        .has_fixed_fields = true;
                }
            }
        }
        self.gauges.insert(
            id,
            GaugeEntry {
                kind,
                values: table,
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
                Some(node) if node.born.contains(&entity) => node
                    .templates
                    .get(&entity)
                    .and_then(|t| t.opaque.get(gauge))
                    .cloned(),
                Some(node) => node
                    .projections
                    .get(gauge)
                    .and_then(|values| values.get(&entity))
                    .cloned()
                    .ok_or_else(|| {
                        Abort::Error(EvaluationError::GaugeAtModeledState(gauge.clone()))
                    })?,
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

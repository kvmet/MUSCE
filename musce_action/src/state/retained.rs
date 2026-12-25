//! X1 observations owned by a route. Every delta is relative to the same world read.

use super::*;
use musce_core::Id;
use std::any::Any;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

#[cfg(test)]
mod tests;

trait Projection: Any + Send + Sync {
    fn equals(&self, other: &dyn Any) -> bool;
}

impl<T: Eq + Send + Sync + 'static> Projection for T {
    fn equals(&self, other: &dyn Any) -> bool {
        other.downcast_ref() == Some(self)
    }
}

#[derive(Clone)]
struct Field(Arc<dyn Projection>);

impl fmt::Debug for Field {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.as_ref().type_id().fmt(f)
    }
}

impl PartialEq for Field {
    fn eq(&self, other: &Self) -> bool {
        self.0.equals(other.0.as_ref())
    }
}
impl Eq for Field {}

#[derive(Clone, Debug, Default)]
pub(crate) struct FixedInputs(BTreeMap<(EntityId, TypeId, &'static str), Field>);

#[derive(Clone, Copy, Debug)]
pub(super) struct Projector {
    scan: fn(&World, &mut FixedInputs),
    read: fn(&Node<'_>, EntityId, &ComponentId) -> Result<Field, EvaluationError>,
}

impl Projector {
    pub(super) fn for_field<F: FixedField>() -> Self {
        Self {
            scan: |world, out| {
                for (id, component) in world.query::<(&Id, &F::Component)>().iter() {
                    out.0.insert(
                        (id.0, TypeId::of::<F>(), type_name::<F>()),
                        Field(Arc::new(F::project(component))),
                    );
                }
            },
            read: |node, entity, id| {
                let value = gauges::project_fixed::<F>(node.world(), Some(node), entity, id)?;
                Ok(Field(Arc::new(value)))
            },
        }
    }
}

impl FixedInputs {
    pub(crate) fn capture(state: &StateRegistry, world: &World) -> Self {
        let mut values = Self::default();
        for entry in state.components.values() {
            for field in entry.fields.values() {
                (field.scan)(world, &mut values);
            }
        }
        values
    }

    pub(crate) fn changed(
        &self,
        state: &StateRegistry,
        world: &World,
        start: EntityId,
    ) -> Option<(EntityId, &'static str)> {
        let after = Self::capture(state, world);
        self.0
            .keys()
            .chain(after.0.keys())
            .copied()
            .find(|key| {
                key.0 < start && world.contains(key.0) && self.0.get(key) != after.0.get(key)
            })
            .map(|(id, _, name)| (id, name))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Key {
    Live,
    Relation(RelationId),
    Component(ComponentId),
    Fixed(TypeId),
    Opaque(GaugeId),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Value {
    Absent,
    Present,
    Target(EntityId),
    Fixed(Field),
    Region(GaugeRegionId),
}

type Slots = BTreeMap<(EntityId, Key), Value>;
type Charged<T> = Result<T, Abort<EvaluationError>>;

#[derive(Clone, Debug)]
pub struct Observation {
    frontier: u64,
    base: Arc<Slots>,
    edits: Slots,
    dead: BTreeSet<EntityId>,
}

impl Observation {
    pub fn live(state: &StateRegistry, world: &World, meter: &mut Meter) -> Charged<Self> {
        meter.charge()?;
        let base = Retention::baseline(state, &Node::new(world), world, meter)?;
        Ok(Self {
            frontier: world.next_id(),
            base: Arc::new(base),
            edits: Slots::new(),
            dead: BTreeSet::new(),
        })
    }

    pub fn frontier(&self) -> u64 {
        self.frontier
    }

    fn value(&self, key: &(EntityId, Key)) -> &Value {
        if self.dead.contains(&key.0) {
            return &Value::Absent;
        }
        self.edits
            .get(key)
            .or_else(|| self.base.get(key))
            .unwrap_or(&Value::Absent)
    }

    fn keys(&self) -> impl Iterator<Item = &(EntityId, Key)> {
        self.base.keys().chain(self.edits.keys())
    }
}

impl PartialEq for Observation {
    fn eq(&self, other: &Self) -> bool {
        // Outside both sets of keys every slot is absent.
        self.frontier == other.frontier
            && self
                .keys()
                .chain(other.keys())
                .all(|key| self.value(key) == other.value(key))
    }
}
impl Eq for Observation {}

/// A single query owns this cache until its last publication.
pub struct Retention<'a> {
    state: &'a StateRegistry,
    root: &'a Node<'a>,
    base: Option<Arc<Slots>>,
}

impl<'a> Retention<'a> {
    pub fn new(state: &'a StateRegistry, root: &'a Node<'a>) -> Self {
        Self {
            state,
            root,
            base: None,
        }
    }

    fn baseline(
        state: &StateRegistry,
        source: &Node<'_>,
        reads: &dyn StateReads,
        meter: &mut Meter,
    ) -> Charged<Slots> {
        let world = source.world();
        let mut slots = Slots::new();
        meter.charge_n(world.live_scan_cost())?;
        let mut live = world.live();
        live.sort_unstable();
        for &entity in &live {
            slots.insert((entity, Key::Live), Value::Present);
        }
        for kind in world.relation_kinds() {
            meter.charge()?;
            let id = RelationId::new(kind.tag)
                .map_err(|e| Abort::Error(EvaluationError::InvalidRelationTag(e)))?;
            for &entity in &live {
                meter.charge()?;
                if let Some(target) = world
                    .target_by_tag(entity, kind.tag)
                    .map_err(|_| Abort::Error(EvaluationError::UnknownRelation(id.clone())))?
                {
                    slots.insert((entity, Key::Relation(id.clone())), Value::Target(target));
                }
            }
        }
        meter.charge_n(state.components.len() as u64)?;
        for id in state.component_ids() {
            let entry = &state.components[id];
            if entry.kind != ComponentKind::Stored {
                continue;
            }
            for &entity in &live {
                meter.charge()?;
                if (entry.read)(world, entity) {
                    slots.insert((entity, Key::Component(id.clone())), Value::Present);
                    fields(state, source, entity, id, true, &mut slots, meter)?;
                }
            }
        }
        meter.charge_n(state.gauges.len() as u64)?;
        let mut opaque: Vec<_> = state
            .gauges
            .iter()
            .filter(|(_, g)| g.is_opaque())
            .map(|(id, _)| id)
            .collect();
        opaque.sort();
        for gauge in opaque {
            for &entity in &live {
                if let Some(value) = reads.gauge_metered(state, gauge, entity, meter)? {
                    slots.insert((entity, Key::Opaque(gauge.clone())), Value::Region(value));
                }
            }
        }
        Ok(slots)
    }

    /// Capture a descendant of the query root before releasing the world borrow.
    pub fn capture(&mut self, node: &Node<'_>, meter: &mut Meter) -> Charged<Observation> {
        meter.charge()?;
        if !std::ptr::eq(self.root.world(), node.world()) {
            return Err(Abort::Error(EvaluationError::Reader(
                "prediction from another world".into(),
            )));
        }
        if self.base.is_none() {
            let mut source = Node::new(self.root.world());
            source.projections = self.root.projections.clone();
            self.base = Some(Arc::new(Self::baseline(
                self.state, &source, &source, meter,
            )?));
        }
        let mut edits = Slots::new();
        for &entity in &node.born {
            meter.charge()?;
            edits.insert((entity, Key::Live), Value::Present);
            if let Some(template) = node.templates.get(&entity) {
                for (id, value) in &template.opaque {
                    meter.charge()?;
                    edits.insert(
                        (entity, Key::Opaque(id.clone())),
                        Value::Region(value.clone()),
                    );
                }
            }
        }
        for ((entity, id), target) in &node.relations {
            meter.charge()?;
            edits.insert(
                (*entity, Key::Relation(id.clone())),
                target.map_or(Value::Absent, Value::Target),
            );
        }
        for ((entity, id), &present) in &node.components {
            meter.charge()?;
            if !node.contains(*entity)
                || !self
                    .state
                    .components
                    .get(id)
                    .is_some_and(|e| e.kind == ComponentKind::Stored)
            {
                continue;
            }
            edits.insert(
                (*entity, Key::Component(id.clone())),
                if present {
                    Value::Present
                } else {
                    Value::Absent
                },
            );
            fields(self.state, node, *entity, id, present, &mut edits, meter)?;
        }
        for ((entity, id), value) in &node.gauge_edits {
            meter.charge()?;
            edits.insert(
                (*entity, Key::Opaque(id.clone())),
                value.clone().map_or(Value::Absent, Value::Region),
            );
        }
        meter.charge_n(node.died.len() as u64)?;
        Ok(Observation {
            frontier: node.frontier(),
            base: self.base.as_ref().unwrap().clone(),
            edits,
            dead: node.died.iter().copied().collect(),
        })
    }
}

fn fields(
    state: &StateRegistry,
    node: &Node<'_>,
    entity: EntityId,
    id: &ComponentId,
    present: bool,
    slots: &mut Slots,
    meter: &mut Meter,
) -> Charged<()> {
    for (&key, field) in &state.components[id].fields {
        meter.charge()?;
        let value = if present {
            Value::Fixed((field.read)(node, entity, id).map_err(Abort::Error)?)
        } else {
            Value::Absent
        };
        slots.insert((entity, Key::Fixed(key)), value);
    }
    Ok(())
}

//! Layer 0 observations and the support check (D5.3): whether a committed
//! world is a modeled successor of the state the step started from.

use std::collections::{BTreeMap, BTreeSet};

use musce_core::{Change, EntityId, Mark, World};

use super::reads::{Node, StateReads};
use super::{ComponentKind, EvaluationError, StateRegistry};
use crate::schema::{ComponentId, RelationId};

#[cfg(test)]
mod tests;

/// One primitive read over the registered vocabulary. Locus and the identity
/// and relation-link components are functions of these reads.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Slot {
    Live(EntityId),
    Relation(EntityId, RelationId),
    Component(EntityId, ComponentId),
}

/// A slot's value: liveness and component presence are `Present`, a relation
/// target is `Target`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reading {
    Present(bool),
    Target(Option<EntityId>),
}

impl Slot {
    /// The entity whose state the slot reads.
    pub fn entity(&self) -> EntityId {
        match self {
            Slot::Live(entity) | Slot::Relation(entity, _) | Slot::Component(entity, _) => *entity,
        }
    }

    /// What the slot reads when its entity is not live.
    fn absent(&self) -> Reading {
        match self {
            Slot::Live(_) | Slot::Component(..) => Reading::Present(false),
            Slot::Relation(..) => Reading::Target(None),
        }
    }
}

/// Where a commit check starts: the world's journal position before the
/// commit. It holds no world borrow, and it is valid until the journal is next
/// cleared, once per tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Baseline(Mark);

/// Every primitive read of a state, and its frontier. A slot with no entry
/// reads as absent or as no target. The full-scan form of the support check,
/// kept as the reference the journal is tested against.
#[cfg(test)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Observation {
    frontier: u64,
    live: BTreeSet<EntityId>,
    targets: BTreeMap<(EntityId, RelationId), EntityId>,
    present: BTreeSet<(EntityId, ComponentId)>,
}

#[cfg(test)]
impl Observation {
    /// This observation with `expected`'s slots and frontier written over it.
    fn with(&self, expected: &Expected) -> Self {
        let mut out = self.clone();
        out.frontier = expected.frontier;
        for (slot, reading) in &expected.slots {
            match (slot, *reading) {
                (Slot::Live(entity), Reading::Present(true)) => {
                    out.live.insert(*entity);
                }
                (Slot::Live(entity), Reading::Present(false)) => {
                    out.live.remove(entity);
                    out.targets.retain(|(source, _), _| source != entity);
                    out.present.retain(|(holder, _)| holder != entity);
                }
                (Slot::Relation(source, relation), Reading::Target(target)) => {
                    let key = (*source, relation.clone());
                    match target {
                        Some(target) => out.targets.insert(key, target),
                        None => out.targets.remove(&key),
                    };
                }
                (Slot::Component(holder, component), Reading::Present(present)) => {
                    let key = (*holder, component.clone());
                    if present {
                        out.present.insert(key);
                    } else {
                        out.present.remove(&key);
                    }
                }
                (slot, reading) => unreachable!("{slot:?} cannot read as {reading:?}"),
            }
        }
        out
    }
}

/// The slots a successor writes, each read through the successor, and its
/// frontier. It holds no world borrow, so it outlives the commit it checks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Expected {
    frontier: u64,
    slots: BTreeMap<Slot, Reading>,
}

impl Node<'_> {
    /// Every registered slot this node's overlay writes, with the value the
    /// node reads there.
    pub fn expected(&self, state: &StateRegistry) -> Result<Expected, EvaluationError> {
        let mut slots = BTreeMap::new();
        for &entity in self.born.iter().chain(&self.died) {
            slots.insert(Slot::Live(entity), Reading::Present(self.contains(entity)));
        }
        for (source, relation) in self.relations.keys() {
            let target = self
                .target_by_tag(relation, *source)
                .map_err(|_| EvaluationError::UnknownRelation(relation.clone()))?;
            slots.insert(
                Slot::Relation(*source, relation.clone()),
                Reading::Target(target),
            );
        }
        for (holder, component) in self.components.keys() {
            if state.has_component(component)
                && state.component_kind(component)? == ComponentKind::Stored
            {
                let present = self.component_present(state, component, *holder)?;
                slots.insert(
                    Slot::Component(*holder, component.clone()),
                    Reading::Present(present),
                );
            }
        }
        Ok(Expected {
            frontier: self.frontier,
            slots,
        })
    }
}

impl StateRegistry {
    /// The baseline of a commit that starts at `world`.
    pub fn baseline(&self, world: &World) -> Baseline {
        Baseline(world.journal_mark())
    }

    /// The first of `candidates` that `world` agrees with on every primitive
    /// read and the frontier, each candidate written over the state at
    /// `baseline` (D5.3 conditions 2 and 3). Reads only the slots the journal
    /// touched since `baseline`, the slots a candidate writes, and the slots of
    /// each entity born since; every other slot is unchanged.
    pub fn supporting(
        &self,
        baseline: &Baseline,
        candidates: &[&Expected],
        world: &World,
    ) -> Result<Option<usize>, EvaluationError> {
        let mut before = BTreeMap::new();
        let mut born = BTreeSet::new();
        for change in world.changes_since(baseline.0) {
            let (slot, reading) = match *change {
                Change::Born(entity) => {
                    born.insert(entity);
                    (Slot::Live(entity), Reading::Present(false))
                }
                Change::Died(entity) => (Slot::Live(entity), Reading::Present(true)),
                Change::Component { entity, tag, was } => match ComponentId::new(tag) {
                    Ok(id)
                        if self.has_component(&id)
                            && self.component_kind(&id)? == ComponentKind::Stored =>
                    {
                        (Slot::Component(entity, id), Reading::Present(was))
                    }
                    _ => continue,
                },
                // Any native relation can affect a later cascade.
                Change::Relation { source, tag, was } => {
                    let id = RelationId::new(tag).map_err(EvaluationError::InvalidRelationTag)?;
                    (Slot::Relation(source, id), Reading::Target(was))
                }
            };
            // A slot of an entity born in the span read absent before it.
            if !matches!(change, Change::Born(_)) && born.contains(&slot.entity()) {
                continue;
            }
            before.entry(slot).or_insert(reading);
        }
        let mut touched: BTreeSet<Slot> = before.keys().cloned().collect();
        for &entity in &born {
            for kind in world.relation_kinds() {
                let id = RelationId::new(kind.tag).map_err(EvaluationError::InvalidRelationTag)?;
                touched.insert(Slot::Relation(entity, id));
            }
            for component in self.component_ids() {
                if self.component_kind(component)? == ComponentKind::Stored {
                    touched.insert(Slot::Component(entity, component.clone()));
                }
            }
        }
        let mut now = BTreeMap::new();
        for (index, expected) in candidates.iter().enumerate() {
            if expected.frontier != world.next_id() {
                continue;
            }
            let mut agrees = true;
            for slot in touched.iter().chain(expected.slots.keys()) {
                let after = match now.get(slot) {
                    Some(&reading) => reading,
                    None => {
                        let reading = self.reading(slot, world)?;
                        now.insert(slot.clone(), reading);
                        reading
                    }
                };
                let killed = expected.slots.get(&Slot::Live(slot.entity()))
                    == Some(&Reading::Present(false));
                let wanted = match expected.slots.get(slot) {
                    Some(&reading) => reading,
                    None if killed => slot.absent(),
                    None => match before.get(slot) {
                        Some(&reading) => reading,
                        None if born.contains(&slot.entity()) => slot.absent(),
                        None => after,
                    },
                };
                if after != wanted {
                    agrees = false;
                    break;
                }
            }
            if agrees {
                return Ok(Some(index));
            }
        }
        Ok(None)
    }

    /// `slot`'s value in `world`.
    fn reading(&self, slot: &Slot, world: &World) -> Result<Reading, EvaluationError> {
        let entity = slot.entity();
        if !world.contains(entity) {
            return Ok(slot.absent());
        }
        Ok(match slot {
            Slot::Live(_) => Reading::Present(true),
            Slot::Relation(_, relation) => Reading::Target(
                world
                    .target_by_tag(entity, relation.as_str())
                    .map_err(|_| EvaluationError::UnknownRelation(relation.clone()))?,
            ),
            Slot::Component(_, component) => {
                Reading::Present(self.read_component(component, world, entity)?)
            }
        })
    }

    /// Every primitive read of `world` over the registered vocabulary.
    #[cfg(test)]
    pub(crate) fn observe(&self, world: &World) -> Result<Observation, EvaluationError> {
        let live: BTreeSet<EntityId> = StateReads::live(world).into_iter().collect();
        let mut targets = BTreeMap::new();
        for kind in world.relation_kinds() {
            let relation =
                RelationId::new(kind.tag).map_err(EvaluationError::InvalidRelationTag)?;
            for &source in &live {
                if let Some(target) = world
                    .target_by_tag(source, kind.tag)
                    .map_err(|_| EvaluationError::UnknownRelation(relation.clone()))?
                {
                    targets.insert((source, relation.clone()), target);
                }
            }
        }
        let mut present = BTreeSet::new();
        for component in self.component_ids() {
            if self.component_kind(component)? != ComponentKind::Stored {
                continue;
            }
            for &holder in &live {
                if self.read_component(component, world, holder)? {
                    present.insert((holder, component.clone()));
                }
            }
        }
        Ok(Observation {
            frontier: world.next_id(),
            live,
            targets,
            present,
        })
    }

    /// [`StateRegistry::supporting`] by scanning the whole world: the first of
    /// `candidates` whose writes over `before`, the observation of the state
    /// before the commit, equal the observation of `world`.
    #[cfg(test)]
    pub(crate) fn supporting_by_scan(
        &self,
        before: &Observation,
        candidates: &[&Expected],
        world: &World,
    ) -> Result<Option<usize>, EvaluationError> {
        let after = self.observe(world)?;
        Ok(candidates
            .iter()
            .position(|expected| before.with(expected) == after))
    }
}

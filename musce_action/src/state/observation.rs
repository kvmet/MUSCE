//! Layer 0 observations and the support check (D5.3): whether a committed
//! world is a modeled successor of the state the step started from.

use std::collections::{BTreeMap, BTreeSet};

use musce_core::{EntityId, World};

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

/// Every primitive read of a state, and its frontier. A slot with no entry
/// reads as absent or as no target.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Observation {
    frontier: u64,
    live: BTreeSet<EntityId>,
    targets: BTreeMap<(EntityId, RelationId), EntityId>,
    present: BTreeSet<(EntityId, ComponentId)>,
}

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
            if state.has_relation(relation) {
                let target = self.relation_target(state, relation, *source)?;
                slots.insert(
                    Slot::Relation(*source, relation.clone()),
                    Reading::Target(target),
                );
            }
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
    /// Every primitive read of `world` over the registered vocabulary.
    pub fn observe(&self, world: &World) -> Result<Observation, EvaluationError> {
        let live: BTreeSet<EntityId> = StateReads::live(world).into_iter().collect();
        let mut targets = BTreeMap::new();
        for relation in self.relation_ids() {
            for &source in &live {
                if let Some(target) = self.read_relation(relation, world, source)? {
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

    /// The first of `candidates` that `world` agrees with on every primitive
    /// read and the frontier, each candidate written over `baseline`, the
    /// observation of the state before the commit (D5.3 conditions 2 and 3).
    pub fn supporting(
        &self,
        baseline: &Observation,
        candidates: &[&Expected],
        world: &World,
    ) -> Result<Option<usize>, EvaluationError> {
        let after = self.observe(world)?;
        Ok(candidates
            .iter()
            .position(|expected| baseline.with(expected) == after))
    }
}

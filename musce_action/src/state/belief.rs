//! Belief over a node: a remembered slot replaces the live one, and the node
//! stays coherent (C-D1.3), so planning may start from it.

use std::any::Any;
use std::collections::HashSet;
use std::sync::Arc;

use musce_core::{Controls, EntityId, Focus, NamedComponent, Relation};

use super::{ComponentKind, EvaluationError, Node, Reading, Slot, StateReads, StateRegistry};
use crate::meter::{Abort, Meter};
use crate::schema::{ComponentId, RelationId};

#[derive(Clone, Debug)]
pub enum Belief {
    Slot(Slot, Reading),
    #[non_exhaustive]
    Component {
        entity: EntityId,
        tag: &'static str,
        value: Arc<dyn Any + Send + Sync>,
    },
}

impl Belief {
    pub fn component<C: NamedComponent>(entity: EntityId, component: C) -> Self {
        Self::Component {
            entity,
            tag: C::TAG,
            value: Arc::new(component),
        }
    }

    pub fn entity(&self) -> EntityId {
        match self {
            Self::Slot(slot, _) => slot.entity(),
            Self::Component { entity, .. } => *entity,
        }
    }

    pub fn apply(
        &self,
        node: &mut Node<'_>,
        state: &StateRegistry,
        meter: &mut Meter,
    ) -> Result<(), Abort<BeliefError>> {
        match self {
            Self::Slot(slot, reading) => node.believe(state, slot.clone(), *reading, meter),
            Self::Component { entity, tag, value } => {
                meter.charge()?;
                let invalid = || Abort::Error(BeliefError::InvalidComponent(tag));
                let id = ComponentId::new(*tag).map_err(|_| invalid())?;
                let Some(entry) = state.components.get(&id) else {
                    return Err(Abort::Error(BeliefError::Evaluation(
                        EvaluationError::UnknownComponent(id),
                    )));
                };
                if !matches!(entry.kind, ComponentKind::Stored)
                    || entry.rust_type != value.as_ref().type_id()
                {
                    return Err(invalid());
                }
                node.live_or_stale(*entity)?;
                node.set_component(*entity, id.clone(), true);
                node.believed.insert((*entity, id), value.clone());
                Ok(())
            }
        }
    }
}

/// Why a node refused a belief.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BeliefError {
    /// The slot's entity, or the target the reading names, is not live at the
    /// node.
    NotLive(EntityId),
    /// The target closes a cycle in a relation the world declares acyclic.
    Cycle,
    /// No belief may set this slot to this reading: liveness, the identity
    /// component, a relation's link component, Controls, Focus, or a reading
    /// of the other kind.
    Unbelievable(Slot, Reading),
    InvalidComponent(&'static str),
    MissingValue(EntityId, ComponentId),
    /// The slot names a relation or component the registry does not hold.
    Evaluation(EvaluationError),
}

impl BeliefError {
    /// Whether the belief is out of date with the node, as a memory may be,
    /// rather than malformed.
    pub fn stale(&self) -> bool {
        matches!(self, BeliefError::NotLive(_) | BeliefError::Cycle)
    }
}

impl Node<'_> {
    pub fn believe_component<C: NamedComponent>(
        &mut self,
        state: &StateRegistry,
        entity: EntityId,
        component: C,
        meter: &mut Meter,
    ) -> Result<(), Abort<BeliefError>> {
        Belief::component(entity, component).apply(self, state, meter)
    }

    /// Set `slot` to `reading`, keeping the node coherent. A relation slot
    /// takes a target and a stored component a presence. Charges one unit,
    /// and one per entity the cycle check traverses.
    pub fn believe(
        &mut self,
        state: &StateRegistry,
        slot: Slot,
        reading: Reading,
        meter: &mut Meter,
    ) -> Result<(), Abort<BeliefError>> {
        meter.charge()?;
        match (&slot, reading) {
            (Slot::Relation(source, relation), Reading::Target(target)) => {
                let (source, relation) = (*source, relation.clone());
                self.relation_target(state, &relation, source)
                    .map_err(|error| Abort::Error(BeliefError::Evaluation(error)))?;
                let embodiment = [Controls::TARGET_TAG, Focus::TARGET_TAG];
                if embodiment.contains(&relation.as_str()) {
                    return Err(Abort::Error(BeliefError::Unbelievable(slot, reading)));
                }
                self.live_or_stale(source)?;
                if let Some(target) = target {
                    self.live_or_stale(target)?;
                    if self.acyclic(&relation)?
                        && self.cycles(state, &relation, source, target, meter)?
                    {
                        return Err(Abort::Error(BeliefError::Cycle));
                    }
                }
                self.set_relation(source, relation, target);
            }
            (Slot::Component(entity, component), Reading::Present(present)) => {
                let kind = state
                    .component_kind(component)
                    .map_err(|error| Abort::Error(BeliefError::Evaluation(error)))?;
                if !matches!(kind, ComponentKind::Stored) {
                    return Err(Abort::Error(BeliefError::Unbelievable(slot, reading)));
                }
                self.live_or_stale(*entity)?;
                if present
                    && !state.components[component].fields.is_empty()
                    && !self
                        .component_present(state, component, *entity)
                        .map_err(|e| Abort::Error(BeliefError::Evaluation(e)))?
                {
                    return Err(Abort::Error(BeliefError::MissingValue(
                        *entity,
                        component.clone(),
                    )));
                }
                if !present {
                    self.believed.remove(&(*entity, component.clone()));
                }
                self.set_component(*entity, component.clone(), present);
            }
            _ => return Err(Abort::Error(BeliefError::Unbelievable(slot, reading))),
        }
        Ok(())
    }

    fn live_or_stale(&self, entity: EntityId) -> Result<(), Abort<BeliefError>> {
        if self.contains(entity) {
            Ok(())
        } else {
            Err(Abort::Error(BeliefError::NotLive(entity)))
        }
    }

    fn acyclic(&self, relation: &RelationId) -> Result<bool, Abort<BeliefError>> {
        self.world()
            .relation_kinds()
            .iter()
            .find(|kind| kind.tag == relation.as_str())
            .map(|kind| kind.acyclic)
            .ok_or_else(|| {
                Abort::Error(BeliefError::Evaluation(EvaluationError::UnknownRelation(
                    relation.clone(),
                )))
            })
    }

    /// Whether the edge `source -> target` closes a cycle: the traversal up from
    /// `target` returns to `source` or repeats an entity.
    fn cycles(
        &self,
        state: &StateRegistry,
        relation: &RelationId,
        source: EntityId,
        target: EntityId,
        meter: &mut Meter,
    ) -> Result<bool, Abort<BeliefError>> {
        let mut seen = HashSet::new();
        let mut current = Some(target);
        while let Some(entity) = current {
            meter.charge()?;
            if entity == source || !seen.insert(entity) {
                return Ok(true);
            }
            current = self
                .relation_target(state, relation, entity)
                .map_err(|error| Abort::Error(BeliefError::Evaluation(error)))?;
        }
        Ok(false)
    }
}

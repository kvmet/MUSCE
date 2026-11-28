//! Successor construction (C-D2.4 to C-D2.9) for relation, component, and
//! locus effects. The node is coherent (C-D1.3), so every check starts from a changed
//! slot instead of scanning the whole graph: a new cycle must pass through a
//! changed edge, and a Focus edge can break only if it changed or a Controls
//! edge on its path changed.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use musce_core::{Containment, Controls, EntityId, Focus, Relation, RelationError};

use super::{ComponentKind, EvaluationError, Node, StateReads, StateRegistry};
use crate::meter::{Abort, Meter};
use crate::schema::{
    ActionOutcome, AffordanceSchema, ComponentId, Effect, GroundAction, RelationId, Term,
};

#[cfg(test)]
mod tests;

/// Why successor construction stopped without an answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SuccessorError {
    /// An effect term did not resolve to an entity.
    Evaluation(EvaluationError),
    /// The world registers no relation under this tag.
    UnknownRelationKind(RelationId),
    /// The construction does not model this effect.
    UnmodeledEffect(Effect),
}

impl From<RelationError> for SuccessorError {
    fn from(error: RelationError) -> Self {
        match error {
            RelationError::UnknownKind(tag) => SuccessorError::UnknownRelationKind(
                RelationId::new(tag).expect("a registered relation tag is a valid id"),
            ),
            other => unreachable!("a relation read fails only on an unknown kind: {other:?}"),
        }
    }
}

/// The constraints all effects place on one relation slot.
#[derive(Default)]
struct RelationClauses {
    targets: BTreeSet<EntityId>,
    unset: bool,
    present: bool,
}

/// A relation slot's final value: fixed by the effects, or any live target.
#[derive(Clone, Copy)]
enum Slot {
    Fixed(Option<EntityId>),
    Choose,
}

/// The effects of one action, normalized by resolved slot (C-D2.4).
#[derive(Default)]
struct Patch {
    relations: BTreeMap<(EntityId, RelationId), RelationClauses>,
    components: BTreeMap<(EntityId, ComponentId), BTreeSet<bool>>,
    must_live: Vec<EntityId>,
    loci: Vec<(EntityId, Option<EntityId>)>,
}

type Charged<T> = Result<T, Abort<SuccessorError>>;

impl StateRegistry {
    /// Every successor of `node` under one grounded action: one per choice of
    /// target for each relation slot the effects require set but do not pin.
    /// An empty list means the effects cannot hold together.
    pub fn successors<'w>(
        &self,
        node: &Node<'w>,
        schema: &AffordanceSchema,
        action: &GroundAction,
        outcome: Option<&ActionOutcome>,
        meter: &mut Meter,
    ) -> Charged<Vec<Node<'w>>> {
        let patch = self.normalize(schema, action, outcome, meter)?;
        let Some(slots) = resolve_slots(node, &patch) else {
            return Ok(Vec::new());
        };
        let components: Vec<_> = match resolve_components(node, &patch) {
            Some(components) => components,
            None => return Ok(Vec::new()),
        };
        if patch.must_live.iter().any(|&entity| !node.contains(entity)) {
            return Ok(Vec::new());
        }

        let open: Vec<usize> = (0..slots.len())
            .filter(|&i| matches!(slots[i].1, Slot::Choose))
            .collect();
        let live = node.live();
        if !open.is_empty() && live.is_empty() {
            return Ok(Vec::new());
        }
        let mut choice = vec![0usize; open.len()];
        let mut out = Vec::new();
        loop {
            meter.charge()?;
            let mut targets: Vec<((EntityId, RelationId), Option<EntityId>)> = slots
                .iter()
                .map(|(key, slot)| match slot {
                    Slot::Fixed(target) => (key.clone(), *target),
                    Slot::Choose => (key.clone(), None),
                })
                .collect();
            for (at, &slot) in open.iter().enumerate() {
                targets[slot].1 = Some(live[choice[at]]);
            }
            if let Some(child) = build(node, &targets, &components, &patch.loci, meter)? {
                out.push(child);
            }
            if !advance(&mut choice, live.len()) {
                return Ok(out);
            }
        }
    }

    fn normalize(
        &self,
        schema: &AffordanceSchema,
        action: &GroundAction,
        outcome: Option<&ActionOutcome>,
        meter: &mut Meter,
    ) -> Charged<Patch> {
        let mut patch = Patch::default();
        let entity = |term: &Term| -> Result<EntityId, Abort<SuccessorError>> {
            let value = self
                .resolve_ground_term(term, schema, action, outcome)
                .map_err(|error| Abort::Error(SuccessorError::Evaluation(error)))?;
            value.as_entity().ok_or_else(|| {
                Abort::Error(SuccessorError::Evaluation(EvaluationError::ExpectedEntity(
                    value.sort(),
                )))
            })
        };
        let kind = |component: &ComponentId| {
            self.component_kind(component)
                .map_err(|error| Abort::Error(SuccessorError::Evaluation(error)))
        };
        for effect in schema.effects() {
            meter.charge()?;
            match effect {
                Effect::SetRelation {
                    source,
                    relation,
                    target,
                } => {
                    let target = entity(target)?;
                    patch
                        .relation(entity(source)?, relation)
                        .targets
                        .insert(target);
                }
                Effect::ClearRelation { source, relation } => {
                    patch.relation(entity(source)?, relation).unset = true;
                }
                Effect::SetComponent {
                    entity: subject,
                    component,
                } => {
                    let subject = entity(subject)?;
                    match kind(component)? {
                        ComponentKind::Identity => patch.must_live.push(subject),
                        ComponentKind::RelationLink(tag) => {
                            patch.relation(subject, &link_relation(tag)).present = true;
                        }
                        ComponentKind::Stored => patch.component(subject, component, true),
                    }
                }
                Effect::RemoveComponent {
                    entity: subject,
                    component,
                } => {
                    let subject = entity(subject)?;
                    match kind(component)? {
                        ComponentKind::Identity => {
                            return Err(Abort::Error(SuccessorError::UnmodeledEffect(
                                effect.clone(),
                            )));
                        }
                        ComponentKind::RelationLink(tag) => {
                            patch.relation(subject, &link_relation(tag)).unset = true;
                        }
                        ComponentKind::Stored => patch.component(subject, component, false),
                    }
                }
                Effect::SetLocus {
                    entity: subject,
                    locus,
                } => {
                    let locus = entity(locus)?;
                    patch.loci.push((entity(subject)?, Some(locus)));
                }
                Effect::ClearLocus { entity: subject } => {
                    patch.loci.push((entity(subject)?, None));
                }
                Effect::ShiftGauge { .. } | Effect::Create { .. } | Effect::Destroy { .. } => {
                    return Err(Abort::Error(SuccessorError::UnmodeledEffect(
                        effect.clone(),
                    )));
                }
            }
        }
        Ok(patch)
    }
}

impl Patch {
    fn relation(&mut self, source: EntityId, relation: &RelationId) -> &mut RelationClauses {
        self.relations
            .entry((source, relation.clone()))
            .or_default()
    }

    fn component(&mut self, entity: EntityId, component: &ComponentId, present: bool) {
        self.components
            .entry((entity, component.clone()))
            .or_default()
            .insert(present);
    }
}

fn link_relation(tag: &str) -> RelationId {
    RelationId::new(tag).expect("a registered link tag is a valid id")
}

/// Each written relation slot's final value, or `None` when the clauses on
/// some slot conflict or need a dead endpoint. A clear on a dead source
/// already holds and writes nothing.
fn resolve_slots(node: &Node<'_>, patch: &Patch) -> Option<Vec<((EntityId, RelationId), Slot)>> {
    let mut slots = Vec::new();
    for ((source, relation), clauses) in &patch.relations {
        let positive = clauses.present || !clauses.targets.is_empty();
        if clauses.targets.len() > 1 || (positive && clauses.unset) {
            return None;
        }
        if !node.contains(*source) {
            if positive {
                return None;
            }
            continue;
        }
        let slot = match clauses.targets.first() {
            Some(&target) if !node.contains(target) => return None,
            Some(&target) => Slot::Fixed(Some(target)),
            None if clauses.unset => Slot::Fixed(None),
            None => Slot::Choose,
        };
        slots.push(((*source, relation.clone()), slot));
    }
    Some(slots)
}

/// Each written component slot's final presence, or `None` when a slot is
/// both set and removed or a dead entity must hold a component.
fn resolve_components(
    node: &Node<'_>,
    patch: &Patch,
) -> Option<Vec<((EntityId, ComponentId), bool)>> {
    let mut components = Vec::new();
    for ((entity, component), values) in &patch.components {
        if values.len() > 1 {
            return None;
        }
        let present = values.contains(&true);
        if !node.contains(*entity) {
            if present {
                return None;
            }
            continue;
        }
        components.push(((*entity, component.clone()), present));
    }
    Some(components)
}

/// Step `choice` to the next assignment of `width` candidates per position.
fn advance(choice: &mut [usize], width: usize) -> bool {
    for digit in choice.iter_mut().rev() {
        *digit += 1;
        if *digit < width {
            return true;
        }
        *digit = 0;
    }
    false
}

/// Apply one fully chosen patch to `parent` and validate it (C-D2.6, C-D2.8's
/// acyclicity, C-D2.9's Focus cleanup and final clauses).
///
/// A locus clause on `e` checks only `e`'s locus: every member of `Area(O', e)`
/// reaches `e` through unmarked entities, so each has `e`'s locus.
fn build<'w>(
    parent: &Node<'w>,
    targets: &[((EntityId, RelationId), Option<EntityId>)],
    components: &[((EntityId, ComponentId), bool)],
    loci: &[(EntityId, Option<EntityId>)],
    meter: &mut Meter,
) -> Charged<Option<Node<'w>>> {
    let mut child = parent.clone();
    for ((source, relation), target) in targets {
        child.set_relation(*source, relation.clone(), *target);
    }
    for ((entity, component), present) in components {
        child.set_component(*entity, component.clone(), *present);
    }

    let focus = link_relation(Focus::TARGET_TAG);
    let controls = link_relation(Controls::TARGET_TAG);
    for ((source, relation), target) in targets {
        let Some(target) = target else { continue };
        if *relation != focus
            && acyclic(parent, relation)?
            && cycles(&child, relation, *source, *target, meter)?
        {
            return Ok(None);
        }
    }

    let mut controllers = BTreeSet::new();
    for ((source, relation), _) in targets {
        if *relation == focus {
            controllers.insert(*source);
        } else if *relation == controls {
            let mut above = parent.target_by_tag(&controls, *source).map_err(abort)?;
            while let Some(ancestor) = above {
                meter.charge()?;
                controllers.insert(ancestor);
                above = parent.target_by_tag(&controls, ancestor).map_err(abort)?;
            }
        }
    }
    for controller in controllers {
        if let Some(target) = child.target_by_tag(&focus, controller).map_err(abort)?
            && !controls_above(&child, &controls, controller, target, meter)?
        {
            child.set_relation(controller, focus.clone(), None);
        }
    }

    for ((source, relation), target) in targets {
        meter.charge()?;
        if child.target_by_tag(relation, *source).map_err(abort)? != *target {
            return Ok(None);
        }
    }
    for &(entity, locus) in loci {
        if locus_of(&child, entity, meter)? != locus {
            return Ok(None);
        }
    }
    Ok(Some(child))
}

/// The nearest Locus-marked strict containment ancestor of `entity`.
fn locus_of(node: &Node<'_>, entity: EntityId, meter: &mut Meter) -> Charged<Option<EntityId>> {
    let containment = link_relation(Containment::TARGET_TAG);
    meter.charge()?;
    let mut current = node.target_by_tag(&containment, entity).map_err(abort)?;
    while let Some(ancestor) = current {
        meter.charge()?;
        if node.marked(ancestor) {
            return Ok(Some(ancestor));
        }
        current = node.target_by_tag(&containment, ancestor).map_err(abort)?;
    }
    Ok(None)
}

fn abort(error: RelationError) -> Abort<SuccessorError> {
    Abort::Error(error.into())
}

fn acyclic(node: &Node<'_>, relation: &RelationId) -> Charged<bool> {
    node.world()
        .relation_kinds()
        .iter()
        .find(|kind| kind.tag == relation.as_str())
        .map(|kind| kind.acyclic)
        .ok_or_else(|| Abort::Error(SuccessorError::UnknownRelationKind(relation.clone())))
}

/// Whether the edge `source -> target` closes a cycle: the walk up from
/// `target` returns to `source` or repeats an entity.
fn cycles(
    node: &Node<'_>,
    relation: &RelationId,
    source: EntityId,
    target: EntityId,
    meter: &mut Meter,
) -> Charged<bool> {
    let mut seen = HashSet::new();
    let mut current = Some(target);
    while let Some(entity) = current {
        meter.charge()?;
        if entity == source || !seen.insert(entity) {
            return Ok(true);
        }
        current = node.target_by_tag(relation, entity).map_err(abort)?;
    }
    Ok(false)
}

/// Whether `controller` is a strict Controls ancestor of `target` (C-D2.9's
/// Focus validity). Controls is acyclic at this point, so the walk ends and
/// never returns to `target`, which makes a self-focus invalid.
fn controls_above(
    node: &Node<'_>,
    controls: &RelationId,
    controller: EntityId,
    target: EntityId,
    meter: &mut Meter,
) -> Charged<bool> {
    let mut current = node.target_by_tag(controls, target).map_err(abort)?;
    while let Some(entity) = current {
        meter.charge()?;
        if entity == controller {
            return Ok(true);
        }
        current = node.target_by_tag(controls, entity).map_err(abort)?;
    }
    Ok(false)
}

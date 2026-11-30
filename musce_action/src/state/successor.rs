//! Successor construction (C-D2.4 to C-D2.9) for relation, component, locus,
//! creation, and destruction effects. Create results take canonical identities
//! (D4.8): the frontier and up, in the order of each parameter's last Create
//! effect. The node is coherent (C-D1.3), so every check
//! starts from a changed slot instead of scanning the whole graph: deaths are
//! found through the sources of dying entities, a new cycle must pass through a
//! patched or repaired edge, and a Focus edge can break only if it changed or a
//! Controls edge on its path changed.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use musce_core::{Cascade, Containment, Controls, EntityId, Focus, Relation, RelationError};

use super::{ComponentKind, EvaluationError, Node, StateReads, StateRegistry};
use crate::meter::{Abort, Meter};
use crate::schema::{
    ActionOutcome, AffordanceSchema, ComponentId, Effect, GroundAction, ParameterId, RelationId,
    Term, Value,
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
    /// The construction binds only Create results, and no Create names this
    /// result.
    UnmodeledResult(ParameterId),
}

/// One successor and the result binding that reaches it.
pub struct Successor<'w> {
    pub outcome: ActionOutcome,
    pub node: Node<'w>,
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
    roots: Vec<EntityId>,
}

type Charged<T> = Result<T, Abort<SuccessorError>>;

impl StateRegistry {
    /// Every successor of `node` under one grounded action: one per choice of
    /// target for each relation slot the effects require set but do not pin.
    /// An empty list means the effects cannot hold together, or the identity
    /// space cannot hold the Create results.
    pub fn successors<'w>(
        &self,
        node: &Node<'w>,
        schema: &AffordanceSchema,
        action: &GroundAction,
        meter: &mut Meter,
    ) -> Charged<Vec<Successor<'w>>> {
        let created = creation_order(schema, meter)?;
        meter.charge()?;
        let mut base = node.clone();
        let Some(born) = base.allocate(created.len()) else {
            return Ok(Vec::new());
        };
        let outcome = bind_results(schema, &created, &born)?;
        let mut patch = self.normalize(schema, action, &outcome, meter)?;
        patch.must_live.extend(&born);
        let Some(slots) = resolve_slots(&base, &patch) else {
            return Ok(Vec::new());
        };
        let components: Vec<_> = match resolve_components(&base, &patch) {
            Some(components) => components,
            None => return Ok(Vec::new()),
        };
        let open: Vec<usize> = (0..slots.len())
            .filter(|&i| matches!(slots[i].1, Slot::Choose))
            .collect();
        // A whole-world read: only an open slot needs the candidate targets.
        let live = if open.is_empty() {
            Vec::new()
        } else {
            base.live()
        };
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
            if let Some(node) = build(&base, &slots, &targets, &components, &patch, meter)? {
                out.push(Successor {
                    outcome: outcome.clone(),
                    node,
                });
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
        outcome: &ActionOutcome,
        meter: &mut Meter,
    ) -> Charged<Patch> {
        let mut patch = Patch::default();
        let entity = |term: &Term| -> Result<EntityId, Abort<SuccessorError>> {
            let value = self
                .resolve_ground_term(term, schema, action, Some(outcome))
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
                        ComponentKind::Identity => patch.roots.push(subject),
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
                Effect::Destroy { entity: subject } => patch.roots.push(entity(subject)?),
                Effect::Create { .. } => {}
                Effect::ShiftGauge { .. } => {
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

/// The Create parameters, each once, in the order of its last Create effect.
fn creation_order<'s>(
    schema: &'s AffordanceSchema,
    meter: &mut Meter,
) -> Charged<Vec<&'s ParameterId>> {
    let mut order = Vec::new();
    for effect in schema.effects() {
        meter.charge()?;
        if let Effect::Create { result } = effect {
            order.retain(|&earlier| earlier != result);
            order.push(result);
        }
    }
    Ok(order)
}

/// Every result slot's value: the identity `born[i]` for the Create parameter
/// at position `i` of `created`. Result slots are dense from zero.
fn bind_results(
    schema: &AffordanceSchema,
    created: &[&ParameterId],
    born: &[EntityId],
) -> Charged<ActionOutcome> {
    let mut results: Vec<_> = schema.results().collect();
    results.sort_by_key(|parameter| parameter.slot());
    let values = results
        .into_iter()
        .map(|parameter| {
            created
                .iter()
                .position(|&id| id == parameter.id())
                .map(|at| Value::Entity(born[at]))
                .ok_or_else(|| {
                    Abort::Error(SuccessorError::UnmodeledResult(parameter.id().clone()))
                })
        })
        .collect::<Charged<Vec<_>>>()?;
    Ok(ActionOutcome::new(values))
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

/// Apply one fully chosen patch to `parent` and validate it: the patch
/// (C-D2.6), death closure (C-D2.7), repair and acyclicity (C-D2.8), and the
/// Focus cleanup and final clauses (C-D2.9).
///
/// A locus clause on `e` checks only `e`'s locus: every member of `Area(O', e)`
/// reaches `e` through unmarked entities, so each has `e`'s locus.
fn build<'w>(
    parent: &Node<'w>,
    slots: &[((EntityId, RelationId), Slot)],
    targets: &[((EntityId, RelationId), Option<EntityId>)],
    components: &[((EntityId, ComponentId), bool)],
    patch: &Patch,
    meter: &mut Meter,
) -> Charged<Option<Node<'w>>> {
    let mut child = parent.clone();
    for ((source, relation), target) in targets {
        child.set_relation(*source, relation.clone(), *target);
    }
    for ((entity, component), present) in components {
        child.set_component(*entity, component.clone(), *present);
    }

    let dead = closure(&child, &patch.roots, meter)?;
    let repairs = repairs(&child, &dead, meter)?;
    for &entity in &dead {
        child.kill(entity);
    }
    for (source, relation, target) in &repairs {
        child.set_relation(*source, relation.clone(), *target);
    }
    let changed: Vec<(EntityId, &RelationId, Option<EntityId>)> = targets
        .iter()
        .map(|((source, relation), target)| (*source, relation, *target))
        .chain(
            repairs
                .iter()
                .map(|(source, relation, target)| (*source, relation, *target)),
        )
        .collect();

    let focus = link_relation(Focus::TARGET_TAG);
    let controls = link_relation(Controls::TARGET_TAG);
    for &(source, relation, target) in &changed {
        let Some(target) = target else { continue };
        if child.contains(source)
            && *relation != focus
            && acyclic(parent, relation)?
            && cycles(&child, relation, source, target, meter)?
        {
            return Ok(None);
        }
    }

    let mut controllers = BTreeSet::new();
    for &(source, relation, _) in &changed {
        if *relation == focus {
            controllers.insert(source);
        } else if *relation == controls {
            let mut above = parent.target_by_tag(&controls, source).map_err(abort)?;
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

    for ((source, relation), slot) in slots {
        meter.charge()?;
        let actual = child.target_by_tag(relation, *source).map_err(abort)?;
        let holds = match slot {
            Slot::Fixed(target) => actual == *target,
            Slot::Choose => actual.is_some(),
        };
        if !holds {
            return Ok(None);
        }
    }
    let must_live = components
        .iter()
        .filter(|(_, present)| *present)
        .map(|((entity, _), _)| entity)
        .chain(&patch.must_live);
    for &entity in must_live {
        meter.charge()?;
        if !child.contains(entity) {
            return Ok(None);
        }
    }
    for &(entity, locus) in &patch.loci {
        if locus_of(&child, entity, meter)? != locus {
            return Ok(None);
        }
    }
    Ok(Some(child))
}

/// The death closure of `roots` over the patched graph (C-D2.7): every live
/// source whose `DespawnSources` target dies, until no more die. A root that is
/// already dead has no live source, so it adds nothing.
fn closure(node: &Node<'_>, roots: &[EntityId], meter: &mut Meter) -> Charged<BTreeSet<EntityId>> {
    let mut dead: BTreeSet<EntityId> = roots.iter().copied().collect();
    let mut pending: Vec<EntityId> = dead.iter().copied().collect();
    let cascading: Vec<RelationId> = node
        .world()
        .relation_kinds()
        .iter()
        .filter(|kind| kind.cascade == Cascade::DespawnSources)
        .map(|kind| link_relation(kind.tag))
        .collect();
    while let Some(target) = pending.pop() {
        meter.charge()?;
        for relation in &cascading {
            for source in node.sources_by_tag(relation, target).map_err(abort)? {
                meter.charge()?;
                if dead.insert(source) {
                    pending.push(source);
                }
            }
        }
    }
    Ok(dead)
}

/// The repaired target of every survivor that points into `dead` (C-D2.8),
/// each read from the patched graph in `node`, never from another repair.
fn repairs(
    node: &Node<'_>,
    dead: &BTreeSet<EntityId>,
    meter: &mut Meter,
) -> Charged<Vec<(EntityId, RelationId, Option<EntityId>)>> {
    let mut out = Vec::new();
    for kind in node.world().relation_kinds() {
        let relation = link_relation(kind.tag);
        for &target in dead {
            for source in node.sources_by_tag(&relation, target).map_err(abort)? {
                meter.charge()?;
                if dead.contains(&source) {
                    continue;
                }
                let repaired = match kind.cascade {
                    Cascade::Reparent => reparent(node, &relation, target, dead, meter)?,
                    Cascade::Detach => None,
                    Cascade::DespawnSources => {
                        unreachable!("the closure kills every DespawnSources source")
                    }
                };
                out.push((source, relation.clone(), repaired));
            }
        }
    }
    Ok(out)
}

/// The first survivor on `relation`'s path from `target` through dead
/// entities, or `None` when the path ends or repeats a dead entity.
fn reparent(
    node: &Node<'_>,
    relation: &RelationId,
    mut target: EntityId,
    dead: &BTreeSet<EntityId>,
    meter: &mut Meter,
) -> Charged<Option<EntityId>> {
    let mut seen = HashSet::new();
    while dead.contains(&target) {
        meter.charge()?;
        if !seen.insert(target) {
            return Ok(None);
        }
        match node.target_by_tag(relation, target).map_err(abort)? {
            Some(next) => target = next,
            None => return Ok(None),
        }
    }
    Ok(Some(target))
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

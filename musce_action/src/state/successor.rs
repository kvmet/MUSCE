//! Successor construction (C-D2.4 to C-D2.9) for relation, component, locus,
//! creation, destruction and X1 gauge effects. Create results take canonical identities
//! (D4.8): the frontier and up, in the order of each parameter's last Create
//! effect. The node is coherent (C-D1.3), so every check
//! starts from a changed slot instead of scanning the whole graph: deaths are
//! found through the sources of dying entities, a new cycle must pass through a
//! patched or repaired edge, and a Focus edge can break only if it changed or a
//! Controls edge on its path changed.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::ops::ControlFlow;

use musce_core::{Cascade, Containment, Controls, EntityId, Focus, Relation, RelationError};

use super::{ComponentKind, EvaluationError, Node, StateReads, StateRegistry};
use crate::meter::{Abort, Meter};
use crate::schema::{
    Action, ActionResults, AffordanceSchema, ComponentId, Effect, ParameterId, RelationId, Term,
    Value,
};

mod gauges;
mod results;
pub use results::{CandidateContext, Candidates, ResultCandidates, ResultRequest};
#[cfg(test)]
mod tests;

/// Why successor construction stopped without an answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SuccessorError {
    /// An effect term or gauge could not be evaluated.
    Evaluation(EvaluationError),
    /// The world registers no relation under this tag.
    UnknownRelationKind(RelationId),
    InvalidTemplate(String),
    /// Only Entity roles can enter the prediction.
    UnmodeledResult(ParameterId),
}

/// One successor and the result binding that reaches it.
pub struct Successor<'w> {
    pub results: ActionResults,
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
    default: Option<EntityId>,
}

/// A relation slot's final value: fixed by the effects, or any live target.
#[derive(Clone, Copy)]
enum Slot {
    Fixed(Option<EntityId>),
    Present(Option<EntityId>),
}

/// The effects of one action, normalized by resolved slot (C-D2.4).
#[derive(Default)]
struct Patch {
    relations: BTreeMap<(EntityId, RelationId), RelationClauses>,
    components: BTreeMap<(EntityId, ComponentId), BTreeSet<bool>>,
    must_live: Vec<EntityId>,
    loci: Vec<(EntityId, Option<EntityId>)>,
    roots: Vec<EntityId>,
    gauges: gauges::Constraints,
}

type Charged<T> = Result<T, Abort<SuccessorError>>;

fn evaluation_error(error: EvaluationError) -> Abort<SuccessorError> {
    Abort::Error(SuccessorError::Evaluation(error))
}

fn evaluation_abort(error: Abort<EvaluationError>) -> Abort<SuccessorError> {
    match error {
        Abort::Exhausted => Abort::Exhausted,
        Abort::Error(e) => evaluation_error(e),
    }
}

impl StateRegistry {
    /// Collect successors without ordinary result candidates.
    pub fn successors<'w>(
        &self,
        node: &Node<'w>,
        schema: &AffordanceSchema,
        action: &Action,
        meter: &mut Meter,
    ) -> Charged<Vec<Successor<'w>>> {
        let mut out = Vec::new();
        let _ = self.visit_successors(
            node,
            schema,
            action,
            ResultRequest::default(),
            meter,
            |s, _| {
                out.push(s);
                ControlFlow::Continue(())
            },
        )?;
        Ok(out)
    }
}

struct Prediction<'a, 'w> {
    state: &'a StateRegistry,
    node: &'a Node<'w>,
    schema: &'a AffordanceSchema,
    action: &'a Action,
}

impl<'w> Prediction<'_, 'w> {
    fn expand(
        &self,
        mut base: Node<'w>,
        born: &[EntityId],
        outcome: &ActionResults,
        meter: &mut Meter,
        emit: &mut impl FnMut(Successor<'w>, &mut Meter) -> ControlFlow<()>,
    ) -> Charged<ControlFlow<()>> {
        let Self {
            state,
            node,
            schema,
            action,
        } = *self;
        let mut patch = state.normalize(schema, action, outcome, meter)?;
        patch.must_live.extend(born);
        for (role, id) in &schema.contract().templates {
            meter.charge()?;
            let template = state.templates.get(id).ok_or_else(|| {
                Abort::Error(SuccessorError::InvalidTemplate(format!(
                    "unknown template {id}"
                )))
            })?;
            let Some(entity) = outcome.bindings().get(role).and_then(Value::as_entity) else {
                return Err(Abort::Error(SuccessorError::UnmodeledResult(role.clone())));
            };
            base.templates.insert(entity, template.clone());
            for component in template.components() {
                meter.charge()?;
                base.set_component(entity, component.clone(), true);
            }
            for (relation, link) in &template.links {
                let target = link.target;
                meter.charge()?;
                let key = (entity, relation.clone());
                if !node.contains(target) {
                    return Ok(ControlFlow::Continue(()));
                }
                if let Some(clauses) = patch.relations.get_mut(&key) {
                    clauses.default = Some(target);
                } else {
                    base.set_relation(entity, relation.clone(), Some(target));
                }
            }
        }
        let Some(slots) = resolve_slots(&base, &patch) else {
            return Ok(ControlFlow::Continue(()));
        };
        let components: Vec<_> = match resolve_components(state, node.frontier, &base, &patch) {
            Some(components) => components,
            None => return Ok(ControlFlow::Continue(())),
        };
        let open: Vec<usize> = (0..slots.len())
            .filter(|&i| matches!(slots[i].1, Slot::Present(None)))
            .collect();
        // A whole-world read: only an open slot needs the candidate targets.
        let live = if open.is_empty() {
            Vec::new()
        } else {
            meter.charge_n(base.live_scan_cost())?;
            base.live()
        };
        if !open.is_empty() && live.is_empty() {
            return Ok(ControlFlow::Continue(()));
        }
        let mut choice = vec![0usize; open.len()];
        loop {
            meter.charge()?;
            let mut targets: Vec<((EntityId, RelationId), Option<EntityId>)> = slots
                .iter()
                .map(|(key, slot)| match slot {
                    Slot::Fixed(target) | Slot::Present(target) => (key.clone(), *target),
                })
                .collect();
            for (at, &slot) in open.iter().enumerate() {
                targets[slot].1 = Some(live[choice[at]]);
            }
            if let Some(child) = build(&base, &slots, &targets, &components, &patch, meter)?
                && state.fixed_preserved(node, &child, &components, meter)?
            {
                let flow = patch
                    .gauges
                    .expand(state, node, child, meter, |node, meter| {
                        emit(
                            Successor {
                                results: outcome.clone(),
                                node,
                            },
                            meter,
                        )
                    })?;
                if flow.is_break() {
                    return Ok(flow);
                }
            }
            if !advance(&mut choice, live.len()) {
                return Ok(ControlFlow::Continue(()));
            }
        }
    }
}

impl StateRegistry {
    fn fixed_preserved(
        &self,
        before: &Node<'_>,
        after: &Node<'_>,
        components: &[((EntityId, ComponentId), bool)],
        meter: &mut Meter,
    ) -> Charged<bool> {
        // A cascade can kill the owner. Only surviving old entities keep fixed inputs.
        for ((entity, id), present) in components {
            meter.charge()?;
            if self.components[id].has_fixed_fields
                && before.contains(*entity)
                && after.contains(*entity)
            {
                let previous = before
                    .component_present(self, id, *entity)
                    .map_err(evaluation_error)?;
                if previous != *present {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }

    fn normalize(
        &self,
        schema: &AffordanceSchema,
        action: &Action,
        outcome: &ActionResults,
        meter: &mut Meter,
    ) -> Charged<Patch> {
        let mut patch = Patch::default();
        let entity = |term: &Term| -> Result<EntityId, Abort<SuccessorError>> {
            let value = self
                .resolve_ground_term(term, schema, action, Some(outcome))
                .map_err(evaluation_error)?;
            value.as_entity().ok_or_else(|| {
                Abort::Error(SuccessorError::Evaluation(EvaluationError::ExpectedEntity(
                    value.sort(),
                )))
            })
        };
        let kind =
            |component: &ComponentId| self.component_kind(component).map_err(evaluation_error);
        for effect in schema.contract().prediction().effects() {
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
                Effect::SetGauge {
                    entity: subject,
                    gauge,
                    value,
                } => {
                    let rank = self.value_index(gauge, value).map_err(evaluation_error)?;
                    patch.gauges.assign(entity(subject)?, gauge, Some(rank));
                }
                Effect::ClearGauge {
                    entity: subject,
                    gauge,
                } => {
                    self.gauge_size(gauge).map_err(evaluation_error)?;
                    patch.gauges.assign(entity(subject)?, gauge, None);
                }
                Effect::ShiftGauge {
                    entity: subject,
                    gauge,
                    direction,
                } => {
                    self.require_measure(gauge).map_err(evaluation_error)?;
                    patch.gauges.shift(entity(subject)?, gauge, *direction);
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
    for effect in schema.contract().prediction().effects() {
        meter.charge()?;
        if let Effect::Create { result } = effect {
            order.retain(|&earlier| earlier != result);
            order.push(result);
        }
    }
    Ok(order)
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
            None => Slot::Present(clauses.default),
        };
        slots.push(((*source, relation.clone()), slot));
    }
    Some(slots)
}

/// Resolve aliases before checking that every fixed field has a value at birth.
fn resolve_components(
    state: &StateRegistry,
    frontier: u64,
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
        if present
            && entity.0 >= frontier
            && state.missing_fixed_input(component, node.templates.get(entity).map(AsRef::as_ref))
        {
            return None;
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
            Slot::Present(_) => actual.is_some(),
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

fn sources(
    node: &Node<'_>,
    relation: &RelationId,
    target: EntityId,
    meter: &mut Meter,
) -> Charged<Vec<EntityId>> {
    meter.charge()?;
    node.sources_by_tag(relation, target, meter)
        .map_err(|error| match error {
            Abort::Exhausted => Abort::Exhausted,
            Abort::Error(e) => abort(e),
        })
}

/// The death closure of `roots` over the patched graph (C-D2.7): every live
/// source whose `DespawnSources` target dies, until no more die. A root that is
/// already dead has no live source, so it adds nothing.
fn closure(node: &Node<'_>, roots: &[EntityId], meter: &mut Meter) -> Charged<BTreeSet<EntityId>> {
    let mut dead = BTreeSet::new();
    for &entity in roots {
        meter.charge()?;
        if node.contains(entity) {
            dead.insert(entity);
        }
    }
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
            for source in sources(node, relation, target, meter)? {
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
            for source in sources(node, &relation, target, meter)? {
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

/// Whether the edge `source -> target` closes a cycle: the traversal up from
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
/// Focus validity). Controls is acyclic at this point, so the traversal ends and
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

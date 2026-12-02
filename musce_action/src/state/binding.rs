//! Binding an input by its guards: the values a relation or locus condition
//! on the input allows at a node, read through the relation's forward slot,
//! its reverse index, or a locus's contents instead of tested one candidate at
//! a time.

use std::collections::{BTreeMap, BTreeSet};

use musce_core::{Containment, EntityId, Relation};

use super::{EvaluationError, Node, StateReads, StateRegistry};
use crate::meter::{Abort, Meter};
use crate::schema::{
    AffordanceSchema, Condition, Formula, LocalId, OptionalEntity, ParameterId, RelationId, Term,
};

/// The values `parameter` may take at `node` for every guard of `schema` to
/// hold, given the values of `chosen`, or `None` when no guard condition
/// binds it. Every value for which the guards hold is in the set, so a caller
/// may test only its members.
///
/// A condition binds the parameter when it is `RelationTarget` or `LocusOf`
/// with the parameter on one side and, on the other, the actor, a constant, a
/// chosen input, or a local that another condition of the same guard fixes
/// through a `LocusOf` or `RelationTarget` read. Charges one unit per condition
/// read, per container whose contents are read, and per value bound.
pub fn bind_by_guards(
    state: &StateRegistry,
    node: &Node<'_>,
    schema: &AffordanceSchema,
    actor: EntityId,
    chosen: &[(&ParameterId, Option<EntityId>)],
    parameter: &ParameterId,
    meter: &mut Meter,
) -> Result<Option<BTreeSet<EntityId>>, Abort<EvaluationError>> {
    let mut bound: Option<BTreeSet<EntityId>> = None;
    for guard in schema.guards() {
        let Some(values) = bind_in(
            state,
            node,
            guard.formula(),
            actor,
            chosen,
            parameter,
            meter,
        )?
        else {
            continue;
        };
        bound = Some(match bound {
            Some(earlier) => earlier.intersection(&values).copied().collect(),
            None => values,
        });
    }
    Ok(bound)
}

/// What `local` stands for in one guard: fixed to a value, or fixed to no
/// value, which makes the guard false.
type Fixed = BTreeMap<LocalId, Option<EntityId>>;

fn bind_in(
    state: &StateRegistry,
    node: &Node<'_>,
    formula: &Formula,
    actor: EntityId,
    chosen: &[(&ParameterId, Option<EntityId>)],
    parameter: &ParameterId,
    meter: &mut Meter,
) -> Result<Option<BTreeSet<EntityId>>, Abort<EvaluationError>> {
    let fixed = fix_locals(state, node, formula, actor, chosen, meter)?;
    let value = |term: &Term| -> Option<Option<EntityId>> {
        match term {
            Term::Actor => Some(Some(actor)),
            Term::Constant(value) => value.as_entity().map(Some),
            Term::Input(id) => chosen
                .iter()
                .find(|(chosen, _)| *chosen == id)
                .and_then(|(_, value)| value.map(Some)),
            Term::Local(id) => fixed.get(id).copied(),
            Term::Result(_) => None,
        }
    };
    let is_parameter = |term: &Term| matches!(term, Term::Input(id) if id == parameter);
    let mut bound: Option<BTreeSet<EntityId>> = None;
    for condition in formula.conditions() {
        // `None` for `LocusOf`, which reads the locus slot.
        let (source, relation, target) = match condition {
            Condition::RelationTarget {
                source,
                relation,
                target: OptionalEntity::Is(target),
            } => (source, Some(relation), target),
            Condition::LocusOf {
                entity,
                locus: OptionalEntity::Is(target),
            } => (entity, None, target),
            _ => continue,
        };
        let values = if is_parameter(source) {
            let Some(target) = value(target) else {
                continue;
            };
            meter.charge()?;
            match (target, relation) {
                (None, _) => BTreeSet::new(),
                (Some(target), Some(relation)) => sources(state, node, relation, target)?,
                (Some(target), None) => located_in(state, node, target, meter)?,
            }
        } else if is_parameter(target) {
            let Some(source) = value(source) else {
                continue;
            };
            meter.charge()?;
            let read = match (source, relation) {
                (None, _) => Ok(None),
                (Some(source), Some(relation)) => node.relation_target(state, relation, source),
                (Some(source), None) => node.locus(state, source),
            };
            read.map_err(Abort::Error)?.into_iter().collect()
        } else {
            continue;
        };
        meter.charge_n(values.len() as u64)?;
        bound = Some(match bound {
            Some(earlier) => earlier.intersection(&values).copied().collect(),
            None => values,
        });
    }
    Ok(bound)
}

/// The locals of `formula` that a `LocusOf` or `RelationTarget` condition
/// fixes from a known term, read at `node`, until no more are fixed.
fn fix_locals(
    state: &StateRegistry,
    node: &Node<'_>,
    formula: &Formula,
    actor: EntityId,
    chosen: &[(&ParameterId, Option<EntityId>)],
    meter: &mut Meter,
) -> Result<Fixed, Abort<EvaluationError>> {
    let mut fixed = Fixed::new();
    loop {
        let mut changed = false;
        for condition in formula.conditions() {
            let (entity, local, relation) = match condition {
                Condition::LocusOf {
                    entity,
                    locus: OptionalEntity::Is(Term::Local(local)),
                } => (entity, local, None),
                Condition::RelationTarget {
                    source,
                    relation,
                    target: OptionalEntity::Is(Term::Local(local)),
                } => (source, local, Some(relation)),
                _ => continue,
            };
            if fixed.contains_key(local) {
                continue;
            }
            let known = match entity {
                Term::Actor => Some(actor),
                Term::Constant(value) => value.as_entity(),
                Term::Input(id) => chosen
                    .iter()
                    .find(|(chosen, _)| *chosen == id)
                    .and_then(|(_, value)| *value),
                Term::Local(id) => fixed.get(id).copied().flatten(),
                Term::Result(_) => None,
            };
            let Some(entity) = known else {
                continue;
            };
            meter.charge()?;
            let read = match relation {
                None => node.locus(state, entity),
                Some(relation) => node.relation_target(state, relation, entity),
            };
            fixed.insert(local.clone(), read.map_err(Abort::Error)?);
            changed = true;
        }
        if !changed {
            return Ok(fixed);
        }
    }
}

fn sources(
    state: &StateRegistry,
    node: &Node<'_>,
    relation: &RelationId,
    target: EntityId,
) -> Result<BTreeSet<EntityId>, Abort<EvaluationError>> {
    if !state.has_relation(relation) {
        return Err(Abort::Error(EvaluationError::UnknownRelation(
            relation.clone(),
        )));
    }
    let sources = node
        .sources_by_tag(relation, target)
        .map_err(|_| Abort::Error(EvaluationError::UnknownRelation(relation.clone())))?;
    Ok(sources.into_iter().collect())
}

/// The live entities whose locus is `locus` at `node`: its contents, and
/// theirs, down to the next locus. Charges one unit per container read.
fn located_in(
    state: &StateRegistry,
    node: &Node<'_>,
    locus: EntityId,
    meter: &mut Meter,
) -> Result<BTreeSet<EntityId>, Abort<EvaluationError>> {
    let mut located = BTreeSet::new();
    if !node.marked(locus) {
        return Ok(located);
    }
    let containment = RelationId::new(Containment::TARGET_TAG).expect("static relation id");
    let mut pending = vec![locus];
    while let Some(container) = pending.pop() {
        meter.charge()?;
        for entity in sources(state, node, &containment, container)? {
            if !node.marked(entity) {
                pending.push(entity);
            }
            located.insert(entity);
        }
    }
    Ok(located)
}

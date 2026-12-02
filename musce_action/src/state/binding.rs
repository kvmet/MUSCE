//! Binding an input by its guards: the values a relation or locus condition
//! on the input allows at a node, read through the relation's forward slot,
//! its reverse index, or a locus's contents instead of tested one candidate at
//! a time. Also the rooms a guard places the actor in, which a walk can reach
//! before the action.

use std::collections::{BTreeMap, BTreeSet};

use musce_core::{Containment, EntityId, Relation};

use super::{EvaluationError, Node, StateReads, StateRegistry};
use crate::meter::{Abort, Meter};
use crate::schema::{
    AffordanceSchema, Condition, Formula, LocalId, OptionalEntity, ParameterId, RelationId, Term,
};

/// Whether binding reads where the actor stands at the node. `Free` leaves
/// unread the slots a walk moves, as for an action taken after one: the
/// actor's containment, and the locus of the actor and of everything it
/// encloses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActorPlace {
    AtNode,
    Free,
}

/// The slots a walk moves, read at one node: none under `AtNode`.
struct Walked {
    actor: EntityId,
    free: bool,
    /// Under `Free`, the actor and every entity it encloses.
    carried: BTreeSet<EntityId>,
}

impl Walked {
    /// Charges one unit per container whose contents are read.
    fn read(
        state: &StateRegistry,
        node: &Node<'_>,
        actor: EntityId,
        place: ActorPlace,
        meter: &mut Meter,
    ) -> Result<Self, Abort<EvaluationError>> {
        let free = place == ActorPlace::Free;
        let mut carried = BTreeSet::new();
        if free {
            let containment = RelationId::new(Containment::TARGET_TAG).expect("static relation id");
            carried.insert(actor);
            let mut pending = vec![actor];
            while let Some(container) = pending.pop() {
                meter.charge()?;
                for entity in sources(state, node, &containment, container)? {
                    if carried.insert(entity) {
                        pending.push(entity);
                    }
                }
            }
        }
        Ok(Self {
            actor,
            free,
            carried,
        })
    }

    /// Whether a walk moves `entity`'s slot of `relation`, or its locus for
    /// `None`.
    fn moves(&self, entity: EntityId, relation: Option<&RelationId>) -> bool {
        match relation {
            None => self.carried.contains(&entity),
            Some(relation) => {
                self.free && entity == self.actor && relation.as_str() == Containment::TARGET_TAG
            }
        }
    }

    /// The entities whose slot of `relation`, or locus for `None`, a walk
    /// moves.
    fn movers(&self, relation: Option<&RelationId>) -> Vec<EntityId> {
        match relation {
            None => self.carried.iter().copied().collect(),
            Some(_) if self.moves(self.actor, relation) => vec![self.actor],
            Some(_) => Vec::new(),
        }
    }
}

/// The target term of `condition` when it reads where the actor stands:
/// `LocusOf(Actor, Is(t))` or `RelationTarget(Actor, containment, Is(t))`.
fn places_actor(condition: &Condition) -> Option<&Term> {
    match condition {
        Condition::LocusOf {
            entity: Term::Actor,
            locus: OptionalEntity::Is(target),
        } => Some(target),
        Condition::RelationTarget {
            source: Term::Actor,
            relation,
            target: OptionalEntity::Is(target),
        } if relation.as_str() == Containment::TARGET_TAG => Some(target),
        _ => None,
    }
}

/// The values `parameter` may take at `node` for every guard of `schema` to
/// hold, given the values of `chosen`, or `None` when no guard condition
/// binds it. Every value for which the guards hold is in the set, so a caller
/// may test only its members. Under `ActorPlace::Free` the set holds every
/// value for which the guards hold at the end of any walk.
///
/// A condition binds the parameter when it is `RelationTarget` or `LocusOf`
/// with the parameter on one side and, on the other, the actor, a constant, a
/// chosen input, or a local that another condition of the same guard fixes
/// through a `LocusOf` or `RelationTarget` read. Charges one unit per condition
/// read, per container whose contents are read, and per value bound.
#[allow(clippy::too_many_arguments)]
pub fn bind_by_guards(
    state: &StateRegistry,
    node: &Node<'_>,
    schema: &AffordanceSchema,
    actor: EntityId,
    chosen: &[(&ParameterId, Option<EntityId>)],
    parameter: &ParameterId,
    place: ActorPlace,
    meter: &mut Meter,
) -> Result<Option<BTreeSet<EntityId>>, Abort<EvaluationError>> {
    let walked = Walked::read(state, node, actor, place, meter)?;
    let mut bound: Option<BTreeSet<EntityId>> = None;
    for guard in schema.guards() {
        let Some(values) = bind_in(
            state,
            node,
            guard.formula(),
            chosen,
            parameter,
            &walked,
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

/// The value of `term` in one guard: `Some(None)` for a local fixed to no
/// value, and `None` when the term is not known.
fn known_value(
    term: &Term,
    actor: EntityId,
    chosen: &[(&ParameterId, Option<EntityId>)],
    fixed: &Fixed,
) -> Option<Option<EntityId>> {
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
}

fn bind_in(
    state: &StateRegistry,
    node: &Node<'_>,
    formula: &Formula,
    chosen: &[(&ParameterId, Option<EntityId>)],
    parameter: &ParameterId,
    walked: &Walked,
    meter: &mut Meter,
) -> Result<Option<BTreeSet<EntityId>>, Abort<EvaluationError>> {
    let fixed = fix_locals(state, node, formula, chosen, walked, meter)?;
    let value = |term: &Term| known_value(term, walked.actor, chosen, &fixed);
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
            let mut values = match (target, relation) {
                (None, _) => BTreeSet::new(),
                (Some(target), Some(relation)) => sources(state, node, relation, target)?,
                (Some(target), None) => located_in(state, node, target, meter)?,
            };
            if target.is_some() {
                values.extend(walked.movers(relation));
            }
            values
        } else if is_parameter(target) {
            let Some(source) = value(source) else {
                continue;
            };
            if source.is_some_and(|source| walked.moves(source, relation)) {
                continue;
            }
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

/// The rooms the guards of `schema` place the actor in, given the values of
/// `chosen`, read at `node` with the slots a walk moves left unread, or `None`
/// when no guard condition on the actor's place has a known target. The
/// action can apply only where the actor stands in every one of them.
///
/// A target is known when it is a constant, a chosen input, or a local that
/// another condition of the same guard fixes, as in `bind_by_guards`. Charges
/// one unit per condition read and per container whose contents a walk
/// moves.
pub fn stations(
    state: &StateRegistry,
    node: &Node<'_>,
    schema: &AffordanceSchema,
    actor: EntityId,
    chosen: &[(&ParameterId, Option<EntityId>)],
    meter: &mut Meter,
) -> Result<Option<BTreeSet<EntityId>>, Abort<EvaluationError>> {
    let walked = Walked::read(state, node, actor, ActorPlace::Free, meter)?;
    let mut stations: Option<BTreeSet<EntityId>> = None;
    for guard in schema.guards() {
        let formula = guard.formula();
        let fixed = fix_locals(state, node, formula, chosen, &walked, meter)?;
        for condition in formula.conditions() {
            let Some(target) = places_actor(condition) else {
                continue;
            };
            let Some(value) = known_value(target, actor, chosen, &fixed) else {
                continue;
            };
            meter.charge()?;
            let values: BTreeSet<EntityId> = value.into_iter().collect();
            stations = Some(match stations {
                Some(earlier) => earlier.intersection(&values).copied().collect(),
                None => values,
            });
        }
    }
    Ok(stations)
}

/// The locals of `formula` that a `LocusOf` or `RelationTarget` condition
/// fixes from a known term, read at `node`, until no more are fixed. A slot
/// that `walked` moves fixes nothing.
fn fix_locals(
    state: &StateRegistry,
    node: &Node<'_>,
    formula: &Formula,
    chosen: &[(&ParameterId, Option<EntityId>)],
    walked: &Walked,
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
                Term::Actor => Some(walked.actor),
                Term::Constant(value) => value.as_entity(),
                Term::Input(id) => chosen
                    .iter()
                    .find(|(chosen, _)| *chosen == id)
                    .and_then(|(_, value)| *value),
                Term::Local(id) => fixed.get(id).copied().flatten(),
                Term::Result(_) => None,
            };
            let Some(entity) = known.filter(|&entity| !walked.moves(entity, relation)) else {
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

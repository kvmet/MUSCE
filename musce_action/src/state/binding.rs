//! Binding an input by its guards: the values a relation or locus condition
//! on the input allows at a node, read through the relation's forward slot,
//! its reverse index, or a locus's contents instead of tested one candidate at
//! a time. Also the rooms a guard places the actor in, which a walk can reach
//! before the action.

use std::collections::{BTreeMap, BTreeSet};

use musce_core::{Containment, EntityId, Relation};

use super::{EvaluationError, Node, StateReads, StateRegistry};
use crate::meter::{Abort, Exhausted, Meter};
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
                for entity in sources(state, node, &containment, container, meter)? {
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

/// What relation and locus conditions establish about one Entity input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Binding {
    /// No condition binds this input given the choices so far.
    Unconstrained,
    /// No value satisfies the binding conditions.
    Impossible,
    /// A forward read fixes the input to this target or locus.
    Determined(EntityId),
    /// A reverse lookup still leaves a choice when only one entity matches.
    Candidates(BTreeSet<EntityId>),
}

impl Binding {
    /// The planner filters known values by this set. `None` keeps every value.
    pub fn into_candidates(self) -> Option<BTreeSet<EntityId>> {
        match self {
            Self::Unconstrained => None,
            Self::Impossible => Some(BTreeSet::new()),
            Self::Determined(id) => Some(BTreeSet::from([id])),
            Self::Candidates(values) => Some(values),
        }
    }

    fn candidates(values: BTreeSet<EntityId>) -> Self {
        if values.is_empty() {
            Self::Impossible
        } else {
            Self::Candidates(values)
        }
    }

    fn intersect(self, other: Self) -> Self {
        use Binding::*;
        match (self, other) {
            (Impossible, _) | (_, Impossible) => Impossible,
            (Unconstrained, bound) | (bound, Unconstrained) => bound,
            (Determined(a), Determined(b)) if a == b => Determined(a),
            (Determined(_), Determined(_)) => Impossible,
            (Determined(id), Candidates(values)) | (Candidates(values), Determined(id)) => {
                if values.contains(&id) {
                    Determined(id)
                } else {
                    Impossible
                }
            }
            (Candidates(a), Candidates(b)) => {
                Self::candidates(a.intersection(&b).copied().collect())
            }
        }
    }
}

/// Bind `parameter` at `node` given the values of `chosen`. Every value for
/// which the guards hold survives binding. Under `ActorPlace::Free` this
/// includes every value allowed at the end of any walk.
///
/// A condition binds the parameter when it is `RelationTarget` or `LocusOf`
/// with the parameter on one side and, on the other, the actor, a constant, a
/// chosen input, or a local that another condition of the same guard fixes
/// through a `LocusOf` or `RelationTarget` read. Charges one unit per condition
/// read, container visited, indexed source, override scanned and value bound.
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
) -> Result<Binding, Abort<EvaluationError>> {
    let walked = Walked::read(state, node, actor, place, meter)?;
    bind(
        state,
        node,
        schema,
        Chosen::Named(chosen),
        parameter,
        &walked,
        meter,
    )
}

/// Only leading gauge-free guards can rule out a tuple before admission.
/// A later guard could hide an earlier reader error.
/// `chosen` holds the slots before `parameter`, with `None` at payload slots.
pub fn bind_x1_input(
    state: &StateRegistry,
    node: &Node<'_>,
    schema: &AffordanceSchema,
    actor: EntityId,
    chosen: &[Option<EntityId>],
    parameter: &ParameterId,
    meter: &mut Meter,
) -> Result<Binding, Abort<EvaluationError>> {
    let walked = Walked::read(state, node, actor, ActorPlace::AtNode, meter)?;
    bind(
        state,
        node,
        schema,
        Chosen::X1(schema, chosen),
        parameter,
        &walked,
        meter,
    )
}

#[derive(Clone, Copy)]
enum Chosen<'a> {
    Named(&'a [(&'a ParameterId, Option<EntityId>)]),
    X1(&'a AffordanceSchema, &'a [Option<EntityId>]),
}

impl Chosen<'_> {
    fn lookup(self, id: &ParameterId, meter: &mut Meter) -> Result<Option<EntityId>, Exhausted> {
        match self {
            Self::Named(values) => Ok(values.iter().find(|(p, _)| *p == id).and_then(|(_, v)| *v)),
            Self::X1(schema, slots) => {
                meter.charge()?;
                Ok(schema
                    .parameter(id)
                    .and_then(|p| p.input_slot())
                    .and_then(|slot| slots.get(usize::from(slot)))
                    .copied()
                    .flatten())
            }
        }
    }

    fn charge_scan(self, formula: &Formula, meter: &mut Meter) -> Result<(), Exhausted> {
        if matches!(self, Self::X1(..)) {
            meter.charge_n(formula.conditions().len() as u64)?;
        }
        Ok(())
    }
}

fn bind(
    state: &StateRegistry,
    node: &Node<'_>,
    schema: &AffordanceSchema,
    chosen: Chosen<'_>,
    parameter: &ParameterId,
    walked: &Walked,
    meter: &mut Meter,
) -> Result<Binding, Abort<EvaluationError>> {
    let mut bound = Binding::Unconstrained;
    for guard in schema.guards() {
        if matches!(chosen, Chosen::X1(..)) {
            meter.charge()?;
            if guard.formula().reads_gauge() {
                break;
            }
        }
        let binding = bind_in(
            state,
            node,
            guard.formula(),
            chosen,
            parameter,
            walked,
            meter,
        )?;
        bound = bound.intersect(binding);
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
    chosen: Chosen<'_>,
    fixed: &Fixed,
    meter: &mut Meter,
) -> Result<Option<Option<EntityId>>, Exhausted> {
    Ok(match term {
        Term::Actor => Some(Some(actor)),
        Term::Constant(value) => value.as_entity().map(Some),
        Term::Input(id) => chosen.lookup(id, meter)?.map(Some),
        Term::Local(id) => fixed.get(id).copied(),
        Term::Result(_) => None,
    })
}

fn bind_in(
    state: &StateRegistry,
    node: &Node<'_>,
    formula: &Formula,
    chosen: Chosen<'_>,
    parameter: &ParameterId,
    walked: &Walked,
    meter: &mut Meter,
) -> Result<Binding, Abort<EvaluationError>> {
    let fixed = fix_locals(state, node, formula, chosen, walked, meter)?;
    let is_parameter = |term: &Term| matches!(term, Term::Input(id) if id == parameter);
    let mut bound = Binding::Unconstrained;
    chosen.charge_scan(formula, meter)?;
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
        let binding = if is_parameter(source) {
            let Some(target) = known_value(target, walked.actor, chosen, &fixed, meter)? else {
                continue;
            };
            meter.charge()?;
            let mut values = match (target, relation) {
                (None, _) => BTreeSet::new(),
                (Some(target), Some(relation)) => sources(state, node, relation, target, meter)?,
                (Some(target), None) => located_in(state, node, target, meter)?,
            };
            if target.is_some() {
                values.extend(walked.movers(relation));
            }
            meter.charge_n(values.len() as u64)?;
            Binding::candidates(values)
        } else if is_parameter(target) {
            let Some(source) = known_value(source, walked.actor, chosen, &fixed, meter)? else {
                continue;
            };
            if source.is_some_and(|source| walked.moves(source, relation)) {
                continue;
            }
            meter.charge()?;
            let read = match (source, relation) {
                (None, _) => Ok(None),
                (Some(source), Some(relation)) => node
                    .relation_target(state, relation, source)
                    .map_err(Abort::Error),
                (Some(source), None) => node.locus_metered(state, source, meter),
            };
            match read? {
                Some(id) => {
                    meter.charge()?;
                    Binding::Determined(id)
                }
                None => Binding::Impossible,
            }
        } else {
            continue;
        };
        bound = bound.intersect(binding);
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
/// one unit per condition read, container visited, indexed source and override scanned.
pub fn stations(
    state: &StateRegistry,
    node: &Node<'_>,
    schema: &AffordanceSchema,
    actor: EntityId,
    chosen: &[(&ParameterId, Option<EntityId>)],
    meter: &mut Meter,
) -> Result<Option<BTreeSet<EntityId>>, Abort<EvaluationError>> {
    let walked = Walked::read(state, node, actor, ActorPlace::Free, meter)?;
    let chosen = Chosen::Named(chosen);
    let mut stations: Option<BTreeSet<EntityId>> = None;
    for guard in schema.guards() {
        let formula = guard.formula();
        let fixed = fix_locals(state, node, formula, chosen, &walked, meter)?;
        for condition in formula.conditions() {
            let Some(target) = places_actor(condition) else {
                continue;
            };
            let Some(value) = known_value(target, actor, chosen, &fixed, meter)? else {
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
    chosen: Chosen<'_>,
    walked: &Walked,
    meter: &mut Meter,
) -> Result<Fixed, Abort<EvaluationError>> {
    let mut fixed = Fixed::new();
    loop {
        let mut changed = false;
        chosen.charge_scan(formula, meter)?;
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
            let known = known_value(entity, walked.actor, chosen, &fixed, meter)?.flatten();
            let Some(entity) = known.filter(|&entity| !walked.moves(entity, relation)) else {
                continue;
            };
            meter.charge()?;
            let read = match relation {
                None => node.locus_metered(state, entity, meter),
                Some(relation) => node
                    .relation_target(state, relation, entity)
                    .map_err(Abort::Error),
            };
            fixed.insert(local.clone(), read?);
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
    meter: &mut Meter,
) -> Result<BTreeSet<EntityId>, Abort<EvaluationError>> {
    if !state.has_relation(relation) {
        return Err(Abort::Error(EvaluationError::UnknownRelation(
            relation.clone(),
        )));
    }
    let sources = node
        .sources_by_tag(relation, target, meter)
        .map_err(|error| match error {
            Abort::Exhausted => Abort::Exhausted,
            Abort::Error(_) => Abort::Error(EvaluationError::UnknownRelation(relation.clone())),
        })?;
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
        for entity in sources(state, node, &containment, container, meter)? {
            if !node.marked(entity) {
                pending.push(entity);
            }
            located.insert(entity);
        }
    }
    Ok(located)
}

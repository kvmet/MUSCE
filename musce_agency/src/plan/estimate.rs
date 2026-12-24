//! D4.10.2's delete relaxation: the relevant groundings of the admitted
//! schemas, the atoms their guards and the goal read, the achiever table, and
//! each node's costs, from which the estimator answers D4.10.1's four
//! questions.

use std::borrow::Borrow;
use std::collections::{HashMap, HashSet};

use musce_action::Abort;
use musce_action::Meter;
use musce_action::schema::{
    Action, AffordanceId, AffordanceSchema, ComponentId, Condition, Effect, Formula,
    OptionalEntity, ParameterId, RelationId, Term, Value,
};
use musce_action::state::{ComponentKind, Node, WitnessDomain};
use musce_core::{Containment, Controls, EntityId, Focus, Relation};

use super::{PlanArgument, PlanError, Planned, PlannedAction, Query, admitted, evaluation};
use crate::goal::goal_schema;

mod prefix;
mod relevant;

pub(super) use prefix::Filter;

/// The estimate of a node from which no route reaches the goal in time.
pub(super) const INF: u64 = u64::MAX;

/// A term under a grounding: a named identity, or `*`, which stands for every
/// named identity (D4.10.2's named terms).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ground {
    Named(EntityId),
    Unnamed,
}

impl Ground {
    fn covers(self, entity: EntityId) -> bool {
        match self {
            Ground::Named(named) => named == entity,
            Ground::Unnamed => true,
        }
    }
}

/// A term of a schema before grounding: an input slot, a term named under
/// every grounding, or one unnamed under every grounding.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Lifted {
    Slot(usize),
    Named(EntityId),
    Unnamed,
}

/// What an atom reads, in the terms of the achiever table's columns.
#[derive(Clone, PartialEq, Eq)]
enum Form {
    /// `ComponentPresent` of an ordinary component.
    Component {
        entity: EntityId,
        component: ComponentId,
        present: bool,
    },
    /// `Exists(entity, false)`.
    Gone(EntityId),
    /// A relation's target, read directly or through its link component.
    Relation {
        source: EntityId,
        relation: RelationId,
        read: Read,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Read {
    Is(EntityId),
    IsNot,
    /// The link component is present.
    Set,
    /// `IsUnset`, or the link component absent.
    Unset,
}

struct Atom {
    /// The grounded condition, alone, so the engine's evaluator reads it.
    formula: Formula,
    /// `None` for a `Distinct` over one identity, which never holds.
    form: Option<Form>,
}

/// A condition under a grounding that is not free.
enum Grounded {
    /// A `Distinct` over one identity.
    Never,
    Atom(Condition, Form),
}

/// One row of the achiever table for one effect, over terms of type `T`:
/// resolved for one grounding, or lifted for the whole schema.
enum Row<T> {
    None,
    Component {
        subject: T,
        component: ComponentId,
        present: bool,
    },
    Set {
        subject: T,
        relation: RelationId,
        target: T,
    },
    Clear {
        subject: T,
        relation: RelationId,
    },
    /// `Destroy` and `RemoveComponent(Id)`: a destruction root's closure can
    /// remove any identity and repair any relation target (C-D2.4).
    Destruction,
}

impl Row<Ground> {
    fn gives(&self, form: &Form, focus: &RelationId, controls: &RelationId) -> bool {
        match (self, form) {
            (Row::None, _) => false,
            (Row::Destruction, form) => !matches!(form, Form::Component { present: true, .. }),
            (
                Row::Component {
                    subject,
                    component,
                    present,
                },
                Form::Component {
                    entity,
                    component: read,
                    present: wanted,
                },
            ) => subject.covers(*entity) && component == read && present == wanted,
            (Row::Component { .. }, _) => false,
            (
                Row::Set {
                    subject,
                    relation,
                    target,
                },
                Form::Relation {
                    source,
                    relation: read,
                    read: wanted,
                },
            ) => {
                (subject.covers(*source)
                    && relation == read
                    && match wanted {
                        Read::Is(entity) => target.covers(*entity),
                        Read::IsNot | Read::Set => true,
                        Read::Unset => false,
                    })
                    || (relation == controls && clears_focus(form, focus))
            }
            (
                Row::Clear { subject, relation },
                Form::Relation {
                    source,
                    relation: read,
                    read: wanted,
                },
            ) => {
                (subject.covers(*source)
                    && relation == read
                    && matches!(wanted, Read::Unset | Read::IsNot))
                    || (relation == controls && clears_focus(form, focus))
            }
            (Row::Set { .. } | Row::Clear { .. }, _) => false,
        }
    }
}

/// Focus cleanup (C-D2.9) clears any Focus edge the repaired Controls graph
/// stops supporting, on any source, so every Controls row gives these atoms.
fn clears_focus(form: &Form, focus: &RelationId) -> bool {
    matches!(form, Form::Relation { relation, read: Read::Unset | Read::IsNot, .. } if relation == focus)
}

/// The atoms by the slot they read: an effect examines only the atoms of the
/// slots its row writes, so the table's work follows the atoms it gives.
struct Slots {
    component: HashMap<(EntityId, ComponentId, bool), Vec<usize>>,
    any_component: HashMap<(ComponentId, bool), Vec<usize>>,
    relation: HashMap<(EntityId, RelationId), Vec<usize>>,
    any_relation: HashMap<RelationId, Vec<usize>>,
    destruction: Vec<usize>,
}

impl Slots {
    fn new(atoms: &[Atom]) -> Self {
        let mut slots = Slots {
            component: HashMap::new(),
            any_component: HashMap::new(),
            relation: HashMap::new(),
            any_relation: HashMap::new(),
            destruction: Vec::new(),
        };
        for (at, atom) in atoms.iter().enumerate() {
            let Some(form) = &atom.form else { continue };
            match form {
                Form::Component {
                    entity,
                    component,
                    present,
                } => {
                    let key = (component.clone(), *present);
                    slots
                        .component
                        .entry((*entity, key.0.clone(), key.1))
                        .or_default()
                        .push(at);
                    slots.any_component.entry(key).or_default().push(at);
                    if !present {
                        slots.destruction.push(at);
                    }
                }
                Form::Gone(_) => slots.destruction.push(at),
                Form::Relation {
                    source, relation, ..
                } => {
                    slots
                        .relation
                        .entry((*source, relation.clone()))
                        .or_default()
                        .push(at);
                    slots
                        .any_relation
                        .entry(relation.clone())
                        .or_default()
                        .push(at);
                    slots.destruction.push(at);
                }
            }
        }
        slots
    }

    /// Every atom `row` can give, and possibly others of the same slots.
    fn candidates<'s>(
        &'s self,
        row: &Row<Ground>,
        controls: &RelationId,
        focus: &RelationId,
    ) -> impl Iterator<Item = &'s usize> {
        const NONE: &[usize] = &[];
        let found = |list: Option<&'s Vec<usize>>| list.map_or(NONE, Vec::as_slice);
        let (first, focus_atoms): (&[usize], &[usize]) = match row {
            Row::None => (NONE, NONE),
            Row::Destruction => (&self.destruction, NONE),
            Row::Component {
                subject,
                component,
                present,
            } => (
                match subject {
                    Ground::Named(entity) => {
                        found(self.component.get(&(*entity, component.clone(), *present)))
                    }
                    Ground::Unnamed => {
                        found(self.any_component.get(&(component.clone(), *present)))
                    }
                },
                NONE,
            ),
            Row::Set {
                subject, relation, ..
            }
            | Row::Clear { subject, relation } => (
                match subject {
                    Ground::Named(entity) => found(self.relation.get(&(*entity, relation.clone()))),
                    Ground::Unnamed => found(self.any_relation.get(relation)),
                },
                if relation == controls {
                    found(self.any_relation.get(focus))
                } else {
                    NONE
                },
            ),
        };
        first.iter().chain(focus_atoms)
    }
}

struct Grounding {
    needs: Vec<usize>,
    gives: Vec<usize>,
}

/// One grounding before its `gives` is computed: its schema, its slot values
/// (`None` for `*`), and its needs.
struct Pending<'r> {
    schema: &'r AffordanceSchema,
    slots: Vec<Option<EntityId>>,
    needs: Vec<usize>,
}

/// The relaxation of one query, built once (D4.9's `build_table`).
pub(super) struct Table {
    atoms: Vec<Atom>,
    /// Each atom by its grounded condition.
    seen: HashMap<Condition, usize>,
    groundings: Vec<Grounding>,
    /// The goal's alternatives, each the atoms of one witness assignment.
    goal: Vec<Vec<usize>>,
    /// Each grounding by affordance and slot values, `None` for `*`.
    index: HashMap<(AffordanceId, Vec<Option<EntityId>>), usize>,
    /// Each admitted schema's guard conditions by the prefix that decides them.
    prefixes: HashMap<AffordanceId, prefix::Prefixes>,
    reader: AffordanceSchema,
    read: Action,
}

/// One node's estimator answers (D4.10.1).
pub(super) struct Estimate {
    pub(super) dead: bool,
    pub(super) key: u64,
    holds: Vec<bool>,
    helpful: Vec<bool>,
    /// The truth at this node of each filter atom read so far (`Filter`).
    tested: Vec<Option<bool>>,
}

impl Table {
    /// The grounding `g(a)` of a label candidate, when it is relevant: each
    /// Known argument kept, each result reference mapped to `*`.
    fn grounding(&self, planned: &PlannedAction) -> Option<usize> {
        let slots = planned
            .inputs
            .iter()
            .map(|argument| match argument {
                PlanArgument::Known(entity) => Some(*entity),
                PlanArgument::ResultRef { .. } => None,
            })
            .collect();
        self.index
            .get(&(planned.affordance.clone(), slots))
            .copied()
    }
}

impl Estimate {
    /// Whether `planned`'s grounding is relevant and helpful at this node.
    pub(super) fn helpful(&self, table: &Table, planned: &PlannedAction) -> bool {
        table
            .grounding(planned)
            .is_some_and(|grounding| self.helpful[grounding])
    }
}

#[derive(Default)]
struct Builder {
    atoms: Vec<Atom>,
    seen: HashMap<Condition, usize>,
    never: Option<usize>,
}

impl Builder {
    fn intern(&mut self, grounded: Grounded) -> usize {
        match grounded {
            Grounded::Never => *self.never.get_or_insert_with(|| {
                self.atoms.push(Atom {
                    formula: Formula::default(),
                    form: None,
                });
                self.atoms.len() - 1
            }),
            Grounded::Atom(condition, form) => {
                if let Some(&atom) = self.seen.get(&condition) {
                    return atom;
                }
                self.atoms.push(Atom {
                    formula: Formula::all(vec![condition.clone()]),
                    form: Some(form),
                });
                let atom = self.atoms.len() - 1;
                self.seen.insert(condition, atom);
                atom
            }
        }
    }
}

fn named(entity: EntityId) -> Term {
    Term::Constant(Value::Entity(entity))
}

fn link_relation(tag: &str) -> RelationId {
    RelationId::new(tag).expect("a registered link tag is a valid id")
}

/// `schema`'s inputs in slot order.
fn slot_inputs(schema: &AffordanceSchema) -> Vec<&ParameterId> {
    let mut inputs: Vec<_> = schema.inputs().collect();
    inputs.sort_by_key(|parameter| parameter.input_slot());
    inputs.into_iter().map(|parameter| parameter.id()).collect()
}

impl Query<'_> {
    fn kind(&self, component: &ComponentId) -> Planned<ComponentKind> {
        self.registry
            .state()
            .component_kind(component)
            .map_err(|error| Abort::Error(PlanError::Evaluation(error)))
    }

    /// Whether any admitted schema declares a result, which gives every slot
    /// the unnamed value `*`.
    fn unnamed(&self) -> bool {
        let state = self.registry.state();
        self.registry
            .schemas()
            .filter(|schema| admitted(state, schema, self.policy))
            .any(|schema| schema.results().next().is_some())
    }

    /// Each slot's values: its Known values, then `*` when `unnamed`. `None`
    /// when a slot has no value, so the schema has no grounding.
    fn slot_values(
        &self,
        schema: &AffordanceSchema,
        inputs: &[&ParameterId],
        unnamed: bool,
    ) -> Option<Vec<Vec<Option<EntityId>>>> {
        let values: Vec<Vec<Option<EntityId>>> = inputs
            .iter()
            .map(|&input| {
                self.known
                    .get(&(schema.id().clone(), input.clone()))
                    .into_iter()
                    .flatten()
                    .map(|&entity| Some(entity))
                    .chain(unnamed.then_some(None))
                    .collect()
            })
            .collect();
        (!values.iter().any(Vec::is_empty)).then_some(values)
    }

    /// A schema term before grounding (`inputs` in slot order).
    fn lift(&self, term: &Term, inputs: &[impl Borrow<ParameterId>]) -> Lifted {
        match term {
            Term::Actor => Lifted::Named(self.actor),
            Term::Constant(Value::Entity(entity)) => Lifted::Named(*entity),
            Term::Input(id) => inputs
                .iter()
                .position(|input| input.borrow() == id)
                .map_or(Lifted::Unnamed, Lifted::Slot),
            Term::Constant(_) | Term::Result(_) | Term::Local(_) => Lifted::Unnamed,
        }
    }

    /// A term under the grounding that gives each slot `slots`'s value.
    fn name(&self, term: &Term, inputs: &[&ParameterId], slots: &[Option<EntityId>]) -> Ground {
        match self.lift(term, inputs) {
            Lifted::Slot(slot) => slots[slot].map_or(Ground::Unnamed, Ground::Named),
            Lifted::Named(entity) => Ground::Named(entity),
            Lifted::Unnamed => Ground::Unnamed,
        }
    }

    /// Whether `source`'s slot in the relation stored under `tag` is the
    /// actor's containment, which D4.10.2 leaves free.
    fn actor_containment(&self, source: EntityId, tag: &str) -> bool {
        source == self.actor && tag == Containment::TARGET_TAG
    }

    /// The atom `condition` grounds to, or `None` when it is free.
    fn ground_condition(
        &self,
        condition: &Condition,
        name: &impl Fn(&Term) -> Ground,
    ) -> Planned<Option<Grounded>> {
        Ok(Some(match condition {
            Condition::ComponentPresent {
                entity,
                component,
                present,
            } => {
                let Ground::Named(entity) = name(entity) else {
                    return Ok(None);
                };
                let form = match self.kind(component)? {
                    ComponentKind::Identity => return Ok(None),
                    ComponentKind::RelationLink(tag) if self.actor_containment(entity, tag) => {
                        return Ok(None);
                    }
                    ComponentKind::RelationLink(tag) => Form::Relation {
                        source: entity,
                        relation: link_relation(tag),
                        read: if *present { Read::Set } else { Read::Unset },
                    },
                    ComponentKind::Stored => Form::Component {
                        entity,
                        component: component.clone(),
                        present: *present,
                    },
                };
                let ground = Condition::ComponentPresent {
                    entity: named(entity),
                    component: component.clone(),
                    present: *present,
                };
                Grounded::Atom(ground, form)
            }
            Condition::RelationTarget {
                source,
                relation,
                target,
            } => {
                let Ground::Named(source) = name(source) else {
                    return Ok(None);
                };
                if self.actor_containment(source, relation.as_str()) {
                    return Ok(None);
                }
                let (read, target) = match target {
                    OptionalEntity::IsUnset => (Read::Unset, OptionalEntity::IsUnset),
                    OptionalEntity::Is(term) | OptionalEntity::IsNot(term) => {
                        let Ground::Named(entity) = name(term) else {
                            return Ok(None);
                        };
                        match target {
                            OptionalEntity::Is(_) => {
                                (Read::Is(entity), OptionalEntity::Is(named(entity)))
                            }
                            _ => (Read::IsNot, OptionalEntity::IsNot(named(entity))),
                        }
                    }
                };
                let ground = Condition::RelationTarget {
                    source: named(source),
                    relation: relation.clone(),
                    target,
                };
                let form = Form::Relation {
                    source,
                    relation: relation.clone(),
                    read,
                };
                Grounded::Atom(ground, form)
            }
            Condition::Exists {
                entity,
                exists: false,
            } => {
                let Ground::Named(entity) = name(entity) else {
                    return Ok(None);
                };
                let ground = Condition::Exists {
                    entity: named(entity),
                    exists: false,
                };
                Grounded::Atom(ground, Form::Gone(entity))
            }
            Condition::Distinct { left, right } => match (name(left), name(right)) {
                (Ground::Named(left), Ground::Named(right)) if left == right => Grounded::Never,
                _ => return Ok(None),
            },
            Condition::Exists { exists: true, .. }
            | Condition::LocusOf { .. }
            | Condition::Gauge { .. } => return Ok(None),
        }))
    }

    fn row<T: Copy>(
        &self,
        effect: &Effect,
        name: &impl Fn(&Term) -> T,
        unnamed: T,
    ) -> Planned<Row<T>> {
        Ok(match effect {
            Effect::SetComponent { entity, component } => match self.kind(component)? {
                ComponentKind::Stored => Row::Component {
                    subject: name(entity),
                    component: component.clone(),
                    present: true,
                },
                ComponentKind::RelationLink(tag) => Row::Set {
                    subject: name(entity),
                    relation: link_relation(tag),
                    target: unnamed,
                },
                ComponentKind::Identity => Row::None,
            },
            Effect::RemoveComponent { entity, component } => match self.kind(component)? {
                ComponentKind::Stored => Row::Component {
                    subject: name(entity),
                    component: component.clone(),
                    present: false,
                },
                ComponentKind::RelationLink(tag) => Row::Clear {
                    subject: name(entity),
                    relation: link_relation(tag),
                },
                ComponentKind::Identity => Row::Destruction,
            },
            Effect::SetRelation {
                source,
                relation,
                target,
            } => Row::Set {
                subject: name(source),
                relation: relation.clone(),
                target: name(target),
            },
            Effect::ClearRelation { source, relation } => Row::Clear {
                subject: name(source),
                relation: relation.clone(),
            },
            Effect::Destroy { .. } => Row::Destruction,
            Effect::SetLocus { .. } | Effect::ClearLocus { .. } | Effect::Create { .. } => {
                Row::None
            }
            Effect::ShiftGauge { .. } | Effect::SetGauge { .. } | Effect::ClearGauge { .. } => {
                unreachable!("admission excludes gauge effects")
            }
        })
    }

    /// The needs of `schema` under `slots`, charging one unit per condition.
    fn needs(
        &self,
        builder: &mut Builder,
        schema: &AffordanceSchema,
        inputs: &[&ParameterId],
        slots: &[Option<EntityId>],
        meter: &mut Meter,
    ) -> Planned<Vec<usize>> {
        let name = |term: &Term| self.name(term, inputs, slots);
        let mut needs = Vec::new();
        for guard in schema.guards() {
            for condition in guard.formula().conditions() {
                meter.charge()?;
                if let Some(grounded) = self.ground_condition(condition, &name)? {
                    needs.push(builder.intern(grounded));
                }
            }
        }
        Ok(needs)
    }

    /// The goal's alternatives: under a `LiveKnown` domain, one for each
    /// assignment of the goal's locals to the domain's distinct members, in
    /// domain order, each local named; otherwise one, with each local unnamed.
    /// Charge for each assignment even when the goal has no conditions.
    fn goal_alternatives(
        &self,
        builder: &mut Builder,
        meter: &mut Meter,
    ) -> Planned<Vec<Vec<usize>>> {
        let locals = self.goal.locals();
        let values: Vec<Option<EntityId>> = match self.witness {
            WitnessDomain::LiveKnown(known) => {
                let mut seen = HashSet::new();
                known
                    .iter()
                    .copied()
                    .filter(|&entity| seen.insert(entity))
                    .map(Some)
                    .collect()
            }
            WitnessDomain::Live => vec![None],
        };
        let values = vec![values; locals.len()];
        let mut alternatives = Vec::new();
        if values.iter().any(Vec::is_empty) {
            return Ok(alternatives);
        }
        let mut choice = vec![0usize; locals.len()];
        loop {
            meter.charge()?;
            let name = |term: &Term| match term {
                Term::Local(id) => locals
                    .iter()
                    .position(|local| local.id() == id)
                    .and_then(|at| values[at][choice[at]])
                    .map_or(Ground::Unnamed, Ground::Named),
                _ => self.name(term, &[], &[]),
            };
            let mut atoms = Vec::new();
            for condition in self.goal.conditions() {
                meter.charge()?;
                if let Some(grounded) = self.ground_condition(condition, &name)? {
                    atoms.push(builder.intern(grounded));
                }
            }
            atoms.sort_unstable();
            atoms.dedup();
            alternatives.push(atoms);
            if !super::advance(&mut choice, &values) {
                break;
            }
        }
        Ok(alternatives)
    }

    /// The table over `grounded`, in table order, with each grounding's
    /// `gives` among `builder`'s atoms. Charges one unit per effect scanned
    /// and per atom an effect examines.
    fn finish(
        &self,
        builder: Builder,
        grounded: Vec<Pending<'_>>,
        goal: Vec<Vec<usize>>,
        meter: &mut Meter,
    ) -> Planned<Table> {
        let focus = link_relation(Focus::TARGET_TAG);
        let controls = link_relation(Controls::TARGET_TAG);
        let slots_index = Slots::new(&builder.atoms);
        let mut groundings = Vec::with_capacity(grounded.len());
        let mut index = HashMap::new();
        for Pending {
            schema,
            slots,
            needs,
        } in grounded
        {
            let inputs = slot_inputs(schema);
            let name = |term: &Term| self.name(term, &inputs, &slots);
            let mut gives = Vec::new();
            for effect in &schema.contract().guarantees.effects {
                meter.charge()?;
                let row = self.row(effect, &name, Ground::Unnamed)?;
                for &at in slots_index.candidates(&row, &controls, &focus) {
                    meter.charge()?;
                    let form = builder.atoms[at]
                        .form
                        .as_ref()
                        .expect("indexed atoms have a form");
                    if row.gives(form, &focus, &controls) {
                        gives.push(at);
                    }
                }
            }
            gives.sort_unstable();
            gives.dedup();
            index.insert((schema.id().clone(), slots), groundings.len());
            groundings.push(Grounding { needs, gives });
        }
        let reader = goal_schema();
        let read = Action::new(reader.id().clone(), self.actor, Vec::new());
        Ok(Table {
            atoms: builder.atoms,
            seen: builder.seen,
            groundings,
            goal,
            index,
            prefixes: self.prefixes(meter)?,
            reader,
            read,
        })
    }

    /// The full computation's table: every grounding of every admitted
    /// schema, in table order, and every atom their needs and the goal read.
    /// The relevant table gives the same answers (T4.8, Lemma D).
    #[cfg(test)]
    pub(super) fn table_full(&self, meter: &mut Meter) -> Planned<Table> {
        let state = self.registry.state();
        let unnamed = self.unnamed();
        let mut builder = Builder::default();
        let mut grounded = Vec::new();
        for schema in self.registry.schemas() {
            meter.charge()?;
            if !admitted(state, schema, self.policy) {
                continue;
            }
            let inputs = slot_inputs(schema);
            let Some(values) = self.slot_values(schema, &inputs, unnamed) else {
                continue;
            };
            let mut choice = vec![0usize; values.len()];
            loop {
                meter.charge()?;
                let slots: Vec<Option<EntityId>> = choice
                    .iter()
                    .zip(&values)
                    .map(|(&at, options)| options[at])
                    .collect();
                let needs = self.needs(&mut builder, schema, &inputs, &slots, meter)?;
                grounded.push(Pending {
                    schema,
                    slots,
                    needs,
                });
                if !super::advance(&mut choice, &values) {
                    break;
                }
            }
        }
        let goal = self.goal_alternatives(&mut builder, meter)?;
        self.finish(builder, grounded, goal, meter)
    }

    /// D4.10.2's costs at `node` with `remaining` steps left, and the
    /// estimator's answers from them.
    pub(super) fn estimate(
        &self,
        table: &Table,
        node: &Node<'_>,
        remaining: usize,
        meter: &mut Meter,
    ) -> Planned<Estimate> {
        let mut holds = Vec::with_capacity(table.atoms.len());
        for atom in &table.atoms {
            holds.push(match atom.form {
                None => false,
                Some(_) => self
                    .registry
                    .state()
                    .evaluate_metered(
                        &atom.formula,
                        &table.reader,
                        &table.read,
                        None,
                        node,
                        self.witness,
                        meter,
                    )
                    .map_err(evaluation)?,
            });
        }
        let mut max: Vec<u64> = holds.iter().map(|&h| if h { 0 } else { INF }).collect();
        let mut add = max.clone();
        // Every grounding tied at each atom's least `add`.
        let mut achievers: Vec<Vec<usize>> = vec![Vec::new(); table.atoms.len()];
        for _ in 0..remaining {
            let mut changed = false;
            for (at, grounding) in table.groundings.iter().enumerate() {
                meter.charge()?;
                if grounding.needs.iter().any(|&need| max[need] == INF) {
                    continue;
                }
                let m = 1 + grounding
                    .needs
                    .iter()
                    .map(|&need| max[need])
                    .max()
                    .unwrap_or(0);
                // Saturates: the key orders the search and never decides
                // whether a route is found (D4.10.1).
                let s = grounding
                    .needs
                    .iter()
                    .fold(1u64, |sum, &need| sum.saturating_add(add[need]));
                for &atom in &grounding.gives {
                    let mut lowered = false;
                    if m < max[atom] {
                        max[atom] = m;
                        lowered = true;
                    }
                    if s < add[atom] {
                        add[atom] = s;
                        achievers[atom] = vec![at];
                        lowered = true;
                    } else if s == add[atom] && s != INF && !achievers[atom].contains(&at) {
                        meter.charge()?;
                        achievers[atom].push(at);
                    }
                    if lowered {
                        meter.charge()?;
                        changed = true;
                    }
                }
            }
            if !changed {
                break;
            }
        }
        // The best alternatives: least `h_add` among those whose atoms all
        // have a finite `max`.
        let mut best: Option<(u64, Vec<&Vec<usize>>)> = None;
        for alternative in &table.goal {
            meter.charge()?;
            if alternative.iter().any(|&atom| max[atom] == INF) {
                continue;
            }
            // Saturates: the key orders the search and never decides
            // whether a route is found (D4.10.1).
            let key = alternative
                .iter()
                .fold(0u64, |sum, &atom| sum.saturating_add(add[atom]));
            match &mut best {
                Some((least, tied)) if key == *least => tied.push(alternative),
                Some((least, _)) if key > *least => {}
                _ => best = Some((key, vec![alternative])),
            }
        }
        let mut helpful = vec![false; table.groundings.len()];
        let Some((key, tied)) = best else {
            return Ok(Estimate {
                dead: true,
                key: INF,
                holds,
                helpful,
                tested: Vec::new(),
            });
        };
        let mut reached = vec![false; table.groundings.len()];
        let mut visited = vec![false; table.atoms.len()];
        let mut pending: Vec<usize> = tied.into_iter().flatten().copied().collect();
        while let Some(atom) = pending.pop() {
            // A saturated `add` recorded no achiever: no `s` fell below it.
            if add[atom] == 0 || add[atom] == INF || std::mem::replace(&mut visited[atom], true) {
                continue;
            }
            assert!(
                !achievers[atom].is_empty(),
                "an atom with a finite positive add has an achiever"
            );
            for &at in &achievers[atom] {
                if !std::mem::replace(&mut reached[at], true) {
                    pending.extend(&table.groundings[at].needs);
                }
            }
        }
        for (at, grounding) in table.groundings.iter().enumerate() {
            helpful[at] = reached[at] && grounding.needs.iter().all(|&need| holds[need]);
        }
        Ok(Estimate {
            dead: false,
            key,
            holds,
            helpful,
            tested: Vec::new(),
        })
    }
}

#[cfg(test)]
pub(super) mod oracle {
    //! The relevant set by its definition, over the full table, for the
    //! differential tests.

    use std::collections::HashSet;

    use super::*;

    /// A grounding by affordance and slot values, `None` for `*`.
    pub(in crate::plan) type Key = (AffordanceId, Vec<Option<EntityId>>);

    impl Estimate {
        /// `rejects(x, a)` read from a full table, whose groundings include
        /// every candidate's: `g(a)` needs an atom that does not hold here.
        pub(in crate::plan) fn rejects_by_table(
            &self,
            table: &Table,
            planned: &PlannedAction,
        ) -> bool {
            let at = table
                .grounding(planned)
                .expect("a full table grounds every candidate");
            table.groundings[at]
                .needs
                .iter()
                .any(|&atom| !self.holds[atom])
        }
    }

    impl Table {
        /// D4.10.2's definition, over a full table: the least set holding
        /// every grounding whose `gives` meets the goal atoms or the needs of
        /// a member, and the grounded conditions of its atoms.
        pub(in crate::plan) fn closure(&self) -> (HashSet<Key>, HashSet<Option<Condition>>) {
            let mut atoms: HashSet<usize> = self.goal.iter().flatten().copied().collect();
            let mut relevant = vec![false; self.groundings.len()];
            let mut changed = true;
            while changed {
                changed = false;
                for (at, grounding) in self.groundings.iter().enumerate() {
                    if !relevant[at] && grounding.gives.iter().any(|atom| atoms.contains(atom)) {
                        relevant[at] = true;
                        atoms.extend(&grounding.needs);
                        changed = true;
                    }
                }
            }
            let keys = self
                .index
                .iter()
                .filter(|&(_, &at)| relevant[at])
                .map(|(key, _)| key.clone())
                .collect();
            (
                keys,
                atoms.into_iter().map(|at| self.condition(at)).collect(),
            )
        }

        /// This table's groundings and the grounded conditions of its atoms.
        pub(in crate::plan) fn contents(&self) -> (HashSet<Key>, HashSet<Option<Condition>>) {
            let keys = self.index.keys().cloned().collect();
            let atoms = (0..self.atoms.len()).map(|at| self.condition(at)).collect();
            (keys, atoms)
        }

        /// The groundings in table order.
        pub(in crate::plan) fn order(&self) -> Vec<Key> {
            let mut keys: Vec<(&Key, usize)> =
                self.index.iter().map(|(key, &at)| (key, at)).collect();
            keys.sort_by_key(|&(_, at)| at);
            keys.into_iter().map(|(key, _)| key.clone()).collect()
        }

        /// `None` for the never atom.
        fn condition(&self, at: usize) -> Option<Condition> {
            self.seen
                .iter()
                .find(|&(_, &atom)| atom == at)
                .map(|(condition, _)| condition.clone())
        }
    }
}

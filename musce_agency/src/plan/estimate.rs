//! D4.10.2's delete relaxation: the groundings of the admitted schemas, the
//! atoms their guards and the goal read, the achiever table, and each node's
//! costs, from which the estimator answers D4.10.1's four questions.

use std::collections::HashMap;

use musce_action::Abort;
use musce_action::Meter;
use musce_action::schema::{
    AffordanceId, AffordanceSchema, ComponentId, Condition, Effect, Formula, GroundAction,
    OptionalEntity, ParameterId, RelationId, Term, Value,
};
use musce_action::state::{ComponentKind, Node};
use musce_core::{Controls, EntityId, Focus, Relation};

use super::{PlanArgument, PlanError, Planned, PlannedAction, Query, admitted, evaluation};
use crate::goal::goal_schema;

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

/// One row of the achiever table, resolved for one effect of one grounding.
enum Row {
    None,
    Component {
        subject: Ground,
        component: ComponentId,
        present: bool,
    },
    Set {
        subject: Ground,
        relation: RelationId,
        target: Ground,
    },
    Clear {
        subject: Ground,
        relation: RelationId,
    },
    /// `Destroy` and `RemoveComponent(Id)`: a destruction root's closure can
    /// remove any identity and repair any relation target (C-D2.4).
    Destruction,
}

impl Row {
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
        row: &Row,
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

/// The relaxation of one query, built once (D4.9's `build_table`).
pub(super) struct Table {
    atoms: Vec<Atom>,
    groundings: Vec<Grounding>,
    goal: Vec<usize>,
    /// Each grounding by affordance and slot values, `None` for `*`.
    index: HashMap<(AffordanceId, Vec<Option<EntityId>>), usize>,
    reader: AffordanceSchema,
    read: GroundAction,
}

/// One node's estimator answers (D4.10.1).
pub(super) struct Estimate {
    pub(super) dead: bool,
    pub(super) key: u64,
    holds: Vec<bool>,
    helpful: Vec<bool>,
}

impl Table {
    /// The grounding `g(a)` of a label candidate: each Known argument kept,
    /// each result reference mapped to `*`.
    fn grounding(&self, planned: &PlannedAction) -> usize {
        let slots = planned
            .inputs
            .iter()
            .map(|argument| match argument {
                PlanArgument::Known(entity) => Some(*entity),
                PlanArgument::ResultRef { .. } => None,
            })
            .collect();
        *self
            .index
            .get(&(planned.affordance.clone(), slots))
            .expect("every label candidate has a grounding (D4.10.2)")
    }
}

impl Estimate {
    /// E2's filter: `g(a)` needs an atom that does not hold at the node. A
    /// grounding excluded by a never atom needs an atom that holds nowhere.
    pub(super) fn rejects(&self, table: &Table, planned: &PlannedAction) -> bool {
        let grounding = &table.groundings[table.grounding(planned)];
        grounding.needs.iter().any(|&atom| !self.holds[atom])
    }

    pub(super) fn helpful(&self, table: &Table, planned: &PlannedAction) -> bool {
        self.helpful[table.grounding(planned)]
    }
}

struct Builder {
    atoms: Vec<Atom>,
    seen: HashMap<Condition, usize>,
    never: Option<usize>,
}

impl Builder {
    fn never(&mut self) -> usize {
        if let Some(atom) = self.never {
            return atom;
        }
        self.atoms.push(Atom {
            formula: Formula::default(),
            form: None,
        });
        let atom = self.atoms.len() - 1;
        self.never = Some(atom);
        atom
    }

    fn atom(&mut self, condition: Condition, form: Form) -> usize {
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

fn named(entity: EntityId) -> Term {
    Term::Constant(Value::Entity(entity))
}

fn link_relation(tag: &str) -> RelationId {
    RelationId::new(tag).expect("a registered link tag is a valid id")
}

impl Query<'_> {
    fn kind(&self, component: &ComponentId) -> Planned<ComponentKind> {
        self.registry
            .state()
            .component_kind(component)
            .map_err(|error| Abort::Error(PlanError::Evaluation(error)))
    }

    /// The atom `condition` grounds to, or `None` when it is free.
    fn ground_condition(
        &self,
        builder: &mut Builder,
        condition: &Condition,
        name: &impl Fn(&Term) -> Ground,
    ) -> Planned<Option<usize>> {
        let atom = match condition {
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
                builder.atom(ground, form)
            }
            Condition::RelationTarget {
                source,
                relation,
                target,
            } => {
                let Ground::Named(source) = name(source) else {
                    return Ok(None);
                };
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
                builder.atom(ground, form)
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
                builder.atom(ground, Form::Gone(entity))
            }
            Condition::Distinct { left, right } => match (name(left), name(right)) {
                (Ground::Named(left), Ground::Named(right)) if left == right => builder.never(),
                _ => return Ok(None),
            },
            Condition::Exists { exists: true, .. }
            | Condition::LocusOf { .. }
            | Condition::GaugeAtLeast { .. }
            | Condition::GaugeAtMost { .. } => return Ok(None),
        };
        Ok(Some(atom))
    }

    fn row(&self, effect: &Effect, name: &impl Fn(&Term) -> Ground) -> Planned<Row> {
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
                    target: Ground::Unnamed,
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
            Effect::ShiftGauge { .. } => unreachable!("admission excludes gauge effects"),
        })
    }

    /// D4.10.2's table. Charges one unit per schema walked, per grounding,
    /// per condition grounded, per effect scanned, and per atom an effect
    /// examines.
    pub(super) fn table(&self, meter: &mut Meter) -> Planned<Table> {
        let state = self.registry.state();
        let unnamed = self
            .registry
            .schemas()
            .filter(|schema| admitted(state, schema, self.policy))
            .any(|schema| schema.results().next().is_some());
        let mut builder = Builder {
            atoms: Vec::new(),
            seen: HashMap::new(),
            never: None,
        };
        let mut grounded = Vec::new();
        for schema in self.registry.schemas() {
            meter.charge()?;
            if !admitted(state, schema, self.policy) {
                continue;
            }
            let mut inputs: Vec<_> = schema.inputs().collect();
            inputs.sort_by_key(|parameter| parameter.slot());
            let candidates: Vec<Vec<Option<EntityId>>> = inputs
                .iter()
                .map(|parameter| {
                    self.known
                        .get(&(schema.id().clone(), parameter.id().clone()))
                        .into_iter()
                        .flatten()
                        .map(|&entity| Some(entity))
                        .chain(unnamed.then_some(None))
                        .collect()
                })
                .collect();
            if candidates.iter().any(Vec::is_empty) {
                continue;
            }
            let mut choice = vec![0usize; candidates.len()];
            loop {
                meter.charge()?;
                let slots: Vec<Option<EntityId>> = choice
                    .iter()
                    .zip(&candidates)
                    .map(|(&at, options)| options[at])
                    .collect();
                let bound: HashMap<&ParameterId, Option<EntityId>> = inputs
                    .iter()
                    .map(|parameter| parameter.id())
                    .zip(slots.iter().copied())
                    .collect();
                let name = self.namer(&bound);
                let mut needs = Vec::new();
                for guard in schema.guards() {
                    for condition in guard.formula().conditions() {
                        meter.charge()?;
                        needs.extend(self.ground_condition(&mut builder, condition, &name)?);
                    }
                }
                grounded.push((schema, slots, needs));
                if !super::advance(&mut choice, &candidates) {
                    break;
                }
            }
        }
        let no_inputs = HashMap::new();
        let goal_name = self.namer(&no_inputs);
        let mut goal = Vec::new();
        for condition in self.goal.conditions() {
            meter.charge()?;
            goal.extend(self.ground_condition(&mut builder, condition, &goal_name)?);
        }

        let focus = link_relation(Focus::TARGET_TAG);
        let controls = link_relation(Controls::TARGET_TAG);
        let slots_index = Slots::new(&builder.atoms);
        let mut groundings = Vec::with_capacity(grounded.len());
        let mut index = HashMap::new();
        for (schema, slots, needs) in grounded {
            let mut inputs: Vec<_> = schema.inputs().collect();
            inputs.sort_by_key(|parameter| parameter.slot());
            let bound: HashMap<&ParameterId, Option<EntityId>> = inputs
                .iter()
                .map(|parameter| parameter.id())
                .zip(slots.iter().copied())
                .collect();
            let name = self.namer(&bound);
            let mut gives = Vec::new();
            for effect in schema.effects() {
                meter.charge()?;
                let row = self.row(effect, &name)?;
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
        let read = GroundAction::new(reader.id().clone(), self.actor, Vec::new());
        Ok(Table {
            atoms: builder.atoms,
            groundings,
            goal,
            index,
            reader,
            read,
        })
    }

    /// Names a term under one grounding: the actor, an Entity constant, and
    /// an input bound to a Known value are named.
    fn namer<'b>(
        &self,
        bound: &'b HashMap<&ParameterId, Option<EntityId>>,
    ) -> impl Fn(&Term) -> Ground + 'b {
        let actor = self.actor;
        move |term| match term {
            Term::Actor => Ground::Named(actor),
            Term::Constant(Value::Entity(entity)) => Ground::Named(*entity),
            Term::Input(id) => match bound.get(id).copied().flatten() {
                Some(entity) => Ground::Named(entity),
                None => Ground::Unnamed,
            },
            Term::Constant(_) | Term::Result(_) | Term::Local(_) => Ground::Unnamed,
        }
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
        let mut achiever = vec![None; table.atoms.len()];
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
                        achiever[atom] = Some(at);
                        lowered = true;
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
        let never = table
            .goal
            .iter()
            .any(|&atom| table.atoms[atom].form.is_none());
        let h_max = table.goal.iter().map(|&atom| max[atom]).max().unwrap_or(0);
        let dead = never || h_max == INF;
        let mut helpful = vec![false; table.groundings.len()];
        if dead {
            return Ok(Estimate {
                dead,
                key: INF,
                holds,
                helpful,
            });
        }
        let key = table
            .goal
            .iter()
            .fold(0u64, |sum, &atom| sum.saturating_add(add[atom]));
        let mut reached = vec![false; table.groundings.len()];
        let mut visited = vec![false; table.atoms.len()];
        let mut pending: Vec<usize> = table.goal.clone();
        while let Some(atom) = pending.pop() {
            if add[atom] == 0 || std::mem::replace(&mut visited[atom], true) {
                continue;
            }
            let at = achiever[atom].expect("an atom with a finite positive add has an achiever");
            if !std::mem::replace(&mut reached[at], true) {
                pending.extend(&table.groundings[at].needs);
            }
        }
        for (at, grounding) in table.groundings.iter().enumerate() {
            helpful[at] = reached[at] && grounding.needs.iter().all(|&need| holds[need]);
        }
        Ok(Estimate {
            dead,
            key,
            holds,
            helpful,
        })
    }
}

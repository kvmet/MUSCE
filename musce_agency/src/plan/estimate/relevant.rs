//! D4.10.2's relevant groundings, found backward from the goal: each atom
//! names the groundings whose effects give it, and their needs join the atoms.

use std::collections::HashSet;

use super::*;

/// The identities one way of giving an atom requires, by slot: a slot pinned
/// to `w` holds `w` or `*`.
type Pins = Vec<(usize, EntityId)>;

/// Narrow `pins` so `term` covers `identity`; `false` when no grounding can.
fn pin(term: Lifted, identity: EntityId, pins: &mut Pins) -> bool {
    match term {
        Lifted::Slot(slot) => {
            pins.push((slot, identity));
            true
        }
        Lifted::Named(entity) => entity == identity,
        Lifted::Unnamed => true,
    }
}

impl Row<Lifted> {
    /// Each way this row gives `form`, as the slots it pins. The ways are
    /// exactly the groundings under which `Row::gives` holds.
    fn pins(&self, form: &Form, focus: &RelationId, controls: &RelationId) -> Vec<Pins> {
        let mut ways = Vec::new();
        let mut way = |subject: Lifted, entity: EntityId, target: Option<(Lifted, EntityId)>| {
            let mut pins = Vec::new();
            if pin(subject, entity, &mut pins)
                && target.is_none_or(|(term, entity)| pin(term, entity, &mut pins))
            {
                ways.push(pins);
            }
        };
        match (self, form) {
            (Row::None, _) => {}
            (Row::Destruction, form) => {
                if !matches!(form, Form::Component { present: true, .. }) {
                    ways.push(Vec::new());
                }
            }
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
            ) => {
                if component == read && present == wanted {
                    way(*subject, *entity, None);
                }
            }
            (Row::Component { .. }, _) => {}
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
                if relation == read {
                    match wanted {
                        Read::Is(entity) => way(*subject, *source, Some((*target, *entity))),
                        Read::IsNot | Read::Set => way(*subject, *source, None),
                        Read::Unset => {}
                    }
                }
                if relation == controls && clears_focus(form, focus) {
                    ways.push(Vec::new());
                }
            }
            (
                Row::Clear { subject, relation },
                Form::Relation {
                    source,
                    relation: read,
                    read: wanted,
                },
            ) => {
                if relation == read && matches!(wanted, Read::Unset | Read::IsNot) {
                    way(*subject, *source, None);
                }
                if relation == controls && clears_focus(form, focus) {
                    ways.push(Vec::new());
                }
            }
            (Row::Set { .. } | Row::Clear { .. }, _) => {}
        }
        ways
    }
}

/// An admitted schema as the backward search reads it.
struct Lifting<'r> {
    /// Registry position, for table order.
    order: usize,
    schema: &'r AffordanceSchema,
    inputs: Vec<&'r ParameterId>,
    values: Vec<Vec<Option<EntityId>>>,
    rows: Vec<Row<Lifted>>,
}

impl Query<'_> {
    /// D4.10.2's table over the relevant groundings. Charges one unit per
    /// schema walked, per atom and effect tested, per tuple proposed, and per
    /// condition grounded, then `finish`'s charges.
    pub(in crate::plan) fn table(&self, meter: &mut Meter) -> Planned<Table> {
        let state = self.registry.state();
        let unnamed = self.unnamed();
        let mut schemas = Vec::new();
        for (order, schema) in self.registry.schemas().enumerate() {
            meter.charge()?;
            if !admitted(state, schema, self.policy) {
                continue;
            }
            let inputs = slot_inputs(schema);
            let Some(values) = self.slot_values(schema, &inputs, unnamed) else {
                continue;
            };
            let rows = schema
                .contract()
                .guarantees
                .effects
                .iter()
                .map(|effect| {
                    self.row(
                        effect,
                        &|term: &Term| self.lift(term, &inputs),
                        Lifted::Unnamed,
                    )
                })
                .collect::<Planned<_>>()?;
            schemas.push(Lifting {
                order,
                schema,
                inputs,
                values,
                rows,
            });
        }
        let focus = link_relation(Focus::TARGET_TAG);
        let controls = link_relation(Controls::TARGET_TAG);
        let mut builder = Builder::default();
        let goal = self.goal_alternatives(&mut builder, meter)?;
        let mut found = HashSet::new();
        let mut grounded = Vec::new();
        // Every atom interned is relevant, so the atom list is the worklist.
        let mut next = 0;
        while next < builder.atoms.len() {
            let Some(form) = builder.atoms[next].form.clone() else {
                next += 1;
                continue;
            };
            next += 1;
            for lifting in &schemas {
                for row in &lifting.rows {
                    meter.charge()?;
                    for pins in row.pins(&form, &focus, &controls) {
                        let domains: Vec<Vec<usize>> = lifting
                            .values
                            .iter()
                            .enumerate()
                            .map(|(slot, values)| {
                                (0..values.len())
                                    .filter(|&at| {
                                        values[at].is_none_or(|value| {
                                            pins.iter().all(|&(s, w)| s != slot || w == value)
                                        })
                                    })
                                    .collect()
                            })
                            .collect();
                        if domains.iter().any(Vec::is_empty) {
                            continue;
                        }
                        let mut choice = vec![0usize; domains.len()];
                        loop {
                            meter.charge()?;
                            let positions: Vec<usize> = choice
                                .iter()
                                .zip(&domains)
                                .map(|(&at, domain)| domain[at])
                                .collect();
                            if found.insert((lifting.order, positions.clone())) {
                                let slots: Vec<Option<EntityId>> = positions
                                    .iter()
                                    .zip(&lifting.values)
                                    .map(|(&at, values)| values[at])
                                    .collect();
                                let needs = self.needs(
                                    &mut builder,
                                    lifting.schema,
                                    &lifting.inputs,
                                    &slots,
                                    meter,
                                )?;
                                grounded.push((
                                    (lifting.order, positions),
                                    Pending {
                                        schema: lifting.schema,
                                        slots,
                                        needs,
                                    },
                                ));
                            }
                            if !super::super::advance(&mut choice, &domains) {
                                break;
                            }
                        }
                    }
                }
            }
        }
        grounded.sort_by(|(left, _), (right, _)| left.cmp(right));
        let grounded = grounded.into_iter().map(|(_, pending)| pending).collect();
        self.finish(builder, grounded, goal, meter)
    }
}

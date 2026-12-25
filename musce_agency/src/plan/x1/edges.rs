use std::ops::ControlFlow;

use musce_action::schema::{AffordanceSchema, ValueSort};
use musce_action::{Abort, Meter};

use super::*;
use crate::plan::{PlanArgument, PlanError, Planned, StepId, advance, evaluation, resolve};

impl<'q> Query<'q> {
    fn matches(
        &self,
        schema: &AffordanceSchema,
        action: &Action,
        node: &Node<'_>,
        meter: &mut Meter,
    ) -> Planned<bool> {
        let Goal::Perform {
            action: requested,
            constraint,
            witnesses,
        } = self.goal
        else {
            return Ok(false);
        };
        meter.charge()?;
        if requested.affordance() != schema.id() {
            return Ok(false);
        }
        for b in requested.bindings() {
            meter.charge()?;
            let slot = schema
                .parameter(b.parameter())
                .and_then(|p| p.input_slot())
                .expect("validated Perform input");
            if &action.inputs()[slot as usize] != b.value() {
                return Ok(false);
            }
        }
        self.registry
            .state()
            .evaluate_metered(constraint, schema, action, None, node, witnesses, meter)
            .map_err(evaluation)
    }

    fn visit(
        &self,
        from: &Entry<'q>,
        schema: &AffordanceSchema,
        label: Label,
        action: Action,
        meter: &mut Meter,
        file: &mut impl FnMut(Entry<'q>, &mut Meter) -> Planned<()>,
    ) -> Planned<()> {
        let node = &from.point.node;
        if self
            .registry
            .blocked(schema, &action, self.verdict, node, self.witness, meter)
            .map_err(evaluation)?
            .is_some()
        {
            return Ok(());
        }
        for excluded in &self.excluded {
            meter.charge()?;
            if action == *excluded {
                return Ok(());
            }
        }
        let incoming = self.matches(schema, &action, node, meter)?;
        if !label.payload.is_empty() && !incoming {
            return Ok(());
        }
        let request = self.results.get(schema.id()).copied().unwrap_or_default();
        let mut outcome = Ok(());
        let _ = self
            .registry
            .state()
            .visit_successors(node, schema, &action, request, meter, |s, meter| {
                let child = || -> Planned<()> {
                    meter.charge()?;
                    let mut bindings = from.point.bindings.clone();
                    bindings.record(label.planned.step, &s.results);
                    let point = Point {
                        node: s.node,
                        bindings,
                    };
                    meter.charge()?;
                    let weight = self
                        .costs
                        .weight(
                            self.snapshot,
                            &from.route.steps,
                            &label,
                            &from.point,
                            &point,
                        )
                        .map_err(|reason| Abort::Error(PlanError::Callback(reason)))?;
                    meter.charge()?;
                    let cost = from
                        .route
                        .cost
                        .checked_add(weight)
                        .ok_or(Abort::Error(PlanError::CostOverflow))?;
                    meter.charge_n(from.route.steps.len() as u64)?;
                    let mut steps = from.route.steps.clone();
                    steps.push(Step {
                        label: label.clone(),
                        action: action.clone(),
                        results: s.results,
                    });
                    file(
                        Entry {
                            point,
                            route: Route { steps, cost },
                            incoming,
                        },
                        meter,
                    )
                };
                match child() {
                    Ok(()) => ControlFlow::Continue(()),
                    Err(e) => {
                        outcome = Err(e);
                        ControlFlow::Break(())
                    }
                }
            })
            .map_err(|abort| match abort {
                Abort::Error(e) => Abort::Error(PlanError::Successor(e)),
                Abort::Exhausted => Abort::Exhausted,
            })?;
        outcome
    }

    pub(super) fn expand(
        &self,
        from: &Entry<'q>,
        schemas: &[&AffordanceSchema],
        meter: &mut Meter,
        mut file: impl FnMut(Entry<'q>, &mut Meter) -> Planned<()>,
    ) -> Planned<()> {
        let mut refs = Vec::new();
        for (step, result) in from.point.bindings.0.keys() {
            meter.charge()?;
            refs.push(PlanArgument::ResultRef {
                step: *step,
                result: result.clone(),
            });
        }
        let step = StepId(from.route.steps.len());
        for &schema in schemas {
            meter.charge()?;
            meter.charge_n(schema.parameters().len() as u64)?;
            let mut inputs: Vec<_> = schema.inputs().collect();
            inputs.sort_by_key(|p| p.input_slot());
            let mut domains = Vec::new();
            let mut payload = Vec::new();
            for p in &inputs {
                if *p.sort() != ValueSort::Entity {
                    payload.push(
                        self.supplied(schema, p.id())
                            .expect("admitted payload")
                            .clone(),
                    );
                    continue;
                }
                let mut domain = Vec::new();
                if let Some(ids) = self.known.get(&(schema.id().clone(), p.id().clone())) {
                    meter.charge_n(ids.len() as u64)?;
                    domain.extend(ids.iter().copied().map(PlanArgument::Known));
                }
                meter.charge_n(refs.len() as u64)?;
                domain.extend_from_slice(&refs);
                domains.push(domain);
            }
            if domains.iter().any(Vec::is_empty) {
                continue;
            }
            let mut choice = vec![0; domains.len()];
            loop {
                meter.charge()?;
                meter.charge_n(inputs.len() as u64)?;
                let args: Vec<_> = domains
                    .iter()
                    .zip(&choice)
                    .map(|(d, &i)| d[i].clone())
                    .collect();
                let mut entities = args.iter();
                let mut fixed = payload.iter();
                let mut values = Vec::new();
                for p in &inputs {
                    values.push(if *p.sort() == ValueSort::Entity {
                        Value::Entity(resolve(
                            entities.next().expect("Entity slot"),
                            &from.point.bindings,
                        )?)
                    } else {
                        fixed.next().expect("payload slot").clone()
                    });
                }
                let action = Action::new(schema.id().clone(), self.actor, values);
                let planned = PlannedAction {
                    step,
                    affordance: schema.id().clone(),
                    inputs: args.into(),
                };
                self.visit(
                    from,
                    schema,
                    Label {
                        planned,
                        payload: payload.clone().into(),
                    },
                    action,
                    meter,
                    &mut file,
                )?;
                if !advance(&mut choice, &domains) {
                    break;
                }
            }
        }
        Ok(())
    }
}

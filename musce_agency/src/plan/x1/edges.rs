use std::ops::ControlFlow;

use musce_action::schema::{AffordanceSchema, ValueSort};
use musce_action::state::{X1Prefixes, bind_x1_input};
use musce_action::{Abort, Meter};

use super::*;
use crate::plan::{PlanArgument, PlanError, Planned, StepId, evaluation, resolve};

impl<'q> Validated<'_, 'q> {
    fn matches(
        &self,
        pattern: &Pattern<'_>,
        action: &Action,
        node: &Node<'_>,
        meter: &mut Meter,
    ) -> Planned<bool> {
        meter.charge()?;
        if pattern.schema.id() != action.affordance() {
            return Ok(false);
        }
        for &(slot, value) in &pattern.bindings {
            meter.charge()?;
            if &action.inputs()[slot] != value {
                return Ok(false);
            }
        }
        let Some(condition) = pattern.condition else {
            return Ok(true);
        };
        self.query
            .registry
            .state()
            .evaluate_metered(
                condition,
                pattern.schema,
                action,
                None,
                node,
                pattern.witnesses,
                meter,
            )
            .map_err(evaluation)
    }

    pub(super) fn admission(
        &self,
        from: &Point<'q>,
        schema: &AffordanceSchema,
        label: &Label,
        action: &Action,
        meter: &mut Meter,
    ) -> Planned<Option<bool>> {
        let q = self.query;
        let node = &from.node;
        if q.registry
            .blocked_before_guards(schema, action, q.verdict, node, meter)
            .map_err(evaluation)?
            .is_some()
        {
            return Ok(None);
        }
        for excluded in &q.excluded {
            meter.charge()?;
            if action == excluded {
                return Ok(None);
            }
        }
        if q.registry
            .blocked_by_guards(schema, action, node, q.witness, meter)
            .map_err(evaluation)?
            .is_some()
        {
            return Ok(None);
        }
        for rule in &self.rules {
            if self.matches(rule, action, node, meter)? {
                return Ok(None);
            }
        }
        let incoming = match &self.perform {
            None => false,
            Some(request) => self.matches(request, action, node, meter)?,
        };
        if !label.payload.is_empty() && !incoming {
            return Ok(None);
        }
        Ok(Some(incoming))
    }

    pub(super) fn successors(
        &self,
        from: &Point<'q>,
        schema: &AffordanceSchema,
        label: &Label,
        action: &Action,
        meter: &mut Meter,
        mut emit: impl FnMut(Point<'q>, ActionResults, bool, &mut Meter) -> Planned<ControlFlow<()>>,
    ) -> Planned<()> {
        let q = self.query;
        let node = &from.node;
        let Some(incoming) = self.admission(from, schema, label, action, meter)? else {
            return Ok(());
        };
        let request = q.results.get(schema.id()).copied().unwrap_or_default();
        let mut outcome = Ok(());
        let _ = q
            .registry
            .state()
            .visit_successors(node, schema, action, request, meter, |s, meter| {
                let child = || -> Planned<ControlFlow<()>> {
                    let (point, results) = child_point(from, label.planned.step, s, meter)?;
                    emit(point, results, incoming, meter)
                };
                match child() {
                    Ok(flow) => flow,
                    Err(e) => {
                        outcome = Err(e);
                        ControlFlow::Break(())
                    }
                }
            })
            .map_err(successor_error)?;
        outcome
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
        let q = self.query;
        self.successors(
            &from.point,
            schema,
            &label,
            &action,
            meter,
            |point, results, incoming, meter| {
                meter.charge()?;
                let weight = q
                    .costs
                    .weight(q.snapshot, &from.route.steps, &label, &from.point, &point)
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
                    results,
                });
                meter.charge_n(from.route.steps.len() as u64)?;
                let mut prior = from.prior.clone();
                if !from.route.steps.is_empty() {
                    prior.push(Rc::clone(&from.point));
                }
                file(
                    Entry {
                        point: Rc::new(point),
                        prior,
                        route: Route {
                            steps,
                            cost,
                            predictions: vec![],
                        },
                        incoming,
                    },
                    meter,
                )?;
                Ok(ControlFlow::Continue(()))
            },
        )
    }

    pub(super) fn expand<const CUT: bool>(
        &self,
        from: &Entry<'q>,
        meter: &mut Meter,
        mut file: impl FnMut(Entry<'q>, &mut Meter) -> Planned<()>,
    ) -> Planned<()> {
        let q = self.query;
        let mut refs = Vec::new();
        for (step, result) in from.point.bindings.0.keys() {
            meter.charge()?;
            refs.push(PlanArgument::ResultRef {
                step: *step,
                result: result.clone(),
            });
        }
        let step = StepId(from.route.steps.len());
        for &schema in &self.schemas {
            meter.charge()?;
            meter.charge_n(schema.parameters().len() as u64)?;
            let mut inputs: Vec<_> = schema.inputs().collect();
            inputs.sort_by_key(|p| p.input_slot());
            let mut domains = Vec::new();
            let mut payload = Vec::new();
            for (slot, p) in inputs.iter().enumerate() {
                if *p.sort() != ValueSort::Entity {
                    payload.push(self.payload[&p.input_slot().expect("input")].clone());
                    continue;
                }
                let mut domain = Vec::new();
                if let Some(ids) = q.known.get(&(schema.id().clone(), p.id().clone())) {
                    meter.charge_n(ids.len() as u64)?;
                    domain.extend(ids.iter().copied().map(PlanArgument::Known));
                }
                meter.charge_n(refs.len() as u64)?;
                domain.extend_from_slice(&refs);
                domains.push((slot, p.id(), domain));
            }
            if domains.iter().any(|(_, _, domain)| domain.is_empty()) {
                continue;
            }
            self.tuples::<CUT>(
                &from.point,
                schema,
                inputs.len(),
                &domains,
                meter,
                |args, chosen, meter| {
                    meter.charge()?;
                    meter.charge_n(inputs.len() as u64)?;
                    let mut fixed = payload.iter();
                    let mut values = Vec::new();
                    for (p, entity) in inputs.iter().zip(chosen) {
                        values.push(if *p.sort() == ValueSort::Entity {
                            Value::Entity(entity.expect("resolved Entity slot"))
                        } else {
                            fixed.next().expect("payload slot").clone()
                        });
                    }
                    let action = Action::new(schema.id().clone(), q.actor, values);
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
                    )
                },
            )?;
        }
        Ok(())
    }

    fn tuples<const CUT: bool>(
        &self,
        point: &Point<'q>,
        schema: &AffordanceSchema,
        input_count: usize,
        domains: &[(usize, &ParameterId, Vec<PlanArgument>)],
        meter: &mut Meter,
        mut emit: impl FnMut(&[PlanArgument], &[Option<EntityId>], &mut Meter) -> Planned<()>,
    ) -> Planned<()> {
        let checks = if CUT && !domains.is_empty() && !schema.guards().is_empty() {
            Some(X1Prefixes::new(schema, meter).map_err(evaluation)?)
        } else {
            None
        };
        let mut stack = Vec::new();
        let mut args = Vec::new();
        let mut chosen = vec![None; input_count];
        // One cursor per Entity slot keeps schema width off the call stack.
        'prefix: loop {
            if let Some((slot, parameter, domain)) = domains.get(args.len()) {
                let end = stack.last().map_or(0, |&(previous, _, _)| previous + 1);
                let allowed = match &checks {
                    None => true,
                    Some(checks) => checks
                        .allows(
                            self.query.registry.state(),
                            &point.node,
                            self.query.actor,
                            &chosen[..end],
                            meter,
                        )
                        .map_err(evaluation)?,
                };
                if allowed {
                    // Backtracking leaves stale values at and beyond this slot.
                    let bound = bind_x1_input(
                        self.query.registry.state(),
                        &point.node,
                        schema,
                        self.query.actor,
                        &chosen[..*slot],
                        parameter,
                        meter,
                    )
                    .map_err(evaluation)?
                    .into_candidates();
                    stack.push((*slot, domain.iter(), bound));
                }
            } else {
                emit(&args, &chosen, meter)?;
            }
            while let Some((slot, mut options, bound)) = stack.pop() {
                args.truncate(stack.len());
                for arg in options.by_ref() {
                    meter.charge()?;
                    if let (PlanArgument::Known(id), Some(ids)) = (arg, bound.as_ref())
                        && !ids.contains(id)
                    {
                        continue;
                    }
                    chosen[slot] = Some(resolve(arg, &point.bindings)?);
                    args.push(arg.clone());
                    stack.push((slot, options, bound));
                    continue 'prefix;
                }
            }
            return Ok(());
        }
    }
}

#[cfg(test)]
impl Query<'_> {
    pub(in crate::plan) fn expansion<const CUT: bool>(
        &self,
        after: Option<&AffordanceId>,
        meter: &mut Meter,
    ) -> Planned<Vec<(Route, bool)>> {
        let setup = &mut Meter::new(u64::MAX);
        let validated = self.validate(setup)?;
        let root = Entry {
            point: Rc::new(Point {
                node: self.snapshot.clone(),
                bindings: Bindings::default(),
            }),
            prior: vec![],
            route: Route::default(),
            incoming: false,
        };
        let mut from = None;
        if let Some(id) = after {
            validated.expand::<false>(&root, setup, |child, _| {
                if child.route.steps[0].action.affordance() == id {
                    assert!(from.replace(child).is_none());
                }
                Ok(())
            })?;
            assert!(from.is_some());
        }
        let mut children = Vec::new();
        validated.expand::<CUT>(from.as_ref().unwrap_or(&root), meter, |child, _| {
            children.push((child.route, child.incoming));
            Ok(())
        })?;
        Ok(children)
    }
}

pub(super) fn child_point<'q>(
    from: &Point<'q>,
    step: StepId,
    s: musce_action::state::Successor<'q>,
    meter: &mut Meter,
) -> Planned<(Point<'q>, ActionResults)> {
    meter.charge_n(from.bindings.0.len() as u64)?;
    meter.charge_n(s.results.bindings().len() as u64)?;
    meter.charge()?;
    let mut bindings = from.bindings.clone();
    bindings.record(step, &s.results);
    let point = Point {
        node: s.node,
        bindings,
    };
    Ok((point, s.results))
}

pub(super) fn successor_error(
    abort: Abort<musce_action::state::SuccessorError>,
) -> Abort<PlanError> {
    match abort {
        Abort::Error(e) => Abort::Error(PlanError::Successor(e)),
        Abort::Exhausted => Abort::Exhausted,
    }
}

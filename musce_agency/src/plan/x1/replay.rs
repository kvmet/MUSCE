use super::edges::{child_point, successor_error};
use super::*;
use crate::plan::{PlanArgument, PlanError, Planned, StepId, resolve};
use musce_action::schema::{ParameterMode, ValueSort};
use musce_action::state::SuccessorCursor;
use musce_action::{Abort, Meter};

/// A committed occurrence keeps its own frontier even if later allocations advance it.
#[derive(Clone, Copy)]
pub struct Committed<'a> {
    pub label: &'a Label,
    pub results: &'a ActionResults,
    pub frontier: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ReplayLimit {
    Engine,
    Allowance,
}

pub enum Replay {
    Witness(Vec<(Step, Prediction)>),
    Unsupported,
    Exhausted(ReplayLimit),
}

fn invalid(reason: impl Into<String>) -> Abort<PlanError> {
    Abort::Error(PlanError::InvalidReplay(reason.into()))
}

struct Fixed<'a, 'q> {
    label: &'a Label,
    schema: &'q AffordanceSchema,
    entity_slots: Vec<bool>,
    admitted: bool,
}

pub(super) fn bounded(
    allowance: u64,
    engine: &mut Meter,
    run: impl FnOnce(&mut Meter) -> Planned<Replay>,
) -> Result<Replay, PlanError> {
    let budget = engine.remaining().min(allowance);
    let limit = if engine.remaining() <= allowance {
        ReplayLimit::Engine
    } else {
        ReplayLimit::Allowance
    };
    let mut meter = Meter::new(budget);
    let result = run(&mut meter);
    engine
        .charge_n(budget - meter.remaining())
        .expect("budget fits shared meter");
    match result {
        Ok(answer) => Ok(answer),
        Err(Abort::Exhausted) => Ok(Replay::Exhausted(limit)),
        Err(Abort::Error(error)) => Err(error),
    }
}

impl<'q> Query<'q> {
    /// Use a fresh snapshot and verdict after checking actual achievement.
    pub fn revalidate(
        &self,
        prefix: &[Committed<'_>],
        remaining: &[Label],
        allowance: u64,
        engine: &mut Meter,
    ) -> Result<Replay, PlanError> {
        bounded(allowance, engine, |meter| {
            self.replay_steps(
                prefix.iter().copied(),
                remaining.iter(),
                meter,
                Retention::new(self.registry.state(), self.snapshot),
            )
        })
    }

    pub(super) fn replay_steps<'a>(
        &self,
        prefix: impl ExactSizeIterator<Item = Committed<'a>>,
        remaining: impl ExactSizeIterator<Item = &'a Label>,
        meter: &mut Meter,
        mut cache: Retention<'_>,
    ) -> Planned<Replay> {
        let committed = prefix.len();
        let count = remaining.len();
        meter.charge()?;
        if !self.snapshot.is_live_root() {
            return Err(invalid("replay requires an unedited live snapshot"));
        }
        meter.charge()?;
        if prefix.len() > self.horizon || remaining.len() > self.horizon - prefix.len() {
            return Err(invalid("replay exceeds original horizon"));
        }
        let validated = self.validate(meter)?;
        let (mut prior, bindings) = validated.prefix(prefix, count == 0, meter)?;
        let mut labels = Vec::new();
        for (i, label) in remaining.enumerate() {
            meter.charge()?;
            let fixed = validated.fixed(label, &prior, i + 1 == count, meter)?;
            prior.push(fixed.schema);
            labels.push(fixed);
        }
        meter.charge()?;
        let root = Point {
            node: self.snapshot.clone(),
            bindings,
        };
        let mut witness = Vec::new();
        if validated.visit_fixed(&root, &labels, committed, &mut witness, meter)? {
            let mut path = Vec::new();
            for (step, point) in witness {
                let observation = point.retain_observation(&mut cache, meter)?;
                path.push((
                    step,
                    Prediction {
                        observation,
                        bindings: point.bindings,
                    },
                ));
            }
            meter.charge()?;
            Ok(Replay::Witness(path))
        } else {
            Ok(Replay::Unsupported)
        }
    }
}

impl Query<'_> {
    pub(super) fn dispatch<'a>(
        &self,
        prefix: impl ExactSizeIterator<Item = Committed<'a>>,
        label: &Label,
        terminal: bool,
        meter: &mut Meter,
    ) -> Planned<Dispatch> {
        let validated = self.validate(meter)?;
        let (prior, bindings) = validated.prefix(prefix, false, meter)?;
        meter.charge()?;
        let fixed = validated.fixed(label, &prior, terminal, meter)?;
        let root = Point {
            node: self.snapshot.clone(),
            bindings,
        };
        let Some(mut frame) = validated.open(&root, &fixed, prior.len(), terminal, meter)? else {
            return Ok(Dispatch::Blocked);
        };
        if frame.cursor.next(meter).map_err(successor_error)?.is_none() {
            return Ok(Dispatch::Stale);
        }
        Ok(Dispatch::Ready(frame.action, frame.incoming, root.bindings))
    }
}

pub(super) enum Dispatch {
    Blocked,
    Stale,
    Ready(Action, bool, Bindings),
}

impl<'q> Validated<'_, 'q> {
    fn prefix<'a>(
        &self,
        prefix: impl ExactSizeIterator<Item = Committed<'a>>,
        terminal: bool,
        meter: &mut Meter,
    ) -> Planned<(Vec<&'q AffordanceSchema>, Bindings)> {
        let count = prefix.len();
        let mut prior = Vec::new();
        let mut bindings = Bindings::default();
        let mut last = 1;
        for (i, occurrence) in prefix.enumerate() {
            meter.charge()?;
            let terminal = i + 1 == count && terminal;
            let fixed = self.fixed(occurrence.label, &prior, terminal, meter)?;
            let frontier = occurrence.frontier;
            if frontier < last || frontier > self.query.snapshot.frontier() {
                return Err(invalid("inconsistent committed frontier"));
            }
            last = frontier;
            let schema = fixed.schema;
            meter.charge_n(schema.contract().outcomes.len() as u64)?;
            meter.charge_n(schema.parameters().len() as u64)?;
            meter.charge()?;
            self.query
                .registry
                .validate_results(schema.id(), occurrence.results, frontier)
                .map_err(|e| invalid(e.to_string()))?;
            meter.charge_n(occurrence.results.bindings().len() as u64)?;
            bindings.record(StepId(i), occurrence.results);
            prior.push(schema);
        }
        Ok((prior, bindings))
    }

    fn fixed<'a>(
        &self,
        label: &'a Label,
        prior: &[&AffordanceSchema],
        terminal: bool,
        meter: &mut Meter,
    ) -> Planned<Fixed<'a, 'q>> {
        let planned = &label.planned;
        if planned.step != StepId(prior.len()) {
            return Err(invalid("incorrect occurrence number"));
        }
        meter.charge()?;
        let schema = self
            .query
            .registry
            .schema(&planned.affordance)
            .ok_or_else(|| {
                Abort::Error(PlanError::UnknownAffordance(planned.affordance.clone()))
            })?;
        let mut admitted = false;
        for &schema in &self.schemas {
            meter.charge()?;
            if schema.id() == &planned.affordance {
                admitted = true;
                break;
            }
        }
        meter.charge_n(schema.parameters().len() as u64)?;
        let mut inputs = Vec::new();
        for p in schema.parameters() {
            if p.mode() == ParameterMode::Input {
                inputs.push(p);
            } else if *p.sort() != ValueSort::Entity {
                return Err(invalid("X1 requires Entity results"));
            }
        }
        inputs.sort_by_key(|p| p.input_slot());
        let mut args = planned.inputs.iter();
        let mut payload = label.payload.iter();
        let mut entity_slots = Vec::new();
        for p in inputs {
            meter.charge()?;
            let entity = *p.sort() == ValueSort::Entity;
            entity_slots.push(entity);
            if !entity {
                let slot = p.input_slot().expect("input");
                let value = payload.next().ok_or_else(|| invalid("missing payload"))?;
                if !terminal
                    || self
                        .perform
                        .as_ref()
                        .is_none_or(|goal| goal.schema.id() != schema.id())
                    || self.payload.get(&slot).copied() != Some(value)
                {
                    return Err(invalid("invalid terminal payload"));
                }
                continue;
            }
            match args
                .next()
                .ok_or_else(|| invalid("missing Entity argument"))?
            {
                PlanArgument::Known(e) => {
                    let values = self.query.known.get(&(schema.id().clone(), p.id().clone()));
                    let values = values.map_or(&[][..], Vec::as_slice);
                    meter.charge_n(values.len() as u64)?;
                    if !values.contains(e) {
                        return Err(invalid("ineligible Known argument"));
                    }
                }
                PlanArgument::ResultRef { step, result } => {
                    let producer = prior
                        .get(step.0)
                        .ok_or_else(|| invalid("nonpreceding reference"))?;
                    meter.charge()?;
                    if producer
                        .parameter(result)
                        .is_none_or(|p| *p.sort() != ValueSort::Entity)
                        || !producer.predicts(result)
                    {
                        return Err(invalid("reference outside predicted roles"));
                    }
                }
            }
        }
        if args.next().is_some() || payload.next().is_some() {
            return Err(invalid("extra label arguments"));
        }
        Ok(Fixed {
            label,
            schema,
            entity_slots,
            admitted,
        })
    }

    fn open(
        &self,
        from: &Point<'q>,
        fixed: &Fixed<'_, 'q>,
        committed: usize,
        terminal_dispatch: bool,
        meter: &mut Meter,
    ) -> Planned<Option<Frame<'q>>> {
        if !fixed.admitted {
            return Ok(None);
        }
        let label = fixed.label;
        let mut args = label.planned.inputs.iter();
        let mut payload = label.payload.iter();
        let mut values = Vec::new();
        for &entity in &fixed.entity_slots {
            meter.charge()?;
            values.push(if entity {
                let arg = args.next().expect("validated Entity input");
                match resolve(arg, &from.bindings) {
                    Ok(e) => Value::Entity(e),
                    // Exact actual tuples were checked before traversal.
                    Err(Abort::Error(PlanError::MissingBinding { step, .. }))
                        if step.0 < committed =>
                    {
                        return Ok(None);
                    }
                    Err(error) => return Err(error),
                }
            } else {
                payload.next().expect("validated payload").clone()
            });
        }
        meter.charge()?;
        let action = Action::new(fixed.schema.id().clone(), self.query.actor, values);
        let Some(incoming) = self.admission(from, fixed.schema, label, &action, meter)? else {
            return Ok(None);
        };
        if terminal_dispatch && self.perform.is_some() && !incoming {
            return Ok(None);
        }
        let q = self.query;
        let request = q
            .results
            .get(fixed.schema.id())
            .copied()
            .unwrap_or_default();
        meter.charge()?;
        meter.charge_n(fixed.entity_slots.len() as u64)?;
        let cursor = q.registry.state().successor_cursor(
            from.node.clone(),
            fixed.schema,
            action.clone(),
            request,
        );
        Ok(Some(Frame {
            cursor,
            action,
            incoming,
        }))
    }

    fn visit_fixed(
        &self,
        root: &Point<'q>,
        labels: &[Fixed<'_, 'q>],
        committed: usize,
        path: &mut Vec<(Step, Point<'q>)>,
        meter: &mut Meter,
    ) -> Planned<bool> {
        let mut frames = Vec::new();
        loop {
            let depth = path.len();
            let from = path.last().map_or(root, |(_, point)| point);
            if frames.len() == depth {
                meter.charge()?;
                if let Some(fixed) = labels.get(depth)
                    && let Some(frame) = self.open(from, fixed, committed, false, meter)?
                {
                    frames.push(frame);
                } else if path.pop().is_some() {
                    continue;
                } else {
                    return Ok(false);
                }
            }
            let frame = &mut frames[depth];
            let Some(s) = frame.cursor.next(meter).map_err(successor_error)? else {
                frames.pop();
                if path.pop().is_none() {
                    return Ok(false);
                }
                continue;
            };
            let fixed = &labels[depth];
            let (point, results) = child_point(from, fixed.label.planned.step, s, meter)?;
            meter.charge()?;
            let hit = self.query.reached(&point.node, frame.incoming, meter)?;
            meter.charge()?;
            meter.charge_n(fixed.entity_slots.len() as u64)?;
            path.push((
                Step {
                    label: fixed.label.clone(),
                    action: frame.action.clone(),
                    results,
                },
                point,
            ));
            if hit {
                return Ok(true);
            }
        }
    }
}

struct Frame<'q> {
    cursor: SuccessorCursor<'q, 'q>,
    action: Action,
    incoming: bool,
}

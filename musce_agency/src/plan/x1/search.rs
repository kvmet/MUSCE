use super::*;
use crate::goal::goal_holds;
use crate::plan::{PlanError, Planned, evaluation};
use musce_action::{Abort, Meter};

#[derive(Default)]
struct Queue<'w> {
    pending: BTreeMap<(u64, u64), Entry<'w>>,
    serial: u64,
}

impl<'q> Queue<'q> {
    fn file(&mut self, query: &Query<'q>, entry: Entry<'q>, meter: &mut Meter) -> Planned<()> {
        meter.charge()?;
        let steps = query
            .costs
            .steps_remaining(&entry.route.steps, &entry.point)
            .map_err(|reason| Abort::Error(PlanError::Callback(reason)))?;
        meter.charge()?;
        let rank = steps
            .checked_mul(query.default_step_cost)
            .and_then(|est| entry.route.cost.checked_add(est))
            .ok_or(Abort::Error(PlanError::RankOverflow))?;
        meter.charge()?;
        self.serial = self
            .serial
            .checked_add(1)
            .ok_or(Abort::Error(PlanError::RankOverflow))?;
        self.pending.insert((rank, self.serial), entry);
        Ok(())
    }

    fn bounded(&self, best: &Route, meter: &mut Meter) -> Planned<bool> {
        for entry in self.pending.values() {
            meter.charge()?;
            if entry.route.cost < best.cost {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

struct PlanLimit {
    max: NonZeroUsize,
    seen: Vec<Vec<Label>>,
}

struct Run {
    best: Option<Route>,
    limit: Option<PlanLimit>,
    meter: Meter,
    exhausted: Stop,
    search_spent: u64,
}

impl Run {
    fn publish(
        &mut self,
        mut route: Route,
        limits: Limits,
        retain: impl FnOnce(&mut Vec<Prediction>, &mut Meter) -> Planned<()>,
    ) -> Planned<Option<Stop>> {
        self.meter.charge()?;
        let first = self.best.is_none();
        let better = self.best.as_ref().is_none_or(|best| route.cost < best.cost);
        if better && !route.steps.is_empty() {
            retain(&mut route.predictions, &mut self.meter)?;
        }
        let mut capped = false;
        if let Some(PlanLimit { max, seen }) = &mut self.limit {
            let mut duplicate = false;
            for key in seen.iter() {
                self.meter.charge()?;
                if key.len() != route.steps.len() {
                    continue;
                }
                self.meter.charge_n(key.len() as u64)?;
                if route.steps.iter().map(|s| &s.label).eq(key) {
                    duplicate = true;
                    break;
                }
            }
            if !duplicate {
                self.meter.charge()?;
                self.meter.charge_n(route.steps.len() as u64)?;
                seen.push(route.steps.iter().map(|s| s.label.clone()).collect());
                capped = seen.len() == max.get();
            }
        }
        // All fallible work precedes publication of either update.
        if better {
            self.best = Some(route)
        }
        if first {
            let spent = limits.engine.min(limits.search) - self.meter.remaining();
            self.search_spent = spent;
            let left = limits.engine - spent;
            self.exhausted = if left <= limits.improvement {
                Stop::Engine
            } else {
                Stop::Improvement
            };
            self.meter = Meter::new(left.min(limits.improvement));
        }
        Ok(if capped {
            Some(Stop::Cap)
        } else if limits.improvement == 0 {
            Some(Stop::Improvement)
        } else {
            None
        })
    }
}

impl<'q> Query<'q> {
    pub(super) fn reached(
        &self,
        node: &Node<'_>,
        incoming: bool,
        meter: &mut Meter,
    ) -> Planned<bool> {
        Ok(match self.goal {
            Goal::State(f) => goal_holds(self.registry, self.actor, f, node, self.witness, meter)
                .map_err(evaluation)?,
            Goal::Perform { .. } => incoming,
        })
    }

    /// X1-T2.4 requires app callbacks to respect renaming and frontier compaction.
    pub fn plan(&self, limits: Limits) -> Result<Answer, PlanError> {
        self.plan_metered(limits, &mut Meter::new(limits.engine))
    }

    pub(super) fn plan_metered(
        &self,
        mut limits: Limits,
        engine: &mut Meter,
    ) -> Result<Answer, PlanError> {
        limits.engine = limits.engine.min(engine.remaining());
        let mut run = Run {
            search_spent: 0,
            best: None,
            limit: self.max_plans.map(|max| PlanLimit {
                max,
                seen: Vec::new(),
            }),
            meter: Meter::new(limits.engine.min(limits.search)),
            exhausted: if limits.engine <= limits.search {
                Stop::Engine
            } else {
                Stop::Search
            },
        };
        let result = self.search(&mut run, limits);
        let phase = if run.best.is_some() {
            limits.improvement
        } else {
            limits.search
        };
        let started = phase.min(limits.engine - run.search_spent);
        engine
            .charge_n(run.search_spent + (started - run.meter.remaining()))
            .expect("both search phases fit the engine");
        let stop = match result {
            Ok(stop) => stop,
            Err(Abort::Error(e)) => return Err(e),
            Err(Abort::Exhausted) => run.exhausted,
        };
        Ok(match run.best {
            Some(best) => Answer::Found(best, stop),
            None if stop == Stop::Empty => Answer::NoRoute,
            None => Answer::Exhausted(stop),
        })
    }

    fn search(&self, run: &mut Run, limits: Limits) -> Planned<Stop> {
        let validated = self.validate(&mut run.meter)?;
        let mut queue = Queue::default();
        let mut cache = Retention::new(self.registry.state(), self.snapshot);
        run.meter.charge()?;
        let point = Point {
            node: self.snapshot.clone(),
            bindings: Bindings::default(),
        };
        queue.file(
            self,
            Entry {
                point: Rc::new(point),
                prior: Vec::new(),
                route: Route::default(),
                incoming: false,
            },
            &mut run.meter,
        )?;
        while !queue.pending.is_empty() {
            if let Some(best) = &run.best
                && queue.bounded(best, &mut run.meter)?
            {
                return Ok(Stop::Bound);
            }
            run.meter.charge()?;
            let (_, entry) = queue.pending.pop_first().expect("nonempty frontier");
            run.meter.charge()?;
            let reached = self.reached(&entry.point.node, entry.incoming, &mut run.meter)?;
            if reached {
                if let Some(stop) = run.publish(entry.route, limits, |predictions, meter| {
                    for point in entry.prior.iter().chain([&entry.point]) {
                        predictions.push(Prediction {
                            observation: point.retain_observation(&mut cache, meter)?,
                            bindings: point.bindings.clone(),
                        });
                    }
                    Ok(())
                })? {
                    return Ok(stop);
                }
            } else if entry.route.steps.len() < self.horizon {
                validated.expand::<true>(&entry, &mut run.meter, |child, meter| {
                    queue.file(self, child, meter)
                })?;
            }
        }
        Ok(Stop::Empty)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::StepId;

    fn route(last: &str, cost: u64) -> Route {
        let steps = ["start", last]
            .into_iter()
            .enumerate()
            .map(|(index, name)| {
                let affordance = AffordanceId::new(name).unwrap();
                Step {
                    action: Action::new(affordance.clone(), EntityId(1), vec![]),
                    label: Label {
                        planned: PlannedAction {
                            step: StepId(index),
                            affordance,
                            inputs: Box::new([]),
                        },
                        payload: Box::new([]),
                    },
                    results: ActionResults::empty(),
                }
            })
            .collect();
        Route {
            steps,
            cost,
            predictions: vec![],
        }
    }

    #[test]
    fn publication_charges_finish_before_the_price_or_keys_change() {
        let limits = Limits {
            search: 100,
            improvement: 100,
            engine: 200,
        };
        let key = |name| {
            route(name, 0)
                .steps
                .into_iter()
                .map(|s| s.label)
                .collect::<Vec<_>>()
        };
        let max = NonZeroUsize::new(3).unwrap();
        for budget in 0..=14 {
            let mut run = Run {
                best: Some(route("a", 9)),
                limit: Some(PlanLimit {
                    max,
                    seen: vec![key("a"), key("b")],
                }),
                meter: Meter::new(budget),
                exhausted: Stop::Improvement,
                search_spent: 0,
            };
            let mut captures = Vec::new();
            let mut retain = |_: &mut Vec<Prediction>, meter: &mut Meter| {
                captures.push(meter.remaining());
                Ok(())
            };
            let result = run
                .publish(route("a", 4), limits, &mut retain)
                .and_then(|_| run.publish(route("c", 1), limits, &mut retain));
            let expected: Vec<_> = [1, 5]
                .into_iter()
                .filter_map(|n| budget.checked_sub(n))
                .collect();
            assert_eq!(captures, expected);
            // The duplicate costs 1 + 3. The new key costs 1 + 3 + 3 + 3.
            let mut keys = vec![key("a"), key("b")];
            let best = match budget {
                0..=3 => route("a", 9),
                4..=13 => route("a", 4),
                _ => {
                    keys.push(key("c"));
                    route("c", 1)
                }
            };
            assert_eq!(run.best, Some(best));
            assert_eq!(run.limit.unwrap().seen, keys);
            assert_eq!(
                result,
                if budget == 14 {
                    Ok(Some(Stop::Cap))
                } else {
                    Err(Abort::Exhausted)
                }
            );
        }
    }
}

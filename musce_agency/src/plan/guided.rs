//! D4.11's guided search over D4.8's canonical successors, ordered by the
//! delete relaxation's estimate (D4.10.2).

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use musce_action::state::Node;
use musce_action::{Abort, Meter};

use super::estimate::{Estimate, Filter, INF, Table};
use super::walk::Walk;
use super::{
    Bindings, Label, PlanError, Planned, PlannedAction, Query, Route, RouteStep, evaluation,
};
use crate::goal::goal_holds;

struct Entry<'w> {
    node: Node<'w>,
    cost: u64,
    prefix: Vec<PlannedAction>,
    bindings: Bindings,
    steps: Vec<RouteStep>,
    /// The steps after the walk's end, which the horizon bounds.
    levels: usize,
    /// The node's own estimate, once computed; until then the entry is filed
    /// under its parent's.
    own: Option<Estimate>,
    /// For a remainder, the planned labels its first expansion took.
    expanded: Option<Vec<PlannedAction>>,
}

/// Entries filed under `(estimate, preference flag, cost, filing number)`,
/// least first. The filing number makes the order total.
struct Frontier<'w> {
    heap: BinaryHeap<Reverse<(u64, u8, u64, usize)>>,
    entries: Vec<Option<Entry<'w>>>,
}

impl<'w> Frontier<'w> {
    fn file(&mut self, key: u64, flag: u8, entry: Entry<'w>, meter: &mut Meter) -> Planned<()> {
        meter.charge()?;
        let filing = self.entries.len();
        self.heap.push(Reverse((key, flag, entry.cost, filing)));
        self.entries.push(Some(entry));
        Ok(())
    }

    fn pop(&mut self, meter: &mut Meter) -> Planned<Option<(u64, u8, Entry<'w>)>> {
        let Some(Reverse((key, flag, _, filing))) = self.heap.pop() else {
            return Ok(None);
        };
        meter.charge()?;
        let entry = self.entries[filing].take().expect("each filing pops once");
        Ok(Some((key, flag, entry)))
    }
}

/// A helpful label's child pops before its siblings at the same estimate.
const PREFERRED: u8 = 0;
const PLAIN: u8 = 1;

impl<'q> Query<'q> {
    /// The applicable labels at `node` that `estimate` does not reject,
    /// rejected by prefix (D4.10.2).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn filtered_labels(
        &self,
        table: &Table,
        filter: &mut Filter,
        estimate: &mut Estimate,
        node: &Node<'_>,
        prefix: &[PlannedAction],
        bindings: &Bindings,
        meter: &mut Meter,
    ) -> Planned<Vec<Label>> {
        self.labels_where(
            node,
            prefix,
            bindings,
            |schema, arguments, meter| {
                self.cut(table, filter, estimate, node, schema, arguments, meter)
            },
            meter,
        )
    }

    /// D4.11 from `walk`'s end, returning at the first goal popped. The
    /// query's horizon counts levels from the walk's end (D4.12).
    pub(super) fn guided(
        &self,
        table: &Table,
        walk: Walk<'q>,
        meter: &mut Meter,
    ) -> Planned<Option<Route>> {
        let Walk {
            node: root,
            prefix,
            bindings,
            steps,
            cost,
        } = walk;
        let estimate = self.estimate(table, &root, self.horizon, meter)?;
        if estimate.dead {
            return Ok(None);
        }
        let mut frontier = Frontier {
            heap: BinaryHeap::new(),
            entries: Vec::new(),
        };
        let key = estimate.key;
        let entry = Entry {
            node: root,
            cost,
            prefix,
            bindings,
            steps,
            levels: 0,
            own: Some(estimate),
            expanded: None,
        };
        frontier.file(key, PLAIN, entry, meter)?;
        let mut filter = Filter::default();
        while let Some((filed, flag, mut entry)) = frontier.pop(meter)? {
            let remaining = self.horizon - entry.levels;
            let mut estimate = match entry.own.take() {
                Some(estimate) => estimate,
                None => {
                    let estimate = self.estimate(table, &entry.node, remaining, meter)?;
                    if estimate.dead {
                        continue;
                    }
                    meter.charge()?;
                    if estimate.key > filed {
                        let key = estimate.key;
                        entry.own = Some(estimate);
                        frontier.file(key, flag, entry, meter)?;
                        continue;
                    }
                    estimate
                }
            };
            let remainder = entry.expanded.take();
            if remainder.is_none()
                && goal_holds(
                    self.registry,
                    self.actor,
                    self.goal,
                    &entry.node,
                    self.witness,
                    meter,
                )
                .map_err(evaluation)?
            {
                return Ok(Some(Route {
                    steps: entry.steps,
                    cost: entry.cost,
                }));
            }
            if remaining == 0 {
                continue;
            }
            let candidates = self.filtered_labels(
                table,
                &mut filter,
                &mut estimate,
                &entry.node,
                &entry.prefix,
                &entry.bindings,
                meter,
            )?;
            let (labels, preferred): (Vec<Label>, bool) = match &remainder {
                Some(expanded) => (
                    candidates
                        .into_iter()
                        .filter(|label| !expanded.contains(&label.planned))
                        .collect(),
                    false,
                ),
                None => {
                    let helpful: Vec<Label> = candidates
                        .iter()
                        .filter(|label| estimate.helpful(table, &label.planned))
                        .cloned()
                        .collect();
                    if helpful.is_empty() {
                        (candidates, false)
                    } else {
                        (helpful, true)
                    }
                }
            };
            let inherited = if estimate.key == INF {
                INF
            } else {
                estimate.key.saturating_sub(1)
            };
            let flag = if preferred { PREFERRED } else { PLAIN };
            for label in &labels {
                let schema = self.schema(&label.planned.affordance)?;
                meter.charge()?;
                let weight = self
                    .weights
                    .weight(self.world, &entry.prefix, &label.planned);
                let cost = entry
                    .cost
                    .checked_add(weight)
                    .ok_or(Abort::Error(PlanError::CostOverflow))?;
                let successors = self
                    .registry
                    .state()
                    .successors(&entry.node, schema, &label.action, meter)
                    .map_err(|abort| match abort {
                        Abort::Exhausted => Abort::Exhausted,
                        Abort::Error(error) => Abort::Error(PlanError::Successor(error)),
                    })?;
                let prefix = [
                    entry.prefix.as_slice(),
                    std::slice::from_ref(&label.planned),
                ]
                .concat();
                for successor in successors {
                    let mut bindings = entry.bindings.clone();
                    bindings.record(label.planned.step, schema, &successor.outcome);
                    let mut steps = entry.steps.clone();
                    steps.push(RouteStep {
                        planned: label.planned.clone(),
                        action: label.action.clone(),
                        outcome: successor.outcome,
                    });
                    let child = Entry {
                        node: successor.node,
                        cost,
                        prefix: prefix.clone(),
                        bindings,
                        steps,
                        levels: entry.levels + 1,
                        own: None,
                        expanded: None,
                    };
                    frontier.file(inherited, flag, child, meter)?;
                }
            }
            if preferred {
                let key = estimate.key;
                entry.own = Some(estimate);
                entry.expanded = Some(labels.into_iter().map(|label| label.planned).collect());
                frontier.file(key, PLAIN, entry, meter)?;
            }
        }
        Ok(None)
    }
}

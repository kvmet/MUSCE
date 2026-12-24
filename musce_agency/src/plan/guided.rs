//! D4.11's guided search over D4.8's canonical successors, ordered by the
//! delete relaxation's estimate (D4.10.2).

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use musce_action::state::Node;
use musce_action::{Abort, Meter};

use super::estimate::{Estimate, Filter, INF, Table};
use super::walk::{Paths, Walk, pure_movement};
use super::{
    Bindings, Label, PlanError, Planned, PlannedAction, Query, Route, RouteStep, StepId, evaluation,
};
use crate::goal::goal_holds;

/// The edges D4.11 expands at a node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Edges {
    /// The applicable labels at the node (D4.11).
    Labels,
    /// Travel steps (D4.13): each applicable label at the node other than a
    /// pure movement label, each such label applicable after a walk to one
    /// of its stations, and a walk alone when the goal can change by one.
    Travel,
}

struct Entry<'w> {
    /// The node and the route prefix that reaches it.
    walk: Walk<'w>,
    /// An arrival ends a route even when the horizon would allow another step.
    remaining: usize,
    /// The node's own estimate, once computed; until then the entry is filed
    /// under its parent's.
    own: Option<Estimate>,
    /// For a remainder, the planned labels its first expansion took.
    expanded: Option<Vec<PlannedAction>>,
    /// The selected walk to each room, once a travel step needed them.
    paths: Option<Paths<'w>>,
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
        self.heap
            .push(Reverse((key, flag, entry.walk.cost, filing)));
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
    /// rejected by prefix (D4.10.2). Under `Edges::Travel`, a pure movement
    /// label is no edge: a walk takes its place.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn filtered_labels(
        &self,
        table: &Table,
        filter: &mut Filter,
        estimate: &mut Estimate,
        node: &Node<'_>,
        prefix: &[PlannedAction],
        bindings: &Bindings,
        edges: Edges,
        meter: &mut Meter,
    ) -> Planned<Vec<Label>> {
        self.labels_where(
            node,
            prefix,
            bindings,
            |schema, arguments, meter| {
                if edges == Edges::Travel && arguments.is_empty() && pure_movement(self, schema) {
                    return Ok(true);
                }
                self.cut(table, filter, estimate, node, schema, arguments, meter)
            },
            meter,
        )
    }

    /// The canonical successors of `label` after `from`, each as `from`
    /// extended by the step. `label` is planned at `from`'s step.
    pub(super) fn extend_walk(
        &self,
        from: &Walk<'q>,
        label: &Label,
        meter: &mut Meter,
    ) -> Planned<Vec<Walk<'q>>> {
        let schema = self.schema(&label.planned.affordance)?;
        meter.charge()?;
        let weight = self
            .weights
            .weight(self.world, &from.prefix, &label.planned);
        let cost = from
            .cost
            .checked_add(weight)
            .ok_or(Abort::Error(PlanError::CostOverflow))?;
        let successors = self
            .registry
            .state()
            .successors(&from.node, schema, &label.action, meter)
            .map_err(|abort| match abort {
                Abort::Exhausted => Abort::Exhausted,
                Abort::Error(error) => Abort::Error(PlanError::Successor(error)),
            })?;
        Ok(successors
            .into_iter()
            .map(|successor| {
                let mut bindings: Bindings = from.bindings.clone();
                bindings.record(label.planned.step, schema, &successor.results);
                let mut prefix = from.prefix.clone();
                prefix.push(label.planned.clone());
                let mut steps = from.steps.clone();
                steps.push(RouteStep {
                    planned: label.planned.clone(),
                    action: label.action.clone(),
                    results: successor.results,
                });
                Walk {
                    node: successor.node,
                    prefix,
                    bindings,
                    steps,
                    cost,
                }
            })
            .collect())
    }

    /// D4.11 from `root` over `edges`, returning at the first goal popped.
    pub(super) fn guided(
        &self,
        table: &Table,
        edges: Edges,
        root: Node<'q>,
        meter: &mut Meter,
    ) -> Planned<Option<Route>> {
        let walk = Walk::root(root);
        let estimate = self.estimate(table, &walk.node, self.horizon, meter)?;
        if estimate.dead {
            return Ok(None);
        }
        let mut frontier = Frontier {
            heap: BinaryHeap::new(),
            entries: Vec::new(),
        };
        let key = estimate.key;
        let entry = Entry {
            walk,
            remaining: self.horizon,
            own: Some(estimate),
            expanded: None,
            paths: None,
        };
        frontier.file(key, PLAIN, entry, meter)?;
        let mut filter = Filter::default();
        while let Some((filed, flag, mut entry)) = frontier.pop(meter)? {
            let remaining = entry.remaining;
            let mut estimate = match entry.own.take() {
                Some(estimate) => estimate,
                None => {
                    let estimate = self.estimate(table, &entry.walk.node, remaining, meter)?;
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
                    &entry.walk.node,
                    self.witness,
                    meter,
                )
                .map_err(evaluation)?
            {
                return Ok(Some(Route {
                    steps: entry.walk.steps,
                    cost: entry.walk.cost,
                }));
            }
            if remaining == 0 {
                continue;
            }
            let walk = &entry.walk;
            let local = self.filtered_labels(
                table,
                &mut filter,
                &mut estimate,
                &walk.node,
                &walk.prefix,
                &walk.bindings,
                edges,
                meter,
            )?;
            let travel = match edges {
                Edges::Labels => Vec::new(),
                Edges::Travel => self.travel_candidates(
                    table,
                    &mut filter,
                    &mut estimate,
                    &walk.node,
                    &walk.prefix,
                    &walk.bindings,
                    meter,
                )?,
            };
            let preferred = remainder.is_none()
                && local
                    .iter()
                    .chain(&travel)
                    .any(|label| estimate.helpful(table, &label.planned));
            let taken = |label: &Label| {
                remainder
                    .as_ref()
                    .is_none_or(|expanded| !expanded.contains(&label.planned))
                    && (!preferred || estimate.helpful(table, &label.planned))
            };
            let local: Vec<Label> = local.into_iter().filter(|label| taken(label)).collect();
            let travel: Vec<Label> = travel.into_iter().filter(|label| taken(label)).collect();
            let arrive = edges == Edges::Travel && !preferred && self.arrives();
            let mut children = Vec::new();
            let mut arrivals = Vec::new();
            for label in &local {
                children.extend(self.extend_walk(walk, label, meter)?);
            }
            if !travel.is_empty() || arrive {
                if entry.paths.is_none() {
                    entry.paths = Some(self.paths(entry.walk.clone(), meter)?);
                }
                let paths = entry.paths.as_ref().expect("computed above");
                let walk = &entry.walk;
                for label in &travel {
                    for end in self.stations_reached(walk, label, paths, meter)? {
                        let label = Label {
                            planned: PlannedAction {
                                step: StepId(end.prefix.len()),
                                ..label.planned.clone()
                            },
                            action: label.action.clone(),
                        };
                        let schema = self.schema(&label.planned.affordance)?;
                        if self.applies(schema, &label.action, &end.node, meter)? {
                            children.extend(self.extend_walk(end, &label, meter)?);
                        }
                    }
                }
                if arrive {
                    for end in paths.values() {
                        meter.charge()?;
                        if end.steps.len() > walk.steps.len() {
                            arrivals.push(end.clone());
                        }
                    }
                }
            }
            let inherited = if estimate.key == INF {
                INF
            } else {
                estimate.key.saturating_sub(1)
            };
            let flag = if preferred { PREFERRED } else { PLAIN };
            let steps = children.into_iter().map(|child| (child, remaining - 1));
            for (child, remaining) in steps.chain(arrivals.into_iter().map(|end| (end, 0))) {
                let child = Entry {
                    walk: child,
                    remaining,
                    own: None,
                    expanded: None,
                    paths: None,
                };
                frontier.file(inherited, flag, child, meter)?;
            }
            if preferred {
                let key = estimate.key;
                entry.own = Some(estimate);
                entry.expanded = Some(
                    local
                        .into_iter()
                        .chain(travel)
                        .map(|label| label.planned)
                        .collect(),
                );
                frontier.file(key, PLAIN, entry, meter)?;
            }
        }
        Ok(None)
    }
}

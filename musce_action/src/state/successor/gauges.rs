//! All clauses on a resolved slot compare the same two readings.

use super::*;
use crate::schema::GaugeRegionId;
use crate::{GaugeDirection, GaugeId};

type Key = (EntityId, GaugeId);

#[derive(Default)]
pub(super) struct Constraints(BTreeMap<Key, Requirement>);

#[derive(Default)]
struct Requirement {
    assignment: Option<Option<usize>>,
    direction: Option<GaugeDirection>,
    conflict: bool,
}

impl Requirement {
    fn holds(&self, before: Option<usize>, after: Option<usize>) -> bool {
        self.assignment.is_none_or(|value| value == after)
            && self.direction.is_none_or(|direction| {
                before.zip(after).is_some_and(|(a, b)| match direction {
                    GaugeDirection::Up => b > a,
                    GaugeDirection::Down => b < a,
                })
            })
    }
}

fn rank(
    state: &StateRegistry,
    node: &Node<'_>,
    key: &Key,
    meter: &mut Meter,
) -> Charged<Option<usize>> {
    let value = node
        .gauge_metered(state, &key.1, key.0, meter)
        .map_err(evaluation_abort)?;
    value
        .map(|v| state.value_index(&key.1, &v).map_err(evaluation_error))
        .transpose()
}

/// Each free slot walks outward from the prior rank. The last slot varies fastest.
struct Choice<'a> {
    key: &'a Key,
    regions: &'a [GaugeRegionId],
    descending: bool,
    index: usize,
}

impl Choice<'_> {
    fn value(&self) -> GaugeRegionId {
        let i = if self.descending {
            self.regions.len() - 1 - self.index
        } else {
            self.index
        };
        self.regions[i].clone()
    }
}

impl Constraints {
    pub(super) fn assign(&mut self, entity: EntityId, gauge: &GaugeId, value: Option<usize>) {
        let req = self.0.entry((entity, gauge.clone())).or_default();
        req.conflict |= req
            .assignment
            .replace(value)
            .is_some_and(|old| old != value);
    }

    pub(super) fn shift(&mut self, entity: EntityId, gauge: &GaugeId, direction: GaugeDirection) {
        let req = self.0.entry((entity, gauge.clone())).or_default();
        req.conflict |= req
            .direction
            .replace(direction)
            .is_some_and(|old| old != direction);
    }

    pub(super) async fn expand<'w>(
        &self,
        state: &StateRegistry,
        parent: &Node<'w>,
        mut child: Node<'w>,
        meter: &mut Meter,
        results: &ActionResults,
        sink: &mut Sink<'_, 'w>,
    ) -> Charged<ControlFlow<()>> {
        let mut choices = Vec::new();
        let mut derived = Vec::new();
        for (key, req) in &self.0 {
            meter.charge()?;
            if req.conflict {
                return Ok(ControlFlow::Continue(()));
            }
            let entry = &state.gauges[&key.1];
            if !child.contains(key.0) {
                if !req.holds(None, None) {
                    return Ok(ControlFlow::Continue(()));
                }
                continue;
            }
            let prior = if req.direction.is_some() {
                let Some(rank) = rank(state, parent, key, meter)? else {
                    return Ok(ControlFlow::Continue(()));
                };
                Some(rank)
            } else {
                None
            };
            if !entry.is_opaque() {
                derived.push((key, req, prior));
            } else if let Some(value) = req.assignment {
                if !req.holds(prior, value) {
                    return Ok(ControlFlow::Continue(()));
                }
                child
                    .gauge_edits
                    .insert(key.clone(), value.map(|i| entry.regions[i].clone()));
            } else {
                let start = prior.expect("a shift has a defined predecessor");
                let descending = req.direction == Some(GaugeDirection::Down);
                let regions = if descending {
                    &entry.regions[..start]
                } else {
                    &entry.regions[start + 1..]
                };
                if regions.is_empty() {
                    return Ok(ControlFlow::Continue(()));
                }
                choices.push(Choice {
                    key,
                    regions,
                    descending,
                    index: 0,
                });
            }
        }
        if choices.is_empty() && derived.is_empty() {
            meter.charge()?;
            return Ok(sink
                .emit(
                    Successor {
                        node: child,
                        results: results.clone(),
                    },
                    meter,
                )
                .await);
        }
        loop {
            meter.charge()?;
            for choice in &choices {
                meter.charge()?;
                child
                    .gauge_edits
                    .insert(choice.key.clone(), Some(choice.value()));
            }
            let mut valid = true;
            for &(key, req, prior) in &derived {
                if !req.holds(prior, rank(state, &child, key, meter)?) {
                    valid = false;
                    break;
                }
            }
            if valid {
                meter.charge()?;
                if sink
                    .emit(
                        Successor {
                            node: child.clone(),
                            results: results.clone(),
                        },
                        meter,
                    )
                    .await
                    .is_break()
                {
                    return Ok(ControlFlow::Break(()));
                }
            }
            let mut more = false;
            for choice in choices.iter_mut().rev() {
                meter.charge()?;
                choice.index += 1;
                if choice.index < choice.regions.len() {
                    more = true;
                    break;
                }
                choice.index = 0;
            }
            if !more {
                return Ok(ControlFlow::Continue(()));
            }
        }
    }
}

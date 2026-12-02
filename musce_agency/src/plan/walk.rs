//! D4.12's walks and D4.13's request: plan from what the actor perceives, then
//! from a walk to each room a rung names, nearest room first.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};
use std::ops::ControlFlow;

use musce_action::schema::{AffordanceSchema, Effect, Formula, GroundAction, RelationId, Term};
use musce_action::state::{Node, StateReads, WitnessDomain};
use musce_action::{Abort, AffordanceRegistry, Meter, Verdict};
use musce_core::{Containment, EntityId, Relation, World};

use super::{
    Bindings, PlanError, Planned, PlannedAction, Policy, Query, Route, RouteStep, Weights,
    admitted, known_inputs,
};

/// What an actor knows for one request: what it perceives now, then rungs of
/// wider knowledge, each tried only when every earlier one finds no route.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Knowledge {
    /// The goal's witness domain at each beat, and the Known values of the
    /// first plan, which starts where the actor is.
    pub here: Vec<EntityId>,
    pub rungs: Vec<Rung>,
}

impl Knowledge {
    /// Knowledge of what the actor perceives, with no rungs.
    pub fn here(here: Vec<EntityId>) -> Self {
        Self {
            here,
            rungs: Vec::new(),
        }
    }
}

/// An app's knowledge policy: what each actor knows when it pursues a goal.
/// A function from the world and the actor to what it perceives is a policy
/// with no rungs.
pub trait KnowledgePolicy {
    /// What `actor` perceives: the goal's witness domain at each beat, and the
    /// Known values of the first plan. Read at every beat.
    fn here(&self, world: &World, actor: EntityId) -> Vec<EntityId>;

    /// The rungs a plan climbs when `here` finds no route. Read only to plan.
    fn rungs(&self, _world: &World, _actor: EntityId) -> Vec<Rung> {
        Vec::new()
    }

    /// Both parts, for one plan.
    fn knowledge(&self, world: &World, actor: EntityId) -> Knowledge {
        Knowledge {
            here: self.here(world, actor),
            rungs: self.rungs(world, actor),
        }
    }
}

impl<F: Fn(&World, EntityId) -> Vec<EntityId>> KnowledgePolicy for F {
    fn here(&self, world: &World, actor: EntityId) -> Vec<EntityId> {
        self(world, actor)
    }
}

/// One rung of a request's knowledge (D4.13).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rung {
    /// The exits and rooms a walk may use.
    pub map: Vec<EntityId>,
    /// Each room a plan may start in, with the Known values there.
    pub rooms: BTreeMap<EntityId, Vec<EntityId>>,
}

/// A route prefix of canonical steps and the node it ends at (D4.12).
#[derive(Clone)]
pub(super) struct Walk<'w> {
    pub(super) node: Node<'w>,
    pub(super) prefix: Vec<PlannedAction>,
    pub(super) bindings: Bindings,
    pub(super) steps: Vec<RouteStep>,
    pub(super) cost: u64,
}

impl<'w> Walk<'w> {
    /// The empty walk at the world's root node.
    pub(super) fn root(world: &'w World) -> Self {
        Self {
            node: Node::new(world),
            prefix: Vec::new(),
            bindings: Bindings::default(),
            steps: Vec::new(),
            cost: 0,
        }
    }
}

/// Whether `schema` is a pure movement schema: admitted, with no results, and
/// with effects exactly `SetLocus(Actor, p)` and at most one
/// `SetRelation(Actor, containment, p)` for one input `p`. Such a step writes
/// only the actor's containment slot, which D4.10.2 leaves free.
fn pure_movement(query: &Query<'_>, schema: &AffordanceSchema) -> bool {
    let containment = RelationId::new(Containment::TARGET_TAG).expect("static relation id");
    let mut places = Vec::new();
    let (mut loci, mut contained) = (0, 0);
    for effect in schema.effects() {
        match effect {
            Effect::SetLocus {
                entity: Term::Actor,
                locus: Term::Input(place),
            } => {
                loci += 1;
                places.push(place);
            }
            Effect::SetRelation {
                source: Term::Actor,
                relation,
                target: Term::Input(place),
            } if *relation == containment => {
                contained += 1;
                places.push(place);
            }
            _ => return false,
        }
    }
    loci == 1
        && contained <= 1
        && places.windows(2).all(|pair| pair[0] == pair[1])
        && schema.results().next().is_none()
        && admitted(query.registry.state(), schema, query.policy)
}

impl<'q> Query<'q> {
    /// D4.13's walk search from `start`: one walk to each room the actor
    /// reaches by pure movement labels, least cost first with ties in filing
    /// order, passed to `visit`, which stops the search by breaking. A walk
    /// to a room extends `start`'s prefix, so its weights read that prefix.
    pub(super) fn walks<T>(
        &self,
        start: Walk<'q>,
        meter: &mut Meter,
        mut visit: impl FnMut(EntityId, &Walk<'q>, &mut Meter) -> Planned<ControlFlow<T>>,
    ) -> Planned<Option<T>> {
        let mut heap = BinaryHeap::new();
        let mut entries = Vec::new();
        meter.charge()?;
        heap.push(Reverse((start.cost, 0)));
        entries.push(Some(start));
        let mut reached = BTreeSet::new();
        while let Some(Reverse((_, filing))) = heap.pop() {
            meter.charge()?;
            let walk: Walk<'q> = entries[filing].take().expect("each filing pops once");
            meter.charge()?;
            let room = walk
                .node
                .locus(self.registry.state(), self.actor)
                .map_err(|error| Abort::Error(PlanError::Evaluation(error)))?;
            if let Some(room) = room {
                meter.charge()?;
                if !reached.insert(room) {
                    continue;
                }
                if let ControlFlow::Break(found) = visit(room, &walk, meter)? {
                    return Ok(Some(found));
                }
            }
            let labels = self.labels_where(
                &walk.node,
                &walk.prefix,
                &walk.bindings,
                |schema, _, _| Ok(!pure_movement(self, schema)),
                meter,
            )?;
            for label in labels {
                let schema = self.schema(&label.planned.affordance)?;
                meter.charge()?;
                let weight = self
                    .weights
                    .weight(self.world, &walk.prefix, &label.planned);
                let cost = walk
                    .cost
                    .checked_add(weight)
                    .ok_or(Abort::Error(PlanError::CostOverflow))?;
                let successors = self
                    .registry
                    .state()
                    .successors(&walk.node, schema, &label.action, meter)
                    .map_err(|abort| match abort {
                        Abort::Exhausted => Abort::Exhausted,
                        Abort::Error(error) => Abort::Error(PlanError::Successor(error)),
                    })?;
                for successor in successors {
                    let mut next = walk.clone();
                    next.bindings
                        .record(label.planned.step, schema, &successor.outcome);
                    next.prefix.push(label.planned.clone());
                    next.steps.push(RouteStep {
                        planned: label.planned.clone(),
                        action: label.action.clone(),
                        outcome: successor.outcome,
                    });
                    next.node = successor.node;
                    next.cost = cost;
                    meter.charge()?;
                    heap.push(Reverse((cost, entries.len())));
                    entries.push(Some(next));
                }
            }
        }
        Ok(None)
    }

    /// D4.9 from `walk`: this query's horizon counts the levels after it.
    fn plan_from(&self, walk: Walk<'q>, meter: &mut Meter) -> Planned<Option<Route>> {
        self.validate(meter)?;
        self.named_below(meter)?;
        let table = self.table(meter)?;
        self.guided(&table, walk, meter)
    }
}

/// The fixed context of a request (D4.13): a [`Query`] without its Known
/// values and witness domain, which each plan takes from the [`Knowledge`].
pub struct Request<'q> {
    pub registry: &'q AffordanceRegistry,
    pub world: &'q World,
    pub goal: &'q Formula,
    /// The most levels one plan takes after its walk.
    pub horizon: usize,
    pub weights: &'q dyn Weights,
    pub actor: EntityId,
    pub verdict: &'q Verdict,
    pub policy: Policy,
    pub excluded: Vec<GroundAction>,
}

impl<'q> Request<'q> {
    pub(super) fn query<'k>(&self, known: &'k [EntityId], horizon: usize) -> Query<'k>
    where
        'q: 'k,
    {
        Query {
            registry: self.registry,
            world: self.world,
            goal: self.goal,
            horizon,
            weights: self.weights,
            actor: self.actor,
            verdict: self.verdict,
            policy: self.policy,
            known: known_inputs(self.registry, known),
            witness: WitnessDomain::LiveKnown(known),
            excluded: self.excluded.clone(),
        }
    }

    /// D4.13: plan over what the actor perceives, then, rung by rung, from a
    /// walk to each room the rung names, nearest first. The first route
    /// found is the answer. `None` means no plan tried found a route, not
    /// that no route exists.
    pub fn plan(&self, knowledge: &Knowledge, meter: &mut Meter) -> Planned<Option<Route>> {
        if let Some(route) = self.query(&knowledge.here, self.horizon).plan(meter)? {
            return Ok(Some(route));
        }
        for rung in &knowledge.rungs {
            let found = self.query(&rung.map, self.horizon).walks(
                Walk::root(self.world),
                meter,
                |room, walk, meter| {
                    let Some(known) = rung.rooms.get(&room) else {
                        return Ok(ControlFlow::Continue(()));
                    };
                    let known = union(&rung.map, known);
                    Ok(
                        match self
                            .query(&known, self.horizon)
                            .plan_from(walk.clone(), meter)?
                        {
                            Some(route) => ControlFlow::Break(route),
                            None => ControlFlow::Continue(()),
                        },
                    )
                },
            )?;
            if found.is_some() {
                return Ok(found);
            }
        }
        Ok(None)
    }
}

/// `first` then the members of `second` it lacks, in order.
fn union(first: &[EntityId], second: &[EntityId]) -> Vec<EntityId> {
    let mut seen: BTreeSet<EntityId> = first.iter().copied().collect();
    first
        .iter()
        .copied()
        .chain(second.iter().copied().filter(|entity| seen.insert(*entity)))
        .collect()
}

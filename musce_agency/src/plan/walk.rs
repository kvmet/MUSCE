//! D4.12's walks and D4.13's travel steps and request: plan over what the
//! actor perceives, then over each wider rung of knowledge, with each step
//! free to walk to where it applies.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};
use std::ops::ControlFlow;

use musce_action::schema::{
    Action, AffordanceSchema, Condition, Effect, Formula, RelationId, Term,
};
use musce_action::state::{ActorPlace, Node, Reading, Slot, StateReads, WitnessDomain, stations};
use musce_action::{Abort, AffordanceRegistry, Meter, Verdict};
use musce_core::{Containment, EntityId, Relation, World};

use super::estimate::{Estimate, Filter, Table};
use super::guided::Edges;
use super::{
    Bindings, Label, PlanError, Planned, PlannedAction, Query, ResolutionPolicy, Route, RouteStep,
    Weights, admitted, evaluation, known_inputs,
};

/// What an actor knows for one request: what it perceives now, then rungs of
/// wider knowledge, each tried only when every earlier one finds no route.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Knowledge {
    /// The goal's witness domain at each turn, and the Known values of the
    /// first query. It must hold every witness of a goal the actor can bring
    /// about, because the driver checks the goal over it alone.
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
    /// What `actor` perceives: the goal's witness domain at each turn, and the
    /// Known values of the first query. Read at every turn.
    fn here(&self, world: &World, actor: EntityId) -> Vec<EntityId>;

    /// The rungs a request climbs when `here` finds no route. Read only to plan.
    fn rungs(&self, _world: &World, _actor: EntityId) -> Vec<Rung> {
        Vec::new()
    }

    /// Both parts, for one request.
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

/// One rung of a request's knowledge (D4.13): Known values added to what the
/// actor perceives and to every earlier rung, such as the rooms and exits a
/// walk may use and what the actor knows to be in them, and the beliefs this
/// rung's query starts from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rung {
    pub known: Vec<EntityId>,
    /// Remembered slots, applied in order over the live world for this rung
    /// alone. A belief about an entity the actor perceives is skipped, and so
    /// is one the live world has made impossible ([`BeliefError::stale`]).
    ///
    /// [`BeliefError::stale`]: musce_action::state::BeliefError::stale
    pub beliefs: Vec<(Slot, Reading)>,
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
    /// The empty walk at `node`.
    pub(super) fn root(node: Node<'w>) -> Self {
        Self {
            node,
            prefix: Vec::new(),
            bindings: Bindings::default(),
            steps: Vec::new(),
            cost: 0,
        }
    }
}

/// The first walk popped for each room. A prefix can change later edge costs.
pub(super) type Paths<'w> = BTreeMap<EntityId, Walk<'w>>;

/// Whether `schema` is a pure movement schema: admitted, with no results, and
/// with effects exactly `SetLocus(Actor, p)` and at most one
/// `SetRelation(Actor, containment, p)` for one input `p`. Such a step writes
/// only the actor's containment slot, which D4.10.2 leaves free.
pub(super) fn pure_movement(query: &Query<'_>, schema: &AffordanceSchema) -> bool {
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
                        .record(label.planned.step, schema, &successor.results);
                    next.prefix.push(label.planned.clone());
                    next.steps.push(RouteStep {
                        planned: label.planned.clone(),
                        action: label.action.clone(),
                        results: successor.results,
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

    /// The walk selected for each room, cheapest when edge costs are fixed.
    pub(super) fn paths(&self, start: Walk<'q>, meter: &mut Meter) -> Planned<Paths<'q>> {
        let mut paths = Paths::new();
        self.walks(start, meter, |room, walk, _| {
            paths.insert(room, walk.clone());
            Ok(ControlFlow::<()>::Continue(()))
        })?;
        Ok(paths)
    }

    /// The candidates at `node` for a step after a walk: each label of a
    /// schema other than pure movement, bound with the actor's place free,
    /// that `estimate` does not reject. A walk changes no atom, so a
    /// rejection at `node` holds at every walk's end.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn travel_candidates(
        &self,
        table: &Table,
        filter: &mut Filter,
        estimate: &mut Estimate,
        node: &Node<'_>,
        prefix: &[PlannedAction],
        bindings: &Bindings,
        meter: &mut Meter,
    ) -> Planned<Vec<Label>> {
        self.candidates_where(
            node,
            prefix,
            bindings,
            ActorPlace::Free,
            |schema, arguments, meter| {
                if arguments.is_empty() && pure_movement(self, schema) {
                    return Ok(true);
                }
                self.cut(table, filter, estimate, node, schema, arguments, meter)
            },
            meter,
        )
    }

    /// The walks in `paths` to `label`'s stations at `from`'s node other
    /// than the actor's room there, in room order. With no known station,
    /// every walk in `paths` qualifies, and the test at the walk's end decides.
    pub(super) fn stations_reached<'p>(
        &self,
        from: &Walk<'q>,
        label: &Label,
        paths: &'p Paths<'q>,
        meter: &mut Meter,
    ) -> Planned<Vec<&'p Walk<'q>>> {
        let schema = self.schema(&label.planned.affordance)?;
        let mut inputs: Vec<_> = schema.inputs().collect();
        inputs.sort_by_key(|parameter| parameter.slot());
        let chosen: Vec<_> = inputs
            .iter()
            .zip(label.action.inputs())
            .map(|(parameter, value)| (parameter.id(), value.as_entity()))
            .collect();
        let rooms = stations(
            self.registry.state(),
            &from.node,
            schema,
            self.actor,
            &chosen,
            meter,
        )
        .map_err(evaluation)?;
        let ends: Vec<&Walk<'q>> = match rooms {
            Some(rooms) => rooms.iter().filter_map(|room| paths.get(room)).collect(),
            None => paths.values().collect(),
        };
        Ok(ends
            .into_iter()
            .filter(|end| end.steps.len() > from.steps.len())
            .collect())
    }

    /// Whether a walk alone can change the goal's truth: the goal reads a
    /// locus, or a containment whose source may be the actor, and a walk
    /// moves the actor and what it carries.
    pub(super) fn arrives(&self) -> bool {
        let may_be_actor = |term: &Term| match term {
            Term::Actor | Term::Local(_) => true,
            Term::Constant(value) => value.as_entity() == Some(self.actor),
            Term::Input(_) | Term::Result(_) => false,
        };
        self.goal
            .conditions()
            .iter()
            .any(|condition| match condition {
                Condition::LocusOf { .. } => true,
                Condition::RelationTarget {
                    source, relation, ..
                } => relation.as_str() == Containment::TARGET_TAG && may_be_actor(source),
                Condition::ComponentPresent {
                    entity, component, ..
                } => component.as_str() == Containment::TARGET_TAG && may_be_actor(entity),
                _ => false,
            })
    }

    /// D4.9 over travel steps (D4.13), from `root`.
    pub(super) fn travel(&self, root: Node<'q>, meter: &mut Meter) -> Planned<Option<Route>> {
        self.validate(meter)?;
        self.named_below(meter)?;
        let table = self.table(meter)?;
        self.guided(&table, Edges::Travel, root, meter)
    }
}

/// The fixed context of a request (D4.13): a [`Query`] without its Known
/// values and witness domain, which each query takes from the [`Knowledge`].
pub struct Request<'q> {
    pub registry: &'q AffordanceRegistry,
    pub world: &'q World,
    pub goal: &'q Formula,
    /// The maximum number of levels. A walk and its following action share a level.
    pub horizon: usize,
    pub weights: &'q dyn Weights,
    pub actor: EntityId,
    pub verdict: &'q Verdict,
    pub policy: ResolutionPolicy,
    pub excluded: Vec<Action>,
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

    /// D4.13: plan over what the actor perceives, then over each rung added
    /// to everything before it, from the rung's beliefs. Each query's steps
    /// may walk to where they apply. The first route found is the answer. A
    /// rung's empty route is no route: the goal holds there only under
    /// knowledge the driver does not check it with. `None` means no query found
    /// a route, not that no route exists.
    pub fn plan(&self, knowledge: &Knowledge, meter: &mut Meter) -> Planned<Option<Route>> {
        let root = Node::new(self.world);
        if let Some(route) = self
            .query(&knowledge.here, self.horizon)
            .travel(root, meter)?
        {
            return Ok(Some(route));
        }
        let perceived: BTreeSet<EntityId> = knowledge.here.iter().copied().collect();
        let mut known = knowledge.here.clone();
        for rung in &knowledge.rungs {
            known = union(&known, &rung.known);
            let root = self.believed(&perceived, &rung.beliefs, meter)?;
            let route = self.query(&known, self.horizon).travel(root, meter)?;
            if let Some(route) = route.filter(|route| !route.steps.is_empty()) {
                return Ok(Some(route));
            }
        }
        Ok(None)
    }
}

impl<'q> Request<'q> {
    /// The live world with `beliefs` applied in order, skipping each about a
    /// `perceived` entity and each the node refuses as stale.
    fn believed(
        &self,
        perceived: &BTreeSet<EntityId>,
        beliefs: &[(Slot, Reading)],
        meter: &mut Meter,
    ) -> Planned<Node<'q>> {
        let mut node = Node::new(self.world);
        for (slot, reading) in beliefs {
            if perceived.contains(&slot.entity()) {
                continue;
            }
            match node.believe(self.registry.state(), slot.clone(), *reading, meter) {
                Ok(()) => {}
                Err(Abort::Error(error)) if error.stale() => {}
                Err(Abort::Error(error)) => return Err(Abort::Error(PlanError::Belief(error))),
                Err(Abort::Exhausted) => return Err(Abort::Exhausted),
            }
        }
        Ok(node)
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

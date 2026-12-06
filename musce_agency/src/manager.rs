//! The planning manager: when each actor replans, and how much planning one
//! tick spends. See `docs/architecture/agency/planning-manager.md`.

use std::collections::{BTreeMap, VecDeque};

use musce_action::schema::Formula;
use musce_action::{Meter, SystemCtx, Verdict};
use musce_core::{EntityId, World};

use crate::plan::{KnowledgePolicy, Weights};
use crate::{Driver, Next, Progress};

/// The manager's limits, in meter units and ticks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Config {
    /// Units one tick spends on planning. A plan that overruns the rest of a
    /// tick's budget finishes, and the overrun comes out of the next ticks.
    pub budget: u64,
    /// Units one plan may spend before it is abandoned.
    pub cutoff: u64,
    /// The most actions one plan holds.
    pub horizon: usize,
    /// Ticks after a plan attempt before the actor replans, so new knowledge
    /// can open a better route.
    pub stale_after: u64,
}

/// What a queued request asks of the plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Request {
    Plan,
    /// A staleness replan, which may retry groundings refused before.
    Refresh,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Running,
    /// The last plan found no route. Waits for a request.
    Abandoned,
    /// Stopped by an error or a mismatch. Waits for a new commitment.
    Stopped,
}

struct Pursuit {
    driver: Driver,
    request: Option<Request>,
    /// The tick of the last plan attempt; `None` before the first.
    planned_at: Option<u64>,
    state: State,
}

/// Holds every actor's pursuit and the queue of replan requests. It lives in
/// the world's resource store: [`Manager::scoped`] and [`Manager::run`] take it
/// out and put it back.
pub struct Manager {
    config: Config,
    pursuits: BTreeMap<EntityId, Pursuit>,
    queue: VecDeque<EntityId>,
    /// Units earlier ticks spent past their budget.
    debt: u64,
}

impl Manager {
    pub fn new(config: Config) -> Self {
        Self {
            config,
            pursuits: BTreeMap::new(),
            queue: VecDeque::new(),
            debt: 0,
        }
    }

    /// Run `f` with the manager in `world`'s resource store and the rest of
    /// the world, then put the manager back.
    pub fn scoped<R>(world: &mut World, f: impl FnOnce(&mut Manager, &mut World) -> R) -> R {
        let mut manager = world
            .take_resource::<Manager>()
            .expect("the app inserts the planning manager before the first tick");
        let result = f(&mut manager, world);
        world.insert_resource(manager);
        result
    }

    /// One tick of the manager in `world`'s resource store: see [`Manager::tick`].
    pub fn run(
        ctx: &mut SystemCtx<'_>,
        verdict: &Verdict,
        weights: &dyn Weights,
        knowledge: &dyn KnowledgePolicy,
    ) {
        let mut manager = ctx
            .world
            .take_resource::<Manager>()
            .expect("the app inserts the planning manager before the first tick");
        manager.tick(ctx, verdict, weights, knowledge);
        ctx.world.insert_resource(manager);
    }

    /// Commit `actor` to `goal`. A new goal, or the same goal after the pursuit
    /// stopped, starts a fresh pursuit and requests its plan; the actor idles
    /// until the plan runs. The same goal otherwise changes nothing.
    pub fn commit(&mut self, actor: EntityId, goal: Formula) {
        let queued = match self.pursuits.get(&actor) {
            Some(pursuit) if pursuit.driver.goal() == &goal && pursuit.state != State::Stopped => {
                return;
            }
            Some(pursuit) => pursuit.request.is_some(),
            None => false,
        };
        self.pursuits.insert(
            actor,
            Pursuit {
                driver: Driver::new(actor, goal, self.config.horizon, self.config.cutoff),
                request: Some(Request::Plan),
                planned_at: None,
                state: State::Running,
            },
        );
        if !queued {
            self.queue.push_back(actor);
        }
    }

    /// Request a replan for `actor`, which keeps running its route until the
    /// plan runs. Does nothing for an actor with no pursuit or a stopped one.
    pub fn request(&mut self, actor: EntityId) {
        if self
            .pursuits
            .get(&actor)
            .is_some_and(|pursuit| pursuit.state != State::Stopped)
        {
            self.enqueue(actor, Request::Plan);
        }
    }

    /// The goal of `actor`'s pursuit when its last plan found no route, so a
    /// drive can give that goal up.
    pub fn abandoned(&self, actor: EntityId) -> Option<&Formula> {
        self.pursuits
            .get(&actor)
            .filter(|pursuit| pursuit.state == State::Abandoned)
            .map(|pursuit| pursuit.driver.goal())
    }

    /// Drop `actor`'s pursuit and any request it has queued.
    pub fn release(&mut self, actor: EntityId) {
        if self.pursuits.remove(&actor).is_some() {
            self.queue.retain(|&queued| queued != actor);
        }
    }

    /// Keep only the pursuits of the actors `keep` accepts.
    pub fn retain(&mut self, mut keep: impl FnMut(EntityId) -> bool) {
        let dropped: Vec<EntityId> = self
            .pursuits
            .keys()
            .copied()
            .filter(|&actor| !keep(actor))
            .collect();
        for actor in dropped {
            self.release(actor);
        }
    }

    /// Request the stale replans, run one beat for each actor with a route,
    /// then plan queued requests, oldest first, within the tick's budget. A
    /// route planned this tick runs from the next. `knowledge` is the app's
    /// knowledge policy.
    pub fn tick(
        &mut self,
        ctx: &mut SystemCtx<'_>,
        verdict: &Verdict,
        weights: &dyn Weights,
        knowledge: &dyn KnowledgePolicy,
    ) {
        self.retain(|actor| ctx.world.contains(actor));
        self.request_stale(ctx.tick);
        self.beats(ctx, verdict, knowledge);
        self.plans(ctx, verdict, weights, knowledge);
    }

    fn request_stale(&mut self, tick: u64) {
        let stale: Vec<EntityId> = self
            .pursuits
            .iter()
            .filter(|(_, pursuit)| {
                pursuit.request.is_none()
                    && pursuit.state != State::Stopped
                    && pursuit
                        .planned_at
                        .is_some_and(|at| tick.saturating_sub(at) >= self.config.stale_after)
            })
            .map(|(&actor, _)| actor)
            .collect();
        for actor in stale {
            self.enqueue(actor, Request::Refresh);
        }
    }

    fn beats(
        &mut self,
        ctx: &mut SystemCtx<'_>,
        verdict: &Verdict,
        knowledge: &dyn KnowledgePolicy,
    ) {
        let running: Vec<EntityId> = self
            .pursuits
            .iter()
            .filter(|(_, pursuit)| pursuit.state == State::Running)
            .map(|(&actor, _)| actor)
            .collect();
        for actor in running {
            let pursuit = self.pursuits.get_mut(&actor).expect("collected above");
            let next = {
                let (world, registry) = ctx.planning();
                pursuit
                    .driver
                    .beat(registry, &knowledge.here(world, actor), world)
            };
            match next {
                Some(Next::Action(action)) => {
                    let result = ctx.perform(verdict, &action);
                    if let Err(error) = &result {
                        tracing::error!(error = %error, "pursuit action failed");
                    }
                    let (world, registry) = ctx.planning();
                    pursuit.driver.record(registry, world, &result);
                    if result.is_err() {
                        pursuit.state = State::Stopped;
                    }
                }
                Some(Next::Complete(Progress::Achieved)) => {}
                Some(Next::Complete(_)) => pursuit.state = State::Stopped,
                None => {
                    if pursuit.request.is_none() {
                        self.enqueue(actor, Request::Plan);
                    }
                }
            }
            if self.pursuits[&actor].state == State::Stopped {
                self.drop_request(actor);
            }
        }
    }

    fn plans(
        &mut self,
        ctx: &mut SystemCtx<'_>,
        verdict: &Verdict,
        weights: &dyn Weights,
        knowledge: &dyn KnowledgePolicy,
    ) {
        let mut available = self.config.budget.saturating_sub(self.debt);
        self.debt = self.debt.saturating_sub(self.config.budget);
        while available > 0 {
            let Some(actor) = self.queue.pop_front() else {
                break;
            };
            let Some(pursuit) = self.pursuits.get_mut(&actor) else {
                continue;
            };
            let Some(request) = pursuit.request.take() else {
                continue;
            };
            if request == Request::Refresh {
                pursuit.driver.refresh();
            }
            pursuit.planned_at = Some(ctx.tick);
            let mut meter = Meter::new(self.config.cutoff);
            let (world, registry) = ctx.planning();
            let outcome = pursuit.driver.plan(
                registry,
                verdict,
                weights,
                &knowledge.knowledge(world, actor),
                world,
                &mut meter,
            );
            pursuit.state = match outcome {
                None => State::Running,
                Some(Progress::Abandoned) => State::Abandoned,
                Some(_) => State::Stopped,
            };
            let spent = self.config.cutoff - meter.remaining();
            if spent > available {
                self.debt += spent - available;
                available = 0;
            } else {
                available -= spent;
            }
        }
    }

    /// Queue `request` for `actor`. A newer request replaces a queued one and
    /// keeps its place.
    fn enqueue(&mut self, actor: EntityId, request: Request) {
        let pursuit = self
            .pursuits
            .get_mut(&actor)
            .expect("only a pursued actor is queued");
        if pursuit.request.replace(request).is_none() {
            self.queue.push_back(actor);
        }
    }

    fn drop_request(&mut self, actor: EntityId) {
        if let Some(pursuit) = self.pursuits.get_mut(&actor)
            && pursuit.request.take().is_some()
        {
            self.queue.retain(|&queued| queued != actor);
        }
    }
}

#[cfg(test)]
mod tests;

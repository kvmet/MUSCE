//! The planning manager: when each actor replans, and how much planning one
//! tick spends. See `docs/architecture/agency/planning-manager.md`.

use std::collections::{BTreeMap, VecDeque};

use musce_action::schema::Formula;
use musce_action::{ConnectionId, Meter, SystemCtx, Verdict};
use musce_core::{EntityId, World};

use crate::plan::x1::pursuit::{self, Continuation, Update};
use crate::plan::{KnowledgePolicy, Weights};
use crate::{Driver, Next, Progress};

/// The manager's limits, in meter units and ticks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Config {
    /// Units one tick spends on planning. A planning run that overruns the rest of a
    /// tick's budget finishes, and the overrun comes out of the next ticks.
    pub budget: u64,
    /// Units one planning run may spend before reporting `Exhausted`.
    pub cutoff: u64,
    /// The most levels one route holds.
    pub horizon: usize,
    /// Ticks after a planning run before the actor replans, so new knowledge
    /// can open a better route.
    pub stale_after: u64,
}

/// What a queued replan asks of the planning run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Replan {
    Normal,
    /// A staleness replan, which may retry actions refused before.
    Stale,
}

/// Where a pursuit stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PursuitState {
    Running,
    /// The last request found no accepted route. Waits for a replan.
    Abandoned,
    Exhausted,
    ReplanLimit,
    /// Stopped by an error or a mismatch. Waits for the next `pursue`.
    Stopped,
}

enum Execution {
    Core(Box<Driver>),
    X1(Box<pursuit::Driver>),
}

struct Pursuit {
    driver: Execution,
    replan: Option<Replan>,
    /// The tick of the last planning run; `None` before the first.
    planned_at: Option<u64>,
    state: PursuitState,
    /// The connection whose verdict the pursuit plans and acts under; `None`
    /// for the verdict [`Manager::run`] takes.
    principal: Option<ConnectionId>,
}

/// Holds every actor's pursuit and the queue of replans. It lives in
/// the world's resource store: [`Manager::scoped`] and [`Manager::run`] take it
/// out and put it back.
pub struct Manager {
    config: Config,
    pursuits: BTreeMap<EntityId, Pursuit>,
    queue: VecDeque<EntityId>,
    /// Units earlier ticks spent past their budget.
    debt: u64,
    updates: Vec<(EntityId, Update)>,
}

impl Manager {
    pub fn new(config: Config) -> Self {
        Self {
            config,
            pursuits: BTreeMap::new(),
            queue: VecDeque::new(),
            debt: 0,
            updates: Vec::new(),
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

    /// Pursue `goal` for `actor` under the verdict [`Manager::run`] takes. A new
    /// goal, or the same goal after the pursuit stopped, starts a fresh pursuit
    /// and queues its first request; the actor idles until the request runs. The
    /// same goal otherwise changes nothing.
    pub fn pursue(&mut self, actor: EntityId, goal: Formula) {
        self.start(actor, goal, None);
    }

    /// Pursue `goal` for `actor` under `conn`'s verdict, read fresh for each
    /// planning run and turn, as [`Manager::pursue`] does otherwise. The pursuit
    /// ends when `conn` closes.
    pub fn pursue_as(&mut self, actor: EntityId, goal: Formula, conn: ConnectionId) {
        self.start(actor, goal, Some(conn));
    }

    fn start(&mut self, actor: EntityId, goal: Formula, principal: Option<ConnectionId>) {
        if let Some(p) = self.pursuits.get(&actor)
            && p.principal == principal
            && p.state != PursuitState::Stopped
            && matches!(&p.driver, Execution::Core(driver) if driver.goal() == &goal)
        {
            return;
        }
        self.install(
            actor,
            principal,
            Execution::Core(Box::new(Driver::new(
                actor,
                goal,
                self.config.horizon,
                self.config.cutoff,
            ))),
        );
    }

    /// Reoffering an active goal under the same principal preserves its route and refusals.
    pub fn pursue_x1(
        &mut self,
        actor: EntityId,
        principal: Option<ConnectionId>,
        request: pursuit::Request,
    ) {
        if let Some(p) = self.pursuits.get(&actor)
            && p.principal == principal
            && p.state != PursuitState::Stopped
            && matches!(&p.driver, Execution::X1(driver) if driver.goal().same_request(&request.goal))
        {
            return;
        }
        self.install(
            actor,
            principal,
            Execution::X1(Box::new(pursuit::Driver::new(
                actor,
                self.config.horizon,
                request,
            ))),
        );
    }

    /// A commit and its subsequent replan can both report in the same tick.
    pub fn x1_updates(&self) -> &[(EntityId, Update)] {
        &self.updates
    }

    fn install(&mut self, actor: EntityId, principal: Option<ConnectionId>, driver: Execution) {
        let queued = self
            .pursuits
            .get(&actor)
            .is_some_and(|p| p.replan.is_some());
        self.pursuits.insert(
            actor,
            Pursuit {
                driver,
                replan: Some(Replan::Normal),
                planned_at: None,
                state: PursuitState::Running,
                principal,
            },
        );
        if !queued {
            self.queue.push_back(actor);
        }
    }

    /// Queue a replan for `actor`, which keeps running its route until the
    /// replan runs. Does nothing for an actor with no pursuit or a stopped one.
    pub fn replan(&mut self, actor: EntityId) {
        if self
            .pursuits
            .get(&actor)
            .is_some_and(|pursuit| pursuit.state != PursuitState::Stopped)
        {
            self.enqueue(actor, Replan::Normal);
        }
    }

    /// The goal of `actor`'s pursuit when its last request found no accepted route.
    pub fn abandoned(&self, actor: EntityId) -> Option<&Formula> {
        self.pursuits
            .get(&actor)
            .filter(|pursuit| pursuit.state == PursuitState::Abandoned)
            .and_then(|pursuit| match &pursuit.driver {
                Execution::Core(driver) => Some(driver.goal()),
                Execution::X1(driver) => match driver.goal() {
                    pursuit::Objective::State(f) => Some(f),
                    _ => None,
                },
            })
    }

    /// Where `actor`'s pursuit stands; `None` when it has none.
    pub fn state(&self, actor: EntityId) -> Option<PursuitState> {
        self.pursuits.get(&actor).map(|pursuit| pursuit.state)
    }

    /// Each actor whose pursuit runs under a connection's verdict, with that
    /// connection.
    pub fn principals(&self) -> impl Iterator<Item = (EntityId, ConnectionId)> + '_ {
        self.pursuits
            .iter()
            .filter_map(|(&actor, pursuit)| Some((actor, pursuit.principal?)))
    }

    /// Drop `actor`'s pursuit and any replan it has queued.
    pub fn release(&mut self, actor: EntityId) {
        if self
            .pursuits
            .remove(&actor)
            .is_some_and(|p| p.replan.is_some())
        {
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

    /// Drop the pursuits of dead actors and of closed connections, queue the
    /// stale replans, run one turn for each actor with a route that has not
    /// acted this tick, then run queued replans, oldest first, within the tick's
    /// budget. A route planned this tick runs from the next. `verdict` is the
    /// verdict of a pursuit with no principal; `knowledge` is the app's
    /// knowledge policy.
    pub fn tick(
        &mut self,
        ctx: &mut SystemCtx<'_>,
        verdict: &Verdict,
        weights: &dyn Weights,
        knowledge: &dyn KnowledgePolicy,
    ) {
        self.updates.clear();
        let closed: Vec<EntityId> = self
            .principals()
            .filter(|&(_, conn)| ctx.verdict_of(conn).is_none())
            .map(|(actor, _)| actor)
            .collect();
        for actor in closed {
            self.release(actor);
        }
        let (world, registry) = ctx.planning();
        let mut finished = Vec::new();
        for (&actor, p) in &self.pursuits {
            if let Execution::X1(driver) = &p.driver
                && p.state != PursuitState::Stopped
                && (p.state != PursuitState::Running || !world.contains(actor) || ctx.acted(actor))
                && let Some(update) = driver.check(registry, world)
            {
                finished.push((actor, update));
            }
        }
        for (actor, update) in finished {
            self.record_x1(actor, update);
        }
        self.retain(|actor| world.contains(actor));
        self.replan_stale(ctx.tick);
        self.turns(ctx, verdict, knowledge);
        self.plans(ctx, verdict, weights, knowledge);
    }

    fn replan_stale(&mut self, tick: u64) {
        let stale: Vec<EntityId> = self
            .pursuits
            .iter()
            .filter(|(_, pursuit)| {
                pursuit.replan.is_none()
                    && pursuit.state != PursuitState::Stopped
                    && pursuit
                        .planned_at
                        .is_some_and(|at| tick.saturating_sub(at) >= self.config.stale_after)
            })
            .map(|(&actor, _)| actor)
            .collect();
        for actor in stale {
            self.enqueue(actor, Replan::Stale);
        }
    }

    fn turns(
        &mut self,
        ctx: &mut SystemCtx<'_>,
        verdict: &Verdict,
        knowledge: &dyn KnowledgePolicy,
    ) {
        let running: Vec<EntityId> = self
            .pursuits
            .iter()
            .filter(|(actor, pursuit)| {
                pursuit.state == PursuitState::Running && !ctx.acted(**actor)
            })
            .map(|(&actor, _)| actor)
            .collect();
        for actor in running {
            let pursuit = self.pursuits.get_mut(&actor).expect("collected above");
            let verdict = &principal_verdict(ctx, pursuit.principal, verdict);
            let driver = match &mut pursuit.driver {
                Execution::Core(driver) => driver,
                Execution::X1(driver) => {
                    let update = driver.turn(ctx, verdict, &mut Meter::new(self.config.cutoff));
                    if let Some(update) = update {
                        self.record_x1(actor, update);
                    } else if pursuit.replan.is_none() {
                        self.enqueue(actor, Replan::Normal);
                    }
                    continue;
                }
            };
            let (world, registry) = ctx.planning();
            let next = driver.turn(registry, verdict, &knowledge.here(world, actor), world);
            match next {
                Some(Next::Action(action)) => {
                    let result = ctx.perform(verdict, &action);
                    if let Err(error) = &result {
                        tracing::error!(error = %error, "pursuit action failed");
                    }
                    let (world, registry) = ctx.planning();
                    driver.record(registry, world, &result);
                    if result.is_err() {
                        pursuit.state = PursuitState::Stopped;
                    }
                }
                Some(Next::Complete(Progress::Achieved) | Next::Blocked(_)) => {}
                Some(Next::Complete(_)) => pursuit.state = PursuitState::Stopped,
                None | Some(Next::Stale(_) | Next::Excluded(_)) => {
                    if pursuit.replan.is_none() {
                        self.enqueue(actor, Replan::Normal);
                    }
                }
            }
            if self.pursuits[&actor].state == PursuitState::Stopped {
                self.drop_replan(actor);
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
            let Some(replan) = pursuit.replan.take() else {
                continue;
            };
            let verdict = &principal_verdict(ctx, pursuit.principal, verdict);
            pursuit.planned_at = Some(ctx.tick);
            let mut meter = Meter::new(self.config.cutoff);
            let (world, registry) = ctx.planning();
            match &mut pursuit.driver {
                Execution::Core(driver) => {
                    if replan == Replan::Stale {
                        driver.refresh();
                    }
                    let outcome = driver.plan(
                        registry,
                        verdict,
                        weights,
                        &knowledge.knowledge(world, actor),
                        world,
                        &mut meter,
                    );
                    pursuit.state = match outcome {
                        None => PursuitState::Running,
                        Some(Progress::Abandoned) => PursuitState::Abandoned,
                        Some(Progress::Exhausted) => PursuitState::Exhausted,
                        Some(Progress::ReplanLimit) => PursuitState::ReplanLimit,
                        Some(_) => PursuitState::Stopped,
                    };
                }
                Execution::X1(driver) => {
                    if replan == Replan::Stale {
                        driver.refresh();
                    }
                    let update = driver.plan(registry, world, verdict, &mut meter);
                    self.record_x1(actor, update);
                }
            }
            let spent = self.config.cutoff - meter.remaining();
            if spent > available {
                self.debt += spent - available;
                available = 0;
            } else {
                available -= spent;
            }
        }
    }

    fn record_x1(&mut self, actor: EntityId, update: Update) {
        let p = self.pursuits.get_mut(&actor).expect("active pursuit");
        match &update {
            Update::Achieved
            | Update::Committed {
                next: Continuation::Achieved,
                ..
            } => self.release(actor),
            Update::PlanError(_)
            | Update::PerformError(_)
            | Update::Committed {
                next: Continuation::Error(_),
                ..
            } => {
                p.state = PursuitState::Stopped;
                if let Execution::X1(driver) = &mut p.driver {
                    driver.discard_tail();
                }
                self.drop_replan(actor);
            }
            Update::Planned { .. } | Update::EmptyBelief(_) => p.state = PursuitState::Running,
            Update::NoRoute => p.state = PursuitState::Abandoned,
            Update::SearchExhausted(_) | Update::DispatchExhausted => {
                p.state = PursuitState::Exhausted;
            }
            Update::ReplanLimit => p.state = PursuitState::ReplanLimit,
            Update::Committed {
                next: Continuation::Keep | Continuation::Replayed,
                ..
            } => {}
            Update::Blocked | Update::Stale | Update::Refused(..) | Update::Committed { .. } => {
                if p.replan.is_none() {
                    self.enqueue(actor, Replan::Normal);
                }
            }
        }
        self.updates.push((actor, update));
    }

    /// Queue `replan` for `actor`. A newer replan replaces a queued one and
    /// keeps its place.
    fn enqueue(&mut self, actor: EntityId, replan: Replan) {
        let pursuit = self
            .pursuits
            .get_mut(&actor)
            .expect("only a pursued actor is queued");
        if pursuit.replan.replace(replan).is_none() {
            self.queue.push_back(actor);
        }
    }

    fn drop_replan(&mut self, actor: EntityId) {
        if let Some(pursuit) = self.pursuits.get_mut(&actor)
            && pursuit.replan.take().is_some()
        {
            self.queue.retain(|&queued| queued != actor);
        }
    }
}

/// The verdict a pursuit runs under: its principal's, or `default`. The tick drops
/// a pursuit whose principal closed before any turn or planning run reads this.
fn principal_verdict(
    ctx: &SystemCtx<'_>,
    principal: Option<ConnectionId>,
    default: &Verdict,
) -> Verdict {
    match principal {
        Some(conn) => ctx
            .verdict_of(conn)
            .expect("the tick dropped the pursuits of closed connections"),
        None => default.clone(),
    }
}

#[cfg(test)]
mod tests;

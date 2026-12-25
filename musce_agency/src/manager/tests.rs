use std::cell::Cell;
use std::time::SystemTime;

use musce_action::schema::{ComponentId, Condition, Term};
use musce_action::{CapRegistry, EventBatch, Gate, NoSessions, SessionView};
use musce_core::{EntityBuilder, Locus};

use super::*;
use crate::driver::tests::{ExecutionFixture, execution_fixture, gated_fixture};
use crate::plan::{KnowledgePolicy, Unit};

const ROOMY: Config = Config {
    budget: u64::MAX,
    cutoff: 1_000_000,
    horizon: 2,
    stale_after: 1_000,
};

/// Run one manager tick at `tick` with no connections.
fn tick(
    manager: &mut Manager,
    fixture: &mut ExecutionFixture,
    tick: u64,
    known: &dyn KnowledgePolicy,
) {
    tick_on(manager, fixture, tick, known, &NoSessions);
}

/// Run one manager tick at `tick` over the session floor `floor`.
fn tick_on(
    manager: &mut Manager,
    fixture: &mut ExecutionFixture,
    tick: u64,
    known: &dyn KnowledgePolicy,
    floor: &dyn SessionView,
) {
    let mut out = EventBatch::default();
    let mut ctx = SystemCtx::new(
        &mut fixture.world,
        &fixture.registry,
        tick,
        SystemTime::UNIX_EPOCH,
        &[],
        &mut out,
    )
    .with_sessions(floor);
    manager.tick(&mut ctx, &Verdict::guest(), &Unit, known);
}

/// A session floor: the actors that acted this tick and each open connection's
/// verdict.
#[derive(Default)]
struct Floor {
    acted: Vec<EntityId>,
    open: Vec<(ConnectionId, Verdict)>,
}

impl SessionView for Floor {
    fn acted(&self, actor: EntityId) -> bool {
        self.acted.contains(&actor)
    }

    fn verdict_of(&self, conn: ConnectionId) -> Option<Verdict> {
        self.open
            .iter()
            .find(|(open, _)| *open == conn)
            .map(|(_, verdict)| verdict.clone())
    }
}

fn state(manager: &Manager, actor: EntityId) -> PursuitState {
    manager.pursuits[&actor].state
}

fn routed(manager: &Manager, actor: EntityId) -> bool {
    manager.pursuits[&actor].planned_at.is_some()
}

#[test]
fn a_pursued_route_runs_one_turn_per_tick_from_the_tick_after_its_request() {
    let mut fixture = execution_fixture(true, false);
    let known = [fixture.item, fixture.good];
    let all = |_: &World, _: EntityId| known.to_vec();
    let mut manager = Manager::new(ROOMY);
    manager.pursue(fixture.actor, fixture.goal.clone());

    tick(&mut manager, &mut fixture, 1, &all);
    assert!(routed(&manager, fixture.actor));
    assert_eq!(fixture.world.container_of(fixture.item), None);

    tick(&mut manager, &mut fixture, 2, &all);
    assert_eq!(
        fixture.world.container_of(fixture.item),
        Some(fixture.actor)
    );
    assert!(!fixture.world.has::<Locus>(fixture.actor));

    tick(&mut manager, &mut fixture, 3, &all);
    assert!(fixture.world.has::<Locus>(fixture.actor));
    assert_eq!(state(&manager, fixture.actor), PursuitState::Running);
}

#[test]
fn a_refusal_requests_a_plan_that_keeps_the_exclusion() {
    let mut fixture = execution_fixture(true, true);
    let known = [fixture.item, fixture.bad, fixture.good];
    let all = |_: &World, _: EntityId| known.to_vec();
    let mut manager = Manager::new(ROOMY);
    manager.pursue(fixture.actor, fixture.goal.clone());

    // Plan, take, then the refused finish with the bad tool.
    for at in 1..=3 {
        tick(&mut manager, &mut fixture, at, &all);
    }
    assert!(!fixture.world.has::<Locus>(fixture.actor));
    // The turn finds no route and queues a replan, which avoids the bad tool.
    tick(&mut manager, &mut fixture, 4, &all);
    tick(&mut manager, &mut fixture, 5, &all);
    assert!(fixture.world.has::<Locus>(fixture.actor));
}

#[test]
fn a_stale_replan_retries_a_refused_action() {
    let mut fixture = execution_fixture(true, true);
    let known = [fixture.item, fixture.bad];
    let some = |_: &World, _: EntityId| known.to_vec();
    let mut manager = Manager::new(Config {
        stale_after: 10,
        ..ROOMY
    });
    manager.pursue(fixture.actor, fixture.goal.clone());

    // Plan, take, refused finish, then a replan that finds nothing.
    for at in 1..=4 {
        tick(&mut manager, &mut fixture, at, &some);
    }
    assert_eq!(state(&manager, fixture.actor), PursuitState::Abandoned);
    assert_eq!(manager.abandoned(fixture.actor), Some(&fixture.goal));
    assert_eq!(manager.pursuits[&fixture.actor].planned_at, Some(4));

    // An abandoned pursuit does not replan every tick.
    for at in 5..14 {
        tick(&mut manager, &mut fixture, at, &some);
    }
    assert_eq!(manager.pursuits[&fixture.actor].planned_at, Some(4));

    // Ten ticks after the last attempt it replans and may try the bad tool again.
    tick(&mut manager, &mut fixture, 14, &some);
    assert_eq!(manager.pursuits[&fixture.actor].planned_at, Some(14));
    assert_eq!(state(&manager, fixture.actor), PursuitState::Running);
    assert_eq!(manager.abandoned(fixture.actor), None);
}

#[test]
fn a_cutoff_is_not_evidence_that_the_goal_is_unreachable() {
    let mut fixture = execution_fixture(true, false);
    let known = [fixture.item, fixture.good];
    let all = |_: &World, _: EntityId| known.to_vec();
    let mut manager = Manager::new(Config { cutoff: 1, ..ROOMY });
    manager.pursue(fixture.actor, fixture.goal.clone());
    tick(&mut manager, &mut fixture, 1, &all);
    assert_eq!(manager.abandoned(fixture.actor), None);
    assert_eq!(manager.state(fixture.actor), Some(PursuitState::Exhausted));
}

#[test]
fn the_budget_carries_an_overrun_into_later_ticks() {
    let mut fixture = execution_fixture(true, false);
    let other = fixture.world.spawn(EntityBuilder::new()).unwrap();
    let known = [fixture.item, fixture.good];
    let all = |_: &World, _: EntityId| known.to_vec();
    let mut manager = Manager::new(Config { budget: 1, ..ROOMY });
    manager.pursue(fixture.actor, fixture.goal.clone());
    manager.pursue(other, fixture.goal.clone());

    tick(&mut manager, &mut fixture, 1, &all);
    assert!(routed(&manager, fixture.actor));
    assert!(!routed(&manager, other));
    let debt = manager.debt;
    assert!(debt > 0);

    // Each later tick pays one unit of debt and plans nothing until it is paid.
    for at in 2..=debt + 1 {
        tick(&mut manager, &mut fixture, at, &all);
        assert!(!routed(&manager, other));
    }
    assert_eq!(manager.debt, 0);
    tick(&mut manager, &mut fixture, debt + 2, &all);
    assert!(routed(&manager, other));
}

#[test]
fn a_newer_request_keeps_the_older_ones_place() {
    let fixture = execution_fixture(true, false);
    let other = EntityId(fixture.actor.0 + 100);
    let mut manager = Manager::new(ROOMY);
    manager.pursue(fixture.actor, fixture.goal.clone());
    manager.pursue(other, fixture.goal.clone());
    manager.replan(fixture.actor);
    manager.pursue(fixture.actor, fixture.goal.clone());
    assert_eq!(Vec::from(manager.queue.clone()), vec![fixture.actor, other]);
}

#[test]
fn a_new_goal_replaces_the_pursuit_and_the_same_goal_changes_nothing() {
    let fixture = execution_fixture(true, false);
    let mut manager = Manager::new(ROOMY);
    manager.pursue(fixture.actor, fixture.goal.clone());
    manager.pursuits.get_mut(&fixture.actor).unwrap().planned_at = Some(7);
    manager.pursue(fixture.actor, fixture.goal.clone());
    assert_eq!(manager.pursuits[&fixture.actor].planned_at, Some(7));

    manager.pursue(fixture.actor, Formula::default());
    assert_eq!(manager.pursuits[&fixture.actor].planned_at, None);
    assert_eq!(manager.queue.len(), 1);
}

#[test]
fn a_stopped_pursuit_restarts_on_the_same_goal() {
    let fixture = execution_fixture(true, false);
    let mut manager = Manager::new(ROOMY);
    manager.pursue(fixture.actor, fixture.goal.clone());
    manager.drop_replan(fixture.actor);
    manager.pursuits.get_mut(&fixture.actor).unwrap().state = PursuitState::Stopped;
    manager.replan(fixture.actor);
    assert!(manager.queue.is_empty());

    manager.pursue(fixture.actor, fixture.goal.clone());
    assert_eq!(state(&manager, fixture.actor), PursuitState::Running);
    assert_eq!(Vec::from(manager.queue.clone()), vec![fixture.actor]);
}

#[test]
fn a_destroyed_actor_loses_its_pursuit() {
    let mut fixture = execution_fixture(true, false);
    let known = [fixture.item, fixture.good];
    let all = |_: &World, _: EntityId| known.to_vec();
    let mut manager = Manager::new(ROOMY);
    manager.pursue(fixture.actor, fixture.goal.clone());
    fixture.world.despawn(fixture.actor);
    tick(&mut manager, &mut fixture, 1, &all);
    assert!(manager.pursuits.is_empty());
    assert!(manager.queue.is_empty());
}

#[test]
fn knowledge_is_read_at_each_plan() {
    let mut fixture = execution_fixture(true, false);
    let item = fixture.item;
    let good = fixture.good;
    let sees_tool = Cell::new(false);
    let known = |_: &World, _: EntityId| {
        if sees_tool.get() {
            vec![item, good]
        } else {
            vec![item]
        }
    };
    let mut manager = Manager::new(ROOMY);
    manager.pursue(fixture.actor, fixture.goal.clone());
    tick(&mut manager, &mut fixture, 1, &known);
    assert_eq!(state(&manager, fixture.actor), PursuitState::Abandoned);

    sees_tool.set(true);
    manager.replan(fixture.actor);
    tick(&mut manager, &mut fixture, 2, &known);
    assert_eq!(state(&manager, fixture.actor), PursuitState::Running);
}

#[test]
fn an_actor_that_acted_this_tick_gets_no_turn() {
    let mut fixture = execution_fixture(true, false);
    let known = [fixture.item, fixture.good];
    let all = |_: &World, _: EntityId| known.to_vec();
    let mut manager = Manager::new(ROOMY);
    manager.pursue(fixture.actor, fixture.goal.clone());
    tick(&mut manager, &mut fixture, 1, &all);

    let acted = Floor {
        acted: vec![fixture.actor],
        ..Floor::default()
    };
    tick_on(&mut manager, &mut fixture, 2, &all, &acted);
    assert_eq!(fixture.world.container_of(fixture.item), None);

    tick(&mut manager, &mut fixture, 3, &all);
    assert_eq!(
        fixture.world.container_of(fixture.item),
        Some(fixture.actor)
    );
}

/// `finish` needs the `build` cap. The player's pursuit finds no route while
/// the connection lacks it, and finishes once the connection holds it.
#[test]
fn a_player_pursuit_plans_and_acts_under_the_connections_verdict() {
    let mut caps = CapRegistry::new();
    let build = caps.register("build");
    let mut fixture = gated_fixture(true, false, Gate::Cap(build));
    let known = [fixture.item, fixture.good];
    let all = |_: &World, _: EntityId| known.to_vec();
    let conn = ConnectionId(1);
    let guest = Floor {
        open: vec![(conn, Verdict::guest())],
        ..Floor::default()
    };
    let builder = Floor {
        open: vec![(conn, Verdict::new([build].into_iter().collect(), false))],
        ..Floor::default()
    };
    let mut manager = Manager::new(ROOMY);
    manager.pursue_as(fixture.actor, fixture.goal.clone(), conn);

    tick_on(&mut manager, &mut fixture, 1, &all, &guest);
    assert_eq!(manager.state(fixture.actor), Some(PursuitState::Abandoned));

    manager.replan(fixture.actor);
    for at in 2..=4 {
        tick_on(&mut manager, &mut fixture, at, &all, &builder);
    }
    assert!(fixture.world.has::<Locus>(fixture.actor));
    assert_eq!(
        manager.principals().collect::<Vec<_>>(),
        [(fixture.actor, conn)]
    );
}

#[test]
fn a_closed_connection_ends_its_pursuit() {
    let mut fixture = execution_fixture(true, false);
    let known = [fixture.item, fixture.good];
    let all = |_: &World, _: EntityId| known.to_vec();
    let mut manager = Manager::new(ROOMY);
    manager.pursue_as(fixture.actor, fixture.goal.clone(), ConnectionId(1));
    tick(&mut manager, &mut fixture, 1, &all);
    assert_eq!(manager.state(fixture.actor), None);
    assert!(manager.queue.is_empty());
}

/// A goal over a component the vocabulary does not model is a goal error,
/// which stops the pursuit.
#[test]
fn the_state_reports_a_stopped_pursuit() {
    let mut fixture = execution_fixture(true, false);
    let all = |_: &World, _: EntityId| Vec::new();
    let unmodeled = Formula::all(vec![Condition::ComponentPresent {
        entity: Term::Actor,
        component: ComponentId::new("unmodeled").unwrap(),
        present: true,
    }]);
    let mut manager = Manager::new(ROOMY);
    manager.pursue(fixture.actor, unmodeled);
    tick(&mut manager, &mut fixture, 1, &all);
    assert_eq!(manager.state(fixture.actor), Some(PursuitState::Stopped));
}

mod x1;

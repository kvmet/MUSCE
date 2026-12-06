use std::cell::Cell;
use std::time::SystemTime;

use musce_action::Outbound;
use musce_core::{EntityBuilder, Locus};

use super::*;
use crate::driver::tests::{ExecutionFixture, execution_fixture};
use crate::plan::{KnowledgePolicy, Unit};

const ROOMY: Config = Config {
    budget: u64::MAX,
    cutoff: 1_000_000,
    horizon: 2,
    stale_after: 1_000,
};

/// Run one manager tick at `tick`.
fn tick(
    manager: &mut Manager,
    fixture: &mut ExecutionFixture,
    tick: u64,
    known: &dyn KnowledgePolicy,
) {
    let mut out: Vec<Outbound> = Vec::new();
    let mut ctx = SystemCtx::new(
        &mut fixture.world,
        &fixture.registry,
        tick,
        SystemTime::UNIX_EPOCH,
        &[],
        &mut out,
    );
    manager.tick(&mut ctx, &Verdict::guest(), &Unit, known);
}

fn state(manager: &Manager, actor: EntityId) -> State {
    manager.pursuits[&actor].state
}

fn routed(manager: &Manager, actor: EntityId) -> bool {
    manager.pursuits[&actor].planned_at.is_some()
}

#[test]
fn a_committed_route_runs_one_beat_per_tick_from_the_tick_after_its_plan() {
    let mut fixture = execution_fixture(true, false);
    let known = [fixture.item, fixture.good];
    let all = |_: &World, _: EntityId| known.to_vec();
    let mut manager = Manager::new(ROOMY);
    manager.commit(fixture.actor, fixture.goal.clone());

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
    assert_eq!(state(&manager, fixture.actor), State::Running);
}

#[test]
fn a_refusal_requests_a_plan_that_keeps_the_exclusion() {
    let mut fixture = execution_fixture(true, true);
    let known = [fixture.item, fixture.bad, fixture.good];
    let all = |_: &World, _: EntityId| known.to_vec();
    let mut manager = Manager::new(ROOMY);
    manager.commit(fixture.actor, fixture.goal.clone());

    // Plan, take, then the refused finish with the bad tool.
    for at in 1..=3 {
        tick(&mut manager, &mut fixture, at, &all);
    }
    assert!(!fixture.world.has::<Locus>(fixture.actor));
    // The beat finds no route and requests a plan, which avoids the bad tool.
    tick(&mut manager, &mut fixture, 4, &all);
    tick(&mut manager, &mut fixture, 5, &all);
    assert!(fixture.world.has::<Locus>(fixture.actor));
}

#[test]
fn a_staleness_replan_retries_a_refused_grounding() {
    let mut fixture = execution_fixture(true, true);
    let known = [fixture.item, fixture.bad];
    let some = |_: &World, _: EntityId| known.to_vec();
    let mut manager = Manager::new(Config {
        stale_after: 10,
        ..ROOMY
    });
    manager.commit(fixture.actor, fixture.goal.clone());

    // Plan, take, refused finish, then a replan that finds nothing.
    for at in 1..=4 {
        tick(&mut manager, &mut fixture, at, &some);
    }
    assert_eq!(state(&manager, fixture.actor), State::Abandoned);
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
    assert_eq!(state(&manager, fixture.actor), State::Running);
    assert_eq!(manager.abandoned(fixture.actor), None);
}

#[test]
fn the_budget_carries_an_overrun_into_later_ticks() {
    let mut fixture = execution_fixture(true, false);
    let other = fixture.world.spawn(EntityBuilder::new()).unwrap();
    let known = [fixture.item, fixture.good];
    let all = |_: &World, _: EntityId| known.to_vec();
    let mut manager = Manager::new(Config { budget: 1, ..ROOMY });
    manager.commit(fixture.actor, fixture.goal.clone());
    manager.commit(other, fixture.goal.clone());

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
    manager.commit(fixture.actor, fixture.goal.clone());
    manager.commit(other, fixture.goal.clone());
    manager.request(fixture.actor);
    manager.commit(fixture.actor, fixture.goal.clone());
    assert_eq!(Vec::from(manager.queue.clone()), vec![fixture.actor, other]);
}

#[test]
fn a_new_goal_replaces_the_pursuit_and_the_same_goal_changes_nothing() {
    let fixture = execution_fixture(true, false);
    let mut manager = Manager::new(ROOMY);
    manager.commit(fixture.actor, fixture.goal.clone());
    manager.pursuits.get_mut(&fixture.actor).unwrap().planned_at = Some(7);
    manager.commit(fixture.actor, fixture.goal.clone());
    assert_eq!(manager.pursuits[&fixture.actor].planned_at, Some(7));

    manager.commit(fixture.actor, Formula::default());
    assert_eq!(manager.pursuits[&fixture.actor].planned_at, None);
    assert_eq!(manager.queue.len(), 1);
}

#[test]
fn a_stopped_pursuit_restarts_on_the_same_goal() {
    let fixture = execution_fixture(true, false);
    let mut manager = Manager::new(ROOMY);
    manager.commit(fixture.actor, fixture.goal.clone());
    manager.drop_request(fixture.actor);
    manager.pursuits.get_mut(&fixture.actor).unwrap().state = State::Stopped;
    manager.request(fixture.actor);
    assert!(manager.queue.is_empty());

    manager.commit(fixture.actor, fixture.goal.clone());
    assert_eq!(state(&manager, fixture.actor), State::Running);
    assert_eq!(Vec::from(manager.queue.clone()), vec![fixture.actor]);
}

#[test]
fn a_destroyed_actor_loses_its_pursuit() {
    let mut fixture = execution_fixture(true, false);
    let known = [fixture.item, fixture.good];
    let all = |_: &World, _: EntityId| known.to_vec();
    let mut manager = Manager::new(ROOMY);
    manager.commit(fixture.actor, fixture.goal.clone());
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
    manager.commit(fixture.actor, fixture.goal.clone());
    tick(&mut manager, &mut fixture, 1, &known);
    assert_eq!(state(&manager, fixture.actor), State::Abandoned);

    sees_tool.set(true);
    manager.request(fixture.actor);
    tick(&mut manager, &mut fixture, 2, &known);
    assert_eq!(state(&manager, fixture.actor), State::Running);
}

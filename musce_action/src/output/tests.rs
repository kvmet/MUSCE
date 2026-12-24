use super::*;
use crate::{AffordanceRegistry, NoSessions, RenderNode, Settings, SystemCtx, run_systems};
use musce_core::EntityBuilder;
use std::time::SystemTime;

struct Notice(u8);

impl Present for Notice {
    fn render(&self, _: &Settings) -> RenderNode {
        panic!("an unconnected listener must never render")
    }
}

fn no_delivery(_: Delivery) {
    panic!("no connections")
}

#[test]
fn systems_share_the_previous_tick_and_react_on_the_next() {
    fn read(ctx: &mut SystemCtx) {
        assert_eq!(ctx.observations::<String>().count(), 0);
        let values: Vec<_> = ctx.observations::<Notice>().map(|(_, n)| n.0).collect();
        let expected: &[u8] = match ctx.tick {
            1 => &[3, 1],
            2 => &[4],
            _ => &[],
        };
        assert_eq!(values, expected);
    }
    fn react(ctx: &mut SystemCtx) {
        let notices: Vec<_> = ctx
            .observations::<Notice>()
            .map(|(body, n)| (body, n.0))
            .collect();
        for (body, n) in notices {
            if n == 3 {
                ctx.observe_entity(body, EventKind::Narration, Notice(4));
            }
        }
    }
    let mut world = World::new();
    let listener = world.spawn(EntityBuilder::new()).unwrap();
    let gone = world.spawn(EntityBuilder::new()).unwrap();
    let registry = AffordanceRegistry::empty(&world).unwrap();
    let mut queue = ObservationQueue::default();
    let mut batch = EventBatch::default();
    for (body, n) in [(listener, 3), (gone, 2), (listener, 1)] {
        batch.observe_entity(body, EventKind::Narration, Notice(n));
    }
    batch.push(StagedEvent::new(Event::present(
        Audience::Entity(listener),
        EventKind::Feedback,
        Notice(99),
    )));
    Output::new(&mut queue, &mut no_delivery).publish(&world, &Actors::default(), batch);
    world.despawn(gone);
    for tick in 0..4 {
        run_systems(
            &mut world,
            &registry,
            &[read, react, read],
            |_| Actors::default(),
            &NoSessions,
            tick,
            SystemTime::UNIX_EPOCH,
            Output::new(&mut queue, &mut no_delivery),
        );
        queue.check().unwrap();
        queue.advance();
    }
}

#[test]
fn staging_overflow_survives_merging_an_action_into_its_parent() {
    let mut world = World::new();
    let listener = world.spawn(EntityBuilder::new()).unwrap();
    let mut parent = EventBatch::with_limit(1);
    let mut action = EventBatch::with_limit(parent.limit_remaining());
    action.observe_entity(listener, EventKind::Narration, Notice(1));
    assert!(!action.overflowed());
    action.observe_entity(listener, EventKind::Narration, Notice(2));
    assert_eq!(action.len(), 1);
    parent.append(action);
    assert!(parent.overflowed());
    let mut queue = ObservationQueue::default();
    Output::new(&mut queue, &mut no_delivery).publish(&world, &Actors::default(), parent);
    assert_eq!(queue.check(), Err("event staging reached its limit"));
    assert!(queue.pending.is_empty());
}

#[test]
fn only_live_listeners_spend_the_shared_tick_budget() {
    let mut world = World::new();
    let listener = world.spawn(EntityBuilder::new()).unwrap();
    let gone = world.spawn(EntityBuilder::new()).unwrap();
    let mut queue = ObservationQueue::new(1);
    let mut batch = EventBatch::default();
    batch.observe_entity(gone, EventKind::Narration, Notice(1));
    batch.observe_entity(listener, EventKind::Narration, Notice(2));
    world.despawn(gone);
    Output::new(&mut queue, &mut no_delivery).publish(&world, &Actors::default(), batch);
    queue.check().unwrap();
    let mut batch = EventBatch::default();
    batch.observe_entity(listener, EventKind::Narration, Notice(3));
    Output::new(&mut queue, &mut no_delivery).publish(&world, &Actors::default(), batch);
    assert_eq!(queue.pending.len(), 1);
    assert_eq!(queue.check(), Err("observation queue reached its limit"));
}

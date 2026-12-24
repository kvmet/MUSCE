use super::*;
use crate::NoSessions;
use musce_core::DestroyCause;
use musce_core::EntityBuilder;

fn emit_entity(ctx: &mut SystemCtx, text: &str) {
    let actor = *ctx.world.resource::<EntityId>().unwrap();
    ctx.world_and_out()
        .1
        .push(StagedEvent::new(Event::to_entity(
            actor,
            EventKind::Narration,
            text,
        )));
}

#[test]
fn provider_runs_once_per_nonempty_buffer_after_the_system_returns() {
    fn empty(ctx: &mut SystemCtx) {
        ctx.world.insert_resource(0usize);
    }
    fn multiple_events(ctx: &mut SystemCtx) {
        emit_entity(ctx, "first");
        emit_entity(ctx, "second");
        ctx.world.insert_resource(1usize);
    }
    fn final_event(ctx: &mut SystemCtx) {
        emit_entity(ctx, "third");
        ctx.world.insert_resource(2usize);
    }

    let mut world = World::new();
    let actor = world.spawn(EntityBuilder::new()).unwrap();
    world.insert_resource(actor);
    let affordances = AffordanceRegistry::empty(&world).unwrap();
    let mut calls = Vec::new();
    let mut out = Vec::new();
    run_systems(
        &mut world,
        &affordances,
        &[empty, multiple_events, empty, final_event, empty],
        |world| {
            calls.push(*world.resource::<usize>().unwrap());
            let mut actors = Actors::default();
            actors.bind(ConnectionId(calls.len() as u64), actor);
            actors
        },
        &NoSessions,
        1,
        SystemTime::UNIX_EPOCH,
        crate::Output::new(&mut Default::default(), &mut |event| out.push(event)),
    );
    assert_eq!(calls, [1, 2]);
    let deliveries: Vec<_> = out
        .iter()
        .map(|delivery| {
            (
                delivery.to,
                delivery.body.text(&Default::default()).unwrap(),
            )
        })
        .collect();
    assert_eq!(
        deliveries,
        [
            (ConnectionId(1), "first".to_string()),
            (ConnectionId(1), "second".to_string()),
            (ConnectionId(2), "third".to_string()),
        ]
    );
}

#[test]
fn empty_pipeline_and_empty_buffers_never_call_the_provider() {
    let mut world = World::new();
    let affordances = AffordanceRegistry::empty(&world).unwrap();
    for systems in [Vec::<System>::new(), vec![|_| {}, |_| {}]] {
        run_systems(
            &mut world,
            &affordances,
            &systems,
            |_| panic!("empty output must not build an audience index"),
            &NoSessions,
            1,
            SystemTime::UNIX_EPOCH,
            crate::Output::new(&mut Default::default(), &mut |_| {
                panic!("empty output must not deliver")
            }),
        );
    }
}

#[derive(Clone, Copy)]
struct Destructions {
    before_tick: EntityId,
    during_tick: EntityId,
}

fn check_facts(ctx: &mut SystemCtx) {
    let ids = *ctx.world.resource::<Destructions>().unwrap();
    let expected = match ctx.tick {
        1 => ids.before_tick,
        2 => ids.during_tick,
        _ => {
            assert!(ctx.facts.is_empty());
            return;
        }
    };
    assert!(
        matches!(
            ctx.facts,
            [Fact::Destroyed {
                entity,
                last_locus: None,
                name: None,
                cause: DestroyCause::Direct,
            }] if *entity == expected
        ),
        "tick {}: {:?}",
        ctx.tick,
        ctx.facts
    );
}

fn emit_direct(ctx: &mut SystemCtx) {
    ctx.world_and_out()
        .1
        .push(StagedEvent::new(Event::to_connection(
            ConnectionId(1),
            EventKind::Narration,
            "observed",
        )));
}

#[test]
fn all_systems_share_tick_start_facts_and_new_facts_wait_until_next_tick() {
    fn destroy(ctx: &mut SystemCtx) {
        check_facts(ctx);
        if ctx.tick == 1 {
            let ids = *ctx.world.resource::<Destructions>().unwrap();
            ctx.world.despawn(ids.during_tick);
        }
        emit_direct(ctx);
    }
    fn narrate(ctx: &mut SystemCtx) {
        check_facts(ctx);
        emit_direct(ctx);
    }

    let mut world = World::new();
    let before_tick = world.spawn(EntityBuilder::new()).unwrap();
    let during_tick = world.spawn(EntityBuilder::new()).unwrap();
    world.insert_resource(Destructions {
        before_tick,
        during_tick,
    });
    world.despawn(before_tick);
    let affordances = AffordanceRegistry::empty(&world).unwrap();
    let mut provider_calls = 0;
    let mut deliveries = 0;
    for tick in 1..=3 {
        run_systems(
            &mut world,
            &affordances,
            &[destroy, check_facts, narrate],
            |world| {
                assert!(!world.contains(during_tick));
                provider_calls += 1;
                Actors::default()
            },
            &NoSessions,
            tick,
            SystemTime::UNIX_EPOCH,
            crate::Output::new(&mut Default::default(), &mut |_| deliveries += 1),
        );
    }
    assert_eq!(provider_calls, 6);
    assert_eq!(deliveries, 6);
    assert!(world.take_facts().is_empty());
}

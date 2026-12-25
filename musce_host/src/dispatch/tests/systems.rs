use super::*;
use musce_action::{Event, StagedEvent, SystemCtx};
use musce_core::Controls;
use std::time::SystemTime;

#[derive(Clone, Copy)]
struct Bodies {
    character: EntityId,
    puppet: EntityId,
}

fn focused_session(systems: Vec<musce_action::System>) -> (World, Dispatch, Bodies) {
    let mut app = test_app();
    app.systems = systems;
    let mut world = test_world();
    (app.seed)(&mut world, None).unwrap();
    let character = (app.choose_actor)(&world, None).unwrap();
    let puppet = world.spawn(EntityBuilder::new()).unwrap();
    world.relate::<Controls>(puppet, character).unwrap();
    world.set_focus(character, puppet).unwrap();
    let bodies = Bodies { character, puppet };
    world.insert_resource(bodies);
    let mut dispatch = Dispatch::new(app, &world).unwrap();
    connect(&mut dispatch, &mut world, ConnectionId(1));
    line(&mut dispatch, &mut world, ConnectionId(1), "@play");
    (world, dispatch, bodies)
}

fn tick(dispatch: &mut Dispatch, world: &mut World) -> Vec<Outgoing> {
    let mut out = Vec::new();
    dispatch.run_systems(
        world,
        &TickCtx {
            tick: 1,
            now: SystemTime::UNIX_EPOCH,
        },
        &mut |event| out.push(event),
    );
    out
}

#[test]
fn system_destruction_restores_character_audience_in_the_same_tick() {
    fn destroy_puppet(ctx: &mut SystemCtx) {
        let bodies = *ctx.world.resource::<Bodies>().unwrap();
        ctx.world.despawn(bodies.puppet);
    }
    fn narrate_to_character(ctx: &mut SystemCtx) {
        let bodies = *ctx.world.resource::<Bodies>().unwrap();
        ctx.world_and_out()
            .1
            .push(StagedEvent::new(Event::to_entity(
                bodies.character,
                EventKind::Narration,
                "You are yourself again.",
            )));
    }

    let (mut world, mut dispatch, bodies) =
        focused_session(vec![destroy_puppet, narrate_to_character]);
    let out = tick(&mut dispatch, &mut world);
    assert!(!world.contains(bodies.puppet));
    assert!(world.contains(bodies.character));
    assert_eq!(world.focus_of(bodies.character), None);
    assert!(
        matches!(
            out.as_slice(),
            [Outgoing { to: ConnectionId(1), output: Output::Server(ServerMsg::Event { text, .. }) }]
                if text == "You are yourself again."
        ),
        "got: {out:?}"
    );
}

#[derive(Clone, Copy)]
struct FocusChange {
    body: EntityId,
    room: EntityId,
    old_room: EntityId,
}

#[test]
fn system_output_uses_final_focus_and_world_before_the_next_system_runs() {
    fn narrate_then_focus(ctx: &mut SystemCtx) {
        let bodies = *ctx.world.resource::<Bodies>().unwrap();
        let change = *ctx.world.resource::<FocusChange>().unwrap();
        let (world, out) = ctx.world_and_out();
        out.extend([
            StagedEvent::new(Event::to_entity(
                change.body,
                EventKind::Narration,
                "entity",
            )),
            StagedEvent::new(Event::to_locus(change.room, EventKind::Narration, "locus")),
            StagedEvent::excluding(
                Event::to_locus(change.room, EventKind::Narration, "old exclusion"),
                vec![bodies.puppet],
            ),
            StagedEvent::excluding(
                Event::to_locus(change.room, EventKind::Narration, "excluded locus"),
                vec![change.body],
            ),
            StagedEvent::excluding(
                Event::to_entity(change.body, EventKind::Narration, "excluded entity"),
                vec![change.body],
            ),
            StagedEvent::excluding(
                Event::to_connection(ConnectionId(1), EventKind::Feedback, "direct"),
                vec![bodies.puppet],
            ),
            StagedEvent::excluding(
                Event::to_connection(ConnectionId(2), EventKind::Feedback, "excluded direct"),
                vec![change.body],
            ),
            StagedEvent::new(Event::to_connection(
                ConnectionId(3),
                EventKind::System,
                "unbound",
            )),
            StagedEvent::new(Event::to_entity(
                bodies.puppet,
                EventKind::Narration,
                "old entity",
            )),
            StagedEvent::new(Event::to_locus(
                change.old_room,
                EventKind::Narration,
                "old locus",
            )),
        ]);
        world.set_focus(bodies.character, change.body).unwrap();
        world.move_entity(change.body, change.room).unwrap();
    }
    fn focus_back_then_narrate(ctx: &mut SystemCtx) {
        let bodies = *ctx.world.resource::<Bodies>().unwrap();
        let change = *ctx.world.resource::<FocusChange>().unwrap();
        ctx.world
            .set_focus(bodies.character, bodies.puppet)
            .unwrap();
        ctx.world_and_out().1.extend([
            StagedEvent::new(Event::to_entity(
                bodies.puppet,
                EventKind::Narration,
                "later puppet",
            )),
            StagedEvent::new(Event::to_entity(
                change.body,
                EventKind::Narration,
                "abandoned body",
            )),
            StagedEvent::new(Event::to_connection(
                ConnectionId(3),
                EventKind::System,
                "end",
            )),
        ]);
    }

    let (mut world, mut dispatch, bodies) =
        focused_session(vec![narrate_then_focus, focus_back_then_narrate]);
    connect(&mut dispatch, &mut world, ConnectionId(2));
    line(&mut dispatch, &mut world, ConnectionId(2), "@play");
    connect(&mut dispatch, &mut world, ConnectionId(3));
    let mut room = EntityBuilder::new();
    room.add(Locus);
    let room = world.spawn(room).unwrap();
    let body = world.spawn(EntityBuilder::new()).unwrap();
    let old_room = world.enclosing_locus(bodies.character).unwrap();
    world.move_entity(bodies.puppet, old_room).unwrap();
    world.move_entity(body, old_room).unwrap();
    world.relate::<Controls>(body, bodies.character).unwrap();
    world.insert_resource(FocusChange {
        body,
        room,
        old_room,
    });

    let out = tick(&mut dispatch, &mut world);
    let expected = [
        (
            ConnectionId(1),
            vec!["entity", "locus", "old exclusion", "direct", "later puppet"],
        ),
        (
            ConnectionId(2),
            vec!["entity", "locus", "old exclusion", "later puppet"],
        ),
        (ConnectionId(3), vec!["unbound", "end"]),
    ];
    for (conn, texts) in expected {
        let received: Vec<_> = out
            .iter()
            .filter_map(|event| match event {
                Outgoing {
                    to,
                    output: Output::Server(ServerMsg::Event { text, .. }),
                } if *to == conn => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(received, texts, "connection {conn:?}");
    }
    assert_eq!(
        conn_texts(&out),
        [
            "entity",
            "entity",
            "locus",
            "locus",
            "old exclusion",
            "old exclusion",
            "direct",
            "unbound",
            "later puppet",
            "later puppet",
            "end",
        ]
    );
    assert_eq!(world.focus_of(bodies.character), Some(bodies.puppet));
}

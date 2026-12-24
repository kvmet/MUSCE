use super::*;
use crate::kinds::Creature;
use crate::verbs::{say, tell, wave};
use musce::action::{Actors, resolve};
use musce::wire::ConnectionId;

fn deliveries(world: &World, actors: &Actors, out: &[StagedEvent]) -> Vec<String> {
    let mut deliveries = Vec::new();
    for outbound in out.iter().cloned() {
        resolve(world, actors, outbound, &mut |delivery| {
            deliveries.push(format!("{delivery:?}"));
        });
    }
    deliveries
}

fn assert_delivery(deliveries: &[String], conn: ConnectionId, text: &str) {
    let address = format!("to: ConnectionId({})", conn.0);
    let matching = deliveries
        .iter()
        .filter(|delivery| delivery.contains(&address))
        .collect::<Vec<_>>();
    assert_eq!(matching.len(), 1, "connection {}", conn.0);
    assert!(matching[0].contains(text), "connection {}", conn.0);
}

#[test]
fn tell_addresses_the_target_privately() {
    let mut f = fixture();
    // A second being standing in the hall with the actor.
    let guard = spawn(&mut f.world, |b| {
        b.add(Creature);
        b.add(Name("a stone guard".into()));
    });
    f.world.move_entity(guard, f.hall).unwrap();

    let out = run(&mut f.world, f.actor, |c| tell(c, "guard hello there"));

    // Sender sees a confirmation.
    assert!(
        self_feedback(&out)
            .iter()
            .any(|t| t.contains("You tell a stone guard, \"hello there\""))
    );
    // The message is directed to the target entity, not broadcast to the room.
    let directed: Vec<String> = out
        .iter()
        .filter(|o| matches!(o.event.to, Audience::Entity(e) if e == guard))
        .map(crate::event_text)
        .collect();
    assert_eq!(directed.len(), 1);
    assert!(directed[0].contains("tells you, \"hello there\""));
    // No room-overhear: nobody else present sees it.
    assert!(room_narration(&out).is_empty());
}

#[test]
fn tell_without_a_target_present_rejects() {
    let mut f = fixture();
    let out = run(&mut f.world, f.actor, |c| tell(c, "nobody hi"));

    assert!(self_feedback(&out).iter().any(|t| t.contains("don't see")));
    assert!(
        out.iter()
            .all(|o| !matches!(o.event.to, Audience::Entity(_)))
    );
}

#[test]
fn wave_at_target_is_three_party() {
    let mut f = fixture();
    let guard = spawn(&mut f.world, |b| {
        b.add(Creature);
        b.add(Name("a stone guard".into()));
    });
    f.world.move_entity(guard, f.hall).unwrap();

    let out = run(&mut f.world, f.actor, |c| wave(c, "at guard"));

    // Actor sees a first-person confirmation.
    assert!(
        self_feedback(&out)
            .iter()
            .any(|t| t == "You wave at a stone guard.")
    );
    // Target gets a directed second-person line, addressed to the entity.
    let directed: Vec<String> = out
        .iter()
        .filter(|o| matches!(o.event.to, Audience::Entity(e) if e == guard))
        .map(crate::event_text)
        .collect();
    assert_eq!(directed.len(), 1);
    assert!(directed[0].contains("waves at you"));
    // The room gets one bystander line, cutting both parties who already saw one.
    let room: Vec<&StagedEvent> = out
        .iter()
        .filter(|o| matches!(o.event.to, Audience::Locus(_)))
        .collect();
    assert_eq!(room.len(), 1);
    assert!(crate::event_text(room[0]).contains("waves at a stone guard"));
    assert!(room[0].exclude.contains(&f.actor) && room[0].exclude.contains(&guard));
}

#[test]
fn wave_bare_greets_the_room() {
    let mut f = fixture();
    let out = run(&mut f.world, f.actor, |c| wave(c, ""));

    assert!(self_feedback(&out).iter().any(|t| t == "You wave."));
    let room = room_narration(&out);
    assert_eq!(room.len(), 1);
    assert!(room[0].contains("waves."));
    let directed = out
        .iter()
        .filter(|out| matches!(out.event.to, Audience::Entity(_)))
        .collect::<Vec<_>>();
    assert_eq!(directed.len(), 1);
    assert!(matches!(directed[0].event.to, Audience::Entity(e) if e == f.actor));
}

#[test]
fn say_emits_both_views_and_mutates_nothing() {
    let mut f = fixture();
    let before = f.world.enclosing_locus(f.actor);
    let out = run(&mut f.world, f.actor, |c| say(c, "hello"));

    assert_eq!(f.world.enclosing_locus(f.actor), before);
    assert!(
        self_feedback(&out)
            .iter()
            .any(|t| t.contains("You say, \"hello\""))
    );
    assert!(
        room_narration(&out)
            .iter()
            .any(|t| t.contains("says, \"hello\""))
    );
}

#[test]
fn social_success_reaches_shared_avatar_connections_and_bystanders() {
    let mut f = fixture();
    let target = spawn(&mut f.world, |b| {
        b.add(Creature);
        b.add(Name("a stone guard".into()));
    });
    f.world.move_entity(target, f.hall).unwrap();
    let bystander = spawn(&mut f.world, |b| {
        b.add(Creature);
        b.add(Name("a quiet witness".into()));
    });
    f.world.move_entity(bystander, f.hall).unwrap();
    let mut actors = Actors::default();
    actors.bind(ConnectionId(1), f.actor);
    actors.bind(ConnectionId(2), f.actor);
    actors.bind(ConnectionId(3), target);
    actors.bind(ConnectionId(4), bystander);

    for (args, expected) in [("hello", "You say"), ("", "You wave.")] {
        let out = if args.is_empty() {
            run(&mut f.world, f.actor, |ctx| wave(ctx, args))
        } else {
            run(&mut f.world, f.actor, |ctx| say(ctx, args))
        };
        assert!(matches!(out[0].event.to, Audience::Entity(e) if e == f.actor));
        assert!(crate::event_text(&out[0]).contains(expected));
        let deliveries = deliveries(&f.world, &actors, &out);
        assert_delivery(&deliveries, ConnectionId(1), expected);
        assert_delivery(&deliveries, ConnectionId(2), expected);
        let bystander_text = if args.is_empty() { "waves." } else { "says" };
        assert_delivery(&deliveries, ConnectionId(3), bystander_text);
        assert_delivery(&deliveries, ConnectionId(4), bystander_text);
    }

    let out = run(&mut f.world, f.actor, |ctx| wave(ctx, "at guard"));
    assert!(matches!(out[0].event.to, Audience::Entity(e) if e == f.actor));
    assert!(
        out.iter()
            .any(|out| matches!(out.event.to, Audience::Entity(e) if e == target))
    );
    assert!(out.iter().any(|out| {
        matches!(out.event.to, Audience::Locus(locus) if locus == f.hall)
            && out.exclude.contains(&f.actor)
            && out.exclude.contains(&target)
    }));
    let deliveries = deliveries(&f.world, &actors, &out);
    assert_delivery(&deliveries, ConnectionId(1), "You wave at a stone guard.");
    assert_delivery(&deliveries, ConnectionId(2), "You wave at a stone guard.");
    assert_delivery(&deliveries, ConnectionId(3), "waves at you.");
    assert_delivery(&deliveries, ConnectionId(4), "waves at a stone guard.");
}

#[test]
fn social_errors_stay_with_the_issuing_connection() {
    let mut f = fixture();
    for out in [
        run(&mut f.world, f.actor, |ctx| say(ctx, "")),
        run(&mut f.world, f.actor, |ctx| wave(ctx, "at nobody")),
    ] {
        assert_eq!(out.len(), 1);
        assert!(matches!(
            out[0].event.to,
            Audience::Connection(ConnectionId(1))
        ));
    }
}

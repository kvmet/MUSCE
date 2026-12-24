use super::*;
use crate::kinds::Creature;
use crate::verbs::{say, tell, wave};
use musce::wire::ConnectionId;

use super::witnesses::delivered;
use crate::{heard, witness};

#[test]
fn tell_addresses_the_target_privately() {
    let mut f = fixture();
    let viewer = witness(&mut f.world, f.hall);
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
    assert!(heard(&out, viewer).is_empty());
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
    let viewer = witness(&mut f.world, f.hall);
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
    assert_eq!(
        heard(&out, viewer),
        ["a brave adventurer waves at a stone guard."]
    );
    assert_eq!(heard(&out, f.actor), ["You wave at a stone guard."]);
}

#[test]
fn wave_bare_greets_the_room() {
    let mut f = fixture();
    let viewer = witness(&mut f.world, f.hall);
    let out = run(&mut f.world, f.actor, |c| wave(c, ""));

    assert!(self_feedback(&out).iter().any(|t| t == "You wave."));
    assert_eq!(heard(&out, viewer), ["a brave adventurer waves."]);
    assert_eq!(heard(&out, f.actor), ["You wave."]);
}

#[test]
fn say_and_apostrophe_perform_the_same_speech() {
    use musce::action::{Actors, Output, QueueInput, dispatch_command};

    let mut f = fixture();
    let app = crate::app();
    let registry = (app.affordances)(&f.world, &app.caps).unwrap();
    let mut actors = Actors::default();
    actors.bind(ConnectionId(1), f.actor);
    let mut speak = |line: &str| {
        assert!(matches!(app.commands.prepare(line), Ok(QueueInput::Single)));
        let mut lines = Vec::new();
        let result = dispatch_command(
            &app.commands,
            &mut f.world,
            &registry,
            &actors,
            Caller::new(f.actor, ConnectionId(1), &Verdict::guest()),
            line,
            Output::new(&mut Default::default(), &mut |d| {
                lines.push(d.body.text(&Default::default()).unwrap());
            }),
        );
        (result, lines)
    };
    for command in [
        "'Éowyn's  HERE!",
        "' Éowyn's  HERE!",
        "say Éowyn's  HERE!",
        "sa Éowyn's  HERE!",
    ] {
        let (result, lines) = speak(command);
        assert_eq!(lines, [r#"You say, "Éowyn's  HERE!""#]);
        assert!(result.performed && !result.refused);
    }
    for command in ["'", "say   "] {
        let (result, lines) = speak(command);
        assert_eq!(lines, ["Say what?"]);
        assert!(result.refused);
    }
}

#[test]
fn say_emits_both_views_and_mutates_nothing() {
    let mut f = fixture();
    let viewer = witness(&mut f.world, f.hall);
    let before = f.world.enclosing_locus(f.actor);
    let out = run(&mut f.world, f.actor, |c| say(c, "hello"));

    assert_eq!(f.world.enclosing_locus(f.actor), before);
    assert!(
        self_feedback(&out)
            .iter()
            .any(|t| t.contains("You say, \"hello\""))
    );
    assert!(
        heard(&out, viewer)
            .iter()
            .any(|t| t.contains("says, \"hello\""))
    );
}

#[test]
fn direct_speech_refuses_blank_text_and_speakers_outside_a_room() {
    use musce::action::PerformOutcome;
    let mut f = fixture();
    let refused = |world: &mut World, text: &str| {
        let action = crate::affordances::say_action(f.actor, text.into());
        let out = run(world, f.actor, |ctx| {
            assert!(matches!(
                ctx.perform(&action),
                Ok(PerformOutcome::Refused(_))
            ));
        });
        assert!(out.is_empty());
    };
    refused(&mut f.world, "  \t");
    f.world.unrelate::<musce::world::Containment>(f.actor);
    refused(&mut f.world, "hello");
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
    let bodies = [f.actor, f.actor, target, bystander];

    for (args, expected) in [("hello", "You say"), ("", "You wave.")] {
        let out = if args.is_empty() {
            run(&mut f.world, f.actor, |ctx| wave(ctx, args))
        } else {
            run(&mut f.world, f.actor, |ctx| say(ctx, args))
        };
        assert!(matches!(out[0].event.to, Audience::Entity(e) if e == f.actor));
        assert!(crate::event_text(&out[0]).contains(expected));
        let lines = delivered(&f.world, &out, &bodies);
        assert!(lines.iter().all(|body| body.len() == 1));
        assert!(lines[0][0].contains(expected));
        assert_eq!(lines[0], lines[1]);
        let bystander_text = if args.is_empty() { "waves." } else { "says" };
        assert!(lines[2][0].contains(bystander_text));
        assert_eq!(lines[2], lines[3]);
    }

    let out = run(&mut f.world, f.actor, |ctx| wave(ctx, "at guard"));
    assert!(matches!(out[0].event.to, Audience::Entity(e) if e == f.actor));
    assert!(
        out.iter()
            .any(|out| matches!(out.event.to, Audience::Entity(e) if e == target))
    );
    let lines = delivered(&f.world, &out, &bodies);
    assert_eq!(lines[0], ["You wave at a stone guard."]);
    assert_eq!(lines[1], lines[0]);
    assert_eq!(lines[2], ["a brave adventurer waves at you."]);
    assert_eq!(lines[3], ["a brave adventurer waves at a stone guard."]);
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

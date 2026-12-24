use super::*;
use crate::names::{self, Scope};
use crate::verbs::{Locked, go};

#[test]
fn go_traverses_a_valid_exit() {
    let mut f = fixture();
    let out = run(&mut f.world, f.actor, |c| go(c, "north"));

    assert_eq!(f.world.enclosing_locus(f.actor), Some(f.garden));
    // The auto-look on arrival shows the destination.
    assert!(
        self_feedback(&out)
            .iter()
            .any(|t| t.contains("a quiet garden"))
    );
}

#[test]
fn go_invalid_exit_rejects() {
    let mut f = fixture();
    let out = run(&mut f.world, f.actor, |c| go(c, "west"));

    assert_eq!(f.world.enclosing_locus(f.actor), Some(f.hall)); // didn't move
    assert!(
        self_feedback(&out)
            .iter()
            .any(|t| t.contains("can't go that way"))
    );
}

/// Half of the shared-rule guarantee: a locked exit refuses the player. The
/// `wander` twin (`a_locked_exit_keeps_it_put` in systems.rs) proves the same
/// refusal stops a scripted/ambient mover through the same canonical `go` guard.
#[test]
fn go_through_a_locked_exit_rejects() {
    let mut f = fixture();
    let north = names::resolve(&f.world, f.actor, Scope::Exits, "north").unwrap();
    f.world.insert(north, Locked).unwrap();

    let out = run(&mut f.world, f.actor, |c| go(c, "north"));

    assert_eq!(f.world.enclosing_locus(f.actor), Some(f.hall)); // didn't move
    assert!(self_feedback(&out).iter().any(|t| t.contains("locked")));
}

/// A missing exit refuses the command, so the host drops a speedwalk's later steps.
#[test]
fn a_missing_exit_refuses_the_command() {
    let mut f = fixture();
    let affordances =
        crate::affordances::build(&f.world, &musce::action::CapRegistry::new()).unwrap();
    let verdict = Verdict::guest();
    let ended = musce::action::dispatch_command(
        &crate::verbs::commands(),
        &mut f.world,
        &affordances,
        &musce::action::Actors::default(),
        Caller::new(f.actor, ConnectionId(1), &verdict),
        "go west",
        musce::action::Output::new(&mut Default::default(), &mut |_| {}),
    );
    assert!(ended.refused && !ended.performed);
}

#[test]
fn a_route_uses_the_exit_in_each_room_and_quotes_multiword_names() {
    use musce::action::{Actors, Output, QueueInput, dispatch_command};
    let mut f = fixture();
    let app = crate::app();
    let registry = (app.affordances)(&f.world, &app.caps).unwrap();
    let QueueInput::Sequence(lines) = app
        .commands
        .prepare(r#"go n "garden gate" bridge"#)
        .unwrap()
    else {
        panic!("expected queued steps");
    };
    assert_eq!(lines.len(), 3);
    link(&mut f.world, f.garden, f.hall, "garden gate");
    link(&mut f.world, f.hall, f.garden, "bridge");
    for (line, room) in lines.iter().zip([f.garden, f.hall, f.garden]) {
        let result = dispatch_command(
            &app.commands,
            &mut f.world,
            &registry,
            &Actors::default(),
            Caller::new(f.actor, ConnectionId(1), &Verdict::guest()),
            line,
            Output::new(&mut Default::default(), &mut |_| {}),
        );
        assert!(result.performed && !result.refused);
        assert_eq!(f.world.enclosing_locus(f.actor), Some(room));
    }
    let out = run(&mut f.world, f.actor, |ctx| {
        crate::verbs::examine(ctx, "garden gate")
    });
    assert!(self_feedback(&out)[0].ends_with(r#"go "garden gate""#));
}

#[test]
fn malformed_routes_fail_before_the_first_move() {
    let commands = crate::verbs::commands();
    for line in [
        "go",
        "go n \"garden gate",
        "go n \"\"",
        "go n \"  \"",
        "go n \"gate\"s",
        "go n ga\"te",
    ] {
        assert!(commands.prepare(line).is_err(), "{line}");
    }
}

#[test]
fn bare_directions_are_single_steps_and_only_standalone_home_starts_a_trip() {
    use musce::action::QueueInput;

    let mut f = fixture();
    let out = run(&mut f.world, f.actor, |ctx| {
        super::super::movement::direction(ctx, "north", "south")
    });
    assert_eq!(self_feedback(&out), ["Use go to follow several exits."]);
    assert_eq!(f.world.enclosing_locus(f.actor), Some(f.hall));

    let commands = crate::verbs::commands();
    let route = |line| match commands.prepare(line).unwrap() {
        QueueInput::Sequence(lines) => lines,
        _ => panic!("expected queued steps"),
    };
    assert_eq!(route("go home"), ["go home"]);
    assert_eq!(route(r#"go "home""#), [r#"go "home""#]);
    assert_eq!(route("go n home"), ["go n", r#"go "home""#]);
    let out = run(&mut f.world, f.actor, |ctx| go(ctx, r#""home""#));
    assert_eq!(self_feedback(&out), ["You can't go that way."]);
}

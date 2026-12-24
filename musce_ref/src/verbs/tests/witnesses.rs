use super::*;
use crate::kinds::GiftRecipient;
use crate::perception::{Appearance, Recognition, Visibility};
use crate::verbs::{give, go, say, wave};
use crate::{heard, witness};
use musce::action::{Actors, resolve};
use musce::world::Controls;

pub(super) fn delivered(
    world: &World,
    out: &[StagedEvent],
    bodies: &[EntityId],
) -> Vec<Vec<String>> {
    let mut actors = Actors::default();
    let mut lines = vec![vec![]; bodies.len()];
    for (index, body) in bodies.iter().enumerate() {
        actors.bind(ConnectionId(index as u64), *body);
    }
    for event in out {
        resolve(world, &actors, event.clone(), &mut |delivery| {
            lines[delivery.to.0 as usize].push(delivery.body.text(&Default::default()).unwrap());
        });
    }
    lines
}

struct Views {
    viewer: EntityId,
    subject: EntityId,
    hidden: EntityId,
}

fn views(world: &mut World, viewer: EntityId, subject: EntityId, hidden: EntityId) {
    world.insert_resource(Views {
        viewer,
        subject,
        hidden,
    });
    world.insert_resource(Recognition(|world, viewer, id| {
        let rule = world.resource::<Views>().unwrap();
        if viewer == rule.viewer && id == rule.subject {
            Appearance {
                name: Some("Red".into()),
                ..Appearance::default()
            }
        } else {
            Appearance::ordinary(world, id)
        }
    }));
    world.insert_resource(Visibility(|world, viewer, id| {
        let rule = world.resource::<Views>().unwrap();
        viewer != rule.viewer || id != rule.hidden
    }));
}

#[test]
fn speech_freezes_each_witness_once_across_containers_and_shared_sessions() {
    let mut f = fixture();
    let cart = spawn(&mut f.world, |_| {});
    f.world.move_entity(cart, f.hall).unwrap();
    let friend = witness(&mut f.world, cart);
    let puppet = spawn(&mut f.world, |_| {});
    f.world.relate::<Controls>(puppet, friend).unwrap();
    f.world.move_entity(puppet, f.hall).unwrap();
    let cabin = spawn(&mut f.world, |b| {
        b.add(Locus);
    });
    f.world.move_entity(cabin, f.hall).unwrap();
    let inside = witness(&mut f.world, cabin);
    let late = witness(&mut f.world, f.garden);
    views(&mut f.world, friend, f.actor, f.key);
    let out = run(&mut f.world, f.actor, |ctx| say(ctx, "hi"));
    f.world.move_entity(friend, f.garden).unwrap();
    f.world.move_entity(late, f.hall).unwrap();
    f.world.insert(f.actor, Name("changed".into())).unwrap();
    let lines = delivered(
        &f.world,
        &out,
        &[friend, friend, puppet, inside, late, f.actor],
    );
    assert_eq!(lines[0], ["Red says, \"hi\""]);
    assert_eq!(lines[1], lines[0]);
    assert_eq!(lines[2], ["a brave adventurer says, \"hi\""]);
    assert!(lines[3].is_empty() && lines[4].is_empty());
    assert_eq!(lines[5], ["You say, \"hi\""]);
    f.world.despawn(friend);
    assert!(delivered(&f.world, &out, &[friend])[0].is_empty());
}

#[test]
fn a_hidden_speaker_is_anonymous_and_a_hidden_wave_stays_invisible() {
    let mut f = fixture();
    let viewer = witness(&mut f.world, f.hall);
    views(&mut f.world, viewer, f.actor, f.actor);
    let speech = run(&mut f.world, f.actor, |ctx| say(ctx, "hello"));
    assert_eq!(heard(&speech, viewer), [r#"Someone says, "hello""#]);
    let gesture = run(&mut f.world, f.actor, |ctx| wave(ctx, ""));
    assert!(heard(&gesture, viewer).is_empty());
}

#[test]
fn hearing_filters_both_client_nodes_and_npc_observations() {
    use crate::kinds::Creature;
    use crate::narration::{Activity, Observation};
    use crate::perception::Hearing;
    use musce::action::{
        Body, NoSessions, ObservationQueue, Output, RenderNode, SystemCtx, run_systems,
    };
    use std::time::SystemTime;

    fn listen(ctx: &mut SystemCtx) {
        let mut messages = ctx.observations::<Observation>();
        let (listener, view) = messages.next().unwrap();
        assert_eq!(listener, ctx.world.resource::<Views>().unwrap().viewer);
        assert_eq!(view.subject, "Someone");
        assert!(matches!(&view.activity, Activity::Said(words) if &**words == "Hello!"));
        assert!(messages.next().is_none());
    }

    let mut f = fixture();
    let listener = witness(&mut f.world, f.hall);
    let other = witness(&mut f.world, f.hall);
    for body in [listener, other, f.actor] {
        f.world.insert(body, Creature).unwrap();
    }
    views(&mut f.world, listener, f.actor, f.actor);
    f.world.insert_resource(Hearing(|world, body, speaker| {
        let rule = world.resource::<Views>().unwrap();
        body == rule.viewer && speaker == rule.subject
    }));
    let wave = run(&mut f.world, f.actor, |ctx| wave(ctx, ""));
    assert_eq!(heard(&wave, other), ["a brave adventurer waves."]);

    let speech = run(&mut f.world, f.actor, |ctx| say(ctx, "Hello!"));
    let mut actors = Actors::default();
    actors.bind(ConnectionId(1), listener);
    actors.bind(ConnectionId(2), other);
    let mut queue = ObservationQueue::default();
    let mut nodes = Vec::new();
    Output::new(&mut queue, &mut |delivery| {
        assert_eq!(delivery.to, ConnectionId(1));
        let Body::View(view) = delivery.body else {
            panic!("expected speech view")
        };
        nodes.push(view.render(&Default::default()));
    })
    .publish(&f.world, &actors, speech);
    assert_eq!(
        nodes,
        [RenderNode::Inline(vec![
            RenderNode::Mention("Someone".into()),
            RenderNode::Text(r#" says, "Hello!""#.into()),
        ])]
    );
    queue.check().unwrap();
    queue.advance();
    let registry = crate::affordances::build(&f.world, &Default::default()).unwrap();
    run_systems(
        &mut f.world,
        &registry,
        &[listen],
        |_| Actors::default(),
        &NoSessions,
        1,
        SystemTime::UNIX_EPOCH,
        Output::new(&mut queue, &mut |_| {}),
    );
}

#[test]
fn gifts_use_pre_move_evidence_and_keep_private_labels_out_of_other_views() {
    let mut f = fixture();
    let viewer = witness(&mut f.world, f.hall);
    let other = witness(&mut f.world, f.hall);
    let recipient = witness(&mut f.world, f.hall);
    f.world.insert(recipient, GiftRecipient).unwrap();
    f.world.insert(recipient, Name("Mara".into())).unwrap();
    f.world.move_entity(f.key, f.actor).unwrap();
    views(&mut f.world, viewer, recipient, f.key);
    // The viewer can identify the item only once it reaches the recipient.
    f.world.insert_resource(Visibility(|world, viewer, item| {
        let rule = world.resource::<Views>().unwrap();
        viewer != rule.viewer
            || item != rule.hidden
            || world.container_of(item) == Some(rule.subject)
    }));
    let out = run(&mut f.world, f.actor, |ctx| give(ctx, "key to Mara"));
    assert_eq!(
        crate::perception::Sight::new(&f.world, viewer)
            .label(f.key)
            .as_deref(),
        Some("a brass key")
    );
    let view = out
        .iter()
        .find(|event| event.event.to == Audience::Entity(viewer))
        .unwrap();
    let musce::action::Body::View(view) = &view.event.body else {
        panic!("expected a witness view");
    };
    let nodes = format!("{:?}", view.render(&Default::default()));
    assert!(
        !nodes.contains("brass") && !nodes.contains("Mara"),
        "{nodes}"
    );
    let lines = delivered(&f.world, &out, &[viewer, other, recipient, f.actor]);
    assert_eq!(lines[0], ["a brave adventurer gives something to Red."]);
    assert_eq!(lines[1], ["a brave adventurer gives a brass key to Mara."]);
    assert_eq!(lines[2], ["a brave adventurer gives you a brass key."]);
    assert_eq!(lines[3], ["You give a brass key to Mara."]);
}

#[test]
fn departure_and_arrival_have_separate_witnesses() {
    use crate::exits::ExitQueries;
    let mut f = fixture();
    let before = witness(&mut f.world, f.hall);
    let after = witness(&mut f.world, f.garden);
    let exit = f.world.exits_of(f.hall)[0];
    views(&mut f.world, before, f.actor, exit);
    let out = run(&mut f.world, f.actor, |ctx| go(ctx, "north"));
    assert_eq!(heard(&out, before), ["Red leaves."]);
    assert_eq!(heard(&out, after), ["a brave adventurer arrives."]);
    let own = heard(&out, f.actor);
    assert_eq!(own.len(), 2);
    assert_eq!(own[0], "You go north.");
    assert!(own[1].contains("a quiet garden"));
}

#[test]
fn a_system_uses_the_witness_at_action_time_and_focus_at_delivery() {
    use musce::action::{NoSessions, PerformOutcome, SystemCtx, run_systems};
    use std::time::SystemTime;

    #[derive(Clone, Copy)]
    struct Scene {
        actor: EntityId,
        item: EntityId,
        controller: EntityId,
        puppet: EntityId,
        room: EntityId,
        elsewhere: EntityId,
    }
    fn take_then_switch(ctx: &mut SystemCtx) {
        let scene = *ctx.world.resource::<Scene>().unwrap();
        let action = crate::affordances::take_action(scene.actor, scene.item);
        assert!(matches!(
            ctx.perform(&Verdict::guest(), &action),
            Ok(PerformOutcome::Committed(_))
        ));
        ctx.world
            .move_entity(scene.puppet, scene.elsewhere)
            .unwrap();
        ctx.world.move_entity(scene.controller, scene.room).unwrap();
        ctx.world.set_focus(scene.controller, scene.puppet).unwrap();
    }

    let mut f = fixture();
    let controller = witness(&mut f.world, f.garden);
    let puppet = spawn(&mut f.world, |_| {});
    f.world.relate::<Controls>(puppet, controller).unwrap();
    f.world.move_entity(puppet, f.hall).unwrap();
    f.world.move_entity(f.key, f.hall).unwrap();
    views(&mut f.world, puppet, f.actor, f.garden);
    f.world.insert_resource(Scene {
        actor: f.actor,
        item: f.key,
        controller,
        puppet,
        room: f.hall,
        elsewhere: f.garden,
    });
    let app = crate::app();
    let registry = (app.affordances)(&f.world, &app.caps).unwrap();
    let mut delivered = Vec::new();
    run_systems(
        &mut f.world,
        &registry,
        &[take_then_switch],
        |world| {
            let mut actors = Actors::default();
            actors.bind(ConnectionId(1), world.focus_of(controller).unwrap());
            actors.bind(ConnectionId(2), controller);
            actors
        },
        &NoSessions,
        1,
        SystemTime::UNIX_EPOCH,
        musce::action::Output::new(&mut Default::default(), &mut |delivery| {
            delivered.push((
                delivery.to,
                delivery.body.text(&Default::default()).unwrap(),
            ));
        }),
    );
    assert_eq!(
        delivered,
        [(ConnectionId(1), "Red takes a brass key.".into())]
    );
}

#[test]
fn creatures_observe_a_filtered_gift_once_with_or_without_connections() {
    use crate::kinds::Creature;
    use crate::narration::{Activity, Observation};
    use musce::action::{
        NoSessions, ObservationQueue, Output, PerformOutcome, SystemCtx, dispatch_command,
        dispatch_perform, run_systems,
    };
    use std::time::SystemTime;

    #[derive(Debug, PartialEq)]
    struct Gift {
        listener: EntityId,
        giver: String,
        item: String,
        recipient: String,
    }
    fn remember(ctx: &mut SystemCtx) {
        let gifts: Vec<_> = ctx
            .observations::<Observation>()
            .map(|(listener, view)| {
                let Activity::Gave { item, recipient } = &view.activity else {
                    panic!("unexpected observation");
                };
                Gift {
                    listener,
                    giver: view.subject.clone(),
                    item: item.clone(),
                    recipient: recipient.clone(),
                }
            })
            .collect();
        ctx.world.insert_resource(gifts);
    }

    for pointed in [false, true] {
        let mut f = fixture();
        let viewer = witness(&mut f.world, f.hall);
        f.world.insert(viewer, Creature).unwrap();
        let recipient = witness(&mut f.world, f.hall);
        f.world.insert(recipient, GiftRecipient).unwrap();
        f.world.insert(recipient, Name("Mara".into())).unwrap();
        witness(&mut f.world, f.hall);
        f.world.move_entity(f.key, f.actor).unwrap();
        views(&mut f.world, viewer, recipient, f.key);

        let app = crate::app();
        let registry = (app.affordances)(&f.world, &app.caps).unwrap();
        let verdict = Verdict::guest();
        let caller = || Caller::new(f.actor, ConnectionId(1), &verdict);
        let mut actors = Actors::default();
        let mut queue = ObservationQueue::default();
        let action = crate::affordances::give_action(f.actor, f.key, recipient);
        if pointed {
            assert!(matches!(
                dispatch_perform(
                    &mut f.world,
                    &registry,
                    &actors,
                    caller(),
                    &action,
                    Output::new(&mut queue, &mut |_| panic!("no connections"))
                )
                .unwrap(),
                PerformOutcome::Committed(_)
            ));
        } else {
            actors.bind(ConnectionId(2), viewer);
            actors.bind(ConnectionId(3), viewer);
            let mut lines = Vec::new();
            for command in ["look", "give key to Mara"] {
                dispatch_command(
                    &app.commands,
                    &mut f.world,
                    &registry,
                    &actors,
                    caller(),
                    command,
                    Output::new(&mut queue, &mut |d| {
                        if d.to != ConnectionId(1) {
                            lines.push(d.body.text(&Default::default()).unwrap());
                        }
                    }),
                );
            }
            assert_eq!(lines, ["a brave adventurer gives something to Red."; 2]);
        }
        assert!(matches!(
            dispatch_perform(
                &mut f.world,
                &registry,
                &actors,
                caller(),
                &action,
                Output::new(&mut queue, &mut |_| {})
            )
            .unwrap(),
            PerformOutcome::Refused(_)
        ));
        f.world.move_entity(viewer, f.garden).unwrap();
        f.world.insert(f.actor, Name("changed".into())).unwrap();
        queue.check().unwrap();
        queue.advance();
        run_systems(
            &mut f.world,
            &registry,
            &[remember],
            |_| Actors::default(),
            &NoSessions,
            1,
            SystemTime::UNIX_EPOCH,
            Output::new(&mut queue, &mut |_| {}),
        );
        assert_eq!(
            f.world.take_resource::<Vec<Gift>>().unwrap(),
            [Gift {
                listener: viewer,
                giver: "a brave adventurer".into(),
                item: "something".into(),
                recipient: "Red".into(),
            }]
        );
    }
}

#[test]
fn observation_overflow_keeps_the_committed_gift() {
    use musce::action::{ObservationQueue, Output, PerformOutcome, dispatch_perform};
    let mut f = fixture();
    let recipient = witness(&mut f.world, f.hall);
    f.world.insert(recipient, GiftRecipient).unwrap();
    f.world.move_entity(f.key, f.actor).unwrap();
    for _ in 0..2 {
        let viewer = witness(&mut f.world, f.hall);
        f.world.insert(viewer, crate::kinds::Creature).unwrap();
    }
    let app = crate::app();
    let registry = (app.affordances)(&f.world, &app.caps).unwrap();
    let mut queue = ObservationQueue::new(1);
    let result = dispatch_perform(
        &mut f.world,
        &registry,
        &Actors::default(),
        Caller::new(f.actor, ConnectionId(1), &Verdict::guest()),
        &crate::affordances::give_action(f.actor, f.key, recipient),
        Output::new(&mut queue, &mut |_| {}),
    )
    .unwrap();
    assert!(matches!(result, PerformOutcome::Committed(_)));
    assert_eq!(f.world.container_of(f.key), Some(recipient));
    assert_eq!(queue.check(), Err("observation queue reached its limit"));
}

#[test]
fn only_the_addressed_creature_hears_a_private_tell() {
    use crate::kinds::Creature;
    use crate::narration::{Activity, Observation};
    use musce::action::{NoSessions, ObservationQueue, Output, SystemCtx, run_systems};
    use std::time::SystemTime;

    fn listen(ctx: &mut SystemCtx) {
        let target = *ctx.world.resource::<EntityId>().unwrap();
        let mut messages = ctx.observations::<Observation>();
        let (listener, view) = messages.next().unwrap();
        assert_eq!(listener, target);
        assert_eq!(view.subject, "Red");
        assert!(matches!(&view.activity, Activity::Told(words) if words == "secret"));
        assert!(messages.next().is_none());
    }

    let mut f = fixture();
    let target = witness(&mut f.world, f.hall);
    let other = witness(&mut f.world, f.hall);
    for body in [target, other, f.actor] {
        f.world.insert(body, Creature).unwrap();
    }
    f.world.insert(target, Name("Mara".into())).unwrap();
    f.world.insert_resource(target);
    views(&mut f.world, target, f.actor, f.key);
    let batch = run(&mut f.world, f.actor, |ctx| {
        crate::verbs::tell(ctx, "Mara secret")
    });
    let mut queue = ObservationQueue::default();
    Output::new(&mut queue, &mut |_| {}).publish(&f.world, &Actors::default(), batch);
    queue.check().unwrap();
    queue.advance();
    let registry = musce::action::AffordanceRegistry::empty(&f.world).unwrap();
    run_systems(
        &mut f.world,
        &registry,
        &[listen],
        |_| Actors::default(),
        &NoSessions,
        1,
        SystemTime::UNIX_EPOCH,
        Output::new(&mut queue, &mut |_| {}),
    );
}

#[test]
fn taking_from_a_hidden_chest_keeps_its_contents_private_after_the_move() {
    let mut f = fixture();
    let chest = spawn(&mut f.world, |b| {
        b.add(crate::kinds::Container);
        b.add(Name("a silver chest".into()));
    });
    f.world.move_entity(chest, f.hall).unwrap();
    f.world.move_entity(f.key, chest).unwrap();
    let viewer = witness(&mut f.world, f.hall);
    views(&mut f.world, viewer, f.actor, chest);

    let out = run(&mut f.world, f.actor, |ctx| {
        crate::verbs::take(ctx, "key from chest")
    });
    assert_eq!(f.world.container_of(f.key), Some(f.actor));
    assert_eq!(heard(&out, viewer), ["Red takes something from something."]);
}

#[test]
fn put_uses_the_witness_view_before_the_item_enters_a_hidden_container() {
    let mut f = fixture();
    let chest = spawn(&mut f.world, |b| {
        b.add(crate::kinds::Container);
        b.add(Name("a silver chest".into()));
    });
    f.world.move_entity(chest, f.hall).unwrap();
    f.world.move_entity(f.key, f.actor).unwrap();
    let viewer = witness(&mut f.world, f.hall);
    views(&mut f.world, viewer, f.actor, chest);

    let out = run(&mut f.world, f.actor, |ctx| {
        crate::verbs::put(ctx, "key in chest")
    });
    assert_eq!(
        heard(&out, f.actor),
        ["You put a brass key in a silver chest."]
    );
    assert_eq!(heard(&out, viewer), ["Red puts a brass key in something."]);
}

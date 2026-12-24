use super::*;
use crate::kinds::Container;
use crate::verbs::{drop, take};

#[test]
fn take_moves_item_and_narrates() {
    let mut f = fixture();
    f.world.move_entity(f.actor, f.garden).unwrap(); // be where the key is
    let witness = crate::witness(&mut f.world, f.garden);
    let out = run(&mut f.world, f.actor, |c| take(c, "key"));

    // Structural effect: the key is now in the actor's inventory.
    assert_eq!(f.world.container_of(f.key), Some(f.actor));

    // Both channels fired: first-person feedback and third-person room narration.
    assert!(
        self_feedback(&out)
            .iter()
            .any(|t| t.contains("You take a brass key"))
    );
    assert!(
        crate::heard(&out, witness)
            .iter()
            .any(|t| t.contains("takes a brass key"))
    );
}

#[test]
fn take_out_of_reach_rejects() {
    let mut f = fixture();
    // Actor is in the hall; the key is in the garden, out of reach.
    let out = run(&mut f.world, f.actor, |c| take(c, "key"));

    assert_eq!(f.world.container_of(f.key), Some(f.garden)); // unmoved
    assert!(
        self_feedback(&out)
            .iter()
            .any(|t| t.contains("don't see that here"))
    );
    assert_eq!(out.len(), 1);
}

#[test]
fn drop_narrates_only_what_each_witness_could_see_before_the_move() {
    use crate::perception::Visibility;

    let mut f = fixture();
    f.world.move_entity(f.key, f.actor).unwrap();
    let witness = crate::witness(&mut f.world, f.hall);
    f.world.insert_resource(Visibility(|world, viewer, item| {
        world
            .container_of(item)
            .is_none_or(|holder| holder == viewer || !world.has::<Player>(holder))
    }));

    let out = run(&mut f.world, f.actor, |ctx| drop(ctx, "brass key"));
    assert_eq!(f.world.container_of(f.key), Some(f.hall));
    assert_eq!(crate::heard(&out, f.actor), ["You drop a brass key."]);
    assert_eq!(
        crate::heard(&out, witness),
        ["a brave adventurer drops something."]
    );
}

#[test]
fn drop_moves_a_full_container_without_reaching_inside_it() {
    let mut f = fixture();
    let witness = crate::witness(&mut f.world, f.hall);
    let pack = spawn(&mut f.world, |b| {
        b.add(Container);
        b.add(Name("a leather pack".into()));
    });
    f.world.move_entity(pack, f.actor).unwrap();
    f.world.move_entity(f.key, pack).unwrap();

    let out = run(&mut f.world, f.actor, |ctx| drop(ctx, "key"));
    assert_eq!(self_feedback(&out), ["You aren't carrying that."]);
    assert_eq!(f.world.container_of(f.key), Some(pack));

    let out = run(&mut f.world, f.actor, |ctx| drop(ctx, "leather pack"));
    assert_eq!(crate::heard(&out, f.actor), ["You drop a leather pack."]);
    assert_eq!(
        crate::heard(&out, witness),
        ["a brave adventurer drops a leather pack."]
    );
    assert_eq!(f.world.container_of(pack), Some(f.hall));
    assert_eq!(f.world.container_of(f.key), Some(pack));
}

#[test]
fn drop_refuses_missing_and_hidden_items_privately() {
    use crate::perception::Visibility;

    let mut f = fixture();
    crate::witness(&mut f.world, f.hall);
    f.world.move_entity(f.key, f.actor).unwrap();
    f.world
        .insert_resource(Visibility(|world, _, item| !world.has::<Item>(item)));
    for (query, expected) in [
        ("", "Drop what?"),
        ("key", "You aren't carrying that."),
        ("missing", "You aren't carrying that."),
    ] {
        let out = run(&mut f.world, f.actor, |ctx| drop(ctx, query));
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].event.to, Audience::Connection(ConnectionId(1)));
        assert_eq!(crate::event_text(&out[0]), expected);
        assert_eq!(f.world.container_of(f.key), Some(f.actor));
    }
}

#[test]
fn drop_without_a_room_leaves_the_item_in_hand() {
    let mut f = fixture();
    f.world.move_entity(f.key, f.actor).unwrap();
    f.world.unrelate::<musce::world::Containment>(f.actor);
    let out = run(&mut f.world, f.actor, |ctx| drop(ctx, "key"));
    assert_eq!(self_feedback(&out), ["There is nowhere to drop it."]);
    assert_eq!(f.world.container_of(f.key), Some(f.actor));
}

#[test]
fn take_from_searches_only_the_named_container_on_the_floor_or_in_hand() {
    let mut f = fixture();
    let witness = crate::witness(&mut f.world, f.hall);
    let box_id = spawn(&mut f.world, |b| {
        b.add(Container);
        b.add(Name("a wooden box".into()));
    });
    let other = spawn(&mut f.world, |b| {
        b.add(Name("a brass key".into()));
    });
    f.world.move_entity(other, f.hall).unwrap();
    for parent in [f.hall, f.actor] {
        f.world.move_entity(box_id, parent).unwrap();
        f.world.move_entity(f.key, box_id).unwrap();
        let out = run(&mut f.world, f.actor, |ctx| {
            take(ctx, "brass key FROM wooden box")
        });
        assert_eq!(f.world.container_of(f.key), Some(f.actor));
        assert_eq!(f.world.container_of(other), Some(f.hall));
        assert_eq!(
            crate::heard(&out, f.actor),
            ["You take a brass key from a wooden box."]
        );
        assert_eq!(
            crate::heard(&out, witness),
            ["a brave adventurer takes a brass key from a wooden box."]
        );
    }
}

#[test]
fn take_from_cannot_search_recursively_or_cross_a_locus() {
    let mut f = fixture();
    let chest = spawn(&mut f.world, |b| {
        b.add(Container);
        b.add(Name("chest".into()));
    });
    let bag = spawn(&mut f.world, |b| {
        b.add(Container);
        b.add(Name("bag".into()));
    });
    f.world.move_entity(chest, f.hall).unwrap();
    f.world.move_entity(bag, chest).unwrap();
    f.world.move_entity(f.key, bag).unwrap();
    for query in [
        "key",
        "key from chest",
        "key from bag",
        "from chest",
        "key from",
    ] {
        let out = run(&mut f.world, f.actor, |ctx| take(ctx, query));
        assert_eq!(out.len(), 1);
        assert_eq!(f.world.container_of(f.key), Some(bag));
        assert_eq!(f.world.container_of(chest), Some(f.hall));
    }
    f.world.move_entity(f.key, chest).unwrap();
    f.world.insert(chest, Locus).unwrap();
    let out = run(&mut f.world, f.actor, |ctx| take(ctx, "key from chest"));
    assert_eq!(f.world.container_of(f.key), Some(chest));
    assert!(!self_feedback(&out)[0].contains("key"));
}

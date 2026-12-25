use super::*;
use crate::kinds::{Container, Creature};
use crate::verbs::{examine, inventory, look};

use musce::action::{SettingRegistry, Settings};

fn private_look(f: &mut Fixture, args: &str) -> String {
    look_text(&mut f.world, f.actor, args, &Settings::default())
}

fn spoken() -> Settings {
    let mut settings = Settings::default();
    let registry = SettingRegistry::default();
    let change = registry.get("screenreader").unwrap().parse("on").unwrap();
    settings.apply_temporary(&change);
    settings
}

fn look_text(world: &mut World, actor: EntityId, args: &str, settings: &Settings) -> String {
    let out = run(world, actor, |c| look(c, args));
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].event.to, Audience::Connection(ConnectionId(1)));
    out[0].event.body.text(settings).unwrap()
}

#[test]
fn look_separates_objects_and_beings_and_omits_the_viewer() {
    let mut f = fixture();
    f.world.insert(f.hall, Name("Stone Hall".into())).unwrap();
    f.world
        .insert(f.hall, Description("The floor is worn smooth.".into()))
        .unwrap();
    let chest = spawn(&mut f.world, |b| {
        b.add(Container);
        b.add(Name("a wooden chest".into()));
    });
    let sentry = spawn(&mut f.world, |b| {
        b.add(Creature);
        b.add(Name("a clockwork sentry".into()));
    });
    let player = spawn(&mut f.world, |b| {
        b.add(Player);
        b.add(Name("Kade".into()));
        b.add(Description("Kade wears a red scarf.".into()));
    });
    for thing in [chest, sentry, f.key, player] {
        f.world.move_entity(thing, f.hall).unwrap();
    }
    assert_eq!(
        private_look(&mut f, ""),
        "Stone Hall\nThe floor is worn smooth.\n\nYou see a wooden chest and a brass key.\n\
         A clockwork sentry stands here.\nKade stands here.\n\nExits: north"
    );
    assert_eq!(private_look(&mut f, "at Kade"), "Kade wears a red scarf.");
}

#[test]
fn look_distinguishes_appearance_from_visible_contents() {
    let mut f = fixture();
    let chest = spawn(&mut f.world, |b| {
        b.add(Container);
        b.add(Name("a wooden chest".into()));
        b.add(Description("The lid is open.".into()));
    });
    f.world.move_entity(chest, f.hall).unwrap();
    assert_eq!(private_look(&mut f, "in chest"), "It is empty.");
    f.world.move_entity(f.key, chest).unwrap();
    for args in ["chest", "at chest", "AT   a wooden chest"] {
        assert_eq!(private_look(&mut f, args), "The lid is open.");
    }
    assert_eq!(
        private_look(&mut f, "in chest"),
        "It contains: a brass key."
    );
    f.world.move_entity(chest, f.actor).unwrap();
    assert_eq!(
        private_look(&mut f, "IN chest"),
        "It contains: a brass key."
    );
    f.world.insert(chest, Locus).unwrap();
    assert_eq!(
        private_look(&mut f, "in chest"),
        "You can't look inside that."
    );
    let out = run(&mut f.world, f.actor, |c| examine(c, "chest"));
    let text = &self_feedback(&out)[0];
    assert!(text.starts_with("The lid is open.\nActions:"));
    assert!(!text.contains("brass key") && !text.contains("It contains"));
}

#[test]
fn look_prompts_for_missing_targets_and_rejects_invalid_ones() {
    let mut f = fixture();
    assert_eq!(private_look(&mut f, "at"), "Look at what?");
    assert_eq!(private_look(&mut f, "in"), "Look in what?");
    assert_eq!(private_look(&mut f, "at key"), "You don't see that here.");
    assert_eq!(
        private_look(&mut f, "in north"),
        "You can't look inside that."
    );
}

#[test]
fn look_lists_exits_and_contents() {
    let mut f = fixture();
    // Put the actor in the garden so it can see the key.
    f.world.move_entity(f.actor, f.garden).unwrap();
    let out = run(&mut f.world, f.actor, |c| look(c, ""));

    let text = &self_feedback(&out)[0];
    assert!(text.contains("a quiet garden"));
    assert!(text.contains("south")); // the garden's exit
    assert!(text.contains("a brass key")); // contents
}

#[test]
fn examine_reveals_a_things_description() {
    let mut f = fixture();
    f.world.move_entity(f.actor, f.garden).unwrap(); // be where the key is
    let out = run(&mut f.world, f.actor, |c| examine(c, "key"));

    assert!(
        self_feedback(&out)
            .iter()
            .any(|t| t.contains("a brass key")),
        "examine shows the target's description, got: {:?}",
        self_feedback(&out)
    );
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].event.to, Audience::Connection(ConnectionId(1)));
}

#[test]
fn examine_self_looks_at_the_actor() {
    let mut f = fixture();
    let out = run(&mut f.world, f.actor, |c| examine(c, "me"));

    assert!(
        self_feedback(&out)
            .iter()
            .any(|t| t.contains("a brave adventurer"))
    );
}

#[test]
fn examine_a_thing_not_present_rejects() {
    let mut f = fixture();
    let out = run(&mut f.world, f.actor, |c| examine(c, "dragon"));

    assert!(
        self_feedback(&out)
            .iter()
            .any(|t| t.contains("don't see that here"))
    );
}

#[test]
fn examine_a_container_reveals_its_contents() {
    let mut f = fixture();
    let chest = spawn(&mut f.world, |b| {
        b.add(Container);
        b.add(Name("a wooden chest".into()));
    });
    f.world.move_entity(chest, f.hall).unwrap();

    // An empty container reads as empty.
    let empty = run(&mut f.world, f.actor, |c| examine(c, "chest"));
    assert!(
        self_feedback(&empty)
            .iter()
            .any(|t| t.contains("It is empty.")),
        "an empty container reports it, got: {:?}",
        self_feedback(&empty)
    );

    // With something inside, examine lists it.
    let coin = spawn(&mut f.world, |b| {
        b.add(Item);
        b.add(Name("a copper coin".into()));
    });
    f.world.move_entity(coin, chest).unwrap();
    let full = run(&mut f.world, f.actor, |c| examine(c, "chest"));
    assert!(
        self_feedback(&full)
            .iter()
            .any(|t| t.contains("It contains: a copper coin.")),
        "a full container lists its contents, got: {:?}",
        self_feedback(&full)
    );
}

#[test]
fn look_with_an_argument_describes_the_target() {
    let mut f = fixture();
    f.world.move_entity(f.actor, f.garden).unwrap();
    let out = run(&mut f.world, f.actor, |c| look(c, "key"));

    // `look key` reveals the key, not the room.
    assert!(
        self_feedback(&out)
            .iter()
            .any(|t| t.contains("a brass key"))
    );
}

#[test]
fn inventory_aliases_show_only_visible_held_items_to_the_requester() {
    use musce::action::{Actors, Body, Output, dispatch_command};

    let mut f = fixture();
    let app = crate::app();
    let registry = (app.affordances)(&f.world, &app.caps).unwrap();
    let mut actors = Actors::default();
    actors.bind(ConnectionId(1), f.actor);
    actors.bind(ConnectionId(2), f.actor);
    let empty = run(&mut f.world, f.actor, |c| inventory(c, ""));
    assert_eq!(self_feedback(&empty), ["You are carrying nothing."]);

    let pack = spawn(&mut f.world, |b| {
        b.add(Container);
        b.add(Name("a pack".into()));
    });
    let coin = spawn(&mut f.world, |b| {
        b.add(Name("a copper coin".into()));
    });
    f.world.move_entity(f.key, f.actor).unwrap();
    f.world.move_entity(pack, f.actor).unwrap();
    f.world.move_entity(coin, pack).unwrap();

    for command in ["i", "inv", "inventory"] {
        let mut replies = Vec::new();
        let result = dispatch_command(
            &app.commands,
            &mut f.world,
            &registry,
            &actors,
            Caller::new(f.actor, ConnectionId(1), &Verdict::guest()),
            command,
            Output::new(&mut Default::default(), &mut |d| replies.push(d)),
        );
        assert!(!result.performed && !result.refused);
        assert_eq!(replies.len(), 1);
        let reply = &replies[0];
        assert_eq!(reply.to, ConnectionId(1));
        assert_eq!(
            reply.body.text(&Settings::default()).unwrap(),
            "You are carrying: a brass key, a pack."
        );
        assert!(matches!(reply.body, Body::View(_)));
        assert_eq!(
            reply.body.text(&spoken()).unwrap(),
            "You are carrying a brass key and a pack."
        );
    }
}

#[test]
fn screenreader_preserves_description_and_handles_missing_sections() {
    let mut f = fixture();
    assert_eq!(
        look_text(&mut f.world, f.actor, "", &spoken()),
        "a stone hall\nExits: north."
    );
    let empty = spawn(&mut f.world, |b| {
        b.add(Locus);
    });
    f.world.move_entity(f.actor, empty).unwrap();
    assert_eq!(
        private_look(&mut f, ""),
        "An indistinct space.\n\nExits: none"
    );
    assert_eq!(
        look_text(&mut f.world, f.actor, "", &spoken()),
        "An indistinct space.\nExits: none."
    );
    f.world.insert(empty, Name("Where?".into())).unwrap();
    assert_eq!(
        look_text(&mut f.world, f.actor, "", &spoken()),
        "Where?\nExits: none."
    );
}

#[test]
fn seeded_room_has_two_layouts_and_private_targeted_views() {
    let mut world = World::new();
    crate::systems::register(&mut world);
    crate::seed::seed(&mut world, None).unwrap();
    let actor = crate::seed::choose_actor(&world, None).unwrap();
    let out = run(&mut world, actor, |ctx| look(ctx, ""));
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].event.to, Audience::Connection(ConnectionId(1)));
    let normal = Settings::default();
    let spoken = spoken();
    let mut layout = |args: &str, settings: &Settings| look_text(&mut world, actor, args, settings);
    assert_eq!(layout("at book", &spoken), layout("journal", &normal));
    assert_eq!(layout("in chest", &spoken), "It is empty.");

    let room = world.enclosing_locus(actor).unwrap();
    world
        .insert(room, Name("Renamed after look".into()))
        .unwrap();
    let body = &out[0].event.body;
    assert_eq!(
        body.text(&normal).unwrap(),
        "Stone Hall\n\
         The flagstones are worn smooth by centuries of travel.\n\n\
         You see a wooden chest, a copper coin, a leather journal and a guttering torch.\n\
         A patrol drone stands here.\n\
         A clockwork sentry stands here.\n\n\
         Exits: north, down"
    );
    assert_eq!(
        body.text(&spoken).unwrap(),
        "Stone Hall.\n\
         The flagstones are worn smooth by centuries of travel.\n\
         Objects: a wooden chest, a copper coin, a leather journal and a guttering torch.\n\
         Present: a patrol drone and a clockwork sentry.\n\
         Exits: north and down."
    );
}

#[test]
fn examine_shows_commands_privately_and_keeps_destinations_server_side() {
    let mut f = fixture();
    let out = run(&mut f.world, f.actor, |ctx| examine(ctx, "north"));
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].event.to, Audience::Connection(ConnectionId(1)));
    let text = &self_feedback(&out)[0];
    assert!(text.ends_with("Actions:\ngo north"), "{text}");
    assert!(!text.contains("garden"));
    assert!(!private_look(&mut f, "north").contains("Actions"));
    let exit =
        crate::names::resolve(&f.world, f.actor, crate::names::Scope::Exits, "north").unwrap();
    f.world.insert(exit, crate::verbs::Locked).unwrap();
    let out = run(&mut f.world, f.actor, |ctx| examine(ctx, "north"));
    let text = out[0].event.body.text(&spoken()).unwrap();
    assert!(text.ends_with("go north (It's locked.)"), "{text}");
    assert_eq!(f.world.container_of(f.actor), Some(f.hall));
}

#[test]
fn examine_uses_both_roles_and_keeps_even_one_choice_open() {
    let mut f = fixture();
    let chest = spawn(&mut f.world, |b| {
        b.add(Container);
        b.add(Name("a wooden chest".into()));
    });
    f.world.move_entity(chest, f.hall).unwrap();
    f.world.move_entity(f.key, f.actor).unwrap();
    let out = run(&mut f.world, f.actor, |ctx| examine(ctx, "chest"));
    let text = &self_feedback(&out)[0];
    assert!(text.contains("put <item> in chest"), "{text}");
    assert!(text.contains("take chest"));
    assert!(!text.contains("give") && !text.contains("eat"));
    let out = run(&mut f.world, f.actor, |ctx| examine(ctx, "key"));
    let text = &self_feedback(&out)[0];
    assert!(
        text.contains("drop key") && text.contains("put key in <container>"),
        "{text}"
    );
    assert!(!text.contains("take key") && !text.contains("destination"));
}

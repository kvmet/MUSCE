use super::*;
use crate::exits::ExitQueries;
use crate::kinds::{Container, Creature, GiftRecipient};
use crate::names::Aliases;
use crate::perception::{Appearance, Recognition, Visibility};
use crate::verbs::{examine, inventory, look};
use musce::InteractionCtx;
use musce::action::schema::Value;
use musce::action::{Body, SettingRegistry, Settings};
use musce::wire::WireId;

#[test]
fn a_nested_locus_blocks_inventory_names_and_give_candidates_even_if_it_is_the_actor() {
    let mut f = fixture();
    f.world.insert(f.actor, Locus).unwrap();
    f.world.move_entity(f.key, f.actor).unwrap();
    let recipient = spawn(&mut f.world, |b| {
        b.add(Creature);
        b.add(GiftRecipient);
    });
    f.world.move_entity(recipient, f.hall).unwrap();
    let app = crate::app();
    let snapshot = (app.snapshot)(&f.world, f.actor);
    assert!(!snapshot.entities.iter().any(|e| e.id == WireId(f.key.0)));
    let listing = run(&mut f.world, f.actor, |ctx| inventory(ctx, ""));
    assert_eq!(self_feedback(&listing), ["You are carrying nothing."]);
    let reply = run(&mut f.world, f.actor, |ctx| look(ctx, "key"));
    assert_eq!(self_feedback(&reply), ["You don't see that here."]);
    let registry = (app.affordances)(&f.world, &app.caps).unwrap();
    let verdict = Verdict::guest();
    let ctx = InteractionCtx::new(&f.world, &registry, f.actor, &verdict);
    let offers = app.interactions.classified_offers(&ctx, recipient);
    let give = offers
        .iter()
        .find(|o| o.proposal().partial().affordance().as_str() == "give")
        .unwrap();
    assert!(give.proposal().candidates()[0].values().is_empty());
    let action = crate::affordances::give_action(f.actor, f.key, recipient);
    assert!((app.interactions.validate)(&ctx, &action).is_err());
}

struct Restrictions {
    viewer: EntityId,
    stranger: EntityId,
    hidden: Vec<EntityId>,
}

fn restrict(world: &mut World, viewer: EntityId, stranger: EntityId, hidden: Vec<EntityId>) {
    world.insert_resource(Restrictions {
        viewer,
        stranger,
        hidden,
    });
    world.insert_resource(Visibility(|world, viewer, entity| {
        let rule = world.resource::<Restrictions>().unwrap();
        viewer != rule.viewer || !rule.hidden.contains(&entity)
    }));
    world.insert_resource(Recognition(|world, viewer, entity| {
        let rule = world.resource::<Restrictions>().unwrap();
        if viewer == rule.viewer && entity == rule.stranger {
            Appearance {
                name: Some("a hooded courier".into()),
                description: Some("A courier in a grey hood.".into()),
                ..Appearance::default()
            }
        } else {
            Appearance::ordinary(world, entity)
        }
    }));
}

#[test]
fn a_stranger_is_visible_without_exposing_identity_or_descendants() {
    let mut f = fixture();
    let stranger = spawn(&mut f.world, |b| {
        b.add(Creature);
        b.add(GiftRecipient);
        b.add(Name("Maribel".into()));
        b.add(Aliases(vec!["sable".into()]));
        b.add(Description("An archivist in a crimson robe.".into()));
    });
    let witness = spawn(&mut f.world, |b| {
        b.add(Player);
    });
    let hidden = spawn(&mut f.world, |b| {
        b.add(Container);
        b.add(Name("a vault".into()));
        b.add(Description("A roomful of rubies.".into()));
        b.add(Aliases(vec!["coffer".into()]));
    });
    let exit = f.world.exits_of(f.hall)[0];
    for entity in [hidden, stranger, witness] {
        f.world.move_entity(entity, f.hall).unwrap();
    }
    f.world.move_entity(f.key, stranger).unwrap();
    restrict(&mut f.world, f.actor, stranger, vec![hidden, exit]);

    let out = run(&mut f.world, f.actor, |ctx| look(ctx, ""));
    let Body::View(view) = &out[0].event.body else {
        panic!("expected room view")
    };
    let mut settings = Settings::default();
    let registry = SettingRegistry::default();
    for mode in ["off", "on"] {
        settings.apply_temporary(&registry.get("screenreader").unwrap().parse(mode).unwrap());
        let tree = view.render(&settings);
        let text = tree.text().unwrap().to_lowercase();
        assert!(
            text.contains("a hooded courier") && text.contains("exits: none"),
            "{text}"
        );
        let nodes = format!("{tree:?}").to_lowercase();
        for secret in [
            "maribel",
            "sable",
            "archivist",
            "crimson",
            "vault",
            "rubies",
            "coffer",
            "north",
            "brass",
        ] {
            assert!(!nodes.contains(secret), "{nodes}");
        }
    }
    for query in [
        "maribel", "mari", "sable", "sab", "crimson", "vault", "coffer", "rubies", "north",
    ] {
        let out = run(&mut f.world, f.actor, |ctx| look(ctx, query));
        assert_eq!(self_feedback(&out), ["You don't see that here."], "{query}");
        let out = run(&mut f.world, f.actor, |ctx| examine(ctx, query));
        assert_eq!(self_feedback(&out), ["You don't see that here."], "{query}");
    }
    let anonymous = run(&mut f.world, f.actor, |ctx| examine(ctx, "courier"));
    assert_eq!(self_feedback(&anonymous), ["A courier in a grey hood."]);
    assert!(crate::agency::known(&f.world, f.actor).contains(&stranger));
    let visible = run(&mut f.world, witness, |ctx| examine(ctx, "sable"));
    let text = &self_feedback(&visible)[0];
    assert!(text.starts_with("An archivist in a crimson robe.\nActions:"));
    assert!(text.contains("give <item> to sable"));
    let app = crate::app();
    let snapshot = (app.snapshot)(&f.world, f.actor);
    let other = (app.snapshot)(&f.world, witness);
    let registry = (app.affordances)(&f.world, &app.caps).unwrap();
    let verdict = Verdict::guest();
    let ctx = InteractionCtx::new(&f.world, &registry, f.actor, &verdict);
    for id in [hidden, stranger, f.key, exit] {
        let wire = WireId(id.0);
        assert!(
            snapshot
                .entities
                .iter()
                .all(|e| e.id != wire && !e.contents.contains(&wire))
        );
        assert!(other.entities.iter().any(|e| e.id == wire));
        assert!(!(app.interactions.can_reference)(&ctx, id));
        assert!((app.interactions.offers)(&ctx, id).is_empty());
        if id != stranger {
            assert!(!crate::agency::known(&f.world, f.actor).contains(&id));
        }
    }
}

#[test]
fn a_personal_name_can_target_a_gift_without_becoming_public() {
    let mut f = fixture();
    let stranger = spawn(&mut f.world, |b| {
        b.add(Creature);
        b.add(GiftRecipient);
        b.add(Name("Maribel".into()));
    });
    f.world.move_entity(stranger, f.hall).unwrap();
    f.world.move_entity(f.key, f.actor).unwrap();
    let witness = crate::witness(&mut f.world, f.hall);
    restrict(&mut f.world, f.actor, stranger, vec![]);
    let out = run(&mut f.world, f.actor, |ctx| {
        crate::verbs::give(ctx, "key to courier")
    });
    assert_eq!(f.world.container_of(f.key), Some(stranger));
    assert_eq!(
        self_feedback(&out)[0],
        "You give a brass key to a hooded courier."
    );
    assert!(!crate::heard(&out, witness)[0].contains("courier"));
}

#[test]
fn a_viewers_nickname_is_independent_of_visibility_and_id_disclosure() {
    struct Nickname {
        viewer: EntityId,
        target: EntityId,
    }

    let mut f = fixture();
    let target = spawn(&mut f.world, |b| {
        b.add(Player);
        b.add(GiftRecipient);
        b.add(Name("Maribel".into()));
        b.add(Aliases(vec!["sable".into()]));
        b.add(Description("The archivist.".into()));
    });
    f.world.move_entity(target, f.hall).unwrap();
    f.world.insert_resource(Nickname {
        viewer: f.actor,
        target,
    });
    f.world.insert_resource(Recognition(|world, viewer, id| {
        let nickname = world.resource::<Nickname>().unwrap();
        if viewer == nickname.viewer && id == nickname.target {
            Appearance {
                name: Some("Red".into()),
                aliases: vec!["runner".into()],
                description: Some("A familiar face.".into()),
                share_id: true,
            }
        } else {
            Appearance::ordinary(world, id)
        }
    }));

    let app = crate::app();
    let snapshot = (app.snapshot)(&f.world, f.actor);
    let person = snapshot
        .entities
        .iter()
        .find(|e| e.id == WireId(target.0))
        .unwrap();
    assert_eq!(person.name, "Red");
    assert_eq!(
        person.details,
        [("description".into(), "A familiar face.".into())]
    );
    for query in ["red", "runner", "familiar"] {
        let out = run(&mut f.world, f.actor, |ctx| examine(ctx, query));
        let text = &self_feedback(&out)[0];
        assert!(text.starts_with("A familiar face.\nActions:"));
        assert!(text.contains(&format!("give <item> to {query}")));
        assert!(!text.contains("Maribel") && !text.contains("sable"));
    }
    for query in ["Maribel", "sable", "archivist"] {
        let out = run(&mut f.world, f.actor, |ctx| examine(ctx, query));
        assert_eq!(self_feedback(&out), ["You don't see that here."]);
    }
    let out = run(&mut f.world, target, |ctx| {
        crate::verbs::tell(ctx, "adventurer hi")
    });
    assert_eq!(self_feedback(&out)[1], "Red tells you, \"hi\"");

    f.world.insert_resource(Visibility(|world, _, id| {
        id != world.resource::<Nickname>().unwrap().target
    }));
    let out = run(&mut f.world, f.actor, |ctx| examine(ctx, "red"));
    assert_eq!(self_feedback(&out), ["You don't see that here."]);
    assert!(!crate::agency::known(&f.world, f.actor).contains(&target));
    let snapshot = (app.snapshot)(&f.world, f.actor);
    assert!(!snapshot.entities.iter().any(|e| e.id == WireId(target.0)));
}

#[test]
fn a_previous_sighting_does_not_grant_targeting_or_disclose_inventory() {
    let mut f = fixture();
    let recipient = spawn(&mut f.world, |b| {
        b.add(GiftRecipient);
        b.add(Creature);
        b.add(Name("Mara".into()));
    });
    let coin = spawn(&mut f.world, |b| {
        b.add(Item);
        b.add(Description("a coin".into()));
    });
    f.world.move_entity(coin, f.actor).unwrap();
    f.world.move_entity(f.key, f.actor).unwrap();
    f.world.move_entity(recipient, f.hall).unwrap();
    let app = crate::app();
    let registry = (app.affordances)(&f.world, &app.caps).unwrap();
    let verdict = Verdict::guest();
    let action = crate::affordances::give_action(f.actor, f.key, recipient);
    let ctx = InteractionCtx::new(&f.world, &registry, f.actor, &verdict);
    assert!((app.interactions.validate)(&ctx, &action).is_ok());

    restrict(&mut f.world, f.actor, f.garden, vec![f.key]);
    let ctx = InteractionCtx::new(&f.world, &registry, f.actor, &verdict);
    let offers = app.interactions.classified_offers(&ctx, recipient);
    let give = offers
        .iter()
        .find(|o| o.proposal().partial().affordance().as_str() == "give")
        .unwrap();
    assert_eq!(
        give.proposal().candidates()[0].values(),
        [Value::Entity(coin)]
    );
    assert!((app.interactions.validate)(&ctx, &action).is_err());
    let out = run(&mut f.world, f.actor, |ctx| inventory(ctx, ""));
    assert_eq!(self_feedback(&out), ["You are carrying: a coin."]);
    let out = run(&mut f.world, f.actor, |ctx| {
        crate::verbs::give(ctx, "key to Mara")
    });
    assert_eq!(self_feedback(&out), ["You aren't carrying \"key\"."]);
    assert_eq!(f.world.container_of(f.key), Some(f.actor));

    let chest = spawn(&mut f.world, |b| {
        b.add(Container);
        b.add(Name("chest".into()));
    });
    f.world.move_entity(chest, f.hall).unwrap();
    f.world.move_entity(f.key, chest).unwrap();
    let out = run(&mut f.world, f.actor, |ctx| look(ctx, "in chest"));
    assert_eq!(self_feedback(&out), ["It is empty."]);
    let out = run(&mut f.world, f.actor, |ctx| examine(ctx, "chest"));
    let text = &self_feedback(&out)[0];
    assert!(text.starts_with("You see nothing special about chest.\nIt is empty.\nActions:"));
    assert!(!text.contains("brass") && !text.contains("key"));
    assert!(!text.contains("from chest"));
    let ctx = InteractionCtx::new(&f.world, &registry, f.actor, &verdict);
    assert!(
        app.interactions
            .classified_offers(&ctx, chest)
            .iter()
            .all(|o| o.proposal().partial().affordance().as_str() != "take_from")
    );
    for name in ["key", "missing"] {
        let out = run(&mut f.world, f.actor, |ctx| {
            crate::verbs::take(ctx, &format!("{name} from chest"))
        });
        assert_eq!(self_feedback(&out), ["You don't see that inside."]);
    }
    assert_eq!(f.world.container_of(f.key), Some(chest));
}

#[test]
fn an_owned_nest_extends_range_without_piercing_a_nested_locus() {
    use crate::hoard::Nest;
    let mut f = fixture();
    let nest = spawn(&mut f.world, |b| {
        b.add(Container);
    });
    f.world.relate::<Nest>(f.actor, nest).unwrap();
    f.world.move_entity(nest, f.garden).unwrap();
    f.world.move_entity(f.key, nest).unwrap();
    assert!(crate::agency::known(&f.world, f.actor).contains(&f.key));
    let inner = spawn(&mut f.world, |b| {
        b.add(Locus);
    });
    f.world.move_entity(inner, f.hall).unwrap();
    f.world.move_entity(nest, inner).unwrap();
    assert!(!crate::agency::known(&f.world, f.actor).contains(&f.key));
    assert!(!crate::agency::watched(&f.world, f.actor).contains(&nest));
}

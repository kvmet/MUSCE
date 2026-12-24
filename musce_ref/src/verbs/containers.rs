//! Container command parsing. The `put` and `give` affordances own their rules,
//! structural mutations, and narration.

use musce::action::Ctx;

use crate::names::{self, Scope};

/// `put <item> in <container>` accepts a carried container or one on the floor.
pub fn put(ctx: &mut Ctx, args: &str) {
    let Some((item_query, container_query)) = super::split_preposition(args, "in")
        .filter(|(item, container)| !item.is_empty() && !container.is_empty())
    else {
        ctx.refuse("Put what where? (put <item> in <container>)");
        return;
    };

    let Some(item) = names::resolve(ctx.world, ctx.actor(), Scope::Inventory, item_query) else {
        ctx.refuse(format!("You aren't carrying \"{item_query}\"."));
        return;
    };
    let Some(container) = names::reachable(ctx.world, ctx.actor(), container_query) else {
        ctx.refuse(format!("You don't see \"{container_query}\" here."));
        return;
    };

    let action = crate::affordances::put_action(ctx.actor(), item, container);
    crate::affordances::perform_command(ctx, &action, "You can't put that there.");
}

/// `give <item> to <someone>`: hand a held thing to a being in the room.
/// Three-party like `wave at`: the actor, the recipient, and the rest of the room
/// each read their own line. The canonical guards decide whether the selected
/// recipient accepts gifts; to stash a thing in an object, use `put`.
pub fn give(ctx: &mut Ctx, args: &str) {
    let Some((item_query, who_query)) = split(args, " to ") else {
        ctx.refuse("Give what to whom? (give <item> to <someone>)");
        return;
    };

    let Some(item) = names::resolve(ctx.world, ctx.actor(), Scope::Inventory, item_query) else {
        ctx.refuse(format!("You aren't carrying \"{item_query}\"."));
        return;
    };
    let Some(recipient) = names::resolve(ctx.world, ctx.actor(), Scope::Room, who_query) else {
        ctx.refuse(format!("You don't see \"{who_query}\" here."));
        return;
    };
    let action = crate::affordances::give_action(ctx.actor(), item, recipient);
    crate::affordances::perform_command(ctx, &action, "You can't give that away.");
}

/// Split `args` on the first occurrence of `sep` into two trimmed, non-empty
/// halves. `None` if the separator is absent or either half is blank, which the
/// callers turn into a usage prompt.
fn split<'a>(args: &'a str, sep: &str) -> Option<(&'a str, &'a str)> {
    let (left, right) = args.split_once(sep)?;
    let (left, right) = (left.trim(), right.trim());
    (!left.is_empty() && !right.is_empty()).then_some((left, right))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kinds::{Container, Creature, GiftRecipient, Item, Player};
    use musce::action::schema::{AffordanceId, Effect, Resolution, Term};
    use musce::action::{Audience, Ctx, PerformError, PerformOutcome, Refusal, StagedEvent};
    use musce::wire::ConnectionId;
    use musce::world::EntityBuilder;
    use musce::world::{Description, EntityId, Locus, Name, World};

    struct Fixture {
        world: World,
        actor: EntityId,
        coin: EntityId,
        chest: EntityId,
        rat: EntityId,
        room: EntityId,
    }

    /// A room holding the actor (carrying a coin), a chest (a `Container`), and a
    /// giant rat (a `Creature`, so a valid gift recipient). Components are
    /// registered as at boot, so the canonical `put` guard can read its typed
    /// container component.
    fn fixture() -> Fixture {
        let mut world = World::new();
        crate::systems::register(&mut world);
        let room = spawn(&mut world, |b| {
            b.add(Locus);
            b.add(Description("a bare room".into()));
        });
        let actor = spawn(&mut world, |b| {
            b.add(Player);
            b.add(GiftRecipient);
            b.add(Name("a fighter".into()));
        });
        world.move_entity(actor, room).unwrap();
        let coin = spawn(&mut world, |b| {
            b.add(Item);
            b.add(Name("a copper coin".into()));
        });
        world.move_entity(coin, actor).unwrap();
        let chest = spawn(&mut world, |b| {
            b.add(Container);
            b.add(Name("a wooden chest".into()));
        });
        world.move_entity(chest, room).unwrap();
        let rat = spawn(&mut world, |b| {
            b.add(Creature);
            b.add(GiftRecipient);
            b.add(Name("a giant rat".into()));
        });
        world.move_entity(rat, room).unwrap();

        Fixture {
            world,
            actor,
            coin,
            chest,
            rat,
            room,
        }
    }

    fn spawn(w: &mut World, f: impl FnOnce(&mut EntityBuilder)) -> EntityId {
        let mut b = EntityBuilder::new();
        f(&mut b);
        w.spawn(b).unwrap()
    }

    fn run(
        world: &mut World,
        actor: EntityId,
        f: impl FnOnce(&mut Ctx),
    ) -> musce::action::EventBatch {
        use musce::action::{Caller, Verdict};

        let mut out = musce::action::EventBatch::default();
        let verdict = Verdict::guest();
        let caps = musce::action::CapRegistry::new();
        let affordances = crate::affordances::build(world, &caps).unwrap();
        let mut ctx = Ctx::new(
            world,
            &affordances,
            Caller::new(actor, ConnectionId(1), &verdict),
            &mut out,
        );
        f(&mut ctx);
        out
    }

    fn perform_give(
        world: &mut World,
        actor: EntityId,
        item: EntityId,
        recipient: EntityId,
    ) -> (
        Result<PerformOutcome, PerformError>,
        musce::action::EventBatch,
    ) {
        use musce::action::{Caller, Verdict};

        let caps = musce::action::CapRegistry::new();
        let affordances = crate::affordances::build(world, &caps).unwrap();
        let verdict = Verdict::guest();
        let mut out = musce::action::EventBatch::default();
        let result = {
            let mut ctx = Ctx::new(
                world,
                &affordances,
                Caller::new(actor, ConnectionId(1), &verdict),
                &mut out,
            );
            ctx.perform(&crate::affordances::give_action(actor, item, recipient))
        };
        (result, out)
    }

    // Directed lines, whether connection- or entity-addressed. Canonical
    // affordance narrators address first person to the actor entity.
    fn feedback(out: &[StagedEvent]) -> Vec<String> {
        out.iter()
            .filter(|o| matches!(o.event.to, Audience::Connection(_) | Audience::Entity(_)))
            .map(crate::event_text)
            .collect()
    }

    #[test]
    fn put_moves_a_held_item_into_the_container() {
        let mut f = fixture();
        let witness = crate::witness(&mut f.world, f.room);
        let out = run(&mut f.world, f.actor, |c| put(c, "coin in chest"));

        assert_eq!(f.world.container_of(f.coin), Some(f.chest));
        assert!(
            feedback(&out)
                .iter()
                .any(|t| t == "You put a copper coin in a wooden chest.")
        );
        assert!(out.iter().any(|o| {
            o.event.to == Audience::Entity(witness)
                && crate::event_text(o).contains("a fighter puts a copper coin in a wooden chest")
        }));
    }

    #[test]
    fn put_nests_a_loaded_bag_without_spilling_its_contents() {
        let mut f = fixture();
        let bag = spawn(&mut f.world, |b| {
            b.add(Container);
            b.add(Name("a leather bag".into()));
        });
        f.world.move_entity(bag, f.actor).unwrap();

        let out = run(&mut f.world, f.actor, |c| {
            put(c, "copper coin IN leather bag")
        });
        assert_eq!(
            crate::heard(&out, f.actor),
            ["You put a copper coin in a leather bag."]
        );
        let out = run(&mut f.world, f.actor, |c| put(c, "bag in wooden chest"));
        assert_eq!(
            crate::heard(&out, f.actor),
            ["You put a leather bag in a wooden chest."]
        );
        assert_eq!(f.world.container_of(bag), Some(f.chest));
        assert_eq!(f.world.container_of(f.coin), Some(bag));
    }

    #[test]
    fn put_rechecks_reach_and_visibility_when_the_action_runs() {
        use crate::perception::Visibility;

        let mut f = fixture();
        let action = crate::affordances::put_action(f.actor, f.coin, f.chest);
        let refused = |world: &mut World| {
            let out = run(world, f.actor, |ctx| {
                assert!(matches!(
                    ctx.perform(&action),
                    Ok(PerformOutcome::Refused(_))
                ));
            });
            assert!(out.is_empty());
            assert_eq!(world.container_of(f.coin), Some(f.actor));
        };

        f.world.move_entity(f.chest, f.rat).unwrap();
        refused(&mut f.world);
        f.world.move_entity(f.chest, f.room).unwrap();
        f.world.insert_resource(Visibility(|world, _, entity| {
            !world.has::<Container>(entity)
        }));
        refused(&mut f.world);
        f.world
            .insert_resource(Visibility(|world, _, entity| !world.has::<Item>(entity)));
        refused(&mut f.world);
    }

    #[test]
    fn put_rejects_beings_and_nested_rooms_even_with_container_markers() {
        let mut f = fixture();
        f.world.insert(f.chest, Locus).unwrap();
        f.world.insert(f.rat, Container).unwrap();
        for query in ["coin in chest", "coin in rat"] {
            let out = run(&mut f.world, f.actor, |ctx| put(ctx, query));
            assert_eq!(feedback(&out), ["You can't put things in that."]);
            assert_eq!(f.world.container_of(f.coin), Some(f.actor));
        }
    }

    #[test]
    fn put_refuses_dropping_a_held_container_into_itself() {
        let mut f = fixture();
        let bag = spawn(&mut f.world, |b| {
            b.add(Container);
            b.add(Name("a leather bag".into()));
        });
        f.world.move_entity(bag, f.actor).unwrap();

        let out = run(&mut f.world, f.actor, |c| put(c, "bag in bag"));
        assert!(crate::heard(&out, f.rat).is_empty());
        assert_eq!(f.world.container_of(bag), Some(f.actor));
        assert!(
            feedback(&out)
                .iter()
                .any(|t| t.contains("can't put that there"))
        );
    }

    #[test]
    fn put_refuses_a_non_container_destination() {
        let mut f = fixture();
        // The rat is a being, not a container.
        let out = run(&mut f.world, f.actor, |c| put(c, "coin in rat"));
        assert_eq!(f.world.container_of(f.coin), Some(f.actor));
        assert!(
            feedback(&out)
                .iter()
                .any(|t| t.contains("can't put things in that"))
        );
    }

    #[test]
    fn put_refuses_an_item_the_actor_is_not_holding() {
        let mut f = fixture();
        let out = run(&mut f.world, f.actor, |c| put(c, "chest in chest"));
        // The chest is on the floor, not held, so there is nothing to put.
        assert!(feedback(&out).iter().any(|t| t.contains("aren't carrying")));
    }

    #[test]
    fn give_hands_an_item_to_a_being_and_narrates_three_ways() {
        let mut f = fixture();
        let witness = crate::witness(&mut f.world, f.room);
        let out = run(&mut f.world, f.actor, |c| give(c, "coin to rat"));

        assert_eq!(f.world.container_of(f.coin), Some(f.rat));
        assert!(
            feedback(&out)
                .iter()
                .any(|t| t == "You give a copper coin to a giant rat.")
        );
        assert!(out.iter().any(|o| {
            matches!(o.event.to, Audience::Entity(e) if e == f.rat)
                && crate::event_text(o).contains("a fighter gives you a copper coin")
        }));
        assert!(out.iter().any(|o| {
            o.event.to == Audience::Entity(witness)
                && crate::event_text(o).contains("a fighter gives a copper coin to a giant rat")
        }));
    }

    #[test]
    fn give_refuses_an_entity_without_the_recipient_capability() {
        let mut f = fixture();
        // The chest is a container, not someone who can be handed a thing.
        let out = run(&mut f.world, f.actor, |c| give(c, "coin to chest"));
        assert_eq!(f.world.container_of(f.coin), Some(f.actor));
        assert!(
            feedback(&out)
                .iter()
                .any(|t| t.contains("can't give things to that"))
        );
    }

    #[test]
    fn give_schema_advertises_the_relation_it_commits() {
        let f = fixture();
        let caps = musce::action::CapRegistry::new();
        let registry = crate::affordances::build(&f.world, &caps).unwrap();
        let schema = registry
            .schema(&AffordanceId::new(crate::affordances::GIVE).unwrap())
            .unwrap();

        assert_eq!(schema.resolution(), Resolution::Contested);
        assert!(matches!(
            schema.effects(),
            [Effect::SetRelation {
                source: Term::Input(item),
                relation,
                target: Term::Input(recipient),
            }] if item.as_str() == "item"
                && relation.as_str() == "contained_by"
                && recipient.as_str() == "recipient"
        ));
    }

    #[test]
    fn canonical_give_guards_held_recipient_kind_and_shared_locus() {
        let mut f = fixture();
        f.world.move_entity(f.coin, f.room).unwrap();
        let (not_held, _) = perform_give(&mut f.world, f.actor, f.coin, f.rat);
        assert!(matches!(
            not_held,
            Ok(PerformOutcome::Refused(Refusal::Guard { index: 0, .. }))
        ));

        f.world.move_entity(f.coin, f.actor).unwrap();
        let (not_recipient, _) = perform_give(&mut f.world, f.actor, f.coin, f.chest);
        assert!(matches!(
            not_recipient,
            Ok(PerformOutcome::Refused(Refusal::Guard { index: 1, .. }))
        ));

        let elsewhere = spawn(&mut f.world, |b| {
            b.add(Locus);
            b.add(Description("another room".into()));
        });
        f.world.move_entity(f.rat, elsewhere).unwrap();
        let (not_here, _) = perform_give(&mut f.world, f.actor, f.coin, f.rat);
        assert!(matches!(
            not_here,
            Ok(PerformOutcome::Refused(Refusal::Guard { index: 3, .. }))
        ));
    }

    #[test]
    fn canonical_give_declares_the_reachable_cycle_as_contested() {
        let mut f = fixture();
        f.world.move_entity(f.rat, f.coin).unwrap();

        let (result, out) = perform_give(&mut f.world, f.actor, f.coin, f.rat);

        assert!(matches!(
            result,
            Ok(PerformOutcome::Refused(Refusal::Resolution { .. }))
        ));
        assert_eq!(f.world.container_of(f.coin), Some(f.actor));
        assert!(out.is_empty(), "a refused mutation must not narrate");
    }

    #[test]
    fn a_missing_separator_prompts_for_usage() {
        let mut f = fixture();
        for args in ["coin", "coin in", "in chest", "coin on chest"] {
            let out = run(&mut f.world, f.actor, |c| put(c, args));
            assert_eq!(
                feedback(&out),
                ["Put what where? (put <item> in <container>)"]
            );
            assert_eq!(f.world.container_of(f.coin), Some(f.actor));
        }
        let give_out = run(&mut f.world, f.actor, |c| give(c, "coin"));
        assert!(
            feedback(&give_out)
                .iter()
                .any(|t| t.contains("Give what to whom?"))
        );
    }
}

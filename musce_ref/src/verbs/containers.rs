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

/// `give <item> to <someone>` transfers a held item immediately.
pub fn give(ctx: &mut Ctx, args: &str) {
    let Some((item_query, who_query)) = super::split_preposition(args, "to")
        .filter(|(item, who)| !item.is_empty() && !who.is_empty())
    else {
        ctx.refuse("Give what to whom? (give <item> to <someone>)");
        return;
    };

    let Some(item) = names::resolve(ctx.world, ctx.actor(), Scope::Inventory, item_query) else {
        ctx.refuse(format!("You aren't carrying \"{item_query}\"."));
        return;
    };
    let Some(recipient) = names::resolve_self(ctx.actor(), who_query)
        .or_else(|| names::resolve(ctx.world, ctx.actor(), Scope::Room, who_query))
    else {
        ctx.refuse(format!("You don't see \"{who_query}\" here."));
        return;
    };
    let action = crate::affordances::give_action(ctx.actor(), item, recipient);
    crate::affordances::perform_command(ctx, &action, "You can't give that away.");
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
    fn give_transfers_a_loaded_container_intact() {
        let mut f = fixture();
        f.world.move_entity(f.coin, f.chest).unwrap();
        f.world.move_entity(f.chest, f.actor).unwrap();
        let out = run(&mut f.world, f.actor, |c| {
            give(c, "wooden chest\tTO  giant rat")
        });

        assert_eq!(
            crate::heard(&out, f.actor),
            ["You give a wooden chest to a giant rat."]
        );
        assert_eq!(f.world.container_of(f.chest), Some(f.rat));
        assert_eq!(f.world.container_of(f.coin), Some(f.chest));
    }

    #[test]
    fn give_resolves_self_before_matching_room_names() {
        let mut f = fixture();
        f.world.insert(f.rat, Name("a merchant".into())).unwrap();
        for query in ["coin to me", "coin to Self", "coin to myself"] {
            let out = run(&mut f.world, f.actor, |c| give(c, query));
            assert_eq!(feedback(&out), ["You already have it."]);
            assert_eq!(f.world.container_of(f.coin), Some(f.actor));
        }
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
            schema.contract().guarantees.effects.as_slice(),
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
    fn canonical_give_checks_possession_recipient_kind_and_room() {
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
    fn give_requires_a_recipient_directly_in_the_room() {
        let mut f = fixture();
        for parent in [f.chest, f.coin] {
            f.world.move_entity(f.rat, parent).unwrap();
            let (result, out) = perform_give(&mut f.world, f.actor, f.coin, f.rat);
            assert!(matches!(
                result,
                Ok(PerformOutcome::Refused(Refusal::Guard { index: 3, .. }))
            ));
            assert_eq!(f.world.container_of(f.coin), Some(f.actor));
            assert!(out.is_empty());
        }
    }

    #[test]
    fn give_rechecks_visibility_before_transferring_or_narrating() {
        use crate::perception::Visibility;

        let mut f = fixture();
        for rule in [
            Visibility(|world, _, e| !world.has::<Creature>(e)),
            Visibility(|world, _, e| !world.has::<Item>(e)),
        ] {
            f.world.insert_resource(rule);
            let (result, out) = perform_give(&mut f.world, f.actor, f.coin, f.rat);
            assert!(matches!(
                result,
                Ok(PerformOutcome::Refused(Refusal::Resolution { .. }))
            ));
            assert_eq!(f.world.container_of(f.coin), Some(f.actor));
            assert!(out.is_empty());
        }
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
        for args in ["coin", "coin to", "to rat", "coin toward rat"] {
            let out = run(&mut f.world, f.actor, |c| give(c, args));
            assert_eq!(
                feedback(&out),
                ["Give what to whom? (give <item> to <someone>)"]
            );
            assert_eq!(f.world.container_of(f.coin), Some(f.actor));
        }
    }
}

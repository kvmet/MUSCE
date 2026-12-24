//! The reference app's generic pointing policy. [`snapshot`] projects the
//! perceivable world; [`offers`] exposes app-selected partial canonical actions;
//! [`validate`] narrows complete client actions before they are performed. The
//! host owns routing and canonical validation but no game vocabulary.
//!
//! An actor sees its enclosing room up to nested locus boundaries. The room's
//! relation-backed exits are also projected for pointing clients.
//!
//! See `docs/architecture/networking-and-sessions.md` and
//! `docs/architecture/offers.md`.

use musce::InteractionCtx;
use musce::action::schema::{
    Action, AffordanceId, ParameterBinding, ParameterId, PartialAction, Value,
};
use musce::action::{InputCandidates, OfferProposal};
use musce::wire::{Entity, SnapshotData, WireId};
use musce::world::{EntityId, Locus, World};

use crate::exits::ExitQueries;
use crate::kinds::{Container, Creature, Edible, Exit, Item, Player};
use crate::perception::Sight;
use crate::verbs::Locked;

pub fn can_reference(ctx: &InteractionCtx<'_>, id: EntityId) -> bool {
    Sight::new(ctx.world, ctx.actor()).can_reference(id)
}

/// Project the perceivable containment tree for `actor`, rooted at its enclosing
/// room. The actor node's contents are its inventory.
pub fn snapshot(world: &World, actor: EntityId) -> SnapshotData {
    let sight = Sight::new(world, actor);
    let root = sight.root();
    let mut entities = Vec::new();
    collect(world, &sight, root, &mut entities);
    SnapshotData {
        root: WireId(root.0),
        actor: WireId(actor.0),
        entities,
    }
}

fn collect(world: &World, sight: &Sight<'_>, id: EntityId, out: &mut Vec<Entity>) {
    let nested_locus = id != sight.root() && world.has::<Locus>(id);
    let mut contents = if nested_locus {
        Vec::new()
    } else {
        world.contents(id).to_vec()
    };
    if !nested_locus && world.has::<Locus>(id) {
        contents.extend_from_slice(world.exits_of(id));
    }
    contents.retain(|&child| child != sight.root() && sight.can_reference(child));
    let view = sight
        .appearance(id)
        .expect("snapshot includes only visible entities");
    out.push(Entity {
        id: WireId(id.0),
        name: view
            .name
            .or_else(|| view.description.clone())
            .unwrap_or_else(|| "something".into()),
        kinds: kinds_of(world, id),
        contents: contents.iter().map(|child| WireId(child.0)).collect(),
        details: view
            .description
            .map(|description| vec![("description".into(), description)])
            .unwrap_or_default(),
    });
    for child in contents {
        collect(world, sight, child, out);
    }
}

fn kinds_of(world: &World, id: EntityId) -> Vec<String> {
    [
        (world.has::<Locus>(id), "locus"),
        (world.has::<Player>(id), "player"),
        (world.has::<Creature>(id), "creature"),
        (world.has::<Container>(id), "container"),
        (world.has::<Item>(id), "item"),
        (world.has::<Exit>(id), "exit"),
        (world.has::<Edible>(id), "edible"),
        (world.has::<Locked>(id), "locked"),
    ]
    .into_iter()
    .filter(|(present, _)| *present)
    .map(|(_, tag)| tag.to_string())
    .collect()
}

/// Expose the reference app's canonical `give` affordance with the clicked entity
/// bound as `recipient`. The actor's current inventory supplies presentation
/// candidates for the missing `item`; the engine classifies the proposal.
pub fn offers(ctx: &InteractionCtx<'_>, clicked: EntityId) -> Vec<OfferProposal> {
    if !pointable(ctx.world, ctx.actor(), clicked) {
        return Vec::new();
    }
    let item = ParameterId::new("item").expect("static parameter id");
    let recipient = ParameterId::new("recipient").expect("static parameter id");
    let sight = Sight::new(ctx.world, ctx.actor());
    let candidates = ctx
        .world
        .contents(ctx.actor())
        .iter()
        .copied()
        .filter(|&id| sight.can_reference(id))
        .map(Value::Entity)
        .collect::<Vec<_>>();
    vec![OfferProposal::new(
        PartialAction::new(
            AffordanceId::new(crate::affordances::GIVE).expect("static affordance id"),
            vec![ParameterBinding::new(recipient, Value::Entity(clicked))],
        ),
        vec![InputCandidates::new(item, candidates)],
    )]
}

/// Narrow a complete, untrusted pointing action using reference-app exposure
/// policy. Canonical liveness, authority, and guards are enforced afterward.
pub fn validate(ctx: &InteractionCtx<'_>, action: &Action) -> Result<(), String> {
    if action.affordance().as_str() != crate::affordances::GIVE {
        return Err("You can't do that.".into());
    }
    let [Value::Entity(item), Value::Entity(recipient)] = action.inputs() else {
        return Err("You can't do that.".into());
    };
    if !pointable(ctx.world, ctx.actor(), *recipient) {
        return Err("You don't see that here.".into());
    }
    if !ctx.world.contents(ctx.actor()).contains(item) || !can_reference(ctx, *item) {
        return Err("You can't reach that.".into());
    }
    Ok(())
}

fn pointable(world: &World, actor: EntityId, id: EntityId) -> bool {
    let sight = Sight::new(world, actor);
    sight.room().is_some() && id != sight.root() && sight.can_reference(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use musce::action::{CapRegistry, OfferStatus, Verdict};
    use musce::world::EntityBuilder;
    use musce::world::{Description, Name};

    use crate::exits::LeadsFrom;
    use crate::kinds::{Container, GiftRecipient, Item};

    struct Fixture {
        world: World,
        room: EntityId,
        actor: EntityId,
        coin: EntityId,
        recipient: EntityId,
        chest: EntityId,
        rock: EntityId,
    }

    fn spawn(world: &mut World, build: impl FnOnce(&mut EntityBuilder)) -> EntityId {
        let mut builder = EntityBuilder::new();
        build(&mut builder);
        world.spawn(builder).unwrap()
    }

    fn fixture() -> Fixture {
        let mut world = World::new();
        crate::systems::register(&mut world);
        let room = spawn(&mut world, |builder| {
            builder.add(Locus);
            builder.add(Description("a bare room".into()));
        });
        let actor = spawn(&mut world, |builder| {
            builder.add(Player);
            builder.add(Name("an adventurer".into()));
        });
        world.move_entity(actor, room).unwrap();
        let coin = spawn(&mut world, |builder| {
            builder.add(Item);
            builder.add(Name("a copper coin".into()));
        });
        world.move_entity(coin, actor).unwrap();
        let recipient = spawn(&mut world, |builder| {
            builder.add(Creature);
            builder.add(GiftRecipient);
            builder.add(Name("a brass drone".into()));
        });
        world.move_entity(recipient, room).unwrap();
        let chest = spawn(&mut world, |builder| {
            builder.add(Container);
            builder.add(Name("a wooden chest".into()));
        });
        world.move_entity(chest, room).unwrap();
        let rock = spawn(&mut world, |builder| {
            builder.add(Item);
            builder.add(Name("a smooth rock".into()));
            builder.add(Description("a smooth grey rock, worn round".into()));
        });
        world.move_entity(rock, room).unwrap();
        Fixture {
            world,
            room,
            actor,
            coin,
            recipient,
            chest,
            rock,
        }
    }

    fn node(snapshot: &SnapshotData, id: EntityId) -> &Entity {
        snapshot
            .entities
            .iter()
            .find(|entity| entity.id == WireId(id.0))
            .expect("entity in snapshot")
    }

    #[test]
    fn snapshot_projects_room_inventory_kinds_and_details() {
        let fixture = fixture();
        let snapshot = snapshot(&fixture.world, fixture.actor);
        assert_eq!(snapshot.root, WireId(fixture.room.0));
        assert_eq!(snapshot.actor, WireId(fixture.actor.0));
        assert_eq!(
            node(&snapshot, fixture.actor).contents,
            vec![WireId(fixture.coin.0)]
        );
        assert!(
            node(&snapshot, fixture.chest)
                .kinds
                .contains(&"container".to_string())
        );
        assert_eq!(
            node(&snapshot, fixture.rock).details,
            vec![(
                "description".to_string(),
                "a smooth grey rock, worn round".to_string()
            )]
        );
    }

    #[test]
    fn snapshot_projects_relation_backed_exits_under_the_room() {
        let mut fixture = fixture();
        let exit = spawn(&mut fixture.world, |builder| {
            builder.add(Exit);
            builder.add(Name("east".into()));
        });
        fixture
            .world
            .relate::<LeadsFrom>(exit, fixture.room)
            .unwrap();

        let snapshot = snapshot(&fixture.world, fixture.actor);
        assert!(
            node(&snapshot, fixture.room)
                .contents
                .contains(&WireId(exit.0))
        );
        assert!(pointable(&fixture.world, fixture.actor, exit));
    }

    #[test]
    fn snapshot_stops_at_nested_perception_boundaries() {
        let mut fixture = fixture();
        let inner = spawn(&mut fixture.world, |builder| {
            builder.add(Locus);
            builder.add(Name("a sealed room".into()));
        });
        fixture.world.move_entity(inner, fixture.room).unwrap();
        let secret = spawn(&mut fixture.world, |builder| {
            builder.add(Item);
            builder.add(Name("a hidden ledger".into()));
            builder.add(Description("names no outsider should read".into()));
        });
        fixture.world.move_entity(secret, inner).unwrap();
        let inner_exit = spawn(&mut fixture.world, |builder| {
            builder.add(Exit);
            builder.add(Name("hidden passage".into()));
        });
        fixture
            .world
            .relate::<LeadsFrom>(inner_exit, inner)
            .unwrap();
        let ordinary_child = spawn(&mut fixture.world, |builder| {
            builder.add(Item);
            builder.add(Name("a visible spool".into()));
        });
        fixture
            .world
            .move_entity(ordinary_child, fixture.chest)
            .unwrap();

        let snapshot = snapshot(&fixture.world, fixture.actor);
        let ids = snapshot
            .entities
            .iter()
            .map(|entity| entity.id)
            .collect::<Vec<_>>();

        assert!(ids.contains(&WireId(inner.0)));
        assert!(ids.contains(&WireId(ordinary_child.0)));
        assert!(!ids.contains(&WireId(secret.0)));
        assert!(!ids.contains(&WireId(inner_exit.0)));
        assert!(node(&snapshot, inner).contents.is_empty());
        assert!(snapshot.entities.iter().all(|entity| {
            !entity.contents.contains(&WireId(secret.0))
                && !entity.contents.contains(&WireId(inner_exit.0))
        }));
        assert!(snapshot.entities.iter().all(|entity| {
            entity.id == snapshot.root
                || pointable(&fixture.world, fixture.actor, EntityId(entity.id.0))
        }));
    }

    #[test]
    fn visible_exit_behind_nested_locus_does_not_expose_its_contents() {
        let mut fixture = fixture();
        let inner = spawn(&mut fixture.world, |builder| {
            builder.add(Locus);
            builder.add(Name("a sealed room".into()));
        });
        fixture.world.move_entity(inner, fixture.room).unwrap();
        let exit = spawn(&mut fixture.world, |builder| {
            builder.add(Exit);
            builder.add(Name("a remote hatch".into()));
        });
        fixture
            .world
            .relate::<LeadsFrom>(exit, fixture.room)
            .unwrap();
        fixture.world.move_entity(exit, inner).unwrap();
        let hidden = spawn(&mut fixture.world, |builder| {
            builder.add(Item);
            builder.add(Name("a hidden token".into()));
        });
        fixture.world.move_entity(hidden, exit).unwrap();

        let snapshot = snapshot(&fixture.world, fixture.actor);

        assert!(pointable(&fixture.world, fixture.actor, exit));
        assert!(!pointable(&fixture.world, fixture.actor, hidden));
        assert!(
            snapshot
                .entities
                .iter()
                .any(|entity| entity.id == WireId(exit.0))
        );
        assert!(
            snapshot
                .entities
                .iter()
                .all(|entity| entity.id != WireId(hidden.0))
        );
        assert!(node(&snapshot, exit).contents.is_empty());
    }

    #[test]
    fn actor_without_a_locus_keeps_actor_rooted_fallback() {
        let mut world = World::new();
        crate::systems::register(&mut world);
        let actor = spawn(&mut world, |builder| {
            builder.add(Player);
            builder.add(Name("a drifting actor".into()));
        });
        let nested = spawn(&mut world, |builder| {
            builder.add(Locus);
            builder.add(Name("a carried model".into()));
        });
        world.move_entity(nested, actor).unwrap();
        let ordinary = spawn(&mut world, |builder| {
            builder.add(Item);
            builder.add(Name("a loose compass".into()));
        });
        world.move_entity(ordinary, actor).unwrap();
        let child = spawn(&mut world, |builder| {
            builder.add(Item);
            builder.add(Name("a model figure".into()));
        });
        world.move_entity(child, nested).unwrap();

        let snapshot = snapshot(&world, actor);

        assert_eq!(snapshot.root, WireId(actor.0));
        assert!(
            snapshot
                .entities
                .iter()
                .any(|entity| entity.id == WireId(ordinary.0))
        );
        assert!(
            snapshot
                .entities
                .iter()
                .any(|entity| entity.id == WireId(nested.0))
        );
        assert!(node(&snapshot, nested).contents.is_empty());
        assert!(
            snapshot
                .entities
                .iter()
                .all(|entity| entity.id != WireId(child.0))
        );
    }

    #[test]
    fn app_proposes_partial_give_and_engine_classifies_it() {
        let fixture = fixture();
        let caps = CapRegistry::new();
        let registry = crate::affordances::build(&fixture.world, &caps).unwrap();
        let verdict = Verdict::guest();
        let ctx = InteractionCtx::new(&fixture.world, &registry, fixture.actor, &verdict);

        let proposal = offers(&ctx, fixture.recipient).pop().unwrap();
        assert_eq!(proposal.candidates().len(), 1);
        assert_eq!(
            proposal.candidates()[0].values(),
            &[Value::Entity(fixture.coin)]
        );
        let classified = registry
            .classify_offer(&fixture.world, &verdict, fixture.actor, proposal)
            .unwrap();
        assert!(matches!(
            classified.status(),
            OfferStatus::Needs { parameters }
                if parameters.iter().map(ParameterId::as_str).eq(["item"])
        ));

        let chest = offers(&ctx, fixture.chest).pop().unwrap();
        let classified = registry
            .classify_offer(&fixture.world, &verdict, fixture.actor, chest)
            .unwrap();
        assert!(matches!(
            classified.status(),
            OfferStatus::Refused { reason } if &**reason == "You can't give things to that."
        ));
    }

    #[test]
    fn app_validation_accepts_only_exposed_reachable_actions() {
        let mut fixture = fixture();
        let caps = CapRegistry::new();
        let registry = crate::affordances::build(&fixture.world, &caps).unwrap();
        let verdict = Verdict::guest();
        let ctx = InteractionCtx::new(&fixture.world, &registry, fixture.actor, &verdict);
        assert!(
            validate(
                &ctx,
                &crate::affordances::give_action(fixture.actor, fixture.coin, fixture.recipient,),
            )
            .is_ok()
        );
        assert_eq!(
            validate(
                &ctx,
                &crate::affordances::give_action(fixture.actor, fixture.rock, fixture.recipient,),
            ),
            Err("You can't reach that.".into())
        );

        let elsewhere = spawn(&mut fixture.world, |builder| {
            builder.add(Locus);
        });
        let far_recipient = spawn(&mut fixture.world, |builder| {
            builder.add(Creature);
            builder.add(GiftRecipient);
        });
        fixture.world.move_entity(far_recipient, elsewhere).unwrap();
        let ctx = InteractionCtx::new(&fixture.world, &registry, fixture.actor, &verdict);
        assert!(offers(&ctx, far_recipient).is_empty());
        assert_eq!(
            validate(
                &ctx,
                &crate::affordances::give_action(fixture.actor, fixture.coin, far_recipient),
            ),
            Err("You don't see that here.".into())
        );
    }
}

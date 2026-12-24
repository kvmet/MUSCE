//! Examination and pointing share discovery and disclosure. Pointing also
//! requires a snapshot and live validation of each complete action.
//!
//! An actor sees its enclosing room up to nested locus boundaries. The room's
//! relation-backed exits are also projected for pointing clients.
//!
//! See `docs/architecture/networking-and-sessions.md` and
//! `docs/architecture/offers.md`.

use musce::action::schema::{
    Action, ParameterBinding, ParameterId, PartialAction, Value, ValueSort,
};
use musce::action::{ClassifiedOffer, InputCandidates, OfferProposal, OfferStatus};
use musce::wire::{Entity, SnapshotData, WireId};
use musce::world::{EntityId, Locus, World};
use musce::{Disclosure, InteractionCtx, InteractionPolicy};

use crate::affordances::{TAKE, TAKE_FROM, is_storage_container};
use crate::exits::ExitQueries;
use crate::kinds::{Container, Creature, Edible, Exit, GiftRecipient, Item, Player};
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

pub(crate) fn policy() -> InteractionPolicy {
    InteractionPolicy {
        can_reference,
        offers,
        disclose,
        validate,
        ..InteractionPolicy::none()
    }
}

/// Match the command parser's reach before asking the guards about applicability.
fn in_scope(ctx: &InteractionCtx<'_>, action: &str, role: &str, entity: EntityId) -> bool {
    let actor = ctx.actor();
    let Some(room) = ctx.world.enclosing_locus(actor) else {
        return false;
    };
    if entity == actor || entity == room {
        return false;
    }
    let parent = ctx.world.container_of(entity);
    let reachable = match role {
        "exit" => ctx.world.exits_of(room).contains(&entity),
        "container" => {
            crate::names::in_reach(ctx.world, actor, entity)
                && is_storage_container(ctx.world, entity)
        }
        "item" if action == TAKE_FROM => parent.is_some_and(|source| {
            source != actor
                && source != room
                && is_storage_container(ctx.world, source)
                && crate::names::in_reach(ctx.world, actor, source)
                && can_reference(ctx, source)
                && !ctx.world.has::<Locus>(entity)
                && !ctx.world.has::<Player>(entity)
                && !ctx.world.has::<Creature>(entity)
        }),
        "item" if action != TAKE => parent == Some(actor),
        "food" => parent == Some(actor),
        _ => parent == Some(room),
    };
    reachable && can_reference(ctx, entity)
}

fn offers(ctx: &InteractionCtx<'_>, clicked: EntityId) -> Vec<OfferProposal> {
    let Some(room) = ctx.world.enclosing_locus(ctx.actor()) else {
        return vec![];
    };
    ctx.affordances
        .discover(clicked)
        .filter_map(|partial| {
            let schema = ctx
                .affordances
                .schema(partial.affordance())
                .expect("registered discovery");
            let selected = partial.bindings()[0].parameter();
            let action = schema.id().as_str();
            if !schema.gate().permits(ctx.verdict())
                || !in_scope(ctx, action, selected.as_str(), clicked)
            {
                return None;
            }
            let mut candidates = Vec::new();
            for input in schema.inputs().filter(|p| {
                p.id() != selected && schema.public_input(p.id()) && p.sort() == &ValueSort::Entity
            }) {
                let role = input.id().as_str();
                if action == TAKE_FROM {
                    return retrieval_offer(ctx, clicked, partial, input.id());
                }
                let values = ctx
                    .world
                    .contents(ctx.actor())
                    .iter()
                    .chain(ctx.world.contents(room))
                    .copied()
                    .filter(|&entity| entity != clicked && in_scope(ctx, action, role, entity))
                    .filter(|&entity| role != "recipient" || ctx.world.has::<GiftRecipient>(entity))
                    .map(Value::Entity)
                    .collect::<Vec<_>>();
                candidates.push(InputCandidates::new(input.id().clone(), values));
            }
            Some(OfferProposal::new(partial, candidates))
        })
        .collect()
}

fn retrieval_offer(
    ctx: &InteractionCtx<'_>,
    clicked: EntityId,
    partial: PartialAction,
    missing: &ParameterId,
) -> Option<OfferProposal> {
    if missing.as_str() == "container" {
        let source = ctx.world.container_of(clicked)?;
        let binding = ParameterBinding::new(missing.clone(), Value::Entity(source));
        let bound = PartialAction::new(
            partial.affordance().clone(),
            vec![partial.bindings()[0].clone(), binding],
        );
        return Some(OfferProposal::new(bound, vec![]));
    }
    let items = ctx
        .world
        .contents(clicked)
        .iter()
        .copied()
        .filter(|&id| in_scope(ctx, TAKE_FROM, "item", id))
        .map(Value::Entity)
        .collect::<Vec<_>>();
    if items.is_empty() {
        return None;
    }
    let choices = InputCandidates::new(missing.clone(), items);
    Some(OfferProposal::new(partial, vec![choices]))
}

fn disclose(ctx: &InteractionCtx<'_>, offer: &ClassifiedOffer) -> Disclosure {
    let proposal = offer.proposal();
    let partial = proposal.partial();
    if matches!(offer.status(), OfferStatus::Refused { .. }) {
        if partial.affordance().as_str() == crate::affordances::GO
            && partial.bindings()[0]
                .value()
                .as_entity()
                .is_some_and(|id| ctx.world.has::<Locked>(id))
        {
            return Disclosure::Show;
        }
        return Disclosure::Hide;
    }
    for set in proposal.candidates() {
        if set.values().is_empty() {
            let reason = match set.parameter().as_str() {
                "item" if partial.affordance().as_str() == TAKE_FROM => return Disclosure::Hide,
                "item" => "You need an item in hand.",
                "recipient" => "There is no one to give it to.",
                "container" => "There is nowhere to put it.",
                _ => return Disclosure::Hide,
            };
            return Disclosure::Refuse(reason.into());
        }
    }
    Disclosure::Show
}

fn validate(ctx: &InteractionCtx<'_>, action: &Action) -> Result<(), String> {
    let Some(schema) = ctx.affordances.schema(action.affordance()) else {
        return Err("You can't do that.".into());
    };
    if schema.discovery().is_none()
        || action.actor() != ctx.actor()
        || action.inputs().len() != schema.inputs().count()
    {
        return Err("You can't do that.".into());
    }
    for input in schema.inputs().filter(|p| schema.public_input(p.id())) {
        if let Value::Entity(entity) =
            &action.inputs()[input.input_slot().expect("input parameter") as usize]
            && !in_scope(ctx, schema.id().as_str(), input.id().as_str(), *entity)
        {
            return Err(if input.id().as_str() == "item" {
                "You can't reach that."
            } else {
                "You don't see that here."
            }
            .into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use musce::action::{CapRegistry, Verdict};
    use musce::world::EntityBuilder;
    use musce::world::{Description, Name};

    use crate::exits::LeadsFrom;
    use crate::kinds::{Container, Item};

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
        assert!(Sight::new(&fixture.world, fixture.actor).can_reference(exit));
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
                || Sight::new(&fixture.world, fixture.actor).can_reference(EntityId(entity.id.0))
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

        assert!(Sight::new(&fixture.world, fixture.actor).can_reference(exit));
        assert!(!Sight::new(&fixture.world, fixture.actor).can_reference(hidden));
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

        let visible = policy().classified_offers(&ctx, fixture.recipient);
        let [classified] = visible.as_slice() else {
            panic!("{visible:?}")
        };
        let proposal = classified.proposal();
        assert_eq!(proposal.partial().affordance().as_str(), "give");
        assert_eq!(proposal.candidates().len(), 1);
        assert_eq!(
            proposal.candidates()[0].values(),
            &[Value::Entity(fixture.coin)]
        );
        assert!(matches!(
            classified.status(),
            OfferStatus::Needs { parameters }
                if parameters.iter().map(ParameterId::as_str).eq(["item"])
        ));

        let chest = offers(&ctx, fixture.chest)
            .into_iter()
            .find(|proposal| proposal.partial().affordance().as_str() == "give")
            .unwrap();
        assert!(
            policy()
                .classified_offers(&ctx, fixture.chest)
                .iter()
                .all(|offer| offer.proposal().partial().affordance().as_str() != "give")
        );
        let classified = registry
            .classify_offer(&fixture.world, &verdict, fixture.actor, chest)
            .unwrap();
        assert!(matches!(
            classified.status(),
            OfferStatus::Refused { reason } if &**reason == "You can't give things to that."
        ));
    }

    #[test]
    fn give_drops_a_recipient_who_moves_inside_a_container() {
        let mut f = fixture();
        let registry = crate::affordances::build(&f.world, &CapRegistry::new()).unwrap();
        let verdict = Verdict::guest();
        let action = crate::affordances::give_action(f.actor, f.coin, f.recipient);
        let ctx = InteractionCtx::new(&f.world, &registry, f.actor, &verdict);
        assert!(validate(&ctx, &action).is_ok());

        f.world.move_entity(f.recipient, f.chest).unwrap();
        let ctx = InteractionCtx::new(&f.world, &registry, f.actor, &verdict);
        assert!(validate(&ctx, &action).is_err());
        let offers = policy().classified_offers(&ctx, f.coin);
        let give = offers
            .iter()
            .find(|o| o.proposal().partial().affordance().as_str() == "give")
            .unwrap();
        assert!(give.proposal().candidates()[0].values().is_empty());
    }

    #[test]
    fn put_offers_only_reachable_storage_and_rechecks_it_at_execution() {
        let mut f = fixture();
        let registry = crate::affordances::build(&f.world, &CapRegistry::new()).unwrap();
        let verdict = Verdict::guest();
        f.world.insert(f.recipient, Container).unwrap();
        let cabin = spawn(&mut f.world, |b| {
            b.add(Container);
            b.add(Locus);
        });
        f.world.move_entity(cabin, f.room).unwrap();
        let bag = spawn(&mut f.world, |b| {
            b.add(Container);
        });
        f.world.move_entity(bag, f.actor).unwrap();
        let ctx = InteractionCtx::new(&f.world, &registry, f.actor, &verdict);
        let offers = policy().classified_offers(&ctx, f.coin);
        let put = offers
            .iter()
            .find(|o| o.proposal().partial().affordance().as_str() == "put")
            .unwrap();
        assert_eq!(
            put.proposal().candidates()[0].values(),
            &[Value::Entity(bag), Value::Entity(f.chest)]
        );
        let action = crate::affordances::put_action(f.actor, f.coin, f.chest);
        assert!(validate(&ctx, &action).is_ok());
        f.world.move_entity(f.chest, f.recipient).unwrap();
        let ctx = InteractionCtx::new(&f.world, &registry, f.actor, &verdict);
        assert!(validate(&ctx, &action).is_err());
    }

    #[test]
    fn take_from_offers_direct_contents_and_binds_the_source_on_item_click() {
        let mut f = fixture();
        let registry = crate::affordances::build(&f.world, &CapRegistry::new()).unwrap();
        let verdict = Verdict::guest();
        f.world.move_entity(f.rock, f.chest).unwrap();
        let ctx = InteractionCtx::new(&f.world, &registry, f.actor, &verdict);
        let retrieval = |id| {
            policy()
                .classified_offers(&ctx, id)
                .into_iter()
                .find(|o| o.proposal().partial().affordance().as_str() == TAKE_FROM)
                .unwrap()
        };
        let chest = retrieval(f.chest);
        assert_eq!(
            chest.proposal().candidates()[0].values(),
            &[Value::Entity(f.rock)]
        );
        assert!(matches!(chest.status(), OfferStatus::Needs { .. }));
        let rock = retrieval(f.rock);
        assert_eq!(rock.status(), &OfferStatus::Available);
        let action = registry
            .complete_action(&f.world, f.actor, rock.proposal().partial())
            .unwrap();
        assert_eq!(
            action.inputs(),
            &[Value::Entity(f.rock), Value::Entity(f.chest)]
        );
        assert!(validate(&ctx, &action).is_ok());

        f.world.move_entity(f.chest, f.recipient).unwrap();
        let ctx = InteractionCtx::new(&f.world, &registry, f.actor, &verdict);
        assert!(validate(&ctx, &action).is_err());
        assert!(policy().classified_offers(&ctx, f.rock).is_empty());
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

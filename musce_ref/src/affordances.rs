//! The reference game's canonical affordance vocabulary. Definitions here own
//! applicability, advertised effects, typed handlers, and post-commit narration;
//! callers only bind the typed inputs.

use musce::action::schema::Action;
use musce::action::state::StateRegistry;
use musce::action::{
    AffordanceRegistry, AffordanceRegistryBuilder, ApplyError, Ctx, Mutation, NarrationCtx,
    PerformCtx, PerformOutcome, Refusal, RegistryError, TypedHandlerOutcome, apply,
};
use musce::affordance;
use musce::wire::EventKind;
use musce::world::{Containment, EntityId, Locus, RelationError, World};

use crate::consume::Fed;
use crate::exits::{LeadsFrom, LeadsTo};
use crate::kinds::{Container, Creature, Edible, Exit, GiftRecipient, Player, Shiny};
use crate::narration::{Activity, Witnesses};
use crate::perception::Sight;
use crate::verbs::{
    Health, Locked, attacker_strength, describe_room, register_health_gauge, strike_health,
};

pub(crate) fn build(
    world: &World,
    _caps: &musce::action::CapRegistry,
) -> Result<AffordanceRegistry, RegistryError> {
    let mut state = StateRegistry::new();
    // Goal-only vocabulary belongs in the same app registry even when no
    // affordance guard or effect mentions it directly.
    state.register_component::<Shiny>()?;
    register_health_gauge(&mut state)?;
    crate::inventory::register(&mut state)?;
    let take = Take::register(&mut state)?;
    let take_from = TakeFrom::register(&mut state)?;
    let drop = Drop::register(&mut state)?;
    let put = Put::register(&mut state)?;
    let eat = Eat::register(&mut state)?;
    let give = Give::register(&mut state)?;
    let say = Say::register(&mut state)?;
    let go = Go::register(&mut state)?;
    let attack = Attack::register(&mut state)?;
    let mut builder = AffordanceRegistryBuilder::new(state);
    builder.register_typed(take)?;
    builder.register_typed(take_from)?;
    builder.register_typed(drop)?;
    builder.register_typed(put)?;
    builder.register_typed(eat)?;
    builder.register_typed(give)?;
    builder.register_typed(say)?;
    builder.register_typed(go)?;
    builder.register_typed(attack)?;
    builder.build(world)
}

/// Perform the action a command built, and turn ordinary
/// refusals into player feedback. Contract errors remain loud and receive only a
/// stable fallback line; callers cannot replace or suppress committed narration.
pub(crate) fn perform_command(ctx: &mut Ctx<'_>, action: &Action, fallback: &'static str) {
    match ctx.perform(action) {
        Ok(PerformOutcome::Committed(_)) => {}
        Ok(PerformOutcome::Refused(Refusal::Guard { reason, .. }))
        | Ok(PerformOutcome::Refused(Refusal::Resolution { reason })) => {
            ctx.emit_self(EventKind::Feedback, reason);
        }
        Ok(PerformOutcome::Refused(Refusal::Gate)) => {
            ctx.emit_self(EventKind::Feedback, "You aren't allowed to do that.");
        }
        Ok(PerformOutcome::Refused(Refusal::DeadInput { .. })) => {
            ctx.emit_self(EventKind::Feedback, "That is no longer here.");
        }
        Ok(PerformOutcome::Refused(Refusal::DeadActor(_))) => {
            ctx.emit_self(EventKind::Feedback, fallback);
        }
        Err(error) => {
            tracing::error!(error = %error, affordance = %action.affordance(), "canonical action failed");
            ctx.emit_self(EventKind::Feedback, fallback);
        }
    }
}

affordance! {
    pub(crate) take(item: Entity) {
        discover "take {item}";
        requires {
            all {
                not(item.has_component(Locus));
                not(item.has_component(Player));
                not(item.has_component(Creature));
            } => "You can't take that.";
            exists(room: Entity) {
                Actor.at_locus(room);
                item.relation_is(Containment, room);
            } => "You don't see that here.";
        }
        guarantees { item.set_relation(Containment, Actor); }
        gate Open;
        resolution Contested;
        observe ItemObservations via observe_item;
        execute execute_take;
        narrate narrate_take;
    }
}

affordance! {
    pub(crate) attack(target: Entity) {
        discover "attack {target}";
        requires {
            target.has_component(Health) => "You can't attack that.";
            distinct(Actor, target) => "You can't attack yourself.";
            same_locus(Actor, target) => "You don't see that here.";
            target.gauge_at_least("health", "critical") => "That is already down.";
        }
        guarantees { target.shift_gauge("health", Down); }
        gate Open;
        resolution Deterministic;
        observe AttackObservations via observe_attack;
        execute execute_attack;
        narrate narrate_attack;
    }
}

affordance! {
    pub(crate) drop(item: Entity, destination: Entity) {
        discover "drop {item}";
        requires {
            item.relation_is(Containment, Actor) => "You aren't carrying that.";
            Actor.at_locus(destination) => "There is nowhere to drop it.";
        }
        guarantees { item.set_relation(Containment, destination); }
        gate Open;
        resolution Deterministic;
        observe ItemObservations via observe_drop;
        execute execute_drop;
        narrate narrate_drop;
    }
}

affordance! {
    pub(crate) take_from(item: Entity, container: Entity) {
        discover "take {item} from {container}";
        requires {
            all {
                container.has_component(Container);
                container.has_no_component(Locus);
                container.has_no_component(Player);
                container.has_no_component(Creature);
            } => "You can't take things from that.";
            same_locus(Actor, container) => "You don't see that here.";
            item.relation_is(Containment, container) => "You don't see that inside.";
            all {
                item.has_no_component(Locus);
                item.has_no_component(Player);
                item.has_no_component(Creature);
            } => "You can't take that.";
        }
        guarantees { item.set_relation(Containment, Actor); }
        gate Open;
        resolution Contested;
        observe ContainerObservations via observe_take_from;
        execute execute_take_from;
        narrate narrate_take_from;
    }
}

affordance! {
    pub(crate) put(item: Entity, container: Entity) {
        discover "put {item} in {container}";
        requires {
            item.relation_is(Containment, Actor) => "You aren't carrying that.";
            all {
                container.has_component(Container);
                container.has_no_component(Locus);
                container.has_no_component(Player);
                container.has_no_component(Creature);
            } => "You can't put things in that.";
            distinct(item, container) => "You can't put that there.";
            same_locus(Actor, container) => "You don't see that here.";
        }
        guarantees { item.set_relation(Containment, container); }
        gate Open;
        resolution Contested;
        observe ContainerObservations via observe_put;
        execute execute_put;
        narrate narrate_put;
    }
}

affordance! {
    pub(crate) eat(food: Entity) {
        discover "eat {food}";
        requires {
            all {
                food.relation_is(Containment, Actor);
                food.has_component(Edible);
            } => "You have nothing edible to eat.";
        }
        guarantees {
            food.remove_component(Edible);
            Actor.set_component(Fed);
        }
        gate Open;
        resolution Deterministic;
        observe ItemObservations via observe_food;
        execute execute_eat;
        narrate narrate_eat;
    }
}

affordance! {
    pub(crate) give(item: Entity, recipient: Entity) {
        discover "give {item} to {recipient}";
        requires {
            item.relation_is(Containment, Actor) => "You aren't carrying that.";
            recipient.has_component(GiftRecipient) => "You can't give things to that.";
            distinct(Actor, recipient) => "You already have it.";
            exists(room: Entity) {
                Actor.at_locus(room);
                recipient.relation_is(Containment, room);
            } => "You don't see them here.";
        }
        guarantees { item.set_relation(Containment, recipient); }
        gate Open;
        resolution Contested;
        observe GiveObservations via observe_give;
        execute execute_give;
        narrate narrate_give;
    }
}

affordance! {
    pub(crate) say(text: Text) {
        requires {
            exists(room: Entity) {
                Actor.at_locus(room);
            } => "There is no one to hear you.";
        }
        guarantees {}
        gate Open;
        resolution Opaque;
        execute execute_say;
        narrate narrate_say;
    }
}

fn execute_say(_ctx: &mut PerformCtx<'_>, inputs: &SayInputs) -> TypedHandlerOutcome<SayResults> {
    if inputs.text.trim().is_empty() {
        return TypedHandlerOutcome::refused("Say what?");
    }
    TypedHandlerOutcome::committed(SayResults {})
}

fn narrate_say(ctx: &mut NarrationCtx<'_>, inputs: &SayInputs, _results: &SayResults, _: &()) {
    let words = std::sync::Arc::<str>::from(inputs.text.trim());
    ctx.emit_self(EventKind::Feedback, format!("You say, \"{words}\""));
    Witnesses::listeners(ctx.world, ctx.actor()).narrate(ctx, |_| Activity::Said(words.clone()));
}

affordance! {
    pub(crate) go(exit: Entity, destination: Entity) {
        discover "go {exit}";
        requires {
            exit.has_component(Exit) => "You can't go that way.";
            exit.relation_is(LeadsTo, destination) => "You can't go that way.";
            exists(origin: Entity) {
                Actor.at_locus(origin);
                exit.relation_is(LeadsFrom, origin);
            } => "You can't go that way.";
            not(exit.has_component(Locked)) => "It's locked.";
            destination.has_component(Locus) => "You can't go that way.";
        }
        guarantees {
            Actor.set_relation(Containment, destination);
            Actor.set_locus(destination);
        }
        gate Open;
        resolution Contested;
        observe GoObservations via observe_go;
        execute execute_go;
        narrate narrate_go;
    }
}

pub(crate) struct ItemObservations {
    item_for_actor: String,
    witnesses: Witnesses<String>,
}

pub(crate) struct AttackObservations {
    target_for_actor: String,
    actor_for_target: String,
    witnesses: Witnesses<String>,
    health_before: u16,
}

fn observe_attack(world: &World, actor: EntityId, inputs: &AttackInputs) -> AttackObservations {
    AttackObservations {
        target_for_actor: Sight::new(world, actor).display_name(inputs.target),
        actor_for_target: Sight::new(world, inputs.target).person(actor),
        witnesses: Witnesses::capture(world, actor, &[inputs.target], |sight| {
            sight.person(inputs.target)
        }),
        health_before: world
            .get::<Health>(inputs.target)
            .expect("the attack component guard is checked before observation")
            .current,
    }
}

fn execute_attack(
    ctx: &mut PerformCtx<'_>,
    inputs: &AttackInputs,
) -> TypedHandlerOutcome<AttackResults> {
    let strength = attacker_strength(ctx.world, ctx.actor());
    let Some(health) = ctx.world.get::<Health>(inputs.target).map(|health| *health) else {
        return TypedHandlerOutcome::failed("attack target has no Health");
    };
    let Some(struck) = strike_health(health, strength) else {
        return TypedHandlerOutcome::failed("attack target has no health gauge reading");
    };
    match ctx
        .world
        .modify::<Health>(inputs.target, |health| health.current = struck)
    {
        Ok(true) => TypedHandlerOutcome::committed(AttackResults {}),
        Ok(false) => TypedHandlerOutcome::failed("attack target lost Health before the strike"),
        Err(error) => TypedHandlerOutcome::failed(error.to_string()),
    }
}

fn narrate_attack(
    ctx: &mut NarrationCtx<'_>,
    inputs: &AttackInputs,
    _results: &AttackResults,
    observations: &AttackObservations,
) {
    let health_after = ctx
        .world
        .get::<Health>(inputs.target)
        .expect("death is a post-affordance reaction")
        .current;
    let damage = observations.health_before.saturating_sub(health_after);
    let fatal = health_after == 0;
    if fatal {
        ctx.emit_self(
            EventKind::Feedback,
            format!("You strike {} down!", observations.target_for_actor),
        );
    } else {
        ctx.emit_self(
            EventKind::Feedback,
            format!(
                "You hit {} for {damage} damage.",
                observations.target_for_actor
            ),
        );
    }
    crate::narration::narrate_to(
        ctx,
        inputs.target,
        observations.actor_for_target.clone(),
        if fatal {
            Activity::StruckDown
        } else {
            Activity::Struck(damage)
        },
    );
    observations.witnesses.narrate(ctx, |target| Activity::Hit {
        target: target.clone(),
        fatal,
    });
}

fn observe_item(world: &World, actor: EntityId, inputs: &TakeInputs) -> ItemObservations {
    item_observations(world, actor, inputs.item)
}

fn observe_drop(world: &World, actor: EntityId, inputs: &DropInputs) -> ItemObservations {
    item_observations(world, actor, inputs.item)
}

fn observe_food(world: &World, actor: EntityId, inputs: &EatInputs) -> ItemObservations {
    item_observations(world, actor, inputs.food)
}

fn item_observations(world: &World, actor: EntityId, item: EntityId) -> ItemObservations {
    ItemObservations {
        item_for_actor: Sight::new(world, actor).display_name(item),
        witnesses: Witnesses::capture(world, actor, &[], |sight| sight.display_name(item)),
    }
}

fn execute_move<R>(
    ctx: &mut PerformCtx<'_>,
    entity: EntityId,
    into: EntityId,
    results: R,
    refusal: &'static str,
) -> TypedHandlerOutcome<R> {
    match apply(ctx.world, Mutation::Move { entity, into }) {
        Ok(_) => TypedHandlerOutcome::committed(results),
        Err(ApplyError::Relation(RelationError::Cycle { .. })) => {
            TypedHandlerOutcome::refused(refusal)
        }
        Err(error) => TypedHandlerOutcome::failed(error.to_string()),
    }
}

fn execute_take(ctx: &mut PerformCtx<'_>, inputs: &TakeInputs) -> TypedHandlerOutcome<TakeResults> {
    execute_move(
        ctx,
        inputs.item,
        ctx.actor(),
        TakeResults {},
        "You can't take that.",
    )
}

fn execute_drop(ctx: &mut PerformCtx<'_>, inputs: &DropInputs) -> TypedHandlerOutcome<DropResults> {
    let action = Mutation::Move {
        entity: inputs.item,
        into: inputs.destination,
    };
    match apply(ctx.world, action) {
        Ok(_) => TypedHandlerOutcome::committed(DropResults {}),
        Err(error) => TypedHandlerOutcome::failed(error.to_string()),
    }
}

fn execute_put(ctx: &mut PerformCtx<'_>, inputs: &PutInputs) -> TypedHandlerOutcome<PutResults> {
    let sight = Sight::new(ctx.world, ctx.actor());
    if !sight.visible(inputs.item)
        || !sight.visible(inputs.container)
        || !crate::names::in_reach(ctx.world, ctx.actor(), inputs.container)
    {
        return TypedHandlerOutcome::refused("You can't reach that.");
    }
    execute_move(
        ctx,
        inputs.item,
        inputs.container,
        PutResults {},
        "You can't put that there.",
    )
}

fn execute_eat(ctx: &mut PerformCtx<'_>, inputs: &EatInputs) -> TypedHandlerOutcome<EatResults> {
    if let Err(error) = ctx.world.remove::<Edible>(inputs.food) {
        return TypedHandlerOutcome::failed(error.to_string());
    }
    match ctx.world.insert(ctx.actor(), Fed) {
        Ok(()) => TypedHandlerOutcome::committed(EatResults {}),
        Err(error) => TypedHandlerOutcome::failed(error.to_string()),
    }
}

fn narrate_item(
    ctx: &mut NarrationCtx<'_>,
    observations: &ItemObservations,
    first_verb: &str,
    observed: fn(String) -> Activity,
) {
    ctx.emit_self(
        EventKind::Feedback,
        format!("You {first_verb} {}.", observations.item_for_actor),
    );
    observations
        .witnesses
        .narrate(ctx, |item| observed(item.clone()));
}

fn narrate_take(
    ctx: &mut NarrationCtx<'_>,
    _inputs: &TakeInputs,
    _results: &TakeResults,
    observations: &ItemObservations,
) {
    narrate_item(ctx, observations, "take", Activity::Took);
}

fn narrate_drop(
    ctx: &mut NarrationCtx<'_>,
    _inputs: &DropInputs,
    _results: &DropResults,
    observations: &ItemObservations,
) {
    narrate_item(ctx, observations, "drop", Activity::Dropped);
}

fn narrate_eat(
    ctx: &mut NarrationCtx<'_>,
    _inputs: &EatInputs,
    _results: &EatResults,
    observations: &ItemObservations,
) {
    narrate_item(ctx, observations, "eat", Activity::Ate);
}

pub(crate) struct ContainerObservations {
    item_for_actor: String,
    container_for_actor: String,
    witnesses: Witnesses<(String, String)>,
}

fn observe_put(world: &World, actor: EntityId, inputs: &PutInputs) -> ContainerObservations {
    container_observations(world, actor, inputs.item, inputs.container)
}

fn observe_take_from(
    world: &World,
    actor: EntityId,
    inputs: &TakeFromInputs,
) -> ContainerObservations {
    container_observations(world, actor, inputs.item, inputs.container)
}

fn container_observations(
    world: &World,
    actor: EntityId,
    item: EntityId,
    container: EntityId,
) -> ContainerObservations {
    let sight = Sight::new(world, actor);
    ContainerObservations {
        item_for_actor: sight.display_name(item),
        container_for_actor: sight.display_name(container),
        witnesses: Witnesses::capture(world, actor, &[], |sight| {
            (sight.display_name(item), sight.display_name(container))
        }),
    }
}

pub(crate) fn is_storage_container(world: &World, container: EntityId) -> bool {
    world.has::<Container>(container)
        && !world.has::<Locus>(container)
        && !world.has::<Creature>(container)
        && !world.has::<Player>(container)
}

fn execute_take_from(
    ctx: &mut PerformCtx<'_>,
    inputs: &TakeFromInputs,
) -> TypedHandlerOutcome<TakeFromResults> {
    if !crate::names::in_reach(ctx.world, ctx.actor(), inputs.container) {
        return TypedHandlerOutcome::refused("You can't reach that.");
    }
    execute_move(
        ctx,
        inputs.item,
        ctx.actor(),
        TakeFromResults {},
        "You can't take that.",
    )
}

fn narrate_take_from(
    ctx: &mut NarrationCtx<'_>,
    _inputs: &TakeFromInputs,
    _results: &TakeFromResults,
    observations: &ContainerObservations,
) {
    ctx.emit_self(
        EventKind::Feedback,
        format!(
            "You take {} from {}.",
            observations.item_for_actor, observations.container_for_actor
        ),
    );
    observations
        .witnesses
        .narrate(ctx, |(item, container)| Activity::TookFrom {
            item: item.clone(),
            container: container.clone(),
        });
}

fn narrate_put(
    ctx: &mut NarrationCtx<'_>,
    _inputs: &PutInputs,
    _results: &PutResults,
    observations: &ContainerObservations,
) {
    ctx.emit_self(
        EventKind::Feedback,
        format!(
            "You put {} in {}.",
            observations.item_for_actor, observations.container_for_actor
        ),
    );
    observations
        .witnesses
        .narrate(ctx, |(item, container)| Activity::Put {
            item: item.clone(),
            container: container.clone(),
        });
}

pub(crate) struct GiveObservations {
    item_for_actor: String,
    recipient_for_actor: String,
    actor_for_recipient: String,
    item_for_recipient: String,
    witnesses: Witnesses<(String, String)>,
}

fn observe_give(world: &World, actor: EntityId, inputs: &GiveInputs) -> GiveObservations {
    let giver = Sight::new(world, actor);
    let recipient = Sight::new(world, inputs.recipient);
    GiveObservations {
        item_for_actor: giver.display_name(inputs.item),
        recipient_for_actor: giver.display_name(inputs.recipient),
        actor_for_recipient: recipient.person(actor),
        item_for_recipient: recipient.display_name(inputs.item),
        witnesses: Witnesses::capture(world, actor, &[inputs.recipient], |sight| {
            (
                sight.display_name(inputs.item),
                sight.person(inputs.recipient),
            )
        }),
    }
}

fn execute_give(ctx: &mut PerformCtx<'_>, inputs: &GiveInputs) -> TypedHandlerOutcome<GiveResults> {
    let sight = Sight::new(ctx.world, ctx.actor());
    if !sight.visible(inputs.item) || !sight.visible(inputs.recipient) {
        return TypedHandlerOutcome::refused("You can't reach that.");
    }
    execute_move(
        ctx,
        inputs.item,
        inputs.recipient,
        GiveResults {},
        "You can't give that away.",
    )
}

fn narrate_give(
    ctx: &mut NarrationCtx<'_>,
    inputs: &GiveInputs,
    _results: &GiveResults,
    observations: &GiveObservations,
) {
    ctx.emit_self(
        EventKind::Feedback,
        format!(
            "You give {} to {}.",
            observations.item_for_actor, observations.recipient_for_actor
        ),
    );
    crate::narration::narrate_to(
        ctx,
        inputs.recipient,
        observations.actor_for_recipient.clone(),
        Activity::Received(observations.item_for_recipient.clone()),
    );
    observations
        .witnesses
        .narrate(ctx, |(item, recipient)| Activity::Gave {
            item: item.clone(),
            recipient: recipient.clone(),
        });
}

pub(crate) struct GoObservations {
    direction_for_actor: String,
    departure: Witnesses<Option<String>>,
}

fn observe_go(world: &World, actor: EntityId, inputs: &GoInputs) -> GoObservations {
    let direction = |sight: &Sight<'_>| sight.appearance(inputs.exit)?.name;
    GoObservations {
        direction_for_actor: direction(&Sight::new(world, actor)).unwrap_or_else(|| "away".into()),
        departure: Witnesses::capture(world, actor, &[], direction),
    }
}

fn execute_go(ctx: &mut PerformCtx<'_>, inputs: &GoInputs) -> TypedHandlerOutcome<GoResults> {
    execute_move(
        ctx,
        ctx.actor(),
        inputs.destination,
        GoResults {},
        "Something blocks the way.",
    )
}

fn narrate_go(
    ctx: &mut NarrationCtx<'_>,
    _inputs: &GoInputs,
    _results: &GoResults,
    observations: &GoObservations,
) {
    observations
        .departure
        .narrate(ctx, |direction| Activity::Left(direction.clone()));
    let arrival = Witnesses::capture(ctx.world, ctx.actor(), &[], |_| ());
    arrival.narrate(ctx, |_| Activity::Arrived);
    ctx.emit_self(
        EventKind::Feedback,
        format!("You go {}.", observations.direction_for_actor),
    );
    if let Some(room) = describe_room(ctx.world, ctx.actor()) {
        ctx.present_self(EventKind::Narration, room);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::consume::Fed;
    use crate::exits::{LeadsFrom, LeadsTo};
    use crate::kinds::{Container, Edible, Exit, GiftRecipient, Item, Player};
    use musce::action::{EffectContractError, EffectOracle, SystemCtx, Verdict};
    use musce::world::EntityBuilder;
    use musce::world::{Description, Locus, Name};
    use std::time::SystemTime;

    struct Fixture {
        world: World,
        actor: EntityId,
        item: EntityId,
        origin: EntityId,
        destination: EntityId,
        elsewhere: EntityId,
        exit: EntityId,
    }

    fn spawn(world: &mut World, build: impl FnOnce(&mut EntityBuilder)) -> EntityId {
        let mut entity = EntityBuilder::new();
        build(&mut entity);
        world.spawn(entity).unwrap()
    }

    fn fixture() -> Fixture {
        let mut world = World::new();
        crate::systems::register(&mut world);
        let origin = spawn(&mut world, |entity| {
            entity.add(Locus);
            entity.add(Description("origin".into()));
        });
        let destination = spawn(&mut world, |entity| {
            entity.add(Locus);
            entity.add(Description("destination".into()));
        });
        let elsewhere = spawn(&mut world, |entity| {
            entity.add(Locus);
            entity.add(Description("elsewhere".into()));
        });
        let actor = spawn(&mut world, |entity| {
            entity.add(Player);
            entity.add(Name("an actor".into()));
        });
        world.move_entity(actor, origin).unwrap();
        let item = spawn(&mut world, |entity| {
            entity.add(Item);
            entity.add(Name("an item".into()));
        });
        world.move_entity(item, origin).unwrap();
        let exit = spawn(&mut world, |entity| {
            entity.add(Exit);
            entity.add(Name("north".into()));
        });
        world.relate::<LeadsFrom>(exit, origin).unwrap();
        world.relate::<LeadsTo>(exit, destination).unwrap();
        Fixture {
            world,
            actor,
            item,
            origin,
            destination,
            elsewhere,
            exit,
        }
    }

    fn perform(world: &mut World, action: &Action) -> PerformOutcome {
        let registry = build(world, &musce::action::CapRegistry::new()).unwrap();
        let oracle = EffectOracle::capture(&registry, world, action).unwrap();
        let mut out = musce::action::EventBatch::default();
        let result = {
            let mut ctx =
                SystemCtx::new(world, &registry, 1, SystemTime::UNIX_EPOCH, &[], &mut out);
            ctx.perform(&Verdict::guest(), action).unwrap()
        };
        if let PerformOutcome::Committed(outcome) = &result {
            oracle.verify(&registry, world, outcome).unwrap();
        }
        result
    }

    #[test]
    fn health_and_load_survive_renaming_and_frontier_compaction() {
        use crate::inventory::Mass;
        use musce::action::Meter;
        use musce::action::schema::GaugeRegionId;
        use musce::action::state::{Node, StateReads};

        let readings = |with_gap: bool, reverse_items: bool| {
            let mut f = fixture();
            let world = &mut f.world;
            if with_gap {
                let temporary = spawn(world, |_| {});
                world.despawn(temporary);
            }
            let chest = spawn(world, |b| {
                b.add(Container);
                b.add(Health {
                    current: 5,
                    max: 10,
                });
            });
            world.move_entity(chest, f.origin).unwrap();
            let mut items = std::array::from_fn(|_| {
                spawn(world, |b| {
                    b.add(Item);
                })
            });
            if reverse_items {
                items.reverse();
            }
            let [book, coin] = items;
            world.insert(book, Mass(3)).unwrap();
            world.move_entity(book, chest).unwrap();
            world.move_entity(coin, chest).unwrap();

            let registry = build(world, &musce::action::CapRegistry::new()).unwrap();
            let state = registry.state();
            let mut meter = Meter::new(1000);
            let root = Node::observed(world, state, &mut meter).unwrap();
            let take = take_from_action(f.actor, book, chest);
            let schema = registry.schema(take.affordance()).unwrap();
            let steps = state.successors(&root, schema, &take, &mut meter).unwrap();
            let [step] = steps.as_slice() else {
                panic!("expected one take successor")
            };
            let read = |node: &dyn StateReads| {
                [
                    node.gauge(state, &"health".into(), chest).unwrap(),
                    node.gauge(state, &"load".into(), chest).unwrap(),
                    node.gauge(state, &"load".into(), f.actor).unwrap(),
                ]
            };
            assert_eq!(read(world), read(&root));
            (root.frontier(), [read(&root), read(&step.node)])
        };
        let (frontier, compact) = readings(false, false);
        // The gap alone flips both item IDs' parity. Reversal preserves it.
        for reverse_items in [false, true] {
            let (advanced, shifted) = readings(true, reverse_items);
            assert_eq!(advanced, frontier + 1);
            assert_eq!(shifted, compact);
        }
        assert_eq!(
            compact,
            [["hurt", "heavy", "empty"], ["hurt", "light", "heavy"]]
                .map(|row| row.map(|name| Some(GaugeRegionId::new(name).unwrap())))
        );
    }

    #[test]
    fn every_reference_affordance_keeps_its_effect_contract() {
        let mut fixture = self::fixture();
        assert!(matches!(
            perform(
                &mut fixture.world,
                &say_action(fixture.actor, "Hello".into())
            ),
            PerformOutcome::Committed(_)
        ));
        assert!(matches!(
            perform(
                &mut fixture.world,
                &take_action(fixture.actor, fixture.item)
            ),
            PerformOutcome::Committed(_)
        ));

        let mut fixture = self::fixture();
        fixture
            .world
            .move_entity(fixture.item, fixture.actor)
            .unwrap();
        assert!(matches!(
            perform(
                &mut fixture.world,
                &drop_action(fixture.actor, fixture.item, fixture.origin)
            ),
            PerformOutcome::Committed(_)
        ));

        let mut fixture = self::fixture();
        fixture
            .world
            .move_entity(fixture.item, fixture.actor)
            .unwrap();
        let container = spawn(&mut fixture.world, |entity| {
            entity.add(Container);
            entity.add(Name("a box".into()));
        });
        fixture
            .world
            .move_entity(container, fixture.origin)
            .unwrap();
        assert!(matches!(
            perform(
                &mut fixture.world,
                &put_action(fixture.actor, fixture.item, container)
            ),
            PerformOutcome::Committed(_)
        ));

        assert!(matches!(
            perform(
                &mut fixture.world,
                &take_from_action(fixture.actor, fixture.item, container)
            ),
            PerformOutcome::Committed(_)
        ));

        let mut fixture = self::fixture();
        fixture.world.insert(fixture.item, Edible).unwrap();
        fixture
            .world
            .move_entity(fixture.item, fixture.actor)
            .unwrap();
        assert!(matches!(
            perform(&mut fixture.world, &eat_action(fixture.actor, fixture.item)),
            PerformOutcome::Committed(_)
        ));
        assert!(fixture.world.has::<Fed>(fixture.actor));

        let mut fixture = self::fixture();
        fixture
            .world
            .move_entity(fixture.item, fixture.actor)
            .unwrap();
        let recipient = spawn(&mut fixture.world, |entity| {
            entity.add(GiftRecipient);
            entity.add(Name("a recipient".into()));
        });
        fixture
            .world
            .move_entity(recipient, fixture.origin)
            .unwrap();
        assert!(matches!(
            perform(
                &mut fixture.world,
                &give_action(fixture.actor, fixture.item, recipient)
            ),
            PerformOutcome::Committed(_)
        ));

        let mut fixture = self::fixture();
        fixture
            .world
            .move_entity(fixture.item, fixture.actor)
            .unwrap();
        assert!(matches!(
            perform(
                &mut fixture.world,
                &go_action(fixture.actor, fixture.exit, fixture.destination)
            ),
            PerformOutcome::Committed(_)
        ));
        assert_eq!(
            fixture.world.enclosing_locus(fixture.item),
            Some(fixture.destination)
        );

        let mut fixture = self::fixture();
        let target = spawn(&mut fixture.world, |entity| {
            entity.add(Health { current: 8, max: 8 });
            entity.add(Name("a target".into()));
        });
        fixture.world.move_entity(target, fixture.origin).unwrap();
        assert!(matches!(
            perform(&mut fixture.world, &attack_action(fixture.actor, target)),
            PerformOutcome::Committed(_)
        ));
    }

    #[test]
    fn gauge_oracle_rejects_a_handler_that_does_not_change_region() {
        let mut fixture = fixture();
        let target = spawn(&mut fixture.world, |entity| {
            entity.add(Health { current: 8, max: 8 });
            entity.add(Name("a target".into()));
        });
        fixture.world.move_entity(target, fixture.origin).unwrap();
        let registry = build(&fixture.world, &musce::action::CapRegistry::new()).unwrap();
        let action = attack_action(fixture.actor, target);
        let oracle = EffectOracle::capture(&registry, &fixture.world, &action).unwrap();

        assert!(matches!(
            oracle.verify(
                &registry,
                &fixture.world,
                &musce::action::schema::ActionResults::empty()
            ),
            Err(EffectContractError::GaugeDirectionNotSatisfied { .. })
        ));
    }

    #[test]
    fn direct_take_cannot_bypass_the_perception_boundary() {
        let mut fixture = fixture();
        fixture
            .world
            .move_entity(fixture.item, fixture.elsewhere)
            .unwrap();
        let action = take_action(fixture.actor, fixture.item);

        assert!(matches!(
            perform(&mut fixture.world, &action),
            PerformOutcome::Refused(Refusal::Guard { index: 1, .. })
        ));
        assert_eq!(
            fixture.world.container_of(fixture.item),
            Some(fixture.elsewhere)
        );
    }

    #[test]
    fn take_from_rechecks_the_item_and_the_containers_reach() {
        let mut f = fixture();
        let other = crate::witness(&mut f.world, f.origin);
        let chest = spawn(&mut f.world, |b| {
            b.add(Container);
        });
        f.world.move_entity(chest, f.origin).unwrap();
        let action = take_from_action(f.actor, f.item, chest);
        assert!(matches!(
            perform(&mut f.world, &action),
            PerformOutcome::Refused(_)
        ));
        f.world.move_entity(f.item, chest).unwrap();
        f.world.move_entity(chest, other).unwrap();
        assert!(matches!(
            perform(&mut f.world, &action),
            PerformOutcome::Refused(_)
        ));
        assert_eq!(f.world.container_of(f.item), Some(chest));
    }

    #[test]
    fn floor_take_cannot_reach_into_another_inventory() {
        let mut f = fixture();
        let other = crate::witness(&mut f.world, f.origin);
        f.world.move_entity(f.item, other).unwrap();
        assert!(matches!(
            perform(&mut f.world, &take_action(f.actor, f.item)),
            PerformOutcome::Refused(_)
        ));
        assert_eq!(f.world.container_of(f.item), Some(other));
    }

    #[test]
    fn direct_drop_cannot_forge_its_destination() {
        let mut fixture = fixture();
        fixture
            .world
            .move_entity(fixture.item, fixture.actor)
            .unwrap();
        let action = drop_action(fixture.actor, fixture.item, fixture.destination);

        assert!(matches!(
            perform(&mut fixture.world, &action),
            PerformOutcome::Refused(Refusal::Guard { index: 1, .. })
        ));
        assert_eq!(
            fixture.world.container_of(fixture.item),
            Some(fixture.actor)
        );
    }

    #[test]
    fn direct_go_cannot_forge_destination_or_origin() {
        let mut fixture = fixture();
        let wrong_destination = go_action(fixture.actor, fixture.exit, fixture.elsewhere);
        assert!(matches!(
            perform(&mut fixture.world, &wrong_destination),
            PerformOutcome::Refused(Refusal::Guard { index: 1, .. })
        ));
        assert_eq!(
            fixture.world.enclosing_locus(fixture.actor),
            Some(fixture.origin)
        );

        fixture
            .world
            .move_entity(fixture.actor, fixture.destination)
            .unwrap();
        let wrong_origin = go_action(fixture.actor, fixture.exit, fixture.destination);
        assert!(matches!(
            perform(&mut fixture.world, &wrong_origin),
            PerformOutcome::Refused(Refusal::Guard { index: 2, .. })
        ));
        assert_eq!(
            fixture.world.enclosing_locus(fixture.actor),
            Some(fixture.destination)
        );
    }
}

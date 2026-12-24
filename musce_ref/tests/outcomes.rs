use musce::action::schema::{Action, ActionResults, GaugeRegionId, OutcomeId, ParameterId};
use musce::action::state::{GaugeKind, StateRegistry};
use musce::action::{
    AffordanceDefinition, AffordanceRegistry, AffordanceRegistryBuilder, EffectOracle, EventBatch,
    PerformCtx, PerformOutcome, SystemCtx, TypedHandlerOutcome, Verdict,
};
use musce::affordance;
use musce::world::{Description, EntityBuilder, World};
use std::time::SystemTime;

musce::world::marker!(Sword, "sword");
musce::world::marker!(Damaged, "damaged");

affordance! {
    craft(material: Entity) {
        guarantees -> (receipt: Text) { material.destroy(); }
        intent -> (product: Entity) {
            product.create();
            product.set_component(Sword);
        }
        outcomes {
            success = intent;
            inferior = intent { product.set_component(Damaged); }
            failure -> (scrap: Entity) { scrap.create(); }
            spoiled {}
        }
        gate Open;
        resolution Deterministic;
        execute craft;
    }
}

fn craft(ctx: &mut PerformCtx<'_>, inputs: &CraftInputs) -> TypedHandlerOutcome<CraftResults> {
    ctx.world.despawn(inputs.material);
    let mut builder = EntityBuilder::new();
    builder.add(Sword);
    builder.add(Damaged);
    let product = ctx.world.spawn(builder).unwrap();
    TypedHandlerOutcome::committed(CraftResults::Inferior {
        product,
        receipt: "made".into(),
    })
}

fn perform(registry: &AffordanceRegistry, world: &mut World, action: &Action) -> ActionResults {
    let mut events = EventBatch::default();
    let mut ctx = SystemCtx::new(world, registry, 1, SystemTime::UNIX_EPOCH, &[], &mut events);
    let PerformOutcome::Committed(results) = ctx.perform(&Verdict::guest(), action).unwrap() else {
        panic!("expected commit")
    };
    results
}

#[test]
fn craft_shares_product_and_checks_only_the_resolved_promises() {
    let mut world = World::new();
    world.register_component::<Sword>();
    world.register_component::<Damaged>();
    let actor = world.spawn(EntityBuilder::new()).unwrap();
    let material = world.spawn(EntityBuilder::new()).unwrap();
    let mut state = StateRegistry::new();
    let def = Craft::register(&mut state).unwrap();
    let schema = def.schema();
    let contract = schema.contract();
    assert_eq!(contract.prediction().effects().count(), 3);
    assert_eq!(contract.outcomes[0].1, contract.intent);
    let mut builder = AffordanceRegistryBuilder::new(state);
    builder.register_typed(def).unwrap();
    let registry = builder.build(&world).unwrap();
    let action = craft_action(actor, material);
    let oracle = EffectOracle::capture(&registry, &world, &action).unwrap();
    let actual = perform(&registry, &mut world, &action);
    assert_eq!(actual.outcome().unwrap().as_str(), "inferior");
    let product = actual.bindings()[&ParameterId::new("product").unwrap()]
        .as_entity()
        .unwrap();
    oracle.verify(&registry, &world, &actual).unwrap();
    world.remove::<Damaged>(product).unwrap();
    assert!(oracle.verify(&registry, &world, &actual).is_err());
    let def = Craft::register(&mut StateRegistry::new()).unwrap();
    let receipt = String::from("made");
    for result in [
        CraftResults::Success {
            product,
            receipt: receipt.clone(),
        },
        CraftResults::Failure {
            scrap: product,
            receipt: receipt.clone(),
        },
        CraftResults::Spoiled {
            receipt: receipt.clone(),
        },
        CraftResults::Other {
            outcome: Some(OutcomeId::new("unknown").unwrap()),
            receipt: receipt.clone(),
        },
        CraftResults::Other {
            outcome: None,
            receipt,
        },
    ] {
        oracle
            .verify(&registry, &world, &def.encode_results(&result).unwrap())
            .unwrap();
    }
    let wrong = actual.with_outcome(Some(OutcomeId::new("failure").unwrap()));
    assert!(oracle.verify(&registry, &world, &wrong).is_err());
}

affordance! {
    heal(target: Entity) {
        guarantees { Actor.shift_gauge("mana", Down); }
        intent { target.shift_gauge("health", Up); }
        exhaustive outcomes {
            healed = intent;
            backlash { target.shift_gauge("health", Down); }
            fizzled {}
        }
        gate Open;
        resolution Deterministic;
        execute heal;
    }
}

fn heal(ctx: &mut PerformCtx<'_>, inputs: &HealInputs) -> TypedHandlerOutcome<HealResults> {
    ctx.world
        .insert(ctx.actor(), Description("low".into()))
        .unwrap();
    let result = if ctx.world.has::<Description>(inputs.target) {
        ctx.world
            .insert(inputs.target, Description("low".into()))
            .unwrap();
        HealResults::Backlash
    } else {
        HealResults::Fizzled
    };
    TypedHandlerOutcome::committed(result)
}

#[test]
fn a_heal_can_backfire_or_fizzle_but_must_spend_mana() {
    let mut world = World::new();
    let mut state = StateRegistry::new();
    for gauge in ["mana", "health"] {
        state
            .register_gauge(
                gauge.into(),
                GaugeKind::Measure,
                ["low", "high"].map(|s| GaugeRegionId::new(s).unwrap()),
                |w, e| {
                    Ok(w.get::<Description>(e)
                        .map(|d| GaugeRegionId::new(d.0.clone()).unwrap()))
                },
            )
            .unwrap();
    }
    let def = Heal::register(&mut state).unwrap();
    let mut builder = AffordanceRegistryBuilder::new(state);
    builder.register_typed(def).unwrap();
    let registry = builder.build(&world).unwrap();
    let def = Heal::register(&mut StateRegistry::new()).unwrap();
    for readable in [true, false] {
        let actor = world.spawn(EntityBuilder::new()).unwrap();
        let target = world.spawn(EntityBuilder::new()).unwrap();
        world.insert(actor, Description("high".into())).unwrap();
        if readable {
            world.insert(target, Description("high".into())).unwrap();
        }
        let action = heal_action(actor, target);
        let oracle = EffectOracle::capture(&registry, &world, &action).unwrap();
        let actual = perform(&registry, &mut world, &action);
        oracle.verify(&registry, &world, &actual).unwrap();
        assert!(
            oracle
                .verify(
                    &registry,
                    &world,
                    &def.encode_results(&HealResults::Healed).unwrap()
                )
                .is_err()
        );
        for name in [None, Some(OutcomeId::new("unknown").unwrap())] {
            assert!(
                oracle
                    .verify(
                        &registry,
                        &world,
                        &ActionResults::empty().with_outcome(name)
                    )
                    .is_err()
            );
        }
        world.insert(actor, Description("high".into())).unwrap();
        assert!(oracle.verify(&registry, &world, &actual).is_err());
    }
}

mod open_outcome {
    use super::*;

    affordance! {
        option() {
            outcomes { listed { Actor.set_component(Damaged); } }
            gate Open;
            resolution Deterministic;
            execute choose;
            narrate narrate;
        }
    }

    fn choose(_: &mut PerformCtx<'_>, _: &OptionInputs) -> TypedHandlerOutcome<OptionResults> {
        TypedHandlerOutcome::committed(OptionResults::Other {
            outcome: Some(OutcomeId::new("listed").unwrap()),
        })
    }

    fn narrate(
        _: &mut musce::action::NarrationCtx<'_>,
        _: &OptionInputs,
        _: &OptionResults,
        _: &(),
    ) {
        panic!("invalid results reached narration")
    }

    #[test]
    fn other_cannot_report_a_listed_outcome_with_the_same_roles() {
        let mut world = World::new();
        world.register_component::<Damaged>();
        let actor = world.spawn(EntityBuilder::new()).unwrap();
        let mut state = StateRegistry::new();
        let def = Option::register(&mut state).unwrap();
        let mut builder = AffordanceRegistryBuilder::new(state);
        builder.register_typed(def).unwrap();
        let registry = builder.build(&world).unwrap();
        let mut events = EventBatch::default();
        let mut ctx = SystemCtx::new(
            &mut world,
            &registry,
            1,
            SystemTime::UNIX_EPOCH,
            &[],
            &mut events,
        );
        assert!(matches!(
            ctx.perform(&Verdict::guest(), &option_action(actor)),
            Err(musce::action::PerformError::Adapter { .. })
        ));
    }
}

affordance! {
    search(chest: Entity) {
        guarantees -> (found: Entity) {}
        predict_when found.relation_is(musce::world::Containment, chest);
        gate Open;
        resolution Deterministic;
        execute search;
    }
}

fn search(_: &mut PerformCtx<'_>, input: &SearchInputs) -> TypedHandlerOutcome<SearchResults> {
    TypedHandlerOutcome::committed(SearchResults { found: input.chest })
}

#[test]
fn a_prediction_filter_is_neither_a_guard_nor_a_promise() {
    let mut world = World::new();
    let actor = world.spawn(EntityBuilder::new()).unwrap();
    let chest = world.spawn(EntityBuilder::new()).unwrap();
    let mut state = StateRegistry::new();
    let definition = Search::register(&mut state).unwrap();
    assert!(definition.schema().result_constraint().is_some());
    let mut builder = AffordanceRegistryBuilder::new(state);
    builder.register_typed(definition).unwrap();
    let registry = builder.build(&world).unwrap();
    let action = search_action(actor, chest);
    let before = EffectOracle::capture(&registry, &world, &action).unwrap();
    let result = perform(&registry, &mut world, &action);
    assert_eq!(
        result.bindings()[&ParameterId::new("found").unwrap()].as_entity(),
        Some(chest)
    );
    before.verify(&registry, &world, &result).unwrap();
}

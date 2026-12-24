use super::*;
use musce_action::InputCandidates;
use musce_action::schema::{
    Parameter, ParameterBinding as Binding, ParameterId, ParameterMode, Value, ValueSort,
};
use musce_proto::{AffordanceValue, ParameterBinding};

fn probe_app() -> App {
    let mut app = test_app();
    app.affordances = |world, _| {
        let mut builder = AffordanceRegistryBuilder::new(StateRegistry::new());
        let parameter = |name: &str, sort, mode, slot| {
            Parameter::new(ParameterId::new(name).unwrap(), name, sort, mode, slot).unwrap()
        };
        builder.register(
            AffordanceSchema::new(
                AffordanceId::new("inspect").unwrap(),
                "Inspect",
                vec![
                    parameter("target", ValueSort::Entity, ParameterMode::Input, 0),
                    parameter("reply", ValueSort::Text, ParameterMode::Result, 0),
                    parameter("secret", ValueSort::Text, ParameterMode::Result, 1),
                    parameter("other", ValueSort::Entity, ParameterMode::Result, 2),
                ],
                Vec::new(),
                Vec::new(),
                Gate::Open,
                Resolution::Deterministic,
            ),
            |ctx, _| {
                let other = *ctx.world.resource::<EntityId>().unwrap();
                if ctx.world.has::<Avatar>(other) {
                    ctx.world.remove::<Avatar>(other).unwrap();
                }
                HandlerOutcome::committed(ActionResults::new(vec![
                    Value::text("seen"),
                    Value::text("private"),
                    Value::Entity(other),
                ]))
            },
        )?;
        builder.build(world)
    };
    app.interactions.public_result = |_, _, field| matches!(field.as_str(), "reply" | "other");
    app.interactions.offers = |ctx, clicked| {
        let hidden = *ctx.world.resource::<EntityId>().unwrap();
        let inspect = AffordanceId::new("inspect").unwrap();
        let target = ParameterId::new("target").unwrap();
        vec![
            OfferProposal::new(
                PartialAction::new(inspect.clone(), vec![]),
                vec![InputCandidates::new(
                    target.clone(),
                    vec![Value::Entity(clicked), Value::Entity(hidden)],
                )],
            ),
            OfferProposal::new(
                PartialAction::new(inspect, vec![Binding::new(target, Value::Entity(hidden))]),
                vec![],
            ),
        ]
    };
    app.interactions.validate = |ctx, action| {
        if action.inputs() == [Value::Entity(ctx.actor())] {
            Ok(())
        } else {
            Err("You don't see that here.".into())
        }
    };
    app
}

fn session() -> (Dispatch, World, ConnectionId, EntityId) {
    let app = probe_app();
    let mut world = test_world();
    (app.seed)(&mut world);
    let hidden = world.spawn(EntityBuilder::new()).unwrap();
    world.insert_resource(hidden);
    let mut d = Dispatch::new(app, &world).unwrap();
    let id = ConnectionId(1);
    connect(&mut d, &mut world, id);
    line(&mut d, &mut world, id, "@play");
    (d, world, id, hidden)
}

fn inspect(target: EntityId) -> Perform {
    Perform {
        affordance: "inspect".into(),
        inputs: vec![ParameterBinding {
            parameter: "target".into(),
            value: AffordanceValue::Entity {
                id: WireId(target.0),
            },
        }],
    }
}

#[test]
fn a_guessed_id_yields_the_same_empty_offers_before_and_after_despawn() {
    let (mut d, mut world, id, hidden) = session();
    let clicked = WireId(hidden.0);
    for missing in [false, true] {
        if missing {
            world.despawn(hidden);
        }
        let out = lookup(&mut d, &mut world, id, Lookup::Offers { clicked });
        assert!(
            matches!(out.as_slice(),
            [Outgoing {to, output: Output::Server(ServerMsg::Offers { clicked: echo, offers })}]
                if *to == id && *echo == clicked && offers.is_empty()),
            "{out:?}"
        );
    }
}

#[test]
fn direct_perform_cannot_distinguish_a_hidden_target_from_a_missing_one() {
    let (mut d, mut world, id, hidden) = session();
    let mut replies = Vec::new();
    for missing in [false, true] {
        if missing {
            world.despawn(hidden);
        }
        let out = perform(&mut d, &mut world, id, inspect(hidden));
        let [
            Outgoing {
                to,
                output:
                    Output::Server(ServerMsg::Event {
                        kind: EventKind::Feedback,
                        text,
                        node: None,
                    }),
            },
        ] = out.as_slice()
        else {
            panic!("{out:?}")
        };
        assert_eq!(*to, id);
        replies.push(text.clone());
        assert!(d.acted.is_empty());
    }
    assert_eq!(replies[0], replies[1]);
}

#[test]
fn performed_only_returns_public_results_and_visible_references() {
    let (mut d, mut world, id, other) = session();
    let actor = d.floor.character_of(id).unwrap();
    d.app.interactions.can_reference = |ctx, entity| ctx.world.has::<Avatar>(entity);
    world.insert(other, Avatar).unwrap();
    let out = perform(&mut d, &mut world, id, inspect(actor));
    assert!(!world.has::<Avatar>(other));
    let [
        Outgoing {
            output: Output::Server(ServerMsg::Performed(performed)),
            ..
        },
    ] = out.as_slice()
    else {
        panic!("{out:?}")
    };
    assert_eq!(
        performed.results,
        [ParameterBinding {
            parameter: "reply".into(),
            value: AffordanceValue::Text {
                text: "seen".into()
            }
        }]
    );
}

#[test]
fn offers_exclude_private_parameters_candidates_and_bound_references() {
    let (mut d, mut world, id, hidden) = session();
    let clicked = WireId(d.floor.character_of(id).unwrap().0);
    let check = |out: Vec<Outgoing>| {
        let [
            Outgoing {
                output: Output::Server(ServerMsg::Offers { offers, .. }),
                ..
            },
        ] = out.as_slice()
        else {
            panic!("{out:?}")
        };
        let [offer] = offers.as_slice() else {
            panic!("{offers:?}")
        };
        assert!(offer.bindings.is_empty());
        assert_eq!(
            offer
                .parameters
                .iter()
                .map(|p| p.id.as_str())
                .collect::<Vec<_>>(),
            ["target", "reply", "other"]
        );
        assert_eq!(
            offer.candidates[0].values,
            [AffordanceValue::Entity { id: clicked }]
        );
    };
    check(lookup(&mut d, &mut world, id, Lookup::Offers { clicked }));
    world.despawn(hidden);
    check(lookup(&mut d, &mut world, id, Lookup::Offers { clicked }));
}

#[test]
fn queued_perform_rechecks_visibility_when_it_runs() {
    let (mut d, mut world, id, hidden) = session();
    let actor = d.floor.character_of(id).unwrap();
    d.app.interactions.can_reference = |ctx, entity| ctx.world.has::<Avatar>(entity);
    d.app.interactions.validate = |_, _| Ok(());
    world.insert(hidden, Avatar).unwrap();
    let clicked = WireId(hidden.0);
    let out = lookup(&mut d, &mut world, id, Lookup::Offers { clicked });
    assert!(
        matches!(&out[0].output,Output::Server(ServerMsg::Offers {offers, ..}) if !offers.is_empty())
    );
    d.acted.insert(actor);
    assert!(perform(&mut d, &mut world, id, inspect(hidden)).is_empty());
    world.remove::<Avatar>(hidden).unwrap();
    let mut out = Vec::new();
    d.start_tick(&mut world, &mut |reply| out.push(reply));
    assert_eq!(conn_texts(&out), ["You can't do that."]);
    assert!(d.acted.is_empty());
}

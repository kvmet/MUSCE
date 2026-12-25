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
            Parameter::new(
                ParameterId::new(name).unwrap(),
                name,
                sort,
                (mode == ParameterMode::Input).then_some(slot),
            )
            .unwrap()
        };
        builder.register(
            AffordanceSchema::guaranteed(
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
                HandlerOutcome::committed(ActionResults::new(
                    [
                        (ParameterId::new("other").unwrap(), Value::Entity(other)),
                        (ParameterId::new("secret").unwrap(), Value::text("private")),
                        (ParameterId::new("reply").unwrap(), Value::text("seen")),
                    ]
                    .into(),
                ))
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
    (app.seed)(&mut world, None).unwrap();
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
fn quell_changes_offers_while_the_app_projects_only_shared_snapshot_fields() {
    use musce_proto::{Entity, SnapshotData};

    let mut app = test_app();
    app.interactions.can_reference = |ctx, entity| {
        ctx.verdict().is_su() || ctx.actor() == entity || ctx.world.has::<Locus>(entity)
    };
    app.snapshot = |world, actor| {
        let root = WireId(world.enclosing_locus(actor).unwrap().0);
        let actor = WireId(actor.0);
        SnapshotData {
            root,
            actor,
            entities: vec![
                Entity {
                    id: root,
                    name: "Chamber".into(),
                    kinds: vec!["room".into()],
                    contents: vec![actor],
                    details: vec![],
                },
                Entity {
                    id: actor,
                    name: "Tester".into(),
                    kinds: vec!["player".into()],
                    contents: vec![],
                    details: vec![("description".into(), "a tester".into())],
                },
            ],
        }
    };
    let mut world = test_world();
    (app.seed)(&mut world, None).unwrap();
    let mut d = Dispatch::new(app, &world).unwrap();
    let id = ConnectionId(1);
    connect(&mut d, &mut world, id);
    bind_su(&mut d, id);
    line(&mut d, &mut world, id, "@play");
    let actor = d.floor.character_of(id).unwrap();
    let room = world.enclosing_locus(actor).unwrap();
    let private = world.spawn(EntityBuilder::new()).unwrap();
    world.move_entity(private, actor).unwrap();
    let clicked = WireId(private.0);

    for quelled in [false, true] {
        if quelled {
            line(&mut d, &mut world, id, "@quell");
        }
        let out = lookup(&mut d, &mut world, id, Lookup::Snapshot);
        let Output::Server(ServerMsg::Snapshot(snapshot)) = &out[0].output else {
            panic!("{out:?}")
        };
        assert_eq!(snapshot.root, WireId(room.0));
        assert_eq!(snapshot.actor, WireId(actor.0));
        let [root, player] = snapshot.entities.as_slice() else {
            panic!("{snapshot:?}")
        };
        assert_eq!(root.id, snapshot.root);
        assert_eq!(root.name, "Chamber");
        assert_eq!(root.kinds, ["room"]);
        assert_eq!(root.contents, [snapshot.actor]);
        assert!(root.details.is_empty());
        assert_eq!(player.id, snapshot.actor);
        assert_eq!(player.name, "Tester");
        assert_eq!(player.kinds, ["player"]);
        assert!(player.contents.is_empty());
        assert_eq!(player.details, [("description".into(), "a tester".into())]);

        let out = lookup(&mut d, &mut world, id, Lookup::Offers { clicked });
        let Output::Server(ServerMsg::Offers { offers, .. }) = &out[0].output else {
            panic!("{out:?}")
        };
        assert_eq!(offers.is_empty(), quelled);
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
fn destroying_the_actor_acknowledges_the_commit_without_disclosing_results() {
    use musce_action::schema::{Effect, Term};

    let mut app = test_app();
    app.affordances = |world, _| {
        let mut builder = AffordanceRegistryBuilder::new(StateRegistry::new());
        builder.register(
            AffordanceSchema::guaranteed(
                AffordanceId::new("vanish").unwrap(),
                "Vanish",
                [("note", ValueSort::Text), ("room", ValueSort::Entity)].map(|(name, sort)| {
                    Parameter::new(ParameterId::new(name).unwrap(), name, sort, None).unwrap()
                }),
                vec![],
                vec![Effect::Destroy {
                    entity: Term::Actor,
                }],
                Gate::Open,
                Resolution::Deterministic,
            ),
            |ctx, _| {
                let room = ctx.world.enclosing_locus(ctx.actor()).unwrap();
                ctx.world.despawn(ctx.actor());
                HandlerOutcome::committed(ActionResults::new(
                    [
                        (ParameterId::new("note").unwrap(), Value::text("gone")),
                        (ParameterId::new("room").unwrap(), Value::Entity(room)),
                    ]
                    .into(),
                ))
            },
        )?;
        builder.build(world)
    };
    app.interactions.validate = |_, _| Ok(());
    app.interactions.public_result = |ctx, _, _| {
        assert!(ctx.world.contains(ctx.actor()));
        true
    };
    app.interactions.can_reference = |ctx, _| {
        assert!(ctx.world.contains(ctx.actor()));
        true
    };
    let mut world = test_world();
    (app.seed)(&mut world, None).unwrap();
    let mut d = Dispatch::new(app, &world).unwrap();
    let id = ConnectionId(1);
    connect(&mut d, &mut world, id);
    line(&mut d, &mut world, id, "@play");
    let actor = d.floor.character_of(id).unwrap();
    let room = world.enclosing_locus(actor).unwrap();
    let out = perform(
        &mut d,
        &mut world,
        id,
        Perform {
            affordance: "vanish".into(),
            inputs: vec![],
        },
    );
    assert!(!world.contains(actor));
    assert!(world.contains(room));
    assert!(
        matches!(
            out.as_slice(),
            [Outgoing { to, output: Output::Server(ServerMsg::Performed(Performed { affordance, results })) }]
                if *to == id && affordance == "vanish" && results.is_empty()
        ),
        "{out:?}"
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
    d.acted.insert(actor, id);
    assert!(perform(&mut d, &mut world, id, inspect(hidden)).is_empty());
    world.remove::<Avatar>(hidden).unwrap();
    let mut out = Vec::new();
    d.start_tick(&mut world, &mut |reply| out.push(reply));
    assert_eq!(conn_texts(&out), ["You can't do that."]);
    assert!(d.acted.is_empty());
}

#[test]
fn the_host_rederives_private_inputs_and_never_trusts_the_client_to_send_them() {
    use musce_action::schema::{Condition, Formula, Guard, OptionalEntity, Term, UsagePart};
    let mut app = test_app();
    app.affordances = |world, _| {
        let mut builder = AffordanceRegistryBuilder::new(StateRegistry::new());
        let id = |name| ParameterId::new(name).unwrap();
        let input =
            |name, slot| Parameter::new(id(name), name, ValueSort::Entity, Some(slot)).unwrap();
        builder.register(
            AffordanceSchema::guaranteed(
                AffordanceId::new("inspect").unwrap(),
                "Inspect",
                vec![input("target", 0), input("room", 1)],
                vec![Guard::new(
                    Formula::all(vec![Condition::LocusOf {
                        entity: Term::Actor,
                        locus: OptionalEntity::Is(Term::Input(id("room"))),
                    }]),
                    "No room.",
                )],
                vec![],
                Gate::Open,
                Resolution::Deterministic,
            )
            .with_discovery(vec![
                UsagePart::Literal("inspect "),
                UsagePart::Input(id("target")),
            ]),
            |ctx, action| {
                ctx.world
                    .insert_resource(action.inputs()[1].as_entity().unwrap());
                HandlerOutcome::committed(ActionResults::empty())
            },
        )?;
        builder.build(world)
    };
    app.interactions.offers = |ctx, clicked| {
        ctx.affordances
            .discover(clicked)
            .map(|partial| OfferProposal::new(partial, vec![]))
            .collect()
    };
    app.interactions.validate = |_, _| Ok(());
    let mut world = test_world();
    (app.seed)(&mut world, None).unwrap();
    let mut dispatch = Dispatch::new(app, &world).unwrap();
    let id = ConnectionId(1);
    connect(&mut dispatch, &mut world, id);
    line(&mut dispatch, &mut world, id, "@play");
    let actor = dispatch.floor.character_of(id).unwrap();
    let clicked = WireId(actor.0);
    let out = lookup(&mut dispatch, &mut world, id, Lookup::Offers { clicked });
    let Output::Server(ServerMsg::Offers { offers, .. }) = &out[0].output else {
        panic!()
    };
    let [offer] = offers.as_slice() else { panic!() };
    assert_eq!(offer.parameters.len(), 1);
    assert_eq!(offer.parameters[0].id, "target");
    assert_eq!(offer.bindings.len(), 1);
    assert_eq!(offer.bindings[0].parameter, "target");
    assert!(offer.candidates.is_empty());
    assert!(matches!(offer.status, WireOfferStatus::Available));

    let mut forged = inspect(actor);
    forged.inputs.push(ParameterBinding {
        parameter: "room".into(),
        value: AffordanceValue::Entity { id: clicked },
    });
    let reply = perform(&mut dispatch, &mut world, id, forged);
    assert_eq!(conn_texts(&reply), ["You can't do that."]);
    assert!(world.resource::<EntityId>().is_none());

    let mut room = EntityBuilder::new();
    room.add(Locus);
    let room = world.spawn(room).unwrap();
    world.move_entity(actor, room).unwrap();
    let reply = perform(&mut dispatch, &mut world, id, inspect(actor));
    assert!(matches!(
        reply[0].output,
        Output::Server(ServerMsg::Performed(_))
    ));
    assert_eq!(world.resource::<EntityId>(), Some(&room));
}

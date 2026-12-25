use super::*;
use musce_action::{
    AdapterError, AffordanceDefinition, NarrationCtx, PerformCtx, Present, RenderNode, Settings,
    TypedHandlerOutcome,
};
use musce_core::Controls;

struct Notice;

impl Present for Notice {
    fn render(&self, _: &Settings) -> RenderNode {
        RenderNode::Text("observed".into())
    }
}

struct Pilot;

impl AffordanceDefinition for Pilot {
    type Inputs = ();
    type Results = ();
    type Observations = ();

    fn schema(&self) -> AffordanceSchema {
        AffordanceSchema::guaranteed(
            AffordanceId::new("pilot").unwrap(),
            "Pilot",
            vec![],
            vec![],
            vec![],
            Gate::Open,
            Resolution::Deterministic,
        )
    }

    fn decode_inputs(&self, _: &Action) -> Result<(), AdapterError> {
        Ok(())
    }

    fn observe(&self, _: &World, _: EntityId, _: &()) {}

    fn execute(&self, ctx: &mut PerformCtx<'_>, _: &()) -> TypedHandlerOutcome<()> {
        let puppet = *ctx.world.resource::<EntityId>().unwrap();
        ctx.world.set_focus(ctx.actor(), puppet).unwrap();
        TypedHandlerOutcome::committed(())
    }

    fn encode_results(&self, _: &()) -> Result<ActionResults, AdapterError> {
        Ok(ActionResults::empty())
    }

    fn narrate(&self, ctx: &mut NarrationCtx<'_>, _: &(), _: &(), _: &()) {
        let character = ctx.actor();
        let puppet = ctx.world.focus_of(character).unwrap();
        let old_room = ctx.world.enclosing_locus(character).unwrap();
        let room = ctx.world.enclosing_locus(puppet).unwrap();
        let kind = EventKind::Narration;
        ctx.emit_entity(character, kind, "character");
        ctx.emit_entity(puppet, kind, "puppet");
        ctx.emit_locus(old_room, kind, "old room");
        ctx.emit_locus_except(room, kind, "new room", &[character]);
        ctx.emit_locus_except(room, kind, "excluded", &[puppet]);
        ctx.observe_entity(puppet, kind, Notice);
    }
}

fn pilot_session() -> (World, Dispatch, EntityId, EntityId) {
    let mut app = test_app();
    app.affordances = |world, _| {
        let mut builder = AffordanceRegistryBuilder::new(StateRegistry::new());
        builder.register_typed(Pilot)?;
        builder.build(world)
    };
    app.interactions.validate = |_, _| Ok(());
    app.commands.register("pilot", Gate::Open, |ctx, _| {
        let puppet = *ctx.world.resource::<EntityId>().unwrap();
        ctx.feedback("direct");
        ctx.emit_entity(ctx.actor(), EventKind::Narration, "before on character");
        ctx.emit_entity(puppet, EventKind::Narration, "before on puppet");
        let action = Action::new(AffordanceId::new("pilot").unwrap(), ctx.actor(), vec![]);
        assert!(matches!(
            ctx.perform(&action),
            Ok(PerformOutcome::Committed(_))
        ));
    });
    app.systems.push(|ctx| {
        let puppet = *ctx.world.resource::<EntityId>().unwrap();
        let listeners: Vec<_> = ctx.observations::<Notice>().map(|(id, _)| id).collect();
        assert_eq!(listeners, [puppet]);
    });
    let mut world = test_world();
    (app.seed)(&mut world, None).unwrap();
    let character = (app.choose_actor)(&world, None).unwrap();
    let puppet = world.spawn(EntityBuilder::new()).unwrap();
    let mut room = EntityBuilder::new();
    room.add(Locus);
    let room = world.spawn(room).unwrap();
    world.move_entity(puppet, room).unwrap();
    world.relate::<Controls>(puppet, character).unwrap();
    world.insert_resource(puppet);
    let mut dispatch = Dispatch::new(app, &world).unwrap();
    for id in [ConnectionId(1), ConnectionId(2)] {
        connect(&mut dispatch, &mut world, id);
        line(&mut dispatch, &mut world, id, "@play");
    }
    (world, dispatch, character, puppet)
}

fn check_pilot(pointed: bool) {
    let (mut world, mut dispatch, character, puppet) = pilot_session();
    let caller = ConnectionId(1);
    let mut out = if pointed {
        perform(
            &mut dispatch,
            &mut world,
            caller,
            Perform {
                affordance: "pilot".into(),
                inputs: vec![],
            },
        )
    } else {
        line(&mut dispatch, &mut world, caller, "pilot")
    };
    assert_eq!(world.focus_of(character), Some(puppet));
    assert_eq!(dispatch.acted.get(&character), Some(&caller));
    assert!(!dispatch.acted.contains_key(&puppet));
    if pointed {
        assert!(matches!(
            out.pop(),
            Some(Outgoing {
                to: ConnectionId(1),
                output: Output::Server(ServerMsg::Performed(_)),
            })
        ));
    }
    for id in [caller, ConnectionId(2)] {
        let mut expected = vec![];
        if !pointed {
            if id == caller {
                expected.push("direct");
            }
            expected.push("before on puppet");
        }
        expected.extend(["puppet", "new room", "observed"]);
        let received: Vec<_> = out
            .iter()
            .filter(|o| o.to == id)
            .map(|o| {
                let Output::Server(ServerMsg::Event { text, .. }) = &o.output else {
                    panic!("unexpected output {o:?}");
                };
                text.as_str()
            })
            .collect();
        assert_eq!(received, expected, "connection {id:?}");
    }
    dispatch.start_tick(&mut world, &mut |_| {});
    dispatch.run_systems(
        &mut world,
        &TickCtx {
            tick: 1,
            now: std::time::SystemTime::UNIX_EPOCH,
        },
        &mut |_| {},
    );
}

#[test]
fn command_uses_final_focus_even_for_earlier_events() {
    check_pilot(false);
}

#[test]
fn pointed_narration_uses_final_focus() {
    check_pilot(true);
}

#[test]
fn admin_destruction_restores_the_character_audience_in_the_same_batch() {
    let (mut world, mut dispatch, character, puppet) = pilot_session();
    world.set_focus(character, puppet).unwrap();
    dispatch.app.admin.register("eject", Gate::Open, |ctx, _| {
        let character = ctx.world.control_root(ctx.actor());
        ctx.emit_entity(character, EventKind::Narration, "back");
        ctx.world.despawn(ctx.actor());
    });
    let out = line(&mut dispatch, &mut world, ConnectionId(1), "@eject");
    assert_eq!(world.focus_of(character), None);
    assert_eq!(conn_texts(&out), ["back", "back"]);
}

use super::*;

#[test]
fn prefix_checks_agree_with_evaluation_of_resolved_conditions() {
    let registered = registered();
    let state = &registered.state;
    let [x, y] = ["x", "y"].map(|name| ParameterId::new(name).unwrap());
    let mut draw = Draw(0xf613_efc4_7358_36ba);
    let meter = &mut Meter::new(u64::MAX);
    for _ in 0..10_000 {
        let scene = scene(&mut draw, &registered, &x, &y, false);
        let schema = &scene.schema;
        let node = scene.node(&registered);
        let actor = draw.pick(&scene.entities);
        let first = draw.pick(&scene.entities);
        let action = Action::new(schema.id().clone(), actor, vec![first.into(), actor.into()]);
        let checks = X1Prefixes::new(schema, meter).unwrap();
        for chosen in [&[][..], &[Some(first)][..]] {
            let resolved = Formula::all(
                schema.guards()[0]
                    .formula()
                    .conditions()
                    .iter()
                    .filter(|c| {
                        let terms = c.terms();
                        let mut needs_x = false;
                        for term in terms {
                            match term {
                                Term::Actor | Term::Constant(_) => {}
                                Term::Input(id) if id == &x => needs_x = true,
                                _ => return false,
                            }
                        }
                        needs_x != chosen.is_empty()
                    })
                    .cloned()
                    .collect::<Vec<_>>(),
            );
            let expected = state
                .evaluate_metered(
                    &resolved,
                    schema,
                    &action,
                    None,
                    &node,
                    WitnessDomain::Live,
                    meter,
                )
                .unwrap();
            assert_eq!(
                checks.allows(state, &node, actor, chosen, meter),
                Ok(expected),
                "{resolved:?}"
            );
        }
    }
}

#[test]
fn schedule_and_locus_walk_charge_before_rejection() {
    let mut world = World::new();
    let room = {
        let mut builder = EntityBuilder::new();
        builder.add(Locus);
        world.spawn(builder).unwrap()
    };
    let actor = entity(&mut world);
    let item = entity(&mut world);
    world.move_entity(actor, room).unwrap();
    world.move_entity(item, actor).unwrap();
    let guard = Formula::all(vec![Condition::LocusOf {
        entity: Term::Input(ParameterId::new("item").unwrap()),
        locus: OptionalEntity::IsNot(Term::Constant(room.into())),
    }]);
    let schema = AffordanceSchema::guaranteed(
        AffordanceId::new("test").unwrap(),
        "Test",
        vec![input("item", 0), input("next", 1)],
        vec![Guard::new(guard, "here")],
        vec![],
        Gate::Open,
        Resolution::Deterministic,
    );
    let state = StateRegistry::new();
    let node = Node::new(&world);
    // One guard, one condition, two terms and one input lookup.
    assert!(matches!(
        X1Prefixes::new(&schema, &mut Meter::new(4)),
        Err(Abort::Exhausted)
    ));
    let checks = X1Prefixes::new(&schema, &mut Meter::new(5)).unwrap();
    let run = |budget| checks.allows(&state, &node, actor, &[Some(item)], &mut Meter::new(budget));
    // Dispatch, condition, input lookup and two ancestors.
    assert_eq!(run(4), Err(Abort::Exhausted));
    assert_eq!(run(5), Ok(false));
}

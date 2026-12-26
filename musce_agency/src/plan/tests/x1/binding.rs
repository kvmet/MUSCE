use super::*;

#[test]
fn a_resolved_reference_binds_a_later_slot_across_a_payload() {
    let mut fx = fixture();
    fx.world.move_entity(fx.first, fx.actor).unwrap();
    let find = schema(
        "find",
        vec![parameter("found", ValueSort::Entity, ParameterMode::Result)],
        vec![],
        vec![],
        Gate::Open,
        Resolution::Deterministic,
    );
    let input = |name, sort, slot| Parameter::new(param(name), name, sort, Some(slot)).unwrap();
    let show = schema(
        "show",
        vec![
            input("owner", ValueSort::Entity, 3),
            input("words", ValueSort::Text, 2),
            input("item", ValueSort::Entity, 1),
            input("title", ValueSort::Text, 0),
        ],
        vec![Guard::new(
            Formula::all(vec![Condition::RelationTarget {
                source: Term::Input(param("item")),
                relation: containment(),
                target: OptionalEntity::Is(Term::Input(param("owner"))),
            }]),
            "wrong owner",
        )],
        vec![],
        Gate::Open,
        Resolution::Deterministic,
    );
    fx.registry = registry(&fx.world, StateRegistry::new(), vec![find, show]);
    let guest = Verdict::guest();
    let node = Node::new(&fx.world);
    let target = PartialAction::new(
        id("show"),
        vec![
            ParameterBinding::new(param("words"), Value::text("hello")),
            ParameterBinding::new(param("title"), Value::text("note")),
        ],
    );
    let found = Found(fx.first);
    let mut q = request(&fx, &node, &guest);
    q.goal = perform(&target, &fx.always);
    q.horizon = 2;
    q.results.insert(
        id("find"),
        ResultRequest {
            candidates: Some(&found),
            ..Default::default()
        },
    );
    let mut owners = vec![fx.second; 256];
    let mut meter = Meter::new(u64::MAX);
    let schema = fx.registry.schema(&id("show")).unwrap();
    let inputs = |owner: EntityId| {
        vec![
            Value::text("note"),
            fx.first.into(),
            Value::text("hello"),
            owner.into(),
        ]
    };
    for &owner in &owners {
        let wrong = Action::new(id("show"), fx.actor, inputs(owner));
        assert!(
            fx.registry
                .blocked(schema, &wrong, &guest, &node, q.witness, &mut meter)
                .unwrap()
                .is_some()
        );
    }
    // Full admission of the wrong owners alone would exhaust the search.
    let search = u64::MAX - meter.remaining() - 1;
    owners.push(fx.actor);
    q.known.insert((id("show"), param("owner")), owners);
    let answer = q.plan(Limits { search, ..FULL }).unwrap();
    let Answer::Found(route, _) = answer else {
        panic!("missing show: {answer:?}")
    };
    let step = &route.steps[1];
    assert_eq!(
        *step.label.planned.inputs,
        [
            PlanArgument::ResultRef {
                step: StepId(0),
                result: param("found")
            },
            PlanArgument::Known(fx.actor),
        ]
    );
    assert_eq!(step.action.inputs(), inputs(fx.actor));
}

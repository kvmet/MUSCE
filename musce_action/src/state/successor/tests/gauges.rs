use super::*;
use crate::schema::GaugeRegionId;
use crate::state::{Dependency, GaugeKind};
use GaugeDirection::{Down, Up};

fn value(name: &str) -> GaugeRegionId {
    GaugeRegionId::new(name).unwrap()
}

fn reading(state: &StateRegistry, node: &Node<'_>, e: EntityId) -> Option<GaugeRegionId> {
    node.gauge(state, &"level".into(), e).unwrap()
}

fn levels() -> StateRegistry {
    let mut state = StateRegistry::new();
    state
        .register_gauge(
            "level".into(),
            GaugeKind::Measure,
            ["low", "mid", "high", "full"].map(value),
            |_, _| Ok(Some(value("full"))),
        )
        .unwrap();
    state
}

fn shift(entity: Term, direction: GaugeDirection) -> Effect {
    Effect::ShiftGauge {
        entity,
        gauge: "level".into(),
        direction,
    }
}

fn set(entity: Term, name: &str) -> Effect {
    Effect::SetGauge {
        entity,
        gauge: "level".into(),
        value: value(name),
    }
}

fn predict<'w>(
    state: &StateRegistry,
    node: &Node<'w>,
    actor: EntityId,
    effects: Vec<Effect>,
    meter: &mut Meter,
) -> Charged<Vec<Successor<'w>>> {
    let schema = AffordanceSchema::guaranteed(
        AffordanceId::new("test").unwrap(),
        "Test",
        vec![],
        vec![],
        effects,
        Gate::Open,
        Resolution::Deterministic,
    );
    let action = Action::new(schema.id().clone(), actor, vec![]);
    state.successors(node, &schema, &action, meter)
}

#[test]
fn shifts_use_the_parent_and_visit_the_nearest_values_first() {
    let mut world = World::new();
    let actor = world.spawn(EntityBuilder::new()).unwrap();
    let state = levels();
    let mut meter = Meter::new(500);
    let root = Node::observed(&world, &state, &mut meter).unwrap();
    let alias = Term::Constant(actor.into());
    let down = shift(Term::Actor, Down);
    let next = predict(
        &state,
        &root,
        actor,
        vec![down.clone(), shift(alias.clone(), Down)],
        &mut meter,
    )
    .unwrap();
    let values = |out: &[Successor<'_>]| {
        out.iter()
            .map(|s| reading(&state, &s.node, actor).unwrap())
            .collect::<Vec<_>>()
    };
    assert_eq!(values(&next), ["high", "mid", "low"].map(value));
    let up = predict(
        &state,
        &next[2].node,
        actor,
        vec![shift(Term::Actor, Up)],
        &mut meter,
    )
    .unwrap();
    assert_eq!(values(&up), ["mid", "high", "full"].map(value));
    assert_eq!(reading(&state, &root, actor), Some(value("full")));
    assert_eq!(
        values(
            &predict(
                &state,
                &root,
                actor,
                vec![down.clone(), set(alias.clone(), "mid")],
                &mut meter
            )
            .unwrap()
        ),
        [value("mid")]
    );
    assert!(
        predict(
            &state,
            &root,
            actor,
            vec![down, set(alias, "full")],
            &mut meter
        )
        .unwrap()
        .is_empty()
    );
}

#[test]
fn clears_persist_and_destruction_checks_final_readings() {
    let mut world = World::new();
    let actor = world.spawn(EntityBuilder::new()).unwrap();
    let state = levels();
    let mut meter = Meter::new(500);
    let root = Node::observed(&world, &state, &mut meter).unwrap();
    let clear = Effect::ClearGauge {
        entity: Term::Actor,
        gauge: "level".into(),
    };
    let destroy = Effect::Destroy {
        entity: Term::Actor,
    };
    let cleared = predict(&state, &root, actor, vec![clear.clone()], &mut meter).unwrap();
    let kept = predict(&state, &cleared[0].node, actor, vec![], &mut meter).unwrap();
    assert_eq!(reading(&state, &kept[0].node, actor), None);
    assert!(
        predict(
            &state,
            &kept[0].node,
            actor,
            vec![shift(Term::Actor, Up)],
            &mut meter
        )
        .unwrap()
        .is_empty()
    );
    assert_eq!(reading(&state, &root, actor), Some(value("full")));
    assert!(
        predict(
            &state,
            &root,
            actor,
            vec![destroy.clone(), set(Term::Actor, "mid")],
            &mut meter
        )
        .unwrap()
        .is_empty()
    );
    let dead = predict(&state, &root, actor, vec![destroy, clear], &mut meter).unwrap();
    assert!(!dead[0].node.contains(actor));
    assert_eq!(reading(&state, &dead[0].node, actor), None);
}

#[test]
fn derived_clauses_filter_complete_joint_choices_and_charge_rejections() {
    let mut world = World::new();
    let actor = world.spawn(EntityBuilder::new()).unwrap();
    let other = world.spawn(EntityBuilder::new()).unwrap();
    let mut state = levels();
    state
        .register_derived(
            "equal".into(),
            GaugeKind::Attribute,
            [value("yes")],
            vec![Dependency::Gauge("level".into())],
            move |inputs, e| {
                Ok(
                    (inputs.gauge(&"level".into(), e)? == inputs.gauge(&"level".into(), other)?)
                        .then(|| value("yes")),
                )
            },
        )
        .unwrap();
    let root = Node::observed(&world, &state, &mut Meter::new(100)).unwrap();
    let effects = vec![
        Effect::SetGauge {
            entity: Term::Actor,
            gauge: "equal".into(),
            value: value("yes"),
        },
        shift(Term::Actor, Down),
        shift(Term::Constant(other.into()), Down),
    ];
    let run = |meter: &mut Meter| predict(&state, &root, actor, effects.clone(), meter);
    let mut meter = Meter::new(1000);
    let steps = run(&mut meter).unwrap();
    assert_eq!(steps.len(), 3);
    for step in &steps {
        assert_eq!(
            reading(&state, &step.node, actor),
            reading(&state, &step.node, other)
        );
    }
    let spent = 1000 - meter.remaining();
    assert!(spent >= 9);
    assert!(matches!(
        run(&mut Meter::new(spent - 1)),
        Err(Abort::Exhausted)
    ));
    assert_eq!(run(&mut Meter::new(spent)).unwrap().len(), 3);
}

#[test]
fn each_candidate_charges_for_edits_without_fixed_fields() {
    let mut fx = fixture([None; 3], [None; 3], false);
    for _ in fx.world.entity_count()..10 {
        fx.world.spawn(EntityBuilder::new()).unwrap();
    }
    let root = Node::new(&fx.world);
    let subjects = root.live();
    let mut effects = vec![Effect::SetComponent {
        entity: Term::Actor,
        component: comp(Likes::TARGET_TAG),
    }];
    effects.extend(subjects.iter().map(|&id| Effect::RemoveComponent {
        entity: Term::Constant(id.into()),
        component: comp(Description::TAG),
    }));
    let run = |budget| {
        predict(
            &fx.state,
            &root,
            fx.ids[0],
            effects.clone(),
            &mut Meter::new(budget),
        )
    };
    // Each possible Likes target requires a scan of all removals.
    let scans = subjects.len() * subjects.len();
    assert_eq!(run(1000).unwrap().len(), subjects.len());
    assert!(matches!(run(scans as u64 - 1), Err(Abort::Exhausted)));
}

#[test]
fn fixed_presence_lasts_until_death_including_cascades() {
    struct Text;
    impl crate::state::FixedField for Text {
        type Component = Description;
        type Value = String;
        fn project(c: &Description) -> String {
            c.0.clone()
        }
    }
    let mut world = World::new();
    world.register_relation::<Holds>();
    let owner = world.spawn(EntityBuilder::new()).unwrap();
    let mut b = EntityBuilder::new();
    b.add(Description("old".into()));
    let actor = world.spawn(b).unwrap();
    world.relate::<Holds>(actor, owner).unwrap();
    let mut state = StateRegistry::new();
    let id = state.register_component::<Description>().unwrap();
    state.register_relation::<Holds>().unwrap();
    state
        .register_derived(
            "title".into(),
            GaugeKind::Attribute,
            [value("old"), value("new")],
            vec![Dependency::fixed::<Text>()],
            |inputs, id| Ok(inputs.fixed::<Text>(id)?.map(|v| value(&v))),
        )
        .unwrap();
    let mut meter = Meter::new(500);
    let mut root = Node::observed(&world, &state, &mut meter).unwrap();
    root.believe_component(&state, actor, Description("new".into()), &mut meter)
        .unwrap();
    let remove = Effect::RemoveComponent {
        entity: Term::Actor,
        component: id.clone(),
    };
    let set = Effect::SetComponent {
        entity: Term::Actor,
        component: id,
    };
    let run =
        |subject, effects| predict(&state, &root, subject, effects, &mut Meter::new(500)).unwrap();
    assert!(run(actor, vec![remove.clone()]).is_empty());
    assert!(run(owner, vec![set.clone()]).is_empty());
    let kept = run(actor, vec![set]);
    assert_eq!(
        kept[0].node.gauge(&state, &"title".into(), actor),
        Ok(Some(value("new")))
    );
    let dead = run(
        actor,
        vec![
            remove,
            Effect::Destroy {
                entity: Term::Constant(owner.into()),
            },
        ],
    );
    assert_eq!(dead[0].node.gauge(&state, &"title".into(), actor), Ok(None));
}

#[test]
fn invalid_opaque_reads_are_lazy_and_propagate_through_shifts() {
    let mut world = World::new();
    let actor = world.spawn(EntityBuilder::new()).unwrap();
    let mut state = StateRegistry::new();
    state
        .register_gauge(
            "level".into(),
            GaugeKind::Measure,
            [value("mid")],
            |_, _| Err(EvaluationError::Reader("broken".into())),
        )
        .unwrap();
    let mut meter = Meter::new(100);
    let root = Node::observed(&world, &state, &mut meter).unwrap();
    let changed = predict(
        &state,
        &root,
        actor,
        vec![set(Term::Actor, "mid")],
        &mut meter,
    )
    .unwrap();
    assert_eq!(reading(&state, &changed[0].node, actor), Some(value("mid")));
    assert!(
        matches!(predict(&state,&root,actor,vec![shift(Term::Actor,Down)],&mut meter),
        Err(Abort::Error(SuccessorError::Evaluation(EvaluationError::Reader(e)))) if e=="broken")
    );
}

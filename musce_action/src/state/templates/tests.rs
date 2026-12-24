use super::*;
use crate::schema::{AffordanceId, Clauses, Contract, Parameter, Resolution};
use crate::{AffordanceRegistryBuilder, Gate, HandlerOutcome};
use musce_core::{Description, RelTarget};

fn id() -> TemplateId {
    TemplateId::new("book").unwrap()
}

fn role() -> ParameterId {
    ParameterId::new("product").unwrap()
}

fn product() -> Term {
    Term::Result(role())
}

fn region(s: &str) -> GaugeRegionId {
    GaugeRegionId::new(s).unwrap()
}

fn state() -> StateRegistry {
    let mut state = StateRegistry::new();
    state.register_component::<Description>().unwrap();
    state
        .register_component::<RelTarget<Containment>>()
        .unwrap();
    state
        .register_gauge(
            "colour".into(),
            GaugeKind::Attribute,
            [region("red")],
            |w, e| Ok(w.get::<Description>(e).map(|d| region(&d.0))),
        )
        .unwrap();
    state
}

fn create(extra: Vec<Effect>) -> AffordanceSchema {
    let mut effects = vec![Effect::Create { result: role() }];
    effects.extend(extra);
    let contract = Contract {
        templates: vec![(role(), id())],
        guarantees: Clauses {
            roles: vec![role()],
            effects,
        },
        ..Contract::default()
    };
    AffordanceSchema::new(
        AffordanceId::new("make").unwrap(),
        "Make",
        vec![Parameter::new(role(), "product", ValueSort::Entity, None).unwrap()],
        vec![],
        contract,
        Gate::Open,
        Resolution::Deterministic,
    )
}

fn book(target: EntityId) -> EntityTemplate {
    EntityTemplate::new()
        .with(Description("red".into()))
        .link::<Containment>(target)
        .opaque("colour".into(), region("red"))
}

fn spawn(world: &mut World) -> EntityId {
    world.spawn(EntityBuilder::new()).unwrap()
}

#[test]
fn clones_are_independent_and_a_stale_target_fails_before_allocation() {
    let mut world = World::new();
    let shelf = spawn(&mut world);
    let mut state = state();
    state.register_template(id(), book(shelf)).unwrap();
    state.validate_world(&world).unwrap();
    let template = state.template(&id()).unwrap();
    let a = template.spawn(&mut world).unwrap();
    world.insert(a, Description("blue".into())).unwrap();
    let b = template.spawn(&mut world).unwrap();
    assert_eq!(world.get::<Description>(b).unwrap().0, "red");
    assert_eq!(world.target_of::<Containment>(b), Some(shelf));
    world.despawn(shelf);
    let frontier = world.next_id();
    assert!(template.spawn(&mut world).is_err());
    assert_eq!(world.next_id(), frontier);
    assert!(state.validate_world(&world).is_err());
    let schema = create(vec![Effect::ClearRelation {
        source: product(),
        relation: RelationId::new(Containment::TARGET_TAG).unwrap(),
    }]);
    let action = Action::new(schema.id().clone(), b, vec![]);
    let predictions = state
        .successors(&Node::new(&world), &schema, &action, &mut Meter::new(100))
        .unwrap();
    assert!(predictions.is_empty());
}

#[test]
fn native_repairs_can_change_a_default_but_must_preserve_an_explicit_clause() {
    let mut world = World::new();
    let room = spawn(&mut world);
    let shelf = spawn(&mut world);
    world.move_entity(shelf, room).unwrap();
    let mut state = state();
    state.register_template(id(), book(shelf)).unwrap();
    let root = Node::observed(&world, &state, &mut Meter::new(100)).unwrap();
    let step = |extra| {
        let schema = create(extra);
        let action = Action::new(schema.id().clone(), room, vec![]);
        state
            .successors(&root, &schema, &action, &mut Meter::new(100))
            .unwrap()
    };
    let new = EntityId(world.next_id());
    let relation = RelationId::new(Containment::TARGET_TAG).unwrap();
    let link = |n: &Node<'_>| n.relation_target(&state, &relation, new).unwrap();
    let remove = Effect::Destroy {
        entity: Term::Constant(shelf.into()),
    };
    let present = Effect::SetComponent {
        entity: product(),
        component: ComponentId::new(Containment::TARGET_TAG).unwrap(),
    };
    let set = |target: EntityId| Effect::SetRelation {
        source: product(),
        relation: relation.clone(),
        target: Term::Constant(target.into()),
    };
    let out = step(vec![present.clone()]);
    assert_eq!(out.len(), 1);
    assert_eq!(link(&out[0].node), Some(shelf));
    assert_eq!(
        out[0].node.gauge(&state, &"colour".into(), new),
        Ok(Some(region("red")))
    );
    assert_eq!(link(&step(vec![remove.clone()])[0].node), Some(room));
    assert_eq!(
        link(&step(vec![present, remove.clone()])[0].node),
        Some(room)
    );
    assert!(step(vec![set(shelf), remove]).is_empty());
    assert_eq!(link(&step(vec![set(room)])[0].node), Some(room));
    let component = ComponentId::new(Description::TAG).unwrap();
    let cleared = step(vec![
        Effect::RemoveComponent {
            entity: product(),
            component: component.clone(),
        },
        Effect::ClearRelation {
            source: product(),
            relation: relation.clone(),
        },
    ]);
    assert_eq!(link(&cleared[0].node), None);
    assert!(
        !cleared[0]
            .node
            .component_present(&state, &component, new)
            .unwrap()
    );
    assert!(!root.contains(new));
    assert_eq!(link(&out[0].node), Some(shelf));
}

#[test]
fn registration_rejects_invalid_defaults_and_missing_templates() {
    let mut state = state();
    state
        .register_derived(
            "load".into(),
            GaugeKind::Measure,
            [region("light")],
            vec![],
            |_, _| Ok(None),
        )
        .unwrap();
    for invalid in [
        EntityTemplate::new().with(musce_core::Name::default()),
        EntityTemplate::new().with(Locus).with(Locus),
        EntityTemplate::new()
            .link::<Containment>(EntityId(1))
            .link::<Containment>(EntityId(2)),
        EntityTemplate::new().opaque("load".into(), region("light")),
        EntityTemplate::new().opaque("colour".into(), region("blue")),
        EntityTemplate::new().opaque("missing".into(), region("red")),
    ] {
        assert!(state.register_template(id(), invalid).is_err());
    }
    assert!(state.template(&id()).is_none());
    let mut builder = AffordanceRegistryBuilder::new(state);
    assert!(
        builder
            .register(create(vec![]), |_, _| HandlerOutcome::committed(
                ActionResults::empty()
            ))
            .is_err()
    );
}

#[test]
fn a_tag_match_alone_cannot_authorize_a_different_relation_type() {
    struct Other;
    impl Relation for Other {
        const TARGET_TAG: &'static str = musce_core::Controls::TARGET_TAG;
        const ACYCLIC: bool = false;
        const ON_TARGET_DESPAWN: musce_core::Cascade = musce_core::Cascade::Detach;
    }
    let mut world = World::new();
    let target = spawn(&mut world);
    let mut state = state();
    state.register_relation::<Other>().unwrap();
    state
        .register_template(id(), EntityTemplate::new().link::<Other>(target))
        .unwrap();
    let frontier = world.next_id();
    assert!(state.template(&id()).unwrap().spawn(&mut world).is_err());
    assert_eq!(world.next_id(), frontier);
}

#[test]
fn a_predicted_component_with_a_fixed_field_requires_a_value_at_birth() {
    struct Text;
    impl FixedField for Text {
        type Component = Description;
        type Value = String;
        fn project(component: &Description) -> String {
            component.0.clone()
        }
    }
    let with_component = |entity| {
        create(vec![Effect::SetComponent {
            entity,
            component: ComponentId::new(Description::TAG).unwrap(),
        }])
    };
    let configured = |template| {
        let mut state = state();
        state
            .register_derived(
                "title".into(),
                GaugeKind::Attribute,
                [region("red")],
                vec![Dependency::fixed::<Text>()],
                |inputs, id| Ok(inputs.fixed::<Text>(id)?.map(|s| region(&s))),
            )
            .unwrap();
        state.register_template(id(), template).unwrap();
        state
    };
    let empty = configured(EntityTemplate::new());
    let supplied = configured(EntityTemplate::new().with(Description("red".into())));
    let direct = with_component(product());
    assert!(
        empty
            .validate_templates(&direct)
            .unwrap_err()
            .contains("missing fixed input")
    );
    supplied.validate_templates(&direct).unwrap();

    let mut world = World::new();
    let actor = spawn(&mut world);
    let newborn = EntityId(world.next_id());
    let alias = with_component(Term::Constant(newborn.into()));
    let predict = |state: &StateRegistry| {
        state.validate_templates(&alias).unwrap();
        let action = Action::new(alias.id().clone(), actor, vec![]);
        state
            .successors(&Node::new(&world), &alias, &action, &mut Meter::new(100))
            .unwrap()
    };
    assert!(predict(&empty).is_empty());
    let out = predict(&supplied);
    assert_eq!(out.len(), 1);
    assert_eq!(
        out[0].node.gauge(&supplied, &"title".into(), newborn),
        Ok(Some(region("red")))
    );
}

#[test]
fn a_birth_can_clear_an_opaque_default_but_cannot_shift_from_it() {
    let mut world = World::new();
    let actor = spawn(&mut world);
    let mut state = state();
    let gauge = crate::GaugeId::new("quality");
    state
        .register_gauge(
            gauge.clone(),
            GaugeKind::Measure,
            [region("common"), region("rare")],
            |_, _| panic!("new identities have no prior reading"),
        )
        .unwrap();
    state
        .register_template(
            id(),
            EntityTemplate::new().opaque(gauge.clone(), region("common")),
        )
        .unwrap();
    let root = Node::observed(&world, &state, &mut Meter::new(100)).unwrap();
    let make = |extra| {
        let schema = create(extra);
        let action = Action::new(schema.id().clone(), actor, vec![]);
        state
            .successors(&root, &schema, &action, &mut Meter::new(100))
            .unwrap()
    };
    let quality = |extra| {
        make(extra)[0]
            .node
            .gauge(&state, &gauge, EntityId(world.next_id()))
            .unwrap()
    };
    assert_eq!(quality(vec![]), Some(region("common")));
    assert_eq!(
        quality(vec![Effect::ClearGauge {
            entity: product(),
            gauge: gauge.clone()
        }]),
        None
    );
    assert_eq!(
        quality(vec![Effect::SetGauge {
            entity: product(),
            gauge: gauge.clone(),
            value: region("rare")
        }]),
        Some(region("rare"))
    );
    assert!(
        make(vec![Effect::ShiftGauge {
            entity: product(),
            gauge,
            direction: crate::GaugeDirection::Up
        }])
        .is_empty()
    );
}

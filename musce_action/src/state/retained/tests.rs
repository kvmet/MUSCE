use super::*;
use musce_core::{Containment, Description, EntityBuilder, NamedComponent, Relation};
use std::sync::atomic::{AtomicUsize, Ordering};

struct Text;
impl FixedField for Text {
    type Component = Description;
    type Value = String;
    fn project(value: &Description) -> String {
        value.0.clone()
    }
}

fn fixture() -> (World, StateRegistry, EntityId) {
    let mut world = World::new();
    let actor = world.spawn(EntityBuilder::new()).unwrap();
    world.insert(actor, Description("ab".into())).unwrap();
    let mut state = StateRegistry::new();
    state.register_component::<Description>().unwrap();
    state
        .register_derived(
            "length".into(),
            GaugeKind::Attribute,
            [GaugeRegionId::new("short").unwrap()],
            vec![Dependency::fixed::<Text>()],
            |inputs, e| {
                Ok(inputs
                    .fixed::<Text>(e)?
                    .filter(|v| v.len() < 5)
                    .map(|_| GaugeRegionId::new("short").unwrap()))
            },
        )
        .unwrap();
    (world, state, actor)
}

fn capture(state: &StateRegistry, world: &World) -> Observation {
    Observation::live(state, world, &mut Meter::new(500)).unwrap()
}

#[test]
fn fixed_values_and_availability_survive_only_on_old_live_subjects() {
    let (mut world, state, actor) = fixture();
    let start = EntityId(world.next_id());
    let before = FixedInputs::capture(&state, &world);
    let original = capture(&state, &world);
    let short = state.read_gauge(&"length".into(), &world, actor).unwrap();
    let changed = |world: &World| before.changed(&state, world, start).map(|v| v.0);
    world
        .modify::<Description>(actor, |d| d.0 = "abc".into())
        .unwrap();
    assert_eq!(
        state.read_gauge(&"length".into(), &world, actor).unwrap(),
        short
    );
    assert_eq!(changed(&world), Some(actor));
    assert_ne!(original, capture(&state, &world));
    world.insert(actor, Description("cd".into())).unwrap();
    assert_eq!(changed(&world), Some(actor));
    world.insert(actor, Description("ab".into())).unwrap();
    assert_eq!(changed(&world), None);
    assert_eq!(original, capture(&state, &world));
    world.remove::<Description>(actor).unwrap();
    assert_eq!(changed(&world), Some(actor));
    let absent = FixedInputs::capture(&state, &world);
    world.insert(actor, Description("ab".into())).unwrap();
    assert!(absent.changed(&state, &world, start).is_some());
    world.despawn(actor);
    let birth = world.spawn(EntityBuilder::new()).unwrap();
    world.insert(birth, Description("cd".into())).unwrap();
    assert_eq!(changed(&world), None);
}

#[test]
fn beliefs_birth_defaults_clears_and_deaths_compare_to_a_fresh_scan() {
    let (mut world, mut state, actor) = fixture();
    let red = GaugeRegionId::new("red").unwrap();
    state
        .register_gauge(
            "colour".into(),
            GaugeKind::Attribute,
            [red.clone()],
            |w, e| {
                Ok(w.has::<Locus>(e)
                    .then(|| GaugeRegionId::new("red").unwrap()))
            },
        )
        .unwrap();
    let id = TemplateId::new("seed").unwrap();
    state
        .register_template(
            id.clone(),
            EntityTemplate::new()
                .with(Description("b".into()))
                .with(Locus)
                .opaque("colour".into(), red),
        )
        .unwrap();
    let mut meter = Meter::new(500);
    let mut node = Node::observed(&world, &state, &mut meter).unwrap();
    node.believe_component(&state, actor, Description("xy".into()), &mut meter)
        .unwrap();
    let mut cache = Retention::new(&state, &node);
    let belief = cache.capture(&node, &mut meter).unwrap();
    let mut child = node.clone();
    let item = child.allocate(1).unwrap()[0];
    let template = state.templates[&id].clone();
    for component in template.components() {
        child.set_component(item, component.clone(), true);
    }
    child.templates.insert(item, template);
    let inside = RelationId::new(Containment::TARGET_TAG).unwrap();
    child.set_relation(item, inside.clone(), Some(actor));
    let created = cache.capture(&child, &mut meter).unwrap();
    child.set_relation(item, inside, None);
    child.set_component(item, ComponentId::new(Locus::TAG).unwrap(), false);
    child.gauge_edits.insert((item, "colour".into()), None);
    let cleared = cache.capture(&child, &mut meter).unwrap();
    child.kill(item);
    let dead = cache.capture(&child, &mut meter).unwrap();
    assert_ne!(belief, capture(&state, &world));
    world.insert(actor, Description("xy".into())).unwrap();
    assert_eq!(belief, capture(&state, &world));
    assert_eq!(
        state.template(&id).unwrap().spawn(&mut world).unwrap(),
        item
    );
    world.move_entity(item, actor).unwrap();
    assert_eq!(created, capture(&state, &world));
    world.unrelate::<Containment>(item);
    world.remove::<Locus>(item).unwrap();
    assert_eq!(cleared, capture(&state, &world));
    world.despawn(item);
    assert_eq!(dead, capture(&state, &world));
    assert_ne!(dead, belief);
}

#[test]
fn a_sparse_route_pays_for_one_baseline() {
    let (mut world, mut state, actor) = fixture();
    for _ in 0..999 {
        world.spawn(EntityBuilder::new()).unwrap();
    }
    let reads = Arc::new(AtomicUsize::new(0));
    let calls = reads.clone();
    state
        .register_gauge(
            "opaque".into(),
            GaugeKind::Attribute,
            [GaugeRegionId::new("yes").unwrap()],
            move |_, _| {
                calls.fetch_add(1, Ordering::Relaxed);
                Ok(None)
            },
        )
        .unwrap();
    let mut meter = Meter::new(100_000);
    let root = Node::observed(&world, &state, &mut meter).unwrap();
    root.gauge(&state, &"opaque".into(), actor).unwrap();
    let mut cache = Retention::new(&state, &root);
    let before = meter.remaining();
    let base = cache.capture(&root, &mut meter).unwrap();
    let full = before - meter.remaining();
    let mut child = root.clone();
    child.set_component(actor, ComponentId::new(Locus::TAG).unwrap(), true);
    let before = meter.remaining();
    for _ in 0..100 {
        let view = cache.capture(&child, &mut meter).unwrap();
        assert!(Arc::ptr_eq(&view.base, &base.base));
        assert_eq!(view.edits.len(), 1);
    }
    assert_eq!(reads.load(Ordering::Relaxed), 1000);
    assert_eq!(before - meter.remaining(), 200);
    assert!(full >= 1000);
    assert_eq!(
        Retention::new(&state, &root).capture(&root, &mut Meter::new(full - 1)),
        Err(Abort::Exhausted)
    );
}

#[test]
fn the_oracle_rejects_an_unpromised_fixed_edit_before_publication() {
    use crate::schema::{AffordanceId, Resolution};
    use crate::{
        AffordanceRegistryBuilder, EffectContractError, EffectOracle, Gate, HandlerOutcome,
    };
    let (mut world, state, actor) = fixture();
    let mut builder = AffordanceRegistryBuilder::new(state);
    let id = AffordanceId::new("wait").unwrap();
    builder
        .register(
            AffordanceSchema::guaranteed(
                id.clone(),
                "wait",
                vec![],
                vec![],
                vec![],
                Gate::Open,
                Resolution::Deterministic,
            ),
            |_, _| HandlerOutcome::committed(ActionResults::empty()),
        )
        .unwrap();
    let registry = builder.build(&world).unwrap();
    let action = Action::new(id, actor, vec![]);
    let check = EffectOracle::capture(&registry, &world, &action).unwrap();
    check
        .verify(&registry, &world, &ActionResults::empty())
        .unwrap();
    world
        .modify::<Description>(actor, |d| d.0.push('c'))
        .unwrap();
    assert!(
        matches!(check.verify(&registry, &world, &ActionResults::empty()),
        Err(EffectContractError::FixedInputChanged { entity, .. }) if entity == actor)
    );
}

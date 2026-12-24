use musce_core::{EntityBuilder, Fact, Locus, NamedComponent, Relation};

use super::*;
use crate::schema::{AffordanceSchema, ComponentId, RelationId, Resolution, Value};
use crate::state::StateRegistry;
use crate::{AffordanceRegistryBuilder, Gate, HandlerOutcome, PerformOutcome, Verdict};

fn spawn(world: &mut World, marked: bool) -> EntityId {
    let mut builder = EntityBuilder::new();
    if marked {
        builder.add(Locus);
    }
    world.spawn(builder).unwrap()
}

fn constant(entity: EntityId) -> Term {
    Term::Constant(Value::Entity(entity))
}

fn registry(
    world: &World,
    effects: Vec<Effect>,
    handler: impl Fn(&mut World) + Send + Sync + 'static,
) -> AffordanceRegistry {
    let mut state = StateRegistry::new();
    state.register_relation::<Containment>().unwrap();
    state.register_component::<Locus>().unwrap();
    let mut builder = AffordanceRegistryBuilder::new(state);
    builder
        .register(
            AffordanceSchema::guaranteed(
                AffordanceId::new("move").unwrap(),
                "move",
                Vec::new(),
                Vec::new(),
                effects,
                Gate::Open,
                Resolution::Deterministic,
            ),
            move |ctx, _action| {
                handler(ctx.world);
                HandlerOutcome::committed(ActionResults::empty())
            },
        )
        .unwrap();
    builder.build(world).unwrap()
}

fn move_effects(root: EntityId, destination: Option<EntityId>) -> Vec<Effect> {
    match destination {
        Some(destination) => vec![
            Effect::SetLocus {
                entity: constant(root),
                locus: constant(destination),
            },
            Effect::SetRelation {
                source: constant(root),
                relation: RelationId::new(Containment::TARGET_TAG).unwrap(),
                target: constant(destination),
            },
        ],
        None => vec![
            Effect::ClearLocus {
                entity: constant(root),
            },
            Effect::ClearRelation {
                source: constant(root),
                relation: RelationId::new(Containment::TARGET_TAG).unwrap(),
            },
        ],
    }
}

fn move_root(world: &mut World, root: EntityId, destination: Option<EntityId>) {
    if let Some(destination) = destination {
        world.move_entity(root, destination).unwrap();
    } else {
        world.unrelate::<Containment>(root);
    }
}

fn run(
    world: &mut World,
    registry: &AffordanceRegistry,
    root: EntityId,
) -> Result<(), EffectContractError> {
    let action = Action::new(AffordanceId::new("move").unwrap(), root, Vec::new());
    let oracle = EffectOracle::capture(registry, world, &action).unwrap();
    let PerformOutcome::Committed(outcome) = registry
        .perform(
            world,
            &mut crate::EventBatch::default(),
            &Verdict::guest(),
            &action,
        )
        .unwrap()
    else {
        panic!("expected commit");
    };
    oracle.verify(registry, world, &outcome)
}

#[test]
fn set_and_clear_locus_follow_ordinary_containers_and_stop_at_boundaries() {
    for clear in [false, true] {
        for marked_root in [false, true] {
            for marked_nested in [false, true] {
                for occupied in [false, true] {
                    let mut world = World::new();
                    let hall = spawn(&mut world, true);
                    let garden = spawn(&mut world, true);
                    let root = spawn(&mut world, marked_root);
                    let bag = spawn(&mut world, false);
                    let nested = spawn(&mut world, marked_nested);
                    world.move_entity(root, hall).unwrap();
                    world.move_entity(bag, root).unwrap();
                    world.move_entity(nested, bag).unwrap();
                    let contents = occupied.then(|| {
                        let inner_bag = spawn(&mut world, false);
                        let item = spawn(&mut world, false);
                        world.move_entity(inner_bag, nested).unwrap();
                        world.move_entity(item, inner_bag).unwrap();
                        [inner_bag, item]
                    });
                    let destination = (!clear).then_some(garden);
                    let registry =
                        registry(&world, move_effects(root, destination), move |world| {
                            move_root(world, root, destination)
                        });
                    world.take_facts();
                    let verified = run(&mut world, &registry, root);
                    assert_eq!(world.enclosing_locus(root), destination);
                    let exterior = if marked_root { Some(root) } else { destination };
                    assert_eq!(world.enclosing_locus(bag), exterior);
                    assert_eq!(world.enclosing_locus(nested), exterior);
                    if let Some(contents) = contents {
                        for entity in contents {
                            assert_eq!(
                                world.enclosing_locus(entity),
                                if marked_nested {
                                    Some(nested)
                                } else {
                                    exterior
                                }
                            );
                        }
                    }
                    verified.unwrap();
                    let facts = world.take_facts();
                    assert_eq!(facts.len(), 2);
                    assert!(facts.iter().any(|fact| matches!(fact, Fact::Moved { entity, from: Some(from), to } if *entity == root && *from == hall && *to == destination)));
                    assert!(facts.iter().any(|fact| matches!(fact, Fact::LocusChanged { entity, from: Some(from), to } if *entity == root && *from == hall && *to == destination)));
                }
            }
        }
    }
}

#[test]
fn locus_oracle_uses_resulting_markers_and_containment() {
    for clear in [false, true] {
        for mark_root in [false, true] {
            for add_marker in [false, true] {
                for reparent_out in [false, true] {
                    let mut world = World::new();
                    let hall = spawn(&mut world, true);
                    let garden = spawn(&mut world, true);
                    let root = spawn(&mut world, mark_root && !add_marker);
                    let nested = spawn(&mut world, !mark_root && !add_marker);
                    let item = spawn(&mut world, false);
                    world.move_entity(root, hall).unwrap();
                    world.move_entity(nested, root).unwrap();
                    world
                        .move_entity(item, if reparent_out { nested } else { hall })
                        .unwrap();
                    let marker = if mark_root { root } else { nested };
                    let item_parent = if reparent_out { hall } else { nested };
                    let destination = (!clear).then_some(garden);
                    let mut effects = move_effects(root, destination);
                    effects.push(if add_marker {
                        Effect::SetComponent {
                            entity: constant(marker),
                            component: ComponentId::new(Locus::TAG).unwrap(),
                        }
                    } else {
                        Effect::RemoveComponent {
                            entity: constant(marker),
                            component: ComponentId::new(Locus::TAG).unwrap(),
                        }
                    });
                    effects.push(Effect::SetRelation {
                        source: constant(item),
                        relation: RelationId::new(Containment::TARGET_TAG).unwrap(),
                        target: constant(item_parent),
                    });
                    let registry = registry(&world, effects, move |world| {
                        move_root(world, root, destination);
                        if add_marker {
                            world.insert(marker, Locus).unwrap();
                        } else {
                            world.remove::<Locus>(marker).unwrap();
                        }
                        world.move_entity(item, item_parent).unwrap();
                    });
                    let verified = run(&mut world, &registry, root);
                    assert_eq!(world.enclosing_locus(root), destination);
                    assert_eq!(
                        world.enclosing_locus(nested),
                        if mark_root && add_marker {
                            Some(root)
                        } else {
                            destination
                        }
                    );
                    assert_eq!(
                        world.enclosing_locus(item),
                        if reparent_out {
                            Some(hall)
                        } else if add_marker {
                            Some(marker)
                        } else {
                            destination
                        }
                    );
                    verified.unwrap();
                }
            }
        }
    }
}

#[test]
fn root_locus_mismatch_is_rejected_even_when_marked() {
    for clear in [false, true] {
        for marked in [false, true] {
            let mut world = World::new();
            let hall = spawn(&mut world, true);
            let garden = spawn(&mut world, true);
            let root = spawn(&mut world, marked);
            world.move_entity(root, hall).unwrap();
            let effects = move_effects(root, (!clear).then_some(garden));
            let expected = effects[0].clone();
            let registry = registry(&world, effects, |_world| {});
            assert_eq!(
                run(&mut world, &registry, root),
                Err(EffectContractError::EffectNotSatisfied {
                    index: 0,
                    effect: expected
                })
            );
        }
    }
}

#[test]
fn descendant_verification_checks_boundary_shells_before_pruning() {
    for marked in [false, true] {
        let mut world = World::new();
        let hall = spawn(&mut world, true);
        let root = spawn(&mut world, false);
        let child = spawn(&mut world, marked);
        world.move_entity(root, hall).unwrap();
        world.move_entity(child, root).unwrap();
        let registry = registry(&world, Vec::new(), |_world| {});
        let action = Action::new(AffordanceId::new("move").unwrap(), root, Vec::new());
        let oracle = EffectOracle::capture(&registry, &world, &action).unwrap();
        assert_eq!(
            oracle.verify_descendant_loci(&world, 3, root, None),
            Err(EffectContractError::DescendantLocusNotSatisfied {
                index: 3,
                root,
                descendant: child,
                expected: None,
                actual: Some(hall),
            })
        );
    }
}

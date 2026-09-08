use super::*;

#[test]
fn destruction_rejects_a_proof_with_only_containment_dependencies() {
    let mut scene = Scene::new(false);
    scene.world.register_relation::<DependsOn>();
    let remote = scene.add(scene.hall, false);
    scene.world.relate::<DependsOn>(scene.item, remote).unwrap();
    let mut builder = scene.builder();
    register(
        &mut builder,
        "go",
        vec![
            parent(scene.actor, scene.garden),
            located(scene.actor, scene.garden),
            marker(scene.actor, false),
            marker(scene.garden, true),
        ],
        vec![],
        vec![
            Action::RemoveComponent {
                entity: scene.actor,
                tag: Locus::TAG.into(),
            },
            mark(scene.garden),
            Action::Move {
                entity: scene.actor,
                into: scene.garden,
            },
        ],
    );
    register(
        &mut builder,
        "destroy",
        vec![Effect::Destroy {
            entity: term(remote),
        }],
        vec![],
        vec![Action::Destroy { entity: remote }],
    );
    let (registry, goal, plan) = scene.plan(
        builder,
        vec![
            at(scene.item, scene.garden),
            Condition::Exists {
                entity: term(remote),
                exists: false,
            },
        ],
    );
    assert!(plan.is_none());
    let search = Search {
        registry: &registry,
        actor: scene.actor,
        known: &scene.known,
        world: &scene.world,
        excluded: &[],
        cost: &UnitCost,
    };
    let mut budget = SearchBudget::default();
    let branches = regress_assignments(
        goal.conditions(),
        0,
        registry.schema(&AffordanceId::new("go").unwrap()).unwrap(),
        &HashMap::new(),
        search,
        &mut budget,
    );
    assert!(branches.iter().any(|branch| {
        branch
            .iter()
            .any(|condition| matches!(condition, Condition::RelationTarget { .. }))
            && branch.iter().all(|condition| {
                matches!(
                    condition,
                    Condition::RelationTarget { .. } | Condition::Exists { .. }
                )
            })
    }));

    scene.world.despawn(remote);
    scene.world.move_entity(scene.actor, scene.garden).unwrap();
    assert!(!scene.world.contains(scene.item));
    assert_eq!(scene.world.enclosing_locus(scene.item), None);
}

#[test]
fn earlier_reparenting_cannot_invalidate_separate_locus_guarantees() {
    let mut scene = Scene::new(false);
    scene.world.move_entity(scene.item, scene.hall).unwrap();
    let mut builder = scene.builder();
    register(
        &mut builder,
        "take-and-mark",
        vec![parent(scene.item, scene.actor), marker(scene.item, true)],
        vec![],
        vec![
            Action::Move {
                entity: scene.item,
                into: scene.actor,
            },
            mark(scene.item),
        ],
    );
    register(
        &mut builder,
        "go",
        vec![
            parent(scene.actor, scene.garden),
            located(scene.actor, scene.garden),
            located(scene.item, scene.hall),
        ],
        vec![
            Condition::ComponentPresent {
                entity: term(scene.item),
                component: ComponentId::new(Locus::TAG).unwrap(),
                present: true,
            },
            Condition::RelationTarget {
                source: term(scene.item),
                relation: RelationId::new(Containment::TARGET_TAG).unwrap(),
                target: OptionalEntity::Is(term(scene.hall)),
            },
        ],
        vec![Action::Move {
            entity: scene.actor,
            into: scene.garden,
        }],
    );
    let (_, _, plan) = scene.plan(builder, vec![at(scene.actor, scene.garden)]);
    assert!(plan.is_none());
}

#[test]
fn removing_a_separating_marker_invalidates_overlapping_guarantees() {
    for compound in [false, true] {
        let scene = Scene::new(true);
        let mut builder = scene.builder();
        let removal = Action::RemoveComponent {
            entity: scene.actor,
            tag: Locus::TAG.into(),
        };
        let mut effects = vec![
            parent(scene.actor, scene.garden),
            located(scene.actor, scene.garden),
            located(scene.item, scene.actor),
        ];
        let mut actions = vec![Action::Move {
            entity: scene.actor,
            into: scene.garden,
        }];
        let guards = if compound {
            effects.push(marker(scene.actor, false));
            actions.push(removal);
            vec![]
        } else {
            register(
                &mut builder,
                "remove-and-mark",
                vec![marker(scene.actor, false), marker(scene.item, true)],
                vec![],
                vec![removal, mark(scene.item)],
            );
            vec![
                Condition::ComponentPresent {
                    entity: term(scene.item),
                    component: ComponentId::new(Locus::TAG).unwrap(),
                    present: true,
                },
                Condition::ComponentPresent {
                    entity: term(scene.actor),
                    component: ComponentId::new(Locus::TAG).unwrap(),
                    present: true,
                },
            ]
        };
        register(&mut builder, "go", effects, guards, actions);
        let (_, _, plan) = scene.plan(builder, vec![at(scene.actor, scene.garden)]);
        assert!(plan.is_none());
    }
}

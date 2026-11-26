use super::*;
use crate::UnitCost;
use musce_action::schema::{ActionOutcome, ComponentId, Guard, RelationId};
use musce_action::state::StateRegistry;
use musce_action::{
    Action, AffordanceRegistryBuilder, EffectOracle, HandlerOutcome, PerformOutcome, SystemCtx,
    Verdict, execute,
};
use musce_core::EntityBuilder;
use musce_core::{Containment, Locus, NamedComponent, Relation};
use std::time::SystemTime;

mod interference;

fn term(entity: EntityId) -> Term {
    Term::Constant(Value::Entity(entity))
}

fn at(entity: EntityId, locus: EntityId) -> Condition {
    Condition::LocusOf {
        entity: term(entity),
        locus: OptionalEntity::Is(term(locus)),
    }
}

fn located(entity: EntityId, locus: EntityId) -> Effect {
    Effect::SetLocus {
        entity: term(entity),
        locus: term(locus),
    }
}

fn parent(entity: EntityId, into: EntityId) -> Effect {
    Effect::SetRelation {
        source: term(entity),
        relation: RelationId::new(Containment::TARGET_TAG).unwrap(),
        target: term(into),
    }
}

fn marker(entity: EntityId, present: bool) -> Effect {
    let component = ComponentId::new(Locus::TAG).unwrap();
    if present {
        Effect::SetComponent {
            entity: term(entity),
            component,
        }
    } else {
        Effect::RemoveComponent {
            entity: term(entity),
            component,
        }
    }
}

fn mark(entity: EntityId) -> Action {
    Action::SetComponent {
        entity,
        tag: Locus::TAG.into(),
        value: musce_core::Value::Null,
    }
}

fn register(
    builder: &mut AffordanceRegistryBuilder,
    name: &str,
    effects: Vec<Effect>,
    guards: Vec<Condition>,
    actions: Vec<Action>,
) {
    builder
        .register(
            AffordanceSchema::new(
                AffordanceId::new(name).unwrap(),
                name,
                vec![],
                guards
                    .into_iter()
                    .map(|condition| Guard::new(Formula::all(vec![condition]), "precondition"))
                    .collect::<Vec<_>>(),
                effects,
                Gate::Open,
                Resolution::Deterministic,
            ),
            move |ctx, _| {
                for action in &actions {
                    execute(ctx.world, action.clone()).unwrap();
                }
                HandlerOutcome::committed(ActionOutcome::empty())
            },
        )
        .unwrap();
}

struct Scene {
    world: World,
    hall: EntityId,
    garden: EntityId,
    actor: EntityId,
    item: EntityId,
    known: Vec<EntityId>,
}

impl Scene {
    fn add(&mut self, into: EntityId, marked: bool) -> EntityId {
        let mut builder = EntityBuilder::new();
        if marked {
            builder.add(Locus);
        }
        let entity = self.world.spawn(builder).unwrap();
        self.world.move_entity(entity, into).unwrap();
        self.known.push(entity);
        entity
    }

    fn new(marked_actor: bool) -> Self {
        let mut world = World::new();
        let mut spawn = |marked| {
            let mut builder = EntityBuilder::new();
            if marked {
                builder.add(Locus);
            }
            world.spawn(builder).unwrap()
        };
        let hall = spawn(true);
        let garden = spawn(true);
        let actor = spawn(marked_actor);
        let item = spawn(false);
        world.move_entity(actor, hall).unwrap();
        world.move_entity(item, actor).unwrap();
        Self {
            world,
            hall,
            garden,
            actor,
            item,
            known: vec![hall, garden, actor, item],
        }
    }

    fn builder(&self) -> AffordanceRegistryBuilder {
        let mut state = StateRegistry::new();
        state.register_relation::<Containment>().unwrap();
        state.register_component::<Locus>().unwrap();
        AffordanceRegistryBuilder::new(state)
    }

    fn go(&self, builder: &mut AffordanceRegistryBuilder) {
        register(
            builder,
            "go",
            vec![
                parent(self.actor, self.garden),
                located(self.actor, self.garden),
            ],
            vec![],
            vec![Action::Move {
                entity: self.actor,
                into: self.garden,
            }],
        );
    }

    fn plan(
        &self,
        builder: AffordanceRegistryBuilder,
        goals: Vec<Condition>,
    ) -> (AffordanceRegistry, Formula, Option<Plan>) {
        let registry = builder.build(&self.world).unwrap();
        let goal = Formula::all(goals);
        let plan =
            Planner::new(&UnitCost).plan(&registry, self.actor, &goal, &self.known, &self.world);
        (registry, goal, plan)
    }

    fn execute(&mut self, registry: &AffordanceRegistry, goal: &Formula, plan: &Plan) {
        for action in plan {
            let oracle = EffectOracle::capture(registry, &self.world, action).unwrap();
            let mut out = vec![];
            let outcome = SystemCtx::new(
                &mut self.world,
                registry,
                1,
                SystemTime::UNIX_EPOCH,
                &[],
                &mut out,
            )
            .perform(&Verdict::guest(), action)
            .unwrap();
            let PerformOutcome::Committed(outcome) = outcome else {
                panic!("planned step refused")
            };
            oracle.verify(registry, &self.world, &outcome).unwrap();
        }
        assert_eq!(
            crate::evaluate_goal(
                registry,
                self.actor,
                goal,
                &self.known,
                &self.world,
                &mut musce_action::Meter::new(u64::MAX),
            ),
            Ok(true)
        );
    }
}

#[test]
fn moving_a_boundary_preserves_its_contents_locus() {
    let mut scene = Scene::new(true);
    let mut builder = scene.builder();
    scene.go(&mut builder);
    let (registry, goal, plan) = scene.plan(
        builder,
        vec![at(scene.actor, scene.garden), at(scene.item, scene.actor)],
    );
    let plan = plan.expect("the marked carrier shields its contents");
    scene.execute(&registry, &goal, &plan);
    assert_eq!(scene.world.enclosing_locus(scene.item), Some(scene.actor));
}

#[test]
fn moving_a_boundary_cannot_move_its_contents_to_the_exterior() {
    let scene = Scene::new(true);
    let mut builder = scene.builder();
    scene.go(&mut builder);
    let (_, _, plan) = scene.plan(builder, vec![at(scene.item, scene.garden)]);
    assert!(plan.is_none());
}

#[test]
fn marking_a_mover_cannot_preserve_its_contents_old_locus() {
    let scene = Scene::new(false);
    let mut builder = scene.builder();
    register(
        &mut builder,
        "mark-and-go",
        vec![
            parent(scene.actor, scene.garden),
            marker(scene.actor, true),
            located(scene.actor, scene.garden),
        ],
        vec![],
        vec![
            mark(scene.actor),
            Action::Move {
                entity: scene.actor,
                into: scene.garden,
            },
        ],
    );
    let (_, _, plan) = scene.plan(
        builder,
        vec![at(scene.actor, scene.garden), at(scene.item, scene.hall)],
    );
    assert!(plan.is_none());
}

#[test]
fn marking_a_mover_establishes_its_contents_interior_locus() {
    let mut scene = Scene::new(false);
    let mut builder = scene.builder();
    register(
        &mut builder,
        "mark-and-go",
        vec![
            parent(scene.actor, scene.garden),
            marker(scene.actor, true),
            located(scene.actor, scene.garden),
        ],
        vec![],
        vec![
            mark(scene.actor),
            Action::Move {
                entity: scene.actor,
                into: scene.garden,
            },
        ],
    );
    let (registry, goal, plan) = scene.plan(
        builder,
        vec![at(scene.actor, scene.garden), at(scene.item, scene.actor)],
    );
    let plan = plan.expect("same-step marker creates the item's locus");
    scene.execute(&registry, &goal, &plan);
    assert_eq!(scene.world.enclosing_locus(scene.item), Some(scene.actor));
}

#[test]
fn unaffected_locus_goals_survive_but_carried_exterior_goals_do_not() {
    for carried in [false, true] {
        let mut scene = Scene::new(false);
        if !carried {
            scene.world.move_entity(scene.item, scene.hall).unwrap();
        }
        let mut builder = scene.builder();
        scene.go(&mut builder);
        let (registry, goal, plan) = scene.plan(
            builder,
            vec![at(scene.actor, scene.garden), at(scene.item, scene.hall)],
        );
        if carried {
            assert!(plan.is_none());
        } else {
            scene.execute(&registry, &goal, &plan.unwrap());
        }
    }
}

#[test]
fn nested_boundary_can_be_entered_or_left_before_moving() {
    for enter in [false, true] {
        let mut scene = Scene::new(false);
        let cabin = scene.add(scene.actor, true);
        if !enter {
            scene.world.move_entity(scene.item, cabin).unwrap();
        }
        let into = if enter { cabin } else { scene.actor };
        let expected = if enter { cabin } else { scene.garden };
        let mut builder = scene.builder();
        scene.go(&mut builder);
        register(
            &mut builder,
            "transfer",
            vec![parent(scene.item, into)],
            vec![],
            vec![Action::Move {
                entity: scene.item,
                into,
            }],
        );
        let (registry, goal, plan) = scene.plan(
            builder,
            vec![at(scene.actor, scene.garden), at(scene.item, expected)],
        );
        let plan = plan.unwrap();
        assert_eq!(plan.len(), 2);
        scene.execute(&registry, &goal, &plan);
        assert_eq!(scene.world.enclosing_locus(cabin), Some(scene.garden));
        assert_eq!(scene.world.enclosing_locus(scene.item), Some(expected));
    }
}

#[test]
fn earlier_and_same_step_markers_control_locus_proofs() {
    for present in [false, true] {
        for compound in [false, true] {
            let mut scene = Scene::new(!present);
            let mut builder = scene.builder();
            let mutation = if present {
                mark(scene.actor)
            } else {
                Action::RemoveComponent {
                    entity: scene.actor,
                    tag: Locus::TAG.into(),
                }
            };
            if compound {
                register(
                    &mut builder,
                    "change-and-go",
                    vec![
                        marker(scene.actor, present),
                        parent(scene.actor, scene.garden),
                        located(scene.actor, scene.garden),
                    ],
                    vec![],
                    vec![
                        mutation,
                        Action::Move {
                            entity: scene.actor,
                            into: scene.garden,
                        },
                    ],
                );
            } else {
                scene.go(&mut builder);
                register(
                    &mut builder,
                    "change-marker",
                    vec![marker(scene.actor, present)],
                    vec![],
                    vec![mutation],
                );
            }
            let expected = if present { scene.actor } else { scene.garden };
            let (registry, goal, plan) = scene.plan(
                builder,
                vec![at(scene.actor, scene.garden), at(scene.item, expected)],
            );
            let plan = plan.unwrap();
            assert_eq!(plan.len(), if compound { 1 } else { 2 });
            scene.execute(&registry, &goal, &plan);
            assert_eq!(scene.world.enclosing_locus(scene.item), Some(expected));
        }
    }
}

#[test]
fn compound_reparenting_is_not_mistaken_for_preservation() {
    for destination_is_hall in [false, true] {
        let mut scene = Scene::new(false);
        let into = if destination_is_hall {
            scene.hall
        } else {
            scene.garden
        };
        let mut builder = scene.builder();
        register(
            &mut builder,
            "eject-and-go",
            vec![
                parent(scene.item, into),
                parent(scene.actor, scene.garden),
                located(scene.actor, scene.garden),
            ],
            vec![],
            vec![
                Action::Move {
                    entity: scene.item,
                    into,
                },
                Action::Move {
                    entity: scene.actor,
                    into: scene.garden,
                },
            ],
        );
        let (registry, goal, plan) = scene.plan(
            builder,
            vec![at(scene.actor, scene.garden), at(scene.item, scene.hall)],
        );
        if destination_is_hall {
            scene.execute(&registry, &goal, &plan.unwrap());
        } else {
            assert!(plan.is_none());
        }
    }
}

#[test]
fn structural_only_steps_must_preserve_retained_locus_goals() {
    for change_marker in [false, true] {
        let scene = Scene::new(false);
        let mut builder = scene.builder();
        let (effect, selected, action) = if change_marker {
            (
                marker(scene.actor, true),
                Condition::ComponentPresent {
                    entity: term(scene.actor),
                    component: ComponentId::new(Locus::TAG).unwrap(),
                    present: true,
                },
                mark(scene.actor),
            )
        } else {
            (
                parent(scene.actor, scene.garden),
                Condition::RelationTarget {
                    source: term(scene.actor),
                    relation: RelationId::new(Containment::TARGET_TAG).unwrap(),
                    target: OptionalEntity::Is(term(scene.garden)),
                },
                Action::Move {
                    entity: scene.actor,
                    into: scene.garden,
                },
            )
        };
        register(
            &mut builder,
            "structural",
            vec![effect],
            vec![],
            vec![action],
        );
        let (_, _, plan) = scene.plan(builder, vec![selected, at(scene.item, scene.hall)]);
        assert!(plan.is_none());
    }
}

#[test]
fn clear_locus_and_inequality_use_actual_ancestor_boundaries() {
    for marked in [false, true] {
        let mut scene = Scene::new(marked);
        let mut builder = scene.builder();
        register(
            &mut builder,
            "detach",
            vec![
                Effect::ClearRelation {
                    source: term(scene.actor),
                    relation: RelationId::new(Containment::TARGET_TAG).unwrap(),
                },
                Effect::ClearLocus {
                    entity: term(scene.actor),
                },
            ],
            vec![],
            vec![Action::Unrelate {
                source: scene.actor,
                kind: Containment::TARGET_TAG.into(),
            }],
        );
        let (registry, goal, plan) = scene.plan(
            builder,
            vec![
                Condition::LocusOf {
                    entity: term(scene.actor),
                    locus: OptionalEntity::IsUnset,
                },
                Condition::LocusOf {
                    entity: term(scene.item),
                    locus: OptionalEntity::IsNot(term(scene.hall)),
                },
                Condition::LocusOf {
                    entity: term(scene.item),
                    locus: if marked {
                        OptionalEntity::Is(term(scene.actor))
                    } else {
                        OptionalEntity::IsUnset
                    },
                },
            ],
        );
        scene.execute(&registry, &goal, &plan.unwrap());
        assert_eq!(scene.world.enclosing_locus(scene.actor), None);
        assert_eq!(
            scene.world.enclosing_locus(scene.item),
            marked.then_some(scene.actor)
        );
    }
}

#[test]
fn separate_locus_guarantees_can_require_prior_reparenting() {
    let mut scene = Scene::new(false);
    let mut builder = scene.builder();
    register(
        &mut builder,
        "separate",
        vec![parent(scene.item, scene.hall)],
        vec![],
        vec![Action::Move {
            entity: scene.item,
            into: scene.hall,
        }],
    );
    register(
        &mut builder,
        "go-with-separate-item",
        vec![
            parent(scene.actor, scene.garden),
            located(scene.actor, scene.garden),
            located(scene.item, scene.hall),
        ],
        vec![Condition::RelationTarget {
            source: term(scene.item),
            relation: RelationId::new(Containment::TARGET_TAG).unwrap(),
            target: OptionalEntity::Is(term(scene.hall)),
        }],
        vec![Action::Move {
            entity: scene.actor,
            into: scene.garden,
        }],
    );
    let (registry, goal, plan) = scene.plan(builder, vec![at(scene.actor, scene.garden)]);
    let plan = plan.unwrap();
    assert_eq!(
        plan.iter()
            .map(|step| step.affordance().as_str())
            .collect::<Vec<_>>(),
        ["separate", "go-with-separate-item"]
    );
    scene.execute(&registry, &goal, &plan);
}

#[test]
fn separating_marker_makes_distinct_locus_guarantees_compatible() {
    for compound in [false, true] {
        let mut scene = Scene::new(false);
        let mut builder = scene.builder();
        let mut effects = vec![
            parent(scene.actor, scene.garden),
            located(scene.actor, scene.garden),
            located(scene.item, scene.actor),
        ];
        let mut actions = vec![Action::Move {
            entity: scene.actor,
            into: scene.garden,
        }];
        if compound {
            effects.push(marker(scene.actor, true));
            actions.push(mark(scene.actor));
        } else {
            register(
                &mut builder,
                "mark",
                vec![marker(scene.actor, true)],
                vec![],
                vec![mark(scene.actor)],
            );
        }
        register(
            &mut builder,
            "go",
            effects,
            if compound {
                vec![]
            } else {
                vec![Condition::ComponentPresent {
                    entity: term(scene.actor),
                    component: ComponentId::new(Locus::TAG).unwrap(),
                    present: true,
                }]
            },
            actions,
        );
        let (registry, goal, plan) = scene.plan(builder, vec![at(scene.actor, scene.garden)]);
        scene.execute(&registry, &goal, &plan.unwrap());
        assert_eq!(scene.world.enclosing_locus(scene.item), Some(scene.actor));
    }
}

#[test]
fn missing_knowledge_and_deep_paths_cannot_prove_preservation() {
    for deep in [false, true] {
        let mut scene = Scene::new(false);
        let mut container = scene.actor;
        for _ in 0..if deep { MAX_DEPTH + 1 } else { 1 } {
            container = scene.add(container, false);
        }
        scene.world.move_entity(scene.item, container).unwrap();
        if !deep {
            scene.known.retain(|id| *id != container);
        }
        let mut builder = scene.builder();
        scene.go(&mut builder);
        let (_, _, plan) = scene.plan(builder, vec![at(scene.item, scene.garden)]);
        assert!(plan.is_none());
    }
}

struct DependsOn;

impl Relation for DependsOn {
    const ACYCLIC: bool = false;
    const ON_TARGET_DESPAWN: musce_core::Cascade = musce_core::Cascade::DespawnSources;
    const TARGET_TAG: &'static str = "test:depends-on";
}

#[test]
fn destruction_cannot_bypass_locus_or_generated_structural_requirements() {
    for move_first in [false, true] {
        let mut scene = Scene::new(false);
        scene.world.register_relation::<DependsOn>();
        let remote = scene.add(scene.hall, false);
        scene
            .world
            .relate::<DependsOn>(scene.garden, remote)
            .unwrap();
        let mut builder = scene.builder();
        if move_first {
            scene.go(&mut builder);
        }
        register(
            &mut builder,
            "destroy",
            vec![Effect::Destroy {
                entity: term(remote),
            }],
            vec![],
            vec![Action::Destroy { entity: remote }],
        );
        let goal = vec![
            at(
                scene.actor,
                if move_first { scene.garden } else { scene.hall },
            ),
            Condition::Exists {
                entity: term(remote),
                exists: false,
            },
        ];
        let (_, _, plan) = scene.plan(builder, goal);
        assert!(plan.is_none());
        scene.world.despawn(remote);
        assert!(!scene.world.contains(scene.garden));
    }
}

#[test]
fn grounded_root_aliases_cannot_promise_different_loci() {
    use musce_action::schema::{Parameter, ParameterMode};
    let scene = Scene::new(false);
    let alias = ParameterId::new("alias").unwrap();
    let mut builder = scene.builder();
    builder
        .register(
            AffordanceSchema::new(
                AffordanceId::new("aliased-go").unwrap(),
                "aliased go",
                vec![
                    Parameter::new(
                        alias.clone(),
                        "alias",
                        ValueSort::Entity,
                        ParameterMode::Input,
                        0,
                    )
                    .unwrap(),
                ],
                vec![Guard::new(
                    Formula::all(vec![Condition::RelationTarget {
                        source: Term::Input(alias.clone()),
                        relation: RelationId::new(Containment::TARGET_TAG).unwrap(),
                        target: OptionalEntity::Is(term(scene.hall)),
                    }]),
                    "in hall",
                )],
                vec![
                    parent(scene.actor, scene.garden),
                    located(scene.actor, scene.garden),
                    Effect::SetLocus {
                        entity: Term::Input(alias),
                        locus: term(scene.hall),
                    },
                ],
                Gate::Open,
                Resolution::Deterministic,
            ),
            |_, _| panic!("contradictory effects cannot form an executable plan"),
        )
        .unwrap();
    let registry = builder.build(&scene.world).unwrap();
    let goal = Formula::all(vec![at(scene.actor, scene.garden)]);
    let action = GroundAction::new(
        AffordanceId::new("aliased-go").unwrap(),
        scene.actor,
        vec![Value::Entity(scene.actor)],
    );
    let search = Search {
        registry: &registry,
        actor: scene.actor,
        known: &[scene.actor],
        world: &scene.world,
        excluded: &[],
        cost: &UnitCost,
    };
    let mut budget = SearchBudget::default();
    let bindings = HashMap::from([(
        ParameterId::new("alias").unwrap(),
        Value::Entity(scene.actor),
    )]);
    assert!(
        regress_assignments(
            goal.conditions(),
            0,
            registry.schema(action.affordance()).unwrap(),
            &bindings,
            search,
            &mut budget
        )
        .is_empty()
    );
}

#[test]
fn movement_facts_still_name_only_the_directly_moved_entity() {
    let mut scene = Scene::new(false);
    let cabin = scene.add(scene.actor, true);
    scene.add(cabin, false);
    scene.world.take_facts();
    let mut builder = AffordanceRegistryBuilder::new(StateRegistry::default());
    scene.go(&mut builder);
    let (registry, goal, plan) = scene.plan(builder, vec![at(scene.actor, scene.garden)]);
    scene.execute(&registry, &goal, &plan.unwrap());
    let facts = scene.world.take_facts();
    assert_eq!(facts.len(), 2);
    assert!(facts.iter().all(|fact| match fact {
        musce_core::Fact::Moved { entity, .. } | musce_core::Fact::LocusChanged { entity, .. } =>
            *entity == scene.actor,
        _ => false,
    }));
}

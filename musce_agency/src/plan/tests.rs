use musce_action::schema::{
    ComponentId, Guard, Local, LocalId, OptionalEntity, Parameter, ParameterMode, RelationId,
};
use musce_action::state::StateRegistry;
use musce_action::{
    AffordanceRegistryBuilder, CapId, CapRegistry, Gate, GaugeDirection, GaugeId, HandlerOutcome,
};
use musce_core::{Containment, EntityBuilder, Locus, RelTarget, Relation, World};

use super::*;

mod entry;
mod guided;
mod search;
mod walk;
mod x1;

const BOTH: ResolutionPolicy = ResolutionPolicy {
    deterministic: true,
    contested: true,
};

struct Fixture {
    world: World,
    /// The goal that always holds.
    always: Formula,
    cap: CapId,
    registry: AffordanceRegistry,
    actor: EntityId,
    first: EntityId,
    second: EntityId,
    dead: EntityId,
}

/// xorshift64*, seeded, so every run draws the same scenes.
struct Draw(u64);

impl Draw {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn one_in(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }

    fn pick<T: Clone>(&mut self, items: &[T]) -> T {
        items[self.below(items.len())].clone()
    }
}

fn id(name: &str) -> AffordanceId {
    AffordanceId::new(name).unwrap()
}

fn param(name: &str) -> ParameterId {
    ParameterId::new(name).unwrap()
}

fn parameter(name: &str, sort: ValueSort, mode: ParameterMode) -> Parameter {
    Parameter::new(
        param(name),
        name,
        sort,
        (mode == ParameterMode::Input).then_some(0),
    )
    .unwrap()
}

fn schema(
    name: &str,
    parameters: Vec<Parameter>,
    guards: Vec<Guard>,
    effects: Vec<Effect>,
    gate: Gate,
    resolution: Resolution,
) -> AffordanceSchema {
    AffordanceSchema::guaranteed(
        id(name),
        name,
        parameters,
        guards,
        effects,
        gate,
        resolution,
    )
}

fn containment() -> RelationId {
    RelationId::new(Containment::TARGET_TAG).unwrap()
}

/// `take(item)` holds an item, `eat(food)` needs the food held, `make()`
/// creates `made`, `unpack()` needs something held, and `locked(item)` needs
/// `cap`.
fn fixture() -> Fixture {
    fixture_with(Vec::new())
}

/// `fixture` with `extra` registered beside its schemas.
fn fixture_with(extra: Vec<AffordanceSchema>) -> Fixture {
    let cap = CapRegistry::new().register("build");
    let mut world = World::new();
    let actor = world.spawn(EntityBuilder::new()).unwrap();
    let first = world.spawn(EntityBuilder::new()).unwrap();
    let second = world.spawn(EntityBuilder::new()).unwrap();
    let dead = world.spawn(EntityBuilder::new()).unwrap();
    world.despawn(dead);

    let input = |name| parameter(name, ValueSort::Entity, ParameterMode::Input);
    let held = |name| Effect::SetRelation {
        source: Term::Input(param(name)),
        relation: containment(),
        target: Term::Actor,
    };
    let mut schemas = vec![
        schema(
            "take",
            vec![input("item")],
            Vec::new(),
            vec![held("item")],
            Gate::Open,
            Resolution::Deterministic,
        ),
        schema(
            "eat",
            vec![input("food")],
            vec![Guard::new(
                Formula::all(vec![Condition::RelationTarget {
                    source: Term::Input(param("food")),
                    relation: containment(),
                    target: OptionalEntity::Is(Term::Actor),
                }]),
                "not held",
            )],
            vec![Effect::Destroy {
                entity: Term::Input(param("food")),
            }],
            Gate::Open,
            Resolution::Contested,
        ),
        schema(
            "make",
            vec![parameter("made", ValueSort::Entity, ParameterMode::Result)],
            Vec::new(),
            vec![Effect::Create {
                result: param("made"),
            }],
            Gate::Open,
            Resolution::Deterministic,
        ),
        schema(
            "unpack",
            Vec::new(),
            vec![Guard::new(
                Formula::new(
                    vec![Local::new(
                        LocalId::new("thing").unwrap(),
                        ValueSort::Entity,
                    )],
                    vec![Condition::RelationTarget {
                        source: Term::Local(LocalId::new("thing").unwrap()),
                        relation: containment(),
                        target: OptionalEntity::Is(Term::Actor),
                    }],
                ),
                "nothing held",
            )],
            vec![Effect::ClearRelation {
                source: Term::Actor,
                relation: containment(),
            }],
            Gate::Open,
            Resolution::Deterministic,
        ),
        schema(
            "locked",
            vec![input("item")],
            Vec::new(),
            vec![held("item")],
            Gate::Cap(cap),
            Resolution::Deterministic,
        ),
    ];
    schemas.extend(extra);

    let mut state = StateRegistry::new();
    state.register_relation::<Containment>().unwrap();
    state.register_component::<Locus>().unwrap();
    state
        .register_component::<RelTarget<Containment>>()
        .unwrap();
    state
        .register_gauge(
            GaugeId::new("health"),
            musce_action::state::GaugeKind::Measure,
            [musce_action::schema::GaugeRegionId::new("any").unwrap()],
            |_, _| {
                Ok(Some(
                    musce_action::schema::GaugeRegionId::new("any").unwrap(),
                ))
            },
        )
        .unwrap();
    let mut builder = AffordanceRegistryBuilder::new(state);
    for schema in schemas {
        builder
            .register(schema, |_, _| {
                HandlerOutcome::committed(ActionResults::empty())
            })
            .unwrap();
    }
    let registry = builder.build(&world).unwrap();
    Fixture {
        world,
        always: Formula::default(),
        cap,
        registry,
        actor,
        first,
        second,
        dead,
    }
}

fn query<'q>(fx: &'q Fixture, verdict: &'q Verdict) -> Query<'q> {
    let known =
        |name: &str, input: &str, values: &[EntityId]| ((id(name), param(input)), values.to_vec());
    Query {
        registry: &fx.registry,
        world: &fx.world,
        goal: &fx.always,
        horizon: 0,
        weights: &Unit,
        actor: fx.actor,
        verdict,
        policy: BOTH,
        known: [
            known("take", "item", &[fx.first, fx.second, fx.dead]),
            known("eat", "food", &[fx.first]),
            known("locked", "item", &[fx.first]),
        ]
        .into_iter()
        .collect(),
        witness: WitnessDomain::Live,
        excluded: Vec::new(),
    }
}

fn ground(name: &str, actor: EntityId, inputs: &[EntityId]) -> Action {
    Action::new(
        id(name),
        actor,
        inputs.iter().map(|&e| Value::Entity(e)).collect::<Vec<_>>(),
    )
}

fn actions(labels: &[Label]) -> Vec<Action> {
    labels.iter().map(|label| label.action.clone()).collect()
}

fn labels_at(query: &Query<'_>, node: &Node<'_>) -> Vec<Label> {
    query
        .labels(node, &[], &Bindings::default(), &mut Meter::new(u64::MAX))
        .unwrap()
}

/// D4.2's labels without binding by guard: every admitted schema grounded over
/// each input's Known values, then each earlier result, in slot order, kept
/// when applicable.
fn unbound_labels(
    query: &Query<'_>,
    node: &Node<'_>,
    prefix: &[PlannedAction],
    bindings: &Bindings,
) -> Vec<Label> {
    let mut meter = Meter::new(u64::MAX);
    let references: Vec<PlanArgument> = prefix
        .iter()
        .flat_map(|occurrence| {
            let schema = query.registry.schema(&occurrence.affordance).unwrap();
            schema
                .results()
                .map(|result| PlanArgument::ResultRef {
                    step: occurrence.step,
                    result: result.id().clone(),
                })
                .collect::<Vec<_>>()
        })
        .collect();
    let mut labels = Vec::new();
    for schema in query.registry.schemas() {
        if !admitted(query.registry.state(), schema, query.policy) {
            continue;
        }
        let mut inputs: Vec<_> = schema.inputs().collect();
        inputs.sort_by_key(|parameter| parameter.input_slot());
        let mut groundings: Vec<Vec<PlanArgument>> = vec![Vec::new()];
        for parameter in inputs {
            let known = query
                .known
                .get(&(schema.id().clone(), parameter.id().clone()))
                .cloned()
                .unwrap_or_default();
            let options: Vec<PlanArgument> = known
                .into_iter()
                .map(PlanArgument::Known)
                .chain(references.iter().cloned())
                .collect();
            groundings = groundings
                .into_iter()
                .flat_map(|grounding| {
                    options.iter().map(move |option| {
                        let mut next = grounding.clone();
                        next.push(option.clone());
                        next
                    })
                })
                .collect();
        }
        for inputs in groundings {
            let values: Vec<Value> = inputs
                .iter()
                .map(|argument| Value::Entity(resolve(argument, bindings).unwrap()))
                .collect();
            let action = Action::new(schema.id().clone(), query.actor, values);
            if query.applies(schema, &action, node, &mut meter).unwrap() {
                labels.push(Label {
                    planned: PlannedAction {
                        step: StepId(prefix.len()),
                        affordance: schema.id().clone(),
                        inputs: inputs.into(),
                    },
                    action,
                });
            }
        }
    }
    labels
}

/// The one successor of `action` from `node`.
fn step<'w>(fx: &Fixture, node: &Node<'w>, action: &Action) -> musce_action::state::Successor<'w> {
    let schema = fx.registry.schema(action.affordance()).unwrap();
    let mut out = fx
        .registry
        .state()
        .successors(node, schema, action, &mut Meter::new(u64::MAX))
        .unwrap();
    assert_eq!(out.len(), 1);
    out.pop().unwrap()
}

#[test]
fn the_root_labels_are_the_applicable_admitted_groundings() {
    let fx = fixture();
    let guest = Verdict::guest();
    let labels = labels_at(&query(&fx, &guest), &Node::new(&fx.world));
    assert_eq!(
        actions(&labels),
        [
            ground("make", fx.actor, &[]),
            ground("take", fx.actor, &[fx.first]),
            ground("take", fx.actor, &[fx.second]),
        ],
        "eat's guard fails, locked's gate fails, and the dead item is not live"
    );
    assert!(labels.iter().all(|label| label.planned.step == StepId(0)));
    assert_eq!(
        labels[1].planned.inputs[..],
        [PlanArgument::Known(fx.first)]
    );
}

#[test]
fn a_guard_false_in_the_world_holds_at_a_node() {
    let fx = fixture();
    let guest = Verdict::guest();
    let query = query(&fx, &guest);
    let root = Node::new(&fx.world);
    let took = step(&fx, &root, &ground("take", fx.actor, &[fx.first]));
    assert!(actions(&labels_at(&query, &took.node)).contains(&ground(
        "eat",
        fx.actor,
        &[fx.first]
    )));
}

#[test]
fn the_gate_reads_the_query_verdict() {
    let fx = fixture();
    let granted = Verdict::new([fx.cap].into_iter().collect(), false);
    let labels = labels_at(&query(&fx, &granted), &Node::new(&fx.world));
    assert!(actions(&labels).contains(&ground("locked", fx.actor, &[fx.first])));
}

#[test]
fn an_excluded_action_is_not_a_label() {
    let fx = fixture();
    let guest = Verdict::guest();
    let mut query = query(&fx, &guest);
    query.excluded = vec![ground("take", fx.actor, &[fx.first])];
    let labels = actions(&labels_at(&query, &Node::new(&fx.world)));
    assert!(!labels.contains(&ground("take", fx.actor, &[fx.first])));
    assert!(labels.contains(&ground("take", fx.actor, &[fx.second])));
}

#[test]
fn a_dead_actor_has_no_labels() {
    let fx = fixture();
    let guest = Verdict::guest();
    let mut query = query(&fx, &guest);
    query.actor = fx.dead;
    assert_eq!(labels_at(&query, &Node::new(&fx.world)), []);
}

#[test]
fn result_references_keep_only_bound_entity_roles() {
    let results = ActionResults::new(
        [
            (param("receipt"), Value::text("done")),
            (param("scrap"), Value::Entity(EntityId(42))),
        ]
        .into(),
    );
    let mut bindings = Bindings::default();
    bindings.record(StepId(3), &results);
    assert_eq!(bindings.get(StepId(3), &param("scrap")), Some(EntityId(42)));
    assert_eq!(bindings.get(StepId(3), &param("product")), None);
    assert_eq!(bindings.get(StepId(3), &param("receipt")), None);
}

/// The node after `make`, its prefix, and its bindings.
fn after_make(fx: &Fixture) -> (Node<'_>, Vec<PlannedAction>, Bindings, EntityId) {
    let make = ground("make", fx.actor, &[]);
    let made = step(fx, &Node::new(&fx.world), &make);
    let mut bindings = Bindings::default();
    bindings.record(StepId(0), &made.results);
    let value = bindings.get(StepId(0), &param("made")).unwrap();
    let prefix = vec![PlannedAction {
        step: StepId(0),
        affordance: id("make"),
        inputs: Box::new([]),
    }];
    (made.node, prefix, bindings, value)
}

#[test]
fn an_earlier_result_is_a_candidate_beside_an_equal_known_value() {
    let fx = fixture();
    let guest = Verdict::guest();
    let (node, prefix, bindings, made) = after_make(&fx);
    let mut query = query(&fx, &guest);
    query.known.insert((id("take"), param("item")), vec![made]);
    let takes: Vec<Label> = query
        .labels(&node, &prefix, &bindings, &mut Meter::new(u64::MAX))
        .unwrap()
        .into_iter()
        .filter(|label| label.planned.affordance == id("take"))
        .collect();
    let reference = PlanArgument::ResultRef {
        step: StepId(0),
        result: param("made"),
    };
    assert_eq!(
        takes
            .iter()
            .map(|label| label.planned.inputs[0].clone())
            .collect::<Vec<_>>(),
        [PlanArgument::Known(made), reference]
    );
    assert_eq!(takes[0].action, takes[1].action);
    assert!(takes.iter().all(|label| label.planned.step == StepId(1)));
}

#[test]
fn a_prefix_result_without_a_binding_is_an_error() {
    let fx = fixture();
    let guest = Verdict::guest();
    let (node, prefix, _, _) = after_make(&fx);
    assert_eq!(
        query(&fx, &guest).labels(
            &node,
            &prefix,
            &Bindings::default(),
            &mut Meter::new(u64::MAX)
        ),
        Err(Abort::Error(PlanError::MissingBinding {
            step: StepId(0),
            result: param("made"),
        }))
    );
}

#[test]
fn a_budget_too_small_for_the_labels_is_exhausted() {
    let fx = fixture();
    let guest = Verdict::guest();
    let query = query(&fx, &guest);
    let root = Node::new(&fx.world);
    let mut full = Meter::new(u64::MAX);
    query
        .labels(&root, &[], &Bindings::default(), &mut full)
        .unwrap();
    let spent = u64::MAX - full.remaining();
    assert_eq!(
        query.labels(&root, &[], &Bindings::default(), &mut Meter::new(spent - 1)),
        Err(Abort::Exhausted)
    );
}

#[test]
fn admission_follows_the_policy_and_the_layer0_vocabulary() {
    let fx = fixture();
    let state = fx.registry.state();
    let entity = parameter("thing", ValueSort::Entity, ParameterMode::Input);
    let with = |parameters: Vec<Parameter>, guards: Vec<Guard>, effects: Vec<Effect>, mode| {
        schema("test", parameters, guards, effects, Gate::Open, mode)
    };
    let plain = |mode| with(vec![entity.clone()], Vec::new(), Vec::new(), mode);
    let guard = |condition: Condition, local: ValueSort| {
        let thing = musce_action::schema::LocalId::new("x").unwrap();
        Guard::new(
            Formula::new(
                vec![musce_action::schema::Local::new(thing, local)],
                vec![condition],
            ),
            "no",
        )
    };
    let exists = Condition::Exists {
        entity: Term::Actor,
        exists: true,
    };
    let gauge = Condition::Gauge {
        entity: Term::Actor,
        gauge: GaugeId::new("health"),
        test: musce_action::schema::GaugeTest::AtLeast(
            musce_action::schema::GaugeRegionId::new("high").unwrap(),
        ),
    };
    let text = Condition::Distinct {
        left: Term::Constant(Value::Text("a".into())),
        right: Term::Constant(Value::Text("b".into())),
    };
    let only = |deterministic, contested| ResolutionPolicy {
        deterministic,
        contested,
    };

    assert!(admitted(
        state,
        &plain(Resolution::Deterministic),
        only(true, false)
    ));
    assert!(!admitted(
        state,
        &plain(Resolution::Deterministic),
        only(false, true)
    ));
    assert!(admitted(
        state,
        &plain(Resolution::Contested),
        only(false, true)
    ));
    assert!(!admitted(
        state,
        &plain(Resolution::Contested),
        only(true, false)
    ));
    assert!(!admitted(state, &plain(Resolution::Opaque), BOTH));
    let deterministic = Resolution::Deterministic;
    assert!(!admitted(
        state,
        &with(
            vec![parameter("words", ValueSort::Text, ParameterMode::Input)],
            Vec::new(),
            Vec::new(),
            deterministic
        ),
        BOTH
    ));
    assert!(!admitted(
        state,
        &with(
            vec![parameter("note", ValueSort::Text, ParameterMode::Result)],
            Vec::new(),
            Vec::new(),
            deterministic
        ),
        BOTH
    ));
    let guarded = |condition, local| {
        with(
            Vec::new(),
            vec![guard(condition, local)],
            Vec::new(),
            deterministic,
        )
    };
    assert!(admitted(
        state,
        &guarded(exists.clone(), ValueSort::Entity),
        BOTH
    ));
    assert!(!admitted(state, &guarded(exists, ValueSort::Text), BOTH));
    assert!(!admitted(state, &guarded(gauge, ValueSort::Entity), BOTH));
    assert!(!admitted(state, &guarded(text, ValueSort::Entity), BOTH));
    let shift = Effect::ShiftGauge {
        entity: Term::Actor,
        gauge: GaugeId::new("health"),
        direction: GaugeDirection::Down,
    };
    assert!(!admitted(
        state,
        &with(Vec::new(), Vec::new(), vec![shift], deterministic),
        BOTH
    ));
}

#[test]
fn guard_locals_range_over_the_query_witness_domain() {
    let fx = fixture();
    let guest = Verdict::guest();
    let mut query = query(&fx, &guest);
    let root = Node::new(&fx.world);
    let took = step(&fx, &root, &ground("take", fx.actor, &[fx.first]));
    let unpack = ground("unpack", fx.actor, &[]);
    assert!(actions(&labels_at(&query, &took.node)).contains(&unpack));
    let second = [fx.second];
    query.witness = WitnessDomain::LiveKnown(&second);
    assert!(!actions(&labels_at(&query, &took.node)).contains(&unpack));
    let first = [fx.first];
    query.witness = WitnessDomain::LiveKnown(&first);
    assert!(actions(&labels_at(&query, &took.node)).contains(&unpack));
}

#[test]
fn admission_needs_a_set_relation_to_pin_each_presence_constraint() {
    let fx = fixture();
    let state = fx.registry.state();
    let thing = || Term::Input(param("thing"));
    let present = Effect::SetComponent {
        entity: thing(),
        component: ComponentId::new(Containment::TARGET_TAG).unwrap(),
    };
    let pin = |source: Term| Effect::SetRelation {
        source,
        relation: containment(),
        target: Term::Actor,
    };
    let with = |effects: Vec<Effect>| {
        schema(
            "test",
            vec![parameter("thing", ValueSort::Entity, ParameterMode::Input)],
            Vec::new(),
            effects,
            Gate::Open,
            Resolution::Deterministic,
        )
    };
    assert!(!admitted(state, &with(vec![present.clone()]), BOTH));
    assert!(admitted(
        state,
        &with(vec![present.clone(), pin(thing())]),
        BOTH
    ));
    assert!(!admitted(
        state,
        &with(vec![present, pin(Term::Actor)]),
        BOTH
    ));
    let stored = Effect::SetComponent {
        entity: thing(),
        component: ComponentId::new(<Locus as musce_core::NamedComponent>::TAG).unwrap(),
    };
    assert!(admitted(state, &with(vec![stored]), BOTH));
}

#[test]
fn a_bound_input_keeps_the_earlier_results() {
    let fx = fixture();
    let guest = Verdict::guest();
    let query = query(&fx, &guest);
    let (made_node, mut prefix, mut bindings, made) = after_make(&fx);
    let took = step(&fx, &made_node, &ground("take", fx.actor, &[made]));
    let reference = PlanArgument::ResultRef {
        step: prefix[0].step,
        result: param("made"),
    };
    prefix.push(PlannedAction {
        step: StepId(1),
        affordance: id("take"),
        inputs: vec![reference.clone()].into(),
    });
    bindings.record(StepId(1), &took.results);
    let labels = query
        .labels(&took.node, &prefix, &bindings, &mut Meter::new(u64::MAX))
        .unwrap();
    assert_eq!(
        labels,
        unbound_labels(&query, &took.node, &prefix, &bindings)
    );
    assert!(
        labels
            .iter()
            .any(|label| label.planned.affordance == id("eat")
                && label.planned.inputs[..] == [reference.clone()])
    );
}

#[test]
fn a_local_no_condition_fixes_binds_no_input() {
    let somewhere = schema(
        "somewhere",
        vec![parameter("item", ValueSort::Entity, ParameterMode::Input)],
        vec![Guard::new(
            Formula::new(
                vec![Local::new(LocalId::new("spot").unwrap(), ValueSort::Entity)],
                vec![Condition::RelationTarget {
                    source: Term::Input(param("item")),
                    relation: containment(),
                    target: OptionalEntity::Is(Term::Local(LocalId::new("spot").unwrap())),
                }],
            ),
            "nowhere",
        )],
        vec![Effect::SetRelation {
            source: Term::Input(param("item")),
            relation: containment(),
            target: Term::Actor,
        }],
        Gate::Open,
        Resolution::Deterministic,
    );
    let fx = fixture_with(vec![somewhere]);
    let guest = Verdict::guest();
    let mut query = query(&fx, &guest);
    query
        .known
        .insert((id("somewhere"), param("item")), vec![fx.first, fx.second]);
    let took = step(
        &fx,
        &Node::new(&fx.world),
        &ground("take", fx.actor, &[fx.first]),
    );
    let labels = labels_at(&query, &took.node);
    assert_eq!(
        labels,
        unbound_labels(&query, &took.node, &[], &Bindings::default())
    );
    assert!(actions(&labels).contains(&ground("somewhere", fx.actor, &[fx.first])));
}

#[test]
fn every_guard_that_binds_an_input_narrows_it() {
    let held = |target: Term| {
        Guard::new(
            Formula::all(vec![Condition::RelationTarget {
                source: Term::Input(param("item")),
                relation: containment(),
                target: OptionalEntity::Is(target),
            }]),
            "not there",
        )
    };
    let fx = fixture();
    let both = schema(
        "both",
        vec![parameter("item", ValueSort::Entity, ParameterMode::Input)],
        vec![
            held(Term::Actor),
            held(Term::Constant(Value::Entity(fx.second))),
        ],
        Vec::new(),
        Gate::Open,
        Resolution::Deterministic,
    );
    let took = step(
        &fx,
        &Node::new(&fx.world),
        &ground("take", fx.actor, &[fx.first]),
    );
    let bound = musce_action::state::bind_by_guards(
        fx.registry.state(),
        &took.node,
        &both,
        fx.actor,
        &[],
        &param("item"),
        musce_action::state::ActorPlace::AtNode,
        &mut Meter::new(u64::MAX),
    )
    .unwrap();
    assert_eq!(bound, musce_action::state::Binding::Impossible);
}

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
mod search;

const BOTH: Policy = Policy {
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

fn id(name: &str) -> AffordanceId {
    AffordanceId::new(name).unwrap()
}

fn param(name: &str) -> ParameterId {
    ParameterId::new(name).unwrap()
}

fn parameter(name: &str, sort: ValueSort, mode: ParameterMode) -> Parameter {
    Parameter::new(param(name), name, sort, mode, 0).unwrap()
}

fn schema(
    name: &str,
    parameters: Vec<Parameter>,
    guards: Vec<Guard>,
    effects: Vec<Effect>,
    gate: Gate,
    resolution: Resolution,
) -> AffordanceSchema {
    AffordanceSchema::new(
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
            vec![musce_action::state::GaugeRegion::new(
                musce_action::schema::GaugeRegionId::new("any").unwrap(),
                musce_action::GaugeTarget::at_least(musce_action::GaugeLevel::new(0)),
            )],
            |_, _| Some(musce_action::GaugeLevel::new(1)),
        )
        .unwrap();
    let mut builder = AffordanceRegistryBuilder::new(state);
    for schema in schemas {
        builder
            .register(schema, |_, _| {
                HandlerOutcome::committed(ActionOutcome::empty())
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

/// Every step costs one.
struct Unit;

impl Weights for Unit {
    fn weight(&self, _: &World, _: &[PlannedAction], _: &PlannedAction) -> u64 {
        1
    }
}

fn ground(name: &str, actor: EntityId, inputs: &[EntityId]) -> GroundAction {
    GroundAction::new(
        id(name),
        actor,
        inputs.iter().map(|&e| Value::Entity(e)).collect::<Vec<_>>(),
    )
}

fn actions(labels: &[Label]) -> Vec<GroundAction> {
    labels.iter().map(|label| label.action.clone()).collect()
}

fn labels_at(query: &Query<'_>, node: &Node<'_>) -> Vec<Label> {
    query
        .labels(node, &[], &Bindings::default(), &mut Meter::new(u64::MAX))
        .unwrap()
}

/// The one successor of `action` from `node`.
fn step<'w>(
    fx: &Fixture,
    node: &Node<'w>,
    action: &GroundAction,
) -> musce_action::state::Successor<'w> {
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

/// The node after `make`, its prefix, and its bindings.
fn after_make(fx: &Fixture) -> (Node<'_>, Vec<PlannedAction>, Bindings, EntityId) {
    let make = ground("make", fx.actor, &[]);
    let made = step(fx, &Node::new(&fx.world), &make);
    let mut bindings = Bindings::default();
    bindings.record(
        StepId(0),
        fx.registry.schema(&id("make")).unwrap(),
        &made.outcome,
    );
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
    let gauge = Condition::GaugeAtLeast {
        entity: Term::Actor,
        gauge: GaugeId::new("health"),
        region: musce_action::schema::GaugeRegionId::new("high").unwrap(),
    };
    let text = Condition::Distinct {
        left: Term::Constant(Value::Text("a".into())),
        right: Term::Constant(Value::Text("b".into())),
    };
    let only = |deterministic, contested| Policy {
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

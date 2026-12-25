use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::SystemTime;

use musce_core::EntityBuilder;
use musce_core::{EntityId, Locus, World};
use musce_proto::{ConnectionId, EventKind};

use crate::schema::{
    Action, ActionResults, AffordanceId, AffordanceSchema, ComponentId, Condition, Effect, Formula,
    Guard, OptionalEntity, Parameter, ParameterId, ParameterMode, Resolution, Term, Value,
    ValueSort,
};
use crate::state::StateRegistry;
use crate::{Audience, Caller, CapRegistry, Ctx, Gate, SystemCtx, Verdict};

use super::*;

fn id(value: &str) -> AffordanceId {
    AffordanceId::new(value).unwrap()
}

fn parameter(value: &str, mode: ParameterMode, sort: ValueSort, slot: u16) -> Parameter {
    Parameter::new(
        ParameterId::new(value).unwrap(),
        value,
        sort,
        (mode == ParameterMode::Input).then_some(slot),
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

fn actor(world: &mut World) -> EntityId {
    world.spawn(EntityBuilder::new()).unwrap()
}

fn empty_handler(_ctx: &mut PerformCtx<'_>, _action: &Action) -> HandlerOutcome {
    HandlerOutcome::committed(ActionResults::empty())
}

struct Speak;

impl AffordanceDefinition for Speak {
    type Inputs = ();
    type Results = String;
    type Observations = String;

    fn schema(&self) -> AffordanceSchema {
        schema(
            "speak",
            vec![parameter("echo", ParameterMode::Result, ValueSort::Text, 0)],
            Vec::new(),
            Vec::new(),
            Gate::Open,
            Resolution::Deterministic,
        )
    }

    fn decode_inputs(&self, action: &Action) -> Result<Self::Inputs, AdapterError> {
        if action.inputs().is_empty() {
            Ok(())
        } else {
            Err(AdapterError::new("speak expected no inputs"))
        }
    }

    fn observe(
        &self,
        _world: &World,
        _actor: EntityId,
        _inputs: &Self::Inputs,
    ) -> Self::Observations {
        "hello".into()
    }

    fn execute(
        &self,
        _ctx: &mut PerformCtx<'_>,
        _inputs: &Self::Inputs,
    ) -> TypedHandlerOutcome<Self::Results> {
        TypedHandlerOutcome::committed("hello".into())
    }

    fn encode_results(&self, results: &Self::Results) -> Result<ActionResults, AdapterError> {
        Ok(ActionResults::new(
            [(ParameterId::new("echo").unwrap(), Value::text(results))].into(),
        ))
    }

    fn narrate(
        &self,
        ctx: &mut NarrationCtx<'_>,
        _inputs: &Self::Inputs,
        _results: &Self::Results,
        observations: &Self::Observations,
    ) {
        ctx.emit_self(EventKind::Narration, observations);
    }
}

struct BadResult {
    narrated: Arc<AtomicUsize>,
}

impl AffordanceDefinition for BadResult {
    type Inputs = ();
    type Results = ();
    type Observations = ();

    fn schema(&self) -> AffordanceSchema {
        schema(
            "bad_result",
            vec![parameter("text", ParameterMode::Result, ValueSort::Text, 0)],
            Vec::new(),
            Vec::new(),
            Gate::Open,
            Resolution::Deterministic,
        )
    }

    fn decode_inputs(&self, _action: &Action) -> Result<Self::Inputs, AdapterError> {
        Ok(())
    }

    fn observe(
        &self,
        _world: &World,
        _actor: EntityId,
        _inputs: &Self::Inputs,
    ) -> Self::Observations {
    }

    fn execute(
        &self,
        _ctx: &mut PerformCtx<'_>,
        _inputs: &Self::Inputs,
    ) -> TypedHandlerOutcome<Self::Results> {
        TypedHandlerOutcome::committed(())
    }

    fn encode_results(&self, _results: &Self::Results) -> Result<ActionResults, AdapterError> {
        Ok(ActionResults::new(
            [(
                ParameterId::new("text").unwrap(),
                Value::Entity(EntityId(4)),
            )]
            .into(),
        ))
    }

    fn narrate(
        &self,
        _ctx: &mut NarrationCtx<'_>,
        _inputs: &Self::Inputs,
        _results: &Self::Results,
        _observations: &Self::Observations,
    ) {
        self.narrated.fetch_add(1, Ordering::SeqCst);
    }
}

#[test]
fn registration_rejects_malformed_and_unknown_schema_state() {
    let world = World::new();
    let mut builder = AffordanceRegistryBuilder::new(StateRegistry::new());
    let bad_slot = schema(
        "bad_slot",
        vec![parameter(
            "item",
            ParameterMode::Input,
            ValueSort::Entity,
            1,
        )],
        Vec::new(),
        Vec::new(),
        Gate::Open,
        Resolution::Deterministic,
    );
    assert!(matches!(
        builder.register(bad_slot, empty_handler),
        Err(RegistryError::InvalidSchema(_))
    ));

    let unknown_component = schema(
        "unknown_component",
        Vec::new(),
        vec![Guard::new(
            Formula::all(vec![Condition::ComponentPresent {
                entity: Term::Actor,
                component: ComponentId::new("typo").unwrap(),
                present: true,
            }]),
            "No.",
        )],
        Vec::new(),
        Gate::Open,
        Resolution::Deterministic,
    );
    assert!(matches!(
        builder.register(unknown_component, empty_handler),
        Err(RegistryError::InvalidSchema(_))
    ));
    assert!(builder.build(&world).is_ok());
}

#[test]
fn registration_rejects_guard_results_and_conflicting_effects() {
    let mut state = StateRegistry::new();
    let locus = state.register_component::<Locus>().unwrap();
    let result = ParameterId::new("made").unwrap();
    let result_in_guard = schema(
        "result_guard",
        vec![parameter(
            "made",
            ParameterMode::Result,
            ValueSort::Entity,
            0,
        )],
        vec![Guard::new(
            Formula::all(vec![Condition::Exists {
                entity: Term::Result(result),
                exists: false,
            }]),
            "No.",
        )],
        Vec::new(),
        Gate::Open,
        Resolution::Deterministic,
    );
    let mut builder = AffordanceRegistryBuilder::new(state);
    assert!(matches!(
        builder.register(result_in_guard, empty_handler),
        Err(RegistryError::InvalidSchema(_))
    ));

    let conflicting = schema(
        "conflicting",
        Vec::new(),
        Vec::new(),
        vec![
            Effect::SetComponent {
                entity: Term::Actor,
                component: locus.clone(),
            },
            Effect::RemoveComponent {
                entity: Term::Actor,
                component: locus,
            },
        ],
        Gate::Open,
        Resolution::Deterministic,
    );
    assert!(matches!(
        builder.register(conflicting, empty_handler),
        Err(RegistryError::InvalidSchema(_))
    ));
}

#[test]
fn registration_rejects_positive_liveness_guards_on_entity_inputs() {
    let item = ParameterId::new("item").unwrap();
    let schema = schema(
        "redundant_liveness",
        vec![parameter(
            "item",
            ParameterMode::Input,
            ValueSort::Entity,
            0,
        )],
        vec![Guard::new(
            Formula::all(vec![Condition::Exists {
                entity: Term::Input(item),
                exists: true,
            }]),
            "Gone.",
        )],
        Vec::new(),
        Gate::Open,
        Resolution::Deterministic,
    );
    assert!(matches!(
        AffordanceRegistryBuilder::new(StateRegistry::new()).register(schema, empty_handler),
        Err(RegistryError::InvalidSchema(_))
    ));
}

#[test]
fn binding_and_gate_checks_run_before_guards_and_handler() {
    let mut world = World::new();
    let actor = actor(&mut world);
    let dead = EntityId(999);
    let mut caps = CapRegistry::new();
    let cap = caps.register("touch");
    let called = Arc::new(AtomicUsize::new(0));
    let called_by_handler = Arc::clone(&called);
    let schema = schema(
        "touch",
        vec![parameter(
            "item",
            ParameterMode::Input,
            ValueSort::Entity,
            0,
        )],
        Vec::new(),
        Vec::new(),
        Gate::Cap(cap),
        Resolution::Deterministic,
    );
    let mut builder = AffordanceRegistryBuilder::new(StateRegistry::new());
    builder
        .register(schema, move |_ctx, _action| {
            called_by_handler.fetch_add(1, Ordering::SeqCst);
            HandlerOutcome::committed(ActionResults::empty())
        })
        .unwrap();
    let registry = builder.build(&world).unwrap();
    let action = Action::new(id("touch"), actor, vec![Value::Entity(dead)]);

    assert_eq!(
        registry
            .perform(
                &mut world,
                &mut crate::EventBatch::default(),
                &Verdict::guest(),
                &action
            )
            .unwrap(),
        PerformOutcome::Refused(Refusal::DeadInput {
            slot: 0,
            entity: dead
        })
    );
    let orphan = Action::new(id("touch"), dead, vec![Value::Entity(actor)]);
    assert_eq!(
        registry
            .perform(
                &mut world,
                &mut crate::EventBatch::default(),
                &Verdict::guest(),
                &orphan
            )
            .unwrap(),
        PerformOutcome::Refused(Refusal::DeadActor(dead))
    );
    let malformed = Action::new(id("touch"), dead, Vec::new());
    assert!(matches!(
        registry.perform(
            &mut world,
            &mut crate::EventBatch::default(),
            &Verdict::guest(),
            &malformed
        ),
        Err(PerformError::InputCount {
            expected: 1,
            actual: 0
        })
    ));
    assert_eq!(called.load(Ordering::SeqCst), 0);
}

#[test]
fn each_empty_guard_spends_one_unit_after_actor_and_gate() {
    let mut world = World::new();
    let action = Action::new(id("wait"), actor(&mut world), vec![]);
    let registry = AffordanceRegistry::empty(&world).unwrap();
    for count in [1, 1000] {
        let schema = schema(
            "wait",
            vec![],
            vec![Guard::new(Formula::default(), "wait"); count],
            vec![],
            Gate::Open,
            Resolution::Deterministic,
        );
        let check = |budget| {
            registry.blocked(
                &schema,
                &action,
                &Verdict::guest(),
                &world,
                WitnessDomain::Live,
                &mut Meter::new(budget),
            )
        };
        assert_eq!(check(1 + count as u64), Err(Abort::Exhausted));
        assert_eq!(check(2 + count as u64), Ok(None));
    }
}

#[test]
fn gate_precedes_ordered_guard_refusal() {
    let mut world = World::new();
    let actor = actor(&mut world);
    let mut state = StateRegistry::new();
    let locus = state.register_component::<Locus>().unwrap();
    let mut caps = CapRegistry::new();
    let cap = caps.register("enter");
    let guards = vec![
        Guard::new(
            Formula::all(vec![Condition::ComponentPresent {
                entity: Term::Actor,
                component: locus.clone(),
                present: true,
            }]),
            "First failure.",
        ),
        Guard::new(
            Formula::all(vec![Condition::ComponentPresent {
                entity: Term::Actor,
                component: locus,
                present: true,
            }]),
            "Second failure.",
        ),
    ];
    let mut builder = AffordanceRegistryBuilder::new(state);
    builder
        .register(
            schema(
                "enter",
                Vec::new(),
                guards,
                Vec::new(),
                Gate::Cap(cap),
                Resolution::Deterministic,
            ),
            empty_handler,
        )
        .unwrap();
    let registry = builder.build(&world).unwrap();
    let action = Action::new(id("enter"), actor, Vec::new());
    let mut out = EventBatch::default();

    assert_eq!(
        registry
            .perform(&mut world, &mut out, &Verdict::guest(), &action)
            .unwrap(),
        PerformOutcome::Refused(Refusal::Gate)
    );
    let granted = Verdict::new([cap].into_iter().collect(), false);
    let blocked = |budget| {
        registry.blocked(
            registry.schema(action.affordance()).unwrap(),
            &action,
            &granted,
            &world,
            WitnessDomain::Live,
            &mut Meter::new(budget),
        )
    };
    assert_eq!(blocked(3), Err(Abort::Exhausted));
    assert!(matches!(
        blocked(4),
        Ok(Some(Refusal::Guard { index: 0, .. }))
    ));
    assert_eq!(
        registry
            .perform(&mut world, &mut out, &granted, &action)
            .unwrap(),
        PerformOutcome::Refused(Refusal::Guard {
            index: 0,
            reason: "First failure.".into(),
        })
    );
}

#[test]
fn deterministic_refusal_is_contract_drift_but_contested_refusal_is_normal() {
    let mut world = World::new();
    let actor = actor(&mut world);
    let mut builder = AffordanceRegistryBuilder::new(StateRegistry::new());
    builder
        .register(
            schema(
                "certain",
                Vec::new(),
                Vec::new(),
                Vec::new(),
                Gate::Open,
                Resolution::Deterministic,
            ),
            |_ctx, _action| HandlerOutcome::refused("late refusal"),
        )
        .unwrap();
    builder
        .register(
            schema(
                "contest",
                Vec::new(),
                Vec::new(),
                Vec::new(),
                Gate::Open,
                Resolution::Contested,
            ),
            |_ctx, _action| HandlerOutcome::refused("lost"),
        )
        .unwrap();
    let registry = builder.build(&world).unwrap();

    assert!(matches!(
        registry.perform(
            &mut world,
            &mut crate::EventBatch::default(),
            &Verdict::guest(),
            &Action::new(id("certain"), actor, Vec::new()),
        ),
        Err(PerformError::DeterministicRefusal { .. })
    ));
    assert!(matches!(
        registry.perform(
            &mut world,
            &mut crate::EventBatch::default(),
            &Verdict::guest(),
            &Action::new(id("contest"), actor, Vec::new()),
        ),
        Ok(PerformOutcome::Refused(Refusal::Resolution { .. }))
    ));
}

#[test]
fn a_refusal_after_a_write_is_an_error() {
    for mode in [Resolution::Contested, Resolution::Opaque] {
        for write in [
            "spawn",
            "despawn",
            "overwrite",
            "modify",
            "revert",
            "resource",
        ] {
            let mut world = World::new();
            let actor = actor(&mut world);
            world
                .insert(actor, musce_core::Name("before".into()))
                .unwrap();
            let mut builder = AffordanceRegistryBuilder::new(StateRegistry::new());
            builder
                .register(
                    schema("try", vec![], vec![], vec![], Gate::Open, mode),
                    move |ctx, _| {
                        match write {
                            "spawn" => {
                                ctx.world.spawn(EntityBuilder::new()).unwrap();
                            }
                            "despawn" => ctx.world.despawn(actor),
                            "overwrite" => ctx
                                .world
                                .insert(actor, musce_core::Name("after".into()))
                                .unwrap(),
                            "modify" => {
                                ctx.world
                                    .modify::<musce_core::Name>(actor, |n| n.0.clear())
                                    .unwrap();
                            }
                            "revert" => {
                                ctx.world.insert(actor, Locus).unwrap();
                                ctx.world.remove::<Locus>(actor).unwrap();
                            }
                            "resource" => {
                                ctx.world.insert_resource(42u32);
                            }
                            _ => unreachable!(),
                        }
                        HandlerOutcome::refused("declined")
                    },
                )
                .unwrap();
            let registry = builder.build(&world).unwrap();
            let result = registry.perform(
                &mut world,
                &mut crate::EventBatch::default(),
                &Verdict::guest(),
                &Action::new(id("try"), actor, Vec::new()),
            );
            assert!(
                matches!(result, Err(PerformError::RefusalAfterWrite { .. })),
                "{mode:?} {write}: {result:?}"
            );
        }
    }
}

struct Stuck {
    narrated: Arc<AtomicUsize>,
}

impl AffordanceDefinition for Stuck {
    type Inputs = ();
    type Results = ();
    type Observations = ();

    fn schema(&self) -> AffordanceSchema {
        schema(
            "stuck",
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Gate::Open,
            Resolution::Contested,
        )
    }

    fn decode_inputs(&self, _action: &Action) -> Result<Self::Inputs, AdapterError> {
        Ok(())
    }

    fn observe(
        &self,
        _world: &World,
        _actor: EntityId,
        _inputs: &Self::Inputs,
    ) -> Self::Observations {
    }

    fn execute(
        &self,
        _ctx: &mut PerformCtx<'_>,
        _inputs: &Self::Inputs,
    ) -> TypedHandlerOutcome<Self::Results> {
        TypedHandlerOutcome::failed("typed write lost")
    }

    fn encode_results(&self, _results: &Self::Results) -> Result<ActionResults, AdapterError> {
        Ok(ActionResults::empty())
    }

    fn narrate(
        &self,
        _ctx: &mut NarrationCtx<'_>,
        _inputs: &Self::Inputs,
        _results: &Self::Results,
        _observations: &Self::Observations,
    ) {
        self.narrated.fetch_add(1, Ordering::SeqCst);
    }
}

#[test]
fn handler_failure_is_an_error_even_when_contested() {
    let mut world = World::new();
    let actor = actor(&mut world);
    let narrated = Arc::new(AtomicUsize::new(0));
    let mut builder = AffordanceRegistryBuilder::new(StateRegistry::new());
    builder
        .register(
            schema(
                "raw_stuck",
                Vec::new(),
                Vec::new(),
                Vec::new(),
                Gate::Open,
                Resolution::Contested,
            ),
            |_ctx, _action| HandlerOutcome::failed("raw write lost"),
        )
        .unwrap();
    builder
        .register_typed(Stuck {
            narrated: Arc::clone(&narrated),
        })
        .unwrap();
    let registry = builder.build(&world).unwrap();

    for (name, expected) in [
        ("raw_stuck", "raw write lost"),
        ("stuck", "typed write lost"),
    ] {
        let mut out = EventBatch::default();
        let result = registry.perform(
            &mut world,
            &mut out,
            &Verdict::guest(),
            &Action::new(id(name), actor, Vec::new()),
        );
        assert!(
            matches!(
                &result,
                Err(PerformError::HandlerFailed { affordance, diagnostic })
                    if affordance.as_str() == name && &**diagnostic == expected
            ),
            "got: {result:?}"
        );
        assert!(out.is_empty());
    }
    assert_eq!(narrated.load(Ordering::SeqCst), 0);
}

#[test]
fn committed_results_are_checked_and_self_output_is_entity_addressed() {
    let mut world = World::new();
    let actor = actor(&mut world);
    let mut builder = AffordanceRegistryBuilder::new(StateRegistry::new());
    builder.register_typed(Speak).unwrap();
    let registry = builder.build(&world).unwrap();
    let mut out = EventBatch::default();
    let outcome = registry
        .perform(
            &mut world,
            &mut out,
            &Verdict::guest(),
            &Action::new(id("speak"), actor, Vec::new()),
        )
        .unwrap();

    assert!(matches!(out[0].event.to, Audience::Entity(entity) if entity == actor));
    assert!(matches!(outcome, PerformOutcome::Committed(_)));
}

#[test]
fn ordinary_results_use_the_post_action_frontier_even_after_destruction() {
    let mut world = World::new();
    let caller = actor(&mut world);
    let mut builder = AffordanceRegistryBuilder::new(StateRegistry::new());
    for (name, allocate) in [("unissued", false), ("retired", true)] {
        let definition = schema(
            name,
            vec![parameter(
                "item",
                ParameterMode::Result,
                ValueSort::Entity,
                0,
            )],
            vec![],
            vec![],
            Gate::Open,
            Resolution::Deterministic,
        );
        builder
            .register(definition, move |ctx, _| {
                let id = EntityId(ctx.world.next_id());
                if allocate {
                    assert_eq!(actor(ctx.world), id);
                    ctx.world.despawn(id);
                }
                HandlerOutcome::committed(ActionResults::new(
                    [(ParameterId::new("item").unwrap(), Value::Entity(id))].into(),
                ))
            })
            .unwrap();
    }
    let registry = builder.build(&world).unwrap();
    let mut run = |name: &str| {
        registry.perform(
            &mut world,
            &mut EventBatch::default(),
            &Verdict::guest(),
            &Action::new(id(name), caller, vec![]),
        )
    };
    assert!(matches!(
        run("unissued"),
        Err(PerformError::UnallocatedResult { .. })
    ));
    assert!(matches!(run("retired"), Ok(PerformOutcome::Committed(_))));
}

#[test]
fn malformed_handler_results_are_contract_errors() {
    let mut world = World::new();
    let actor = actor(&mut world);
    let narrated = Arc::new(AtomicUsize::new(0));
    let mut builder = AffordanceRegistryBuilder::new(StateRegistry::new());
    builder
        .register_typed(BadResult {
            narrated: Arc::clone(&narrated),
        })
        .unwrap();
    let registry = builder.build(&world).unwrap();

    let mut out = EventBatch::default();
    assert!(matches!(
        registry.perform(
            &mut world,
            &mut out,
            &Verdict::guest(),
            &Action::new(id("bad_result"), actor, Vec::new()),
        ),
        Err(PerformError::WrongResultSort { .. })
    ));
    assert!(out.is_empty());
    assert_eq!(narrated.load(Ordering::SeqCst), 0);
}

#[test]
fn duplicate_affordance_ids_are_rejected() {
    let mut builder = AffordanceRegistryBuilder::new(StateRegistry::new());
    for first in [true, false] {
        let result = builder.register(
            schema(
                "same",
                Vec::new(),
                Vec::new(),
                Vec::new(),
                Gate::Open,
                Resolution::Deterministic,
            ),
            empty_handler,
        );
        assert_eq!(result.is_ok(), first);
        if !first {
            assert!(matches!(result, Err(RegistryError::DuplicateAffordance(_))));
        }
    }
}

#[test]
fn player_context_cannot_substitute_another_actor() {
    let mut world = World::new();
    let caller_actor = actor(&mut world);
    let other_actor = actor(&mut world);
    let mut builder = AffordanceRegistryBuilder::new(StateRegistry::new());
    builder
        .register(
            schema(
                "wait",
                Vec::new(),
                Vec::new(),
                Vec::new(),
                Gate::Open,
                Resolution::Deterministic,
            ),
            empty_handler,
        )
        .unwrap();
    let registry = builder.build(&world).unwrap();
    let verdict = Verdict::guest();
    let caller = Caller::new(caller_actor, ConnectionId(1), &verdict);
    let mut out = EventBatch::default();
    let mut ctx = Ctx::new(&mut world, &registry, caller, &mut out);

    assert!(matches!(
        ctx.perform(&Action::new(id("wait"), other_actor, Vec::new())),
        Err(PerformError::ActorMismatch { .. })
    ));
}

#[test]
fn system_context_requires_an_explicit_verdict_for_autonomous_actions() {
    let mut world = World::new();
    let actor = actor(&mut world);
    let mut caps = CapRegistry::new();
    let cap = caps.register("autonomous");
    let mut builder = AffordanceRegistryBuilder::new(StateRegistry::new());
    builder
        .register(
            schema(
                "autonomous",
                Vec::new(),
                Vec::new(),
                Vec::new(),
                Gate::Cap(cap),
                Resolution::Deterministic,
            ),
            move |ctx, _action| {
                assert!(ctx.permits(cap));
                HandlerOutcome::committed(ActionResults::empty())
            },
        )
        .unwrap();
    let registry = builder.build(&world).unwrap();
    let action = Action::new(id("autonomous"), actor, Vec::new());
    let facts = Vec::new();
    let mut out = EventBatch::default();
    let granted = Verdict::new([cap].into_iter().collect(), false);
    let mut ctx = SystemCtx::new(
        &mut world,
        &registry,
        1,
        SystemTime::now(),
        &facts,
        &mut out,
    );

    assert_eq!(
        ctx.perform(&Verdict::guest(), &action).unwrap(),
        PerformOutcome::Refused(Refusal::Gate)
    );
    assert!(matches!(
        ctx.perform(&granted, &action),
        Ok(PerformOutcome::Committed(_))
    ));
}

#[test]
fn optional_entity_terms_are_sort_checked_at_registration() {
    let bad = schema(
        "bad_optional",
        vec![parameter("text", ParameterMode::Input, ValueSort::Text, 0)],
        vec![Guard::new(
            Formula::all(vec![Condition::LocusOf {
                entity: Term::Actor,
                locus: OptionalEntity::Is(Term::Input(ParameterId::new("text").unwrap())),
            }]),
            "No.",
        )],
        Vec::new(),
        Gate::Open,
        Resolution::Deterministic,
    );
    assert!(matches!(
        AffordanceRegistryBuilder::new(StateRegistry::new()).register(bad, empty_handler),
        Err(RegistryError::InvalidSchema(_))
    ));
}

#[test]
fn undeclared_active_role_is_a_validation_error() {
    use crate::schema::{Clauses, Contract};
    let role = ParameterId::new("unknown").unwrap();
    let schema = AffordanceSchema::new(
        id("test"),
        "test",
        vec![],
        vec![],
        Contract {
            guarantees: Clauses {
                roles: vec![role.clone()],
                effects: vec![],
            },
            ..Contract::default()
        },
        Gate::Open,
        Resolution::Deterministic,
    );
    let outcome = ActionResults::new([(role.clone(), Value::Entity(EntityId(1)))].into());
    assert!(
        matches!(validate_results(&schema, &StateRegistry::new(), &outcome, 2),
        Err(PerformError::UndeclaredResult(id)) if id == role)
    );
}

#[test]
fn result_validation_only_accepts_registered_roles() {
    use crate::schema::{Clauses, Contract};
    let role = ParameterId::new("item").unwrap();
    let mut builder = AffordanceRegistryBuilder::new(StateRegistry::new());
    for (mode, roles) in [
        (ParameterMode::Result, vec![role.clone(), role.clone()]),
        (ParameterMode::Input, vec![role.clone()]),
    ] {
        let malformed = AffordanceSchema::new(
            id("find"),
            "find",
            vec![parameter("item", mode, ValueSort::Entity, 0)],
            vec![],
            Contract {
                guarantees: Clauses {
                    roles,
                    effects: vec![],
                },
                ..Contract::default()
            },
            Gate::Open,
            Resolution::Deterministic,
        );
        assert!(matches!(
            builder.register(malformed, empty_handler),
            Err(RegistryError::InvalidSchema(_))
        ));
    }
    let registry = builder.build(&World::new()).unwrap();
    let results = ActionResults::new(
        [
            (role, Value::Entity(EntityId(1))),
            (
                ParameterId::new("extra").unwrap(),
                Value::Entity(EntityId(99)),
            ),
        ]
        .into(),
    );
    assert!(matches!(
        registry.validate_results(&id("find"), &results, 2),
        Err(PerformError::UnknownAffordance(_))
    ));
}

#[test]
fn pursuit_checks_promises_before_narration() {
    struct Broken;
    impl AffordanceDefinition for Broken {
        type Inputs = ();
        type Observations = ();
        type Results = ();
        fn schema(&self) -> AffordanceSchema {
            schema(
                "broken",
                vec![],
                vec![],
                vec![Effect::SetComponent {
                    entity: Term::Actor,
                    component: ComponentId::new(<Locus as musce_core::NamedComponent>::TAG)
                        .unwrap(),
                }],
                Gate::Open,
                Resolution::Deterministic,
            )
        }
        fn decode_inputs(&self, _: &Action) -> Result<(), AdapterError> {
            Ok(())
        }
        fn observe(&self, _: &World, _: EntityId, _: &()) {}
        fn execute(&self, _: &mut PerformCtx<'_>, _: &()) -> TypedHandlerOutcome<()> {
            TypedHandlerOutcome::committed(())
        }
        fn encode_results(&self, _: &()) -> Result<ActionResults, AdapterError> {
            Ok(ActionResults::empty())
        }
        fn narrate(&self, ctx: &mut NarrationCtx<'_>, _: &(), _: &(), _: &()) {
            ctx.emit_self(EventKind::Narration, "done");
        }
    }
    let mut world = World::new();
    let actor = actor(&mut world);
    let mut state = StateRegistry::new();
    state.register_component::<Locus>().unwrap();
    let mut builder = AffordanceRegistryBuilder::new(state);
    builder.register_typed(Broken).unwrap();
    let registry = builder.build(&world).unwrap();
    let mut out = EventBatch::default();
    let action = Action::new(id("broken"), actor, vec![]);
    let mut ctx = SystemCtx::new(
        &mut world,
        &registry,
        0,
        SystemTime::UNIX_EPOCH,
        &[],
        &mut out,
    );
    let result = ctx.perform_x1(&Verdict::guest(), &action, &mut Meter::new(100));
    assert!(matches!(
        result,
        Err(Abort::Error(PerformError::Contract(_)))
    ));
    assert!(out.is_empty());
    registry
        .perform(&mut world, &mut out, &Verdict::guest(), &action)
        .unwrap();
    assert_eq!(out.len(), 1);
}

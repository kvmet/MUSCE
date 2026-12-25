//! App-owned pointing policy and translation between canonical action values and
//! transport DTOs. The host routes these values but defines no app parameters or
//! affordances.

use musce_action::schema::{
    Action, AffordanceId, ParameterBinding as ActionBinding, ParameterId,
    ParameterMode as ActionParameterMode, PartialAction, SymbolDomainId, SymbolId, SymbolValue,
    Value, ValueSort,
};
use musce_action::{
    AffordanceRegistry, BindingError, ClassifiedOffer, OfferProposal,
    OfferStatus as ActionOfferStatus, Refusal, Verdict,
};
use musce_core::{EntityId, World};
use musce_proto::{
    AffordanceValue, InputCandidates as WireCandidates, Offer as WireOffer,
    OfferStatus as WireOfferStatus, ParameterBinding as WireBinding, ParameterDecl,
    ParameterMode as WireParameterMode, ParameterSort, Perform, Performed,
};

/// Read-only app context for pointing interaction policy. The engine supplies the
/// live actor, account verdict, world, and immutable canonical registry together;
/// the app decides exposure, candidates, perception, and reachability without
/// gaining a second perform path.
pub struct InteractionCtx<'a> {
    pub world: &'a World,
    pub affordances: &'a AffordanceRegistry,
    actor: EntityId,
    verdict: &'a Verdict,
}

impl<'a> InteractionCtx<'a> {
    pub fn new(
        world: &'a World,
        affordances: &'a AffordanceRegistry,
        actor: EntityId,
        verdict: &'a Verdict,
    ) -> Self {
        Self {
            world,
            affordances,
            actor,
            verdict,
        }
    }

    pub fn actor(&self) -> EntityId {
        self.actor
    }

    pub fn verdict(&self) -> &Verdict {
        self.verdict
    }
}

/// The app can narrow disclosure after the engine has checked the guards.
pub enum Disclosure {
    Show,
    Hide,
    Refuse(String),
}

/// App-owned policy around the generic pointing front end. `offers` chooses which
/// partial canonical actions and candidates to expose. `validate` may only
/// narrow a complete client action; registry gates and guards still run
/// afterward and cannot be bypassed.
#[derive(Clone, Copy)]
pub struct InteractionPolicy {
    /// Which live entity IDs this actor may use on the pointing interface.
    pub can_reference: fn(&InteractionCtx<'_>, EntityId) -> bool,
    /// Public result fields are opt-in, including their declarations on offers.
    pub public_result: fn(&InteractionCtx<'_>, &AffordanceId, &ParameterId) -> bool,
    pub offers: for<'a> fn(&InteractionCtx<'a>, EntityId) -> Vec<OfferProposal>,
    pub disclose: fn(&InteractionCtx<'_>, &ClassifiedOffer) -> Disclosure,
    pub validate: for<'a> fn(&InteractionCtx<'a>, &Action) -> Result<(), String>,
}

impl InteractionPolicy {
    pub(crate) fn visible(&self, ctx: &InteractionCtx<'_>, entity: EntityId) -> bool {
        ctx.world.contains(entity) && (self.can_reference)(ctx, entity)
    }

    fn visible_value(&self, ctx: &InteractionCtx<'_>, value: &Value) -> bool {
        match value {
            Value::Entity(entity) => self.visible(ctx, *entity),
            Value::Text(_) | Value::Symbol(_) => true,
        }
    }

    pub(crate) fn visible_bindings(
        &self,
        ctx: &InteractionCtx<'_>,
        partial: &PartialAction,
    ) -> bool {
        partial
            .bindings()
            .iter()
            .all(|binding| self.visible_value(ctx, binding.value()))
    }

    pub(crate) fn filter_candidates(&self, ctx: &InteractionCtx<'_>, proposal: &mut OfferProposal) {
        proposal.retain_candidates(|value| {
            let visible = self.visible_value(ctx, value);
            if !visible
                && let Value::Entity(entity) = value
                && !ctx.world.contains(*entity)
            {
                tracing::error!(?entity, "app proposed a dead offer candidate");
            }
            visible
        });
    }

    /// The same live read supplies text hints and pointing offers.
    pub fn classified_offers(
        &self,
        ctx: &InteractionCtx<'_>,
        target: EntityId,
    ) -> Vec<ClassifiedOffer> {
        if !self.visible(ctx, target) {
            return Vec::new();
        }
        (self.offers)(ctx, target)
            .into_iter()
            .filter(|p| self.visible_bindings(ctx, p.partial()))
            .filter_map(|mut proposal| {
                self.filter_candidates(ctx, &mut proposal);
                let offer = match ctx.affordances.classify_offer(
                    ctx.world,
                    ctx.verdict(),
                    ctx.actor(),
                    proposal,
                ) {
                    Ok(offer) => offer,
                    Err(BindingError::Undetermined(_)) => return None,
                    Err(error) => {
                        tracing::error!(%error, "app proposed an invalid offer");
                        return None;
                    }
                };
                match (self.disclose)(ctx, &offer) {
                    Disclosure::Show => Some(offer),
                    Disclosure::Hide => None,
                    Disclosure::Refuse(reason) => Some(offer.refuse(reason)),
                }
            })
            .collect()
    }

    pub fn none() -> Self {
        Self {
            can_reference: |_, _| false,
            public_result: |_, _, _| false,
            offers: |_, _| Vec::new(),
            disclose: |_, _| Disclosure::Show,
            validate: |_, _| Err("You can't do that.".into()),
        }
    }
}

pub(crate) fn partial_from_wire(perform: Perform) -> Result<PartialAction, String> {
    let affordance = AffordanceId::new(perform.affordance).map_err(|error| error.to_string())?;
    let bindings = perform
        .inputs
        .into_iter()
        .map(|binding| {
            Ok(ActionBinding::new(
                ParameterId::new(binding.parameter).map_err(|error| error.to_string())?,
                value_from_wire(binding.value)?,
            ))
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(PartialAction::new(affordance, bindings))
}

fn value_from_wire(value: AffordanceValue) -> Result<Value, String> {
    match value {
        AffordanceValue::Entity { id } => Ok(Value::Entity(EntityId(id.0))),
        AffordanceValue::Text { text } => Ok(Value::text(text)),
        AffordanceValue::Symbol { domain, value } => Ok(Value::Symbol(SymbolValue::new(
            SymbolDomainId::new(domain).map_err(|error| error.to_string())?,
            SymbolId::new(value).map_err(|error| error.to_string())?,
        ))),
    }
}

fn value_to_wire(value: &Value) -> AffordanceValue {
    match value {
        Value::Entity(entity) => AffordanceValue::Entity {
            id: musce_proto::WireId(entity.0),
        },
        Value::Text(text) => AffordanceValue::Text {
            text: text.to_string(),
        },
        Value::Symbol(symbol) => AffordanceValue::Symbol {
            domain: symbol.domain().to_string(),
            value: symbol.value().to_string(),
        },
    }
}

pub(crate) fn classified_to_wire(
    ctx: &InteractionCtx<'_>,
    policy: &InteractionPolicy,
    offer: ClassifiedOffer,
) -> WireOffer {
    let partial = offer.proposal().partial();
    let schema = ctx
        .affordances
        .schema(partial.affordance())
        .expect("classified offer retains its registered schema");
    let parameters = schema
        .parameters()
        .iter()
        .filter(|parameter| match parameter.mode() {
            ActionParameterMode::Input => schema.public_input(parameter.id()),
            ActionParameterMode::Result => (policy.public_result)(ctx, schema.id(), parameter.id()),
        })
        .map(|parameter| ParameterDecl {
            id: parameter.id().to_string(),
            label: parameter.label().to_string(),
            sort: match parameter.sort() {
                ValueSort::Entity => ParameterSort::Entity,
                ValueSort::Text => ParameterSort::Text,
                ValueSort::Symbol(domain) => ParameterSort::Symbol {
                    domain: domain.to_string(),
                },
            },
            mode: match parameter.mode() {
                ActionParameterMode::Input => WireParameterMode::Input,
                ActionParameterMode::Result => WireParameterMode::Result,
            },
        })
        .collect();
    let bindings = partial
        .bindings()
        .iter()
        .map(|binding| WireBinding {
            parameter: binding.parameter().to_string(),
            value: value_to_wire(binding.value()),
        })
        .collect();
    let candidates = offer
        .proposal()
        .candidates()
        .iter()
        .map(|set| WireCandidates {
            parameter: set.parameter().to_string(),
            values: set.values().iter().map(value_to_wire).collect(),
        })
        .collect();
    let status = match offer.status() {
        ActionOfferStatus::Available => WireOfferStatus::Available,
        ActionOfferStatus::Needs { parameters } => WireOfferStatus::Needs {
            parameters: parameters.iter().map(ToString::to_string).collect(),
        },
        ActionOfferStatus::Refused { reason } => WireOfferStatus::Refused {
            reason: reason.to_string(),
        },
    };
    WireOffer {
        affordance: schema.id().to_string(),
        display_name: schema.display_name().to_string(),
        parameters,
        bindings,
        candidates,
        status,
    }
}

pub(crate) fn performed_to_wire(
    ctx: &InteractionCtx<'_>,
    policy: &InteractionPolicy,
    action: &Action,
    outcome: &musce_action::schema::ActionResults,
) -> Performed {
    let affordance = action.affordance().to_string();
    if !ctx.world.contains(ctx.actor()) {
        return Performed {
            affordance,
            results: Vec::new(),
        };
    }
    let schema = ctx
        .affordances
        .schema(action.affordance())
        .expect("performed action retains its registered schema");
    let results = schema
        .results()
        .filter(|parameter| (policy.public_result)(ctx, schema.id(), parameter.id()))
        .filter_map(|parameter| {
            let value = outcome.bindings().get(parameter.id())?;
            policy.visible_value(ctx, value).then(|| WireBinding {
                parameter: parameter.id().to_string(),
                value: value_to_wire(value),
            })
        })
        .collect();
    Performed {
        affordance,
        results,
    }
}

pub(crate) fn refusal_text(refusal: Refusal) -> String {
    match refusal {
        Refusal::DeadActor(_) => "You can't do that.".into(),
        Refusal::DeadInput { .. } => "That is no longer here.".into(),
        Refusal::Gate => "You aren't allowed to do that.".into(),
        Refusal::Guard { reason, .. } | Refusal::Resolution { reason } => reason.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use musce_action::schema::{
        ActionResults, AffordanceSchema, Clauses, Contract, OutcomeId, Parameter, Resolution,
    };
    use musce_action::state::StateRegistry;
    use musce_action::{AffordanceRegistryBuilder, Gate, HandlerOutcome};

    #[test]
    fn wire_partial_action_preserves_named_values_of_every_sort() {
        let partial = partial_from_wire(Perform {
            affordance: "configure".into(),
            inputs: vec![
                WireBinding {
                    parameter: "target".into(),
                    value: AffordanceValue::Entity {
                        id: musce_proto::WireId(42),
                    },
                },
                WireBinding {
                    parameter: "label".into(),
                    value: AffordanceValue::Text {
                        text: "hello".into(),
                    },
                },
                WireBinding {
                    parameter: "mode".into(),
                    value: AffordanceValue::Symbol {
                        domain: "modes".into(),
                        value: "quiet".into(),
                    },
                },
            ],
        })
        .unwrap();

        assert_eq!(partial.affordance().as_str(), "configure");
        assert_eq!(partial.bindings()[0].value(), &Value::Entity(EntityId(42)));
        assert_eq!(partial.bindings()[1].value(), &Value::text("hello"));
        let Value::Symbol(symbol) = partial.bindings()[2].value() else {
            panic!("symbol binding changed sort");
        };
        assert_eq!(symbol.domain().as_str(), "modes");
        assert_eq!(symbol.value().as_str(), "quiet");
    }

    #[test]
    fn performed_results_include_only_bound_public_roles() {
        let mut world = World::new();
        let actor = world.spawn(musce_core::EntityBuilder::new()).unwrap();
        let mut builder = AffordanceRegistryBuilder::new(StateRegistry::new());
        builder
            .register(
                AffordanceSchema::new(
                    AffordanceId::new("speak").unwrap(),
                    "Speak",
                    ["echo", "reply"].map(|id| {
                        Parameter::new(ParameterId::new(id).unwrap(), id, ValueSort::Text, None)
                            .unwrap()
                    }),
                    Vec::new(),
                    Contract {
                        guarantees: Clauses {
                            roles: vec![ParameterId::new("reply").unwrap()],
                            effects: vec![],
                        },
                        outcomes: vec![(
                            OutcomeId::new("loud").unwrap(),
                            Clauses {
                                roles: vec![ParameterId::new("echo").unwrap()],
                                effects: vec![],
                            },
                        )],
                        ..Contract::default()
                    },
                    Gate::Open,
                    Resolution::Deterministic,
                ),
                |_, _| {
                    HandlerOutcome::committed(ActionResults::new(
                        [(ParameterId::new("reply").unwrap(), Value::text("hello"))].into(),
                    ))
                },
            )
            .unwrap();
        let registry = builder.build(&world).unwrap();
        let action = Action::new(AffordanceId::new("speak").unwrap(), actor, Vec::new());
        let verdict = Verdict::guest();
        let ctx = InteractionCtx::new(&world, &registry, action.actor(), &verdict);
        let mut policy = InteractionPolicy::none();
        let results =
            ActionResults::new([(ParameterId::new("reply").unwrap(), Value::text("hello"))].into());
        assert!(
            performed_to_wire(&ctx, &policy, &action, &results)
                .results
                .is_empty()
        );
        policy.public_result = |_, _, _| true;
        let performed = performed_to_wire(&ctx, &policy, &action, &results);

        assert_eq!(performed.affordance, "speak");
        assert_eq!(performed.results.len(), 1);
        assert_eq!(performed.results[0].parameter, "reply");
        assert_eq!(
            performed.results[0].value,
            AffordanceValue::Text {
                text: "hello".into()
            }
        );
    }
}

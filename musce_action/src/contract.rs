//! Capture before resolution so a selected promise can compare both observations.

use std::collections::{HashMap, HashSet};
use std::fmt;

use musce_core::{Containment, EntityId, Id, Locus, Walk, World};

use crate::perform::AffordanceRegistry;
use crate::schema::{
    Action, ActionResults, AffordanceId, Condition, Effect, Formula, OptionalEntity, Term,
};
use crate::state::{EvaluationError, FixedInputs};
use crate::{GaugeDirection, GaugeId};

#[cfg(test)]
mod gauge_tests;
#[cfg(test)]
mod locus_tests;

/// A committed handler failed to establish one of its advertised effects.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EffectContractError {
    UnknownAffordance(AffordanceId),
    Evaluation(EvaluationError),
    InvalidResults(String),
    FrontierDecreased,
    FixedInputChanged {
        entity: EntityId,
        field: &'static str,
    },
    EffectNotSatisfied {
        index: usize,
        effect: Effect,
    },
    GaugeUnreadable {
        index: usize,
        entity: EntityId,
        gauge: GaugeId,
        phase: &'static str,
    },
    GaugeDirectionNotSatisfied {
        index: usize,
        entity: EntityId,
        gauge: GaugeId,
        direction: GaugeDirection,
        before: usize,
        after: usize,
    },
    DescendantLocusNotSatisfied {
        index: usize,
        root: EntityId,
        descendant: EntityId,
        expected: Option<EntityId>,
        actual: Option<EntityId>,
    },
}

impl fmt::Display for EffectContractError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownAffordance(id) => write!(f, "unknown affordance {id}"),
            Self::Evaluation(error) => error.fmt(f),
            Self::FixedInputChanged { entity, field } => {
                write!(f, "fixed input {field} changed on {entity:?}")
            }
            Self::FrontierDecreased => f.write_str("the allocator frontier decreased"),
            Self::InvalidResults(reason) => f.write_str(reason),
            Self::EffectNotSatisfied { index, effect } => {
                write!(f, "effect {index} was not satisfied: {effect:?}")
            }
            Self::GaugeUnreadable {
                index,
                entity,
                gauge,
                phase,
            } => write!(
                f,
                "effect {index} gauge {} on {entity:?} was unreadable {phase}",
                gauge.as_str()
            ),
            Self::GaugeDirectionNotSatisfied {
                index,
                entity,
                gauge,
                direction,
                before,
                after,
            } => write!(
                f,
                "effect {index} gauge {} on {entity:?} promised {direction:?}, but moved from region {before} to {after}",
                gauge.as_str()
            ),
            Self::DescendantLocusNotSatisfied {
                index,
                root,
                descendant,
                expected,
                actual,
            } => write!(
                f,
                "effect {index} moved {root:?} to locus {expected:?}, but descendant {descendant:?} is at {actual:?}"
            ),
        }
    }
}

impl std::error::Error for EffectContractError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Evaluation(error) => Some(error),
            _ => None,
        }
    }
}

impl From<EvaluationError> for EffectContractError {
    fn from(value: EvaluationError) -> Self {
        Self::Evaluation(value)
    }
}

#[derive(Clone, Debug)]
pub struct EffectOracle {
    action: Action,
    gauges: HashMap<(GaugeId, EntityId), Result<Option<usize>, EvaluationError>>,
    identity_frontier: EntityId,
    fixed: FixedInputs,
}

impl EffectOracle {
    pub fn capture(
        registry: &AffordanceRegistry,
        world: &World,
        action: &Action,
    ) -> Result<Self, EffectContractError> {
        let schema = registry
            .schema(action.affordance())
            .ok_or_else(|| EffectContractError::UnknownAffordance(action.affordance().clone()))?;
        let mut gauges = HashMap::new();
        let mut scanned = HashSet::new();
        let contract = schema.contract();
        for part in
            std::iter::once(&contract.guarantees).chain(contract.outcomes.iter().map(|(_, p)| p))
        {
            for effect in &part.effects {
                let Effect::ShiftGauge { entity, gauge, .. } = effect else {
                    continue;
                };
                // Only the reported row and its bound subjects require these reads.
                let mut capture = |id| {
                    gauges
                        .entry((gauge.clone(), id))
                        .or_insert_with(|| registry.state().read_rank(gauge, world, id));
                };
                if matches!(entity, Term::Result(_)) {
                    if scanned.insert(gauge) {
                        for id in world.query::<&Id>().iter() {
                            capture(id.0);
                        }
                    }
                } else {
                    let value = registry
                        .state()
                        .resolve_ground_term(entity, schema, action, None)?;
                    capture(
                        value
                            .as_entity()
                            .ok_or_else(|| EvaluationError::ExpectedEntity(value.sort()))?,
                    );
                }
            }
        }
        Ok(Self {
            action: action.clone(),
            gauges,
            identity_frontier: EntityId(world.next_id()),
            fixed: FixedInputs::capture(registry.state(), world),
        })
    }

    pub fn verify(
        &self,
        registry: &AffordanceRegistry,
        world: &World,
        outcome: &ActionResults,
    ) -> Result<(), EffectContractError> {
        let schema = registry.schema(self.action.affordance()).ok_or_else(|| {
            EffectContractError::UnknownAffordance(self.action.affordance().clone())
        })?;
        crate::perform::validate_results(schema, registry.state(), outcome, world.next_id())
            .map_err(|e| EffectContractError::InvalidResults(e.to_string()))?;
        self.verify_promises(registry, world, schema, outcome)
    }

    pub(crate) fn verify_promises(
        &self,
        registry: &AffordanceRegistry,
        world: &World,
        schema: &crate::schema::AffordanceSchema,
        outcome: &ActionResults,
    ) -> Result<(), EffectContractError> {
        if world.next_id() < self.identity_frontier.0 {
            return Err(EffectContractError::FrontierDecreased);
        }
        if let Some((entity, field)) =
            self.fixed
                .changed(registry.state(), world, self.identity_frontier)
        {
            return Err(EffectContractError::FixedInputChanged { entity, field });
        }
        let active = schema
            .contract()
            .resolution(outcome.outcome())
            .expect("validated outcome");
        let mut created = HashMap::new();
        for (index, effect) in active.effects().enumerate() {
            match effect {
                Effect::Create { result } => {
                    let entity = entity_value(
                        registry,
                        schema,
                        &self.action,
                        outcome,
                        &Term::Result(result.clone()),
                    )?;
                    if !world.contains(entity)
                        || entity < self.identity_frontier
                        || created
                            .insert(entity, result)
                            .is_some_and(|other| other != result)
                    {
                        return Err(EffectContractError::EffectNotSatisfied {
                            index,
                            effect: effect.clone(),
                        });
                    }
                }
                Effect::ShiftGauge { .. } => {
                    self.verify_gauge(registry, world, outcome, index, effect)?
                }
                Effect::SetGauge { entity, gauge, .. } | Effect::ClearGauge { entity, gauge } => {
                    let subject = entity_value(registry, schema, &self.action, outcome, entity)?;
                    let expected = match effect {
                        Effect::SetGauge { value, .. } => Some(value),
                        _ => None,
                    };
                    if registry.state().read_gauge(gauge, world, subject)?.as_ref() != expected {
                        return Err(EffectContractError::EffectNotSatisfied {
                            index,
                            effect: effect.clone(),
                        });
                    }
                }
                Effect::SetLocus { entity, locus } => {
                    let expected = entity_value(registry, schema, &self.action, outcome, locus)?;
                    self.verify_condition(
                        registry,
                        world,
                        outcome,
                        index,
                        effect,
                        Condition::LocusOf {
                            entity: entity.clone(),
                            locus: OptionalEntity::Is(locus.clone()),
                        },
                    )?;
                    let root = entity_value(registry, schema, &self.action, outcome, entity)?;
                    self.verify_descendant_loci(world, index, root, Some(expected))?;
                }
                Effect::ClearLocus { entity } => {
                    self.verify_condition(
                        registry,
                        world,
                        outcome,
                        index,
                        effect,
                        Condition::LocusOf {
                            entity: entity.clone(),
                            locus: OptionalEntity::IsUnset,
                        },
                    )?;
                    let root = entity_value(registry, schema, &self.action, outcome, entity)?;
                    self.verify_descendant_loci(world, index, root, None)?;
                }
                _ => {
                    let condition = categorical_condition(effect);
                    self.verify_condition(registry, world, outcome, index, effect, condition)?;
                }
            }
        }
        Ok(())
    }

    fn verify_condition(
        &self,
        registry: &AffordanceRegistry,
        world: &World,
        outcome: &ActionResults,
        index: usize,
        effect: &Effect,
        condition: Condition,
    ) -> Result<(), EffectContractError> {
        let schema = registry
            .schema(self.action.affordance())
            .expect("capture established the schema");
        let formula = Formula::all(vec![condition]);
        if registry
            .state()
            .evaluate(&formula, schema, &self.action, Some(outcome), world)?
        {
            Ok(())
        } else {
            Err(EffectContractError::EffectNotSatisfied {
                index,
                effect: effect.clone(),
            })
        }
    }

    fn verify_gauge(
        &self,
        registry: &AffordanceRegistry,
        world: &World,
        outcome: &ActionResults,
        index: usize,
        effect: &Effect,
    ) -> Result<(), EffectContractError> {
        let Effect::ShiftGauge {
            entity,
            gauge,
            direction,
        } = effect
        else {
            unreachable!("only gauge effects need before readings")
        };
        let schema = registry
            .schema(self.action.affordance())
            .expect("registered action");
        let entity = entity_value(registry, schema, &self.action, outcome, entity)?;
        let before = self
            .gauges
            .get(&(gauge.clone(), entity))
            .cloned()
            .transpose()?
            .flatten()
            .ok_or_else(|| EffectContractError::GaugeUnreadable {
                index,
                entity,
                gauge: gauge.clone(),
                phase: "before execution",
            })?;
        let after = registry
            .state()
            .read_rank(gauge, world, entity)?
            .ok_or_else(|| EffectContractError::GaugeUnreadable {
                index,
                entity,
                gauge: gauge.clone(),
                phase: "after execution",
            })?;
        let satisfied = match direction {
            GaugeDirection::Up => after > before,
            GaugeDirection::Down => after < before,
        };
        if satisfied {
            Ok(())
        } else {
            Err(EffectContractError::GaugeDirectionNotSatisfied {
                index,
                entity,
                gauge: gauge.clone(),
                direction: *direction,
                before,
                after,
            })
        }
    }

    fn verify_descendant_loci(
        &self,
        world: &World,
        index: usize,
        root: EntityId,
        expected: Option<EntityId>,
    ) -> Result<(), EffectContractError> {
        if world.has::<Locus>(root) {
            return Ok(());
        }
        let mut mismatch = None;
        world.walk_descendants::<Containment>(root, |descendant| {
            let actual = world.enclosing_locus(descendant);
            if actual != expected {
                mismatch = Some((descendant, actual));
                Walk::Stop
            } else if world.has::<Locus>(descendant) {
                Walk::Prune
            } else {
                Walk::Descend
            }
        });
        match mismatch {
            None => Ok(()),
            Some((descendant, actual)) => Err(EffectContractError::DescendantLocusNotSatisfied {
                index,
                root,
                descendant,
                expected,
                actual,
            }),
        }
    }
}

fn entity_value(
    registry: &AffordanceRegistry,
    schema: &crate::schema::AffordanceSchema,
    action: &Action,
    outcome: &ActionResults,
    term: &Term,
) -> Result<EntityId, EffectContractError> {
    let value = registry
        .state()
        .resolve_ground_term(term, schema, action, Some(outcome))?;
    value.as_entity().ok_or_else(|| {
        EffectContractError::Evaluation(EvaluationError::ExpectedEntity(value.sort()))
    })
}

fn categorical_condition(effect: &Effect) -> Condition {
    match effect {
        Effect::SetRelation {
            source,
            relation,
            target,
        } => Condition::RelationTarget {
            source: source.clone(),
            relation: relation.clone(),
            target: OptionalEntity::Is(target.clone()),
        },
        Effect::ClearRelation { source, relation } => Condition::RelationTarget {
            source: source.clone(),
            relation: relation.clone(),
            target: OptionalEntity::IsUnset,
        },
        Effect::SetComponent { entity, component } => Condition::ComponentPresent {
            entity: entity.clone(),
            component: component.clone(),
            present: true,
        },
        Effect::RemoveComponent { entity, component } => Condition::ComponentPresent {
            entity: entity.clone(),
            component: component.clone(),
            present: false,
        },
        Effect::Destroy { entity } => Condition::Exists {
            entity: entity.clone(),
            exists: false,
        },
        Effect::Create { .. }
        | Effect::SetLocus { .. }
        | Effect::ClearLocus { .. }
        | Effect::SetGauge { .. }
        | Effect::ClearGauge { .. }
        | Effect::ShiftGauge { .. } => {
            unreachable!("special effects are verified separately")
        }
    }
}

#[cfg(test)]
mod tests {
    use musce_core::EntityBuilder;

    use super::*;
    use crate::schema::{AffordanceSchema, Parameter, ParameterId, Resolution, Value, ValueSort};
    use crate::state::StateRegistry;
    use crate::{AffordanceRegistryBuilder, Gate, HandlerOutcome};

    #[derive(Clone, Copy)]
    enum CreateResult {
        Actor,
        Existing,
        Fresh,
        FreshDestroyed,
    }

    fn verify_create_effect(result_kind: CreateResult) -> Result<(), EffectContractError> {
        let mut world = World::new();
        let actor = world.spawn(EntityBuilder::new()).unwrap();
        let existing = world.spawn(EntityBuilder::new()).unwrap();
        let result = ParameterId::new("product").unwrap();
        let affordance = AffordanceId::new("make").unwrap();
        let schema = AffordanceSchema::guaranteed(
            affordance.clone(),
            "make",
            vec![Parameter::new(result.clone(), "product", ValueSort::Entity, None).unwrap()],
            Vec::new(),
            vec![Effect::Create { result }],
            Gate::Open,
            Resolution::Deterministic,
        );
        let mut builder = AffordanceRegistryBuilder::new(StateRegistry::new());
        builder
            .register(schema, |_ctx, _action| {
                HandlerOutcome::committed(ActionResults::empty())
            })
            .unwrap();
        let registry = builder.build(&world).unwrap();
        let action = Action::new(affordance, actor, Vec::new());
        let oracle = EffectOracle::capture(&registry, &world, &action).unwrap();
        let product = match result_kind {
            CreateResult::Actor => actor,
            CreateResult::Existing => existing,
            CreateResult::Fresh | CreateResult::FreshDestroyed => {
                let product = world.spawn(EntityBuilder::new()).unwrap();
                if matches!(result_kind, CreateResult::FreshDestroyed) {
                    world.despawn(product);
                }
                product
            }
        };
        let outcome = ActionResults::new(
            [(ParameterId::new("product").unwrap(), Value::Entity(product))].into(),
        );

        oracle.verify(&registry, &world, &outcome)
    }

    fn unsatisfied_create() -> Result<(), EffectContractError> {
        Err(EffectContractError::EffectNotSatisfied {
            index: 0,
            effect: Effect::Create {
                result: ParameterId::new("product").unwrap(),
            },
        })
    }

    #[test]
    fn create_rejects_actor_result() {
        assert_eq!(
            verify_create_effect(CreateResult::Actor),
            unsatisfied_create()
        );
    }

    #[test]
    fn create_rejects_unrelated_existing_result() {
        assert_eq!(
            verify_create_effect(CreateResult::Existing),
            unsatisfied_create()
        );
    }

    #[test]
    fn create_accepts_fresh_live_result() {
        verify_create_effect(CreateResult::Fresh).unwrap();
    }

    #[test]
    fn create_rejects_fresh_destroyed_result() {
        assert_eq!(
            verify_create_effect(CreateResult::FreshDestroyed),
            unsatisfied_create()
        );
    }

    #[test]
    fn create_results_must_be_pairwise_distinct() {
        for alias in [false, true] {
            let mut world = World::new();
            let actor = world.spawn(EntityBuilder::new()).unwrap();
            let affordance = AffordanceId::new("make_pair").unwrap();
            let results: Vec<_> = ["first", "second"]
                .into_iter()
                .map(|name| ParameterId::new(name).unwrap())
                .collect();
            let effects: Vec<_> = results
                .iter()
                .map(|result| Effect::Create {
                    result: result.clone(),
                })
                .collect();
            let parameters = results
                .iter()
                .map(|result| {
                    Parameter::new(result.clone(), result.as_str(), ValueSort::Entity, None)
                        .unwrap()
                })
                .collect::<Vec<_>>();
            let mut builder = AffordanceRegistryBuilder::new(StateRegistry::new());
            builder
                .register(
                    AffordanceSchema::guaranteed(
                        affordance.clone(),
                        "make pair",
                        parameters,
                        Vec::new(),
                        effects.clone(),
                        Gate::Open,
                        Resolution::Deterministic,
                    ),
                    |_ctx, _action| HandlerOutcome::committed(ActionResults::empty()),
                )
                .unwrap();
            let registry = builder.build(&world).unwrap();
            let action = Action::new(affordance, actor, Vec::new());
            let oracle = EffectOracle::capture(&registry, &world, &action).unwrap();
            let first = world.spawn(EntityBuilder::new()).unwrap();
            let second = if alias {
                first
            } else {
                world.spawn(EntityBuilder::new()).unwrap()
            };
            let outcome = ActionResults::new(
                [
                    (ParameterId::new("second").unwrap(), Value::Entity(second)),
                    (ParameterId::new("first").unwrap(), Value::Entity(first)),
                ]
                .into(),
            );
            let expected = if alias {
                Err(EffectContractError::EffectNotSatisfied {
                    index: 1,
                    effect: effects[1].clone(),
                })
            } else {
                Ok(())
            };
            assert_eq!(oracle.verify(&registry, &world, &outcome), expected);
        }
    }
}

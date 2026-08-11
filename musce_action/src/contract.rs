//! Test-time verification of the unconditional effects advertised by an
//! affordance schema.
//!
//! Capture happens before execution; verification happens after a committed
//! outcome. The oracle is deliberately separate from the performer: discovering
//! a contract violation after mutation cannot make that mutation atomic again.

use std::fmt;

use musce_core::{Containment, EntityId, Walk, World};

use crate::perform::AffordanceRegistry;
use crate::schema::{
    ActionOutcome, AffordanceId, Condition, Effect, Formula, GroundAction, OptionalEntity, Term,
};
use crate::state::EvaluationError;
use crate::{GaugeDirection, GaugeId};

/// A committed handler failed to establish one of its advertised effects.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EffectContractError {
    UnknownAffordance(AffordanceId),
    Evaluation(EvaluationError),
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
struct GaugeBefore {
    index: usize,
    entity: EntityId,
    gauge: GaugeId,
    direction: GaugeDirection,
    ordinal: usize,
}

/// A pre-execution snapshot sufficient to verify every advertised effect after
/// a successful commit.
#[derive(Clone, Debug)]
pub struct EffectOracle {
    action: GroundAction,
    effects: Box<[Effect]>,
    gauges: Box<[GaugeBefore]>,
}

impl EffectOracle {
    pub fn capture(
        registry: &AffordanceRegistry,
        world: &World,
        action: &GroundAction,
    ) -> Result<Self, EffectContractError> {
        let schema = registry
            .schema(action.affordance())
            .ok_or_else(|| EffectContractError::UnknownAffordance(action.affordance().clone()))?;
        let mut gauges = Vec::new();
        for (index, effect) in schema.effects().iter().enumerate() {
            let Effect::ShiftGauge {
                entity,
                gauge,
                direction,
            } = effect
            else {
                continue;
            };
            let value = registry
                .state()
                .resolve_ground_term(entity, schema, action, None)?;
            let entity = value.as_entity().ok_or_else(|| {
                EffectContractError::Evaluation(EvaluationError::ExpectedEntity(value.sort()))
            })?;
            let reading = registry
                .state()
                .read_gauge(gauge, world, entity)?
                .ok_or_else(|| EffectContractError::GaugeUnreadable {
                    index,
                    entity,
                    gauge: gauge.clone(),
                    phase: "before execution",
                })?;
            gauges.push(GaugeBefore {
                index,
                entity,
                gauge: gauge.clone(),
                direction: *direction,
                ordinal: reading.ordinal(),
            });
        }
        Ok(Self {
            action: action.clone(),
            effects: schema.effects().into(),
            gauges: gauges.into_boxed_slice(),
        })
    }

    pub fn verify(
        &self,
        registry: &AffordanceRegistry,
        world: &World,
        outcome: &ActionOutcome,
    ) -> Result<(), EffectContractError> {
        let schema = registry.schema(self.action.affordance()).ok_or_else(|| {
            EffectContractError::UnknownAffordance(self.action.affordance().clone())
        })?;
        for (index, effect) in self.effects.iter().enumerate() {
            match effect {
                Effect::ShiftGauge { .. } => self.verify_gauge(registry, world, index)?,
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
        outcome: &ActionOutcome,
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
        index: usize,
    ) -> Result<(), EffectContractError> {
        let before = self
            .gauges
            .iter()
            .find(|snapshot| snapshot.index == index)
            .expect("capture snapshots every gauge effect");
        let after = registry
            .state()
            .read_gauge(&before.gauge, world, before.entity)?
            .ok_or_else(|| EffectContractError::GaugeUnreadable {
                index,
                entity: before.entity,
                gauge: before.gauge.clone(),
                phase: "after execution",
            })?
            .ordinal();
        let satisfied = match before.direction {
            GaugeDirection::Up => after > before.ordinal,
            GaugeDirection::Down => after < before.ordinal,
        };
        if satisfied {
            Ok(())
        } else {
            Err(EffectContractError::GaugeDirectionNotSatisfied {
                index,
                entity: before.entity,
                gauge: before.gauge.clone(),
                direction: before.direction,
                before: before.ordinal,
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
        let mut mismatch = None;
        world.walk_descendants::<Containment>(root, |descendant| {
            let actual = world.enclosing_locus(descendant);
            if actual == expected {
                Walk::Descend
            } else {
                mismatch = Some((descendant, actual));
                Walk::Stop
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
    action: &GroundAction,
    outcome: &ActionOutcome,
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
        Effect::Create { result } => Condition::Exists {
            entity: Term::Result(result.clone()),
            exists: true,
        },
        Effect::Destroy { entity } => Condition::Exists {
            entity: entity.clone(),
            exists: false,
        },
        Effect::SetLocus { .. } | Effect::ClearLocus { .. } | Effect::ShiftGauge { .. } => {
            unreachable!("special effects are verified separately")
        }
    }
}

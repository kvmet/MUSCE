use std::collections::HashMap;

use musce_core::{Containment, Locus, NamedComponent, Relation};

use super::*;

mod locus;
use locus::{conjoin, locus_predecessors, structural_condition, structural_effect};

#[derive(Clone, Debug, PartialEq, Eq)]
enum GroundedEffect {
    Relation {
        source: EntityId,
        relation: musce_action::schema::RelationId,
        target: Option<EntityId>,
    },
    Component {
        entity: EntityId,
        component: musce_action::schema::ComponentId,
        present: bool,
    },
    Locus {
        root: EntityId,
        locus: Option<EntityId>,
    },
    Gauge {
        entity: EntityId,
        gauge: musce_action::GaugeId,
        direction: GaugeDirection,
    },
    Existence {
        entity: EntityId,
        exists: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Impact {
    None,
    Achieves,
    Replace(Condition),
    Conflicts,
}

pub(super) fn regress_assignments(
    conditions: &[Condition],
    selected: usize,
    schema: &AffordanceSchema,
    bindings: &HashMap<ParameterId, Value>,
    search: Search<'_>,
    budget: &mut SearchBudget,
) -> Vec<Vec<Condition>> {
    let Some(effects) = schema
        .effects()
        .iter()
        .map(|effect| ground_effect(effect, bindings, search.actor))
        .collect::<Option<Vec<_>>>()
    else {
        return Vec::new();
    };
    if !compatible_effects(&effects) {
        return Vec::new();
    }
    let structural = effects.iter().any(structural_effect);
    let guarantees: Vec<_> = effects
        .iter()
        .filter_map(|effect| match effect {
            GroundedEffect::Locus { root, locus } => Some(Condition::LocusOf {
                entity: Term::Constant(Value::Entity(*root)),
                locus: locus.map_or(OptionalEntity::IsUnset, |entity| {
                    OptionalEntity::Is(Term::Constant(Value::Entity(entity)))
                }),
            }),
            _ => None,
        })
        .collect();
    if effects
        .iter()
        .any(|effect| matches!(effect, GroundedEffect::Existence { exists: false, .. }))
        && (conditions.iter().any(structural_condition) || !guarantees.is_empty())
    {
        return Vec::new();
    }

    let mut branches = vec![Vec::new()];
    for (index, condition) in conditions.iter().chain(&guarantees).enumerate() {
        let condition = normalize_actor(condition.clone(), search.actor);
        let witnesses = if let Condition::LocusOf { entity, locus } = &condition
            && (structural || !guarantees.is_empty())
        {
            let Some(entity) = condition_entity(entity, search.actor) else {
                return Vec::new();
            };
            locus_predecessors(entity, locus, &effects, search, budget)
        } else {
            let impact = assignment_impact(&condition, &effects, search);
            if index == selected && impact == Impact::None {
                return Vec::new();
            }
            match impact {
                Impact::None => vec![vec![condition]],
                Impact::Achieves => vec![vec![]],
                Impact::Replace(replacement) => vec![vec![replacement]],
                Impact::Conflicts => return Vec::new(),
            }
        };
        branches = conjoin(&branches, &witnesses, budget);
        if branches.is_empty() {
            break;
        }
    }
    branches
}

fn assignment_impact(
    condition: &Condition,
    effects: &[GroundedEffect],
    search: Search<'_>,
) -> Impact {
    effects
        .iter()
        .try_fold(Impact::None, |impact, effect| {
            combine_impacts(impact, effect_impact(effect, condition, search))
        })
        .unwrap_or(Impact::Conflicts)
}

fn combine_impacts(left: Impact, right: Impact) -> Option<Impact> {
    match (left, right) {
        (Impact::Conflicts, _) | (_, Impact::Conflicts) => None,
        (Impact::None, impact) | (impact, Impact::None) => Some(impact),
        (Impact::Achieves, Impact::Achieves) => Some(Impact::Achieves),
        (Impact::Replace(left), Impact::Replace(right)) if left == right => {
            Some(Impact::Replace(left))
        }
        _ => None,
    }
}

fn ground_effect(
    effect: &Effect,
    bindings: &HashMap<ParameterId, Value>,
    actor: EntityId,
) -> Option<GroundedEffect> {
    Some(match effect {
        Effect::SetRelation {
            source,
            relation,
            target,
        } => GroundedEffect::Relation {
            source: ground_entity(source, bindings, actor)?,
            relation: relation.clone(),
            target: Some(ground_entity(target, bindings, actor)?),
        },
        Effect::ClearRelation { source, relation } => GroundedEffect::Relation {
            source: ground_entity(source, bindings, actor)?,
            relation: relation.clone(),
            target: None,
        },
        Effect::SetComponent { entity, component } => GroundedEffect::Component {
            entity: ground_entity(entity, bindings, actor)?,
            component: component.clone(),
            present: true,
        },
        Effect::RemoveComponent { entity, component } => GroundedEffect::Component {
            entity: ground_entity(entity, bindings, actor)?,
            component: component.clone(),
            present: false,
        },
        Effect::SetLocus { entity, locus } => GroundedEffect::Locus {
            root: ground_entity(entity, bindings, actor)?,
            locus: Some(ground_entity(locus, bindings, actor)?),
        },
        Effect::ClearLocus { entity } => GroundedEffect::Locus {
            root: ground_entity(entity, bindings, actor)?,
            locus: None,
        },
        Effect::ShiftGauge {
            entity,
            gauge,
            direction,
        } => GroundedEffect::Gauge {
            entity: ground_entity(entity, bindings, actor)?,
            gauge: gauge.clone(),
            direction: *direction,
        },
        Effect::Destroy { entity } => GroundedEffect::Existence {
            entity: ground_entity(entity, bindings, actor)?,
            exists: false,
        },
        Effect::Create { .. } => return None,
    })
}

fn ground_entity(
    term: &Term,
    bindings: &HashMap<ParameterId, Value>,
    actor: EntityId,
) -> Option<EntityId> {
    let value = match term {
        Term::Actor => Value::Entity(actor),
        Term::Input(id) => bindings.get(id)?.clone(),
        Term::Constant(value) => value.clone(),
        Term::Result(_) | Term::Local(_) => return None,
    };
    match value {
        Value::Entity(entity) => Some(entity),
        Value::Text(_) | Value::Symbol(_) => None,
    }
}

fn compatible_effects(effects: &[GroundedEffect]) -> bool {
    for (index, left) in effects.iter().enumerate() {
        for right in &effects[index + 1..] {
            let compatible = match (left, right) {
                (
                    GroundedEffect::Relation {
                        source: left_source,
                        relation: left_relation,
                        target: left_target,
                    },
                    GroundedEffect::Relation {
                        source: right_source,
                        relation: right_relation,
                        target: right_target,
                    },
                ) if left_source == right_source && left_relation == right_relation => {
                    left_target == right_target
                }
                (
                    GroundedEffect::Component {
                        entity: left_entity,
                        component: left_component,
                        present: left_present,
                    },
                    GroundedEffect::Component {
                        entity: right_entity,
                        component: right_component,
                        present: right_present,
                    },
                ) if left_entity == right_entity && left_component == right_component => {
                    left_present == right_present
                }
                (
                    GroundedEffect::Gauge {
                        entity: left_entity,
                        gauge: left_gauge,
                        direction: left_direction,
                    },
                    GroundedEffect::Gauge {
                        entity: right_entity,
                        gauge: right_gauge,
                        direction: right_direction,
                    },
                ) if left_entity == right_entity && left_gauge == right_gauge => {
                    left_direction == right_direction
                }
                (
                    GroundedEffect::Existence {
                        entity: left_entity,
                        exists: left_exists,
                    },
                    GroundedEffect::Existence {
                        entity: right_entity,
                        exists: right_exists,
                    },
                ) if left_entity == right_entity => left_exists == right_exists,
                (
                    GroundedEffect::Locus {
                        root: left_root,
                        locus: left_locus,
                    },
                    GroundedEffect::Locus {
                        root: right_root,
                        locus: right_locus,
                    },
                ) if left_root == right_root => left_locus == right_locus,
                _ => true,
            };
            if !compatible {
                return false;
            }
        }
    }
    true
}

fn effect_impact(effect: &GroundedEffect, condition: &Condition, search: Search<'_>) -> Impact {
    match (effect, condition) {
        (
            GroundedEffect::Relation {
                source,
                relation,
                target,
            },
            Condition::RelationTarget {
                source: wanted_source,
                relation: wanted_relation,
                target: wanted_target,
            },
        ) if Some(*source) == condition_entity(wanted_source, search.actor)
            && relation == wanted_relation =>
        {
            optional_impact(*target, wanted_target, search.actor)
        }
        (
            GroundedEffect::Component {
                entity,
                component,
                present,
            },
            Condition::ComponentPresent {
                entity: wanted,
                component: wanted_component,
                present: wanted_present,
            },
        ) if Some(*entity) == condition_entity(wanted, search.actor)
            && component == wanted_component =>
        {
            if present == wanted_present {
                Impact::Achieves
            } else {
                Impact::Conflicts
            }
        }
        (
            GroundedEffect::Gauge {
                entity,
                gauge,
                direction,
            },
            Condition::GaugeAtLeast {
                entity: wanted,
                gauge: wanted_gauge,
                region,
            },
        ) if Some(*entity) == condition_entity(wanted, search.actor) && gauge == wanted_gauge => {
            gauge_impact(true, gauge, region, *direction, wanted.clone(), search)
        }
        (
            GroundedEffect::Gauge {
                entity,
                gauge,
                direction,
            },
            Condition::GaugeAtMost {
                entity: wanted,
                gauge: wanted_gauge,
                region,
            },
        ) if Some(*entity) == condition_entity(wanted, search.actor) && gauge == wanted_gauge => {
            gauge_impact(false, gauge, region, *direction, wanted.clone(), search)
        }
        (
            GroundedEffect::Existence { entity, exists },
            Condition::Exists {
                entity: wanted,
                exists: wanted_exists,
            },
        ) if Some(*entity) == condition_entity(wanted, search.actor) => {
            if exists == wanted_exists {
                Impact::Achieves
            } else {
                Impact::Conflicts
            }
        }
        _ => Impact::None,
    }
}

fn condition_entity(term: &Term, actor: EntityId) -> Option<EntityId> {
    match term {
        Term::Actor => Some(actor),
        Term::Constant(Value::Entity(entity)) => Some(*entity),
        Term::Input(_) | Term::Result(_) | Term::Local(_) | Term::Constant(_) => None,
    }
}

fn optional_impact(actual: Option<EntityId>, wanted: &OptionalEntity, actor: EntityId) -> Impact {
    let satisfied = match wanted {
        OptionalEntity::Is(term) => actual == condition_entity(term, actor),
        OptionalEntity::IsUnset => actual.is_none(),
        OptionalEntity::IsNot(term) => actual != condition_entity(term, actor),
    };
    if satisfied {
        Impact::Achieves
    } else {
        Impact::Conflicts
    }
}

fn gauge_impact(
    at_least: bool,
    gauge: &musce_action::GaugeId,
    region: &musce_action::schema::GaugeRegionId,
    direction: GaugeDirection,
    entity: Term,
    search: Search<'_>,
) -> Impact {
    let state = search.registry.state();
    let Ok(ordinal) = state.gauge_region_ordinal(gauge, region) else {
        return Impact::Conflicts;
    };
    let predecessor = match direction {
        GaugeDirection::Up if ordinal > 0 => ordinal - 1,
        GaugeDirection::Down if ordinal < usize::MAX => ordinal + 1,
        GaugeDirection::Up if at_least => return Impact::Achieves,
        GaugeDirection::Down if !at_least => return Impact::Achieves,
        GaugeDirection::Up | GaugeDirection::Down => return Impact::Conflicts,
    };
    let Ok(Some(region)) = state.gauge_region_at(gauge, predecessor) else {
        return if !at_least && direction == GaugeDirection::Down {
            Impact::Achieves
        } else {
            Impact::Conflicts
        };
    };
    Impact::Replace(if at_least {
        Condition::GaugeAtLeast {
            entity,
            gauge: gauge.clone(),
            region: region.id().clone(),
        }
    } else {
        Condition::GaugeAtMost {
            entity,
            gauge: gauge.clone(),
            region: region.id().clone(),
        }
    })
}

use std::collections::{HashMap, HashSet};

use musce_core::{Containment, Relation};

use super::*;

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
    Witnesses(Vec<Vec<Condition>>),
    Conflicts,
}

pub(super) fn regress_assignments(
    conditions: &[Condition],
    selected: usize,
    schema: &AffordanceSchema,
    bindings: &HashMap<ParameterId, Value>,
    search: Search<'_>,
) -> Vec<Vec<Condition>> {
    let Some(effects) = schema
        .effects()
        .iter()
        .map(|effect| ground_effect(effect, bindings, search.actor))
        .collect::<Option<Vec<_>>>()
    else {
        return Vec::new();
    };
    if !compatible_effects(&effects, search) {
        return Vec::new();
    }

    let mut branches = vec![Vec::new()];
    for (index, condition) in conditions.iter().enumerate() {
        let mut impact = Impact::None;
        for effect in &effects {
            let Some(combined) =
                combine_impacts(impact, effect_impact(effect, condition, &effects, search))
            else {
                return Vec::new();
            };
            impact = combined;
        }
        if index == selected && impact == Impact::None {
            return Vec::new();
        }
        match impact {
            Impact::None => append_to_all(&mut branches, condition.clone()),
            Impact::Achieves => {}
            Impact::Replace(replacement) => append_to_all(&mut branches, replacement),
            Impact::Witnesses(witnesses) => {
                branches = branches
                    .into_iter()
                    .flat_map(|branch| {
                        witnesses.iter().map(move |witness| {
                            let mut branch = branch.clone();
                            for condition in witness {
                                if !branch.contains(condition) {
                                    branch.push(condition.clone());
                                }
                            }
                            branch
                        })
                    })
                    .collect();
            }
            Impact::Conflicts => return Vec::new(),
        }
    }
    branches
}

fn append_to_all(branches: &mut [Vec<Condition>], condition: Condition) {
    for branch in branches {
        if !branch.contains(&condition) {
            branch.push(condition.clone());
        }
    }
}

fn combine_impacts(left: Impact, right: Impact) -> Option<Impact> {
    match (left, right) {
        (Impact::Conflicts, _) | (_, Impact::Conflicts) => None,
        (Impact::None, impact) | (impact, Impact::None) => Some(impact),
        (Impact::Achieves, Impact::Achieves) => Some(Impact::Achieves),
        (Impact::Replace(left), Impact::Replace(right)) if left == right => {
            Some(Impact::Replace(left))
        }
        (Impact::Witnesses(left), Impact::Witnesses(right)) if left == right => {
            Some(Impact::Witnesses(left))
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

fn compatible_effects(effects: &[GroundedEffect], search: Search<'_>) -> bool {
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
                ) if post_descendant(*left_root, *right_root, effects, search)
                    || post_descendant(*right_root, *left_root, effects, search) =>
                {
                    left_locus == right_locus
                }
                _ => true,
            };
            if !compatible {
                return false;
            }
        }
    }
    true
}

fn effect_impact(
    effect: &GroundedEffect,
    condition: &Condition,
    effects: &[GroundedEffect],
    search: Search<'_>,
) -> Impact {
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
            GroundedEffect::Locus { root, locus },
            Condition::LocusOf {
                entity: wanted,
                locus: wanted_locus,
            },
        ) if condition_entity(wanted, search.actor).is_some() => {
            let wanted = condition_entity(wanted, search.actor)
                .expect("the match guard proved the locus entity is ground");
            match optional_impact(*locus, wanted_locus, search.actor) {
                Impact::Achieves if post_descendant(wanted, *root, effects, search) => {
                    Impact::Achieves
                }
                Impact::Achieves => Impact::Witnesses(containment_witnesses(wanted, *root, search)),
                impact => impact,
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

fn containment_witnesses(
    entity: EntityId,
    root: EntityId,
    search: Search<'_>,
) -> Vec<Vec<Condition>> {
    const MAX_WITNESSES: usize = 128;

    fn edge(source: EntityId, target: EntityId) -> Condition {
        Condition::RelationTarget {
            source: Term::Constant(Value::Entity(source)),
            relation: musce_action::schema::RelationId::new(Containment::TARGET_TAG)
                .expect("the containment tag is a valid relation id"),
            target: OptionalEntity::Is(Term::Constant(Value::Entity(target))),
        }
    }

    fn visit(
        current: EntityId,
        root: EntityId,
        candidates: &[EntityId],
        path: &mut Vec<Condition>,
        visited: &mut HashSet<EntityId>,
        out: &mut Vec<Vec<Condition>>,
    ) {
        if out.len() >= MAX_WITNESSES || path.len() >= MAX_DEPTH {
            return;
        }
        let mut direct = path.clone();
        direct.push(edge(current, root));
        out.push(direct);
        if path.len() + 1 >= MAX_DEPTH {
            return;
        }
        for middle in candidates {
            if *middle == root || !visited.insert(*middle) {
                continue;
            }
            path.push(edge(current, *middle));
            visit(*middle, root, candidates, path, visited, out);
            path.pop();
            visited.remove(middle);
            if out.len() >= MAX_WITNESSES {
                return;
            }
        }
    }

    if entity == root {
        return vec![Vec::new()];
    }
    let mut candidates = search.known.to_vec();
    candidates.push(search.actor);
    candidates.sort();
    candidates.dedup();
    candidates.retain(|candidate| *candidate != entity);
    let mut visited = HashSet::from([entity]);
    let mut out = Vec::new();
    visit(
        entity,
        root,
        &candidates,
        &mut Vec::new(),
        &mut visited,
        &mut out,
    );
    out.sort_by_key(Vec::len);
    out.dedup();
    out
}

fn post_descendant(
    entity: EntityId,
    root: EntityId,
    effects: &[GroundedEffect],
    search: Search<'_>,
) -> bool {
    if entity == root {
        return true;
    }
    let containment = musce_action::schema::RelationId::new(Containment::TARGET_TAG)
        .expect("the containment tag is a valid relation id");
    let mut current = entity;
    let mut seen = HashSet::new();
    while seen.insert(current) {
        let parent = effects.iter().find_map(|effect| match effect {
            GroundedEffect::Relation {
                source,
                relation,
                target,
            } if *source == current && *relation == containment => Some(*target),
            _ => None,
        });
        let parent = match parent {
            Some(parent) => parent,
            None => search.world.container_of(current),
        };
        let Some(parent) = parent else {
            return false;
        };
        if parent == root {
            return true;
        }
        current = parent;
    }
    false
}

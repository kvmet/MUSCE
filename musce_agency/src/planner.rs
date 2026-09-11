//! Bounded backward regression over canonical affordance schemas.

use std::collections::HashMap;

use musce_action::schema::{
    AffordanceId, AffordanceSchema, Condition, Effect, Formula, GroundAction, LocalId,
    OptionalEntity, ParameterId, Resolution, Term, Value, ValueSort,
};
use musce_action::{AffordanceRegistry, EffectKind, Gate, GaugeDirection};
use musce_core::{EntityId, World};

use crate::{Cost, CostModel};

mod regression;
use regression::regress_assignments;

/// One executable plan beat. Canonical ground actions are used directly so no
/// planner-only frame or app lowering step can drift from execution.
pub type Step = GroundAction;

/// A transient ordered action sequence.
pub type Plan = Vec<Step>;

const MAX_DEPTH: usize = 8;
const MAX_SETTLED: usize = 10_000;

#[derive(Default)]
struct SearchBudget {
    settled: usize,
    hit_depth: bool,
    hit_settled: bool,
    hit_witness: bool,
}

/// A planner retains only cost policy. Registry and world are per-query borrows,
/// allowing a caller to release them before executing the returned action.
pub struct Planner<'a> {
    cost: &'a dyn CostModel,
}

impl<'a> Planner<'a> {
    pub fn new(cost: &'a dyn CostModel) -> Self {
        Self { cost }
    }

    pub fn plan(
        &self,
        registry: &AffordanceRegistry,
        actor: EntityId,
        goal: &Formula,
        known: &[EntityId],
        world: &World,
    ) -> Option<Plan> {
        self.plan_excluding(registry, actor, goal, known, world, &[])
    }

    pub fn plan_excluding(
        &self,
        registry: &AffordanceRegistry,
        actor: EntityId,
        goal: &Formula,
        known: &[EntityId],
        world: &World,
        excluded: &[Step],
    ) -> Option<Plan> {
        let mut budget = SearchBudget::default();
        let plan = ground_goals(goal, known)
            .into_iter()
            .filter_map(|conditions| {
                let mut visited = HashMap::new();
                regress(
                    Search {
                        registry,
                        actor,
                        known,
                        world,
                        excluded,
                        cost: self.cost,
                    },
                    conditions,
                    Vec::new(),
                    0,
                    &mut budget,
                    &mut visited,
                )
            })
            .min_by_key(|(cost, _)| *cost)
            .map(|(_, plan)| plan);
        if budget.hit_depth || budget.hit_settled || budget.hit_witness {
            tracing::warn!(
                actor = ?actor,
                hit_depth = budget.hit_depth,
                hit_settled = budget.hit_settled,
                hit_witness = budget.hit_witness,
                max_depth = MAX_DEPTH,
                max_settled = MAX_SETTLED,
                "planner search hit a configured bound; None may mean exhaustion rather than an unreachable goal"
            );
        }
        plan
    }

    pub fn goal_holds(
        &self,
        registry: &AffordanceRegistry,
        actor: EntityId,
        goal: &Formula,
        known: &[EntityId],
        world: &World,
    ) -> bool {
        ground_goals(goal, known).into_iter().any(|conditions| {
            conditions
                .iter()
                .all(|condition| holds(registry, actor, condition, world))
        })
    }
}

#[derive(Clone, Copy)]
struct Search<'a> {
    registry: &'a AffordanceRegistry,
    actor: EntityId,
    known: &'a [EntityId],
    world: &'a World,
    excluded: &'a [Step],
    cost: &'a dyn CostModel,
}

#[allow(clippy::too_many_arguments)]
fn regress(
    search: Search<'_>,
    conditions: Vec<Condition>,
    plan: Plan,
    cost: Cost,
    budget: &mut SearchBudget,
    visited: &mut HashMap<Vec<Condition>, Cost>,
) -> Option<(Cost, Plan)> {
    if plan.len() > MAX_DEPTH {
        budget.hit_depth = true;
        return None;
    }
    if budget.settled >= MAX_SETTLED {
        budget.hit_settled = true;
        return None;
    }
    if visited
        .get(&conditions)
        .is_some_and(|settled_cost| *settled_cost <= cost)
    {
        return None;
    }
    visited.insert(conditions.clone(), cost);
    budget.settled += 1;

    let Some((at, goal)) = conditions
        .iter()
        .enumerate()
        .find(|(_, condition)| !holds(search.registry, search.actor, condition, search.world))
    else {
        return Some((cost, plan));
    };

    let kind = effect_kind(goal)?;
    let mut best = None;
    for id in search.registry.affordances_affecting(&kind) {
        let schema = search
            .registry
            .schema(id)
            .expect("the reverse effect index contains only registered schemas");
        if schema.resolution() == Resolution::Opaque {
            continue;
        }
        for effect in schema.effects() {
            let Some(seed) = match_effect(effect, goal, search) else {
                continue;
            };
            for grounding in ground_inputs(schema, seed, &conditions, search) {
                let action = GroundAction::new(
                    schema.id().clone(),
                    search.actor,
                    input_values(schema, &grounding),
                );
                if search.excluded.contains(&action) {
                    continue;
                }

                for mut next in
                    regress_assignments(&conditions, at, schema, &grounding, search, budget)
                {
                    let mut applicable = true;
                    for guard in schema.guards() {
                        if guard.formula().locals().is_empty() {
                            for condition in guard.formula().conditions() {
                                let Some(condition) =
                                    ground_condition(condition, schema, &grounding, search.actor)
                                else {
                                    applicable = false;
                                    break;
                                };
                                if !next.contains(&condition) {
                                    next.push(condition);
                                }
                            }
                        } else if !matches!(
                            search.registry.state().evaluate(
                                guard.formula(),
                                schema,
                                &action,
                                None,
                                search.world,
                            ),
                            Ok(true)
                        ) {
                            applicable = false;
                        }
                        if !applicable {
                            break;
                        }
                    }
                    if !applicable {
                        continue;
                    }

                    let mut next_plan = plan.clone();
                    next_plan.insert(0, action.clone());
                    let next_cost = cost.saturating_add(search.cost.cost(
                        search.actor,
                        schema,
                        &action,
                        search.world,
                    ));
                    if let Some(candidate) =
                        regress(search, next, next_plan, next_cost, budget, visited)
                        && best
                            .as_ref()
                            .is_none_or(|(best_cost, _)| candidate.0 < *best_cost)
                    {
                        best = Some(candidate);
                    }
                }
            }
        }
    }
    best
}

fn ground_goals(goal: &Formula, known: &[EntityId]) -> Vec<Vec<Condition>> {
    fn visit(
        at: usize,
        goal: &Formula,
        known: &[EntityId],
        bindings: &mut HashMap<LocalId, Value>,
        out: &mut Vec<Vec<Condition>>,
    ) {
        let Some(local) = goal.locals().get(at) else {
            let conditions = goal
                .conditions()
                .iter()
                .map(|condition| substitute_locals(condition, bindings))
                .collect::<Option<Vec<_>>>();
            if let Some(mut conditions) = conditions {
                // Existential witnesses must remain live in the goal state.
                for local in goal.locals() {
                    conditions.push(Condition::Exists {
                        entity: Term::Constant(bindings[local.id()].clone()),
                        exists: true,
                    });
                }
                out.push(conditions);
            }
            return;
        };
        if local.sort() != &ValueSort::Entity {
            return;
        }
        for candidate in known {
            bindings.insert(local.id().clone(), Value::Entity(*candidate));
            visit(at + 1, goal, known, bindings, out);
        }
        bindings.remove(local.id());
    }

    let mut out = Vec::new();
    visit(0, goal, known, &mut HashMap::new(), &mut out);
    out
}

fn substitute_locals(
    condition: &Condition,
    bindings: &HashMap<musce_action::schema::LocalId, Value>,
) -> Option<Condition> {
    map_condition(condition, &mut |term| match term {
        Term::Local(id) => bindings.get(id).cloned().map(Term::Constant),
        other => Some(other.clone()),
    })
}

fn holds(
    registry: &AffordanceRegistry,
    actor: EntityId,
    condition: &Condition,
    world: &World,
) -> bool {
    let schema = AffordanceSchema::new(
        AffordanceId::new("agency:goal").expect("static id"),
        "agency goal",
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Gate::Open,
        Resolution::Opaque,
    );
    let action = GroundAction::new(schema.id().clone(), actor, Vec::new());
    registry
        .state()
        .evaluate(
            &Formula::all(vec![condition.clone()]),
            &schema,
            &action,
            None,
            world,
        )
        .unwrap_or(false)
}

fn effect_kind(condition: &Condition) -> Option<EffectKind> {
    match condition {
        Condition::RelationTarget { relation, .. } => Some(EffectKind::Relation(relation.clone())),
        Condition::ComponentPresent { component, .. } => {
            Some(EffectKind::Component(component.clone()))
        }
        Condition::LocusOf { .. } => Some(EffectKind::Locus),
        Condition::GaugeAtLeast { gauge, .. } | Condition::GaugeAtMost { gauge, .. } => {
            Some(EffectKind::Gauge(gauge.clone()))
        }
        Condition::Exists { .. } => Some(EffectKind::Existence),
        Condition::Distinct { .. } => None,
    }
}

fn match_effect(
    effect: &Effect,
    goal: &Condition,
    search: Search<'_>,
) -> Option<HashMap<ParameterId, Value>> {
    let mut bindings = HashMap::new();
    let matched = match (effect, goal) {
        (
            Effect::SetRelation {
                source,
                relation,
                target,
            },
            Condition::RelationTarget {
                source: wanted_source,
                relation: wanted_relation,
                target: wanted_target,
            },
        ) if relation == wanted_relation => {
            unify(source, wanted_source, search.actor, &mut bindings)
                && match wanted_target {
                    OptionalEntity::Is(wanted_target) => {
                        unify(target, wanted_target, search.actor, &mut bindings)
                    }
                    OptionalEntity::IsNot(_) => true,
                    OptionalEntity::IsUnset => false,
                }
        }
        (
            Effect::ClearRelation { source, relation },
            Condition::RelationTarget {
                source: wanted_source,
                relation: wanted_relation,
                target: OptionalEntity::IsUnset,
            },
        ) if relation == wanted_relation => {
            unify(source, wanted_source, search.actor, &mut bindings)
        }
        (
            Effect::ClearRelation { source, relation },
            Condition::RelationTarget {
                source: wanted_source,
                relation: wanted_relation,
                target: OptionalEntity::IsNot(_),
            },
        ) if relation == wanted_relation => {
            unify(source, wanted_source, search.actor, &mut bindings)
        }
        (
            Effect::SetComponent { entity, component },
            Condition::ComponentPresent {
                entity: wanted,
                component: wanted_component,
                present: true,
            },
        ) if component == wanted_component => unify(entity, wanted, search.actor, &mut bindings),
        (
            Effect::RemoveComponent { entity, component },
            Condition::ComponentPresent {
                entity: wanted,
                component: wanted_component,
                present: false,
            },
        ) if component == wanted_component => unify(entity, wanted, search.actor, &mut bindings),
        (
            Effect::SetLocus { locus, .. },
            Condition::LocusOf {
                locus: OptionalEntity::Is(wanted_locus),
                ..
            },
        ) => unify(locus, wanted_locus, search.actor, &mut bindings),
        (
            Effect::SetLocus { .. },
            Condition::LocusOf {
                locus: OptionalEntity::IsNot(_),
                ..
            },
        ) => true,
        (
            Effect::ClearLocus { .. },
            Condition::LocusOf {
                locus: OptionalEntity::IsUnset,
                ..
            },
        ) => true,
        (
            Effect::ClearLocus { .. },
            Condition::LocusOf {
                locus: OptionalEntity::IsNot(_),
                ..
            },
        ) => true,
        (
            Effect::ShiftGauge {
                entity,
                gauge,
                direction: GaugeDirection::Up,
            },
            Condition::GaugeAtLeast {
                entity: wanted,
                gauge: wanted_gauge,
                ..
            },
        ) if gauge == wanted_gauge => unify(entity, wanted, search.actor, &mut bindings),
        (
            Effect::ShiftGauge {
                entity,
                gauge,
                direction: GaugeDirection::Down,
            },
            Condition::GaugeAtMost {
                entity: wanted,
                gauge: wanted_gauge,
                ..
            },
        ) if gauge == wanted_gauge => unify(entity, wanted, search.actor, &mut bindings),
        (
            Effect::Destroy { entity },
            Condition::Exists {
                entity: wanted,
                exists: false,
            },
        ) => unify(entity, wanted, search.actor, &mut bindings),
        _ => false,
    };
    matched.then_some(bindings)
}

fn unify(
    offered: &Term,
    wanted: &Term,
    actor: EntityId,
    bindings: &mut HashMap<ParameterId, Value>,
) -> bool {
    let Some(wanted) = ground_term(wanted, actor) else {
        return false;
    };
    match offered {
        Term::Actor => wanted == Value::Entity(actor),
        Term::Input(id) => match bindings.get(id) {
            Some(bound) => *bound == wanted,
            None => {
                bindings.insert(id.clone(), wanted);
                true
            }
        },
        Term::Constant(value) => *value == wanted,
        Term::Result(_) | Term::Local(_) => false,
    }
}

fn ground_inputs(
    schema: &AffordanceSchema,
    seed: HashMap<ParameterId, Value>,
    conditions: &[Condition],
    search: Search<'_>,
) -> Vec<HashMap<ParameterId, Value>> {
    fn visit(
        at: usize,
        inputs: &[&musce_action::schema::Parameter],
        candidates: &[Value],
        bindings: &mut HashMap<ParameterId, Value>,
        out: &mut Vec<HashMap<ParameterId, Value>>,
    ) {
        let Some(parameter) = inputs.get(at) else {
            out.push(bindings.clone());
            return;
        };
        if let Some(bound) = bindings.get(parameter.id()) {
            if bound.sort() == *parameter.sort() {
                visit(at + 1, inputs, candidates, bindings, out);
            }
            return;
        }
        for candidate in candidates
            .iter()
            .filter(|value| value.sort() == *parameter.sort())
        {
            bindings.insert(parameter.id().clone(), candidate.clone());
            visit(at + 1, inputs, candidates, bindings, out);
        }
        bindings.remove(parameter.id());
    }

    let mut entities: Vec<EntityId> = search.known.to_vec();
    for condition in conditions {
        collect_entities(condition, &mut entities);
    }
    entities.sort();
    entities.dedup();
    let candidates: Vec<Value> = entities.into_iter().map(Value::Entity).collect();
    let inputs: Vec<_> = schema.inputs().collect();
    let mut out = Vec::new();
    visit(0, &inputs, &candidates, &mut seed.clone(), &mut out);
    out
}

fn input_values(schema: &AffordanceSchema, bindings: &HashMap<ParameterId, Value>) -> Vec<Value> {
    let mut values = vec![Value::Entity(EntityId(0)); schema.inputs().count()];
    for parameter in schema.inputs() {
        values[parameter.slot() as usize] = bindings
            .get(parameter.id())
            .expect("ground_inputs binds every input")
            .clone();
    }
    values
}

fn ground_condition(
    condition: &Condition,
    schema: &AffordanceSchema,
    bindings: &HashMap<ParameterId, Value>,
    actor: EntityId,
) -> Option<Condition> {
    map_condition(condition, &mut |term| match term {
        Term::Actor => Some(Term::Actor),
        Term::Input(id) => bindings.get(id).cloned().map(Term::Constant),
        Term::Constant(value) => Some(Term::Constant(value.clone())),
        Term::Result(_) | Term::Local(_) => None,
    })
    .filter(|_| schema.inputs().all(|p| bindings.contains_key(p.id())))
    .map(|condition| normalize_actor(condition, actor))
}

fn normalize_actor(condition: Condition, actor: EntityId) -> Condition {
    map_condition(&condition, &mut |term| match term {
        Term::Actor => Some(Term::Constant(Value::Entity(actor))),
        other => Some(other.clone()),
    })
    .expect("normalization is total")
}

fn map_condition(
    condition: &Condition,
    term: &mut impl FnMut(&Term) -> Option<Term>,
) -> Option<Condition> {
    let optional = |value: &OptionalEntity, term: &mut dyn FnMut(&Term) -> Option<Term>| {
        Some(match value {
            OptionalEntity::Is(value) => OptionalEntity::Is(term(value)?),
            OptionalEntity::IsNot(value) => OptionalEntity::IsNot(term(value)?),
            OptionalEntity::IsUnset => OptionalEntity::IsUnset,
        })
    };
    Some(match condition {
        Condition::RelationTarget {
            source,
            relation,
            target,
        } => Condition::RelationTarget {
            source: term(source)?,
            relation: relation.clone(),
            target: optional(target, term)?,
        },
        Condition::ComponentPresent {
            entity,
            component,
            present,
        } => Condition::ComponentPresent {
            entity: term(entity)?,
            component: component.clone(),
            present: *present,
        },
        Condition::LocusOf { entity, locus } => Condition::LocusOf {
            entity: term(entity)?,
            locus: optional(locus, term)?,
        },
        Condition::GaugeAtLeast {
            entity,
            gauge,
            region,
        } => Condition::GaugeAtLeast {
            entity: term(entity)?,
            gauge: gauge.clone(),
            region: region.clone(),
        },
        Condition::GaugeAtMost {
            entity,
            gauge,
            region,
        } => Condition::GaugeAtMost {
            entity: term(entity)?,
            gauge: gauge.clone(),
            region: region.clone(),
        },
        Condition::Exists { entity, exists } => Condition::Exists {
            entity: term(entity)?,
            exists: *exists,
        },
        Condition::Distinct { left, right } => Condition::Distinct {
            left: term(left)?,
            right: term(right)?,
        },
    })
}

fn ground_term(term: &Term, actor: EntityId) -> Option<Value> {
    match term {
        Term::Actor => Some(Value::Entity(actor)),
        Term::Constant(value) => Some(value.clone()),
        Term::Input(_) | Term::Result(_) | Term::Local(_) => None,
    }
}

fn collect_entities(condition: &Condition, out: &mut Vec<EntityId>) {
    let mut collect = |term: &Term| {
        if let Term::Constant(Value::Entity(entity)) = term {
            out.push(*entity);
        }
    };
    match condition {
        Condition::RelationTarget { source, target, .. } => {
            collect(source);
            if let OptionalEntity::Is(value) | OptionalEntity::IsNot(value) = target {
                collect(value);
            }
        }
        Condition::ComponentPresent { entity, .. }
        | Condition::GaugeAtLeast { entity, .. }
        | Condition::GaugeAtMost { entity, .. }
        | Condition::Exists { entity, .. } => collect(entity),
        Condition::LocusOf { entity, locus } => {
            collect(entity);
            if let OptionalEntity::Is(value) | OptionalEntity::IsNot(value) = locus {
                collect(value);
            }
        }
        Condition::Distinct { left, right } => {
            collect(left);
            collect(right);
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod locus_tests;

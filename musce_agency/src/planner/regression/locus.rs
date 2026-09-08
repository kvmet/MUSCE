use std::collections::VecDeque;

use super::*;

const MAX_BRANCHES: usize = 128;
const MAX_PATH_EXPANSIONS: usize = 4096;

pub(super) fn structural_effect(effect: &GroundedEffect) -> bool {
    match effect {
        GroundedEffect::Relation { relation, .. } => relation.as_str() == Containment::TARGET_TAG,
        GroundedEffect::Component { component, .. } => component.as_str() == Locus::TAG,
        GroundedEffect::Locus { .. } => true,
        _ => false,
    }
}

pub(super) fn structural_condition(condition: &Condition) -> bool {
    match condition {
        Condition::RelationTarget { relation, .. } => relation.as_str() == Containment::TARGET_TAG,
        Condition::ComponentPresent { component, .. } => component.as_str() == Locus::TAG,
        Condition::LocusOf { .. } => true,
        _ => false,
    }
}

pub(super) fn locus_predecessors(
    entity: EntityId,
    wanted: &OptionalEntity,
    effects: &[GroundedEffect],
    search: Search<'_>,
    budget: &mut SearchBudget,
) -> Vec<Vec<Condition>> {
    let relation =
        musce_action::schema::RelationId::new(Containment::TARGET_TAG).expect("static id");
    let component = musce_action::schema::ComponentId::new(Locus::TAG).expect("static id");
    let mut candidates = search.known.to_vec();
    candidates.push(search.actor);
    candidates.push(entity);
    if let OptionalEntity::Is(term) | OptionalEntity::IsNot(term) = wanted
        && let Some(entity) = condition_entity(term, search.actor)
    {
        candidates.push(entity);
    }
    for effect in effects {
        match effect {
            GroundedEffect::Relation { source, target, .. } => {
                candidates.push(*source);
                candidates.extend(target);
            }
            GroundedEffect::Component { entity, .. } => candidates.push(*entity),
            GroundedEffect::Locus { root, locus } => {
                candidates.push(*root);
                candidates.extend(locus);
            }
            _ => {}
        }
    }
    candidates.sort();
    candidates.dedup();

    let mut queue = VecDeque::from([(entity, vec![entity], Vec::new())]);
    let mut out = Vec::new();
    let mut expansions = 0;
    while let Some((current, visited, predecessor)) = queue.pop_front() {
        let assigned = effects.iter().find_map(|effect| match effect {
            GroundedEffect::Relation {
                source,
                relation: kind,
                target,
            } if *source == current && *kind == relation => Some(*target),
            _ => None,
        });
        let parents = if let Some(parent) = assigned {
            vec![parent]
        } else {
            let mut parents = candidates.iter().copied().map(Some).collect::<Vec<_>>();
            parents.push(None);
            parents.sort_by_key(|parent| *parent != search.world.container_of(current));
            parents
        };
        for parent in parents {
            if parent.is_some_and(|parent| visited.contains(&parent)) {
                continue;
            }
            if expansions == MAX_PATH_EXPANSIONS || out.len() == MAX_BRANCHES {
                budget.hit_witness = true;
                return out;
            }
            expansions += 1;
            let mut next = predecessor.clone();
            let edge = Condition::RelationTarget {
                source: Term::Constant(Value::Entity(current)),
                relation: relation.clone(),
                target: parent.map_or(OptionalEntity::IsUnset, |parent| {
                    OptionalEntity::Is(Term::Constant(Value::Entity(parent)))
                }),
            };
            if !regress_atom(edge, &mut next, effects, search) {
                continue;
            }
            let Some(parent) = parent else {
                if optional_impact(None, wanted, search.actor) == Impact::Achieves
                    && !out.contains(&next)
                {
                    out.push(next);
                }
                continue;
            };
            let marker = |present| Condition::ComponentPresent {
                entity: Term::Constant(Value::Entity(parent)),
                component: component.clone(),
                present,
            };
            if optional_impact(Some(parent), wanted, search.actor) == Impact::Achieves {
                let mut terminal = next.clone();
                if regress_atom(marker(true), &mut terminal, effects, search)
                    && !out.contains(&terminal)
                {
                    out.push(terminal);
                }
            }
            if !regress_atom(marker(false), &mut next, effects, search) {
                continue;
            }
            if visited.len() == MAX_DEPTH {
                budget.hit_witness = true;
                continue;
            }
            let mut visited = visited.clone();
            visited.push(parent);
            queue.push_back((parent, visited, next));
        }
    }
    out
}

fn regress_atom(
    condition: Condition,
    predecessor: &mut Vec<Condition>,
    effects: &[GroundedEffect],
    search: Search<'_>,
) -> bool {
    match assignment_impact(&condition, effects, search) {
        Impact::Achieves => true,
        Impact::None => add_condition(predecessor, &condition),
        Impact::Conflicts | Impact::Replace(_) => false,
    }
}

pub(super) fn conjoin(
    branches: &[Vec<Condition>],
    witnesses: &[Vec<Condition>],
    budget: &mut SearchBudget,
) -> Vec<Vec<Condition>> {
    let mut out = Vec::new();
    for branch in branches {
        for witness in witnesses {
            let mut combined = branch.clone();
            if witness
                .iter()
                .all(|condition| add_condition(&mut combined, condition))
                && !out.contains(&combined)
            {
                if out.len() == MAX_BRANCHES {
                    budget.hit_witness = true;
                    return out;
                }
                out.push(combined);
            }
        }
    }
    out
}

fn add_condition(branch: &mut Vec<Condition>, condition: &Condition) -> bool {
    if branch.iter().any(|other| contradicts(other, condition)) {
        return false;
    }
    if !branch.contains(condition) {
        branch.push(condition.clone());
    }
    true
}

fn contradicts(left: &Condition, right: &Condition) -> bool {
    match (left, right) {
        (
            Condition::RelationTarget {
                source: a,
                relation: ak,
                target: av,
            },
            Condition::RelationTarget {
                source: b,
                relation: bk,
                target: bv,
            },
        ) if a == b && ak == bk => optional_conflict(av, bv),
        (
            Condition::ComponentPresent {
                entity: a,
                component: ak,
                present: av,
            },
            Condition::ComponentPresent {
                entity: b,
                component: bk,
                present: bv,
            },
        ) if a == b && ak == bk => av != bv,
        (
            Condition::LocusOf {
                entity: a,
                locus: av,
            },
            Condition::LocusOf {
                entity: b,
                locus: bv,
            },
        ) if a == b => optional_conflict(av, bv),
        (
            Condition::Exists {
                entity: a,
                exists: av,
            },
            Condition::Exists {
                entity: b,
                exists: bv,
            },
        ) if a == b => av != bv,
        _ => false,
    }
}

fn optional_conflict(left: &OptionalEntity, right: &OptionalEntity) -> bool {
    match (left, right) {
        (OptionalEntity::Is(a), OptionalEntity::Is(b)) => a != b,
        (OptionalEntity::Is(a), OptionalEntity::IsNot(b))
        | (OptionalEntity::IsNot(b), OptionalEntity::Is(a)) => a == b,
        (OptionalEntity::Is(_), OptionalEntity::IsUnset)
        | (OptionalEntity::IsUnset, OptionalEntity::Is(_)) => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_expansion_exhaustion_keeps_complete_short_proofs() {
        use musce_action::{AffordanceRegistryBuilder, state::StateRegistry};
        use musce_core::hecs::EntityBuilder;

        let mut world = World::new();
        let known: Vec<_> = (0..96)
            .map(|_| world.spawn(EntityBuilder::new()).unwrap())
            .collect();
        let actor = known[0];
        let destination = *known.last().unwrap();
        let registry = AffordanceRegistryBuilder::new(StateRegistry::new())
            .build(&world)
            .unwrap();
        let search = Search {
            registry: &registry,
            actor,
            known: &known,
            world: &world,
            excluded: &[],
            cost: &crate::UnitCost,
        };
        let mut budget = SearchBudget::default();
        let proofs = locus_predecessors(
            actor,
            &OptionalEntity::Is(Term::Constant(Value::Entity(destination))),
            &[],
            search,
            &mut budget,
        );
        assert!(budget.hit_witness);
        assert!(!proofs.is_empty());
        assert!(proofs.len() < MAX_BRANCHES);
        assert!(proofs.iter().all(|proof| proof.len() <= 4));

        for proof in proofs {
            let mut actual = World::new();
            for _ in &known {
                actual.spawn(EntityBuilder::new()).unwrap();
            }
            for condition in &proof {
                match condition {
                    Condition::RelationTarget {
                        source,
                        target: OptionalEntity::Is(target),
                        ..
                    } => {
                        actual
                            .move_entity(
                                condition_entity(source, actor).unwrap(),
                                condition_entity(target, actor).unwrap(),
                            )
                            .unwrap();
                    }
                    Condition::ComponentPresent {
                        entity,
                        present: true,
                        ..
                    } => {
                        actual
                            .insert(condition_entity(entity, actor).unwrap(), Locus)
                            .unwrap();
                    }
                    Condition::ComponentPresent { present: false, .. } => {}
                    other => panic!("unexpected proof atom: {other:?}"),
                }
            }
            assert!(
                proof
                    .iter()
                    .all(|condition| holds(&registry, actor, condition, &actual))
            );
            assert_eq!(actual.enclosing_locus(actor), Some(destination));
        }
    }

    #[test]
    fn branch_products_stop_at_the_bound_and_keep_complete_obligations() {
        let condition = |entity, present| Condition::ComponentPresent {
            entity: Term::Constant(Value::Entity(EntityId(entity))),
            component: musce_action::schema::ComponentId::new(Locus::TAG).unwrap(),
            present,
        };
        let left: Vec<_> = (0..MAX_BRANCHES)
            .map(|id| vec![condition(id as u64, true)])
            .collect();
        let right: Vec<_> = (MAX_BRANCHES..2 * MAX_BRANCHES)
            .map(|id| vec![condition(id as u64, false)])
            .collect();
        let mut budget = SearchBudget::default();
        let combined = conjoin(&left, &right, &mut budget);
        assert!(budget.hit_witness);
        assert_eq!(combined.len(), MAX_BRANCHES);
        assert!(combined.iter().all(|branch| branch.len() == 2
            && left.iter().any(|witness| branch.contains(&witness[0]))
            && right.iter().any(|witness| branch.contains(&witness[0]))));
    }
}

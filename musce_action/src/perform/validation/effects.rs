use super::*;
use crate::schema::{Active, ComponentId, Effect, RelationId};
use crate::state::ComponentKind;
use crate::{GaugeDirection, GaugeId};

pub(super) fn validate(schema: &AffordanceSchema, state: &StateRegistry) -> Result<(), String> {
    let contract = schema.contract();
    if contract.exhaustive && contract.outcomes.is_empty() {
        return Err("an exhaustive table needs an outcome".into());
    }
    let mut names = HashSet::new();
    for (name, _) in &contract.outcomes {
        if !names.insert(name) {
            return Err(format!("duplicate outcome {name}"));
        }
    }
    let mut declared = HashSet::new();
    for part in [&contract.guarantees, &contract.intent]
        .into_iter()
        .chain(contract.outcomes.iter().map(|(_, part)| part))
    {
        let mut roles = HashSet::new();
        for role in &part.roles {
            if !roles.insert(role) || !schema.results().any(|p| p.id() == role) {
                return Err(format!("duplicate or undeclared role {role}"));
            }
            declared.insert(role);
        }
    }
    if let Some(p) = schema.results().find(|p| !declared.contains(p.id())) {
        return Err(format!("result {} belongs to no declaration", p.id()));
    }
    state.validate_templates(schema)?;
    joint(schema, state, contract.with(None))?;
    joint(schema, state, contract.prediction()).map_err(|e| format!("intent: {e}"))?;
    for (id, part) in &contract.outcomes {
        joint(schema, state, contract.with(Some(part)))
            .map_err(|e| format!("outcome {id}: {e}"))?;
    }
    Ok(())
}

#[derive(PartialEq, Eq, Hash)]
enum Slot<'a> {
    Relation(&'a Term, RelationId),
    Component(&'a Term, &'a ComponentId),
    Locus(&'a Term),
}

#[derive(Default)]
struct Assignment<'a> {
    present: Option<bool>,
    targets: Vec<&'a Term>,
}

#[derive(Default)]
struct Gauge {
    value: Option<Option<usize>>,
    direction: Option<GaugeDirection>,
}

fn constrain<T: PartialEq>(slot: &mut Option<T>, value: T) -> Result<(), String> {
    if slot.as_ref().is_some_and(|old| *old != value) {
        return Err("incompatible effects on one slot".into());
    }
    *slot = Some(value);
    Ok(())
}

fn joint(
    schema: &AffordanceSchema,
    state: &StateRegistry,
    active: Active<'_>,
) -> Result<(), String> {
    let roles: HashSet<_> = active.roles().collect();
    let mut born = HashSet::new();
    let mut shifted = HashSet::new();
    let mut live = HashSet::new();
    let mut dead = HashSet::new();
    let mut slots: HashMap<Slot, Assignment> = HashMap::new();
    let mut gauges: HashMap<(&Term, &GaugeId), Gauge> = HashMap::new();
    for effect in active.effects() {
        for term in effect.terms() {
            require_entity(term, TermScope::Effect, schema, state)?;
            if let Term::Result(p) = term
                && !roles.contains(p)
            {
                return Err(format!("result {p} is out of scope"));
            }
        }
        let (slot, present, target) = match effect {
            Effect::Create { result } => {
                if !roles.contains(result)
                    || !schema
                        .parameter(result)
                        .is_some_and(|p| p.sort() == &ValueSort::Entity)
                {
                    return Err(format!("Create needs an active Entity role {result}"));
                }
                born.insert(result);
                live.insert(Term::Result(result.clone()));
                continue;
            }
            Effect::Destroy { entity } => {
                dead.insert(entity.clone());
                continue;
            }
            Effect::SetRelation {
                source, relation, ..
            }
            | Effect::ClearRelation { source, relation } => {
                if !state.has_relation(relation) {
                    return Err(format!("unknown relation {relation}"));
                }
                let target = match effect {
                    Effect::SetRelation { target, .. } => Some(target),
                    _ => None,
                };
                (
                    Slot::Relation(source, relation.clone()),
                    target.is_some(),
                    target,
                )
            }
            Effect::SetLocus { entity, locus } => (Slot::Locus(entity), true, Some(locus)),
            Effect::ClearLocus { entity } => (Slot::Locus(entity), false, None),
            Effect::SetComponent { entity, component }
            | Effect::RemoveComponent { entity, component } => {
                let present = matches!(effect, Effect::SetComponent { .. });
                let slot = match state.component_kind(component).map_err(|e| e.to_string())? {
                    ComponentKind::Identity => {
                        if present {
                            live.insert(entity.clone());
                        } else {
                            dead.insert(entity.clone());
                        }
                        continue;
                    }
                    ComponentKind::RelationLink(tag) => {
                        Slot::Relation(entity, RelationId::new(tag).map_err(|e| e.to_string())?)
                    }
                    ComponentKind::Stored => Slot::Component(entity, component),
                };
                (slot, present, None)
            }
            Effect::SetGauge {
                entity,
                gauge,
                value,
            } => {
                let rank = state.value_index(gauge, value).map_err(|e| e.to_string())?;
                constrain(
                    &mut gauges.entry((entity, gauge)).or_default().value,
                    Some(rank),
                )?;
                live.insert(entity.clone());
                continue;
            }
            Effect::ClearGauge { entity, gauge } => {
                state.gauge_size(gauge).map_err(|e| e.to_string())?;
                constrain(&mut gauges.entry((entity, gauge)).or_default().value, None)?;
                continue;
            }
            Effect::ShiftGauge {
                entity,
                gauge,
                direction,
            } => {
                shifted.insert(entity);
                state.require_measure(gauge).map_err(|e| e.to_string())?;
                constrain(
                    &mut gauges.entry((entity, gauge)).or_default().direction,
                    *direction,
                )?;
                live.insert(entity.clone());
                continue;
            }
        };
        if present {
            let subject = match slot {
                Slot::Relation(e, _) | Slot::Component(e, _) | Slot::Locus(e) => e,
            };
            live.insert(subject.clone());
        }
        let assignment = slots.entry(slot).or_default();
        constrain(&mut assignment.present, present)?;
        if let Some(t) = target {
            live.insert(t.clone());
            assignment.targets.push(t);
        }
    }
    if let Some(term) = live.intersection(&dead).next() {
        return Err(format!("{term:?} must be both live and dead"));
    }
    let fresh = |t: &Term| matches!(t, Term::Result(id) if born.contains(id));
    // A strict shift needs a reading before the step, so its subject cannot be fresh.
    let preexisting = |t: &Term| matches!(t, Term::Actor | Term::Input(_)) || shifted.contains(t);
    for assignment in slots.values() {
        for (i, &a) in assignment.targets.iter().enumerate() {
            for &b in &assignment.targets[..i] {
                if a != b
                    && (matches!((a, b), (Term::Constant(_), Term::Constant(_)))
                        || fresh(a) && (fresh(b) || preexisting(b))
                        || fresh(b) && preexisting(a))
                {
                    return Err(format!("incompatible targets {a:?} and {b:?}"));
                }
            }
        }
    }
    for ((term, id), constraints) in gauges {
        if let Some(direction) = constraints.direction {
            let size = state.gauge_size(id).map_err(|e| e.to_string())?;
            // A strict shift needs a defined predecessor on the other side of the final rank.
            if fresh(term)
                || !(0..size).any(|after| {
                    constraints.value.is_none_or(|v| v == Some(after))
                        && match direction {
                            GaugeDirection::Up => after > 0,
                            GaugeDirection::Down => after + 1 < size,
                        }
                })
            {
                return Err(format!("impossible shift of {} on {term:?}", id.as_str()));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Gate;
    use crate::schema::{
        AffordanceId, Clauses, Contract, GaugeRegionId, OutcomeId, Parameter, ParameterId,
        Resolution,
    };
    use crate::state::GaugeKind;
    use musce_core::{Component, Containment, EntityId, Id, RelTarget, Relation};

    fn role() -> ParameterId {
        ParameterId::new("product").unwrap()
    }
    fn part(effects: Vec<Effect>) -> Clauses {
        Clauses {
            roles: vec![],
            effects,
        }
    }
    fn check(contract: Contract) -> Result<(), String> {
        let mut state = StateRegistry::new();
        state.register_component::<Id>().unwrap();
        state
            .register_component::<RelTarget<Containment>>()
            .unwrap();
        state
            .register_gauge(
                "health".into(),
                GaugeKind::Measure,
                ["low", "high"].map(|s| GaugeRegionId::new(s).unwrap()),
                |_, _| Ok(None),
            )
            .unwrap();
        let params: Vec<_> = [&contract.intent, &contract.guarantees]
            .into_iter()
            .chain(contract.outcomes.iter().map(|(_, p)| p))
            .flat_map(|p| &p.roles)
            .collect::<HashSet<_>>()
            .into_iter()
            .map(|id| Parameter::new(id.clone(), id.as_str(), ValueSort::Entity, None).unwrap())
            .collect();
        let schema = AffordanceSchema::new(
            AffordanceId::new("act").unwrap(),
            "act",
            params,
            vec![],
            contract,
            Gate::Open,
            Resolution::Deterministic,
        );
        validate(&schema, &state)
    }

    #[test]
    fn a_joint_shift_needs_a_defined_pair_in_the_requested_direction() {
        let shift = |entity| Effect::ShiftGauge {
            entity,
            gauge: "health".into(),
            direction: GaugeDirection::Up,
        };
        let set = |name| Effect::SetGauge {
            entity: Term::Actor,
            gauge: "health".into(),
            value: GaugeRegionId::new(name).unwrap(),
        };
        let clear = Effect::ClearGauge {
            entity: Term::Actor,
            gauge: "health".into(),
        };
        let joint = |extra| {
            check(Contract {
                guarantees: part(vec![shift(Term::Actor)]),
                intent: part(vec![extra]),
                ..Contract::default()
            })
        };
        assert!(joint(set("low")).is_err());
        assert!(joint(set("high")).is_ok());
        assert!(joint(shift(Term::Actor)).is_ok());
        assert!(joint(clear.clone()).is_err());
        assert!(
            joint(Effect::Destroy {
                entity: Term::Actor
            })
            .is_err()
        );
        let create = Effect::Create { result: role() };
        assert!(
            check(Contract {
                intent: Clauses {
                    roles: vec![role()],
                    effects: vec![shift(Term::Result(role())), create]
                },
                ..Contract::default()
            })
            .is_err()
        );
        assert!(
            check(Contract {
                intent: part(vec![
                    clear,
                    Effect::Destroy {
                        entity: Term::Actor
                    }
                ]),
                ..Contract::default()
            })
            .is_ok()
        );
    }

    #[test]
    fn each_row_can_see_guaranteed_roles_but_cannot_borrow_intent_roles() {
        let makes = Clauses {
            roles: vec![role()],
            effects: vec![Effect::Create { result: role() }],
        };
        let row = part(vec![Effect::ClearLocus {
            entity: Term::Result(role()),
        }]);
        let mut contract = Contract {
            intent: makes,
            outcomes: vec![(OutcomeId::new("ok").unwrap(), row)],
            ..Contract::default()
        };
        assert!(check(contract.clone()).is_err());
        std::mem::swap(&mut contract.guarantees, &mut contract.intent);
        assert!(check(contract.clone()).is_ok());
        contract.outcomes.push(contract.outcomes[0].clone());
        assert!(check(contract).is_err());
    }

    #[test]
    fn a_fresh_target_can_alias_an_ordinary_result_unless_it_needs_a_before_reading() {
        let other = ParameterId::new("other").unwrap();
        let link = |target| Effect::SetRelation {
            source: Term::Actor,
            relation: RelationId::new(Containment::TARGET_TAG).unwrap(),
            target,
        };
        let fresh = Term::Result(role());
        for subject in [
            Term::Result(other.clone()),
            Term::Constant(Value::Entity(EntityId(3))),
        ] {
            for (a, b) in [(&fresh, &subject), (&subject, &fresh)] {
                let mut contract = Contract {
                    guarantees: Clauses {
                        roles: vec![role(), other.clone()],
                        effects: vec![
                            Effect::Create { result: role() },
                            link(a.clone()),
                            link(b.clone()),
                        ],
                    },
                    ..Contract::default()
                };
                assert!(check(contract.clone()).is_ok());
                contract.intent.effects.push(Effect::ShiftGauge {
                    entity: subject.clone(),
                    gauge: "health".into(),
                    direction: GaugeDirection::Up,
                });
                assert!(check(contract).is_err());
            }
        }
    }

    #[test]
    fn native_aliases_and_liveness_are_checked_before_registration() {
        let relation = RelationId::new(Containment::TARGET_TAG).unwrap();
        let target = |id| Term::Constant(Value::Entity(EntityId(id)));
        let link = |t| Effect::SetRelation {
            source: Term::Actor,
            relation: relation.clone(),
            target: t,
        };
        let check_extra = |effect| {
            check(Contract {
                guarantees: part(vec![link(target(1))]),
                intent: part(vec![effect]),
                ..Contract::default()
            })
        };
        assert!(check_extra(link(target(2))).is_err());
        assert!(check_extra(link(Term::Actor)).is_ok());
        assert!(check_extra(Effect::Destroy { entity: target(1) }).is_err());
        for component in [Id::STORED_AS, Containment::TARGET_TAG] {
            assert!(
                check_extra(Effect::RemoveComponent {
                    entity: Term::Actor,
                    component: ComponentId::new(component).unwrap()
                })
                .is_err()
            );
        }
    }
}

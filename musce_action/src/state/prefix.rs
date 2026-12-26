use std::collections::BTreeMap;

use super::{
    Abort, AffordanceSchema, Condition, EntityId, EvaluationError, Meter, Node, ParameterMode,
    StateRegistry, Term, Value,
};

/// Structural checks indexed by the input width that first resolves every term.
pub struct X1Prefixes<'s> {
    schema: &'s AffordanceSchema,
    checks: BTreeMap<usize, Vec<(&'s Condition, u64)>>,
}

impl<'s> X1Prefixes<'s> {
    pub fn new(
        schema: &'s AffordanceSchema,
        meter: &mut Meter,
    ) -> Result<Self, Abort<EvaluationError>> {
        let mut plan = Self {
            schema,
            checks: BTreeMap::new(),
        };
        for guard in schema.guards() {
            meter.charge()?;
            // A later rejection could hide a gauge reader error.
            if guard.formula().reads_gauge() {
                break;
            }
            'condition: for condition in guard.formula().conditions() {
                meter.charge()?;
                let mut width = 0;
                let mut work = 1;
                for term in condition.terms() {
                    meter.charge()?;
                    match term {
                        Term::Local(_) | Term::Result(_) => continue 'condition,
                        Term::Input(id) => {
                            meter.charge()?;
                            let slot = schema
                                .parameter(id)
                                .and_then(|p| p.input_slot())
                                .ok_or_else(|| EvaluationError::UnknownParameter(id.clone()))
                                .map_err(Abort::Error)?;
                            width = width.max(usize::from(slot) + 1);
                            work += 1;
                        }
                        Term::Constant(_) | Term::Actor => {}
                    }
                }
                plan.checks
                    .entry(width)
                    .or_default()
                    .push((condition, work));
            }
        }
        Ok(plan)
    }

    /// The prefix includes intervening payload slots. Admission checks complete tuples.
    pub fn allows(
        &self,
        state: &StateRegistry,
        node: &Node<'_>,
        actor: EntityId,
        chosen: &[Option<EntityId>],
        meter: &mut Meter,
    ) -> Result<bool, Abort<EvaluationError>> {
        meter.charge()?;
        let Some(checks) = self.checks.get(&chosen.len()) else {
            return Ok(true);
        };
        let resolve = |term: &Term| match term {
            Term::Actor => Ok(Value::Entity(actor)),
            Term::Constant(value) => Ok(value.clone()),
            Term::Input(id) => self
                .schema
                .parameter(id)
                .and_then(|p| p.input_slot())
                .and_then(|slot| chosen.get(usize::from(slot)).copied().flatten())
                .map(Value::Entity)
                .ok_or_else(|| EvaluationError::MissingParameterValue {
                    parameter: id.clone(),
                    mode: ParameterMode::Input,
                }),
            Term::Local(_) | Term::Result(_) => unreachable!("unscheduled term"),
        };
        for &(condition, work) in checks {
            meter.charge_n(work)?;
            if !state.evaluate_condition(condition, resolve, node, meter)? {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

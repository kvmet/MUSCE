//! A guard local fixed by one read: `LocusOf(u, Is(l))` and
//! `RelationTarget(u, r, Is(l))` hold for one value of `l` at most, the slot's
//! value, so evaluation tries that value alone instead of the whole domain.

use std::collections::HashMap;

use super::{StateReads, StateRegistry, WitnessDomain};
use crate::meter::{Abort, Meter};
use crate::schema::{
    Action, ActionResults, AffordanceSchema, Condition, Formula, Local, LocalId, OptionalEntity,
    Term, Value, ValueSort,
};

impl StateRegistry {
    /// The only candidate `local` can take for `formula` to hold, when a
    /// condition fixes it from a term already known, or `None` when no
    /// condition does. Charge the read and each ancestor visited.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn fixed_candidates<S: StateReads + ?Sized>(
        &self,
        local: &Local,
        formula: &Formula,
        schema: &AffordanceSchema,
        action: &Action,
        outcome: Option<&ActionResults>,
        reads: &S,
        domain: WitnessDomain<'_>,
        locals: &HashMap<LocalId, Value>,
        meter: &mut Meter,
    ) -> Result<Option<Vec<Value>>, Abort<crate::state::EvaluationError>> {
        if *local.sort() != ValueSort::Entity {
            return Ok(None);
        }
        let fixes = |term: &OptionalEntity| matches!(term, OptionalEntity::Is(Term::Local(id)) if id == local.id());
        for condition in formula.conditions() {
            let subject = match condition {
                // A later constraint could hide an earlier reader error.
                Condition::Gauge { .. } => return Ok(None),
                Condition::LocusOf { entity, locus } if fixes(locus) => entity,
                Condition::RelationTarget { source, target, .. } if fixes(target) => source,
                _ => continue,
            };
            if matches!(subject, Term::Local(id) if !locals.contains_key(id)) {
                continue;
            }
            meter.charge()?;
            // A failed read leaves the local to the domain: the condition
            // reports the same error when evaluation reaches it, and an earlier
            // false condition still makes the formula false first.
            let Ok(subject) = self.entity(subject, schema, action, outcome, locals) else {
                return Ok(None);
            };
            let read = match condition {
                Condition::LocusOf { .. } => reads.locus_metered(self, subject, meter),
                Condition::RelationTarget { relation, .. } => reads
                    .relation_target(self, relation, subject)
                    .map_err(Abort::Error),
                _ => unreachable!("only the two fixing conditions reach the read"),
            };
            let value = match read {
                Ok(value) => value,
                Err(Abort::Error(_)) => return Ok(None),
                Err(Abort::Exhausted) => return Err(Abort::Exhausted),
            };
            if (outcome.is_some() || formula.reads_gauge())
                && value.is_some()
                && let WitnessDomain::LiveKnown(known) = domain
            {
                meter.charge_n(known.len() as u64)?;
            }
            let in_domain = |entity| match domain {
                WitnessDomain::Live => reads.contains(entity),
                WitnessDomain::LiveKnown(known) => {
                    known.contains(&entity) && reads.contains(entity)
                }
            };
            return Ok(Some(
                value
                    .filter(|&entity| in_domain(entity))
                    .map(Value::Entity)
                    .into_iter()
                    .collect(),
            ));
        }
        Ok(None)
    }
}

//! D4.10.2's rejection by prefix: while the search enumerates a schema's
//! candidates slot by slot, each guard condition is tested once the prefix
//! fixes every input it reads, and a false one rejects every extension.

use super::*;

/// One admitted schema's guard conditions, by the prefix length that decides
/// each: one past the last slot it reads, or 0 when it reads no input.
pub(super) struct Prefixes {
    inputs: Vec<ParameterId>,
    decided: Vec<Vec<Condition>>,
}

/// The atoms rejection by prefix reads outside the table, shared by every
/// node of one search. A node's truths for them live in its `Estimate`.
#[derive(Default)]
pub(in crate::plan) struct Filter {
    seen: HashMap<Condition, usize>,
    formulas: Vec<Formula>,
}

impl Query<'_> {
    /// Charges one unit per guard condition of each admitted schema.
    pub(super) fn prefixes(&self, meter: &mut Meter) -> Planned<HashMap<AffordanceId, Prefixes>> {
        let state = self.registry.state();
        let mut prefixes = HashMap::new();
        for schema in self.registry.schemas() {
            if !admitted(state, schema, self.policy) {
                continue;
            }
            let inputs = slot_inputs(schema);
            let mut decided = vec![Vec::new(); inputs.len() + 1];
            for guard in schema.guards() {
                for condition in guard.formula().conditions() {
                    meter.charge()?;
                    let last = condition
                        .terms()
                        .into_iter()
                        .filter_map(|term| match self.lift(term, &inputs) {
                            Lifted::Slot(slot) => Some(slot + 1),
                            Lifted::Named(_) | Lifted::Unnamed => None,
                        })
                        .max()
                        .unwrap_or(0);
                    decided[last].push(condition.clone());
                }
            }
            let inputs = inputs.into_iter().cloned().collect();
            prefixes.insert(schema.id().clone(), Prefixes { inputs, decided });
        }
        Ok(prefixes)
    }

    /// Whether every candidate of `schema` that extends `prefix` is rejected
    /// at `node`: a condition decided at this prefix grounds to the never
    /// atom, or to an atom that does not hold. Charges one unit per condition
    /// tested, and each atom read outside the table as a guard read, once per
    /// node.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::plan) fn cut(
        &self,
        table: &Table,
        filter: &mut Filter,
        estimate: &mut Estimate,
        node: &Node<'_>,
        schema: &AffordanceSchema,
        prefix: &[PlanArgument],
        meter: &mut Meter,
    ) -> Planned<bool> {
        let Some(prefixes) = table.prefixes.get(schema.id()) else {
            return Ok(false);
        };
        let name = |term: &Term| match self.lift(term, &prefixes.inputs) {
            Lifted::Slot(slot) => match prefix[slot] {
                PlanArgument::Known(entity) => Ground::Named(entity),
                PlanArgument::ResultRef { .. } => Ground::Unnamed,
            },
            Lifted::Named(entity) => Ground::Named(entity),
            Lifted::Unnamed => Ground::Unnamed,
        };
        for condition in &prefixes.decided[prefix.len()] {
            meter.charge()?;
            let condition = match self.ground_condition(condition, &name)? {
                None => continue,
                Some(Grounded::Never) => return Ok(true),
                Some(Grounded::Atom(condition, _)) => condition,
            };
            let holds = match table.seen.get(&condition) {
                Some(&atom) => estimate.holds[atom],
                None => {
                    let atom = match filter.seen.get(&condition) {
                        Some(&atom) => atom,
                        None => {
                            let atom = filter.formulas.len();
                            filter.formulas.push(Formula::all(vec![condition.clone()]));
                            filter.seen.insert(condition, atom);
                            atom
                        }
                    };
                    if estimate.tested.len() <= atom {
                        estimate.tested.resize(atom + 1, None);
                    }
                    match estimate.tested[atom] {
                        Some(holds) => holds,
                        None => {
                            let holds = self
                                .registry
                                .state()
                                .evaluate_metered(
                                    &filter.formulas[atom],
                                    &table.reader,
                                    &table.read,
                                    None,
                                    node,
                                    self.witness,
                                    meter,
                                )
                                .map_err(evaluation)?;
                            estimate.tested[atom] = Some(holds);
                            holds
                        }
                    }
                }
            };
            if !holds {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

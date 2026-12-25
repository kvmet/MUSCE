//! Ordinary roles range over app candidates. Create roles keep their allocated identities.

use super::*;
use crate::schema::{Formula, ValueSort};
use crate::state::WitnessDomain;

#[derive(Clone, Copy)]
pub struct CandidateContext<'a> {
    pub role: &'a ParameterId,
    pub action: &'a Action,
    pub state: &'a StateRegistry,
    pub before: &'a dyn StateReads,
    pub known: &'a [EntityId],
    /// An ordinary role can alias a Create role in the same prediction.
    pub created: &'a ActionResults,
}

pub type Candidates<'a> = Box<dyn Iterator<Item = Result<EntityId, EvaluationError>> + 'a>;

pub trait ResultCandidates {
    /// Provide a finite, deterministic stream for this role. An empty stream excludes the action.
    fn candidates<'a>(&'a self, ctx: CandidateContext<'a>) -> Candidates<'a>;
}

#[derive(Clone, Copy)]
pub struct ResultRequest<'a> {
    pub candidates: Option<&'a dyn ResultCandidates>,
    pub known: &'a [EntityId],
    pub witnesses: WitnessDomain<'a>,
    pub constraint: Option<&'a Formula>,
}

impl Default for ResultRequest<'_> {
    fn default() -> Self {
        Self {
            candidates: None,
            known: &[],
            witnesses: WitnessDomain::Live,
            constraint: None,
        }
    }
}

// Replay the first occurrences only when another prefix needs the same domain.
struct Domain<'a> {
    role: &'a ParameterId,
    stream: std::iter::Fuse<Candidates<'a>>,
    seen: HashSet<EntityId>,
    values: Vec<EntityId>,
    at: usize,
}

impl Domain<'_> {
    fn current(&mut self, meter: &mut Meter) -> Charged<Option<EntityId>> {
        if let Some(&id) = self.values.get(self.at) {
            return Ok(Some(id));
        }
        loop {
            meter.charge()?;
            let Some(value) = self.stream.next() else {
                return Ok(None);
            };
            let id = value.map_err(evaluation_error)?;
            if self.seen.insert(id) {
                self.values.push(id);
                return Ok(Some(id));
            }
        }
    }
}

impl StateRegistry {
    /// Validate a request filter even when search will never reach this schema.
    pub fn validate_result_constraint(
        &self,
        formula: &Formula,
        schema: &AffordanceSchema,
    ) -> Result<(), String> {
        crate::perform::validate_result_constraint(formula, schema, self)
    }

    /// Visit predictions for an applicable action. Break stops all nested choices immediately.
    pub fn visit_successors<'w>(
        &self,
        node: &Node<'w>,
        schema: &AffordanceSchema,
        action: &Action,
        request: ResultRequest<'_>,
        meter: &mut Meter,
        mut emit: impl FnMut(Successor<'w>, &mut Meter) -> ControlFlow<()>,
    ) -> Charged<ControlFlow<()>> {
        let prediction = Prediction {
            state: self,
            node,
            schema,
            action,
        };
        let created = creation_order(schema, meter)?;
        let mut ordinary = Vec::new();
        let active = schema.contract().prediction();
        for role in active.roles() {
            meter.charge()?;
            if !created.contains(&role) {
                if !schema
                    .parameter(role)
                    .is_some_and(|p| p.sort() == &ValueSort::Entity)
                {
                    return Err(Abort::Error(SuccessorError::UnmodeledResult(role.clone())));
                }
                ordinary.push(role);
            }
        }
        let constraints = [schema.result_constraint(), request.constraint];
        if !ordinary.is_empty() || constraints.iter().any(Option::is_some) {
            prediction.validate(constraints, meter)?;
        }

        meter.charge()?;
        let mut base = node.clone();
        let Some(born) = base.allocate(created.len()) else {
            return Ok(ControlFlow::Continue(()));
        };
        let seed = ActionResults::new(
            created
                .iter()
                .zip(&born)
                .map(|(&p, &e)| (p.clone(), Value::Entity(e)))
                .collect(),
        );
        if ordinary.is_empty() {
            return prediction.expand(base, &born, &seed, meter, &mut emit);
        }
        let Some(provider) = request.candidates else {
            return Ok(ControlFlow::Continue(()));
        };
        let mut domains = Vec::new();
        for &role in &ordinary {
            meter.charge()?;
            let ctx = CandidateContext {
                role,
                action,
                state: self,
                before: node,
                known: request.known,
                created: &seed,
            };
            domains.push(Domain {
                role,
                stream: provider.candidates(ctx).fuse(),
                seen: HashSet::new(),
                values: Vec::new(),
                at: 0,
            });
        }
        visit_tuples(&mut domains, &seed, meter, |outcome, meter| {
            if !prediction.accepts(outcome, constraints, request.witnesses, meter)? {
                return Ok(ControlFlow::Continue(()));
            }
            prediction.expand(base.clone(), &born, outcome, meter, &mut emit)
        })
    }
}

fn visit_tuples(
    domains: &mut [Domain<'_>],
    seed: &ActionResults,
    meter: &mut Meter,
    mut visit: impl FnMut(&ActionResults, &mut Meter) -> Charged<ControlFlow<()>>,
) -> Charged<ControlFlow<()>> {
    let mut bindings = seed.bindings().clone();
    let mut depth = 0;
    loop {
        meter.charge()?;
        if let Some(domain) = domains.get_mut(depth) {
            if let Some(id) = domain.current(meter)? {
                bindings.insert(domain.role.clone(), Value::Entity(id));
                depth += 1;
                continue;
            }
            if domain.values.is_empty() {
                return Ok(ControlFlow::Continue(()));
            }
            domain.at = 0;
        } else {
            let outcome = ActionResults::new(bindings.clone());
            let flow = visit(&outcome, meter)?;
            if flow.is_break() {
                return Ok(flow);
            }
        }
        if depth == 0 {
            return Ok(ControlFlow::Continue(()));
        }
        meter.charge()?;
        depth -= 1;
        domains[depth].at += 1;
    }
}

impl Prediction<'_, '_> {
    fn validate(&self, constraints: [Option<&Formula>; 2], meter: &mut Meter) -> Charged<()> {
        let Self {
            state,
            schema,
            action,
            ..
        } = *self;
        let invalid = |why| evaluation_error(EvaluationError::InvalidFormula(why));
        meter.charge_n(schema.parameters().len() as u64)?;
        if action.affordance() != schema.id() {
            return Err(invalid("action does not match schema".into()));
        }
        crate::perform::validate_signature(schema, state).map_err(|e| invalid(e.to_string()))?;
        crate::perform::validate_inputs(state, schema, action)
            .map_err(|e| invalid(e.to_string()))?;
        for formula in constraints.into_iter().flatten() {
            meter.charge_n(formula.locals().len() as u64)?;
            meter.charge_n(formula.conditions().len() as u64)?;
            state
                .validate_result_constraint(formula, schema)
                .map_err(invalid)?;
        }
        Ok(())
    }

    fn accepts(
        &self,
        outcome: &ActionResults,
        constraints: [Option<&Formula>; 2],
        witnesses: WitnessDomain<'_>,
        meter: &mut Meter,
    ) -> Charged<bool> {
        for formula in constraints.into_iter().flatten() {
            meter.charge()?;
            let holds = self
                .state
                .evaluate_locals(
                    formula,
                    self.schema,
                    self.action,
                    Some(outcome),
                    self.node,
                    witnesses,
                    meter,
                )
                .map_err(evaluation_abort)?;
            if !holds {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

use musce_action::schema::{
    AffordanceSchema, Condition, Effect, ParameterMode, Resolution, Term, ValueSort,
};
use musce_action::state::ComponentKind;
use musce_action::{Abort, Meter};

use super::*;
use crate::goal::goal_schema;
use crate::plan::{PlanError, Planned, constants, entity_constant};

fn invalid(reason: String) -> Abort<PlanError> {
    Abort::Error(PlanError::InvalidGoal(reason))
}

fn entity_terms(f: &Formula, schema: &AffordanceSchema) -> bool {
    let entity = |t: &Term| match t {
        Term::Constant(v) => matches!(v, Value::Entity(_)),
        Term::Input(id) => schema
            .parameter(id)
            .is_some_and(|p| p.sort() == &ValueSort::Entity),
        _ => true,
    };
    f.locals().iter().all(|p| p.sort() == &ValueSort::Entity)
        && f.conditions().iter().all(|c| match c {
            Condition::Distinct { left, right } => entity(left) && entity(right),
            _ => true,
        })
}

impl<'q> Query<'q> {
    fn schema(&self, id: &AffordanceId, meter: &mut Meter) -> Planned<&'q AffordanceSchema> {
        meter.charge()?;
        self.registry
            .schema(id)
            .ok_or_else(|| Abort::Error(PlanError::UnknownAffordance(id.clone())))
    }

    fn named(&self, id: EntityId, meter: &mut Meter) -> Planned<()> {
        meter.charge()?;
        if id.0 >= self.snapshot.frontier() {
            return Err(Abort::Error(PlanError::NamedAboveFrontier(id)));
        }
        Ok(())
    }

    fn mask(&self, domain: WitnessDomain<'_>, meter: &mut Meter) -> Planned<()> {
        if let WitnessDomain::LiveKnown(ids) = domain {
            for &id in ids {
                self.named(id, meter)?;
            }
        }
        Ok(())
    }

    fn formula(&self, f: &Formula, meter: &mut Meter) -> Planned<()> {
        meter.charge()?;
        meter.charge_n(f.locals().len() as u64)?;
        meter.charge_n(f.conditions().len() as u64)?;
        for e in constants(f) {
            self.named(e, meter)?;
        }
        Ok(())
    }

    fn check_formula(
        &self,
        f: &Formula,
        schema: &AffordanceSchema,
        meter: &mut Meter,
    ) -> Planned<()> {
        self.formula(f, meter)?;
        meter.charge_n(schema.parameters().len() as u64)?;
        self.registry
            .state()
            .validate_formula(f, schema)
            .map_err(invalid)?;
        if !entity_terms(f, schema) {
            return Err(invalid("formulas require Entity terms".into()));
        }
        Ok(())
    }

    fn pattern(
        &self,
        rule: Rule<'q>,
        mut goal_payload: Option<&mut BTreeMap<u16, &'q Value>>,
        meter: &mut Meter,
    ) -> Planned<Pattern<'q>> {
        let schema = self.schema(rule.action.affordance(), meter)?;
        let mut bound = std::collections::BTreeSet::new();
        let mut bindings = Vec::new();
        for binding in rule.action.bindings() {
            meter.charge()?;
            let id = binding.parameter();
            let value = binding.value();
            let slot = schema
                .parameter(id)
                .filter(|p| *p.sort() == value.sort())
                .and_then(|p| p.input_slot())
                .ok_or_else(|| invalid(format!("invalid input {id}")))?;
            if !bound.insert(id)
                || matches!(value, Value::Symbol(s) if !self.registry.state().has_symbol(s))
            {
                return Err(invalid(format!("invalid input {id}")));
            }
            if let Value::Entity(e) = value {
                self.named(*e, meter)?;
            } else if let Some(payload) = goal_payload.as_mut() {
                payload.insert(slot, value);
            }
            bindings.push((usize::from(slot), value));
        }
        if goal_payload.is_some() {
            meter.charge_n(schema.parameters().len() as u64)?;
            for p in schema.inputs() {
                if *p.sort() != ValueSort::Entity && !bound.contains(p.id()) {
                    return Err(invalid(format!("missing Perform payload {}", p.id())));
                }
            }
        }
        self.mask(rule.witnesses, meter)?;
        if let Some(f) = rule.condition {
            self.check_formula(f, schema, meter)?;
        }
        Ok(Pattern {
            schema,
            bindings,
            condition: rule.condition,
            witnesses: rule.witnesses,
        })
    }

    fn admitted(&self, schema: &AffordanceSchema, meter: &mut Meter) -> Planned<bool> {
        let mode = match schema.resolution() {
            Resolution::Deterministic => self.policy.deterministic,
            Resolution::Contested => self.policy.contested,
            Resolution::Opaque => false,
        };
        if !mode {
            return Ok(false);
        }
        meter.charge_n(schema.parameters().len() as u64)?;
        if schema.inputs().any(|p| p.sort() != &ValueSort::Entity)
            && !matches!(self.goal, Goal::Perform { action, .. } if action.affordance() == schema.id())
        {
            return Ok(false);
        }
        let contract = schema.contract();
        let active = contract.prediction();
        for id in schema.predicted_roles() {
            meter.charge()?;
            if !schema
                .parameter(id)
                .is_some_and(|p| p.sort() == &ValueSort::Entity)
            {
                return Ok(false);
            }
        }
        for guard in schema.guards() {
            self.formula(guard.formula(), meter)?;
            if !entity_terms(guard.formula(), schema) {
                return Ok(false);
            }
        }
        if let Some(f) = schema.result_constraint() {
            self.formula(f, meter)?;
        }
        let state = self.registry.state();
        let mut links = BTreeMap::new();
        for (p, id) in &contract.templates {
            meter.charge()?;
            let template = state.template(id).expect("registered template");
            for (r, e) in template.link_targets() {
                self.named(e, meter)?;
                links.insert((p, r.as_str()), e);
            }
        }
        for effect in active.effects() {
            meter.charge()?;
            for e in effect.terms().into_iter().filter_map(entity_constant) {
                self.named(e, meter)?;
            }
            let Effect::SetComponent { entity, component } = effect else {
                continue;
            };
            let ComponentKind::RelationLink(tag) = state
                .component_kind(component)
                .map_err(|e| Abort::Error(PlanError::Evaluation(e)))?
            else {
                continue;
            };
            if matches!(entity, Term::Result(p) if links.contains_key(&(p,tag))) {
                continue;
            }
            let mut pinned = false;
            for other in active.effects() {
                meter.charge()?;
                if matches!(other, Effect::SetRelation {source,relation,..} if source == entity && relation.as_str() == tag)
                {
                    pinned = true;
                    break;
                }
            }
            if !pinned {
                return Ok(false);
            }
        }
        Ok(true)
    }

    pub(super) fn validate(&self, meter: &mut Meter) -> Planned<Validated<'_, 'q>> {
        self.named(self.actor, meter)?;
        self.mask(self.witness, meter)?;
        let mut payload = BTreeMap::new();
        let perform = match self.goal {
            Goal::State(f) => {
                self.check_formula(f, &goal_schema(), meter)?;
                None
            }
            Goal::Perform {
                action,
                constraint,
                witnesses,
            } => {
                let request = Rule {
                    action,
                    condition: Some(constraint),
                    witnesses,
                };
                Some(self.pattern(request, Some(&mut payload), meter)?)
            }
        };
        for ((id, input), values) in &self.known {
            if !self
                .schema(id, meter)?
                .parameter(input)
                .is_some_and(|p| p.mode() == ParameterMode::Input && p.sort() == &ValueSort::Entity)
            {
                return Err(Abort::Error(PlanError::InvalidKnown {
                    affordance: id.clone(),
                    input: input.clone(),
                }));
            }
            for &e in values {
                self.named(e, meter)?;
            }
        }
        for (id, req) in &self.results {
            let schema = self.schema(id, meter)?;
            self.mask(req.witnesses, meter)?;
            for &e in req.known {
                self.named(e, meter)?;
            }
            if let Some(f) = req.constraint {
                self.formula(f, meter)?;
                self.registry
                    .state()
                    .validate_result_constraint(f, schema)
                    .map_err(invalid)?;
            }
        }
        for a in &self.excluded {
            self.named(a.actor(), meter)?;
            let schema = self.schema(a.affordance(), meter)?;
            meter.charge()?;
            meter.charge_n(schema.parameters().len() as u64)?;
            self.registry.validate_action(schema, a).map_err(|e| {
                Abort::Error(PlanError::InvalidExclusion {
                    action: a.clone(),
                    reason: e.to_string(),
                })
            })?;
            for e in a.inputs().iter().filter_map(Value::as_entity) {
                self.named(e, meter)?;
            }
        }
        let mut rules = Vec::new();
        for (index, &rule) in self.rules.iter().enumerate() {
            let pattern = self
                .pattern(rule, None, meter)
                .map_err(|error| match error {
                    Abort::Error(PlanError::InvalidGoal(reason)) => {
                        Abort::Error(PlanError::InvalidRule { index, reason })
                    }
                    other => other,
                })?;
            rules.push(pattern);
        }
        let mut schemas = Vec::new();
        for schema in self.registry.schemas() {
            meter.charge()?;
            if self.admitted(schema, meter)? {
                schemas.push(schema);
            }
        }
        Ok(Validated {
            query: self,
            schemas,
            perform,
            payload,
            rules,
        })
    }
}

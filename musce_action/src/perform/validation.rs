use std::collections::{HashMap, HashSet};

mod effects;
use crate::schema::{
    AffordanceSchema, Condition, Formula, OptionalEntity, ParameterMode, Term, UsagePart, Value,
    ValueSort,
};
use crate::state::StateRegistry;

use super::SchemaError;

pub(super) fn validate_schema(
    schema: &AffordanceSchema,
    state: &StateRegistry,
) -> Result<(), SchemaError> {
    let fail = |issue: String| SchemaError::new(schema.id().clone(), issue);
    if schema.display_name().trim().is_empty()
        || schema.display_name().chars().any(char::is_control)
    {
        return Err(fail(
            "display name must contain visible text and no control characters".into(),
        ));
    }

    validate_signature(schema, state)?;

    if let Some(parts) = schema.discovery() {
        for part in parts {
            if let UsagePart::Input(id) = part
                && !schema.inputs().any(|input| input.id() == id)
            {
                return Err(fail(format!(
                    "discovery placeholder {id} must name an input"
                )));
            }
        }
        if !schema
            .inputs()
            .any(|p| schema.public_input(p.id()) && p.sort() == &ValueSort::Entity)
        {
            return Err(fail("discovery usage needs an entity input".into()));
        }
    }

    for (index, guard) in schema.guards().iter().enumerate() {
        if guard.reason().trim().is_empty() || guard.reason().chars().any(char::is_control) {
            return Err(fail(format!(
                "guard {index} reason must contain visible text and no control characters"
            )));
        }
        validate_formula(guard.formula(), schema, state).map_err(&fail)?;
        if guard.formula().conditions().iter().any(|c| {
            matches!(
                c,
                Condition::Exists {
                    entity: Term::Input(_),
                    exists: true
                }
            )
        }) {
            return Err(fail(
                "positive Exists on an entity input repeats the input liveness check".into(),
            ));
        }
    }
    effects::validate(schema, state).map_err(&fail)?;
    if let Some(formula) = schema.result_constraint() {
        validate_result_constraint(formula, schema, state).map_err(fail)?;
    }
    Ok(())
}

pub(crate) fn validate_signature(
    schema: &AffordanceSchema,
    state: &StateRegistry,
) -> Result<(), SchemaError> {
    let fail = |issue: String| SchemaError::new(schema.id().clone(), issue);
    let mut ids = HashSet::new();
    let mut input_slots = HashSet::new();
    for parameter in schema.parameters() {
        if !ids.insert(parameter.id().clone()) {
            return Err(fail(format!("duplicate parameter id {}", parameter.id())));
        }
        validate_sort(parameter.sort(), state).map_err(&fail)?;
        if let Some(slot) = parameter.input_slot()
            && !input_slots.insert(slot)
        {
            return Err(fail(format!("duplicate input slot {slot}")));
        }
    }
    validate_dense_slots(ParameterMode::Input, &input_slots).map_err(&fail)?;
    Ok(())
}

fn validate_dense_slots(mode: ParameterMode, slots: &HashSet<u16>) -> Result<(), String> {
    for expected in 0..slots.len() {
        let expected = u16::try_from(expected)
            .map_err(|_| format!("{mode:?} signature exceeds the u16 slot space"))?;
        if !slots.contains(&expected) {
            return Err(format!(
                "{mode:?} slots must be dense from zero; missing {expected}"
            ));
        }
    }
    Ok(())
}

pub(crate) fn validate_formula(
    formula: &Formula,
    schema: &AffordanceSchema,
    state: &StateRegistry,
) -> Result<(), String> {
    validate_conditions(formula, schema, state, false)
}

pub(crate) fn validate_result_constraint(
    formula: &Formula,
    schema: &AffordanceSchema,
    state: &StateRegistry,
) -> Result<(), String> {
    let active = schema.contract().prediction();
    if !active.roles().any(|p| {
        schema
            .parameter(p)
            .is_some_and(|role| role.sort() == &ValueSort::Entity)
            && !active
                .effects()
                .any(|e| matches!(e, crate::schema::Effect::Create {result} if result == p))
    }) {
        return Err("a prediction filter requires an ordinary Entity result".into());
    }
    validate_conditions(formula, schema, state, true)
}

fn validate_conditions(
    formula: &Formula,
    schema: &AffordanceSchema,
    state: &StateRegistry,
    prediction: bool,
) -> Result<(), String> {
    let mut locals = HashMap::new();
    for local in formula.locals() {
        if locals.insert(local.id().clone(), local.sort()).is_some() {
            return Err(format!("duplicate local {}", local.id()));
        }
        if (prediction || formula.reads_gauge()) && *local.sort() != ValueSort::Entity {
            return Err(format!("formula local {} requires Entity", local.id()));
        }
        if *local.sort() == ValueSort::Text {
            return Err(format!("local {} has non-enumerable Text sort", local.id()));
        }
        validate_sort(local.sort(), state)?;
    }

    let scope = if prediction {
        TermScope::Prediction(&locals)
    } else {
        TermScope::Guard(&locals)
    };
    for condition in formula.conditions() {
        validate_condition(condition, schema, state, scope)?;
        if (prediction || formula.reads_gauge())
            && let Condition::Distinct { left, .. } = condition
        {
            require_entity(left, scope, schema, state)?;
        }
    }
    Ok(())
}

fn validate_condition(
    condition: &Condition,
    schema: &AffordanceSchema,
    state: &StateRegistry,
    scope: TermScope<'_>,
) -> Result<(), String> {
    match condition {
        Condition::RelationTarget {
            source,
            relation,
            target,
        } => {
            require_entity(source, scope, schema, state)?;
            if !state.has_relation(relation) {
                return Err(format!("unknown relation {relation}"));
            }
            validate_optional_entity(target, schema, state, scope)
        }
        Condition::ComponentPresent {
            entity, component, ..
        } => {
            require_entity(entity, scope, schema, state)?;
            if !state.has_component(component) {
                return Err(format!("unknown component {component}"));
            }
            Ok(())
        }
        Condition::LocusOf { entity, locus } => {
            require_entity(entity, scope, schema, state)?;
            validate_optional_entity(locus, schema, state, scope)
        }
        Condition::Gauge {
            entity,
            gauge,
            test,
        } => {
            require_entity(entity, scope, schema, state)?;
            if let crate::schema::GaugeTest::Compare(_, other) = test {
                require_entity(other, scope, schema, state)?;
            }
            state
                .validate_gauge_test(gauge, test)
                .map_err(|error| error.to_string())
        }
        Condition::Exists { entity, .. } => require_entity(entity, scope, schema, state),
        Condition::Distinct { left, right } => {
            let left = term_sort(left, scope, schema, state)?;
            let right = term_sort(right, scope, schema, state)?;
            if left != right {
                return Err(format!(
                    "Distinct compares incompatible sorts {left:?} and {right:?}"
                ));
            }
            Ok(())
        }
    }
}

fn validate_optional_entity(
    value: &OptionalEntity,
    schema: &AffordanceSchema,
    state: &StateRegistry,
    scope: TermScope<'_>,
) -> Result<(), String> {
    match value {
        OptionalEntity::Is(term) | OptionalEntity::IsNot(term) => {
            require_entity(term, scope, schema, state)
        }
        OptionalEntity::IsUnset => Ok(()),
    }
}

#[derive(Clone, Copy)]
enum TermScope<'a> {
    Guard(&'a HashMap<crate::schema::LocalId, &'a ValueSort>),
    Prediction(&'a HashMap<crate::schema::LocalId, &'a ValueSort>),
    Effect,
}

fn require_entity(
    term: &Term,
    scope: TermScope<'_>,
    schema: &AffordanceSchema,
    state: &StateRegistry,
) -> Result<(), String> {
    let sort = term_sort(term, scope, schema, state)?;
    if sort != ValueSort::Entity {
        return Err(format!("state position requires Entity, got {sort:?}"));
    }
    Ok(())
}

fn term_sort(
    term: &Term,
    scope: TermScope<'_>,
    schema: &AffordanceSchema,
    state: &StateRegistry,
) -> Result<ValueSort, String> {
    match term {
        Term::Actor => Ok(ValueSort::Entity),
        Term::Input(id) => {
            let parameter = schema
                .parameter(id)
                .ok_or_else(|| format!("undeclared input {id}"))?;
            if parameter.mode() != ParameterMode::Input {
                return Err(format!("{id} is not an input parameter"));
            }
            Ok(parameter.sort().clone())
        }
        Term::Result(id) => {
            if matches!(scope, TermScope::Guard(_)) {
                return Err(format!("result {id} is not available in guards"));
            }
            let parameter = schema
                .parameter(id)
                .ok_or_else(|| format!("undeclared result {id}"))?;
            if matches!(scope, TermScope::Prediction(_))
                && !schema
                    .contract()
                    .prediction()
                    .roles()
                    .any(|role| role == id)
            {
                return Err(format!("result {id} is outside the prediction"));
            }
            if parameter.mode() != ParameterMode::Result {
                return Err(format!("{id} is not a result parameter"));
            }
            Ok(parameter.sort().clone())
        }
        Term::Local(id) => match scope {
            TermScope::Guard(locals) | TermScope::Prediction(locals) => locals
                .get(id)
                .map(|sort| (*sort).clone())
                .ok_or_else(|| format!("undeclared local {id}")),
            TermScope::Effect => Err(format!("local {id} cannot escape into effects")),
        },
        Term::Constant(value) => {
            if let Value::Symbol(symbol) = value
                && !state.has_symbol(symbol)
            {
                return Err(format!(
                    "unknown symbol {} in domain {}",
                    symbol.value(),
                    symbol.domain()
                ));
            }
            Ok(value.sort())
        }
    }
}

fn validate_sort(sort: &ValueSort, state: &StateRegistry) -> Result<(), String> {
    if let ValueSort::Symbol(domain) = sort
        && !state.has_symbol_domain(domain)
    {
        return Err(format!("unknown symbol domain {domain}"));
    }
    Ok(())
}

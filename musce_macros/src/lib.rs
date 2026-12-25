//! Procedural authoring front ends for MUSCE's canonical runtime types.

use std::collections::{HashMap, HashSet};

use proc_macro::TokenStream;
use proc_macro2::{Span, TokenStream as TokenStream2};
use quote::{format_ident, quote};
use syn::ext::IdentExt;
use syn::{Expr, ExprCall, ExprMethodCall, ExprPath, Ident, LitStr, Path, Result};

mod discovery;
mod outcomes;
mod syntax;
use syntax::{Definition, FormulaDecl, GateDecl, ParameterDecl, Sort};

/// Define one app-owned affordance and lower it into MUSCE's canonical schema.
#[proc_macro]
pub fn affordance(input: TokenStream) -> TokenStream {
    match syn::parse::<Definition>(input).and_then(expand) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.into_compile_error().into(),
    }
}

struct Lowering<'a> {
    parameters: HashMap<String, (&'a ParameterDecl, ParameterMode)>,
    relations: Vec<Path>,
    relation_fields: HashMap<String, Ident>,
    components: Vec<Path>,
    component_fields: HashMap<String, Ident>,
    synthetic_local: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ParameterMode {
    Input,
    Result,
}

#[derive(Default)]
struct FormulaChecks {
    reads_gauge: bool,
    non_entity_distinct: Option<Span>,
}

fn require_entity_locals(locals: &HashMap<String, &ParameterDecl>) -> Result<()> {
    for local in locals.values() {
        if !matches!(local.sort, Sort::Entity) {
            return Err(syn::Error::new(
                local.name.span(),
                format!("formula local {} requires Entity", local.name.unraw()),
            ));
        }
    }
    Ok(())
}

impl<'a> Lowering<'a> {
    fn new(inputs: &'a [ParameterDecl], results: &'a [ParameterDecl]) -> Result<Self> {
        if inputs.len() > usize::from(u16::MAX) + 1 {
            return Err(syn::Error::new(
                Span::call_site(),
                "an affordance cannot declare more than 65536 inputs",
            ));
        }
        let mut parameters = HashMap::new();
        for (parameter, mode) in inputs
            .iter()
            .map(|parameter| (parameter, ParameterMode::Input))
            .chain(
                results
                    .iter()
                    .map(|parameter| (parameter, ParameterMode::Result)),
            )
        {
            let name = parameter.name.unraw().to_string();
            if name == "Actor" {
                return Err(syn::Error::new(
                    parameter.name.span(),
                    "Actor is supplied by the execution context and cannot be a parameter",
                ));
            }
            if name.starts_with("__musce_") {
                return Err(syn::Error::new(
                    parameter.name.span(),
                    "parameter names beginning with __musce_ are reserved",
                ));
            }
            if parameters.insert(name.clone(), (parameter, mode)).is_some() {
                return Err(syn::Error::new(
                    parameter.name.span(),
                    format!("duplicate parameter {name:?}"),
                ));
            }
        }
        Ok(Self {
            parameters,
            relations: Vec::new(),
            relation_fields: HashMap::new(),
            components: Vec::new(),
            component_fields: HashMap::new(),
            synthetic_local: 0,
        })
    }

    fn relation(&mut self, path: Path) -> Ident {
        let key = quote!(#path).to_string();
        if let Some(field) = self.relation_fields.get(&key) {
            return field.clone();
        }
        let field = format_ident!("__relation_{}", self.relations.len());
        self.relations.push(path);
        self.relation_fields.insert(key, field.clone());
        field
    }

    fn component(&mut self, path: Path) -> Ident {
        let key = quote!(#path).to_string();
        if let Some(field) = self.component_fields.get(&key) {
            return field.clone();
        }
        let field = format_ident!("__component_{}", self.components.len());
        self.components.push(path);
        self.component_fields.insert(key, field.clone());
        field
    }

    fn term(
        &self,
        expression: &Expr,
        locals: &HashMap<String, &ParameterDecl>,
        allow_results: bool,
    ) -> Result<TokenStream2> {
        let (term, sort) = self.typed_term(expression, locals, allow_results)?;
        if *sort != Sort::Entity {
            return Err(syn::Error::new_spanned(
                expression,
                format!("{:?} is not entity-valued", quote!(#expression).to_string()),
            ));
        }
        Ok(term)
    }

    fn typed_term<'b>(
        &'b self,
        expression: &Expr,
        locals: &HashMap<String, &'b ParameterDecl>,
        allow_results: bool,
    ) -> Result<(TokenStream2, &'b Sort)> {
        let path = expression_path(expression, "expected Actor or a declared value name")?;
        let Some(ident) = path.get_ident() else {
            return Err(syn::Error::new_spanned(
                expression,
                "terms must be Actor or an unqualified declared value name",
            ));
        };
        let name = ident.unraw().to_string();
        if ident == "Actor" {
            return Ok((quote!(::musce::action::schema::Term::Actor), &Sort::Entity));
        }
        if let Some((parameter, mode)) = self.parameters.get(&name) {
            let term = match mode {
                ParameterMode::Input => quote!(::musce::action::schema::Term::Input(
                    ::musce::action::schema::ParameterId::new(#name)
                        .expect("macro-validated input id")
                )),
                ParameterMode::Result if allow_results => {
                    quote!(::musce::action::schema::Term::Result(
                        ::musce::action::schema::ParameterId::new(#name)
                            .expect("macro-validated result id")
                    ))
                }
                ParameterMode::Result => {
                    return Err(syn::Error::new(
                        ident.span(),
                        "result parameters cannot appear in requirements",
                    ));
                }
            };
            return Ok((term, &parameter.sort));
        }
        if let Some(local) = locals.get(&name) {
            let term = quote!(::musce::action::schema::Term::Local(
                ::musce::action::schema::LocalId::new(#name)
                    .expect("macro-validated local id")
            ));
            return Ok((term, &local.sort));
        }
        Err(syn::Error::new(
            ident.span(),
            format!("undeclared value {name:?}"),
        ))
    }

    fn formula(&mut self, formula: &FormulaDecl, allow_results: bool) -> Result<TokenStream2> {
        let mut locals = HashMap::new();
        let expressions = match formula {
            FormulaDecl::One(expression) => vec![expression],
            FormulaDecl::Block { local, conditions } => {
                if let Some(local) = local {
                    validate_identifier(&local.name, "local")?;
                    let name = local.name.unraw().to_string();
                    if name == "Actor" {
                        return Err(syn::Error::new(
                            local.name.span(),
                            "Actor is supplied by the execution context and cannot be a formula local",
                        ));
                    }
                    if name.starts_with("__musce_") {
                        return Err(syn::Error::new(
                            local.name.span(),
                            "local names beginning with __musce_ are reserved",
                        ));
                    }
                    if matches!(local.sort, Sort::Text) {
                        return Err(syn::Error::new(
                            local.name.span(),
                            "Text locals are not enumerable",
                        ));
                    }
                    if self.parameters.contains_key(&name) {
                        return Err(syn::Error::new(
                            local.name.span(),
                            "a formula local cannot shadow a parameter",
                        ));
                    }
                    locals.insert(name, local);
                }
                conditions.iter().collect()
            }
        };

        let mut formula_locals = Vec::new();
        if let FormulaDecl::Block {
            local: Some(local), ..
        } = formula
        {
            let name = local.name.unraw().to_string();
            let sort = local.sort.schema_sort();
            formula_locals.push(quote!(::musce::action::schema::Local::new(
                ::musce::action::schema::LocalId::new(#name)
                    .expect("macro-validated local id"),
                #sort,
            )));
        }
        let mut conditions = Vec::new();
        let mut checks = FormulaChecks::default();
        for expression in expressions {
            let lowered =
                self.lower_condition(expression, &locals, false, allow_results, &mut checks)?;
            formula_locals.extend(lowered.locals);
            conditions.extend(lowered.conditions);
        }
        if allow_results || checks.reads_gauge {
            require_entity_locals(&locals)?;
            if let Some(span) = checks.non_entity_distinct {
                return Err(syn::Error::new(
                    span,
                    "distinct requires Entity operands in prediction filters and formulas that read gauges",
                ));
            }
        }
        Ok(quote!(::musce::action::schema::Formula::new(
            vec![#(#formula_locals),*],
            vec![#(#conditions),*],
        )))
    }

    fn lower_condition(
        &mut self,
        expression: &Expr,
        locals: &HashMap<String, &ParameterDecl>,
        negated: bool,
        allow_results: bool,
        checks: &mut FormulaChecks,
    ) -> Result<LoweredConditions> {
        if let Expr::Call(call) = unparen(expression) {
            let function = expression_path(&call.func, "expected a condition function")?;
            let Some(name) = function.get_ident() else {
                return Err(syn::Error::new_spanned(
                    function,
                    "condition functions must be unqualified",
                ));
            };
            match name.to_string().as_str() {
                "not" => {
                    let argument = one_argument(call, "not")?;
                    return self.lower_condition(argument, locals, !negated, allow_results, checks);
                }
                "distinct" => {
                    if negated {
                        return Err(syn::Error::new_spanned(
                            expression,
                            "the canonical algebra has no equality condition",
                        ));
                    }
                    let [left, right] = two_arguments(call, "distinct")?;
                    let (left, sort) = self.typed_term(left, locals, allow_results)?;
                    let (right, other) = self.typed_term(right, locals, allow_results)?;
                    if sort != other {
                        return Err(syn::Error::new_spanned(
                            expression,
                            "distinct requires the same sort and symbol domain on both sides",
                        ));
                    }
                    if *sort != Sort::Entity {
                        checks.non_entity_distinct.get_or_insert(name.span());
                    }
                    return Ok(LoweredConditions::one(quote!(
                        ::musce::action::schema::Condition::Distinct {
                            left: #left,
                            right: #right,
                        }
                    )));
                }
                "same_locus" => {
                    if negated {
                        return Err(syn::Error::new_spanned(
                            expression,
                            "negated same_locus has no canonical expansion",
                        ));
                    }
                    let [left, right] = two_arguments(call, "same_locus")?;
                    let left = self.term(left, locals, allow_results)?;
                    let right = self.term(right, locals, allow_results)?;
                    let local_name = format!("__musce_same_locus_{}", self.synthetic_local);
                    self.synthetic_local += 1;
                    let local_id = quote!(::musce::action::schema::LocalId::new(#local_name)
                        .expect("generated local id"));
                    return Ok(LoweredConditions {
                        locals: vec![quote!(::musce::action::schema::Local::new(
                            #local_id,
                            ::musce::action::schema::ValueSort::Entity,
                        ))],
                        conditions: vec![
                            quote!(::musce::action::schema::Condition::LocusOf {
                                entity: #left,
                                locus: ::musce::action::schema::OptionalEntity::Is(
                                    ::musce::action::schema::Term::Local(
                                        ::musce::action::schema::LocalId::new(#local_name)
                                            .expect("generated local id")
                                    )
                                ),
                            }),
                            quote!(::musce::action::schema::Condition::LocusOf {
                                entity: #right,
                                locus: ::musce::action::schema::OptionalEntity::Is(
                                    ::musce::action::schema::Term::Local(
                                        ::musce::action::schema::LocalId::new(#local_name)
                                            .expect("generated local id")
                                    )
                                ),
                            }),
                        ],
                    });
                }
                _ => {}
            }
        }

        let Expr::MethodCall(call) = unparen(expression) else {
            return Err(syn::Error::new_spanned(
                expression,
                "unsupported condition; use the closed affordance vocabulary",
            ));
        };
        self.lower_method_condition(call, locals, negated, allow_results, checks)
    }

    fn lower_method_condition(
        &mut self,
        call: &ExprMethodCall,
        locals: &HashMap<String, &ParameterDecl>,
        negated: bool,
        allow_results: bool,
        checks: &mut FormulaChecks,
    ) -> Result<LoweredConditions> {
        let method = call.method.to_string();
        let entity = self.term(&call.receiver, locals, allow_results)?;
        let args: Vec<_> = call.args.iter().collect();
        let condition = match method.as_str() {
            "relation_is" | "relation_is_not" => {
                require_argument_count(call, 2)?;
                let relation = expression_path(args[0], "expected a relation type path")?.clone();
                let field = self.relation(relation);
                let target = self.term(args[1], locals, allow_results)?;
                let is_not = (method == "relation_is_not") ^ negated;
                let target = if is_not {
                    quote!(::musce::action::schema::OptionalEntity::IsNot(#target))
                } else {
                    quote!(::musce::action::schema::OptionalEntity::Is(#target))
                };
                quote!(::musce::action::schema::Condition::RelationTarget {
                    source: #entity,
                    relation: self.#field.clone(),
                    target: #target,
                })
            }
            "has_no_relation" => {
                require_argument_count(call, 1)?;
                if negated {
                    return Err(syn::Error::new_spanned(
                        call,
                        "negating has_no_relation cannot name the required target",
                    ));
                }
                let relation = expression_path(args[0], "expected a relation type path")?.clone();
                let field = self.relation(relation);
                quote!(::musce::action::schema::Condition::RelationTarget {
                    source: #entity,
                    relation: self.#field.clone(),
                    target: ::musce::action::schema::OptionalEntity::IsUnset,
                })
            }
            "has_component" | "has_no_component" => {
                require_argument_count(call, 1)?;
                let component = expression_path(args[0], "expected a component type path")?.clone();
                let field = self.component(component);
                let mut present = method == "has_component";
                if negated {
                    present = !present;
                }
                quote!(::musce::action::schema::Condition::ComponentPresent {
                    entity: #entity,
                    component: self.#field.clone(),
                    present: #present,
                })
            }
            "at_locus" | "not_at_locus" => {
                require_argument_count(call, 1)?;
                let locus = self.term(args[0], locals, allow_results)?;
                let is_not = (method == "not_at_locus") ^ negated;
                let locus = if is_not {
                    quote!(::musce::action::schema::OptionalEntity::IsNot(#locus))
                } else {
                    quote!(::musce::action::schema::OptionalEntity::Is(#locus))
                };
                quote!(::musce::action::schema::Condition::LocusOf {
                    entity: #entity,
                    locus: #locus,
                })
            }
            "has_no_locus" => {
                require_argument_count(call, 0)?;
                if negated {
                    return Err(syn::Error::new_spanned(
                        call,
                        "negating has_no_locus cannot bind the required locus",
                    ));
                }
                quote!(::musce::action::schema::Condition::LocusOf {
                    entity: #entity,
                    locus: ::musce::action::schema::OptionalEntity::IsUnset,
                })
            }
            "gauge_at_least" | "gauge_at_most" | "gauge_is" | "gauge_is_not" | "gauge_is_set"
            | "gauge_is_unset" | "gauge_compare" => {
                let arity = match method.as_str() {
                    "gauge_is_set" | "gauge_is_unset" => 1,
                    "gauge_compare" => 3,
                    _ => 2,
                };
                require_argument_count(call, arity)?;
                let gauge = string_literal(args[0], "gauge id")?;
                let test = match method.as_str() {
                    "gauge_is_set" | "gauge_is_unset" => {
                        if (method == "gauge_is_set") ^ negated {
                            quote!(IsSet)
                        } else {
                            quote!(IsUnset)
                        }
                    }
                    "gauge_compare" => {
                        if negated {
                            return Err(syn::Error::new_spanned(
                                call,
                                "a gauge comparison requires two defined readings",
                            ));
                        }
                        let op = expression_path(args[1], "expected a comparison")?;
                        if !["Eq", "Ne", "Lt", "Le", "Gt", "Ge"]
                            .iter()
                            .any(|name| op.is_ident(*name))
                        {
                            return Err(syn::Error::new_spanned(
                                op,
                                "expected Eq, Ne, Lt, Le, Gt or Ge",
                            ));
                        }
                        let other = self.term(args[2], locals, allow_results)?;
                        quote!(Compare(::musce::action::schema::Comparison::#op, #other))
                    }
                    _ => {
                        let region = string_literal(args[1], "gauge region id")?;
                        let variant = match (method.as_str(), negated) {
                            ("gauge_is", false) | ("gauge_is_not", true) => quote!(Is),
                            ("gauge_is_not", false) | ("gauge_is", true) => quote!(IsNot),
                            ("gauge_at_least", false) => quote!(AtLeast),
                            ("gauge_at_most", false) => quote!(AtMost),
                            _ => {
                                return Err(syn::Error::new_spanned(
                                    call,
                                    "negated gauge bounds include absent readings",
                                ));
                            }
                        };
                        quote!(#variant(::musce::action::schema::GaugeRegionId::new(#region)
                            .expect("macro-validated gauge region id")))
                    }
                };
                checks.reads_gauge = true;
                quote!(::musce::action::schema::Condition::Gauge {
                    entity: #entity,
                    gauge: ::musce::action::GaugeId::new(#gauge),
                    test: ::musce::action::schema::GaugeTest::#test,
                })
            }
            "exists" | "does_not_exist" => {
                require_argument_count(call, 0)?;
                let mut exists = method == "exists";
                if negated {
                    exists = !exists;
                }
                if exists && self.is_input_term(&call.receiver) {
                    return Err(syn::Error::new_spanned(
                        call,
                        "positive existence tests on entity inputs are implicit and not authorable",
                    ));
                }
                quote!(::musce::action::schema::Condition::Exists {
                    entity: #entity,
                    exists: #exists,
                })
            }
            _ => {
                return Err(syn::Error::new(
                    call.method.span(),
                    format!("unsupported affordance condition method {method:?}"),
                ));
            }
        };
        Ok(LoweredConditions::one(condition))
    }

    fn is_input_term(&self, expression: &Expr) -> bool {
        expression_path(expression, "")
            .ok()
            .and_then(Path::get_ident)
            .and_then(|ident| self.parameters.get(&ident.unraw().to_string()))
            .is_some_and(|(_, mode)| *mode == ParameterMode::Input)
    }

    fn lower_effect(
        &mut self,
        expression: &Expr,
        created: &mut HashSet<Ident>,
    ) -> Result<TokenStream2> {
        let Expr::MethodCall(call) = unparen(expression) else {
            return Err(syn::Error::new_spanned(
                expression,
                "effects must use the closed affordance effect vocabulary",
            ));
        };
        let locals = HashMap::new();
        let entity = self.term(&call.receiver, &locals, true)?;
        let args: Vec<_> = call.args.iter().collect();
        let method = call.method.to_string();
        match method.as_str() {
            "set_relation" => {
                require_argument_count(call, 2)?;
                let relation = expression_path(args[0], "expected a relation type path")?.clone();
                let field = self.relation(relation);
                let target = self.term(args[1], &locals, true)?;
                Ok(quote!(::musce::action::schema::Effect::SetRelation {
                    source: #entity,
                    relation: self.#field.clone(),
                    target: #target,
                }))
            }
            "clear_relation" => {
                require_argument_count(call, 1)?;
                let relation = expression_path(args[0], "expected a relation type path")?.clone();
                let field = self.relation(relation);
                Ok(quote!(::musce::action::schema::Effect::ClearRelation {
                    source: #entity,
                    relation: self.#field.clone(),
                }))
            }
            "set_component" | "remove_component" => {
                require_argument_count(call, 1)?;
                let component = expression_path(args[0], "expected a component type path")?.clone();
                let field = self.component(component);
                let variant = if method == "set_component" {
                    quote!(SetComponent)
                } else {
                    quote!(RemoveComponent)
                };
                Ok(quote!(::musce::action::schema::Effect::#variant {
                    entity: #entity,
                    component: self.#field.clone(),
                }))
            }
            "set_locus" => {
                require_argument_count(call, 1)?;
                let locus = self.term(args[0], &locals, true)?;
                Ok(quote!(::musce::action::schema::Effect::SetLocus {
                    entity: #entity,
                    locus: #locus,
                }))
            }
            "clear_locus" => {
                require_argument_count(call, 0)?;
                Ok(quote!(::musce::action::schema::Effect::ClearLocus {
                    entity: #entity,
                }))
            }
            "set_gauge" | "clear_gauge" => {
                let set = method == "set_gauge";
                require_argument_count(call, if set { 2 } else { 1 })?;
                let gauge = string_literal(args[0], "gauge id")?;
                let fields = quote!(entity: #entity, gauge: ::musce::action::GaugeId::new(#gauge));
                if set {
                    let value = string_literal(args[1], "gauge value")?;
                    Ok(quote!(::musce::action::schema::Effect::SetGauge {
                        #fields, value: ::musce::action::schema::GaugeRegionId::new(#value).expect("validated gauge value")
                    }))
                } else {
                    Ok(quote!(::musce::action::schema::Effect::ClearGauge { #fields }))
                }
            }
            "shift_gauge" => {
                require_argument_count(call, 2)?;
                let gauge = string_literal(args[0], "gauge id")?;
                let direction = expression_path(args[1], "expected Up or Down")?;
                let Some(direction) = direction.get_ident() else {
                    return Err(syn::Error::new_spanned(direction, "expected Up or Down"));
                };
                let direction = match direction.to_string().as_str() {
                    "Up" => quote!(::musce::action::GaugeDirection::Up),
                    "Down" => quote!(::musce::action::GaugeDirection::Down),
                    _ => return Err(syn::Error::new(direction.span(), "expected Up or Down")),
                };
                Ok(quote!(::musce::action::schema::Effect::ShiftGauge {
                    entity: #entity,
                    gauge: ::musce::action::GaugeId::new(#gauge),
                    direction: #direction,
                }))
            }
            "create" => {
                require_argument_count(call, 0)?;
                let path = expression_path(&call.receiver, "create must name a result parameter")?;
                let Some(result) = path.get_ident() else {
                    return Err(syn::Error::new_spanned(
                        path,
                        "create must name a result parameter",
                    ));
                };
                let name = result.unraw().to_string();
                match self.parameters.get(&name) {
                    Some((parameter, ParameterMode::Result))
                        if matches!(parameter.sort, Sort::Entity) => {}
                    _ => {
                        return Err(syn::Error::new(
                            result.span(),
                            "create must name an entity result parameter",
                        ));
                    }
                }
                created.insert(result.unraw());
                Ok(quote!(::musce::action::schema::Effect::Create {
                    result: ::musce::action::schema::ParameterId::new(#name)
                        .expect("macro-validated result id"),
                }))
            }
            "destroy" => {
                require_argument_count(call, 0)?;
                Ok(quote!(::musce::action::schema::Effect::Destroy {
                    entity: #entity,
                }))
            }
            _ => Err(syn::Error::new(
                call.method.span(),
                format!("unsupported affordance effect method {method:?}"),
            )),
        }
    }
}

struct LoweredConditions {
    locals: Vec<TokenStream2>,
    conditions: Vec<TokenStream2>,
}

impl LoweredConditions {
    fn one(condition: TokenStream2) -> Self {
        Self {
            locals: Vec::new(),
            conditions: vec![condition],
        }
    }
}

fn expand(definition: Definition) -> Result<TokenStream2> {
    validate_identifier(&definition.name, "affordance")?;
    let results = outcomes::roles(&definition)?;
    let mut lowering = Lowering::new(&definition.inputs, &results)?;

    let mut guards = Vec::new();
    for guard in &definition.guards {
        let formula = lowering.formula(&guard.formula, false)?;
        let reason = &guard.reason;
        guards.push(quote!(::musce::action::schema::Guard::new(#formula, #reason)));
    }

    let contract = outcomes::contract(&definition, &mut lowering)?;
    let result_constraint = if let Some((_, formula)) = &definition.result_constraint {
        lowering.select_roles(&definition, &definition.intent);
        let formula = lowering.formula(formula, true)?;
        Some(quote!(.with_result_constraint(#formula)))
    } else {
        None
    };

    let resolution = match definition.resolution.to_string().as_str() {
        "Deterministic" => quote!(::musce::action::schema::Resolution::Deterministic),
        "Contested" => quote!(::musce::action::schema::Resolution::Contested),
        "Opaque" => quote!(::musce::action::schema::Resolution::Opaque),
        _ => {
            return Err(syn::Error::new(
                definition.resolution.span(),
                "resolution must be Deterministic, Contested, or Opaque",
            ));
        }
    };

    let visibility = &definition.visibility;
    let name = &definition.name;
    let affordance_name = name.unraw().to_string();
    let display_name = pascal_case(&affordance_name);
    let generated_ident = |value: &str, kind: &str| {
        syn::parse_str::<Ident>(value).map_err(|_| {
            syn::Error::new(
                name.span(),
                format!("invalid affordance {kind} name {value:?}"),
            )
        })
    };
    let type_name = generated_ident(&display_name, "type")?;
    let inputs_name = format_ident!("{}Inputs", type_name);
    let results_name = format_ident!("{}Results", type_name);
    let const_name = generated_ident(&affordance_name.to_uppercase(), "constant")?;
    let action_name = format_ident!("{}_action", affordance_name);
    let discovery = discovery::expand(&definition)?;

    let input_fields = definition.inputs.iter().map(|parameter| {
        let name = &parameter.name;
        let ty = parameter.sort.rust_type();
        quote!(#visibility #name: #ty)
    });
    let (result_type, encode_results) = outcomes::generate(&definition, &results_name);
    let schema_parameters = definition
        .inputs
        .iter()
        .enumerate()
        .map(|(slot, p)| schema_parameter(p, Some(slot as u16)))
        .chain(results.iter().map(|p| schema_parameter(p, None)));

    let input_names: Vec<_> = definition.inputs.iter().map(|p| &p.name).collect();
    let action_arguments = definition.inputs.iter().map(|parameter| {
        let name = &parameter.name;
        let ty = parameter.sort.rust_type();
        quote!(#name: #ty)
    });
    let decoded_inputs = definition.inputs.iter().map(decode_input);
    let input_values = definition.inputs.iter().map(|parameter| {
        let field = &parameter.name;
        encode_value(&parameter.sort, quote!(#field))
    });
    // HashMap iteration would make expansion nondeterministic; field order follows dependency order.
    let relation_fields: Vec<_> = (0..lowering.relations.len())
        .map(|index| format_ident!("__relation_{index}"))
        .collect();
    let component_fields: Vec<_> = (0..lowering.components.len())
        .map(|index| format_ident!("__component_{index}"))
        .collect();
    let relation_types = &lowering.relations;
    let component_types = &lowering.components;

    // Keep generated arguments distinct from authored capability names and callback paths.
    let binding = |name| Ident::new(name, Span::mixed_site());
    let state = binding("state");
    let world = binding("world");
    let actor = binding("actor");
    let inputs = binding("inputs");
    let ctx = binding("ctx");
    let results = binding("results");
    let observations = binding("observations");

    let (cap_field, cap_argument, gate) = match &definition.gate {
        GateDecl::Open => (quote!(), quote!(), quote!(::musce::action::Gate::Open)),
        GateDecl::Cap(cap) => (
            quote!(__gate_cap: ::musce::action::CapId,),
            quote!(, #cap: ::musce::action::CapId),
            quote!(::musce::action::Gate::Cap(self.__gate_cap)),
        ),
    };
    let cap_init = match &definition.gate {
        GateDecl::Open => quote!(),
        GateDecl::Cap(cap) => quote!(__gate_cap: #cap,),
    };

    let (observations_type, observe) = match &definition.observation {
        Some(observation) => {
            let ty = &observation.ty;
            let function = &observation.function;
            (quote!(#ty), quote!(#function(#world, #actor, #inputs)))
        }
        None => (quote!(()), quote!({})),
    };
    let execute = &definition.execute;
    let narrate = match &definition.narrate {
        Some(function) => quote!(#function(#ctx, #inputs, #results, #observations)),
        None => quote! {
            let _ = (#ctx, #inputs, #results, #observations);
        },
    };

    Ok(quote! {
        #visibility const #const_name: &str = #affordance_name;

        #[derive(Clone, Debug, PartialEq, Eq)]
        #visibility struct #inputs_name {
            #(#input_fields,)*
        }

        #[derive(Clone, Debug, PartialEq, Eq)]
        #result_type

        #visibility struct #type_name {
            #(#relation_fields: ::musce::action::schema::RelationId,)*
            #(#component_fields: ::musce::action::schema::ComponentId,)*
            #cap_field
        }

        impl #type_name {
            #visibility fn register(
                #state: &mut ::musce::action::state::StateRegistry
                #cap_argument
            ) -> ::std::result::Result<
                Self,
                ::musce::action::state::StateRegistrationError,
            > {
                Ok(Self {
                    #(#relation_fields: #state.register_relation::<#relation_types>()?,)*
                    #(#component_fields: #state.register_component::<#component_types>()?,)*
                    #cap_init
                })
            }
        }

        #visibility fn #action_name(
            __musce_actor: ::musce::world::EntityId,
            #(#action_arguments,)*
        ) -> ::musce::action::schema::Action {
            ::musce::action::schema::Action::new(
                ::musce::action::schema::AffordanceId::new(#const_name)
                    .expect("macro-validated affordance id"),
                __musce_actor,
                vec![#(#input_values),*],
            )
        }

        impl ::musce::action::AffordanceDefinition for #type_name {
            type Inputs = #inputs_name;
            type Results = #results_name;
            type Observations = #observations_type;

            fn schema(&self) -> ::musce::action::schema::AffordanceSchema {
                ::musce::action::schema::AffordanceSchema::new(
                    ::musce::action::schema::AffordanceId::new(#const_name)
                        .expect("macro-validated affordance id"),
                    #display_name,
                    vec![#(#schema_parameters),*],
                    vec![#(#guards),*],
                    #contract,
                    #gate,
                    #resolution,
                )#result_constraint #discovery
            }

            fn decode_inputs(
                &self,
                action: &::musce::action::schema::Action,
            ) -> ::std::result::Result<Self::Inputs, ::musce::action::AdapterError> {
                let [#(#input_names),*] = action.inputs() else {
                    return Err(::musce::action::AdapterError::new(concat!(
                        #affordance_name,
                        " received the wrong number of inputs",
                    )));
                };
                Ok(#inputs_name {
                    #(#decoded_inputs,)*
                })
            }

            fn observe(
                &self,
                #world: &::musce::world::World,
                #actor: ::musce::world::EntityId,
                #inputs: &Self::Inputs,
            ) -> Self::Observations {
                #observe
            }

            fn execute(
                &self,
                #ctx: &mut ::musce::action::PerformCtx<'_>,
                #inputs: &Self::Inputs,
            ) -> ::musce::action::TypedHandlerOutcome<Self::Results> {
                #execute(#ctx, #inputs)
            }

            fn encode_results(
                &self,
                results: &Self::Results,
            ) -> ::std::result::Result<::musce::action::schema::ActionResults, ::musce::action::AdapterError> {
                Ok(#encode_results)
            }

            fn narrate(
                &self,
                #ctx: &mut ::musce::action::NarrationCtx<'_>,
                #inputs: &Self::Inputs,
                #results: &Self::Results,
                #observations: &Self::Observations,
            ) {
                #narrate
            }
        }
    })
}

fn schema_parameter(parameter: &ParameterDecl, slot: Option<u16>) -> TokenStream2 {
    let name = parameter.name.unraw().to_string();
    let sort = parameter.sort.schema_sort();
    let slot = match slot {
        Some(n) => quote!(::core::option::Option::Some(#n)),
        None => quote!(::core::option::Option::None),
    };
    quote!(::musce::action::schema::Parameter::new(
        ::musce::action::schema::ParameterId::new(#name)
            .expect("macro-validated parameter id"),
        #name,
        #sort,
        #slot,
    ).expect("macro-validated parameter declaration"))
}

fn decode_input(parameter: &ParameterDecl) -> TokenStream2 {
    let name = &parameter.name;
    let label = name.unraw().to_string();
    match &parameter.sort {
        Sort::Entity => quote!(
            #name: #name.as_entity().ok_or_else(||
                ::musce::action::AdapterError::new(concat!(#label, " was not an entity"))
            )?
        ),
        Sort::Text => quote!(
            #name: match #name {
                ::musce::action::schema::Value::Text(value) => value.to_string(),
                _ => return Err(::musce::action::AdapterError::new(concat!(
                    #label,
                    " was not text",
                ))),
            }
        ),
        Sort::Symbol(domain) => quote!(
            #name: match #name {
                ::musce::action::schema::Value::Symbol(value)
                    if value.domain().as_str() == #domain => value.clone(),
                _ => return Err(::musce::action::AdapterError::new(concat!(
                    #label,
                    " was not a member of its declared symbol domain",
                ))),
            }
        ),
    }
}

fn encode_value(sort: &Sort, value: TokenStream2) -> TokenStream2 {
    match sort {
        Sort::Entity => quote!(::musce::action::schema::Value::Entity(#value)),
        Sort::Text => quote!(::musce::action::schema::Value::text(#value.clone())),
        Sort::Symbol(_) => quote!(::musce::action::schema::Value::Symbol(#value.clone())),
    }
}

fn expression_path<'a>(expression: &'a Expr, message: &str) -> Result<&'a Path> {
    match unparen(expression) {
        Expr::Path(ExprPath {
            qself: None, path, ..
        }) => Ok(path),
        _ => Err(syn::Error::new_spanned(expression, message)),
    }
}

fn unparen(expression: &Expr) -> &Expr {
    match expression {
        Expr::Paren(paren) => unparen(&paren.expr),
        _ => expression,
    }
}

fn one_argument<'a>(call: &'a ExprCall, function: &str) -> Result<&'a Expr> {
    if call.args.len() != 1 {
        return Err(syn::Error::new_spanned(
            call,
            format!("{function} expects one argument"),
        ));
    }
    Ok(&call.args[0])
}

fn two_arguments<'a>(call: &'a ExprCall, function: &str) -> Result<[&'a Expr; 2]> {
    if call.args.len() != 2 {
        return Err(syn::Error::new_spanned(
            call,
            format!("{function} expects two arguments"),
        ));
    }
    Ok([&call.args[0], &call.args[1]])
}

fn require_argument_count(call: &ExprMethodCall, expected: usize) -> Result<()> {
    if call.args.len() == expected {
        Ok(())
    } else {
        Err(syn::Error::new_spanned(
            call,
            format!("{} expects {expected} argument(s)", call.method),
        ))
    }
}

fn string_literal<'a>(expression: &'a Expr, kind: &str) -> Result<&'a LitStr> {
    match unparen(expression) {
        Expr::Lit(literal) => match &literal.lit {
            syn::Lit::Str(value) => {
                validate_stable_name(value, kind)?;
                Ok(value)
            }
            _ => Err(syn::Error::new_spanned(
                expression,
                format!("{kind} must be a string literal"),
            )),
        },
        _ => Err(syn::Error::new_spanned(
            expression,
            format!("{kind} must be a string literal"),
        )),
    }
}

fn validate_identifier(identifier: &Ident, kind: &str) -> Result<()> {
    validate_stable_text(&identifier.to_string(), identifier.span(), kind)
}

fn validate_stable_name(value: &LitStr, kind: &str) -> Result<()> {
    validate_stable_text(&value.value(), value.span(), kind)
}

fn validate_stable_text(value: &str, span: Span, kind: &str) -> Result<()> {
    if value.is_empty() || value.chars().any(|c| c.is_whitespace() || c.is_control()) {
        Err(syn::Error::new(
            span,
            format!("{kind} must be nonempty and contain no whitespace or control characters"),
        ))
    } else {
        Ok(())
    }
}

fn pascal_case(value: &str) -> String {
    value
        .split('_')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut characters = part.chars();
            match characters.next() {
                Some(first) => first.to_uppercase().chain(characters).collect(),
                None => String::new(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests;

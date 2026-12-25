use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::parse::{Parse, ParseStream};
use syn::{Expr, Ident, LitStr, Path, Result, Token, Type, Visibility, braced, parenthesized};

mod kw {
    syn::custom_keyword!(discover);
    syn::custom_keyword!(requires);
    syn::custom_keyword!(guarantees);
    syn::custom_keyword!(intent);
    syn::custom_keyword!(predict_when);
    syn::custom_keyword!(outcomes);
    syn::custom_keyword!(exhaustive);
    syn::custom_keyword!(gate);
    syn::custom_keyword!(resolution);
    syn::custom_keyword!(observe);
    syn::custom_keyword!(via);
    syn::custom_keyword!(execute);
    syn::custom_keyword!(narrate);
    syn::custom_keyword!(exists);
    syn::custom_keyword!(all);
}

pub(crate) struct Definition {
    pub(crate) visibility: Visibility,
    pub(crate) name: Ident,
    pub(crate) inputs: Vec<ParameterDecl>,
    pub(crate) guarantees: Part,
    pub(crate) templates: Vec<(Ident, LitStr)>,
    pub(crate) intent: Part,
    pub(crate) result_constraint: Option<(Span, FormulaDecl)>,
    pub(crate) outcomes: Vec<(Ident, Part)>,
    pub(crate) exhaustive: bool,
    pub(crate) discover: Option<LitStr>,
    pub(crate) guards: Vec<GuardDecl>,
    pub(crate) gate: GateDecl,
    pub(crate) resolution: Ident,
    pub(crate) observation: Option<ObservationDecl>,
    pub(crate) execute: Path,
    pub(crate) narrate: Option<Path>,
}

impl Parse for Definition {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        let visibility = input.parse()?;
        let name: Ident = input.parse()?;

        let parameters;
        parenthesized!(parameters in input);
        let inputs = parameters
            .parse_terminated(ParameterDecl::parse, Token![,])?
            .into_iter()
            .collect();

        let body;
        braced!(body in input);

        let discover = if body.peek(kw::discover) {
            body.parse::<kw::discover>()?;
            let usage = body.parse()?;
            body.parse::<Token![;]>()?;
            Some(usage)
        } else {
            None
        };

        let mut guards = Vec::new();
        if body.peek(kw::requires) {
            body.parse::<kw::requires>()?;
            let guard_body;
            braced!(guard_body in body);
            while !guard_body.is_empty() {
                guards.push(guard_body.parse()?);
            }
        }
        let mut guarantees: Part = if body.peek(kw::guarantees) {
            body.parse::<kw::guarantees>()?;
            body.parse()?
        } else {
            Part::default()
        };
        let mut intent = if body.peek(kw::intent) {
            body.parse::<kw::intent>()?;
            Some(body.parse::<Part>()?)
        } else {
            None
        };
        // Inherited outcomes promise creation. Template defaults belong only to prediction.
        let mut templates = Vec::new();
        for part in std::iter::once(&mut guarantees).chain(intent.iter_mut()) {
            crate::outcomes::take_templates(part, &mut templates)?;
        }
        let result_constraint = if body.peek(kw::predict_when) {
            let keyword = body.parse::<kw::predict_when>()?;
            let formula = body.parse()?;
            body.parse::<Token![;]>()?;
            Some((keyword.span, formula))
        } else {
            None
        };
        let exhaustive = body.parse::<Option<kw::exhaustive>>()?.is_some();
        let mut outcomes = Vec::new();
        if exhaustive || body.peek(kw::outcomes) {
            body.parse::<kw::outcomes>()?;
            let rows;
            braced!(rows in body);
            while !rows.is_empty() {
                let id = rows.parse()?;
                let part = if rows.peek(Token![=]) {
                    rows.parse::<Token![=]>()?;
                    let keyword = rows.parse::<kw::intent>()?;
                    let mut part = intent.clone().ok_or_else(|| {
                        syn::Error::new(keyword.span, "declare intent before inheriting it")
                    })?;
                    if rows.peek(Token![;]) {
                        rows.parse::<Token![;]>()?;
                    } else {
                        let extra;
                        braced!(extra in rows);
                        part.effects.extend(parse_expressions(&extra)?);
                    }
                    part
                } else {
                    rows.parse()?
                };
                outcomes.push((id, part));
            }
            if exhaustive && outcomes.is_empty() {
                return Err(rows.error("an exhaustive table needs an outcome"));
            }
        }
        let intent = intent.unwrap_or_default();

        body.parse::<kw::gate>()?;
        let gate = body.parse()?;
        body.parse::<Token![;]>()?;

        body.parse::<kw::resolution>()?;
        let resolution = body.parse()?;
        body.parse::<Token![;]>()?;

        let observation = if body.peek(kw::observe) {
            Some(body.parse()?)
        } else {
            None
        };

        body.parse::<kw::execute>()?;
        let execute = body.parse()?;
        body.parse::<Token![;]>()?;

        let narrate = if body.peek(kw::narrate) {
            body.parse::<kw::narrate>()?;
            let path = body.parse()?;
            body.parse::<Token![;]>()?;
            Some(path)
        } else {
            None
        };

        if !body.is_empty() {
            return Err(body.error("unexpected affordance declaration item"));
        }
        if !input.is_empty() {
            return Err(input.error("expected exactly one affordance declaration"));
        }

        Ok(Self {
            visibility,
            name,
            inputs,
            guarantees,
            templates,
            intent,
            result_constraint,
            outcomes,
            exhaustive,
            discover,
            guards,
            gate,
            resolution,
            observation,
            execute,
            narrate,
        })
    }
}

#[derive(Clone, Default)]
pub(crate) struct Part {
    pub(crate) roles: Vec<ParameterDecl>,
    pub(crate) effects: Vec<Expr>,
}

impl Parse for Part {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        let roles = if input.peek(Token![->]) {
            input.parse::<Token![->]>()?;
            let parameters;
            parenthesized!(parameters in input);
            parameters
                .parse_terminated(ParameterDecl::parse, Token![,])?
                .into_iter()
                .collect()
        } else {
            Vec::new()
        };
        let body;
        braced!(body in input);
        Ok(Self {
            roles,
            effects: parse_expressions(&body)?,
        })
    }
}

#[derive(Clone)]
pub(crate) struct ParameterDecl {
    pub(crate) name: Ident,
    pub(crate) sort: Sort,
}

impl Parse for ParameterDecl {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        let name: Ident = input.parse()?;
        input.parse::<Token![:]>()?;
        let sort = input.parse()?;
        Ok(Self { name, sort })
    }
}

#[derive(Clone)]
pub(crate) enum Sort {
    Entity,
    Text,
    Symbol(LitStr),
}

impl PartialEq for Sort {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Text, Self::Text) | (Self::Entity, Self::Entity) => true,
            (Self::Symbol(a), Self::Symbol(b)) => a.value() == b.value(),
            _ => false,
        }
    }
}

impl Sort {
    fn parse_named(input: ParseStream<'_>, name: Ident) -> Result<Self> {
        match name.to_string().as_str() {
            "Entity" => Ok(Self::Entity),
            "Text" => Ok(Self::Text),
            "Symbol" => {
                let domain;
                parenthesized!(domain in input);
                let value = domain.parse()?;
                crate::validate_stable_name(&value, "symbol domain id")?;
                if !domain.is_empty() {
                    return Err(domain.error("Symbol expects one string-literal domain id"));
                }
                Ok(Self::Symbol(value))
            }
            _ => Err(syn::Error::new(
                name.span(),
                "expected Entity, Text, or Symbol(\"domain\")",
            )),
        }
    }

    pub(crate) fn rust_type(&self) -> TokenStream {
        match self {
            Self::Entity => quote!(::musce::world::EntityId),
            Self::Text => quote!(::std::string::String),
            Self::Symbol(_) => quote!(::musce::action::schema::SymbolValue),
        }
    }

    pub(crate) fn schema_sort(&self) -> TokenStream {
        match self {
            Self::Entity => quote!(::musce::action::schema::ValueSort::Entity),
            Self::Text => quote!(::musce::action::schema::ValueSort::Text),
            Self::Symbol(domain) => quote!(::musce::action::schema::ValueSort::Symbol(
                ::musce::action::schema::SymbolDomainId::new(#domain)
                    .expect("macro-validated symbol domain id")
            )),
        }
    }
}

impl Parse for Sort {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        let name = input.parse()?;
        Self::parse_named(input, name)
    }
}

pub(crate) enum FormulaDecl {
    One(Expr),
    Block {
        local: Option<ParameterDecl>,
        conditions: Vec<Expr>,
    },
}

pub(crate) struct GuardDecl {
    pub(crate) formula: FormulaDecl,
    pub(crate) reason: LitStr,
}

impl Parse for FormulaDecl {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        let formula = if input.peek(kw::exists) && input.peek2(syn::token::Paren) {
            input.parse::<kw::exists>()?;
            let binder;
            parenthesized!(binder in input);
            let local: ParameterDecl = binder.parse()?;
            if !binder.is_empty() {
                return Err(binder.error("exists expects one local declaration"));
            }
            let conditions;
            braced!(conditions in input);
            FormulaDecl::Block {
                local: Some(local),
                conditions: parse_expressions(&conditions)?,
            }
        } else if input.peek(kw::all) && input.peek2(syn::token::Brace) {
            input.parse::<kw::all>()?;
            let conditions;
            braced!(conditions in input);
            FormulaDecl::Block {
                local: None,
                conditions: parse_expressions(&conditions)?,
            }
        } else {
            FormulaDecl::One(parse_expression(input)?)
        };
        Ok(formula)
    }
}

impl Parse for GuardDecl {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        let formula = input.parse()?;
        input.parse::<Token![=>]>()?;
        let reason: LitStr = input.parse()?;
        let text = reason.value();
        if text.trim().is_empty() || text.chars().any(char::is_control) {
            return Err(syn::Error::new(
                reason.span(),
                "guard reason must contain visible text and no control characters",
            ));
        }
        input.parse::<Token![;]>()?;
        Ok(Self { formula, reason })
    }
}

fn parse_expressions(input: ParseStream<'_>) -> Result<Vec<Expr>> {
    Ok(input
        .parse_terminated(parse_expression, Token![;])?
        .into_iter()
        .collect())
}

fn parse_expression(input: ParseStream<'_>) -> Result<Expr> {
    let expression = input.parse()?;
    validate_expression(&expression)?;
    Ok(expression)
}

// Check syntax that template extraction and lowering would otherwise discard.
fn validate_expression(expression: &Expr) -> Result<()> {
    let attrs = match expression {
        Expr::Paren(paren) => {
            validate_expression(&paren.expr)?;
            &paren.attrs
        }
        Expr::Call(call) => {
            validate_expression(&call.func)?;
            call.args.iter().try_for_each(validate_expression)?;
            &call.attrs
        }
        Expr::MethodCall(call) => {
            if let Some(args) = &call.turbofish {
                return Err(syn::Error::new_spanned(
                    args,
                    "affordance methods do not accept generic arguments",
                ));
            }
            validate_expression(&call.receiver)?;
            call.args.iter().try_for_each(validate_expression)?;
            &call.attrs
        }
        Expr::Path(path) => &path.attrs,
        Expr::Lit(literal) => &literal.attrs,
        _ => return Ok(()),
    };
    if let Some(attr) = attrs.first() {
        return Err(syn::Error::new_spanned(
            attr,
            "affordance expressions do not support attributes",
        ));
    }
    Ok(())
}

pub(crate) enum GateDecl {
    Open,
    Cap(Ident),
}

impl Parse for GateDecl {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        let kind: Ident = input.parse()?;
        match kind.to_string().as_str() {
            "Open" => Ok(Self::Open),
            "Cap" => {
                let cap;
                parenthesized!(cap in input);
                let name = cap.parse()?;
                if !cap.is_empty() {
                    return Err(cap.error("Cap expects one constructor parameter name"));
                }
                Ok(Self::Cap(name))
            }
            _ => Err(syn::Error::new(
                kind.span(),
                "gate must be Open or Cap(parameter_name)",
            )),
        }
    }
}

pub(crate) struct ObservationDecl {
    pub(crate) ty: Type,
    pub(crate) function: Path,
}

impl Parse for ObservationDecl {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        input.parse::<kw::observe>()?;
        let ty = input.parse()?;
        input.parse::<kw::via>()?;
        let function = input.parse()?;
        input.parse::<Token![;]>()?;
        Ok(Self { ty, function })
    }
}

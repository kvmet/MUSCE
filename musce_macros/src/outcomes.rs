use super::*;
use syntax::Part;

pub(super) fn roles(def: &Definition) -> Result<Vec<ParameterDecl>> {
    let mut results: Vec<ParameterDecl> = Vec::new();
    for part in [&def.guarantees, &def.intent]
        .into_iter()
        .chain(def.outcomes.iter().map(|(_, p)| p))
    {
        let mut declared = HashSet::new();
        for role in &part.roles {
            let name = role.name.unraw();
            if !declared.insert(name.clone()) {
                return Err(syn::Error::new(name.span(), "duplicate result role"));
            }
            if let Some(old) = results.iter().find(|p| p.name.unraw() == name) {
                let same = match (&old.sort, &role.sort) {
                    (Sort::Text, Sort::Text) | (Sort::Entity, Sort::Entity) => true,
                    (Sort::Symbol(a), Sort::Symbol(b)) => a.value() == b.value(),
                    _ => false,
                };
                if !same {
                    return Err(syn::Error::new(
                        name.span(),
                        "conflicting sorts for result role",
                    ));
                }
            } else {
                results.push(role.clone());
            }
        }
    }
    Ok(results)
}

fn role_id(role: &ParameterDecl) -> TokenStream2 {
    let name = role.name.unraw().to_string();
    quote!(::musce::action::schema::ParameterId::new(#name).expect("validated role"))
}

pub(super) fn take_templates(part: &mut Part, templates: &mut Vec<(Ident, LitStr)>) -> Result<()> {
    for mut effect in &mut part.effects {
        while let Expr::Paren(paren) = effect {
            effect = &mut paren.expr;
        }
        let Expr::MethodCall(call) = effect else {
            continue;
        };
        if call.method != "create" || call.args.is_empty() {
            continue;
        }
        require_argument_count(call, 1)?;
        let message = "create must name a result parameter";
        let role = expression_path(&call.receiver, message)?
            .get_ident()
            .ok_or_else(|| syn::Error::new_spanned(&call.receiver, message))?
            .unraw();
        if templates.iter().any(|(other, _)| *other == role) {
            return Err(syn::Error::new(
                role.span(),
                "duplicate template for result role",
            ));
        }
        let id = string_literal(&call.args[0], "template id")?.clone();
        templates.push((role, id));
        call.args.clear();
    }
    Ok(())
}

impl Lowering<'_> {
    pub(super) fn select_roles(&mut self, def: &Definition, part: &Part) {
        self.parameters.retain(|name, (_, mode)| {
            *mode == ParameterMode::Input
                || def
                    .guarantees
                    .roles
                    .iter()
                    .chain(&part.roles)
                    .any(|p| p.name.unraw() == name.as_str())
        });
    }
}

pub(super) fn contract(def: &Definition, lowering: &mut Lowering<'_>) -> Result<TokenStream2> {
    let templates = def.templates.iter().map(|(role, id)| {
        let role = role.to_string();
        quote!((
            ::musce::action::schema::ParameterId::new(#role).expect("validated role"),
            ::musce::action::schema::TemplateId::new(#id).expect("validated template id")
        ))
    });
    let mut part = |part: &Part, created: &mut HashSet<Ident>| -> Result<TokenStream2> {
        let all = lowering.parameters.clone();
        lowering.select_roles(def, part);
        let effects = part
            .effects
            .iter()
            .map(|e| lowering.lower_effect(e, created))
            .collect::<Result<Vec<_>>>()?;
        lowering.parameters = all;
        let roles = part.roles.iter().map(role_id);
        Ok(quote!(::musce::action::schema::Clauses {
            roles: vec![#(#roles),*],
            effects: vec![#(#effects),*]
        }))
    };
    let mut created = HashSet::new();
    let guarantees = part(&def.guarantees, &mut created)?;
    let intent = part(&def.intent, &mut created)?;
    if let Some((span, _)) = &def.result_constraint
        && !def
            .guarantees
            .roles
            .iter()
            .chain(&def.intent.roles)
            .any(|role| matches!(role.sort, Sort::Entity) && !created.contains(&role.name.unraw()))
    {
        return Err(syn::Error::new(
            *span,
            "predict_when requires an ordinary Entity result",
        ));
    }
    let exhaustive = def.exhaustive;
    let mut variants = HashSet::new();
    if !exhaustive {
        variants.insert("Other".to_owned());
        if !def.outcomes.is_empty()
            && let Some(role) = def
                .guarantees
                .roles
                .iter()
                .find(|r| r.name.unraw() == "outcome")
        {
            return Err(syn::Error::new(
                role.name.span(),
                "the open Other variant uses outcome for the reported ID",
            ));
        }
    }
    let mut rows = Vec::new();
    for (id, row) in &def.outcomes {
        let name = id.unraw().to_string();
        let variant = pascal_case(&name);
        if syn::parse_str::<Ident>(&variant).is_err() || !variants.insert(variant) {
            return Err(syn::Error::new(
                id.span(),
                "invalid or duplicate outcome variant",
            ));
        }
        let clauses = part(row, &mut HashSet::new())?;
        rows.push(quote!((::musce::action::schema::OutcomeId::new(#name).expect("validated outcome"),#clauses)));
    }
    Ok(quote!(::musce::action::schema::Contract {
        templates: vec![#(#templates),*], guarantees: #guarantees, intent: #intent, outcomes: vec![#(#rows),*], exhaustive: #exhaustive
    }))
}

fn binding(role: &ParameterDecl, value: TokenStream2) -> TokenStream2 {
    let id = role_id(role);
    let value = encode_value(&role.sort, value);
    quote!((#id,#value))
}

pub(super) fn generate(def: &Definition, ty: &Ident) -> (TokenStream2, TokenStream2) {
    let vis = &def.visibility;
    let guaranteed = &def.guarantees.roles;
    let new = quote!(::musce::action::schema::ActionResults::new);
    if def.outcomes.is_empty() {
        let fields = guaranteed.iter().map(|role| {
            let name = &role.name;
            let sort = role.sort.rust_type();
            quote!(#vis #name: #sort)
        });
        let values = guaranteed.iter().map(|role| {
            let field = &role.name;
            binding(role, quote!(results.#field))
        });
        return (
            quote!(#vis struct #ty { #(#fields,)* }),
            quote!(#new([#(#values),*].into())),
        );
    }
    let mut variants = Vec::new();
    let mut arms = Vec::new();
    for row in def
        .outcomes
        .iter()
        .map(Some)
        .chain((!def.exhaustive).then_some(None))
    {
        let mut roles: Vec<_> = guaranteed.iter().collect();
        let (variant, outcome) = if let Some((id, part)) = row {
            roles.extend(part.roles.iter().filter(|role| {
                !guaranteed
                    .iter()
                    .any(|p| p.name.unraw() == role.name.unraw())
            }));
            let name = id.unraw().to_string();
            (
                format_ident!("{}", pascal_case(&name)),
                quote!(::core::option::Option::Some(::musce::action::schema::OutcomeId::new(#name).expect("validated outcome"))),
            )
        } else {
            let listed = def.outcomes.iter().map(|(id, _)| id.unraw().to_string());
            let outcome = quote!({
                if let ::core::option::Option::Some(id) = __musce_outcome
                    && matches!(id.as_str(), #(#listed)|*)
                {
                    return Err(::musce::action::AdapterError::new(format!(
                        "listed outcome {id} requires its named variant"
                    )));
                }
                __musce_outcome.clone()
            });
            (format_ident!("Other"), outcome)
        };
        let mut fields = Vec::new();
        let mut pattern = Vec::new();
        let mut values = Vec::new();
        for (i, role) in roles.iter().enumerate() {
            let name = &role.name;
            let sort = role.sort.rust_type();
            let var = format_ident!("__musce_role_{i}");
            fields.push(quote!(#name: #sort));
            pattern.push(quote!(#name: #var));
            values.push(binding(role, quote!((*#var))));
        }
        if row.is_none() {
            fields
                .push(quote!(outcome: ::core::option::Option<::musce::action::schema::OutcomeId>));
            pattern.push(quote!(outcome: __musce_outcome));
        }
        let pat = if fields.is_empty() {
            variants.push(quote!(#variant));
            quote!(#ty::#variant)
        } else {
            variants.push(quote!(#variant { #(#fields,)* }));
            quote!(#ty::#variant { #(#pattern,)* })
        };
        arms.push(quote!(#pat => #new([#(#values),*].into()).with_outcome(#outcome)));
    }
    (
        quote!(#vis enum #ty { #(#variants,)* }),
        quote!(match results { #(#arms,)* }),
    )
}

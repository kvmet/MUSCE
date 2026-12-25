use std::collections::HashSet;

use proc_macro2::TokenStream;
use quote::quote;
use syn::Result;
use syn::ext::IdentExt;

use crate::syntax::{Definition, Sort};

pub(super) fn expand(definition: &Definition) -> Result<TokenStream> {
    let Some(usage) = &definition.discover else {
        return Ok(TokenStream::new());
    };
    let text = usage.value();
    if text.chars().any(char::is_control) {
        return Err(syn::Error::new(
            usage.span(),
            "discovery usage must be a single line",
        ));
    }
    let mut rest = text.as_str();
    let mut parts = Vec::new();
    let mut has_target = false;
    let mut placeholders = HashSet::new();
    while !rest.is_empty() {
        let end = rest.find(['{', '}']).unwrap_or(rest.len());
        if end > 0 {
            let literal = &rest[..end];
            parts.push(quote!(::musce::action::schema::UsagePart::Literal(#literal)));
            rest = &rest[end..];
            continue;
        }
        let Some((name, tail)) = rest.strip_prefix('{').and_then(|s| s.split_once('}')) else {
            return Err(syn::Error::new(
                usage.span(),
                "unmatched brace in discovery usage",
            ));
        };
        let Some(input) = definition.inputs.iter().find(|p| p.name.unraw() == name) else {
            return Err(syn::Error::new(
                usage.span(),
                format!("discovery placeholder {name:?} must name an input"),
            ));
        };
        has_target |= matches!(input.sort, Sort::Entity);
        placeholders.insert(input.name.unraw());
        parts.push(quote!(::musce::action::schema::UsagePart::Input(
            ::musce::action::schema::ParameterId::new(#name).expect("macro-validated input id")
        )));
        rest = tail;
    }
    if !has_target {
        return Err(syn::Error::new(
            usage.span(),
            "discovery usage needs an entity input",
        ));
    }
    // Guards can derive only entity inputs.
    for input in &definition.inputs {
        if !matches!(input.sort, Sort::Entity) && !placeholders.contains(&input.name.unraw()) {
            let name = input.name.unraw().to_string();
            return Err(syn::Error::new(
                usage.span(),
                format!("discovery usage is missing input {name:?}"),
            ));
        }
    }
    Ok(quote!(.with_discovery(vec![#(#parts),*])))
}

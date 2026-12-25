use super::expands;

#[test]
fn raw_verb_generates_plain_rust_names_and_id() {
    let expanded = expands("r#move() { gate Open; resolution Opaque; execute run; }")
        .unwrap()
        .to_string();
    for fragment in [
        r#"const MOVE : & str = "move""#,
        "struct Move {",
        "struct MoveInputs",
        "struct MoveResults",
        "fn move_action",
    ] {
        assert!(expanded.contains(fragment), "{expanded}");
    }
}

#[test]
fn rejects_invalid_generated_type_names() {
    for name in ["_2d", "__", "self_"] {
        let source = format!("{name}() {{ gate Open; resolution Opaque; execute run; }}");
        let error = expands(&source).unwrap_err().to_string();
        assert!(error.contains("invalid affordance type name"), "{error}");
    }
}

#[test]
fn narrator_call_is_the_tail_expression() {
    let tokens =
        expands("ping() { gate Open; resolution Opaque; execute run; narrate tell; }").unwrap();
    let file = syn::parse2::<syn::File>(tokens).unwrap();
    let narrator = file.items.iter().find_map(|item| {
        let syn::Item::Impl(adapter) = item else {
            return None;
        };
        adapter.items.iter().find_map(|item| match item {
            syn::ImplItem::Fn(method) if method.sig.ident == "narrate" => Some(&method.block),
            _ => None,
        })
    });
    assert!(matches!(
        narrator.unwrap().stmts.last(),
        Some(syn::Stmt::Expr(syn::Expr::Call(_), None))
    ));
}

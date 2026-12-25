use super::*;

mod adapters;
mod prediction;
mod syntax;

fn expands(source: &str) -> Result<TokenStream2> {
    expand(syn::parse_str(source)?)
}

#[test]
fn discovery_requires_every_text_and_symbol_choice() {
    let declaration = |usage: &str| {
        expands(&format!(
            r#"label(target: Entity, r#type: Text, style: Symbol("style")) {{
                {usage}
                gate Open;
                resolution Opaque;
                execute label;
            }}"#
        ))
    };
    for (usage, missing) in [
        (r#"discover "label {target} {style}";"#, "type"),
        (r#"discover "label {target} {type}";"#, "style"),
    ] {
        let error = declaration(usage).unwrap_err().to_string();
        assert!(
            error.contains(&format!("missing input {missing:?}")),
            "{error}"
        );
    }
    declaration(r#"discover "label {target} {type} {style}";"#).unwrap();
    declaration("").unwrap();
}

#[test]
fn rejects_duplicate_parameter_names() {
    let error = expands(
        r#"
        sample(item: Entity) {
            requires {}
            guarantees -> (item: Entity) {}
            gate Open;
            resolution Deterministic;
            execute execute_sample;
        }
        "#,
    )
    .unwrap_err();
    assert!(error.to_string().contains("duplicate parameter"));
}

#[test]
fn rejects_result_use_in_requirements() {
    let error = expands(
        r#"
        sample() {
            requires { product.has_component(Item) => "missing"; }
            guarantees -> (product: Entity) { product.create(); }
            gate Open;
            resolution Deterministic;
            execute execute_sample;
        }
        "#,
    )
    .unwrap_err();
    assert!(error.to_string().contains("result parameters"));
}

#[test]
fn rejects_undeclared_terms() {
    let error = expands(
        r#"
        sample(item: Entity) {
            requires { missing.has_component(Item) => "missing"; }
            guarantees {}
            gate Open;
            resolution Deterministic;
            execute execute_sample;
        }
        "#,
    )
    .unwrap_err();
    assert!(error.to_string().contains("undeclared value"));
}

#[test]
fn raw_identifiers_lower_to_ids_without_the_raw_prefix() {
    let expanded = expands(
        r#"
        sample(r#type: Entity) {
            requires {
                exists(r#loop: Entity) { r#type.at_locus(r#loop); } => "far";
            }
            guarantees -> (r#move: Entity) { r#move.create(); r#move.set_locus(r#type); }
            gate Open;
            resolution Deterministic;
            execute execute_sample;
        }
        "#,
    )
    .unwrap()
    .to_string();
    assert!(!expanded.contains("\"r#"), "{expanded}");
    for id in ["\"type\"", "\"move\"", "\"loop\""] {
        assert!(expanded.contains(id), "{expanded}");
    }
}

fn refusal(requires: &str, effects: &str) -> String {
    expands(&format!(
        r#"
        sample(item: Entity, note: Text) {{
            requires {{ {requires} }}
            guarantees -> (product: Entity) {{ {effects} }}
            gate Open;
            resolution Deterministic;
            execute execute_sample;
        }}
        "#
    ))
    .unwrap_err()
    .to_string()
}

#[test]
fn rejects_conditions_with_no_canonical_lowering() {
    for (requires, message) in [
        (
            r#"not(distinct(Actor, item)) => "x";"#,
            "no equality condition",
        ),
        (
            r#"not(same_locus(Actor, item)) => "x";"#,
            "negated same_locus",
        ),
        (
            r#"not(item.has_no_relation(Containment)) => "x";"#,
            "negating has_no_relation",
        ),
        (
            r#"not(item.has_no_locus()) => "x";"#,
            "negating has_no_locus",
        ),
        (
            r#"not(item.gauge_at_least("health", "low")) => "x";"#,
            "negated gauge bounds",
        ),
        (r#"item.exists() => "x";"#, "positive existence tests"),
        (
            r#"not(item.does_not_exist()) => "x";"#,
            "positive existence tests",
        ),
        (r#"note.has_no_locus() => "x";"#, "is not entity-valued"),
    ] {
        let error = refusal(requires, "");
        assert!(error.contains(message), "{requires}: {error}");
    }
}

#[test]
fn rejects_invalid_formula_locals() {
    for (requires, message) in [
        (
            r#"exists(item: Entity) { Actor.at_locus(item); } => "x";"#,
            "cannot shadow a parameter",
        ),
        (
            r#"exists(words: Text) { Actor.has_no_locus(); } => "x";"#,
            "Text locals are not enumerable",
        ),
        (
            r#"exists(mode: Symbol("modes")) { Actor.at_locus(mode); } => "x";"#,
            "is not entity-valued",
        ),
        (
            r#"exists(mode: Symbol("bad domain")) { Actor.has_no_locus(); } => "x";"#,
            "symbol domain id must be nonempty",
        ),
    ] {
        let error = refusal(requires, "");
        assert!(error.contains(message), "{requires}: {error}");
    }
}

#[test]
fn rejects_invalid_parameter_symbol_domain() {
    let error = expands(
        r#"
        sample(mode: Symbol("bad domain")) {
            requires {}
            guarantees {}
            gate Open;
            resolution Deterministic;
            execute execute_sample;
        }
        "#,
    )
    .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("symbol domain id must be nonempty")
    );
}

#[test]
fn rejects_create_on_an_input() {
    let error = refusal("", "item.create();");
    assert!(error.contains("create must name an entity result parameter"));
}

#[test]
fn lowers_the_documented_closed_vocabulary() {
    expands(
        r#"
        sample(item: Entity, support: Entity, text: Text, mode: Symbol("modes")) {
            requires {
                item.relation_is(Containment, Actor) => "held";
                not(item.has_component(Locked)) => "locked";
                same_locus(Actor, support) => "far";
                exists(locus: Entity) {
                    Actor.at_locus(locus);
                    support.at_locus(locus);
                } => "far";
            }
            guarantees -> (product: Entity) {
                item.set_relation(Containment, support);
                item.set_component(Mounted);
                item.shift_gauge("health", Down);
                product.create();
            }
            gate Cap(build);
            resolution Contested;
            observe Observations via observe_sample;
            execute execute_sample;
            narrate narrate_sample;
        }
        "#,
    )
    .unwrap();
}

#[test]
fn lowers_named_gauge_tests_with_a_compared_subject() {
    let expanded = expands(
        r#"
        sample(item: Entity) {
            requires {
                item.gauge_is("colour", "red") => "red";
                not(item.gauge_is("colour", "blue")) => "blue";
                item.gauge_is_set("colour") => "no colour";
                item.gauge_is_unset("owner") => "owned";
                item.gauge_compare("load", Lt, Actor) => "heavy";
            }
            guarantees {}
            gate Open;
            resolution Deterministic;
            execute execute_sample;
        }
    "#,
    )
    .unwrap()
    .to_string();
    for variant in ["Is ", "IsNot", "IsSet", "IsUnset", "Compare"] {
        assert!(expanded.contains(&format!("GaugeTest :: {variant}")));
    }
    assert!(expanded.contains("Comparison :: Lt"));
}

#[test]
fn parentheses_preserve_creation_templates() {
    let expand = |effect: &str| {
        expands(&format!(
            r#"
        sample() {{
            intent -> (book: Entity) {{ {effect}; }}
            outcomes {{ bound = intent; }}
            gate Open;
            resolution Deterministic;
            execute make_book;
        }}
    "#
        ))
        .unwrap()
        .to_string()
    };
    assert_eq!(
        expand(r#"((book.create("book")))"#),
        expand(r#"book.create("book")"#)
    );
}

#[test]
fn only_active_roles_can_be_used_and_shared_roles_have_one_sort() {
    for (contract, diagnostic) in [
        (
            "intent -> (x: Entity) {} outcomes { bad -> (x: Text) {} }",
            "conflicting sorts",
        ),
        (
            "intent -> (x: Entity) {} outcomes { bad { x.create(); } }",
            "undeclared",
        ),
        (
            "guarantees { x.create(); } intent -> (x: Entity) {}",
            "undeclared",
        ),
        (
            "intent -> (x: Entity) { x.create(\"bad id\"); }",
            "template id",
        ),
        (
            "intent -> (x: Entity) { x.create(\"a\"); x.create(\"b\"); }",
            "duplicate template",
        ),
        (
            "outcomes { ok -> (x: Entity) { x.create(\"a\"); } }",
            "create expects 0",
        ),
        ("outcomes { bad = intent; }", "declare intent"),
        ("outcomes { bad = intent {} }", "declare intent"),
        ("exhaustive outcomes {}", "needs an outcome"),
        ("outcomes { other {} }", "duplicate outcome"),
        ("outcomes { yes {} yes {} }", "duplicate outcome"),
        (
            "outcomes { yes -> (a: Entity, a: Entity) {} }",
            "duplicate result",
        ),
        ("effects {}", "gate"),
        (
            "guarantees -> (outcome: Text) {} outcomes { ok {} }",
            "reported ID",
        ),
    ] {
        let source =
            format!("sample() {{ {contract} gate Open; resolution Contested; execute run; }}");
        let error = expands(&source).unwrap_err().to_string();
        assert!(error.contains(diagnostic), "{source}: {error}");
    }
}

#[test]
fn prediction_filters_can_only_name_active_results() {
    let source = r#"
        search(chest: Entity) {
            intent -> (found: Entity) {}
            predict_when all { distinct(found, chest); found.has_component(Item); };
            outcomes { success = intent; failure -> (scrap: Entity) {} }
            gate Open;
            resolution Deterministic;
            execute execute_search;
        }
    "#;
    assert!(
        expands(source)
            .unwrap()
            .to_string()
            .contains("with_result_constraint")
    );
    let err = expands(&source.replace("distinct(found", "distinct(scrap")).unwrap_err();
    assert!(err.to_string().contains("undeclared value"));
}

#[test]
fn distinct_requires_matching_sorts_and_symbol_domains() {
    for right in ["Actor", "note", "color"] {
        let error = expands(&format!(
            r#"sample(style: Symbol("style"), note: Text, color: Symbol("color")) {{
                requires {{ distinct(style, {right}) => "same"; }}
                gate Open;
                resolution Opaque;
                execute run;
            }}"#
        ))
        .unwrap_err();
        assert!(error.to_string().contains("same sort"), "{error}");
    }
}

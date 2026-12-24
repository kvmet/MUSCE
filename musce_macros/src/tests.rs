use super::*;

fn expands(source: &str) -> Result<TokenStream2> {
    expand(syn::parse_str(source)?)
}

#[test]
fn rejects_duplicate_parameter_names() {
    let error = expands(
        r#"
        sample(item: Entity) -> (item: Entity) {
            requires {}
            effects {}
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
        sample() -> (product: Entity) {
            requires { product.has_component(Item) => "missing"; }
            effects { product.create(); }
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
            effects {}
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
        sample(r#type: Entity) -> (r#move: Entity) {
            requires {
                exists(r#loop: Entity) { r#type.at_locus(r#loop); } => "far";
            }
            effects { r#move.create(); r#move.set_locus(r#type); }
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
        sample(item: Entity, note: Text) -> (product: Entity) {{
            requires {{ {requires} }}
            effects {{ {effects} }}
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
            effects {}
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
        sample(item: Entity, support: Entity, text: Text, mode: Symbol("modes"))
            -> (product: Entity) {
            requires {
                item.relation_is(Containment, Actor) => "held";
                not(item.has_component(Locked)) => "locked";
                same_locus(Actor, support) => "far";
                exists(locus: Entity) {
                    Actor.at_locus(locus);
                    support.at_locus(locus);
                } => "far";
            }
            effects {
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
            effects {}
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

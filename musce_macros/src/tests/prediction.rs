use super::*;

fn sample(body: &str) -> Result<TokenStream2> {
    expands(&format!(
        "sample(item: Entity) {{ {body} gate Open; resolution Opaque; execute run; }}"
    ))
}

#[test]
fn prediction_requires_an_ordinary_entity_result() {
    for body in [
        "predict_when Actor.has_no_locus();",
        "predict_when all {};",
        r#"guarantees -> (note: Text, mode: Symbol("modes")) {} predict_when all {};"#,
        "predict_when all {}; outcomes { success -> (found: Entity) {} }",
        "intent -> (book: Entity) { book.create(); } predict_when book.exists();",
        r#"guarantees -> (book: Entity) { ((book.create("book"))); } predict_when all {};"#,
        "guarantees -> (book: Entity) {} intent { r#book.create(); } predict_when all {};",
    ] {
        let error = sample(body).unwrap_err().to_string();
        assert!(error.contains("ordinary Entity result"), "{body}: {error}");
    }
}

#[test]
fn prediction_ignores_creates_in_outcomes_and_allows_mixed_results() {
    for body in [
        "guarantees -> (book: Entity) {} predict_when all {}; outcomes { made { book.create(); } }",
        "guarantees -> (book: Entity) { book.create(); }
         intent -> (found: Entity) {} predict_when distinct(book, found);",
    ] {
        sample(body).unwrap();
    }
}

#[test]
fn predictions_and_gauge_reads_require_entity_locals() {
    for body in [
        r#"intent -> (book: Entity) {}
           predict_when exists(mode: Symbol("modes")) { book.exists(); };"#,
        r#"requires {
               exists(mode: Symbol("modes")) { Actor.gauge_is_set("health"); } => "missing";
           }"#,
        r#"requires {
               exists(mode: Symbol("modes")) {
                   Actor.has_no_locus();
                   not(Actor.gauge_is_set("health"));
               } => "present";
           }"#,
    ] {
        let error = sample(body).unwrap_err().to_string();
        assert!(error.contains("requires Entity"), "{body}: {error}");
    }
}

#[test]
fn local_sort_restrictions_apply_per_formula() {
    sample(
        r#"requires {
               exists(owner: Entity) { owner.gauge_is_set("health"); } => "missing";
               exists(mode: Symbol("modes")) { Actor.has_no_locus(); } => "unknown";
           }
           intent -> (book: Entity) {}
           predict_when exists(room: Entity) { book.at_locus(room); };"#,
    )
    .unwrap();
}

#[test]
fn predictions_and_gauge_reads_require_entity_comparisons() {
    for sort in ["Text", r#"Symbol("style")"#] {
        for body in [
            "intent -> (book: Entity) {} predict_when distinct(a, b);",
            r#"requires { all { distinct(a, b); not(Actor.gauge_is_set("hp")); } => "x"; }"#,
            r#"requires { all { Actor.gauge_is_set("hp"); distinct(a, b); } => "x"; }"#,
        ] {
            let error = expands(&format!(
                "sample(a: {sort}, b: {sort}) {{ {body} gate Open; resolution Opaque; execute run; }}"
            ))
            .unwrap_err();
            assert!(
                error.to_string().contains("distinct requires Entity"),
                "{body}: {error}"
            );
        }
    }
}

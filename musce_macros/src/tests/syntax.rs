use super::{expands, refusal};

#[test]
fn rejects_attributes_throughout_conditions_and_effects() {
    for condition in [
        "#[cfg(any())] item.has_no_locus()",
        "#[cfg(any())] distinct(item, Actor)",
        "not(#[cfg(any())] item.at_locus(Actor))",
        "all { (#[cfg(any())] item.has_no_locus()); }",
        "distinct(item, #[cfg(any())] Actor)",
    ] {
        let error = refusal(&format!(r#"{condition} => "missing";"#), "");
        assert!(error.contains("attributes"), "{condition}: {error}");
    }
    for effect in [
        "#[cfg(any())] item.destroy();",
        "#[cfg(any())] (item.destroy());",
        "(#[cfg(any())] item).destroy();",
        "item.set_component(#[cfg(any())] Item);",
        r#"product.create(#[cfg(any())] "sword");"#,
    ] {
        let error = refusal("", effect);
        assert!(error.contains("attributes"), "{effect}: {error}");
    }
}

#[test]
fn rejects_generic_methods_but_preserves_generic_type_paths() {
    let error = refusal(r#"not(item.at_locus::<Room>(Actor)) => "far";"#, "");
    assert!(error.contains("generic arguments"), "{error}");
    for effect in [
        "item.destroy::<Item>();",
        "product.create::<Sword>();",
        r#"((product.create::<Sword>("sword")));"#,
    ] {
        let error = refusal("", effect);
        assert!(error.contains("generic arguments"), "{effect}: {error}");
    }
    let expanded = expands(
        r#"
        craft(item: Entity) {
            requires { item.has_component(Marker::<Metal>) => "wrong material"; }
            intent -> (product: Entity) { product.create("sword"); }
            outcomes { success = intent { product.set_relation(Link::<Owner>, Actor); } }
            gate Open;
            resolution Deterministic;
            execute run;
        }
        "#,
    )
    .unwrap()
    .to_string();
    for name in ["Metal", "Owner", "\"sword\""] {
        assert!(expanded.contains(name), "{expanded}");
    }
}

#[test]
fn formula_keywords_can_name_receivers() {
    expands(
        r#"
        sample(all: Entity, exists: Entity) {
            requires {
                all.has_no_locus() => "occupied";
                exists.at_locus(Actor) => "far";
                all { distinct(exists, all); } => "same";
                exists(room: Entity) { Actor.at_locus(room); } => "nowhere";
            }
            guarantees -> (found: Entity) {}
            predict_when exists.at_locus(found);
            gate Open;
            resolution Deterministic;
            execute run;
        }
        "#,
    )
    .unwrap();
}

#[test]
fn guard_reasons_need_visible_text_without_controls() {
    for reason in ["", "   ", "\u{2003}", "two\nlines", "a\tb"] {
        let error = refusal(&format!("item.has_no_locus() => {reason:?};"), "");
        assert!(error.contains("guard reason"), "{reason:?}: {error}");
    }
}

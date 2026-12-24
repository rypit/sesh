//! The tool list over every registered feature (moved from the core's
//! `agents/tests.rs`, specs/116): what an agent granted everything is
//! listed.

use serde_json::{Value, json};
use sesh_gateway_core::agents::*;
use sesh_gateway_core::declare::Does;

/// An agent granted every registered feature.
fn granted_everything() -> sesh_core::Agent {
    sesh_core::Agent {
        id: "all".into(),
        name: "sesh".into(),
        token_sha256: String::new(),
        features: crate::REGISTRY.iter().map(|f| f.id.to_string()).collect(),
        owner: "ana".into(),
        runtime: None,
        scripts: false,
        persona: None,
    }
}

/// Every keyword of `schema`, at every depth, with where it is: an
/// argument's name is not one.
fn keywords(schema: &Value, at: &str, out: &mut Vec<(String, String)>) {
    let Some(o) = schema.as_object() else { return };
    for (k, v) in o {
        out.push((at.to_string(), k.clone()));
        match k.as_str() {
            "properties" => {
                for (name, p) in v.as_object().into_iter().flatten() {
                    keywords(p, &format!("{at}.{name}"), out);
                }
            }
            "items" => keywords(v, &format!("{at}[]"), out),
            _ => {}
        }
    }
}

#[test]
fn a_tool_is_listed_with_its_actions_schema_less_text_and_list_bounds() {
    // specs/047 FR-001, FR-005, FR-013; ADR 0048 d1, d3, d4, d8
    let registry = crate::REGISTRY;
    let features = offered(registry, &granted_everything(), true);
    let listed = tools(&features);
    let mut bounds = 0;
    for t in &listed {
        let (f, a) = resolve(registry, &t.name).expect("a feature and an action");
        let action = registry
            .iter()
            .find(|x| x.id == f)
            .and_then(|x| x.offers.actions.iter().find(|x| x.id == a))
            .unwrap();
        let full = action.run.input().unwrap();
        let full = match &full {
            Value::Object(_) => full,
            _ => json!({"type": "object"}),
        };
        // The executor's stubs are made from the full schema.
        let stub = &features.iter().find(|c| c.id == f).unwrap().actions[a].input;
        if stub.is_object() {
            assert_eq!(stub, &full, "{}'s stub", t.name);
        }
        let (mut was, mut is) = (vec![], vec![]);
        keywords(&full, "input", &mut was);
        keywords(&t.input, "input", &mut is);
        let unlisted = |k: &str| matches!(k, "minLength" | "maxLength" | "maxItems");
        bounds += was.iter().filter(|(_, k)| unlisted(k)).count();
        // Nothing listed is a text's or a list's bound,
        assert!(
            is.iter().all(|(_, k)| !unlisted(k)),
            "{} lists a text or list bound",
            t.name
        );
        // and nothing else is left out: the same keywords in the same
        // places, and the same schema once the full one's bounds go.
        was.retain(|(_, k)| !unlisted(k));
        assert_eq!(was, is, "{}", t.name);
        assert_eq!(
            sesh_gateway_core::input::listed(&full),
            t.input,
            "{}",
            t.name
        );
    }
    assert!(bounds > 300, "the registry's types are bounded: {bounds}");
}

#[test]
fn that_a_tool_asks_the_person_is_said_once_by_the_core() {
    // specs/047 FR-006, FR-013; contracts/tool-words.md rule 6
    const ASKED_FIRST: &[&str] = &[
        "The person is asked first.",
        "Your owner is always asked first.",
        "Always asks your owner first.",
    ];
    let registry = crate::REGISTRY;
    let listed = tools(&offered(registry, &granted_everything(), true));
    let mut said = vec![];
    for t in &listed {
        let (f, a) = resolve(registry, &t.name).expect("a feature and an action");
        let action = registry
            .iter()
            .find(|x| x.id == f)
            .and_then(|x| x.offers.actions.iter().find(|x| x.id == a))
            .unwrap();
        let asks = matches!(&action.does, Does::Change(c) if !matches!(c.ask, sesh_gateway_core::declare::Ask::Never));
        assert_eq!(
            asks,
            t.description.ends_with(" May ask the person."),
            "{}",
            t.name
        );
        if ASKED_FIRST.iter().any(|s| action.about.text().contains(s)) {
            said.push(t.name.clone());
        }
    }
    assert!(said.is_empty(), "these say it themselves too: {said:?}");
}

#[test]
fn the_whole_tool_list_fits_a_turn() {
    // specs/038 FR-007: every registered feature, in a chat's run.
    let registry = crate::REGISTRY;
    let agent = sesh_core::Agent {
        id: "all".into(),
        name: "sesh".into(),
        token_sha256: String::new(),
        features: registry.iter().map(|f| f.id.to_string()).collect(),
        owner: "ana".into(),
        runtime: None,
        scripts: false,
        persona: None,
    };
    let listed = tools(&offered(registry, &agent, true));
    let mut names = std::collections::BTreeSet::new();
    for t in &listed {
        assert!(names.insert(t.name.clone()), "{} twice", t.name);
        let (f, a) = resolve(registry, &t.name).expect("a feature and an action");
        assert_eq!(tool_name(f, a), t.name);
        assert!(
            t.name.len() <= 48
                && t.name
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'),
            "{}",
            t.name
        );
    }
    let bytes: usize = listed
        .iter()
        .map(|t| {
            json!({"name": t.name, "description": t.description, "inputSchema": t.input})
                .to_string()
                .len()
        })
        .sum();
    eprintln!("{} tools, {bytes} bytes", listed.len());
    assert!(bytes <= MAX_TOOL_LIST_BYTES, "{bytes} bytes of tools");
}

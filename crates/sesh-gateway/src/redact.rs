//! Argument summaries for the audit log (ADR 0016; data-model.md, Audit
//! entry `args_summary`). Content stays out: a string is logged as its
//! length unless its field is on [`VERBATIM`], a URL as its host, and a
//! place's coordinates not at all. Lists keep five items; nothing nested
//! deeper than three levels.

use serde_json::{Map, Value, json};

const MAX_STRING: usize = 40;
const MAX_DEPTH: usize = 3;
const MAX_ITEMS: usize = 5;
/// The cap on a failed call's `reason` in the audit log.
pub const MAX_REASON: usize = 120;

/// Fields whose strings are ids, choices, site names or dates, never
/// personal content: logged as they are (cut to 40 characters). Every
/// other string field is logged as its length, so a new field is private
/// until it is added here.
pub const VERBATIM: &[&str] = &["id", "ref", "kind", "site", "name", "since", "start", "end"];

/// Number fields that locate a person or a place.
const HIDDEN_NUMBERS: &[&str] = &["latitude", "longitude"];

pub fn summarize(args: &Value) -> Value {
    summary("", args, 0)
}

/// A failed call's reason for the audit log: cut, since upstream error
/// text can echo what was sent.
pub fn reason(text: &str) -> String {
    sesh_core::util::truncate(text, MAX_REASON, "…")
}

fn summary(field: &str, v: &Value, depth: usize) -> Value {
    if depth >= MAX_DEPTH {
        return json!("…");
    }
    match v {
        Value::String(s) if field == "url" => json!(host(s)),
        Value::String(s) if VERBATIM.contains(&field) => {
            let cut: String = s.chars().take(MAX_STRING).collect();
            if cut.len() < s.len() {
                Value::String(format!("{cut}… ({} chars)", s.chars().count()))
            } else {
                Value::String(cut)
            }
        }
        Value::String(s) => json!(format!("({} chars)", s.chars().count())),
        Value::Number(_) if HIDDEN_NUMBERS.contains(&field) => json!("(hidden)"),
        Value::Array(items) => {
            let mut out: Vec<Value> = items
                .iter()
                .take(MAX_ITEMS)
                .map(|x| summary(field, x, depth + 1))
                .collect();
            if items.len() > MAX_ITEMS {
                out.push(json!(format!("… {} more", items.len() - MAX_ITEMS)));
            }
            Value::Array(out)
        }
        Value::Object(o) => {
            let mut out = Map::new();
            for (k, x) in o {
                out.insert(k.clone(), summary(k, x, depth + 1));
            }
            Value::Object(out)
        }
        other => other.clone(),
    }
}

/// A URL's host, or its length if it doesn't parse.
fn host(s: &str) -> String {
    match url::Url::parse(s) {
        Ok(u) => match u.host_str() {
            Some(h) => format!("{h} ({} chars)", s.chars().count()),
            None => format!("{} ({} chars)", u.scheme(), s.chars().count()),
        },
        Err(_) => format!("({} chars)", s.chars().count()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_is_logged_as_its_length() {
        let s = summarize(&json!({
            "to": ["kari@example.org", "ben@example.org"],
            "subject": "Tuesday",
            "body": "See you at 10:40 at the clinic.",
            "query": "dentist bill",
            "fact": "Ana's dentist is Dr Okafor",
            "text": "hunter2-typed-in-a-form",
            "title": "Insurance policy 77-4410",
            "tags": ["health"],
        }));
        assert_eq!(s["to"], json!(["(16 chars)", "(15 chars)"]));
        assert_eq!(s["subject"], "(7 chars)");
        assert_eq!(s["body"], "(31 chars)");
        assert_eq!(s["query"], "(12 chars)");
        assert_eq!(s["fact"], "(26 chars)");
        assert_eq!(s["text"], "(23 chars)");
        assert_eq!(s["title"], "(24 chars)");
        assert_eq!(s["tags"], json!(["(6 chars)"]));
        let all = s.to_string();
        for secret in [
            "kari", "Tuesday", "clinic", "dentist", "Okafor", "hunter2", "77-4410", "health",
        ] {
            assert!(
                !all.contains(secret),
                "{secret} reached the audit log: {all}"
            );
        }
    }

    #[test]
    fn ids_choices_sites_and_numbers_stay() {
        let s = summarize(&json!({
            "id": "m-ana-1", "ref": "r-123", "kind": "button", "site": "bank.example",
            "name": "ferry", "since": "2026-11-01", "limit": 5, "household": true, "n": 3,
        }));
        assert_eq!(s["id"], "m-ana-1");
        assert_eq!(s["ref"], "r-123");
        assert_eq!(s["kind"], "button");
        assert_eq!(s["site"], "bank.example");
        assert_eq!(s["name"], "ferry");
        assert_eq!(s["since"], "2026-11-01");
        assert_eq!(
            (
                s["limit"].as_u64(),
                s["household"].as_bool(),
                s["n"].as_u64()
            ),
            (Some(5), Some(true), Some(3))
        );
    }

    #[test]
    fn urls_keep_their_host_and_places_are_hidden() {
        let s = summarize(&json!({
            "url": "https://bank.example/statements?account=12345678",
            "latitude": 59.91, "longitude": 10.75,
        }));
        assert_eq!(s["url"], "bank.example (48 chars)");
        assert!(!s.to_string().contains("12345678"));
        assert_eq!(s["latitude"], "(hidden)");
        assert_eq!(s["longitude"], "(hidden)");
        assert_eq!(summarize(&json!({"url": "not a url"}))["url"], "(9 chars)");
    }

    #[test]
    fn cuts_long_ids_and_lists() {
        let s = summarize(&json!({"id": "x".repeat(100), "list": [1, 2, 3, 4, 5, 6, 7]}));
        assert!(s["id"].as_str().unwrap().ends_with("(100 chars)"));
        assert_eq!(s["list"].as_array().unwrap().len(), 6);
    }

    #[test]
    fn limits_depth() {
        let s = summarize(&json!({"a": {"b": {"c": {"d": 1}}}}));
        assert_eq!(s["a"]["b"]["c"], "…");
    }

    #[test]
    fn reasons_are_cut() {
        assert_eq!(reason("short"), "short");
        assert!(reason(&"x".repeat(500)).chars().count() <= MAX_REASON + 1);
    }
}

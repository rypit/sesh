//! The fields the person is shown for a gated call (specs/012 research.md
//! R3), chosen and labelled by the gateway when the request is made:
//!
//! 1. what the gate itself read (a browser call's site and button, a
//!    file's name, type and size);
//! 2. the method's key fields, in their declared order, under the
//!    gateway's labels;
//! 3. every other argument, by name, marked as an extra argument.
//!
//! Values are kept whole; `render` shows them.

use serde_json::{Value, json};
use sesh_core::{FieldKind, MethodDescriptor};

/// One field of an approval page.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    /// The gateway's label, or for an extra argument its name.
    pub label: String,
    pub value: Value,
    pub kind: FieldKind,
    /// An argument the method declares no label for: the page marks it,
    /// so its name can never pass for one of the gateway's labels.
    pub extra: bool,
}

impl Shown {
    /// A field the gateway writes itself (the gate's own reading).
    pub fn gateway(label: &str, value: impl Into<Value>, kind: FieldKind) -> Self {
        Shown {
            label: label.into(),
            value: value.into(),
            kind,
            extra: false,
        }
    }
}

/// What a gate that decides per call (the browser's, the Household memory
/// write's) tells the approval: what the person is told, the fields it
/// read, and for a browser click or upload, the page's target as shown.
#[derive(Debug, Clone, PartialEq)]
pub struct Asked {
    pub description: String,
    pub read: Vec<Shown>,
    pub target: Option<Value>,
}

impl Asked {
    pub fn plain(description: String) -> Self {
        Asked {
            description,
            read: vec![],
            target: None,
        }
    }
}

/// The fields for a call, in the order the page shows them.
pub fn shown_fields(desc: &MethodDescriptor, read: &[Shown], args: &Value) -> Vec<Shown> {
    let mut out: Vec<Shown> = read.to_vec();
    let empty = serde_json::Map::new();
    let a = args.as_object().unwrap_or(&empty);
    for k in &desc.key_fields {
        if let Some(v) = a.get(&k.arg).filter(|v| !v.is_null()) {
            out.push(Shown {
                label: k.label.clone(),
                value: v.clone(),
                kind: k.kind,
                extra: false,
            });
        }
    }
    let mut rest: Vec<&String> = a
        .keys()
        .filter(|n| !desc.key_fields.iter().any(|k| &k.arg == *n))
        .collect();
    rest.sort();
    for n in rest {
        out.push(Shown {
            label: n.clone(),
            value: a[n].clone(),
            kind: FieldKind::Other,
            extra: true,
        });
    }
    out
}

/// As stored with the request: `[[label, value, kind, extra], …]`
/// (data-model.md `Approval request.fields`).
pub fn to_json(fields: &[Shown]) -> Value {
    Value::Array(
        fields
            .iter()
            .map(|f| json!([f.label, f.value, f.kind.as_str(), f.extra]))
            .collect(),
    )
}

/// Back from the store; anything malformed is skipped, never guessed.
pub fn from_json(v: &Value) -> Vec<Shown> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| {
            Some(Shown {
                label: f.get(0)?.as_str()?.to_string(),
                value: f.get(1)?.clone(),
                kind: FieldKind::parse(f.get(2)?.as_str()?),
                extra: f.get(3)?.as_bool()?,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connectors;

    fn desc(c: &str, m: &str) -> MethodDescriptor {
        connectors::all(true)
            .into_iter()
            .find(|d| d.name == c)
            .unwrap()
            .methods[m]
            .clone()
    }

    fn labels(f: &[Shown]) -> Vec<&str> {
        f.iter().map(|s| s.label.as_str()).collect()
    }

    #[test]
    fn mail_shows_recipients_first_and_the_body_whole() {
        // FR-004: keys are sorted in JSON, but the page leads with the
        // recipients, then the subject, then the body.
        let body = "x".repeat(10_000);
        let args = json!({"body": body, "subject": "Hi", "to": ["a@x.org"], "cc": ["b@x.org"]});
        let f = shown_fields(&desc("mail", "send"), &[], &args);
        assert_eq!(labels(&f), ["To", "Cc", "Subject", "Body"]);
        assert_eq!(
            f[3].value.as_str().unwrap().len(),
            10_000,
            "FR-003: nothing cut"
        );
        assert_eq!(f[0].kind, FieldKind::Addresses);
        assert_eq!(f[3].kind, FieldKind::Text);
        assert!(f.iter().all(|s| !s.extra));
    }

    #[test]
    fn every_gated_method_leads_with_its_key_fields() {
        let cases: &[(&str, &str, Value, &[&str])] = &[
            (
                "calendar",
                "create",
                json!({"title": "T", "start": "2026-12-01T10:00:00Z", "end": "2026-12-01T11:00:00Z", "location": "Home", "guests": ["a@x.org"]}),
                &["Title", "Start", "End", "Location", "Guests"],
            ),
            (
                "feeds",
                "add",
                json!({"url": "https://x.org/feed", "name": "x"}),
                &["Address", "Name"],
            ),
            (
                "memory",
                "remember",
                json!({"fact": "f", "household": true}),
                &["Fact", "For the household"],
            ),
            (
                "browser",
                "login",
                json!({"site": "example.org"}),
                &["Site"],
            ),
            ("testgate", "act", json!({"note": "n"}), &["Note"]),
        ];
        for (c, m, args, want) in cases {
            assert_eq!(
                &labels(&shown_fields(&desc(c, m), &[], args)),
                want,
                "{c}.{m}"
            );
        }
    }

    #[test]
    fn what_the_gate_read_comes_first() {
        let read = [
            Shown::gateway("Site", "shop.example", FieldKind::Address),
            Shown::gateway("Button", "Pay now", FieldKind::Other),
        ];
        let f = shown_fields(&desc("browser", "click"), &read, &json!({"n": 7}));
        assert_eq!(labels(&f), ["Site", "Button", "Element number"]);
    }

    #[test]
    fn a_missing_optional_field_is_left_out() {
        let f = shown_fields(
            &desc("mail", "send"),
            &[],
            &json!({"to": ["a@x.org"], "subject": "s", "body": "b"}),
        );
        assert_eq!(labels(&f), ["To", "Subject", "Body"]);
    }

    #[test]
    fn an_extra_argument_is_marked_and_never_a_gateway_label() {
        // Schemas reject unknown arguments, but the page doesn't rely on it.
        let f = shown_fields(
            &desc("testgate", "act"),
            &[],
            &json!({"note": "n", "To": "boss@x.org", "aaa": 1}),
        );
        assert_eq!(labels(&f), ["Note", "To", "aaa"]);
        assert!(!f[0].extra && f[1].extra && f[2].extra);
    }

    #[test]
    fn a_method_without_key_fields_still_shows_everything() {
        // US1 scenario 5: in a stable order.
        let mut d = desc("testgate", "act");
        d.key_fields.clear();
        let f = shown_fields(&d, &[], &json!({"b": 2, "a": 1}));
        assert_eq!(labels(&f), ["a", "b"]);
    }

    #[test]
    fn stored_fields_round_trip_and_junk_is_skipped() {
        let f = shown_fields(
            &desc("mail", "send"),
            &[],
            &json!({"to": ["a@x.org"], "subject": "s", "body": "b"}),
        );
        assert_eq!(from_json(&to_json(&f)), f);
        assert!(from_json(&json!([["x"], 3, ["l", 1, "text", "no"]])).is_empty());
    }
}

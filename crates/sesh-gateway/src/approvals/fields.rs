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
    /// An extra argument the gateway's own fields or choices already
    /// say in its words (specs/032): the summary needn't point at it.
    pub restated: bool,
}

impl Shown {
    /// A field the gateway writes itself (the gate's own reading).
    pub fn gateway(label: &str, value: impl Into<Value>, kind: FieldKind) -> Self {
        Shown {
            label: label.into(),
            value: value.into(),
            kind,
            extra: false,
            restated: false,
        }
    }
}

/// What a gate that decides per call (the browser's) tells the approval: what the person is told, the fields it
/// read, and for a browser click or upload, the page's target as shown.
#[derive(Debug, Clone, PartialEq)]
pub struct Asked {
    pub description: String,
    pub read: Vec<Shown>,
    pub target: Option<Value>,
    /// Choices only the person makes, on the page or the card.
    pub choices: Vec<Choice>,
    /// Arguments that `read` or `choices` say in the gateway's words
    /// (a schedule's `trigger` is "Runs: every 4 hours").
    pub restated: Vec<&'static str>,
}

impl Asked {
    pub fn plain(description: String) -> Self {
        Asked {
            description,
            read: vec![],
            target: None,
            choices: vec![],
            restated: vec![],
        }
    }
}

/// A choice only the person makes when they approve (specs/022 research
/// R10, ADR 0029): the gateway offers it, the page and the card show it,
/// and the gateway hands the answer to the connector when it runs the
/// stored call. No argument an agent passes can set one: the connector
/// reads choices only from the approval.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    /// The connector's own name for it: lowercase letters and `_`.
    pub key: String,
    /// The gateway's label.
    pub label: String,
    pub kind: ChoiceKind,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ChoiceKind {
    /// A tick box, as first shown. `suggested`: the agent asked for it to
    /// be ticked, and the page says so.
    Flag { value: bool, suggested: bool },
    /// One of `options` (value, label); `value` is the one first chosen.
    OneOf {
        options: Vec<(String, String)>,
        value: String,
    },
}

/// The choices as stored with a request.
pub fn choices_to_json(choices: &[Choice]) -> Value {
    Value::Array(
        choices
            .iter()
            .map(|c| match &c.kind {
                ChoiceKind::Flag { value, suggested } => json!({
                    "key": c.key, "label": c.label, "kind": "flag",
                    "value": value, "suggested": suggested,
                }),
                ChoiceKind::OneOf { options, value } => json!({
                    "key": c.key, "label": c.label, "kind": "one_of", "value": value,
                    "options": options.iter().map(|(v, l)| json!({"value": v, "label": l})).collect::<Vec<_>>(),
                }),
            })
            .collect(),
    )
}

/// The stored choices; anything unreadable is left out, so it can't be
/// answered.
pub fn choices_from_json(v: &Value) -> Vec<Choice> {
    let mut out = vec![];
    for c in v.as_array().map(Vec::as_slice).unwrap_or(&[]) {
        let (Some(key), Some(label)) = (c["key"].as_str(), c["label"].as_str()) else {
            continue;
        };
        let kind = match c["kind"].as_str() {
            Some("flag") => ChoiceKind::Flag {
                value: c["value"].as_bool().unwrap_or(false),
                suggested: c["suggested"].as_bool().unwrap_or(false),
            },
            Some("one_of") => {
                let options: Vec<(String, String)> = c["options"]
                    .as_array()
                    .map(Vec::as_slice)
                    .unwrap_or(&[])
                    .iter()
                    .filter_map(|o| {
                        Some((
                            o["value"].as_str()?.to_string(),
                            o["label"].as_str()?.to_string(),
                        ))
                    })
                    .collect();
                let Some(value) = c["value"]
                    .as_str()
                    .filter(|v| options.iter().any(|(o, _)| o == v))
                else {
                    continue;
                };
                ChoiceKind::OneOf {
                    value: value.to_string(),
                    options,
                }
            }
            _ => continue,
        };
        out.push(Choice {
            key: key.into(),
            label: label.into(),
            kind,
        });
    }
    out
}

/// The person's answers, checked against what they were offered: every
/// offered choice gets a value (the answer, or what was first shown), and
/// an answer to anything else, or of the wrong kind, is refused. With
/// nothing offered, any answer at all is refused.
pub fn accept(offered: &[Choice], answers: &Value) -> Result<Value, String> {
    let empty = serde_json::Map::new();
    let given = match answers {
        Value::Null => &empty,
        Value::Object(o) => o,
        _ => return Err("choices must be an object".into()),
    };
    if let Some(k) = given.keys().find(|k| !offered.iter().any(|c| c.key == **k)) {
        return Err(format!(
            "this request offers no such choice ({} characters)",
            k.len()
        ));
    }
    let mut out = serde_json::Map::new();
    for c in offered {
        let v = match (&c.kind, given.get(&c.key)) {
            (ChoiceKind::Flag { value, .. }, None) => json!(value),
            (ChoiceKind::Flag { .. }, Some(Value::Bool(b))) => json!(b),
            (ChoiceKind::OneOf { value, .. }, None) => json!(value),
            (ChoiceKind::OneOf { options, .. }, Some(Value::String(s)))
                if options.iter().any(|(o, _)| o == s) =>
            {
                json!(s)
            }
            _ => return Err(format!("that isn't one of the choices for \"{}\"", c.label)),
        };
        out.insert(c.key.clone(), v);
    }
    Ok(Value::Object(out))
}

/// The fields for a call, in the order the page shows them.
pub fn shown_fields(
    desc: &MethodDescriptor,
    read: &[Shown],
    restated: &[&str],
    args: &Value,
) -> Vec<Shown> {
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
                restated: false,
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
            restated: restated.contains(&n.as_str()),
        });
    }
    out
}

/// As stored with the request: `[[label, value, kind, extra, restated], …]`
/// (data-model.md `Approval request.fields`).
pub fn to_json(fields: &[Shown]) -> Value {
    Value::Array(
        fields
            .iter()
            .map(|f| json!([f.label, f.value, f.kind.as_str(), f.extra, f.restated]))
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
                // Absent on a request stored before specs/032.
                restated: f.get(4).and_then(Value::as_bool).unwrap_or(false),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    fn offered() -> Vec<Choice> {
        vec![
            Choice {
                key: "where".into(),
                label: "Post results in".into(),
                kind: ChoiceKind::OneOf {
                    options: vec![
                        ("this".into(), "This chat".into()),
                        ("main".into(), "My main chat".into()),
                    ],
                    value: "this".into(),
                },
            },
            Choice {
                key: "loud".into(),
                label: "It may notify me during quiet hours".into(),
                kind: ChoiceKind::Flag {
                    value: false,
                    suggested: true,
                },
            },
        ]
    }

    #[test]
    fn choices_are_stored_and_read_back_and_an_unreadable_one_is_left_out() {
        let c = offered();
        assert_eq!(choices_from_json(&choices_to_json(&c)), c);
        assert_eq!(choices_from_json(&Value::Null), vec![]);
        let mut j = choices_to_json(&c);
        // A first value that isn't one of the options, an unknown kind, no
        // label: none of them can be answered.
        j[0]["value"] = json!("elsewhere");
        j.as_array_mut()
            .unwrap()
            .push(json!({"key": "x", "label": "X", "kind": "text"}));
        j.as_array_mut()
            .unwrap()
            .push(json!({"key": "y", "kind": "flag"}));
        assert_eq!(choices_from_json(&j), vec![c[1].clone()]);
    }

    #[test]
    fn answers_are_taken_only_for_what_was_offered() {
        let c = offered();
        // Everything answered.
        assert_eq!(
            accept(&c, &json!({"where": "main", "loud": true})),
            Ok(json!({"where": "main", "loud": true}))
        );
        // Unanswered choices keep what the page first showed.
        assert_eq!(
            accept(&c, &Value::Null),
            Ok(json!({"where": "this", "loud": false}))
        );
        assert_eq!(
            accept(&c, &json!({"loud": true})),
            Ok(json!({"where": "this", "loud": true}))
        );
        for bad in [
            json!({"where": "everywhere"}),
            json!({"where": true}),
            json!({"loud": "yes"}),
            json!({"loud": 1}),
            json!({"owner": "ben"}),
            json!({"where": "main", "chat_id": "someone-elses"}),
            json!(["main"]),
            json!("main"),
        ] {
            let e = accept(&c, &bad).unwrap_err();
            assert!(!e.contains("someone-elses") && !e.contains("ben"), "{e}");
        }
        // Nothing offered: nothing is taken.
        assert_eq!(accept(&[], &Value::Null), Ok(json!({})));
        assert_eq!(accept(&[], &json!({})), Ok(json!({})));
        assert!(accept(&[], &json!({"loud": true})).is_err());
    }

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
        let f = shown_fields(&desc("mail", "send"), &[], &[], &args);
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
                "browser",
                "login",
                json!({"site": "example.org"}),
                &["Site"],
            ),
            ("testgate", "act", json!({"note": "n"}), &["Note"]),
        ];
        for (c, m, args, want) in cases {
            assert_eq!(
                &labels(&shown_fields(&desc(c, m), &[], &[], args)),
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
        let f = shown_fields(&desc("browser", "click"), &read, &[], &json!({"n": 7}));
        assert_eq!(labels(&f), ["Site", "Button", "Element number"]);
    }

    #[test]
    fn a_missing_optional_field_is_left_out() {
        let f = shown_fields(
            &desc("mail", "send"),
            &[],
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
            &[],
            &json!({"note": "n", "To": "boss@x.org", "aaa": 1}),
        );
        assert_eq!(labels(&f), ["Note", "To", "aaa"]);
        assert!(!f[0].extra && f[1].extra && f[2].extra);
        // specs/032: one the gateway says in its own words is still
        // an extra, and marked as restated; old stored rows have no mark.
        let f = shown_fields(
            &desc("testgate", "act"),
            &[],
            &["aaa"],
            &json!({"note": "n", "To": "boss@x.org", "aaa": 1}),
        );
        assert!(f[2].extra && f[2].restated && !f[1].restated);
        assert_eq!(from_json(&to_json(&f)), f);
        assert!(!from_json(&json!([["aaa", 1, "other", true]]))[0].restated);
    }

    #[test]
    fn a_method_without_key_fields_still_shows_everything() {
        // US1 scenario 5: in a stable order.
        let mut d = desc("testgate", "act");
        d.key_fields.clear();
        let f = shown_fields(&d, &[], &[], &json!({"b": 2, "a": 1}));
        assert_eq!(labels(&f), ["a", "b"]);
    }

    #[test]
    fn stored_fields_round_trip_and_junk_is_skipped() {
        let f = shown_fields(
            &desc("mail", "send"),
            &[],
            &[],
            &json!({"to": ["a@x.org"], "subject": "s", "body": "b"}),
        );
        assert_eq!(from_json(&to_json(&f)), f);
        assert!(from_json(&json!([["x"], 3, ["l", 1, "text", "no"]])).is_empty());
    }
}

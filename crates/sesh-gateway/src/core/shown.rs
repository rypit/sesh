//! What a show action returns (ADR 0041 d1, ADR 0043 d11; specs/037
//! contract §7): what its card shows the person, given to the agent too,
//! bounded. The card itself is the effect; this is the result.
//!
//! [`summary`] keeps at most [`ROWS`] rows, cuts each text to [`TEXT`]
//! characters and all of it to [`CHARS`], counting what it left out, and
//! drops any field whose name says it could hold a secret, a login or an
//! address, at any depth. It adds no header of its own: an agent's result
//! reaches it under the untrusted header (contract §14), and what the
//! core did with the card is the core's words in `told`.

use serde_json::{Map, Value, json};

/// The most rows a summary carries.
pub const ROWS: usize = 40;
/// The most characters of any one text in it.
pub const TEXT: usize = 300;
/// The most characters of its rows in all.
pub const CHARS: usize = 8_000;

/// The summary of a card: `lists` are its rows, in the card's order, by
/// name; `fixed` the gateway's own values (a count, a flag).
pub fn summary(lists: Vec<(&'static str, Vec<Value>)>, fixed: &[(&'static str, Value)]) -> Value {
    let total: usize = lists.iter().map(|(_, rows)| rows.len()).sum();
    let mut room = ROWS;
    let mut kept: Vec<(&'static str, Vec<Value>)> = lists
        .into_iter()
        .map(|(name, rows)| {
            let take = rows.len().min(room);
            room -= take;
            (name, rows.into_iter().take(take).map(bounded).collect())
        })
        .collect();
    let whole = |kept: &[(&'static str, Vec<Value>)]| {
        let mut m = Map::new();
        for (k, v) in fixed {
            if !secret_shaped(k) {
                m.insert((*k).to_string(), bounded(v.clone()));
            }
        }
        for (name, rows) in kept {
            m.insert((*name).to_string(), Value::Array(rows.clone()));
        }
        Value::Object(m)
    };
    let mut out = whole(&kept);
    while out.to_string().chars().count() > CHARS {
        match kept.iter_mut().rev().find(|(_, rows)| !rows.is_empty()) {
            Some((_, rows)) => {
                rows.pop();
            }
            None => break,
        }
        out = whole(&kept);
    }
    let left: usize = kept.iter().map(|(_, rows)| rows.len()).sum();
    json!({"summary": out, "left_out": total - left})
}

/// Whether a field's name says it could hold a secret, a login or an
/// address: it never goes into a summary.
fn secret_shaped(key: &str) -> bool {
    let k = key.to_ascii_lowercase();
    [
        "password",
        "passwd",
        "secret",
        "token",
        "totp",
        "otp",
        "username",
        "login",
        "credential",
        "grant",
        "cookie",
        "address",
        "url",
    ]
    .iter()
    .any(|w| k.contains(w))
        || k == "key"
        || k.ends_with("_key")
}

/// A value as a summary carries it: texts cut, secret-shaped fields gone.
fn bounded(v: Value) -> Value {
    match v {
        Value::String(s) if s.chars().count() > TEXT => {
            let mut cut: String = s.chars().take(TEXT - 1).collect();
            cut.push('…');
            Value::String(cut)
        }
        Value::Array(a) => Value::Array(a.into_iter().map(bounded).collect()),
        Value::Object(o) => Value::Object(
            o.into_iter()
                .filter(|(k, _)| !secret_shaped(k))
                .map(|(k, v)| (k, bounded(v)))
                .collect(),
        ),
        v => v,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_summary_is_bounded_says_what_it_left_out_and_holds_no_secret_shaped_field() {
        // L-UNT-027 (the summary's bounds), specs/035 FR-003, FR-004
        let many: Vec<Value> = (0..50)
            .map(|i| json!({"id": i, "text": "x", "password": "p", "site_url": "u"}))
            .collect();
        let out = summary(
            vec![("items", many)],
            &[("count", json!(50)), ("token", json!("t"))],
        );
        let rows = out["summary"]["items"].as_array().unwrap();
        assert_eq!(rows.len(), ROWS);
        assert_eq!(out["left_out"], 10);
        assert_eq!(out["summary"]["count"], 50);
        assert!(out["summary"].get("token").is_none());
        assert!(
            rows.iter()
                .all(|r| r.get("password").is_none() && r.get("site_url").is_none())
        );
        let long = summary(vec![("items", vec![json!({"text": "y".repeat(400)})])], &[]);
        assert_eq!(
            long["summary"]["items"][0]["text"]
                .as_str()
                .unwrap()
                .chars()
                .count(),
            TEXT
        );
        let big: Vec<Value> = (0..40).map(|_| json!({"text": "z".repeat(290)})).collect();
        let out = summary(vec![("items", big)], &[]);
        assert!(out["summary"].to_string().chars().count() <= CHARS);
        assert!(out["left_out"].as_u64().unwrap() > 0);
    }
}

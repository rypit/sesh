//! `sesh policy list|allow|deny|revoke` (specs/015 contracts/admin-api.md).
//! The gateway holds the rules and is their one writer: these commands
//! ask its admin API, so it checks every value and audits the change.

use crate::credential::{admin_get, admin_post};
use crate::host::http::Http;
use crate::secrets::refuse;
use anyhow::Result;
use serde_json::{Map, Value, json};
use std::path::Path;

/// One rule per line: id, owner, agent, action, scope, effect, expiry,
/// last matched.
pub fn list(dir: &Path, http: &dyn Http, owner: Option<&str>, all: bool) -> Result<Vec<String>> {
    let mut path = "/policy?".to_string();
    if let Some(o) = owner {
        path.push_str(&format!("owner={o}&"));
    }
    if all {
        path.push_str("all=1");
    }
    let r = admin_get(dir, http, &path)?;
    if r.status != 200 {
        return Err(refuse(reason(&r.body, r.status)));
    }
    let rules = r.body["rules"].as_array().cloned().unwrap_or_default();
    if rules.is_empty() {
        return Ok(vec!["no rules".into()]);
    }
    Ok(rules.iter().map(line).collect())
}

fn line(r: &Value) -> String {
    let scope: Vec<String> = r["scope"]
        .as_object()
        .map(|m| {
            m.iter()
                .map(|(k, v)| {
                    let vals: Vec<&str> = v
                        .as_array()
                        .map(|a| a.iter().filter_map(Value::as_str).collect())
                        .unwrap_or_default();
                    format!(
                        "{k}={}",
                        if vals.is_empty() {
                            "none".into()
                        } else {
                            vals.join(",")
                        }
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    let when = |k: &str| {
        r[k].as_u64()
            .map(|t| t.to_string())
            .unwrap_or_else(|| "never".into())
    };
    format!(
        "{}  {}  {}  {}  {}  {}  expires {}  last matched {}{}",
        r["id"].as_str().unwrap_or("?"),
        r["owner"].as_str().unwrap_or("?"),
        r["agent"].as_str().unwrap_or("all agents"),
        r["action"].as_str().unwrap_or("?"),
        scope.join(" "),
        r["effect"].as_str().unwrap_or("?"),
        when("expires_at"),
        when("last_matched_at"),
        match r["state"].as_str() {
            Some("active") | None => String::new(),
            Some(s) => format!("  ({s})"),
        }
    )
}

/// The scope fields a rule can name, from the command line.
pub struct ScopeArgs<'a> {
    pub recipient: &'a [String],
    pub guest: &'a [String],
    pub site: &'a [String],
    pub note: &'a [String],
}

impl ScopeArgs<'_> {
    fn to_json(&self) -> Value {
        let mut m = Map::new();
        for (k, v) in [
            ("recipient", self.recipient),
            ("guest", self.guest),
            ("site", self.site),
            ("note", self.note),
        ] {
            if !v.is_empty() {
                m.insert(k.into(), json!(v));
            }
        }
        Value::Object(m)
    }
}

/// `--expires 30d` (days only) as a time, from `now`.
fn expiry(expires: Option<&str>, now: u64) -> Result<Option<u64>> {
    match expires {
        None => Ok(None),
        Some(e) => {
            let days = e
                .strip_suffix('d')
                .and_then(|d| d.parse::<u64>().ok())
                .filter(|d| (1..=3650).contains(d))
                .ok_or_else(|| refuse("--expires is a number of days, like 30d"))?;
            Ok(Some(now + days * 86_400))
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn make(
    dir: &Path,
    http: &dyn Http,
    effect: &str,
    action: &str,
    owner: &str,
    agent: Option<&str>,
    scope: &ScopeArgs<'_>,
    expires: Option<&str>,
) -> Result<String> {
    let body = json!({
        "owner": owner, "agent": agent, "action": action, "scope": scope.to_json(),
        "effect": effect, "expires_at": expiry(expires, crate::secrets::now_secs())?,
    });
    let r = admin_post(dir, http, "/policy", &body)?;
    if r.status != 200 {
        return Err(refuse(reason(&r.body, r.status)));
    }
    Ok(format!("made rule {}", line(&r.body["rule"])))
}

pub fn revoke(dir: &Path, http: &dyn Http, id: &str) -> Result<String> {
    let r = admin_post(dir, http, "/policy/revoke", &json!({"id": id}))?;
    if r.status != 200 {
        return Err(refuse(reason(&r.body, r.status)));
    }
    Ok(format!("revoked {id}; the next matching call asks again"))
}

fn reason(body: &Value, status: u16) -> String {
    body["message"]
        .as_str()
        .map(String::from)
        .unwrap_or_else(|| format!("the gateway answered {status}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::fake::FakeHttp;

    fn dir() -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("sesh-policy-{}", std::process::id()));
        crate::secrets::ensure_private_dir(&d).unwrap();
        let mut s = crate::secrets::Secrets::default();
        s.set("SESH_GATEWAY_ADMIN_TOKEN", "admin-tok");
        s.save(&d).unwrap();
        d
    }

    #[test]
    fn allow_sends_the_scope_and_errors_are_refusals() {
        let d = dir();
        let http = FakeHttp::new(|_, url, body| {
            if url.ends_with("/policy") {
                let b = body.unwrap();
                assert_eq!(b["scope"], json!({"recipient": ["@gmail.com", "a@b.org"]}));
                assert_eq!(b["effect"], "allow");
                assert!(b["expires_at"].as_u64().is_some());
                return (
                    200,
                    json!({"rule": {"id": "r1", "owner": "ana", "agent": null,
                    "action": "mail.send", "scope": b["scope"], "effect": "allow", "state": "active"}}),
                );
            }
            (400, json!({"message": "no rule r9"}))
        });
        let scope = ScopeArgs {
            recipient: &["@gmail.com".into(), "a@b.org".into()],
            guest: &[],
            site: &[],
            note: &[],
        };
        let out = make(
            &d,
            &http,
            "allow",
            "mail.send",
            "ana",
            None,
            &scope,
            Some("30d"),
        )
        .unwrap();
        assert!(
            out.contains("r1  ana  all agents  mail.send  recipient=@gmail.com,a@b.org  allow"),
            "{out}"
        );
        let e = revoke(&d, &http, "r9").unwrap_err();
        assert!(
            e.downcast_ref::<crate::secrets::Refusal>().is_some(),
            "exit code 2"
        );
        assert_eq!(e.to_string(), "no rule r9");
        assert!(
            make(
                &d,
                &http,
                "allow",
                "mail.send",
                "ana",
                None,
                &scope,
                Some("soon")
            )
            .is_err()
        );
    }
}

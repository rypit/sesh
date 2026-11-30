//! Seam: the CLI's only route to Open WebUI's API (specs/014 research.md
//! R5, specs/016 research.md R1, R2), over its loopback port. It signs in
//! as the admin, changes the admin's password, lists the accounts to link
//! users by email, and sets who may see each model. It never creates an
//! account or handles a user's password.

use crate::host::http::Http;
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use sesh_core::{AgentsFile, UsersFile};

/// The plain model everyone may use; it has no tools.
pub const PLAIN_MODEL: &str = "agent-main";

/// One Open WebUI account: its id and email, nothing else.
#[derive(Debug, Clone, PartialEq)]
pub struct Account {
    pub id: String,
    pub email: String,
}

/// Who may see a model in Open WebUI's list (a convenience: the chat
/// relay's owner check is the boundary).
#[derive(Debug, Clone, PartialEq)]
pub enum Readers {
    Everyone,
    Account(String),
    Nobody,
}

/// Every account, page by page (Open WebUI pages its user list).
pub fn list_users(http: &dyn Http, base: &str, token: &str) -> Result<Vec<Account>> {
    let mut out = vec![];
    for page in 1..=100 {
        let r = http.get(&format!("{base}/api/v1/users/?page={page}"), Some(token))?;
        if r.status != 200 {
            bail!("Open WebUI refused to list its accounts ({})", r.status);
        }
        let users = r.body["users"].as_array().cloned().unwrap_or_default();
        let total = r.body["total"].as_u64().unwrap_or(0) as usize;
        for u in &users {
            if let (Some(id), Some(email)) = (u["id"].as_str(), u["email"].as_str()) {
                out.push(Account {
                    id: id.into(),
                    email: email.trim().to_ascii_lowercase(),
                });
            }
        }
        if users.is_empty() || out.len() >= total {
            break;
        }
    }
    Ok(out)
}

/// Replaces who may see `model`.
pub fn set_model_grants(
    http: &dyn Http,
    base: &str,
    token: &str,
    model: &str,
    readers: &Readers,
) -> Result<()> {
    let grant =
        |id: &str| json!({"principal_type": "user", "principal_id": id, "permission": "read"});
    let grants: Vec<Value> = match readers {
        Readers::Everyone => vec![grant("*")],
        Readers::Account(id) => vec![grant(id)],
        Readers::Nobody => vec![],
    };
    let r = http.post(
        &format!("{base}/api/v1/models/model/access/update"),
        Some(token),
        &json!({"id": model, "name": model, "access_grants": grants}),
    )?;
    if r.status != 200 {
        bail!("Open WebUI refused to set who sees {model} ({})", r.status);
    }
    Ok(())
}

/// Sets each linked user's account id from the accounts, by email; clears
/// it when none or more than one matches. Returns whether anything
/// changed, and a line for each ambiguous email.
pub fn resolve(users: &mut UsersFile, accounts: &[Account]) -> (bool, Vec<String>) {
    let mut changed = false;
    let mut lines = vec![];
    for u in &mut users.users {
        let found = match &u.email {
            None => None,
            Some(e) => {
                let hits: Vec<&Account> = accounts.iter().filter(|a| &a.email == e).collect();
                if hits.len() > 1 {
                    lines.push(format!(
                        "{}: more than one Open WebUI account has {e}; nobody can chat with their agents until only one does",
                        u.name
                    ));
                    None
                } else {
                    hits.first().map(|a| a.id.clone())
                }
            }
        };
        if u.webui_id != found {
            u.webui_id = found;
            changed = true;
        }
    }
    (changed, lines)
}

/// What `sesh up` does once Open WebUI is up (specs/016 research.md R6):
/// links users to accounts, then shows each agent with a runtime to its
/// owner only and the plain model to everyone. Returns whether
/// `users.toml` changed, and the report's lines.
pub fn sync(
    http: &dyn Http,
    base: &str,
    admin: (&str, &str),
    users: &mut UsersFile,
    agents: &AgentsFile,
) -> Result<(bool, Vec<String>)> {
    let token = sign_in(http, base, admin.0, admin.1)?;
    let accounts = list_users(http, base, &token)?;
    let (changed, mut lines) = resolve(users, &accounts);
    set_model_grants(http, base, &token, PLAIN_MODEL, &Readers::Everyone)?;
    for a in agents.agents.iter().filter(|a| a.runtime.is_some()) {
        let owner = users.get(&a.owner);
        let readers = match owner.and_then(|u| u.webui_id.clone()) {
            Some(id) => Readers::Account(id),
            None => Readers::Nobody,
        };
        set_model_grants(http, base, &token, &a.name, &readers)?;
        match owner {
            Some(u) if u.webui_id.is_some() => {}
            Some(u) => lines.push(match &u.email {
                None => format!(
                    "{}: nobody can chat with it until {} is linked (`sesh user link {} --email …`)",
                    a.name, u.name, u.name
                ),
                Some(e) => format!(
                    "{}: nobody can chat with it until {e} has an Open WebUI account (create it, then `sesh up`)",
                    a.name
                ),
            }),
            None => {}
        }
    }
    Ok((changed, lines))
}

pub fn base_url(port: u16) -> String {
    format!("http://127.0.0.1:{port}")
}

/// A session token for `email`, or an error naming the refusal (never a value).
/// Open WebUI limits sign-ins per account; `sesh up` and the doctor sign
/// in each time, so a burst of them waits for the limit rather than fail.
/// Open WebUI counts every attempt in a rolling 3-minute window of
/// one-minute buckets (15 per account), so the waits are a minute apart.
const RATE_LIMITED_WAITS: [std::time::Duration; 4] = [std::time::Duration::from_secs(60); 4];

/// The file recording the last sync: its fingerprint and when.
pub const SYNC_STAMP: &str = ".webui-sync";

/// How long a sync with the same users and agents is trusted: `sesh up`
/// in a burst (rotations) skips the sign-in; later runs re-check the
/// accounts (a deleted or recreated one).
pub const SYNC_FRESH_SECS: u64 = 600;

/// What a sync depends on: the users (with their links) and which agent
/// with a runtime each user owns.
pub fn sync_fingerprint(users: &UsersFile, agents: &AgentsFile) -> String {
    let mut s = toml::to_string(users).unwrap_or_default();
    for a in agents.agents.iter().filter(|a| a.runtime.is_some()) {
        s.push_str(&format!("\n{}={}", a.name, a.owner));
    }
    sesh_core::util::sha256_hex(s.as_bytes())
}

/// Whether the stamp at `path` shows the same fingerprint, synced less
/// than [`SYNC_FRESH_SECS`] before `now`.
pub fn recently_synced(path: &std::path::Path, fingerprint: &str, now: u64) -> bool {
    let Ok(text) = std::fs::read_to_string(path) else {
        return false;
    };
    let mut parts = text.split_whitespace();
    match (
        parts.next(),
        parts.next().and_then(|t| t.parse::<u64>().ok()),
    ) {
        (Some(fp), Some(at)) => fp == fingerprint && now >= at && now - at < SYNC_FRESH_SECS,
        _ => false,
    }
}

pub fn record_sync(path: &std::path::Path, fingerprint: &str, now: u64) -> Result<()> {
    std::fs::write(path, format!("{fingerprint} {now}\n"))?;
    Ok(())
}

pub fn sign_in(http: &dyn Http, base: &str, email: &str, password: &str) -> Result<String> {
    sign_in_waiting(http, base, email, password, &RATE_LIMITED_WAITS)
}

/// [`sign_in`], waiting `waits` in turn while Open WebUI answers 429.
fn sign_in_waiting(
    http: &dyn Http,
    base: &str,
    email: &str,
    password: &str,
    waits: &[std::time::Duration],
) -> Result<String> {
    let mut waits = waits.iter();
    let r = loop {
        let r = http.post(
            &format!("{base}/api/v1/auths/signin"),
            None,
            &json!({"email": email, "password": password}),
        )?;
        match (r.status, waits.next()) {
            (429, Some(w)) => std::thread::sleep(*w),
            _ => break r,
        }
    };
    if r.status != 200 {
        bail!("Open WebUI refused the admin's sign-in ({})", r.status);
    }
    r.body["token"]
        .as_str()
        .map(str::to_string)
        .context("Open WebUI's sign-in reply had no token")
}

/// Changes the admin's password, signed in with the old one.
pub fn change_admin_password(
    http: &dyn Http,
    base: &str,
    email: &str,
    old: &str,
    new: &str,
) -> Result<()> {
    let token = sign_in(http, base, email, old)?;
    let r = http.post(
        &format!("{base}/api/v1/auths/update/password"),
        Some(&token),
        &json!({"password": old, "new_password": new}),
    )?;
    if r.status != 200 {
        bail!("Open WebUI refused the password change ({})", r.status);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::fake::FakeHttp;

    fn user(name: &str, email: Option<&str>) -> sesh_core::User {
        sesh_core::User {
            name: name.into(),
            topic: format!("t-{name}"),
            email: email.map(String::from),
            webui_id: None,
        }
    }

    /// An Open WebUI with ana's account (and the admin's), recording grants.
    fn webui(grants: std::rc::Rc<std::cell::RefCell<Vec<Value>>>) -> FakeHttp {
        FakeHttp::new(move |_, url, body| {
            if url.ends_with("/signin") {
                return (200, json!({"token": "t"}));
            }
            if url.contains("/api/v1/users/?page=1") {
                return (
                    200,
                    json!({"total": 2, "users": [
                        {"id": "id-ana", "email": "Ana@Example.org", "name": "Ana"},
                        {"id": "id-admin", "email": "admin@sesh.test", "role": "admin"}
                    ]}),
                );
            }
            if url.ends_with("/model/access/update") {
                grants.borrow_mut().push(body.unwrap().clone());
                return (200, json!({}));
            }
            (404, json!({}))
        })
    }

    #[test]
    fn sync_links_by_email_and_shows_each_agent_to_its_owner_only() {
        let grants = std::rc::Rc::new(std::cell::RefCell::new(vec![]));
        let http = webui(grants.clone());
        let mut users = UsersFile {
            users: vec![
                user("ana", Some("ana@example.org")),
                user("ben", Some("ben@example.org")),
                user("cy", None),
            ],
        };
        users.users[1].webui_id = Some("stale".into());
        let agent = |name: &str, owner: &str, rt: bool| sesh_core::Agent {
            name: name.into(),
            token_sha256: "0".repeat(64),
            connectors: vec![],
            owner: owner.into(),
            runtime: rt.then(|| "hermes".into()),
        };
        let agents = AgentsFile {
            agents: vec![
                agent("ana-bot", "ana", true),
                agent("ben-bot", "ben", true),
                agent("cy-bot", "cy", true),
                agent("tool-only", "ana", false),
            ],
        };
        let (changed, lines) = sync(
            &http,
            "http://x",
            ("admin@sesh.test", "pw"),
            &mut users,
            &agents,
        )
        .unwrap();
        assert!(changed);
        assert_eq!(users.users[0].webui_id.as_deref(), Some("id-ana"));
        assert_eq!(
            users.users[1].webui_id, None,
            "no account: the stale id goes"
        );
        let g = grants.borrow();
        let ids: Vec<&str> = g.iter().map(|b| b["id"].as_str().unwrap()).collect();
        assert_eq!(ids, vec!["agent-main", "ana-bot", "ben-bot", "cy-bot"]);
        assert_eq!(g[0]["access_grants"][0]["principal_id"], "*");
        assert_eq!(g[1]["access_grants"][0]["principal_id"], "id-ana");
        assert_eq!(g[2]["access_grants"], json!([]), "ben has no account");
        assert_eq!(g[3]["access_grants"], json!([]), "cy isn't linked");
        assert!(
            lines[0].contains("until ben@example.org has an Open WebUI account"),
            "{lines:?}"
        );
        assert!(
            lines[1].contains("`sesh user link cy --email …`"),
            "{lines:?}"
        );
        drop(g);
        let (again, _) = sync(
            &http,
            "http://x",
            ("admin@sesh.test", "pw"),
            &mut users,
            &agents,
        )
        .unwrap();
        assert!(!again, "unchanged the second time");
    }

    #[test]
    fn two_accounts_with_one_email_link_nobody() {
        let accounts = [
            Account {
                id: "a".into(),
                email: "x@y.org".into(),
            },
            Account {
                id: "b".into(),
                email: "x@y.org".into(),
            },
        ];
        let mut users = UsersFile {
            users: vec![user("ana", Some("x@y.org"))],
        };
        let (_, lines) = resolve(&mut users, &accounts);
        assert_eq!(users.users[0].webui_id, None);
        assert!(lines[0].contains("more than one"), "{lines:?}");
    }

    #[test]
    fn a_sync_is_skipped_only_when_nothing_changed_lately() {
        let d = std::env::temp_dir().join(format!("sesh-webui-stamp-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join(SYNC_STAMP);
        let _ = std::fs::remove_file(&p);
        let mut users = UsersFile {
            users: vec![user("ana", Some("ana@x.org"))],
        };
        let agents = AgentsFile::default();
        let fp = sync_fingerprint(&users, &agents);
        assert!(!recently_synced(&p, &fp, 1000), "never synced");
        record_sync(&p, &fp, 1000).unwrap();
        assert!(recently_synced(&p, &fp, 1000 + SYNC_FRESH_SECS - 1));
        assert!(!recently_synced(&p, &fp, 1000 + SYNC_FRESH_SECS), "stale");
        users.users[0].email = Some("ana2@x.org".into());
        assert!(
            !recently_synced(&p, &sync_fingerprint(&users, &agents), 1001),
            "a changed link syncs again"
        );
        std::fs::write(&p, "garbage").unwrap();
        assert!(!recently_synced(&p, &fp, 1001));
    }

    #[test]
    fn a_rate_limited_sign_in_waits_then_succeeds_or_gives_up() {
        let tries = std::rc::Rc::new(std::cell::Cell::new(0));
        let t = tries.clone();
        let http = FakeHttp::new(move |_, _, _| {
            t.set(t.get() + 1);
            if t.get() < 3 {
                (429, json!({"detail": "API rate limit exceeded"}))
            } else {
                (200, json!({"token": "t"}))
            }
        });
        let no_wait = [std::time::Duration::ZERO; 5];
        assert_eq!(
            sign_in_waiting(&http, "http://x", "a@b", "pw", &no_wait).unwrap(),
            "t"
        );
        assert_eq!(tries.get(), 3);
        let always = FakeHttp::new(|_, _, _| (429, json!({})));
        let e = sign_in_waiting(&always, "http://x", "a@b", "pw", &no_wait[..2]).unwrap_err();
        assert!(e.to_string().contains("(429)"), "{e}");
    }

    #[test]
    fn a_refused_sign_in_names_the_status_and_no_value() {
        let http = FakeHttp::new(|_, _, _| (401, json!({"detail": "pw-secret wrong"})));
        let e = sync(
            &http,
            "http://x",
            ("admin@sesh.test", "pw-secret"),
            &mut UsersFile::default(),
            &AgentsFile::default(),
        )
        .unwrap_err()
        .to_string();
        assert!(e.contains("(401)") && !e.contains("pw-secret"), "{e}");
    }

    #[test]
    fn signs_in_with_the_old_password_then_changes_it() {
        let http = FakeHttp::new(|_, url, body| {
            let b = body.unwrap();
            if url.ends_with("/signin") {
                return if b["password"] == "old" {
                    (200, json!({"token": "t"}))
                } else {
                    (400, json!({"detail": "wrong"}))
                };
            }
            assert!(url.ends_with("/update/password"));
            assert_eq!(
                (b["password"].as_str(), b["new_password"].as_str()),
                (Some("old"), Some("new"))
            );
            (200, json!(true))
        });
        change_admin_password(&http, "http://x", "a@b", "old", "new").unwrap();
        let e = change_admin_password(&http, "http://x", "a@b", "wrong", "new").unwrap_err();
        assert!(
            e.to_string().contains("refused the admin's sign-in (400)"),
            "{e}"
        );
        assert!(!e.to_string().contains("wrong"), "no value in the error");
    }
}

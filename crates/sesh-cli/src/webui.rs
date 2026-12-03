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

/// Open WebUI's access grants for `readers`.
fn grants(readers: &Readers) -> Vec<Value> {
    let grant =
        |id: &str| json!({"principal_type": "user", "principal_id": id, "permission": "read"});
    match readers {
        Readers::Everyone => vec![grant("*")],
        Readers::Account(id) => vec![grant(id)],
        Readers::Nobody => vec![],
    }
}

/// Replaces who may see `model`.
pub fn set_model_grants(
    http: &dyn Http,
    base: &str,
    token: &str,
    model: &str,
    name: &str,
    readers: &Readers,
) -> Result<()> {
    let grants = grants(readers);
    let r = http.post(
        &format!("{base}/api/v1/models/model/access/update"),
        Some(token),
        &json!({"id": model, "name": name, "access_grants": grants}),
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
    set_model_entry(
        http,
        base,
        &token,
        PLAIN_MODEL,
        PLAIN_MODEL,
        &Readers::Everyone,
    )?;
    for a in agents.agents.iter().filter(|a| a.runtime.is_some()) {
        let owner = users.get(&a.owner);
        let readers = match owner.and_then(|u| u.webui_id.clone()) {
            Some(id) => Readers::Account(id),
            None => Readers::Nobody,
        };
        set_model_entry(http, base, &token, &a.name, a.shown(), &readers)?;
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
    // What each entry is written with (specs/018): a change re-syncs.
    s.push_str(&entry_meta().to_string());
    for a in agents.agents.iter().filter(|a| a.runtime.is_some()) {
        s.push_str(&format!("\n{}={}={}", a.name, a.owner, a.shown()));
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

/// Where `sesh doctor` reads a pinned setting back (specs/018 R6).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Source {
    /// A flag under `features` in `/api/config`.
    Feature(&'static str),
    /// A default user permission, `section.key`, from
    /// `/api/v1/users/default/permissions`.
    Permission(&'static str),
    /// A connection list: the admin endpoint and its key.
    Connections(&'static str, &'static str),
}

/// One Open WebUI setting sesh pins (specs/018 data-model.md "Pin").
#[derive(Debug, Clone, Copy)]
pub struct Pin {
    pub env: &'static str,
    pub value: &'static str,
    pub source: Source,
    pub principle: &'static str,
    pub reason: &'static str,
}

const fn pin(
    env: &'static str,
    value: &'static str,
    source: Source,
    principle: &'static str,
    reason: &'static str,
) -> Pin {
    Pin {
        env,
        value,
        source,
        principle,
        reason,
    }
}

/// Every Open WebUI v0.13.5 setting sesh pins off (specs/018 research.md
/// R3, ADR 0025). `deploy/compose.yaml` sets each; `sesh doctor` reads
/// each back from the running Open WebUI.
pub const PINS: &[Pin] = &[
    pin(
        "ENABLE_PLUGINS",
        "False",
        Source::Feature("enable_plugins"),
        "II",
        "plugins (Tools, Functions, tool servers, machines) run outside the gateway",
    ),
    pin(
        "ENABLE_TOOLS",
        "False",
        Source::Feature("enable_tools"),
        "VI",
        "Tools are code stored in Open WebUI's database",
    ),
    pin(
        "ENABLE_FUNCTIONS",
        "False",
        Source::Feature("enable_functions"),
        "VI",
        "Functions are code stored in Open WebUI's database",
    ),
    pin(
        "ENABLE_TOOL_SERVERS",
        "False",
        Source::Feature("enable_tool_servers"),
        "II",
        "tool servers and machines are routes around the gateway",
    ),
    pin(
        "TOOL_SERVER_CONNECTIONS",
        "[]",
        Source::Connections("/api/v1/configs/tool_servers", "TOOL_SERVER_CONNECTIONS"),
        "II",
        "a tool server is a route around the gateway",
    ),
    pin(
        "MACHINE_CONNECTIONS",
        "[]",
        Source::Connections("/api/v1/configs/machines", "MACHINE_CONNECTIONS"),
        "II",
        "a machine or Open Terminal server gives models a shell",
    ),
    pin(
        "ENABLE_CODE_EXECUTION",
        "False",
        Source::Feature("enable_code_execution"),
        "II",
        "code execution runs model-written code outside the executor",
    ),
    pin(
        "ENABLE_CODE_INTERPRETER",
        "False",
        Source::Feature("enable_code_interpreter"),
        "II",
        "the code interpreter runs model-written code outside the executor",
    ),
    pin(
        "ENABLE_CHANNELS",
        "False",
        Source::Feature("enable_channels"),
        "IV",
        "channels are shared between people",
    ),
    pin(
        "ENABLE_AUTOMATIONS",
        "False",
        Source::Feature("enable_automations"),
        "VI",
        "automations run prompts on a schedule outside the gateway",
    ),
    pin(
        "ENABLE_AUTOMATION_WEBHOOKS",
        "False",
        Source::Feature("enable_automation_webhooks"),
        "II",
        "automation webhooks let outside services start chats",
    ),
    pin(
        "ENABLE_APPS",
        "False",
        Source::Feature("enable_apps"),
        "II",
        "apps run third-party code in chats",
    ),
    pin(
        "ENABLE_USER_WEBHOOKS",
        "False",
        Source::Feature("enable_user_webhooks"),
        "VII",
        "user webhooks send chat events to any address",
    ),
    pin(
        "ENABLE_COMMUNITY_SHARING",
        "False",
        Source::Feature("enable_community_sharing"),
        "VII",
        "community sharing sends chats to an outside site",
    ),
    pin(
        "USER_PERMISSIONS_WORKSPACE_TOOLS_ACCESS",
        "False",
        Source::Permission("workspace.tools"),
        "VI",
        "people could write Tools, which are code",
    ),
    pin(
        "USER_PERMISSIONS_WORKSPACE_SKILLS_ALLOW_SHARING",
        "False",
        Source::Permission("sharing.skills"),
        "IV",
        "a shared skill reaches another person's agent",
    ),
    pin(
        "USER_PERMISSIONS_WORKSPACE_SKILLS_ALLOW_PUBLIC_SHARING",
        "False",
        Source::Permission("sharing.public_skills"),
        "IV",
        "a public skill reaches everyone's agents",
    ),
];

/// Where `sesh doctor` reads a chat-key setting back.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum KeySource {
    /// A flag under `features` in `/api/config`.
    Feature(&'static str),
    /// A default user permission, `section.key`.
    Permission(&'static str),
    /// A key in the admin's `/api/v1/auths/admin/config`.
    Admin(&'static str),
}

/// One Open WebUI setting sesh turns on (unlike [`PINS`], which are off).
#[derive(Debug, Clone, Copy)]
pub struct KeySetting {
    pub env: &'static str,
    pub value: &'static str,
    pub source: KeySource,
    pub reason: &'static str,
}

/// The admin's settings route, where the key restriction is read back.
pub const ADMIN_CONFIG_PATH: &str = "/api/v1/auths/admin/config";

/// The route prefixes a key may use: the person's chats (specs/022
/// contracts/webui-chats.md) and the person's files (specs/028, ADR
/// 0036). Open WebUI gives a key only its own person's of either.
pub const CHAT_KEY_ENDPOINTS: &str = "/api/v1/chats,/api/v1/files";

/// Open WebUI's API keys, on and limited to the chat routes (specs/022,
/// ADR 0029): the gateway posts a schedule's results into its owner's
/// chats with a key the admin issues for that person. The restriction is
/// what keeps such a key off every other route, so `sesh doctor`'s
/// `webui-features` fails without it.
pub const CHAT_KEY_SETTINGS: &[KeySetting] = &[
    KeySetting {
        env: "ENABLE_API_KEYS",
        value: "True",
        source: KeySource::Feature("enable_api_keys"),
        reason: "the gateway posts results with a key per person",
    },
    KeySetting {
        env: "USER_PERMISSIONS_FEATURES_API_KEYS",
        value: "True",
        source: KeySource::Permission("features.api_keys"),
        reason: "Open WebUI issues a key only for a person who may hold one",
    },
    KeySetting {
        env: "ENABLE_API_KEYS_ENDPOINT_RESTRICTIONS",
        value: "True",
        source: KeySource::Admin("ENABLE_API_KEYS_ENDPOINT_RESTRICTIONS"),
        reason: "without it a chat key reaches every Open WebUI route",
    },
    KeySetting {
        env: "API_KEYS_ALLOWED_ENDPOINTS",
        value: CHAT_KEY_ENDPOINTS,
        source: KeySource::Admin("API_KEYS_ALLOWED_ENDPOINTS"),
        reason: "a chat key may reach the chat and file routes and nothing else",
    },
];

/// Whether Open WebUI accepts a person's chat key (specs/022
/// contracts/webui-chats.md). An error means it couldn't be told (Open
/// WebUI down, an odd answer): a key is never replaced on that alone.
pub fn chat_key_works(http: &dyn Http, base: &str, key: &str) -> Result<bool> {
    let r = http.get(&format!("{base}/api/v1/chats/pinned"), Some(key))?;
    match r.status {
        200 => Ok(true),
        401 | 403 => Ok(false),
        s => bail!("Open WebUI answered {s} to a chat key check"),
    }
}

/// Issues a chat key for the account `webui_id`, as the admin. Open WebUI
/// keeps one key per person, so this ends that person's old one.
pub fn issue_chat_key(http: &dyn Http, base: &str, token: &str, webui_id: &str) -> Result<String> {
    let r = http.post(
        &format!("{base}/api/v1/users/{webui_id}/api_key/rotate"),
        Some(token),
        &json!({}),
    )?;
    match r.body["api_key"].as_str() {
        Some(k) if r.status == 200 && k.starts_with("sk-") => Ok(k.to_string()),
        _ => bail!(
            "Open WebUI wouldn't issue a chat key ({}); check `sesh doctor`'s webui-features",
            r.status
        ),
    }
}

/// Open WebUI v0.13.5's built-in tool categories (`utils/tools.py`).
pub const BUILTIN_TOOL_CATEGORIES: [&str; 21] = [
    "automations",
    "calendar",
    "channels",
    "chats",
    "code_interpreter",
    "files",
    "image_generation",
    "knowledge",
    "memory",
    "notes",
    "notifications",
    "skills",
    "subagents",
    "tasks",
    "time",
    "tools",
    "user_input",
    "users",
    "video_generation",
    "visualizations",
    "web_search",
];

/// The `meta` of every model entry sesh makes (specs/018 R4): no built-in
/// tools, so no model can write a skill or an automation. A person's own
/// skills still reach the model, as text. And no file context (specs/028
/// FR-006): Open WebUI adds an attached document's text to a request by
/// itself unless told not to; only the gateway tells an agent about
/// files.
pub fn entry_meta() -> Value {
    let cats: serde_json::Map<String, Value> = BUILTIN_TOOL_CATEGORIES
        .iter()
        .map(|c| (c.to_string(), json!(false)))
        .collect();
    json!({"capabilities": {"builtin_tools": false, "file_context": false}, "builtinTools": cats})
}

/// Whether a model entry's meta has every built-in tool off, and Open
/// WebUI's own file context with them.
pub fn builtin_tools_off(meta: &Value) -> bool {
    meta.pointer("/capabilities/builtin_tools") == Some(&json!(false))
        && meta.pointer("/capabilities/file_context") == Some(&json!(false))
        && BUILTIN_TOOL_CATEGORIES
            .iter()
            .all(|c| meta["builtinTools"][c] == json!(false))
}

/// Shows `model` to `readers` under `name` and turns its built-in tools
/// off. `model` is the entry's id: an agent's id, never its display name
/// (specs/024 FR-003).
pub fn set_model_entry(
    http: &dyn Http,
    base: &str,
    token: &str,
    model: &str,
    name: &str,
    readers: &Readers,
) -> Result<()> {
    // Creates the entry when Open WebUI has none yet.
    set_model_grants(http, base, token, model, name, readers)?;
    let r = http.post(
        &format!("{base}/api/v1/models/model/update"),
        Some(token),
        &json!({"id": model, "name": name, "meta": entry_meta(), "params": {},
                "access_grants": grants(readers)}),
    )?;
    if r.status != 200 {
        bail!(
            "Open WebUI refused to turn off {model}'s built-in tools ({})",
            r.status
        );
    }
    Ok(())
}

/// What the running Open WebUI reports about its pinned settings, read as
/// the admin (specs/018 R6). `None` for what it wouldn't say.
#[derive(Debug, Clone)]
pub struct Features {
    /// `/api/config`, with its `features`.
    pub config: Value,
    /// The default user permissions.
    pub permissions: Value,
    /// Each connection list, by its key.
    pub connections: Value,
    pub tools: Option<Value>,
    /// Each of sesh's model entries and its `meta`, if it has an entry.
    pub models: Vec<(String, Option<Value>)>,
    /// The `content-security-policy` header on Open WebUI's page.
    pub policy: Option<String>,
    /// The admin's settings ([`ADMIN_CONFIG_PATH`]), for the key
    /// restriction (specs/022).
    pub admin: Option<Value>,
}

/// Reads [`Features`] from the running Open WebUI.
pub fn features(http: &dyn Http, base: &str, token: &str, models: &[String]) -> Result<Features> {
    let get = |path: &str| -> Result<Value> {
        let r = http.get(&format!("{base}{path}"), Some(token))?;
        if r.status != 200 {
            bail!("{path} answered {}", r.status);
        }
        Ok(r.body)
    };
    let config = get("/api/config")?;
    let permissions = get("/api/v1/users/default/permissions")?;
    let mut connections = serde_json::Map::new();
    for p in PINS {
        if let Source::Connections(path, key) = p.source
            && let Some(v) = get(path)?.get(key)
        {
            connections.insert(key.to_string(), v.clone());
        }
    }
    let tools = get("/api/v1/tools/").ok();
    let mut entries = vec![];
    for m in models {
        let r = http.get(&format!("{base}/api/v1/models/model?id={m}"), Some(token))?;
        let meta = (r.status == 200 && r.body.is_object()).then(|| r.body["meta"].clone());
        entries.push((m.clone(), meta));
    }
    let page = http.get(&format!("{base}/"), None)?;
    Ok(Features {
        config,
        permissions,
        connections: Value::Object(connections),
        tools,
        models: entries,
        policy: page.header("content-security-policy").map(String::from),
        admin: get(ADMIN_CONFIG_PATH).ok(),
    })
}

/// Open WebUI's content-security policy (specs/018 R5, specs/031): a
/// reply can load images and media only from Open WebUI itself, and a
/// frame only from the gateway's pages, at the origin of
/// `approvals_base_url`: not from Open WebUI's own address, where a
/// stored HTML file would be a page of someone else's in the chat
/// (`blob:` is Open WebUI's own preview of a file, scripts off). A
/// script reaches only Open WebUI, and a form is sent only there, so
/// nothing shown in the chat can send anything out.
pub fn content_security_policy(approvals_base_url: &str) -> String {
    let url = approvals_base_url.trim();
    let (scheme, rest) = url.split_once("://").unwrap_or(("http", url));
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    format!(
        "img-src 'self' data: blob:; media-src 'self' data: blob:; frame-src {scheme}://{host} blob:; connect-src 'self' data: blob:; form-action 'self'; object-src 'none'"
    )
}

/// The policy Open WebUI puts inside every page it previews from a
/// reply or a file (its `IFRAME_CSP`; specs/031 FR-002): the page may
/// run its own inline script and style, and load, send or open nothing.
/// `deploy/compose.yaml` holds the same text.
pub const IFRAME_POLICY: &str = "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; connect-src 'none'; frame-src 'none'; form-action 'none'; base-uri 'none'; img-src data: blob:; media-src data: blob:; font-src data:";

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
            home: None,
            language: None,
            units: None,
            dates: None,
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
            if url.ends_with("/model/update") {
                let b = body.unwrap();
                // specs/018 R4: the same grants, built-in tools off.
                assert!(builtin_tools_off(&b["meta"]), "{b}");
                let last = grants.borrow().last().cloned().unwrap();
                assert_eq!(
                    (&b["id"], &b["access_grants"]),
                    (&last["id"], &last["access_grants"])
                );
                return (200, json!({}));
            }
            (404, json!({}))
        })
    }

    #[test]
    fn a_changed_display_name_is_synced() {
        // specs/024 R2: the fingerprint covers what each entry is named.
        let users = UsersFile {
            users: vec![user("ana", Some("ana@example.org"))],
        };
        let mut agents = AgentsFile {
            agents: vec![sesh_core::Agent {
                name: "ana-bot".into(),
                token_sha256: "0".repeat(64),
                connectors: vec![],
                owner: "ana".into(),
                runtime: Some(crate::runtime::NAME.into()),
                display_name: None,
                persona: None,
            }],
        };
        let before = sync_fingerprint(&users, &agents);
        agents.agents[0].persona = Some("Dry humour.".into());
        assert_eq!(
            sync_fingerprint(&users, &agents),
            before,
            "a persona isn't shown in the chat app"
        );
        agents.agents[0].display_name = Some("max".into());
        assert_ne!(sync_fingerprint(&users, &agents), before);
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
            runtime: rt.then(|| crate::runtime::NAME.into()),
            display_name: None,
            persona: None,
        };
        let mut agents = AgentsFile {
            agents: vec![
                agent("ana-bot", "ana", true),
                agent("ben-bot", "ben", true),
                agent("cy-bot", "cy", true),
                agent("tool-only", "ana", false),
            ],
        };
        // specs/024: ben's agent has a name of its own; the others don't.
        agents.agents[1].display_name = Some("max".into());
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
        // Each entry keeps its id and is named by its display name: two
        // people's agents can both be called sesh (specs/024 FR-003).
        let names: Vec<&str> = g.iter().map(|b| b["name"].as_str().unwrap()).collect();
        assert_eq!(names, vec!["agent-main", "sesh", "max", "sesh"]);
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

    #[test]
    fn the_policy_names_only_the_gateways_origin() {
        let p = content_security_policy("http://sesh.tail1234.ts.net:7002/");
        assert_eq!(
            p,
            "img-src 'self' data: blob:; media-src 'self' data: blob:; frame-src http://sesh.tail1234.ts.net:7002 blob:; connect-src 'self' data: blob:; form-action 'self'; object-src 'none'"
        );
        assert!(
            content_security_policy("https://h/base/path?x#y")
                .contains("frame-src https://h blob:;")
        );
        // specs/031 FR-001, FR-002: no frame from Open WebUI's own
        // address, and no request or form to anywhere else.
        assert!(!p.contains("frame-src 'self'") && p.contains("connect-src 'self'"));
        for part in IFRAME_POLICY.split("; ") {
            assert!(
                !part.contains("http") && !part.contains('*') && !part.contains("'self'"),
                "a previewed page reaches nothing: {part}"
            );
        }
        assert!(IFRAME_POLICY.starts_with("default-src 'none';"));
        assert!(
            !p.contains("default-src"),
            "Open WebUI's own scripts are untouched"
        );
    }

    #[test]
    fn entries_have_every_built_in_tool_off() {
        assert!(builtin_tools_off(&entry_meta()));
        let mut m = entry_meta();
        m["builtinTools"]["skills"] = json!(true);
        assert!(!builtin_tools_off(&m), "one category on");
        assert!(
            !builtin_tools_off(&json!({})),
            "Open WebUI's defaults are on"
        );
        // specs/028 FR-006: Open WebUI's own file context is off too.
        let mut m = entry_meta();
        m["capabilities"]["file_context"] = json!(true);
        assert!(!builtin_tools_off(&m), "file context on");
        m["capabilities"]
            .as_object_mut()
            .unwrap()
            .remove("file_context");
        assert!(!builtin_tools_off(&m), "left to Open WebUI's default");
    }

    /// The `open-webui` service's environment in `deploy/compose.yaml`.
    fn webui_env() -> Vec<(String, String)> {
        let yaml = crate::up::compose::COMPOSE_YAML;
        let start = yaml.find("\n  open-webui:\n").expect("open-webui service");
        let mut out = vec![];
        let mut in_env = false;
        for line in yaml[start + 1..].lines().skip(1) {
            if line.starts_with("  ") && !line.starts_with("   ") {
                break;
            }
            if line.trim() == "environment:" {
                in_env = true;
                continue;
            }
            if in_env {
                if !line.starts_with("      ") {
                    in_env = false;
                    continue;
                }
                if let Some((k, v)) = line.trim().split_once(':') {
                    out.push((
                        k.to_string(),
                        v.trim().trim_matches('"').trim_matches('\'').to_string(),
                    ));
                }
            }
        }
        out
    }

    #[test]
    fn compose_sets_every_pin() {
        let env = webui_env();
        for p in PINS {
            let got = env
                .iter()
                .find(|(k, _)| k == p.env)
                .map(|(_, v)| v.as_str());
            assert_eq!(got, Some(p.value), "{} in deploy/compose.yaml", p.env);
        }
        assert_eq!(
            env.iter()
                .find(|(k, _)| k == "CONTENT_SECURITY_POLICY")
                .map(|(_, v)| v.as_str()),
            Some("${SESH_WEBUI_CSP:?run sesh up}")
        );
        assert_eq!(
            env.iter()
                .find(|(k, _)| k == "IFRAME_CSP")
                .map(|(_, v)| v.as_str()),
            Some(IFRAME_POLICY)
        );
        assert_eq!(
            env.iter()
                .find(|(k, _)| k == "ENABLE_PERSISTENT_CONFIG")
                .map(|(_, v)| v.as_str()),
            Some("False"),
            "the environment must win over stored settings"
        );
    }

    #[test]
    fn a_chat_key_is_checked_on_the_chat_routes_and_issued_by_the_admin() {
        // specs/022 contracts/webui-chats.md.
        let http = FakeHttp::new(|method, url, _| match (method, url) {
            ("GET", "http://w/api/v1/chats/pinned") => (200, json!([])),
            ("POST", "http://w/api/v1/users/id-ana/api_key/rotate") => {
                (200, json!({"api_key": "sk-abc"}))
            }
            ("POST", "http://w/api/v1/users/id-ben/api_key/rotate") => {
                (403, json!({"detail": "not allowed"}))
            }
            ("POST", "http://w/api/v1/users/id-odd/api_key/rotate") => {
                (200, json!({"api_key": "not-a-key"}))
            }
            _ => (404, json!({})),
        });
        assert!(chat_key_works(&http, "http://w", "sk-abc").unwrap());
        assert_eq!(
            issue_chat_key(&http, "http://w", "t", "id-ana").unwrap(),
            "sk-abc"
        );
        // Refused (API keys off, or the person may not hold one): an
        // error that names the status, never a key.
        let e = issue_chat_key(&http, "http://w", "t", "id-ben")
            .unwrap_err()
            .to_string();
        assert!(e.contains("403") && e.contains("webui-features"), "{e}");
        assert!(issue_chat_key(&http, "http://w", "t", "id-odd").is_err());
        for (status, want) in [
            (401, Some(false)),
            (403, Some(false)),
            (500, None),
            (404, None),
        ] {
            let http = FakeHttp::new(move |_, _, _| (status, json!({})));
            assert_eq!(
                chat_key_works(&http, "http://w", "sk-x").ok(),
                want,
                "{status}"
            );
        }
    }

    #[test]
    fn compose_turns_api_keys_on_only_for_the_chat_routes() {
        // specs/022 contracts/webui-chats.md.
        let env = webui_env();
        let get = |k: &str| env.iter().find(|(e, _)| e == k).map(|(_, v)| v.as_str());
        for s in CHAT_KEY_SETTINGS {
            assert_eq!(
                get(s.env),
                Some(s.value),
                "{} in deploy/compose.yaml",
                s.env
            );
            assert!(
                !PINS.iter().any(|p| p.env == s.env),
                "{} is on, not pinned off",
                s.env
            );
        }
        assert_eq!(get("ENABLE_API_KEYS_ENDPOINT_RESTRICTIONS"), Some("True"));
        assert_eq!(
            get("API_KEYS_ALLOWED_ENDPOINTS"),
            Some("/api/v1/chats,/api/v1/files")
        );
        assert_eq!(CHAT_KEY_SETTINGS.len(), 4);
    }

    #[test]
    fn every_switch_read_in_open_webui_is_pinned_or_left_with_a_reason() {
        let list = include_str!("webui/switches.txt");
        let mut seen = vec![];
        for line in list
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
        {
            let mut parts = line.split_whitespace();
            let (env, status) = (parts.next().unwrap(), parts.next().unwrap_or(""));
            let rest = parts.collect::<Vec<_>>().join(" ");
            match status {
                "pinned" => assert!(
                    PINS.iter().any(|p| p.env == env),
                    "{env} is listed as pinned"
                ),
                "left" => assert!(!rest.is_empty(), "{env} is left alone without a reason"),
                "set" => assert!(
                    CHAT_KEY_SETTINGS.iter().any(|s| s.env == env),
                    "{env} is listed as set"
                ),
                other => panic!("{env}: unknown status {other:?}"),
            }
            seen.push(env);
        }
        for s in CHAT_KEY_SETTINGS {
            assert!(
                seen.contains(&s.env),
                "{} isn't in webui/switches.txt",
                s.env
            );
        }
        for p in PINS {
            assert!(
                seen.contains(&p.env),
                "{} isn't in webui/switches.txt",
                p.env
            );
            assert!(
                ["II", "IV", "VI", "VII"].contains(&p.principle),
                "{}",
                p.env
            );
        }
    }
}

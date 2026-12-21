//! Seam: the CLI's only route to Open WebUI's API (specs/014 research.md
//! R5, specs/016 research.md R1, R2), over its loopback port. It signs in
//! as the admin, changes the admin's password, lists the accounts to link
//! users by email, and sets who may see each model. It never creates an
//! account or handles a user's password.

use crate::host::http::Http;
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use sesh_core::{AgentsFile, UsersFile};

/// The router's chat alias, as Open WebUI lists it from the router. It has
/// no tools and reaches no gateway, so it is no one's agent: Open WebUI
/// uses it only for its own tasks (`TASK_MODEL_EXTERNAL`: a chat's title,
/// its tags), and its entry is hidden from every model list, so it is
/// never picked or made the default (specs/052 FR-001).
pub const PLAIN_MODEL: &str = "agent-main";

/// One Open WebUI account: its id and email, nothing else.
#[derive(Debug, Clone, PartialEq)]
pub struct Account {
    pub id: String,
    pub email: String,
    /// Open WebUI's role: `admin`, `user` or `pending`.
    pub role: String,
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
                    role: u["role"].as_str().unwrap_or_default().to_string(),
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
/// owner only, and keeps the plain model for everyone's background tasks
/// but hidden from every list (specs/052). Returns whether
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
    // Everyone may use it, so a title is made in anyone's chat; nobody
    // sees it in a list (specs/052 FR-001, FR-002).
    write_model_entry(
        http,
        base,
        &token,
        (PLAIN_MODEL, PLAIN_MODEL),
        &Readers::Everyone,
        plain_entry_meta(),
    )?;
    for a in agents.agents.iter().filter(|a| a.runtime.is_some()) {
        let owner = users.get(&a.owner);
        let readers = match owner.and_then(|u| u.webui_id.clone()) {
            Some(id) => Readers::Account(id),
            None => Readers::Nobody,
        };
        set_model_entry(http, base, &token, &a.id, &a.name, &readers)?;
        match owner {
            Some(u) if u.webui_id.is_some() => {}
            Some(u) => lines.push(match &u.email {
                None => format!(
                    "{}: nobody can chat with it until {} is linked (`sesh user link {} --email …`)",
                    crate::agent::reference(a),
                    u.name,
                    u.name
                ),
                Some(e) => format!(
                    "{}: nobody can chat with it until {e} has an Open WebUI account (create it, then `sesh up`)",
                    crate::agent::reference(a)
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
    // What each entry is written with (specs/018, specs/052): a change
    // re-syncs.
    s.push_str(&entry_meta().to_string());
    s.push_str(&plain_entry_meta().to_string());
    for a in agents.agents.iter().filter(|a| a.runtime.is_some()) {
        s.push_str(&format!("\n{}={}={}", a.id, a.owner, a.name));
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

/// The admin's session for one command: the first read signs in, the
/// rest reuse it. Open WebUI counts every sign-in against the account's
/// limit, so a doctor run that signed in once a check used two of the 15
/// and a few runs in a row waited a minute each.
#[derive(Default)]
pub struct AdminSession(std::cell::OnceCell<std::result::Result<String, String>>);

impl AdminSession {
    pub fn token(
        &self,
        http: &dyn Http,
        base: &str,
        email: &str,
        password: &str,
    ) -> Result<String> {
        self.0
            .get_or_init(|| sign_in(http, base, email, password).map_err(|e| e.to_string()))
            .clone()
            .map_err(anyhow::Error::msg)
    }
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

/// Every Open WebUI v0.14.3 setting sesh pins off (specs/018 research.md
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
        "ENABLE_CALENDAR_SUBSCRIPTIONS",
        "False",
        Source::Feature("enable_calendar_subscriptions"),
        "VII",
        "a calendar subscription has Open WebUI fetch any address, again and again",
    ),
    pin(
        "ENABLE_CALENDAR_PUBLISHING",
        "False",
        Source::Feature("enable_calendar_publishing"),
        "VII",
        "a published calendar is readable by anyone with its link",
    ),
    pin(
        "ENABLE_CALENDAR_CALDAV",
        "False",
        Source::Feature("enable_calendar_caldav"),
        "VII",
        "CalDAV syncs a person's calendar with an outside server, keeping its password",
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
        "ENABLE_ADMIN_EXPORT",
        "False",
        Source::Feature("enable_admin_export"),
        "IV",
        "the admin can export every person's chats (specs/066)",
    ),
    pin(
        "ENABLE_ADMIN_CHAT_ACCESS",
        "False",
        Source::Feature("enable_admin_chat_access"),
        "IV",
        "the admin can read every person's chats",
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
    pin(
        "ENABLE_TETHER",
        "False",
        Source::Feature("tether"),
        "II",
        "Tether brings a person's own device's models, tools and terminals into chats, a route around the gateway",
    ),
    pin(
        "USER_PERMISSIONS_FEATURES_TETHER",
        "False",
        Source::Permission("features.tether"),
        "II",
        "people could connect a device through Tether, a route around the gateway",
    ),
    pin(
        "ENABLE_RUNTIMES",
        "False",
        Source::Feature("enable_runtimes"),
        "II",
        "runtimes install and run model servers on Open WebUI's host or on a machine over SSH",
    ),
    pin(
        "ENABLE_ARTIFACTS",
        "False",
        Source::Feature("enable_artifacts"),
        "II",
        "a saved artifact calls Open WebUI's built-in tools as its person, outside the gateway",
    ),
    pin(
        "USER_PERMISSIONS_ARTIFACTS_ALLOW_SHARING",
        "False",
        Source::Permission("sharing.artifacts"),
        "IV",
        "a shared artifact, and the data it saves, reaches another person",
    ),
    pin(
        "USER_PERMISSIONS_ARTIFACTS_ALLOW_PUBLIC_SHARING",
        "False",
        Source::Permission("sharing.public_artifacts"),
        "IV",
        "a published artifact is readable by anyone with its link",
    ),
    pin(
        "USER_PERMISSIONS_CANVAS_ALLOW_SHARING",
        "False",
        Source::Permission("sharing.canvas"),
        "IV",
        "a shared canvas reaches another person",
    ),
    pin(
        "USER_PERMISSIONS_CANVAS_ALLOW_PUBLIC_SHARING",
        "False",
        Source::Permission("sharing.public_canvas"),
        "IV",
        "a published canvas is readable by anyone with its link",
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

/// Open WebUI v0.14.3's built-in tool categories (`utils/tools.py`).
pub const BUILTIN_TOOL_CATEGORIES: [&str; 25] = [
    "artifacts",
    "automations",
    "calendar",
    "canvas",
    "channels",
    "chats",
    "code_interpreter",
    "files",
    "image_generation",
    "knowledge",
    "memory",
    "models",
    "notes",
    "notifications",
    "skills",
    "subagents",
    "tasks",
    "time",
    "todos",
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

/// The plain model's `meta` (specs/052 FR-001): an entry's, and hidden,
/// which takes it out of Open WebUI's model list and its choice of a
/// default model, for every account the admin's included. It stays
/// usable by id, as Open WebUI's task model.
pub fn plain_entry_meta() -> Value {
    let mut m = entry_meta();
    m["hidden"] = json!(true);
    m
}

/// Whether a model entry's meta hides it from Open WebUI's lists.
pub fn is_hidden(meta: &Value) -> bool {
    meta.get("hidden") == Some(&json!(true))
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
/// off. `model` is the entry's id: an agent's id, never its name
/// (specs/024 FR-003).
pub fn set_model_entry(
    http: &dyn Http,
    base: &str,
    token: &str,
    model: &str,
    name: &str,
    readers: &Readers,
) -> Result<()> {
    write_model_entry(http, base, token, (model, name), readers, entry_meta())
}

/// Shows `entry` (its id and name) to `readers`, written with `meta`.
fn write_model_entry(
    http: &dyn Http,
    base: &str,
    token: &str,
    (model, name): (&str, &str),
    readers: &Readers,
    meta: Value,
) -> Result<()> {
    // Creates the entry when Open WebUI has none yet.
    set_model_grants(http, base, token, model, name, readers)?;
    let r = http.post(
        &format!("{base}/api/v1/models/model/update"),
        Some(token),
        &json!({"id": model, "name": name, "meta": meta, "params": {},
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
    /// What its page loads for its look (specs/035 FR-016).
    pub theme: Theme,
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
    let theme = theme(http, base, &page);
    Ok(Features {
        config,
        permissions,
        connections: Value::Object(connections),
        tools,
        models: entries,
        policy: page.header("content-security-policy").map(String::from),
        admin: get(ADMIN_CONFIG_PATH).ok(),
        theme,
    })
}

/// Open WebUI's content-security policy (specs/018 R5, specs/031): a
/// reply can load images and media only from Open WebUI itself, and a
/// frame only from the gateway's pages, at the origin of
/// `approvals_base_url`: not from Open WebUI's own address, where a
/// stored HTML file would be a page of someone else's in the chat
/// (`blob:` is Open WebUI's own preview of a file, scripts off). A
/// script reaches only Open WebUI, and a form is sent only there, so
/// nothing shown in the chat can send anything out. A stylesheet and a
/// font come only from Open WebUI too, so a reply's `<style>` can't
/// `@import` or load a font from another site, a `<base>` can't point
/// its links elsewhere, and no other site can frame the chat
/// (specs/064). Open WebUI's own scripts are still untouched: no
/// `default-src` or `script-src` (specs/018 R5).
pub fn content_security_policy(approvals_base_url: &str) -> String {
    let url = approvals_base_url.trim();
    let (scheme, rest) = url.split_once("://").unwrap_or(("http", url));
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    format!(
        "img-src 'self' data: blob:; media-src 'self' data: blob:; frame-src {scheme}://{host} blob:; connect-src 'self' data: blob:; form-action 'self'; object-src 'none'; style-src 'self' 'unsafe-inline'; font-src 'self' data:; base-uri 'self'; frame-ancestors 'self'"
    )
}

/// The policy Open WebUI puts inside every page it previews from a
/// reply or a file (its `IFRAME_CSP`; specs/031 FR-002): the page may
/// run its own inline script and style, and load, send or open nothing.
/// `deploy/compose.yaml` holds the same text.
pub const IFRAME_POLICY: &str = "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; connect-src 'none'; frame-src 'none'; form-action 'none'; base-uri 'none'; img-src data: blob:; media-src data: blob:; font-src data:";

/// Open WebUI's theme variables that sesh's cards rely on (specs/035
/// FR-010, FR-016, research R6), from v0.13.5's `tailwind.css`: its
/// colour scale (`--color-base-*` reads `--app-base-*`), the two colours
/// a two-colour theme mixes it from, and the font. The cards declare the
/// same names with Open WebUI's defaults, so an operator's values in
/// `custom.css` reach both. `webui/switches.txt` notes them; `sesh
/// doctor`'s `webui-features` fails if Open WebUI no longer uses one.
pub const THEME_VARS: &[&str] = &[
    "--app-base-0",
    "--app-base-50",
    "--app-base-100",
    "--app-base-200",
    "--app-base-300",
    "--app-base-400",
    "--app-base-500",
    "--app-base-600",
    "--app-base-700",
    "--app-base-800",
    "--app-base-850",
    "--app-base-900",
    "--app-base-950",
    "--app-base-1000",
    "--app-bg",
    "--app-fg",
    "--app-font-family",
];

/// Where Open WebUI serves its custom stylesheet, the operator's file
/// sesh mounts (specs/035 FR-011).
pub const CUSTOM_CSS: &str = "/static/custom.css";

/// The rule in `custom.css` that gives every frame Open WebUI's light or
/// dark setting (specs/035 research R7): a card's `prefers-color-scheme`
/// follows its frame's `color-scheme`.
pub const COLOUR_SCHEME_RULE: &str =
    "html.dark iframe{color-scheme:dark} html.light iframe{color-scheme:light}";

/// What Open WebUI's page loads for its look: the text of its own
/// stylesheets (never `custom.css`), and `custom.css`. `None` for what
/// couldn't be read.
#[derive(Debug, Clone, Default)]
pub struct Theme {
    pub sheets: Option<String>,
    pub custom_css: Option<String>,
}

/// At most this many of Open WebUI's scripts, and as many of its
/// stylesheets, are read: two budgets, so reading scripts never leaves
/// none for the stylesheets (v0.13.5's page preloads 78 scripts).
const THEME_FETCHES: usize = 40;

/// Reads [`Theme`] from Open WebUI's `page` (its `/`): the stylesheets it
/// links, and those its preloaded scripts name (its build loads its own
/// stylesheet from a script). Only Open WebUI's own addresses are read.
pub fn theme(http: &dyn Http, base: &str, page: &crate::host::http::Reply) -> Theme {
    let text = |url: &str| -> Option<String> {
        let r = http.get(url, None).ok()?;
        (r.status == 200).then(|| match r.body {
            Value::String(s) => s,
            other => other.to_string(),
        })
    };
    let custom_url = format!("{base}{CUSTOM_CSS}");
    let mut sheets = vec![];
    let mut scripts = vec![];
    if let Some(html) = page.body.as_str().filter(|_| page.status == 200) {
        for tag in html.split("<link").skip(1) {
            let tag = tag.split('>').next().unwrap_or_default();
            let (Some(rel), Some(href)) = (attr(tag, "rel"), attr(tag, "href")) else {
                continue;
            };
            let Some(url) = same_origin(base, &format!("{base}/"), href) else {
                continue;
            };
            let rels: Vec<String> = rel.split_whitespace().map(str::to_lowercase).collect();
            if rels.iter().any(|r| r == "stylesheet") {
                sheets.push(url);
            } else if rels.iter().any(|r| r == "modulepreload") {
                scripts.push(url);
            }
        }
    }
    for script in scripts.iter().take(THEME_FETCHES) {
        let Some(js) = text(script) else { continue };
        for quoted in js.split(['"', '\'', '`']).skip(1).step_by(2) {
            if quoted.ends_with(".css")
                && !quoted.contains(char::is_whitespace)
                && let Some(url) = same_origin(base, script, quoted)
                && !sheets.contains(&url)
            {
                sheets.push(url);
            }
        }
    }
    let mut own: Vec<String> = vec![];
    let mut custom_css = None;
    let mut sheet_fetches = 0;
    for url in sheets {
        if url == custom_url {
            custom_css = text(&url);
            continue;
        }
        let found_all = || {
            let all = own.concat();
            THEME_VARS.iter().all(|v| mentions(&all, v))
        };
        if sheet_fetches >= THEME_FETCHES || found_all() {
            continue;
        }
        sheet_fetches += 1;
        if let Some(css) = text(&url) {
            own.push(css);
        }
    }
    Theme {
        sheets: (!own.is_empty()).then(|| own.concat()),
        custom_css,
    }
}

/// An attribute's value in a tag's text, quoted or not.
fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let lower = tag.to_ascii_lowercase();
    let mut from = 0;
    while let Some(i) = lower[from..].find(name) {
        let at = from + i;
        from = at + name.len();
        if lower[..at]
            .chars()
            .next_back()
            .is_some_and(|c| !c.is_whitespace())
        {
            continue;
        }
        let Some(rest) = tag[from..].trim_start().strip_prefix('=') else {
            continue;
        };
        let rest = rest.trim_start();
        return Some(match rest.chars().next() {
            Some(q @ ('"' | '\'')) => rest[1..].split(q).next().unwrap_or_default(),
            _ => rest
                .split(|c: char| c.is_whitespace() || c == '/')
                .next()
                .unwrap_or_default(),
        });
    }
    None
}

/// `href` as an address on `base` (Open WebUI's own), resolved against
/// `from`; `None` for any other site.
fn same_origin(base: &str, from: &str, href: &str) -> Option<String> {
    let href = href.split(['?', '#']).next().unwrap_or_default();
    if href.is_empty() || href.starts_with("//") {
        return None;
    }
    if href.contains("://") {
        return href
            .strip_prefix(base)
            .filter(|p| p.starts_with('/'))
            .map(|_| href.to_string());
    }
    if href.starts_with('/') {
        return Some(format!("{base}{href}"));
    }
    // `./` and `../` are from the referring file; a bare name in a
    // build's list is from the site's root.
    let mut parts: Vec<&str> = vec![];
    if href.starts_with("./") || href.starts_with("../") {
        let dir = from.strip_prefix(base)?;
        let dir = &dir[..dir.rfind('/').map_or(0, |i| i + 1)];
        parts = dir.split('/').filter(|p| !p.is_empty()).collect();
    }
    for p in href.split('/') {
        match p {
            "." | "" => {}
            ".." => {
                parts.pop();
            }
            p => parts.push(p),
        }
    }
    Some(format!("{base}/{}", parts.join("/")))
}

/// Whether `css` uses the variable `name` itself, not a longer one.
pub fn mentions(css: &str, name: &str) -> bool {
    css.match_indices(name).any(|(i, _)| {
        !css[i + name.len()..]
            .chars()
            .next()
            .is_some_and(|c| c.is_alphanumeric() || c == '-' || c == '_')
    })
}

/// Whether `css` carries [`COLOUR_SCHEME_RULE`] outside comments,
/// however it is spaced.
pub fn holds_colour_scheme_rule(css: &str) -> bool {
    let mut plain = String::new();
    let mut rest = css;
    while let Some(i) = rest.find("/*") {
        plain.push_str(&rest[..i]);
        rest = rest[i + 2..].split_once("*/").map_or("", |(_, r)| r);
    }
    plain.push_str(rest);
    let squeeze = |s: &str| -> String {
        s.chars()
            .filter(|c| !c.is_whitespace() && *c != ';')
            .collect()
    };
    let plain = squeeze(&plain);
    COLOUR_SCHEME_RULE
        .split_inclusive('}')
        .all(|rule| plain.contains(&squeeze(rule)))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::host::fake::FakeHttp;

    fn user(name: &str, email: Option<&str>) -> sesh_core::User {
        sesh_core::User {
            name: name.into(),
            topic: format!("t-{name}"),
            email: email.map(String::from),
            webui_id: None,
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
                let mut g = grants.borrow_mut();
                let last = g.last_mut().unwrap();
                assert_eq!(
                    (&b["id"], &b["access_grants"]),
                    (&last["id"], &last["access_grants"])
                );
                // What the entry is written with, beside its grants.
                last["meta"] = b["meta"].clone();
                return (200, json!({}));
            }
            (404, json!({}))
        })
    }

    #[test]
    fn a_changed_name_is_synced() {
        // specs/024 R2: the fingerprint covers what each entry is named.
        let users = UsersFile {
            users: vec![user("ana", Some("ana@example.org"))],
        };
        let mut agents = AgentsFile {
            agents: vec![sesh_core::Agent {
                id: "ana-bot".into(),
                name: "sesh".into(),
                token_sha256: "0".repeat(64),
                features: vec![],
                owner: "ana".into(),
                runtime: Some(crate::runtime::NAME.into()),
                scripts: false,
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
        agents.agents[0].name = "max".into();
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
            id: name.into(),
            name: "sesh".into(),
            token_sha256: "0".repeat(64),
            features: vec![],
            owner: owner.into(),
            runtime: rt.then(|| crate::runtime::NAME.into()),
            scripts: false,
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
        agents.agents[1].name = "max".into();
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
        // Each entry keeps its id and is named by its name: two
        // people's agents can both be called sesh (specs/024 FR-003).
        let names: Vec<&str> = g.iter().map(|b| b["name"].as_str().unwrap()).collect();
        assert_eq!(names, vec!["agent-main", "sesh", "max", "sesh"]);
        assert_eq!(g[0]["access_grants"][0]["principal_id"], "*");
        assert_eq!(g[1]["access_grants"][0]["principal_id"], "id-ana");
        assert_eq!(g[2]["access_grants"], json!([]), "ben has no account");
        assert_eq!(g[3]["access_grants"], json!([]), "cy isn't linked");
        // specs/052 FR-001: the plain model is kept for Open WebUI's own
        // tasks and hidden from every list; each agent is shown.
        assert_eq!(g[0]["meta"]["hidden"], json!(true), "{}", g[0]);
        for e in &g[1..] {
            assert_ne!(e["meta"]["hidden"], json!(true), "{e}");
        }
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
                role: "user".into(),
            },
            Account {
                id: "b".into(),
                email: "x@y.org".into(),
                role: "user".into(),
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
    fn one_command_signs_in_once() {
        let tries = std::rc::Rc::new(std::cell::Cell::new(0));
        let t = tries.clone();
        let http = FakeHttp::new(move |_, _, _| {
            t.set(t.get() + 1);
            (200, json!({"token": "t"}))
        });
        let session = AdminSession::default();
        for _ in 0..3 {
            assert_eq!(session.token(&http, "http://x", "a@b", "pw").unwrap(), "t");
        }
        assert_eq!(tries.get(), 1, "one sign-in for the command");
        let refused = FakeHttp::new(|_, _, _| (401, json!({})));
        let session = AdminSession::default();
        for _ in 0..2 {
            let e = session
                .token(&refused, "http://x", "a@b", "pw")
                .unwrap_err();
            assert!(e.to_string().contains("(401)"), "{e}");
        }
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
            "img-src 'self' data: blob:; media-src 'self' data: blob:; frame-src http://sesh.tail1234.ts.net:7002 blob:; connect-src 'self' data: blob:; form-action 'self'; object-src 'none'; style-src 'self' 'unsafe-inline'; font-src 'self' data:; base-uri 'self'; frame-ancestors 'self'"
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
            !p.contains("default-src") && !p.contains("script-src"),
            "Open WebUI's own scripts are untouched"
        );
        // specs/064: no stylesheet, font, base or framing from another
        // site.
        for part in [
            "style-src 'self' 'unsafe-inline'",
            "font-src 'self' data:",
            "base-uri 'self'",
            "frame-ancestors 'self'",
        ] {
            assert!(p.split("; ").any(|d| d == part), "{part}");
        }
    }

    #[test]
    fn the_plain_entry_is_hidden_and_an_agents_is_not() {
        // specs/052 FR-001, FR-003.
        assert!(builtin_tools_off(&plain_entry_meta()));
        assert!(is_hidden(&plain_entry_meta()));
        assert!(!is_hidden(&entry_meta()));
        assert!(!is_hidden(&json!({})), "Open WebUI's default is shown");
        assert!(!is_hidden(&json!({"hidden": "yes"})), "only a true");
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

    /// Open WebUI's page as v0.13.5 builds it: `custom.css` linked, and
    /// its own stylesheet named only in a script it preloads.
    pub(crate) const PAGE: &str = r#"<!doctype html><html><head>
<link rel="stylesheet" href="/static/custom.css" crossorigin="use-credentials" />
<link rel="modulepreload" href="/_app/immutable/entry/start.js">
<link rel="modulepreload" href="https://elsewhere.example/x.js">
<link rel=stylesheet href="https://elsewhere.example/evil.css">
</head></html>"#;

    /// A stylesheet that names every variable, as Open WebUI's does.
    pub(crate) fn theme_sheet() -> String {
        THEME_VARS
            .iter()
            .map(|v| format!("a{{color:var({v},#fff)}}"))
            .collect()
    }

    /// An Open WebUI serving [`PAGE`], its stylesheet and `custom.css`.
    pub(crate) fn themed(path: &str) -> Option<Value> {
        Some(Value::String(match path {
            "/" => PAGE.into(),
            "/_app/immutable/entry/start.js" => {
                r#"const __vite__mapDeps=(i,m=__vite__mapDeps,d=(m.f||(m.f=["../nodes/0.js","../assets/0.Bx1.css"])))=>i.map(i=>d[i]);"#.into()
            }
            "/_app/immutable/assets/0.Bx1.css" => theme_sheet(),
            CUSTOM_CSS => format!("/* the operator's */\n{COLOUR_SCHEME_RULE}\n"),
            _ => return None,
        }))
    }

    #[test]
    fn the_theme_is_read_from_open_webuis_own_stylesheets() {
        // specs/035 FR-016, research R10.
        let http = FakeHttp::new(
            |_, url, _| match themed(url.strip_prefix("http://w").unwrap()) {
                Some(v) => (200, v),
                None => (404, json!({})),
            },
        );
        let page = http.get("http://w/", None).unwrap();
        let t = theme(&http, "http://w", &page);
        assert_eq!(t.sheets.as_deref(), Some(theme_sheet().as_str()));
        assert!(t.custom_css.unwrap().contains(COLOUR_SCHEME_RULE));
        let calls = http.calls.borrow().join("\n");
        assert!(
            !calls.contains("elsewhere"),
            "only Open WebUI's own: {calls}"
        );
        // `custom.css` is the operator's: its text never counts as Open
        // WebUI's own (a comment naming the variables would pass).
        assert!(!t.sheets.unwrap().contains("operator"));
    }

    #[test]
    fn a_page_with_more_preloads_than_the_limit_still_finds_the_stylesheet() {
        // Open WebUI v0.13.5's page preloads 78 scripts; its stylesheet is
        // named by the seventh (`entry/app`). Reading scripts must not use
        // up what is left for reading the stylesheets.
        let mut page = String::from("<html><head>");
        for i in 0..78 {
            page.push_str(&format!(
                "<link href=\"/_app/immutable/chunks/c{i}.js\" rel=\"modulepreload\">"
            ));
        }
        page.push_str("</head></html>");
        let http = FakeHttp::new(
            move |_, url, _| match url.strip_prefix("http://w").unwrap() {
                "/" => (200, json!(page.clone())),
                "/_app/immutable/chunks/c6.js" => (
                    200,
                    json!(r#"m=["../assets/0.Bx1.css","../assets/Chat.x.css"]"#),
                ),
                "/_app/immutable/assets/0.Bx1.css" => (200, json!(theme_sheet())),
                _ => (200, json!("")),
            },
        );
        let page = http.get("http://w/", None).unwrap();
        let t = theme(&http, "http://w", &page);
        assert!(
            t.sheets
                .is_some_and(|s| THEME_VARS.iter().all(|v| mentions(&s, v)))
        );
        let calls = http.calls.borrow().len();
        assert!(calls <= 1 + 2 * THEME_FETCHES, "bounded: {calls}");
    }

    #[test]
    fn a_page_without_stylesheets_reads_as_none() {
        let http = FakeHttp::new(|_, url, _| match url {
            "http://w/" => (200, json!("<html></html>")),
            _ => (404, json!({})),
        });
        let page = http.get("http://w/", None).unwrap();
        let t = theme(&http, "http://w", &page);
        assert_eq!((t.sheets, t.custom_css), (None, None));
    }

    #[test]
    fn a_variable_is_found_only_by_its_whole_name() {
        assert!(mentions("var(--app-base-50,x)", "--app-base-50"));
        assert!(!mentions("var(--app-base-500,x)", "--app-base-50"));
        assert!(!mentions("--app-base-0x", "--app-base-0"));
        assert!(mentions("--app-bg:red;", "--app-bg"));
    }

    #[test]
    fn the_colour_scheme_rule_is_found_however_it_is_spaced_but_not_in_a_comment() {
        assert!(holds_colour_scheme_rule(COLOUR_SCHEME_RULE));
        assert!(holds_colour_scheme_rule(
            "html.dark iframe {\n  color-scheme: dark;\n}\nhtml.light iframe { color-scheme: light }"
        ));
        assert!(!holds_colour_scheme_rule(""));
        assert!(!holds_colour_scheme_rule(
            "html.dark iframe{color-scheme:dark}"
        ));
        assert!(!holds_colour_scheme_rule(&format!(
            "/* {COLOUR_SCHEME_RULE} */"
        )));
    }

    #[test]
    fn the_switch_list_is_read_from_the_pinned_open_webui() {
        // specs/102 FR-006: a bump of Open WebUI fails here until a person
        // has read its switches again, so it never merges by itself.
        let list = include_str!("webui/switches.txt");
        let read = list
            .split_whitespace()
            .find(|w| w.starts_with('v') && w[1..].starts_with(|c: char| c.is_ascii_digit()))
            .map(|w| w.trim_end_matches(|c: char| !c.is_ascii_digit()))
            .expect("webui/switches.txt names the version it was read from");
        let pinned = crate::up::compose::COMPOSE_YAML
            .lines()
            .find_map(|l| {
                l.trim()
                    .strip_prefix("image: ghcr.io/open-webui/open-webui:")
            })
            .and_then(|tag| tag.split('@').next())
            .expect("deploy/compose.yaml pins Open WebUI");
        assert_eq!(
            read, pinned,
            "Open WebUI's pin moved: read its env.py, config.py and main.py again, \
             update webui/switches.txt and its PINS, then its first line's version"
        );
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
                "theme" => assert!(
                    THEME_VARS.contains(&env),
                    "{env} is listed as a theme variable"
                ),
                other => panic!("{env}: unknown status {other:?}"),
            }
            seen.push(env);
        }
        // specs/035 FR-016: the theme variables cards rely on.
        for v in THEME_VARS {
            assert!(seen.contains(v), "{v} isn't in webui/switches.txt");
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

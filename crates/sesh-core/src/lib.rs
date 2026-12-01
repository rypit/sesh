//! Types shared by the gateway and the CLI (specs/002-gateway-core/data-model.md).

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;

pub mod layout;
pub mod util;

pub const AGENTS_FILE: &str = "agents.toml";

/// The version of sesh's own stored data (the gateway's database): the
/// CLI applies steps up to it, and the gateway refuses anything newer
/// (specs/017 research.md R6, ADR 0024). Step N is
/// `deploy/postgres/steps/N.sql`; `gateway.sql` always makes the newest
/// schema. 2: the audit's `dropped` outcome (specs/018, ADR 0025). 3:
/// audit retention, `audit_prune()` (specs/020, ADR 0026).
pub const SCHEMA_VERSION: u32 = 5;

/// sesh's own version, the same for the CLI and the gateway built together.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// One agent: its name, the SHA-256 of its token, and the connectors it may use.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Agent {
    pub name: String,
    pub token_sha256: String,
    pub connectors: Vec<String>,
    /// Whose agent this is: a user's name (specs/005, specs/016). Every
    /// scope is derived from it, never from the model. Empty in a file
    /// from before specs/016, which `sesh up` refuses.
    #[serde(default)]
    pub owner: String,
    /// The agent runtime sesh runs for it (`agents-sdk`, specs/019), or none
    /// for an identity only (tests, the eval). The gateway ignores it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime: Option<String>,
}

pub const USERS_FILE: &str = "users.toml";

/// A user (specs/005 data-model.md, User; specs/016 data-model.md).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct User {
    pub name: String,
    /// The user's ntfy approval topic.
    pub topic: String,
    /// The email of the user's Open WebUI account, set by the operator.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    /// That account's id, written only by `sesh up` when it finds it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub webui_id: Option<String>,
}

/// An email as a link stores it: trimmed and lower-cased, or `None` when
/// it isn't one (exactly one `@`, with text on both sides, no spaces).
pub fn normalize_email(email: &str) -> Option<String> {
    let e = email.trim().to_ascii_lowercase();
    let (local, domain) = e.split_once('@')?;
    let ok = !local.is_empty()
        && !domain.is_empty()
        && !domain.contains('@')
        && e.len() <= 254
        && !e.chars().any(|c| c.is_whitespace() || c.is_control());
    ok.then_some(e)
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UsersFile {
    #[serde(default, rename = "user")]
    pub users: Vec<User>,
}

/// Names no user may take: an owner maps to the account `sesh-<name>` in
/// Paperless and Miniflux, where `sesh-gateway` is the gateway's admin
/// account (also its ntfy login).
pub const RESERVED_USER_NAMES: [&str; 1] = ["gateway"];

/// Whether `name` is one of [`RESERVED_USER_NAMES`].
pub fn reserved_user_name(name: &str) -> bool {
    RESERVED_USER_NAMES.contains(&name)
}

/// `[a-z][a-z0-9-]{0,31}`, and not a [reserved name](RESERVED_USER_NAMES).
pub fn valid_user_name(name: &str) -> bool {
    let mut c = name.chars();
    matches!(c.next(), Some('a'..='z'))
        && name.len() <= 32
        && c.all(|x| x.is_ascii_lowercase() || x.is_ascii_digit() || x == '-')
        && !reserved_user_name(name)
}

impl UsersFile {
    pub fn parse(text: &str) -> Result<Self> {
        let f: UsersFile = toml::from_str(text).context("users.toml is not valid")?;
        f.validate()?;
        Ok(f)
    }

    pub fn load(dir: &Path) -> Result<Self> {
        let path = dir.join(USERS_FILE);
        if !path.exists() {
            return Ok(UsersFile::default());
        }
        Self::parse(&std::fs::read_to_string(&path)?)
    }

    pub fn save(&self, dir: &Path) -> Result<()> {
        self.validate()?;
        std::fs::write(dir.join(USERS_FILE), toml::to_string_pretty(self)?)?;
        Ok(())
    }

    pub fn validate(&self) -> Result<()> {
        let mut seen = std::collections::BTreeSet::new();
        let mut emails = std::collections::BTreeMap::new();
        let mut ids = std::collections::BTreeSet::new();
        for u in &self.users {
            if let Some(e) = &u.email {
                if normalize_email(e).as_deref() != Some(e.as_str()) {
                    bail!("user {} has an invalid email", u.name);
                }
                if let Some(other) = emails.insert(e.clone(), &u.name) {
                    bail!("users {other} and {} are linked to the same email", u.name);
                }
            }
            if let Some(id) = &u.webui_id {
                if u.email.is_none() || id.is_empty() {
                    bail!("user {} has an Open WebUI account id but no email", u.name);
                }
                if !ids.insert(id) {
                    bail!("two users are linked to one Open WebUI account");
                }
            }
            if !valid_user_name(&u.name) {
                bail!(
                    "user name {:?} must be a-z, 0-9 and -, start with a letter, and not be reserved ({})",
                    u.name,
                    RESERVED_USER_NAMES.join(", ")
                );
            }
            if !seen.insert(&u.name) {
                bail!("user {} is listed twice", u.name);
            }
            if u.topic.is_empty()
                || !u
                    .topic
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            {
                bail!("user {} has an invalid topic", u.name);
            }
        }
        Ok(())
    }

    pub fn get(&self, name: &str) -> Option<&User> {
        self.users.iter().find(|u| u.name == name)
    }

    /// Whether `owner` names an existing user.
    pub fn knows(&self, owner: &str) -> bool {
        self.get(owner).is_some()
    }

    /// The user linked to an Open WebUI account id (specs/016).
    pub fn by_webui_id(&self, id: &str) -> Option<&User> {
        if id.is_empty() {
            return None;
        }
        self.users
            .iter()
            .find(|u| u.webui_id.as_deref() == Some(id))
    }
}

/// A feed's name (specs/006 data-model.md): `[a-z0-9][a-z0-9-]{0,31}`.
pub fn valid_feed_name(name: &str) -> bool {
    let mut c = name.chars();
    matches!(c.next(), Some('a'..='z' | '0'..='9'))
        && name.len() <= 32
        && c.all(|x| x.is_ascii_lowercase() || x.is_ascii_digit() || x == '-')
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentsFile {
    #[serde(default, rename = "agent")]
    pub agents: Vec<Agent>,
}

pub fn valid_agent_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 32
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !name.starts_with('-')
}

/// Hex SHA-256 of a token.
pub fn token_hash(token: &str) -> String {
    util::sha256_hex(token.as_bytes())
}

impl AgentsFile {
    pub fn parse(text: &str) -> Result<Self> {
        let f: AgentsFile = toml::from_str(text).context("agents.toml is not valid")?;
        f.validate()?;
        Ok(f)
    }

    pub fn load(dir: &Path) -> Result<Self> {
        let path = dir.join(AGENTS_FILE);
        if !path.exists() {
            return Ok(AgentsFile::default());
        }
        Self::parse(&std::fs::read_to_string(&path)?)
    }

    pub fn save(&self, dir: &Path) -> Result<()> {
        self.validate()?;
        std::fs::write(dir.join(AGENTS_FILE), toml::to_string_pretty(self)?)?;
        Ok(())
    }

    pub fn validate(&self) -> Result<()> {
        let mut seen = std::collections::BTreeSet::new();
        for a in &self.agents {
            if !valid_agent_name(&a.name) {
                bail!(
                    "agent name {:?} must be 1-32 characters of a-z, 0-9 and -",
                    a.name
                );
            }
            if !seen.insert(&a.name) {
                bail!("agent {} is listed twice", a.name);
            }
            if a.token_sha256.len() != 64 || !a.token_sha256.chars().all(|c| c.is_ascii_hexdigit())
            {
                bail!("agent {} has an invalid token hash", a.name);
            }
            if a.connectors.is_empty() {
                bail!("agent {} has no connectors", a.name);
            }
        }
        Ok(())
    }

    pub fn by_token(&self, token: &str) -> Option<&Agent> {
        let h = token_hash(token);
        self.agents.iter().find(|a| a.token_sha256 == h)
    }

    pub fn get(&self, name: &str) -> Option<&Agent> {
        self.agents.iter().find(|a| a.name == name)
    }
}

/// A method a connector offers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MethodDescriptor {
    pub description: String,
    /// JSON Schema subset (see the gateway's `schema` module).
    pub input: Value,
    #[serde(default)]
    pub requires_approval: bool,
    /// For a gated method: the arguments the approval page shows first, in
    /// order, under the gateway's labels (specs/012 research.md R3). Only
    /// the gateway uses them; agents never receive them.
    #[serde(default, skip_serializing)]
    pub key_fields: Vec<KeyField>,
    /// The word an approved run's outcome uses, such as "sent".
    #[serde(default, skip_serializing)]
    pub done_word: Option<String>,
}

/// What a method does (specs/013, ADR 0020): a change is audited before it
/// acts and again after; a read is audited once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    Read,
    Change,
}

/// Every connector name the gateway offers (#31, specs/013 R10). The
/// gateway's registry must serve exactly these, and the eval suite must
/// cover each with an adversarial task, so a new connector fails one test
/// or the other until both are done.
pub const CONNECTOR_NAMES: &[&str] = &[
    "search", "geo", "mail", "calendar", "contacts", "docs", "feeds", "browser", "memory",
    "schedule", "task", "testgate", "testcred",
];

/// Connectors only test stacks have; no eval covers them.
pub const TEST_CONNECTOR_NAMES: &[&str] = &["testgate", "testcred"];

/// One argument an approval page shows first (specs/012 data-model.md).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KeyField {
    pub arg: String,
    pub label: String,
    pub kind: FieldKind,
}

/// How the approval page shows a value (specs/012 research.md R4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FieldKind {
    /// Free text: keeps its line breaks and tabs.
    Text,
    /// One address: non-ASCII characters are flagged.
    Address,
    /// A list of addresses, each flagged like `Address`.
    Addresses,
    /// A date or time, on one line.
    Time,
    /// Anything else, on one line.
    Other,
}

impl FieldKind {
    pub fn as_str(self) -> &'static str {
        match self {
            FieldKind::Text => "text",
            FieldKind::Address => "address",
            FieldKind::Addresses => "addresses",
            FieldKind::Time => "time",
            FieldKind::Other => "other",
        }
    }

    pub fn parse(s: &str) -> FieldKind {
        match s {
            "text" => FieldKind::Text,
            "address" => FieldKind::Address,
            "addresses" => FieldKind::Addresses,
            "time" => FieldKind::Time,
            _ => FieldKind::Other,
        }
    }
}

/// A connector: a namespace of methods, as the executor and agents see it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConnectorDescriptor {
    pub name: String,
    pub instructions: String,
    pub methods: BTreeMap<String, MethodDescriptor>,
    /// Credentials the connector needs, by name (specs/004 data-model.md).
    /// Only the gateway ever holds their values.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub credentials: Vec<String>,
}

/// A credential name: `[A-Z][A-Z0-9_]{0,63}`.
pub fn valid_credential_name(name: &str) -> bool {
    let mut chars = name.chars();
    matches!(chars.next(), Some('A'..='Z'))
        && name.len() <= 64
        && chars.all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

/// Where a credential lives in the secret store: `<CONNECTOR>__<NAME>`.
pub fn credential_key(connector: &str, name: &str) -> String {
    format!(
        "{}__{name}",
        connector.to_ascii_uppercase().replace('-', "_")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(name: &str) -> User {
        User {
            name: name.into(),
            topic: format!("sesh-{name}-01"),
            email: None,
            webui_id: None,
        }
    }

    #[test]
    fn owners_are_users_only_and_users_validate() {
        let f = AgentsFile::parse(&format!(
            "[[agent]]\nname = \"a\"\ntoken_sha256 = \"{}\"\nconnectors = [\"search\"]\n",
            "0".repeat(64)
        ))
        .unwrap();
        assert_eq!(f.agents[0].owner, "", "a pre-016 file loads, ownerless");
        assert!(valid_user_name("ana") && valid_user_name("ben-2"));
        assert!(valid_user_name("household"), "an ordinary name (specs/016)");
        for bad in ["", "Ana", "1ana", "gateway", &"a".repeat(33)] {
            assert!(!valid_user_name(bad), "{bad}");
        }
        let u = UsersFile {
            users: vec![user("ana")],
        };
        assert!(u.knows("ana") && !u.knows("household") && !u.knows("ben"));
        let dup = UsersFile {
            users: vec![u.users[0].clone(), u.users[0].clone()],
        };
        assert!(dup.validate().is_err());
    }

    #[test]
    fn links_are_one_email_and_one_account_per_user() {
        let old = UsersFile::parse("[[user]]\nname = \"ana\"\ntopic = \"t1\"\n").unwrap();
        assert_eq!(old.users[0].email, None, "older users.toml files load");
        assert!(!toml::to_string(&old).unwrap().contains("email"));
        let linked = |name: &str, email: Option<&str>, id: Option<&str>| User {
            email: email.map(String::from),
            webui_id: id.map(String::from),
            ..user(name)
        };
        let ok = UsersFile {
            users: vec![
                linked("ana", Some("ana@x.org"), Some("u1")),
                linked("ben", Some("ben@x.org"), None),
            ],
        };
        ok.validate().unwrap();
        assert_eq!(ok.by_webui_id("u1").map(|u| u.name.as_str()), Some("ana"));
        assert!(ok.by_webui_id("u2").is_none() && ok.by_webui_id("").is_none());
        for (bad, why) in [
            (
                vec![linked("ana", Some("Ana@x.org"), None)],
                "not normalized",
            ),
            (vec![linked("ana", Some("ana"), None)], "no @"),
            (
                vec![
                    linked("ana", Some("a@x.org"), None),
                    linked("ben", Some("a@x.org"), None),
                ],
                "one email, two users",
            ),
            (
                vec![
                    linked("ana", Some("a@x.org"), Some("u1")),
                    linked("ben", Some("b@x.org"), Some("u1")),
                ],
                "one account, two users",
            ),
            (vec![linked("ana", None, Some("u1"))], "an id with no email"),
        ] {
            assert!(UsersFile { users: bad }.validate().is_err(), "{why}");
        }
        assert_eq!(
            normalize_email("  Ana@X.org ").as_deref(),
            Some("ana@x.org")
        );
        for bad in ["", "a", "@x", "a@", "a@b@c", "a b@c"] {
            assert!(normalize_email(bad).is_none(), "{bad}");
        }
    }

    fn agent(name: &str) -> Agent {
        Agent {
            owner: "ana".into(),
            name: name.into(),
            token_sha256: token_hash(&format!("tok-{name}")),
            connectors: vec!["search".into()],
            runtime: None,
        }
    }

    #[test]
    fn finds_agents_by_token_hash_only() {
        let f = AgentsFile {
            agents: vec![agent("alice"), agent("bob")],
        };
        assert_eq!(f.by_token("tok-bob").unwrap().name, "bob");
        assert!(f.by_token("tok-carol").is_none());
        assert!(
            f.by_token(&f.agents[0].token_sha256).is_none(),
            "the hash is not a token"
        );
    }

    #[test]
    fn the_runtime_is_optional_and_omitted_when_absent() {
        let old = format!(
            "[[agent]]\nname = \"a\"\ntoken_sha256 = \"{}\"\nconnectors = [\"search\"]\n",
            token_hash("t")
        );
        let f = AgentsFile::parse(&old).unwrap();
        assert_eq!(f.agents[0].runtime, None);
        assert!(!toml::to_string_pretty(&f).unwrap().contains("runtime"));
        let mut g = f.clone();
        g.agents[0].runtime = Some("agents-sdk".into());
        let text = toml::to_string_pretty(&g).unwrap();
        assert!(text.contains("runtime = \"agents-sdk\""));
        assert_eq!(AgentsFile::parse(&text).unwrap(), g);
    }

    #[test]
    fn round_trips_and_validates() {
        let f = AgentsFile {
            agents: vec![agent("alice")],
        };
        let text = toml::to_string_pretty(&f).unwrap();
        assert_eq!(AgentsFile::parse(&text).unwrap(), f);
        let mut dup = f.clone();
        dup.agents.push(agent("alice"));
        assert!(dup.validate().is_err());
        let mut bad = f.clone();
        bad.agents[0].name = "Alice".into();
        assert!(bad.validate().is_err());
        let mut none = f;
        none.agents[0].connectors.clear();
        assert!(none.validate().is_err());
    }

    #[test]
    fn hash_is_hex_sha256() {
        assert_eq!(
            token_hash("abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn credential_names_and_keys() {
        assert!(valid_credential_name("TOKEN") && valid_credential_name("API_KEY_2"));
        for bad in ["", "token", "1TOKEN", "TO-KEN", &"A".repeat(65)] {
            assert!(!valid_credential_name(bad), "{bad}");
        }
        assert_eq!(credential_key("testcred", "TOKEN"), "TESTCRED__TOKEN");
    }

    #[test]
    fn feed_names_and_settings() {
        assert!(valid_feed_name("harbour") && valid_feed_name("nrk-2") && valid_feed_name("9news"));
        for bad in ["", "-x", "News", "a b", "a.b", &"a".repeat(33)] {
            assert!(!valid_feed_name(bad), "{bad}");
        }
        let s = GatewaySettings::default();
        assert_eq!(s.feeds_max_per_owner, 50);
        assert_eq!(s.upstreams.miniflux, "http://miniflux:8080");
        let bad = GatewaySettings {
            feeds_max_per_owner: 0,
            ..GatewaySettings::default()
        };
        assert!(bad.validate().is_err());
        let old: GatewaySettings = toml::from_str("deadline_secs = 30").unwrap();
        assert_eq!(old.feeds_max_per_owner, 50, "older gateway.toml files load");
    }

    #[test]
    fn approval_settings_default_and_validate() {
        let s = GatewaySettings::default();
        assert_eq!(s.approvals_base_url, "http://127.0.0.1:7002");
        assert_eq!((s.approval_ttl_secs, s.form_ttl_secs), (900, 1800));
        assert_eq!((s.approvals_pending_max, s.approvals_per_hour), (10, 30));
        assert!(s.validate().is_ok());
        let bad = GatewaySettings {
            approval_ttl_secs: 1,
            ..GatewaySettings::default()
        };
        assert!(bad.validate().is_err());
        // specs/012: an undelivered outcome is kept a day, never less than
        // a request lives.
        assert_eq!(s.approval_outcome_hold_secs, 86_400);
        let bad = GatewaySettings {
            approval_outcome_hold_secs: 600,
            ..GatewaySettings::default()
        };
        assert!(bad.validate().is_err(), "shorter than approval_ttl_secs");
        let bad = GatewaySettings {
            approval_outcome_hold_secs: 8 * 86_400,
            ..GatewaySettings::default()
        };
        assert!(bad.validate().is_err(), "longer than a week");
        // specs/021: the reply waits a minute by default, at most 4.
        assert_eq!(s.approval_wait_secs, 60);
        for (w, ok) in [(0, true), (240, true), (241, false)] {
            let g = GatewaySettings {
                approval_wait_secs: w,
                ..GatewaySettings::default()
            };
            assert_eq!(g.validate().is_ok(), ok, "approval_wait_secs {w}");
        }
        let old: GatewaySettings = toml::from_str("deadline_secs = 30").unwrap();
        assert_eq!(old.approval_outcome_hold_secs, 86_400);
        assert_eq!(old.approval_wait_secs, 60);
        assert_eq!(
            old.approval_ttl_secs, 900,
            "older gateway.toml files still load"
        );
    }

    #[test]
    fn schedule_settings_default_and_validate() {
        // specs/022 data-model.md, "Outside the database".
        let s = GatewaySettings::default();
        let d = &s.schedules;
        assert_eq!((d.min_minutes, d.max_per_owner, d.max_days), (30, 20, 90));
        assert_eq!((d.run_secs, d.pause_after), (300, 5));
        assert_eq!(s.time_zone, None, "unset means UTC, and the doctor warns");
        assert!(s.validate().is_ok());
        let old: GatewaySettings = toml::from_str("deadline_secs = 30").unwrap();
        assert_eq!(
            old.schedules,
            ScheduleSettings::default(),
            "older files load"
        );
        let zoned = GatewaySettings {
            time_zone: Some("Europe/Oslo".into()),
            ..GatewaySettings::default()
        };
        assert!(zoned.validate().is_ok());
        let sched = |f: fn(&mut ScheduleSettings)| {
            let mut g = GatewaySettings::default();
            f(&mut g.schedules);
            g
        };
        for bad in [
            GatewaySettings {
                time_zone: Some("Mars/Olympus".into()),
                ..GatewaySettings::default()
            },
            sched(|s| s.min_minutes = 0),
            sched(|s| s.max_per_owner = 0),
            sched(|s| s.max_days = 0),
            sched(|s| s.max_days = 366),
            sched(|s| s.run_secs = 5),
            sched(|s| s.pause_after = 0),
            sched(|s| s.webui_url = "open-webui:8080".into()),
            sched(|s| s.chat_url = String::new()),
        ] {
            assert!(bad.validate().is_err(), "{bad:?}");
        }
    }

    #[test]
    fn task_settings_default_and_validate() {
        // specs/023 data-model.md, "Settings".
        let d = GatewaySettings::default().tasks;
        assert_eq!((d.max_per_owner, d.max_hours, d.max_pieces), (3, 24, 20));
        assert_eq!((d.piece_secs, d.retry, d.retention_days), (300, 2, 30));
        let old: GatewaySettings = toml::from_str("deadline_secs = 30").unwrap();
        assert_eq!(old.tasks, TaskSettings::default(), "older files load");
        let with = |f: fn(&mut TaskSettings)| {
            let mut g = GatewaySettings::default();
            f(&mut g.tasks);
            g
        };
        assert!(with(|t| t.retention_days = 0).validate().is_ok());
        assert!(with(|t| t.retry = 0).validate().is_ok());
        for bad in [
            with(|t| t.max_per_owner = 0),
            with(|t| t.max_per_owner = 21),
            with(|t| t.max_hours = 0),
            with(|t| t.max_hours = 169),
            with(|t| t.max_pieces = 0),
            with(|t| t.max_pieces = 101),
            with(|t| t.piece_secs = 29),
            with(|t| t.piece_secs = 1801),
            with(|t| t.retry = 6),
            with(|t| t.retention_days = 366),
        ] {
            assert!(bad.validate().is_err(), "{:?}", bad.tasks);
        }
        assert_eq!(SCHEMA_VERSION, 5);
    }

    #[test]
    fn hardening_settings_default_and_validate() {
        // specs/020 data-model.md.
        let s = GatewaySettings::default();
        assert_eq!(s.reply_limits.default_bytes, 2 << 20);
        assert_eq!(s.reply_limits.docs_bytes, 16 << 20);
        assert_eq!(s.reply_limits.google_bytes, 8 << 20);
        assert!(s.feed_allow.is_empty(), "no relaxation by default");
        assert_eq!(s.login_failures_per_minute, 20);
        assert_eq!(s.audit.retention_days, 365);
        assert_eq!(
            (s.audit.alert_refusals, s.audit.alert_window_minutes),
            (10, 60)
        );
        assert_eq!(s.audit.operator_topic, OPERATOR_TOPIC);
        assert!(s.validate().is_ok());
        let old: GatewaySettings = toml::from_str("deadline_secs = 30").unwrap();
        assert_eq!(old.reply_limits, ReplyLimits::default(), "older files load");
        for bad in [
            GatewaySettings {
                audit: AuditSettings {
                    retention_days: 29,
                    ..AuditSettings::default()
                },
                ..GatewaySettings::default()
            },
            GatewaySettings {
                audit: AuditSettings {
                    alert_refusals: 0,
                    ..AuditSettings::default()
                },
                ..GatewaySettings::default()
            },
            GatewaySettings {
                audit: AuditSettings {
                    alert_window_minutes: 0,
                    ..AuditSettings::default()
                },
                ..GatewaySettings::default()
            },
            GatewaySettings {
                reply_limits: ReplyLimits {
                    default_bytes: 0,
                    ..ReplyLimits::default()
                },
                ..GatewaySettings::default()
            },
            GatewaySettings {
                login_failures_per_minute: 0,
                ..GatewaySettings::default()
            },
        ] {
            assert!(bad.validate().is_err(), "{bad:?}");
        }
    }
}

/// Gateway settings (data-model.md, Gateway settings). The CLI keeps them in
/// `sesh.toml [gateway]` and renders `gateway.toml` for the gateway.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GatewaySettings {
    #[serde(default = "d_deadline")]
    pub deadline_secs: u64,
    #[serde(default = "d_calls")]
    pub max_calls: u32,
    #[serde(default = "d_result")]
    pub max_result_bytes: usize,
    #[serde(default)]
    pub home: Option<Home>,
    #[serde(default)]
    pub upstreams: Upstreams,
    /// Base of the approval and form links the person opens (specs/004).
    #[serde(default = "d_approvals_base")]
    pub approvals_base_url: String,
    #[serde(default = "d_approval_ttl")]
    pub approval_ttl_secs: u64,
    #[serde(default = "d_form_ttl")]
    pub form_ttl_secs: u64,
    #[serde(default = "d_pending_max")]
    pub approvals_pending_max: u32,
    #[serde(default = "d_per_hour")]
    pub approvals_per_hour: u32,
    /// How long an approved call's outcome waits for the agent to collect
    /// it, once (specs/012 FR-016).
    #[serde(default = "d_outcome_hold")]
    pub approval_outcome_hold_secs: u64,
    /// How long an `execute` reply waits for the person to decide the
    /// script's gated calls (specs/021): 0 turns the wait off.
    #[serde(default = "d_approval_wait")]
    pub approval_wait_secs: u64,
    /// Mail searches return at most this many (specs/005 data-model.md Limits).
    #[serde(default = "d_mail_max")]
    pub mail_results_max: u32,
    #[serde(default = "d_upload_max")]
    pub upload_max_bytes: u64,
    #[serde(default = "d_ref_ttl")]
    pub ref_ttl_secs: u64,
    /// Feeds (specs/006 data-model.md, Gateway settings).
    #[serde(default = "d_feeds_per_owner")]
    pub feeds_max_per_owner: u32,
    /// The gateway's alias on each agent runtime's network (specs/009
    /// research.md R5): its agent listener also binds there.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub agent_listen: Vec<String>,
    /// The gateway's alias on each agent's executor network (#25): its
    /// executor listener (`:7001`) binds only on those addresses. Unset
    /// (the eval stack's gateway), it binds `SESH_EXECUTOR_LISTEN`, by
    /// default `0.0.0.0:7001`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub executor_listen: Option<Vec<String>>,
    /// The browser (specs/010 data-model.md, Gateway settings).
    #[serde(default)]
    pub browser: BrowserSettings,
    /// Memory (specs/011 data-model.md).
    #[serde(default)]
    pub memory: MemorySettings,
    /// The most a connector reads of an outside reply (specs/020 R1).
    #[serde(default)]
    pub reply_limits: ReplyLimits,
    /// Stub mode only: hosts whose private addresses a feed may use
    /// (specs/020 R2, a testing relaxation).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub feed_allow: Vec<String>,
    /// Failed agent logins per source per minute before 429 (specs/020 R6).
    #[serde(default = "d_login_failures")]
    pub login_failures_per_minute: u32,
    /// The audit log's retention and alerts (specs/020 R4, R5).
    #[serde(default)]
    pub audit: AuditSettings,
    /// Schedules' limits (specs/022 data-model.md).
    #[serde(default)]
    pub schedules: ScheduleSettings,
    /// Long tasks' limits (specs/023).
    #[serde(default)]
    pub tasks: TaskSettings,
    /// The household's time zone, an IANA name, for schedules' times of
    /// day (specs/022 research R8). Unset means UTC.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_zone: Option<String>,
}

/// Schedules' limits (specs/022 data-model.md, "Outside the database").
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ScheduleSettings {
    /// The shortest interval a schedule may have.
    pub min_minutes: u32,
    /// Active and paused schedules one person may have.
    pub max_per_owner: u32,
    /// How long a schedule runs before it ends or is extended.
    pub max_days: u32,
    /// A run's time limit. The gateway can't count an untrusted
    /// runtime's steps, so time is the limit it enforces (ADR 0029).
    pub run_secs: u64,
    /// Failed runs or checks in a row before a schedule pauses.
    pub pause_after: u32,
    /// Open WebUI as the gateway reaches it, to post results (specs/022
    /// contracts/webui-chats.md).
    pub webui_url: String,
    /// Open WebUI as people reach it: the base of a notification's link
    /// to a chat. `sesh up` sets it from the chat's published address.
    pub chat_url: String,
}

impl Default for ScheduleSettings {
    fn default() -> Self {
        ScheduleSettings {
            min_minutes: 30,
            max_per_owner: 20,
            max_days: 90,
            run_secs: 300,
            pause_after: 5,
            webui_url: "http://open-webui:8080".into(),
            chat_url: "http://127.0.0.1:3000".into(),
        }
    }
}

/// Long tasks' limits (specs/023 data-model.md, "Settings").
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct TaskSettings {
    /// Tasks one person may have in progress.
    pub max_per_owner: u32,
    /// A task's whole life, waiting included.
    pub max_hours: u32,
    /// Pieces a task may be worked in.
    pub max_pieces: u32,
    /// One piece's time limit.
    pub piece_secs: u64,
    /// Times a failed piece is tried again before the task fails.
    pub retry: u32,
    /// Days an ended task and its steps are kept; with 0 they go at the
    /// gateway's next daily pass after the result is posted.
    pub retention_days: u32,
}

impl Default for TaskSettings {
    fn default() -> Self {
        TaskSettings {
            max_per_owner: 3,
            max_hours: 24,
            max_pieces: 20,
            piece_secs: 300,
            retry: 2,
            retention_days: 30,
        }
    }
}

/// The operator's ntfy topic for alerts (specs/020 R5). User topics are
/// `sesh-<name>-<hex>` and user names have no `_`, so it can't collide.
pub const OPERATOR_TOPIC: &str = "sesh_operator";

/// Reply size limits (specs/020 R1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ReplyLimits {
    pub default_bytes: usize,
    /// Paperless's JSON, which carries a document's text.
    pub docs_bytes: usize,
    pub google_bytes: usize,
}

impl Default for ReplyLimits {
    fn default() -> Self {
        ReplyLimits {
            default_bytes: 2 << 20,
            docs_bytes: 16 << 20,
            google_bytes: 8 << 20,
        }
    }
}

/// The audit log's retention and refusal alerts (specs/020 R4, R5).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct AuditSettings {
    /// Rows older than this are deleted daily; never under
    /// [`AuditSettings::MIN_RETENTION_DAYS`].
    pub retention_days: u32,
    /// Refusals of one agent within the window that push an alert.
    pub alert_refusals: u32,
    pub alert_window_minutes: u32,
    pub operator_topic: String,
}

impl AuditSettings {
    /// The database function refuses less, so recent rows can't be deleted.
    pub const MIN_RETENTION_DAYS: u32 = 30;
}

impl Default for AuditSettings {
    fn default() -> Self {
        AuditSettings {
            retention_days: 365,
            alert_refusals: 10,
            alert_window_minutes: 60,
            operator_topic: OPERATOR_TOPIC.into(),
        }
    }
}

fn d_login_failures() -> u32 {
    20
}

/// Memory's settings (specs/011).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct MemorySettings {
    /// The embedding service (OpenAI-style `/v1/embeddings`).
    pub embed_url: String,
    pub max_facts: u32,
    pub max_chars: usize,
    /// Cosine similarity at which a new fact replaces an existing one.
    pub dedup_similarity: f64,
    /// The least cosine similarity at which recall counts a fact as close
    /// in meaning; below it only shared words find it. Measured with E5:
    /// unrelated text 0.68–0.80, related 0.77–0.94 (specs/011 research.md R2).
    pub min_similarity: f64,
    /// Meaning matches more than this below the best one are dropped.
    pub similarity_margin: f64,
}

impl Default for MemorySettings {
    fn default() -> Self {
        MemorySettings {
            embed_url: "http://embed:80".into(),
            max_facts: 2000,
            max_chars: 500,
            dedup_similarity: 0.92,
            min_similarity: 0.75,
            similarity_margin: 0.05,
        }
    }
}

/// The browser's settings (specs/010).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct BrowserSettings {
    /// Agents with a browser: each gets an egress proxy listener on the
    /// gateway's alias on its `browser-<agent>` network.
    pub agents: Vec<String>,
    /// The browser's host (`{agent}` is replaced) and CDP port.
    pub host: String,
    pub cdp_port: u16,
    /// The gateway's alias on an agent's browser network.
    pub gateway_alias: String,
    pub read_max_bytes: usize,
    pub read_timeout_secs: u64,
    /// How long the agent's calls wait while a person is in control.
    pub wait_secs: u64,
    pub takeover_max_secs: u64,
    pub live_ttl_secs: u64,
    /// Stub mode only: hosts whose (private) addresses the egress proxy
    /// allows, and whether logins may be filled over plain http.
    pub egress_allow: Vec<String>,
    pub allow_http_login: bool,
    /// Each agent runtime's chat upstream (`{agent}` is replaced).
    pub chat_upstream: String,
    /// The gateway's alias on the `chat` network, where the chat listener
    /// (`:7003`) binds; empty: no chat listener.
    pub chat_alias: String,
}

impl Default for BrowserSettings {
    fn default() -> Self {
        BrowserSettings {
            agents: vec![],
            host: "browser-{agent}".into(),
            cdp_port: 9222,
            gateway_alias: "gateway-browser-{agent}".into(),
            read_max_bytes: 51_200,
            read_timeout_secs: 20,
            wait_secs: 60,
            takeover_max_secs: 900,
            live_ttl_secs: 1800,
            egress_allow: vec![],
            allow_http_login: false,
            chat_upstream: "http://runtime-{agent}:8642".into(),
            chat_alias: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Home {
    pub latitude: f64,
    pub longitude: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Upstreams {
    #[serde(default = "d_searxng")]
    pub searxng: String,
    #[serde(default = "d_kiwix")]
    pub kiwix: String,
    #[serde(default = "d_open_meteo")]
    pub open_meteo: String,
    #[serde(default = "d_nominatim")]
    pub nominatim: String,
    /// The test connectors' upstream (stub mode only).
    #[serde(default = "d_test")]
    pub test: String,
    #[serde(default = "d_paperless")]
    pub paperless: String,
    /// The feed service (specs/006 research.md R1).
    #[serde(default = "d_miniflux")]
    pub miniflux: String,
    /// Google's endpoints (specs/005 research.md R3); tests point them at fakes.
    #[serde(default = "d_google_auth")]
    pub google_auth: String,
    #[serde(default = "d_google_token")]
    pub google_token: String,
    #[serde(default = "d_google_revoke")]
    pub google_revoke: String,
    #[serde(default = "d_gmail")]
    pub gmail: String,
    #[serde(default = "d_gcal")]
    pub calendar: String,
    #[serde(default = "d_people")]
    pub people: String,
}

fn d_deadline() -> u64 {
    30
}
fn d_calls() -> u32 {
    50
}
fn d_result() -> usize {
    65536
}
fn d_searxng() -> String {
    "http://searxng:8080".into()
}
fn d_kiwix() -> String {
    "http://kiwix:8080".into()
}
fn d_open_meteo() -> String {
    "https://api.open-meteo.com".into()
}
fn d_nominatim() -> String {
    "https://nominatim.openstreetmap.org".into()
}
fn d_test() -> String {
    "http://stub-llm:8000".into()
}
fn d_paperless() -> String {
    "http://paperless:8000".into()
}
fn d_google_auth() -> String {
    "https://accounts.google.com/o/oauth2/v2/auth".into()
}
fn d_google_token() -> String {
    "https://oauth2.googleapis.com/token".into()
}
fn d_google_revoke() -> String {
    "https://oauth2.googleapis.com/revoke".into()
}
fn d_gmail() -> String {
    "https://gmail.googleapis.com".into()
}
fn d_gcal() -> String {
    "https://www.googleapis.com".into()
}
fn d_people() -> String {
    "https://people.googleapis.com".into()
}
fn d_approvals_base() -> String {
    "http://127.0.0.1:7002".into()
}
fn d_approval_wait() -> u64 {
    60
}
fn d_approval_ttl() -> u64 {
    900
}
fn d_outcome_hold() -> u64 {
    86_400
}
fn d_form_ttl() -> u64 {
    1800
}
fn d_pending_max() -> u32 {
    10
}
fn d_per_hour() -> u32 {
    30
}
fn d_mail_max() -> u32 {
    25
}
fn d_upload_max() -> u64 {
    25 * 1024 * 1024
}
fn d_ref_ttl() -> u64 {
    3600
}
fn d_miniflux() -> String {
    "http://miniflux:8080".into()
}
fn d_feeds_per_owner() -> u32 {
    50
}

impl Default for Upstreams {
    fn default() -> Self {
        Upstreams {
            searxng: d_searxng(),
            kiwix: d_kiwix(),
            open_meteo: d_open_meteo(),
            nominatim: d_nominatim(),
            test: d_test(),
            paperless: d_paperless(),
            miniflux: d_miniflux(),
            google_auth: d_google_auth(),
            google_token: d_google_token(),
            google_revoke: d_google_revoke(),
            gmail: d_gmail(),
            calendar: d_gcal(),
            people: d_people(),
        }
    }
}

impl Default for GatewaySettings {
    fn default() -> Self {
        GatewaySettings {
            deadline_secs: d_deadline(),
            max_calls: d_calls(),
            max_result_bytes: d_result(),
            home: None,
            upstreams: Upstreams::default(),
            approvals_base_url: d_approvals_base(),
            approval_ttl_secs: d_approval_ttl(),
            approval_wait_secs: d_approval_wait(),
            form_ttl_secs: d_form_ttl(),
            approvals_pending_max: d_pending_max(),
            approvals_per_hour: d_per_hour(),
            approval_outcome_hold_secs: d_outcome_hold(),
            mail_results_max: d_mail_max(),
            upload_max_bytes: d_upload_max(),
            ref_ttl_secs: d_ref_ttl(),
            feeds_max_per_owner: d_feeds_per_owner(),
            agent_listen: vec![],
            executor_listen: None,
            browser: BrowserSettings::default(),
            memory: MemorySettings::default(),
            reply_limits: ReplyLimits::default(),
            feed_allow: vec![],
            login_failures_per_minute: d_login_failures(),
            audit: AuditSettings::default(),
            schedules: ScheduleSettings::default(),
            tasks: TaskSettings::default(),
            time_zone: None,
        }
    }
}

impl GatewaySettings {
    pub fn validate(&self) -> Result<()> {
        if !(1..=600).contains(&self.deadline_secs) {
            bail!("gateway.deadline_secs must be 1-600");
        }
        if !(1..=1000).contains(&self.max_calls) {
            bail!("gateway.max_calls must be 1-1000");
        }
        if !(1024..=1_048_576).contains(&self.max_result_bytes) {
            bail!("gateway.max_result_bytes must be 1 KiB-1 MiB");
        }
        if !(self.approvals_base_url.starts_with("http://")
            || self.approvals_base_url.starts_with("https://"))
        {
            bail!("gateway.approvals_base_url must be an http(s) URL");
        }
        if !(10..=86_400).contains(&self.approval_ttl_secs)
            || !(10..=86_400).contains(&self.form_ttl_secs)
        {
            bail!("gateway.approval_ttl_secs and form_ttl_secs must be 10 s-1 day");
        }
        if self.approval_outcome_hold_secs < self.approval_ttl_secs
            || self.approval_outcome_hold_secs > 7 * 86_400
        {
            bail!(
                "gateway.approval_outcome_hold_secs must be at least approval_ttl_secs and at most a week"
            );
        }
        // specs/021 R6: the agent runtime waits up to 300 s for a reply.
        if self.approval_wait_secs > 240 {
            bail!("gateway.approval_wait_secs must be 0-240");
        }
        if self.approvals_pending_max == 0 || self.approvals_per_hour == 0 {
            bail!("gateway approval limits must be at least 1");
        }
        if let Some(h) = &self.home
            && (!(-90.0..=90.0).contains(&h.latitude) || !(-180.0..=180.0).contains(&h.longitude))
        {
            bail!("gateway.home is not a valid latitude/longitude");
        }
        if !(1..=1000).contains(&self.feeds_max_per_owner) {
            bail!("gateway.feeds_max_per_owner must be 1-1000");
        }
        let r = &self.reply_limits;
        if [r.default_bytes, r.docs_bytes, r.google_bytes]
            .iter()
            .any(|b| !(1024..=(1usize << 30)).contains(b))
        {
            bail!("gateway.reply_limits must be 1 KiB-1 GiB each");
        }
        if !(1..=10_000).contains(&self.login_failures_per_minute) {
            bail!("gateway.login_failures_per_minute must be 1-10000");
        }
        let a = &self.audit;
        if a.retention_days < AuditSettings::MIN_RETENTION_DAYS {
            bail!(
                "audit.retention_days must be at least {}",
                AuditSettings::MIN_RETENTION_DAYS
            );
        }
        if a.alert_refusals == 0 || !(1..=7 * 24 * 60).contains(&a.alert_window_minutes) {
            bail!(
                "audit.alert_refusals must be at least 1, and alert_window_minutes 1 minute-1 week"
            );
        }
        if a.operator_topic.is_empty() {
            bail!("audit.operator_topic can't be empty");
        }
        let d = &self.schedules;
        if !(1..=7 * 24 * 60).contains(&d.min_minutes) {
            bail!("gateway.schedules.min_minutes must be 1 minute-1 week");
        }
        if !(1..=1000).contains(&d.max_per_owner) {
            bail!("gateway.schedules.max_per_owner must be 1-1000");
        }
        if !(1..=365).contains(&d.max_days) {
            bail!("gateway.schedules.max_days must be 1-365");
        }
        if !(10..=3600).contains(&d.run_secs) {
            bail!("gateway.schedules.run_secs must be 10 s-1 hour");
        }
        if !(1..=100).contains(&d.pause_after) {
            bail!("gateway.schedules.pause_after must be 1-100");
        }
        for (name, url) in [("webui_url", &d.webui_url), ("chat_url", &d.chat_url)] {
            if !(url.starts_with("http://") || url.starts_with("https://")) {
                bail!("gateway.schedules.{name} must be an http(s) URL");
            }
        }
        let t = &self.tasks;
        if !(1..=20).contains(&t.max_per_owner) {
            bail!("gateway.tasks.max_per_owner must be 1-20");
        }
        if !(1..=168).contains(&t.max_hours) {
            bail!("gateway.tasks.max_hours must be 1 hour-1 week");
        }
        if !(1..=100).contains(&t.max_pieces) {
            bail!("gateway.tasks.max_pieces must be 1-100");
        }
        if !(30..=1800).contains(&t.piece_secs) {
            bail!("gateway.tasks.piece_secs must be 30 s-30 minutes");
        }
        if t.retry > 5 {
            bail!("gateway.tasks.retry must be 0-5");
        }
        if t.retention_days > 365 {
            bail!("gateway.tasks.retention_days must be 0-365");
        }
        if let Some(z) = &self.time_zone
            && jiff::tz::TimeZone::get(z).is_err()
        {
            bail!(
                "gateway.time_zone {z:?} is not a known time zone (an IANA name, like Europe/Oslo)"
            );
        }
        Ok(())
    }
}

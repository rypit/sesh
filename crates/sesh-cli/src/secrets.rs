//! `secrets.env`: local service credentials (data-model.md, Secrets).
//!
//! Values are generated from the OS random source, stored with mode 0600
//! in a 0700 directory outside the repository, and never printed: the
//! `Debug` implementation shows key names only.

use anyhow::{Context, Result, bail};
use base64::Engine;
use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;

pub const FILE_NAME: &str = "secrets.env";

/// How a secret may change (specs/014 research.md R1, ADR 0021).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    /// sesh changes it everywhere and recreates its readers.
    Rotate,
    /// As `Rotate`, but people or sessions sign in again: needs `--yes`.
    RotateSignsOut,
    /// Never rotated: it encrypts stored data.
    Keep,
    /// Used once at setup, or changed only in the service itself.
    SetupOnly,
}

impl Class {
    pub fn label(self) -> &'static str {
        match self {
            Class::Rotate => "rotate",
            Class::RotateSignsOut => "rotate, signs out",
            Class::Keep => "keep",
            Class::SetupOnly => "setup only",
        }
    }
}

/// The adopted services whose own admin account holds a password.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Admin {
    OpenWebUi,
    Paperless,
    Miniflux,
}

/// Where a new value has to be applied before it's saved (research R1).
/// Everything else takes effect when `sesh up` recreates the services
/// whose settings changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Apply {
    /// Settings only: `sesh up` writes them and recreates the readers.
    Settings,
    /// The Postgres superuser `sesh`: `ALTER ROLE` first.
    PostgresSuperuser,
    /// A router key: a new key is made with the same aliases, and the
    /// old one deleted once its readers use the new one.
    RouterKey,
    /// A service's own admin account: changed through the service.
    ServiceAdmin(Admin),
    /// The gateway's Infisical client secret: issued, checked, then the
    /// old one revoked.
    InfisicalClientSecret,
    /// A person's Open WebUI chat key (specs/022): Open WebUI issues it,
    /// through its admin, in `sesh up`; issuing one replaces the old.
    WebuiChatKey,
    /// Not applied by sesh (keep and setup-only values).
    Nothing,
}

impl Apply {
    /// The way's name in `sesh secret list --json`: the stack tests
    /// rotate one secret per way on a pull request (`Stack::rotate_each`).
    pub fn label(self) -> &'static str {
        match self {
            Apply::Settings => "settings",
            Apply::PostgresSuperuser => "postgres superuser",
            Apply::RouterKey => "router key",
            Apply::ServiceAdmin(Admin::OpenWebUi) => "service admin: open-webui",
            Apply::ServiceAdmin(Admin::Paperless) => "service admin: paperless",
            Apply::ServiceAdmin(Admin::Miniflux) => "service admin: miniflux",
            Apply::InfisicalClientSecret => "infisical client secret",
            Apply::WebuiChatKey => "webui chat key",
            Apply::Nothing => "nothing",
        }
    }
}

/// One secret sesh writes (data-model.md, Secret).
#[derive(Debug, Clone, Copy)]
pub struct Secret {
    /// The `secrets.env` key; `*` stands for an agent's or a user's name.
    pub name: &'static str,
    pub class: Class,
    /// The Compose services that read it; `{name}` is the agent's.
    pub readers: &'static [&'static str],
    pub apply: Apply,
    /// Made by `sesh init` and `sesh up` when missing.
    pub generated: bool,
    pub purpose: &'static str,
    /// For setup-only values: where to change it.
    pub where_to_change: Option<&'static str>,
}

const fn rotate(
    name: &'static str,
    readers: &'static [&'static str],
    purpose: &'static str,
) -> Secret {
    Secret {
        name,
        class: Class::Rotate,
        readers,
        apply: Apply::Settings,
        generated: true,
        purpose,
        where_to_change: None,
    }
}

const fn signs_out(
    name: &'static str,
    readers: &'static [&'static str],
    purpose: &'static str,
) -> Secret {
    Secret {
        class: Class::RotateSignsOut,
        ..rotate(name, readers, purpose)
    }
}

const fn setup_only(name: &'static str, purpose: &'static str, change: &'static str) -> Secret {
    Secret {
        class: Class::SetupOnly,
        apply: Apply::Nothing,
        generated: false,
        where_to_change: Some(change),
        ..rotate(name, &[], purpose)
    }
}

const SET_BY_SETUP: &str = "an identifier set by the secret store's setup, not a secret";

/// Every secret in `secrets.env` (specs/014 FR-006, FR-017).
///
/// What a person types on a card or consents to is not here and has no
/// row: a site's login, a person's OAuth client and the refresh token of
/// their grant (specs/039 FR-021) are the secret store's own entries,
/// written and read by the gateway alone. `sesh up` never writes them,
/// `sesh secret list` doesn't list them, and they change only on the
/// person's own card.
pub const SECRETS: &[Secret] = &[
    Secret {
        apply: Apply::PostgresSuperuser,
        ..rotate(
            "POSTGRES_PASSWORD",
            &["postgres"],
            "Postgres's superuser, sesh",
        )
    },
    rotate(
        "GATEWAY_DB_PASSWORD",
        &["gateway"],
        "the gateway's database login",
    ),
    rotate(
        "SWEEPER_DB_PASSWORD",
        &["gateway"],
        "the gateway's login for sweeps across every owner",
    ),
    rotate(
        "OPENWEBUI_DB_PASSWORD",
        &["open-webui"],
        "Open WebUI's database login",
    ),
    rotate(
        "LITELLM_DB_PASSWORD",
        &["litellm"],
        "the router's database login",
    ),
    rotate(
        "INFISICAL_DB_PASSWORD",
        &["infisical"],
        "the secret store's database login",
    ),
    rotate(
        "PAPERLESS_DB_PASSWORD",
        &["paperless"],
        "Paperless's database login",
    ),
    rotate(
        "MINIFLUX_DB_PASSWORD",
        &["miniflux"],
        "Miniflux's database login",
    ),
    rotate(
        "REDIS_OPENWEBUI_PASSWORD",
        &["redis-openwebui", "open-webui"],
        "Open WebUI's Redis",
    ),
    rotate(
        "REDIS_INFISICAL_PASSWORD",
        &["redis-infisical", "infisical"],
        "the secret store's Redis",
    ),
    rotate(
        "REDIS_PAPERLESS_PASSWORD",
        &["redis-paperless", "paperless"],
        "Paperless's Redis",
    ),
    rotate("SEARXNG_SECRET", &["searxng"], "SearXNG's cookie signing"),
    rotate(
        "LITELLM_MASTER_KEY",
        &["litellm"],
        "the router's master key",
    ),
    Secret {
        class: Class::Keep,
        apply: Apply::Nothing,
        ..rotate(
            "LITELLM_SALT_KEY",
            &["litellm"],
            "encrypts the credentials the router stores",
        )
    },
    Secret {
        apply: Apply::RouterKey,
        generated: false,
        ..rotate(
            "WEBUI_ROUTER_KEY",
            &["open-webui"],
            "Open WebUI's router key",
        )
    },
    Secret {
        apply: Apply::RouterKey,
        generated: false,
        ..rotate(
            "VOICE_ROUTER_KEY",
            &["open-webui"],
            "Open WebUI's router key for the voice aliases, only while one is set",
        )
    },
    Secret {
        apply: Apply::RouterKey,
        generated: false,
        ..rotate("EVAL_ROUTER_KEY", &[], "`sesh eval`'s router key")
    },
    Secret {
        apply: Apply::RouterKey,
        generated: false,
        ..rotate(
            "GATEWAY_ROUTER_KEY",
            &["gateway"],
            "the gateway's router key, for its model channel",
        )
    },
    Secret {
        apply: Apply::RouterKey,
        generated: false,
        ..rotate(
            "AGENT_*_ROUTER_KEY",
            &["runtime-{name}"],
            "an agent runtime's router key",
        )
    },
    Secret {
        generated: false,
        ..rotate(
            "AGENT_*_API_KEY",
            // The gateway starts scheduled runs with it (specs/022 R3).
            &["runtime-{name}", "open-webui", "gateway"],
            "the key Open WebUI and the gateway send to an agent runtime",
        )
    },
    Secret {
        apply: Apply::WebuiChatKey,
        generated: false,
        ..rotate(
            "WEBUI_CHAT_KEY_*",
            &["gateway"],
            "the key the gateway posts into a person's Open WebUI chats with",
        )
    },
    signs_out(
        "WEBUI_SECRET_KEY",
        &["open-webui"],
        "Open WebUI's session signing",
    ),
    signs_out(
        "WEBUI_JWT_SECRET",
        &["open-webui", "gateway"],
        "signs the chat's user header for the gateway",
    ),
    Secret {
        apply: Apply::ServiceAdmin(Admin::OpenWebUi),
        ..rotate(
            "WEBUI_ADMIN_PASSWORD",
            &["open-webui"],
            "Open WebUI's admin account",
        )
    },
    Secret {
        readers: &["open-webui"],
        ..setup_only(
            "WEBUI_ADMIN_EMAIL",
            "Open WebUI's admin account's email",
            "Open WebUI's settings, as the admin",
        )
    },
    Secret {
        readers: &["open-webui"],
        ..setup_only(
            "WEBUI_ADMIN_NAME",
            "the name Open WebUI shows for its admin account",
            "Open WebUI's settings, as the admin",
        )
    },
    Secret {
        class: Class::Keep,
        apply: Apply::Nothing,
        ..rotate(
            "INFISICAL_ENCRYPTION_KEY",
            &["infisical"],
            "encrypts every credential in the secret store",
        )
    },
    // It also signs the setup's admin token, so sesh signs in as the
    // admin with its own login instead (INFISICAL_ADMIN_CLIENT_*), which
    // a new value doesn't touch.
    signs_out(
        "INFISICAL_AUTH_SECRET",
        &["infisical"],
        "signs the secret store's sessions and tokens",
    ),
    Secret {
        generated: true,
        readers: &["infisical"],
        ..setup_only(
            "INFISICAL_SETUP_TOKEN",
            "the secret store's one-time bootstrap",
            "nowhere: it is used once, at setup",
        )
    },
    Secret {
        generated: true,
        ..setup_only(
            "INFISICAL_ADMIN_PASSWORD",
            "the secret store's admin account",
            "Infisical's settings, as admin@sesh.local",
        )
    },
    setup_only(
        "INFISICAL_ADMIN_TOKEN",
        "the secret store's admin token, issued once by its setup",
        "nowhere: it can't be issued again; keep a backup",
    ),
    setup_only(
        "INFISICAL_ORG_ID",
        "the secret store's organisation",
        SET_BY_SETUP,
    ),
    setup_only(
        "INFISICAL_ADMIN_IDENTITY_ID",
        "the secret store's admin identity",
        SET_BY_SETUP,
    ),
    setup_only(
        "INFISICAL_ADMIN_CLIENT_ID",
        "sesh's own admin login id for the secret store",
        SET_BY_SETUP,
    ),
    setup_only(
        "INFISICAL_ADMIN_CLIENT_SECRET",
        "sesh's own admin login for the secret store, which survives a new INFISICAL_AUTH_SECRET",
        "nowhere: setup makes it; `sesh secret reset-store --yes` starts again",
    ),
    Secret {
        readers: &["gateway"],
        ..setup_only(
            "INFISICAL_PROJECT_ID",
            "the secret store's project",
            SET_BY_SETUP,
        )
    },
    setup_only(
        "INFISICAL_GATEWAY_IDENTITY_ID",
        "the gateway's identity in the secret store",
        SET_BY_SETUP,
    ),
    Secret {
        readers: &["gateway"],
        ..setup_only(
            "INFISICAL_GATEWAY_CLIENT_ID",
            "the gateway's login id for the secret store",
            SET_BY_SETUP,
        )
    },
    setup_only(
        "INFISICAL_GATEWAY_CLIENT_SECRET_ID",
        "the id of the gateway's current client secret",
        SET_BY_SETUP,
    ),
    Secret {
        apply: Apply::InfisicalClientSecret,
        generated: false,
        ..rotate(
            "INFISICAL_GATEWAY_CLIENT_SECRET",
            &["gateway"],
            "the gateway's login to the secret store",
        )
    },
    rotate(
        "NTFY_GATEWAY_PASSWORD",
        &["ntfy", "gateway"],
        "the gateway's account on the approval channel",
    ),
    Secret {
        generated: false,
        ..signs_out(
            "NTFY_PASSWORD_*",
            &["ntfy"],
            "a person's account on the approval channel (in the ntfy app)",
        )
    },
    signs_out(
        "NTFY_OPERATOR_PASSWORD",
        &["ntfy"],
        "the operator's account on the approval channel, for refusal alerts (in the ntfy app)",
    ),
    rotate(
        "SESH_GATEWAY_ADMIN_TOKEN",
        &["gateway"],
        "the CLI's token for the gateway's admin API",
    ),
    Secret {
        apply: Apply::ServiceAdmin(Admin::Paperless),
        ..rotate(
            "PAPERLESS_ADMIN_PASSWORD",
            &["paperless", "gateway"],
            "Paperless's admin account, which the gateway signs in as",
        )
    },
    signs_out(
        "PAPERLESS_SECRET_KEY",
        &["paperless"],
        "Paperless's session and link signing",
    ),
    Secret {
        apply: Apply::ServiceAdmin(Admin::Miniflux),
        ..rotate(
            "MINIFLUX_ADMIN_PASSWORD",
            &["miniflux", "gateway"],
            "Miniflux's admin account, which the gateway signs in as",
        )
    },
];

/// The row for a key: an exact name, or a `*` pattern.
pub fn secret(key: &str) -> Option<&'static Secret> {
    SECRETS.iter().find(|s| matches_name(s.name, key))
}

fn matches_name(pattern: &str, key: &str) -> bool {
    match pattern.split_once('*') {
        None => pattern == key,
        Some((pre, post)) => {
            key.len() > pre.len() + post.len() && key.starts_with(pre) && key.ends_with(post)
        }
    }
}

/// The name a `*` stands for in `key` (an agent's or a user's, upper-cased).
pub fn wildcard_part<'a>(pattern: &str, key: &'a str) -> Option<&'a str> {
    let (pre, post) = pattern.split_once('*')?;
    key.strip_prefix(pre)?.strip_suffix(post)
}

/// The values `sesh init` and `sesh up` generate when missing.
pub fn generated() -> impl Iterator<Item = &'static str> {
    SECRETS
        .iter()
        .filter(|s| s.generated && !s.name.contains('*'))
        .map(|s| s.name)
}

/// Set by `sesh up` when it bootstraps Infisical (specs/004 research.md R5).
pub const INFISICAL_ADMIN_TOKEN: &str = "INFISICAL_ADMIN_TOKEN";
pub const INFISICAL_PROJECT_ID: &str = "INFISICAL_PROJECT_ID";
pub const INFISICAL_GATEWAY_CLIENT_ID: &str = "INFISICAL_GATEWAY_CLIENT_ID";
pub const INFISICAL_GATEWAY_CLIENT_SECRET: &str = "INFISICAL_GATEWAY_CLIENT_SECRET";
pub const INFISICAL_ORG_ID: &str = "INFISICAL_ORG_ID";
/// sesh's own admin login (universal auth on the setup's admin identity):
/// its tokens are fetched on demand, so a new `INFISICAL_AUTH_SECRET`,
/// which voids the setup's admin token, leaves admin access working.
pub const INFISICAL_ADMIN_IDENTITY_ID: &str = "INFISICAL_ADMIN_IDENTITY_ID";
pub const INFISICAL_ADMIN_CLIENT_ID: &str = "INFISICAL_ADMIN_CLIENT_ID";
pub const INFISICAL_ADMIN_CLIENT_SECRET: &str = "INFISICAL_ADMIN_CLIENT_SECRET";
/// Saved since specs/014, so setup resumes and rotation can revoke.
pub const INFISICAL_GATEWAY_IDENTITY_ID: &str = "INFISICAL_GATEWAY_IDENTITY_ID";
pub const INFISICAL_GATEWAY_CLIENT_SECRET_ID: &str = "INFISICAL_GATEWAY_CLIENT_SECRET_ID";

fn random_bytes(n: usize) -> Result<Vec<u8>> {
    sesh_core::util::random_bytes(n)
}

/// A new value for `key`, in the format its consumer expects (rotation).
pub fn new_value(key: &str) -> Result<String> {
    generate(key)
}

/// A value in the format its consumer expects.
fn generate(key: &str) -> Result<String> {
    let hex = |b: Vec<u8>| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
    Ok(match key {
        // Infisical: a 16-byte hex key, a 32-byte base64 secret, a 6-32 character token.
        "INFISICAL_ENCRYPTION_KEY" | "INFISICAL_SETUP_TOKEN" => hex(random_bytes(16)?),
        "INFISICAL_AUTH_SECRET" => {
            base64::engine::general_purpose::STANDARD.encode(random_bytes(32)?)
        }
        _ => random_token()?,
    })
}

/// The restricted router key for Open WebUI, created by `sesh up`.
pub const WEBUI_ROUTER_KEY: &str = "WEBUI_ROUTER_KEY";
/// Open WebUI's router key for speech (specs/095): limited to the voice
/// aliases and the two audio routes, made by `sesh up` only while a voice
/// alias is set, and deleted when none is.
pub const VOICE_ROUTER_KEY: &str = "VOICE_ROUTER_KEY";
/// The secret Open WebUI signs its user header with, shared with the
/// gateway's chat listener (specs/010 R2).
pub const WEBUI_JWT_SECRET: &str = "WEBUI_JWT_SECRET";
/// The gateway's own router key, for its model channel (specs/026):
/// limited to the `sesh-` aliases, which no other key reaches.
pub const GATEWAY_ROUTER_KEY: &str = "GATEWAY_ROUTER_KEY";
/// The router key `sesh eval` uses; limited to the aliases (specs/003 R9).
pub const EVAL_ROUTER_KEY: &str = "EVAL_ROUTER_KEY";
pub const WEBUI_ADMIN_EMAIL: &str = "WEBUI_ADMIN_EMAIL";
/// The name Open WebUI gives its admin account when it makes it (specs/052).
pub const WEBUI_ADMIN_NAME: &str = "WEBUI_ADMIN_NAME";

/// An agent runtime's key in `secrets.env` (specs/009 data-model.md):
/// `AGENT_<NAME>_<what>`, the name upper-cased with `-` as `_`.
pub fn agent_key(agent: &str, what: &str) -> String {
    format!(
        "AGENT_{}_{what}",
        agent.to_ascii_uppercase().replace('-', "_")
    )
}
/// A person's Open WebUI chat key in `secrets.env` (specs/022, ADR 0029):
/// `WEBUI_CHAT_KEY_<NAME>`, issued by Open WebUI for that person and
/// limited to its chat routes.
pub fn chat_key(user: &str) -> String {
    format!("WEBUI_CHAT_KEY_{}", sesh_core::util::env_part(user))
}

/// The key Open WebUI sends to an agent's runtime, which requires it.
pub const API_KEY: &str = "API_KEY";
/// The agent runtime's own router key, limited to the aliases.
pub const ROUTER_KEY: &str = "ROUTER_KEY";

#[derive(Clone, Default)]
pub struct Secrets {
    values: BTreeMap<String, String>,
    /// Keys removed on purpose since loading: `save` drops them from the
    /// key record too. A key that's merely missing stays recorded, so the
    /// up guard can tell it was lost (specs/014 research.md R2).
    removed: std::collections::BTreeSet<String>,
}

impl PartialEq for Secrets {
    fn eq(&self, other: &Self) -> bool {
        self.values == other.values
    }
}

impl Eq for Secrets {}

impl fmt::Debug for Secrets {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Secrets")
            .field("keys", &self.values.keys().collect::<Vec<_>>())
            .finish()
    }
}

impl Secrets {
    pub fn parse(text: &str) -> Result<Self> {
        let mut values = BTreeMap::new();
        for (n, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                bail!("secrets.env line {} is not KEY=value", n + 1);
            };
            values.insert(k.trim().to_string(), v.trim().to_string());
        }
        Ok(Secrets {
            values,
            removed: Default::default(),
        })
    }

    pub fn render(&self) -> String {
        let mut out = String::from("# Generated by sesh. Do not commit or share.\n");
        for (k, v) in &self.values {
            out.push_str(&format!("{k}={v}\n"));
        }
        out
    }

    /// Every value, for redaction (never printed).
    pub fn values(&self) -> Vec<String> {
        self.values.values().cloned().collect()
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.values.get(key).map(String::as_str)
    }

    /// Every agent runtime's router key, as (name, value).
    pub fn agent_router_keys(&self) -> Vec<(String, String)> {
        self.values
            .iter()
            .filter(|(k, _)| k.starts_with("AGENT_") && k.ends_with("_ROUTER_KEY"))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    }

    pub fn remove(&mut self, key: &str) {
        self.values.remove(key);
        self.removed.insert(key.to_string());
    }

    pub fn set(&mut self, key: &str, value: &str) {
        self.removed.remove(key);
        self.values.insert(key.to_string(), value.to_string());
    }

    /// The keys present, in order (never values).
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.values.keys().map(String::as_str)
    }

    /// Generates every value in [`generated`] that is missing. Returns the
    /// names generated (never the values).
    pub fn fill_missing(&mut self) -> Result<Vec<&'static str>> {
        let mut made = Vec::new();
        for key in generated() {
            if !self.values.contains_key(key) {
                self.values.insert(key.to_string(), generate(key)?);
                made.push(key);
            }
        }
        Ok(made)
    }

    pub fn load(dir: &Path) -> Result<Self> {
        let path = dir.join(FILE_NAME);
        if !path.exists() {
            return Ok(Secrets::default());
        }
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("can't read {}", path.display()))?;
        Self::parse(&text)
    }

    /// Writes a 0600 temp file in `dir`, then renames it over
    /// `secrets.env`, so a crash or full disk never leaves a truncated
    /// file and the values are never readable by others, even briefly.
    pub fn save(&self, dir: &Path) -> Result<()> {
        use std::io::Write;
        let path = dir.join(FILE_NAME);
        let tmp = dir.join(format!(".{FILE_NAME}.tmp-{}", std::process::id()));
        let written = (|| -> Result<()> {
            let mut f = create_private(&tmp)?;
            f.write_all(self.render().as_bytes())?;
            f.sync_all()?;
            Ok(())
        })();
        if let Err(e) = written {
            let _ = std::fs::remove_file(&tmp);
            return Err(e.context(format!("can't write {}", path.display())));
        }
        if let Err(e) = std::fs::rename(&tmp, &path) {
            let _ = std::fs::remove_file(&tmp);
            return Err(anyhow::Error::new(e).context(format!("can't replace {}", path.display())));
        }
        // The key record follows the file: new keys added, keys removed on
        // purpose dropped, lost ones kept (data-model.md, Key record).
        let mut meta = Meta::load(dir)?.unwrap_or_default();
        meta.track(self);
        meta.save(dir)
    }
}

/// A refusal that changes nothing: printed as it is, exit code 2
/// (specs/014 contracts/cli.md).
#[derive(Debug)]
pub struct Refusal(pub String);

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Refusal {}

pub fn refuse(msg: impl Into<String>) -> anyhow::Error {
    Refusal(msg.into()).into()
}

/// Keys `sesh up` makes again itself, consistently, when missing: a new
/// router key, a new runtime key. Losing one loses nothing.
fn self_healing(row: &Secret) -> bool {
    // A chat key too (specs/022): Open WebUI issues another.
    row.apply == Apply::RouterKey
        || row.apply == Apply::WebuiChatKey
        || row.name == "AGENT_*_API_KEY"
}

pub fn backup_hint(dir: &Path, key: &str) -> String {
    match newest_backup_with(dir, key) {
        Some(p) => format!(
            "Restore it from {}",
            p.strip_prefix(dir).unwrap_or(&p).display()
        ),
        None => "No backup holds it; restore it from your own copy of secrets.env".into(),
    }
}

/// The up guard (specs/014 FR-007, research.md R2), before anything is
/// generated: starts the key record if there is none, and refuses when a
/// key the stack already uses was lost.
/// Returns what it did, for the report.
pub fn guard(dir: &Path, secrets: &mut Secrets, has_data: bool) -> Result<Vec<String>> {
    let report = vec![];
    let meta = match Meta::load(dir)? {
        Some(m) => m,
        None => {
            let mut m = Meta::default();
            m.track(secrets);
            if has_data {
                m.save(dir)?;
            }
            m
        }
    };
    if !has_data {
        return Ok(report);
    }
    let mut lost: Vec<String> = meta
        .lost(secrets)
        .into_iter()
        .filter(|k| secret(k).is_none_or(|r| !self_healing(r)))
        .collect();
    for row in SECRETS
        .iter()
        .filter(|r| r.class == Class::Keep && !r.name.contains('*'))
    {
        if secrets.get(row.name).is_none() && !lost.iter().any(|k| k == row.name) {
            lost.push(row.name.to_string());
        }
    }
    if lost.is_empty() {
        return Ok(report);
    }
    lost.sort();
    let mut msg = String::from("secrets.env is missing keys this stack already uses:\n");
    for k in &lost {
        let row = secret(k);
        let class = row.map_or("unknown", |r| r.class.label());
        let purpose = row.map_or("", |r| r.purpose);
        msg.push_str(&format!(
            "  {k} ({class}): {purpose}.\n    {}",
            backup_hint(dir, k)
        ));
        match row.map(|r| r.class) {
            Some(Class::Rotate | Class::RotateSignsOut) => msg.push_str(&format!(
                ",\n    or set a new one with: sesh secret rotate {k}"
            )),
            Some(Class::SetupOnly) if k.starts_with("INFISICAL_") => msg.push_str(
                ",\n    or start the secret store again with: sesh secret reset-store --yes (deletes every stored credential)",
            ),
            // A backup holds no store key (specs/073 US2).
            _ if k == crate::backup::STORE_KEY => msg.push_str(
                ",\n    or start the secret store again with: sesh secret reset-store --yes (deletes every stored credential)",
            ),
            _ => {}
        }
        msg.push_str(".\n");
    }
    msg.push_str("nothing was started or changed.");
    Err(refuse(msg))
}

/// Seconds since the Unix epoch.
pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// The key record, `secrets-meta.toml` (specs/014 data-model.md): every key
/// the install has, with when it was made and last rotated. Names and
/// times only; never a value.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Meta {
    #[serde(default)]
    pub keys: BTreeMap<String, KeyTimes>,
}

#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct KeyTimes {
    pub created: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotated: Option<u64>,
}

pub const META_FILE: &str = "secrets-meta.toml";

impl Meta {
    /// The record, or `None` before the first is saved.
    pub fn load(dir: &Path) -> Result<Option<Meta>> {
        let path = dir.join(META_FILE);
        if !path.exists() {
            return Ok(None);
        }
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("can't read {}", path.display()))?;
        Ok(Some(toml::from_str(&text).with_context(|| {
            format!("{} is malformed", path.display())
        })?))
    }

    pub fn save(&self, dir: &Path) -> Result<()> {
        use std::io::Write;
        let path = dir.join(META_FILE);
        let tmp = dir.join(format!(".{META_FILE}.tmp-{}", std::process::id()));
        let mut f = create_private(&tmp)?;
        f.write_all(
            format!(
                "# The keys in secrets.env, with when each was made and last rotated (never a value).\n{}",
                toml::to_string(self)?
            )
            .as_bytes(),
        )?;
        f.sync_all()?;
        std::fs::rename(&tmp, &path)?;
        Ok(())
    }

    /// Adds `s`'s new keys and drops the ones it removed on purpose.
    pub fn track(&mut self, s: &Secrets) {
        let now = now_secs();
        for k in s.keys() {
            self.keys.entry(k.to_string()).or_insert(KeyTimes {
                created: now,
                rotated: None,
            });
        }
        for k in &s.removed {
            if !s.values.contains_key(k) {
                self.keys.remove(k);
            }
        }
    }

    /// Recorded keys missing from `s`: lost, not removed on purpose.
    pub fn lost(&self, s: &Secrets) -> Vec<String> {
        self.keys
            .keys()
            .filter(|k| s.get(k).is_none())
            .cloned()
            .collect()
    }
}

/// Where secrets backups go (data-model.md, Secrets backup).
pub const BACKUP_DIR: &str = "backups/secrets";
pub const KEEP_BACKUPS: usize = 10;

/// Copies `secrets.env` to a timestamped private backup, keeping the
/// newest [`KEEP_BACKUPS`]. Returns its path.
pub fn backup(dir: &Path) -> Result<std::path::PathBuf> {
    use std::io::Write;
    let bdir = dir.join(BACKUP_DIR);
    ensure_private_dir(&dir.join("backups"))?;
    ensure_private_dir(&bdir)?;
    let text = std::fs::read(dir.join(FILE_NAME)).context("no secrets.env to back up")?;
    let stamp = crate::eval::store::utc_stamp(now_secs());
    let mut path = bdir.join(format!("{FILE_NAME}.{stamp}"));
    let mut n = 1;
    while path.exists() {
        path = bdir.join(format!("{FILE_NAME}.{stamp}-{n}"));
        n += 1;
    }
    let mut f = create_private(&path)?;
    f.write_all(&text)?;
    f.sync_all()?;
    let mut all = backups(dir);
    while all.len() > KEEP_BACKUPS {
        let _ = std::fs::remove_file(all.remove(0));
    }
    Ok(path)
}

/// Every backup, oldest first.
pub fn backups(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut v: Vec<_> = std::fs::read_dir(dir.join(BACKUP_DIR))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(&format!("{FILE_NAME}.")))
        })
        .collect();
    // The stamps sort by time; a same-second suffix sorts after its base.
    v.sort();
    v
}

/// The newest backup holding `key`, if any.
pub fn newest_backup_with(dir: &Path, key: &str) -> Option<std::path::PathBuf> {
    backups(dir).into_iter().rev().find(|p| {
        std::fs::read_to_string(p)
            .ok()
            .and_then(|t| Secrets::parse(&t).ok())
            .is_some_and(|s| s.get(key).is_some())
    })
}

/// One rotation at a time (data-model.md, Rotation lock). Released on drop.
#[derive(Debug)]
pub struct RotationLock {
    path: std::path::PathBuf,
    /// Set when a stale lock (its process gone) was taken over.
    pub took_over: Option<u32>,
}

pub const LOCK_FILE: &str = ".rotate.lock";

/// Whether process `pid` (above zero) exists, asked with signal 0, which
/// sends nothing: Linux and macOS answer alike, where only Linux has a
/// `/proc`. Only "no such process" is a no. A process this user may
/// not signal exists, and any other answer can't tell, which is a yes
/// too: a rotation refused by mistake can be put right, two at once
/// can't. A process id used again by another process reads as running;
/// the refusal names it, so the operator can look and remove the lock.
#[cfg(unix)]
fn alive(pid: i32) -> bool {
    use nix::{errno::Errno, sys::signal::kill, unistd::Pid};
    !matches!(kill(Pid::from_raw(pid), None), Err(Errno::ESRCH))
}

/// Nowhere else can tell, so the lock is kept.
#[cfg(not(unix))]
fn alive(_pid: i32) -> bool {
    true
}

impl RotationLock {
    pub fn take(dir: &Path) -> Result<RotationLock> {
        use std::io::Write;
        let path = dir.join(LOCK_FILE);
        let mut took_over = None;
        for _ in 0..2 {
            match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(mut f) => {
                    write!(f, "{}", std::process::id())?;
                    return Ok(RotationLock { path, took_over });
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    let text = match std::fs::read_to_string(&path) {
                        Ok(t) => t,
                        // Released since; try again.
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                        Err(e) => return Err(e.into()),
                    };
                    // A process id is above zero and fits the platform's
                    // type. Anything else (a lock not yet written, a
                    // damaged one) names no process to ask about, and
                    // zero or less would name a process group.
                    let Some(pid) = text.trim().parse::<i32>().ok().filter(|p| *p > 0) else {
                        bail!(
                            "{} doesn't name a process; remove it if no sesh command is running",
                            path.display()
                        );
                    };
                    if alive(pid) {
                        bail!("another rotation is running (pid {pid})");
                    }
                    let _ = std::fs::remove_file(&path);
                    took_over = Some(pid.unsigned_abs());
                }
                Err(e) => return Err(e.into()),
            }
        }
        bail!("can't take {}", path.display())
    }
}

impl Drop for RotationLock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// 32 random bytes, URL-safe base64 without padding.
pub fn random_token() -> Result<String> {
    let bytes = sesh_core::util::random_bytes(32)?;
    Ok(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes))
}

/// Creates `dir` if needed and restricts it to the owner.
pub fn ensure_private_dir(dir: &Path) -> Result<()> {
    std::fs::create_dir_all(dir).with_context(|| format!("can't create {}", dir.display()))?;
    restrict(dir, 0o700)
}

#[cfg(unix)]
fn restrict(path: &Path, mode: u32) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))?;
    Ok(())
}

/// A new file readable by the owner only (a backup archive, specs/017).
pub fn create_private_file(path: &Path) -> Result<std::fs::File> {
    create_private(path)
}

/// Creates `path` (replacing a stale one) readable by the owner only.
#[cfg(unix)]
fn create_private(path: &Path) -> Result<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    let _ = std::fs::remove_file(path);
    let f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    // The umask can only narrow the mode; set it exactly.
    restrict(path, 0o600)?;
    Ok(f)
}

#[cfg(not(unix))]
fn create_private(path: &Path) -> Result<std::fs::File> {
    let _ = std::fs::remove_file(path);
    Ok(std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?)
}

#[cfg(not(unix))]
fn restrict(_path: &Path, _mode: u32) -> Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tempdir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("sesh-secrets-{name}-{}", std::process::id()));
        ensure_private_dir(&d).unwrap();
        d
    }

    /// `${VAR}`s in the Compose file that aren't `secrets.env` keys.
    const NOT_SECRETS: [&str; 13] = [
        "SESH_APPROVALS_PORT",
        "SESH_DATA_DIR",
        "SESH_EMBED_IMAGE",
        "SESH_GATEWAY_IMAGE",
        "SESH_GATEWAY_PORT",
        "SESH_INFERENCE_API_KEY",
        "SESH_INFISICAL_PORT",
        "SESH_NTFY_PORT",
        "SESH_ROUTER_PORT",
        "SESH_WEBUI_PORT",
        "SESH_ADMIN_PORT",
        "SESH_BROWSER_IMAGE",
        "SESH_WEBUI_CSP",
    ];

    /// Each `${VAR}` in a Compose file, with the services that use it.
    fn compose_vars(yaml: &str) -> Vec<(String, String)> {
        let mut out = vec![];
        let mut service = String::new();
        let mut in_services = false;
        for line in yaml.lines() {
            if !line.starts_with(' ') && !line.is_empty() && !line.starts_with('#') {
                in_services = line.starts_with("services:");
                continue;
            }
            if !in_services {
                continue;
            }
            if let Some(name) = line.strip_prefix("  ").and_then(|l| l.strip_suffix(':'))
                && !name.starts_with(' ')
                && !name.starts_with('#')
            {
                service = name.to_string();
                continue;
            }
            for part in line.split("${").skip(1) {
                let var: String = part
                    .chars()
                    .take_while(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || *c == '_')
                    .collect();
                out.push((var, service.clone()));
            }
        }
        out
    }

    #[test]
    fn every_compose_secret_has_a_row_naming_its_readers() {
        // specs/014 FR-006, FR-017.
        for (var, service) in compose_vars(crate::up::compose::COMPOSE_YAML) {
            if NOT_SECRETS.contains(&var.as_str()) {
                continue;
            }
            let row = secret(&var).unwrap_or_else(|| panic!("{var} has no SECRETS row"));
            assert!(
                row.readers.contains(&service.as_str()),
                "{service} reads {var}, which its row doesn't list"
            );
        }
    }

    #[test]
    fn every_reader_is_a_service() {
        let yaml = crate::up::compose::COMPOSE_YAML;
        for row in SECRETS {
            for r in row.readers {
                assert!(
                    r.contains("{name}") || yaml.contains(&format!("\n  {r}:\n")),
                    "{}'s reader {r} isn't a Compose service",
                    row.name
                );
            }
        }
    }

    #[test]
    fn every_key_sesh_writes_has_a_row() {
        let mut keys: Vec<String> = generated().map(str::to_string).collect();
        keys.extend(
            [
                WEBUI_ROUTER_KEY,
                VOICE_ROUTER_KEY,
                EVAL_ROUTER_KEY,
                GATEWAY_ROUTER_KEY,
                WEBUI_ADMIN_EMAIL,
                WEBUI_ADMIN_NAME,
                WEBUI_JWT_SECRET,
                INFISICAL_ADMIN_TOKEN,
                INFISICAL_PROJECT_ID,
                INFISICAL_GATEWAY_CLIENT_ID,
                INFISICAL_GATEWAY_CLIENT_SECRET,
                INFISICAL_ORG_ID,
                INFISICAL_GATEWAY_IDENTITY_ID,
                INFISICAL_GATEWAY_CLIENT_SECRET_ID,
                INFISICAL_ADMIN_IDENTITY_ID,
                INFISICAL_ADMIN_CLIENT_ID,
                INFISICAL_ADMIN_CLIENT_SECRET,
            ]
            .map(str::to_string),
        );
        keys.push(agent_key("house-bot", ROUTER_KEY));
        keys.push(agent_key("house-bot", API_KEY));
        keys.push(crate::user::password_key("ana"));
        for k in &keys {
            assert!(secret(k).is_some(), "{k} has no SECRETS row");
        }
        // Every secrets.env key literal or constant written anywhere in the
        // CLI's sources is one of those.
        for (file, src) in [
            ("init.rs", include_str!("init.rs")),
            ("up/mod.rs", include_str!("up/mod.rs")),
            ("infisical.rs", include_str!("infisical.rs")),
            ("user.rs", include_str!("user.rs")),
            ("agent.rs", include_str!("agent.rs")),
        ] {
            for part in src.split(".set(").skip(1) {
                let arg = part.split([',', ')']).next().unwrap_or("").trim();
                if let Some(lit) = arg.strip_prefix('"').and_then(|a| a.strip_suffix('"')) {
                    assert!(
                        secret(lit).is_some(),
                        "{file} writes {lit}, which has no row"
                    );
                }
            }
        }
    }

    #[test]
    fn names_are_unique_and_patterns_match_their_keys() {
        let mut names: Vec<_> = SECRETS.iter().map(|s| s.name).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), SECRETS.len());
        assert_eq!(
            secret("AGENT_HOUSE_BOT_ROUTER_KEY").unwrap().name,
            "AGENT_*_ROUTER_KEY"
        );
        assert_eq!(
            wildcard_part("AGENT_*_ROUTER_KEY", "AGENT_HOUSE_BOT_ROUTER_KEY"),
            Some("HOUSE_BOT")
        );
        assert!(secret("AGENT__ROUTER_KEY").is_none());
        for row in SECRETS {
            assert_eq!(
                row.class == Class::SetupOnly,
                row.where_to_change.is_some(),
                "{}",
                row.name
            );
            if matches!(row.class, Class::Keep | Class::SetupOnly) {
                assert_eq!(row.apply, Apply::Nothing, "{}", row.name);
            }
        }
    }

    fn full(dir: &Path) -> Secrets {
        let mut s = Secrets::default();
        s.fill_missing().unwrap();
        s.set(INFISICAL_ORG_ID, "org");
        s.save(dir).unwrap();
        s
    }

    #[test]
    fn the_guard_lets_a_new_install_and_a_new_key_through() {
        // specs/014 FR-007: no data, nothing guarded; a key in neither the
        // file nor the record is generated, not lost.
        let dir = tempdir("guard-new");
        let mut s = Secrets::default();
        assert!(guard(&dir, &mut s, false).unwrap().is_empty());
        let mut s = full(&dir);
        s.values.remove("SEARXNG_SECRET");
        let mut m = Meta::load(&dir).unwrap().unwrap();
        m.keys.remove("SEARXNG_SECRET");
        m.save(&dir).unwrap();
        assert!(guard(&dir, &mut s, true).is_ok(), "a new key isn't lost");
    }

    #[test]
    fn the_guard_refuses_a_lost_key_naming_its_backup() {
        let dir = tempdir("guard-lost");
        let mut s = full(&dir);
        backup(&dir).unwrap();
        std::fs::write(
            dir.join(FILE_NAME),
            s.render()
                .lines()
                .filter(|l| !l.starts_with("MINIFLUX_ADMIN_PASSWORD="))
                .collect::<Vec<_>>()
                .join("\n"),
        )
        .unwrap();
        s = Secrets::load(&dir).unwrap();
        let e = guard(&dir, &mut s, true).unwrap_err();
        let msg = e.downcast_ref::<Refusal>().unwrap().0.clone();
        assert!(msg.contains("MINIFLUX_ADMIN_PASSWORD (rotate)"), "{msg}");
        assert!(
            msg.contains("Restore it from backups/secrets/secrets.env."),
            "{msg}"
        );
        assert!(
            msg.contains("sesh secret rotate MINIFLUX_ADMIN_PASSWORD"),
            "{msg}"
        );
        assert!(msg.ends_with("nothing was started or changed."));
        for v in s.values() {
            assert!(!msg.contains(&v), "a value in the message");
        }
    }

    #[test]
    fn the_guard_refuses_a_missing_keep_key_even_without_a_record() {
        let dir = tempdir("guard-keep");
        let mut s = full(&dir);
        std::fs::remove_file(dir.join(META_FILE)).unwrap();
        s.values.remove("INFISICAL_ENCRYPTION_KEY");
        let msg = guard(&dir, &mut s, true).unwrap_err().to_string();
        assert!(
            msg.contains("INFISICAL_ENCRYPTION_KEY (keep): encrypts every credential"),
            "{msg}"
        );
        assert!(msg.contains("No backup holds it"), "{msg}");
        assert!(!msg.contains("sesh secret rotate"), "{msg}");
    }

    #[test]
    fn a_lost_router_key_is_made_again_and_nothing_is_derived() {
        let dir = tempdir("guard-derived");
        let mut s = full(&dir);
        s.set(WEBUI_ROUTER_KEY, "sk-1");
        s.save(&dir).unwrap();
        s.values.remove(WEBUI_ROUTER_KEY);
        assert!(
            guard(&dir, &mut s, true).unwrap().is_empty(),
            "a router key heals"
        );
        // A lost key that encrypts data is refused, never filled from
        // another key (ADR 0043 d30).
        s.values.remove("LITELLM_SALT_KEY");
        let e = guard(&dir, &mut s, true).unwrap_err().to_string();
        assert!(e.contains("LITELLM_SALT_KEY"), "{e}");
        assert!(s.get("LITELLM_SALT_KEY").is_none());
    }

    #[test]
    fn the_key_record_keeps_lost_keys_and_drops_removed_ones() {
        // specs/014 research.md R2, data-model.md Key record.
        let dir = tempdir("meta");
        let mut s = Secrets::default();
        s.set("A", "1");
        s.set("B", "2");
        s.save(&dir).unwrap();
        let m = Meta::load(&dir).unwrap().unwrap();
        assert_eq!(m.keys.keys().collect::<Vec<_>>(), ["A", "B"]);
        // Removed on purpose: gone from the record too.
        let mut s = Secrets::load(&dir).unwrap();
        s.remove("B");
        s.save(&dir).unwrap();
        assert!(!Meta::load(&dir).unwrap().unwrap().keys.contains_key("B"));
        // Lost by hand: still recorded, and reported.
        std::fs::write(dir.join(FILE_NAME), "C=3\n").unwrap();
        let s = Secrets::load(&dir).unwrap();
        s.save(&dir).unwrap();
        let m = Meta::load(&dir).unwrap().unwrap();
        assert_eq!(m.lost(&s), vec!["A".to_string()]);
        let text = std::fs::read_to_string(dir.join(META_FILE)).unwrap();
        for v in ["\"1\"", "\"2\"", "\"3\""] {
            assert!(!text.contains(v), "a value in the record: {text}");
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(dir.join(META_FILE))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
    }

    #[test]
    fn backups_are_private_pruned_and_searchable() {
        let dir = tempdir("backups");
        let mut s = Secrets::default();
        s.set("OLD", "x");
        s.save(&dir).unwrap();
        let first = backup(&dir).unwrap();
        s.remove("OLD");
        s.set("NEW", "y");
        s.save(&dir).unwrap();
        for _ in 0..KEEP_BACKUPS + 2 {
            backup(&dir).unwrap();
        }
        let all = backups(&dir);
        assert_eq!(all.len(), KEEP_BACKUPS);
        assert!(!first.exists(), "the oldest was pruned");
        assert!(newest_backup_with(&dir, "OLD").is_none());
        assert_eq!(newest_backup_with(&dir, "NEW").as_ref(), all.last());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(all.last().unwrap()), 0o600);
            assert_eq!(mode(&dir.join(BACKUP_DIR)), 0o700);
            assert_eq!(mode(&dir.join("backups")), 0o700);
        }
    }

    #[test]
    fn one_rotation_at_a_time_and_a_stale_lock_is_taken_over() {
        let dir = tempdir("lock");
        let held = RotationLock::take(&dir).unwrap();
        assert!(
            RotationLock::take(&dir)
                .unwrap_err()
                .to_string()
                .contains("another rotation")
        );
        drop(held);
        // A lock left by a process that's gone.
        std::fs::write(dir.join(LOCK_FILE), "4294967").unwrap();
        let l = RotationLock::take(&dir).unwrap();
        assert_eq!(l.took_over, Some(4294967));
        drop(l);
        assert!(!dir.join(LOCK_FILE).exists());
    }

    /// A lock held by a process that's running is never taken over,
    /// whichever process it is: this one, another of this user's, or
    /// one this user may not signal (pid 1).
    #[cfg(unix)]
    #[test]
    fn a_lock_held_by_a_running_process_is_not_taken_over() {
        let dir = tempdir("lock-live");
        let path = dir.join(LOCK_FILE);
        let refused = |why: &str| {
            let e = RotationLock::take(&dir).expect_err(why).to_string();
            assert!(e.contains("another rotation is running"), "{why}: {e}");
            assert!(path.exists(), "{why}: the lock was removed");
        };
        std::fs::write(&path, std::process::id().to_string()).unwrap();
        refused("this process");
        std::fs::write(&path, "1").unwrap();
        refused("pid 1");
        let mut child = std::process::Command::new("sleep")
            .arg("60")
            .spawn()
            .unwrap();
        std::fs::write(&path, child.id().to_string()).unwrap();
        refused("a running child");
        // Once it's gone (killed and reaped), its lock is stale.
        child.kill().unwrap();
        child.wait().unwrap();
        let l = RotationLock::take(&dir).unwrap();
        assert_eq!(l.took_over, Some(child.id()));
    }

    /// A lock that names no process can't be shown to be stale, so it
    /// is kept: a rotation refused by mistake can be put right, two at
    /// once can't. Zero and a negative number would name a process
    /// group to `kill(2)`, and are never asked about.
    #[test]
    fn a_lock_that_names_no_process_is_not_taken_over() {
        let dir = tempdir("lock-unreadable");
        let path = dir.join(LOCK_FILE);
        for text in ["", "0", "-1", "abc", "12 34", "2147483648", "4294967295"] {
            std::fs::write(&path, text).unwrap();
            let e = RotationLock::take(&dir).unwrap_err().to_string();
            assert!(e.contains("doesn't name a process"), "{text:?}: {e}");
            assert!(e.contains(&path.display().to_string()), "{text:?}: {e}");
            assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
        }
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn fills_only_missing_and_keeps_existing() {
        let mut s = Secrets::default();
        s.set("POSTGRES_PASSWORD", "keep");
        let made = s.fill_missing().unwrap();
        assert!(!made.contains(&"POSTGRES_PASSWORD"));
        assert_eq!(made.len(), generated().count() - 1);
        assert_eq!(s.get("POSTGRES_PASSWORD"), Some("keep"));
        assert!(s.fill_missing().unwrap().is_empty());
    }

    #[test]
    fn tokens_are_random_and_url_safe() {
        let a = random_token().unwrap();
        let b = random_token().unwrap();
        assert_ne!(a, b);
        assert_eq!(a.len(), 43);
        assert!(
            a.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        );
    }

    #[test]
    fn debug_never_shows_values() {
        let mut s = Secrets::default();
        s.set("LITELLM_MASTER_KEY", "super-secret-value");
        let shown = format!("{s:?}");
        assert!(shown.contains("LITELLM_MASTER_KEY"));
        assert!(!shown.contains("super-secret-value"));
    }

    #[test]
    fn round_trips_and_is_private_on_disk() {
        let dir = tempdir("rt");
        let mut s = Secrets::default();
        s.fill_missing().unwrap();
        s.save(&dir).unwrap();
        assert_eq!(Secrets::load(&dir).unwrap(), s);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(dir.join(FILE_NAME))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
            let dmode = std::fs::metadata(&dir).unwrap().permissions().mode();
            assert_eq!(dmode & 0o777, 0o700);
        }
    }

    #[test]
    fn save_replaces_atomically_and_leaves_no_temp_file() {
        let dir = tempdir("atomic");
        let path = dir.join(FILE_NAME);
        // An existing file with loose permissions is replaced, not rewritten.
        std::fs::write(&path, "OLD=1\n").unwrap();
        #[cfg(unix)]
        restrict(&path, 0o644).unwrap();
        #[cfg(unix)]
        let old_inode = {
            use std::os::unix::fs::MetadataExt;
            std::fs::metadata(&path).unwrap().ino()
        };
        let mut s = Secrets::default();
        s.set("A", "b");
        s.save(&dir).unwrap();
        assert_eq!(Secrets::load(&dir).unwrap(), s);
        #[cfg(unix)]
        {
            use std::os::unix::fs::{MetadataExt, PermissionsExt};
            let meta = std::fs::metadata(&path).unwrap();
            assert_eq!(meta.permissions().mode() & 0o777, 0o600);
            // Renamed over the target: a new file, never truncated in place.
            assert_ne!(meta.ino(), old_inode);
        }
        let names: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        let mut names = names;
        names.sort();
        assert_eq!(names, vec![META_FILE.to_string(), FILE_NAME.to_string()]);
    }

    #[test]
    fn rejects_malformed_lines() {
        assert!(Secrets::parse("NOEQUALS\n").is_err());
        assert!(Secrets::parse("# comment\n\nA=b\n").is_ok());
    }

    #[test]
    fn infisical_values_have_their_formats() {
        let mut s = Secrets::default();
        s.fill_missing().unwrap();
        let k = s.get("INFISICAL_ENCRYPTION_KEY").unwrap();
        assert_eq!(k.len(), 32);
        assert!(k.chars().all(|c| c.is_ascii_hexdigit()));
        let a = s.get("INFISICAL_AUTH_SECRET").unwrap();
        assert_eq!(
            base64::engine::general_purpose::STANDARD
                .decode(a)
                .unwrap()
                .len(),
            32
        );
        assert!((6..=32).contains(&s.get("INFISICAL_SETUP_TOKEN").unwrap().len()));
    }
}

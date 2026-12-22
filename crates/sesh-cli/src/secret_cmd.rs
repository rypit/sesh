//! `sesh secret list | rotate | reset-store` (specs/014 contracts/cli.md,
//! ADR 0021). No value is printed, logged or put on a command line.

use crate::config::Config;
use crate::host::compose::Compose;
use crate::host::http::Http;
use crate::secrets::{
    self, Admin, Apply, Class, Meta, RotationLock, Secret, Secrets, refuse, secret,
};
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use std::path::Path;

/// What a command needs to reach the stack.
pub struct Ctx<'a> {
    pub dir: &'a Path,
    pub compose: &'a dyn Compose,
    pub http: &'a dyn Http,
}

/// One line of `sesh secret list`.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Listed {
    pub name: String,
    pub class: &'static str,
    pub readers: Vec<String>,
    pub purpose: &'static str,
    /// How a new value is applied (`Apply::label`).
    pub apply: &'static str,
    pub last_rotated: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub where_to_change: Option<&'static str>,
}

/// The services a key's row names, with `{name}` filled from the key
/// (`AGENT_HOUSE_BOT_ROUTER_KEY` → `runtime-house-bot`).
pub fn readers_of(row: &Secret, key: &str) -> Vec<String> {
    let name = secrets::wildcard_part(row.name, key)
        .map(|n| n.to_ascii_lowercase().replace('_', "-"))
        .unwrap_or_default();
    row.readers
        .iter()
        .map(|r| r.replace("{name}", &name))
        .collect()
}

/// Every secret in the file, plus every table row it lacks (FR-014).
pub fn list(dir: &Path) -> Result<Vec<Listed>> {
    let s = Secrets::load(dir)?;
    let meta = Meta::load(dir)?.unwrap_or_default();
    let mut names: Vec<String> = s.keys().map(str::to_string).collect();
    for row in secrets::SECRETS {
        if !row.name.contains('*') && !names.iter().any(|n| n == row.name) {
            names.push(row.name.to_string());
        }
    }
    names.sort();
    Ok(names
        .into_iter()
        .filter_map(|n| {
            let row = secret(&n)?;
            Some(Listed {
                readers: readers_of(row, &n),
                class: row.class.label(),
                purpose: row.purpose,
                apply: row.apply.label(),
                last_rotated: meta.keys.get(&n).and_then(|t| t.rotated),
                where_to_change: row.where_to_change,
                name: n,
            })
        })
        .collect())
}

pub fn list_text(rows: &[Listed]) -> String {
    let mut out = format!(
        "{:<36} {:<18} {:<28} LAST ROTATED\n",
        "NAME", "CLASS", "READERS"
    );
    for r in rows {
        let readers = match (r.where_to_change, r.readers.is_empty()) {
            (Some(w), _) => format!("(change in {w})"),
            (None, true) => "(the CLI only)".into(),
            (None, false) => r.readers.join(", "),
        };
        let when = match (r.class, r.last_rotated) {
            ("keep" | "setup only", _) => "—".to_string(),
            (_, None) => "never".to_string(),
            (_, Some(t)) => crate::eval::store::utc_stamp(t),
        };
        out.push_str(&format!(
            "{:<36} {:<18} {:<28} {when}\n",
            r.name, r.class, readers
        ));
    }
    out
}

/// Who has to act after a signs-out rotation (contracts/cli.md).
fn signs_out_whom(key: &str) -> String {
    if let Some(user) = secrets::wildcard_part("NTFY_PASSWORD_*", key) {
        let u = user.to_ascii_lowercase().replace('_', "-");
        return format!("{u}'s ntfy app (they re-enter the new password: secrets.env {key})");
    }
    match key {
        "WEBUI_SECRET_KEY" => "everyone signed in to the chat".into(),
        "WEBUI_JWT_SECRET" => "chats in progress".into(),
        "INFISICAL_AUTH_SECRET" => {
            "the secret store's sessions (sesh and the gateway sign in again)".into()
        }
        _ => "current sessions".into(),
    }
}

/// The optional services no agent's features need (specs/107), as `sesh
/// up` leaves them out; none if the gateway image or the agents can't be
/// read, so every reader is waited for as before.
fn left_out(ctx: &Ctx) -> Vec<&'static str> {
    let (Ok(served), Ok(agents)) = (
        crate::gateway_image::features(ctx.compose),
        crate::agent::load(ctx.dir),
    ) else {
        return vec![];
    };
    crate::up::needed(&agents.agents, &served).1
}

fn running(ctx: &Ctx, readers: &[String]) -> Result<Vec<String>> {
    let states = ctx.compose.ps()?;
    Ok(readers
        .iter()
        .filter(|r| {
            !states
                .iter()
                .any(|s| &s.service == *r && s.state == "running")
        })
        .cloned()
        .collect())
}

fn healthy(ctx: &Ctx, service: &str) -> bool {
    ctx.compose.ps().is_ok_and(|states| {
        states.iter().any(|s| {
            s.service == service
                && s.state == "running"
                && (s.health.is_empty() || s.health == "healthy")
        })
    })
}

fn file_hash(dir: &Path) -> Result<String> {
    let text = std::fs::read(dir.join(secrets::FILE_NAME)).context("no secrets.env")?;
    Ok(sesh_core::util::sha256_hex(&text))
}

fn gateway_post(ctx: &Ctx, s: &Secrets, path: &str, body: &Value) -> Result<Value> {
    let token = s
        .get("SESH_GATEWAY_ADMIN_TOKEN")
        .context("SESH_GATEWAY_ADMIN_TOKEN missing; run `sesh init`")?;
    let r = ctx.http.post(
        &format!("{}{path}", crate::admin::admin_url()),
        Some(token),
        body,
    )?;
    if r.status != 200 {
        bail!(
            "the gateway refused ({}): {}",
            r.status,
            r.body["message"].as_str().unwrap_or("")
        );
    }
    Ok(r.body)
}

fn gateway_get(ctx: &Ctx, token: &str, path: &str) -> Result<(u16, Value)> {
    let r = ctx
        .http
        .get(&format!("{}{path}", crate::admin::admin_url()), Some(token))?;
    Ok((r.status, r.body))
}

/// Applies a new value where it lives before it is saved (research R6
/// step 4). Returns a line for the report.
fn apply(ctx: &Ctx, key: &str, row: &Secret, s: &Secrets, new: &str) -> Result<String> {
    let old = s.get(key);
    match row.apply {
        Apply::Settings | Apply::Nothing => Ok(format!("made a new {key}")),
        Apply::RouterKey => {
            // The old key leaves its alias, so `sesh up` can make the new
            // one under it; the old one keeps working until it's deleted.
            if let Some(old) = old {
                let url = crate::up::router_url(&Config::load(ctx.dir)?);
                let master = s.get("LITELLM_MASTER_KEY").unwrap_or_default();
                let alias = format!(
                    "retired-{}-{}",
                    key.to_ascii_lowercase(),
                    secrets::now_secs()
                );
                crate::up::retire_client_key(ctx.http, &url, master, old, &alias)?;
            }
            Ok(format!(
                "moved the old {key} aside; the new one is made next"
            ))
        }
        Apply::PostgresSuperuser => {
            // On stdin as a psql variable, never on a command line.
            ctx.compose.exec_sql(
                "postgres",
                &format!("\\set pw '{new}'\nALTER ROLE sesh PASSWORD :'pw';\n"),
            )?;
            Ok(format!("applied the new {key} (Postgres role sesh)"))
        }
        Apply::ServiceAdmin(Admin::OpenWebUi) => {
            let config = Config::load(ctx.dir)?;
            let email = s
                .get(secrets::WEBUI_ADMIN_EMAIL)
                .context("WEBUI_ADMIN_EMAIL missing from secrets.env")?;
            let old = old.with_context(|| {
                format!("{key} is missing, and Open WebUI needs the old one to change it; restore it from a backup")
            })?;
            crate::webui::change_admin_password(
                ctx.http,
                &crate::webui::base_url(config.ports.webui),
                email,
                old,
                new,
            )?;
            Ok(format!(
                "applied the new {key} (Open WebUI's admin account)"
            ))
        }
        Apply::ServiceAdmin(Admin::Miniflux) => {
            // The install's credential of the feature whose seam reaches
            // the service, set there by the gateway (L-OPS-013).
            let (path, what) = (
                "/credentials/news/ADMIN_PASSWORD",
                "Miniflux's admin account",
            );
            gateway_post(ctx, s, path, &json!({"value": new}))?;
            Ok(format!(
                "applied the new {key} ({what}, through the gateway)"
            ))
        }
        Apply::InfisicalClientSecret => Ok(format!("issued a new {key}")),
        Apply::WebuiChatKey => Ok(format!(
            "set the old {key} aside; Open WebUI issues the new one next, which ends the old"
        )),
    }
}

/// Checks after the readers were recreated (research R6 step 7): each is
/// healthy, the new value works and the old one is refused where that can
/// be seen. Returns report lines, or the services that aren't right.
fn check(
    ctx: &Ctx,
    key: &str,
    readers: &[String],
    old: Option<&str>,
    s: &Secrets,
) -> Result<Vec<String>> {
    let mut lines = vec![];
    let bad: Vec<&String> = readers.iter().filter(|r| !healthy(ctx, r)).collect();
    if !bad.is_empty() {
        bail!(
            "not healthy: {}",
            bad.iter()
                .map(|b| b.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    let new = s.get(key).unwrap_or_default();
    match key {
        "SESH_GATEWAY_ADMIN_TOKEN" => {
            let (ok, _) = gateway_get(ctx, new, "/secret-store")?;
            let refused = old.map(|o| gateway_get(ctx, o, "/secret-store").map(|r| r.0));
            if ok != 200 || !matches!(refused, None | Some(Ok(401))) {
                bail!("the gateway doesn't take the new admin token, or still takes the old one");
            }
            lines.push("checked gateway: takes the new admin token; the old one is refused".into());
        }
        "LITELLM_MASTER_KEY" => {
            let url = crate::up::router_url(&Config::load(ctx.dir)?);
            let status = |k: &str| {
                ctx.http
                    .get(&format!("{url}/v1/models"), Some(k))
                    .map(|r| r.status)
            };
            if status(new)? != 200 || old.is_some_and(|o| status(o).ok() == Some(200)) {
                bail!("the router doesn't take the new master key, or still takes the old one");
            }
            lines.push("checked litellm: takes the new master key; the old one is refused".into());
        }
        "INFISICAL_GATEWAY_CLIENT_SECRET" => {
            let token = s.get("SESH_GATEWAY_ADMIN_TOKEN").unwrap_or_default();
            let (_, v) = gateway_get(ctx, token, "/secret-store")?;
            if v["ok"] != true {
                bail!(
                    "the gateway can't sign in to the secret store with its new login: {}",
                    v["reason"].as_str().unwrap_or("")
                );
            }
            lines.push("checked gateway: signs in to the secret store with its new login".into());
        }
        _ if readers.iter().any(|r| r == "infisical") => {
            // The store was recreated: the gateway must still sign in.
            let token = s.get("SESH_GATEWAY_ADMIN_TOKEN").unwrap_or_default();
            let (_, v) = gateway_get(ctx, token, "/secret-store")?;
            if v["ok"] != true {
                bail!(
                    "the gateway can't sign in to the recreated secret store: {}",
                    v["reason"].as_str().unwrap_or("")
                );
            }
            lines.push("checked gateway: still signs in to the secret store".into());
            // And sesh still signs in as the admin, with its own login.
            if s.get(secrets::INFISICAL_ADMIN_CLIENT_SECRET).is_some() {
                crate::infisical::with_port(ctx.compose, || {
                    crate::infisical::admin_token(ctx.http, s)
                })?;
                lines.push("checked infisical: sesh still signs in as the admin".into());
            }
        }
        _ => {}
    }
    lines.push(format!(
        "checked {}: healthy",
        if readers.is_empty() {
            "the stack".into()
        } else {
            readers.join(", ")
        }
    ));
    Ok(lines)
}

/// Retires the old value once the new one works (research R6).
fn retire(
    ctx: &Ctx,
    key: &str,
    row: &Secret,
    old: Option<&str>,
    s: &Secrets,
) -> Result<Option<String>> {
    match row.apply {
        Apply::RouterKey => {
            let Some(old) = old else { return Ok(None) };
            let url = crate::up::router_url(&Config::load(ctx.dir)?);
            let master = s.get("LITELLM_MASTER_KEY").unwrap_or_default();
            crate::up::delete_client_key(ctx.http, &url, master, old)?;
            Ok(Some(format!("deleted the old {key} from the router")))
        }
        Apply::InfisicalClientSecret => crate::infisical::with_port(ctx.compose, || {
            let admin = crate::infisical::admin_token(ctx.http, s)?;
            let admin = admin.as_str();
            let identity = crate::infisical::gateway_identity(s)?;
            let keep = s
                .get(secrets::INFISICAL_GATEWAY_CLIENT_SECRET_ID)
                .unwrap_or_default();
            let n = crate::infisical::revoke_others(ctx.http, admin, &identity, keep)?;
            if let (Some(old), Some(id)) = (old, s.get(secrets::INFISICAL_GATEWAY_CLIENT_ID))
                && crate::infisical::login_works(ctx.http, id, old)?
            {
                bail!("the gateway's old secret-store login still works after revoking it");
            }
            Ok(Some(format!(
                "revoked the gateway's {n} old secret-store login(s); the old one is refused"
            )))
        }),
        _ => Ok(None),
    }
}

/// `sesh secret rotate <NAME> [--yes] [--resume]` (FR-009 to FR-015, FR-019).
pub fn rotate(ctx: &Ctx, key: &str, yes: bool, resume: bool) -> Result<Vec<String>> {
    let dir = ctx.dir;
    let s = Secrets::load(dir)?;
    let Some(row) = secret(key) else {
        let known: Vec<String> = list(dir)?
            .into_iter()
            .filter(|l| l.class.starts_with("rotate"))
            .map(|l| l.name)
            .collect();
        return Err(refuse(format!(
            "unknown secret {key}; known: {}",
            known.join(", ")
        )));
    };
    match row.class {
        Class::Keep => {
            return Err(refuse(format!(
                "{key} can't be rotated: it {}. A new value would make that unusable. Keep it, and keep a backup of secrets.env.",
                row.purpose
            )));
        }
        Class::SetupOnly => {
            return Err(refuse(format!(
                "{key} isn't rotated by sesh; change it in {}.",
                row.where_to_change.unwrap_or("the service")
            )));
        }
        Class::RotateSignsOut if !yes => {
            return Err(refuse(format!(
                "rotating {key} signs out {}; run again with --yes.",
                signs_out_whom(key)
            )));
        }
        _ => {}
    }
    // A new auth secret voids the setup's admin token: only safe once
    // sesh has its own admin login, which `sesh up` makes.
    if key == "INFISICAL_AUTH_SECRET" && s.get(secrets::INFISICAL_ADMIN_CLIENT_SECRET).is_none() {
        return Err(refuse(
            "INFISICAL_AUTH_SECRET can't be rotated until sesh has its own admin login for the secret store; run sesh up first",
        ));
    }
    if row.name.contains('*') && s.get(key).is_none() {
        return Err(refuse(format!("there's no {key} in secrets.env")));
    }
    // specs/107: a reader no agent's features need isn't started, so it
    // isn't waited for. A secret settings alone apply is changed for when it
    // next starts; one applied through the service can't be.
    let off = left_out(ctx);
    let all = readers_of(row, key);
    if row.apply != Apply::Settings
        && let Some(r) = all.iter().find(|r| off.contains(&r.as_str()))
    {
        return Err(refuse(format!(
            "{key} is changed through {r}, and no agent uses {r}, so its own account can't be changed; grant an agent the feature that uses it, run sesh up, then rotate"
        )));
    }
    let readers: Vec<String> = all
        .into_iter()
        .filter(|r| !off.contains(&r.as_str()))
        .collect();
    let down = running(ctx, &readers)?;
    if !down.is_empty() {
        return Err(refuse(format!(
            "{key} is read by {}, which aren't running; run sesh up first",
            down.join(", ")
        )));
    }
    let lock = RotationLock::take(dir).map_err(|e| refuse(e.to_string()))?;
    let mut report = vec![];
    if let Some(pid) = lock.took_over {
        report.push(format!("took over a stale rotation lock (pid {pid})"));
    }
    let old = s.get(key).map(str::to_string);
    let backup = if resume {
        None
    } else {
        let b = secrets::backup(dir)?;
        let shown = b.strip_prefix(dir).unwrap_or(&b).display().to_string();
        report.push(format!("backed up secrets.env to {shown}"));
        let before = file_hash(dir)?;
        // Apply first; nothing is saved until it worked.
        let (new, extra) = match row.apply {
            Apply::InfisicalClientSecret => {
                let (identity, (secret, id)) = crate::infisical::with_port(ctx.compose, || {
                    let admin = crate::infisical::admin_token(ctx.http, &s)?;
                    let identity = crate::infisical::gateway_identity(&s)?;
                    let made = crate::infisical::new_client_secret(ctx.http, &admin, &identity)?;
                    Ok((identity, made))
                })?;
                (
                    Some(secret),
                    vec![
                        (secrets::INFISICAL_GATEWAY_IDENTITY_ID, Some(identity)),
                        (secrets::INFISICAL_GATEWAY_CLIENT_SECRET_ID, id),
                    ],
                )
            }
            // A router key is made again by `sesh up`, which then
            // recreates its readers; the old one is deleted after.
            Apply::RouterKey => (None, vec![]),
            // Open WebUI issues a chat key, in `sesh up`; sesh never
            // makes one itself.
            Apply::WebuiChatKey => (None, vec![]),
            _ => (Some(secrets::new_value(key)?), vec![]),
        };
        if file_hash(dir)? != before {
            return Err(refuse(
                "secrets.env changed during the rotation; nothing was saved. Run it again.",
            ));
        }
        report.push(apply(ctx, key, row, &s, new.as_deref().unwrap_or(""))?);
        // Saved on top of the file as it is now, so an edit made meanwhile
        // isn't lost.
        let mut now = Secrets::load(dir)?;
        match &new {
            Some(v) => now.set(key, v),
            None => now.remove(key),
        }
        for (k, v) in extra {
            if let Some(v) = v {
                now.set(k, &v);
            }
        }
        now.save(dir)?;
        Some(shown)
    };
    // Recreate whatever reads it: `sesh up` changes exactly the services
    // whose settings changed (ADR 0021).
    let finish = || -> Result<Vec<String>> {
        let mut lines: Vec<String> = crate::up::run(dir, ctx.compose, ctx.http)?
            .into_iter()
            .filter(|l| l.contains("restarted") || l.contains("created") || l.contains("recreated"))
            .collect();
        if !readers.is_empty() {
            lines.push(format!("restarted {}", readers.join(", ")));
        }
        let saved = Secrets::load(dir)?;
        lines.extend(check(ctx, key, &readers, old.as_deref(), &saved)?);
        if let Some(l) = retire(ctx, key, row, old.as_deref(), &saved)? {
            lines.push(l);
        }
        Ok(lines)
    };
    match finish() {
        Ok(lines) => report.extend(lines),
        Err(e) => {
            let undo = backup
                .map(|b| format!("\nor undo with: cp {b} secrets.env && sesh up"))
                .unwrap_or_default();
            bail!(
                "{key} has the new value in secrets.env\nnot yet working: {e:#}\nfinish with: sesh secret rotate {key} --resume{undo}"
            );
        }
    }
    let mut meta = Meta::load(dir)?.unwrap_or_default();
    meta.track(&Secrets::load(dir)?);
    if let Some(t) = meta.keys.get_mut(key) {
        t.rotated = Some(secrets::now_secs());
    }
    meta.save(dir)?;
    if row.class == Class::RotateSignsOut {
        report.push(format!("signed out: {}", signs_out_whom(key)));
    }
    report.push(format!("rotated {key}"));
    drop(lock);
    Ok(report)
}

/// The Infisical setup values `reset-store` clears.
const STORE_SETUP_KEYS: [&str; 10] = [
    secrets::INFISICAL_ADMIN_TOKEN,
    secrets::INFISICAL_ADMIN_IDENTITY_ID,
    secrets::INFISICAL_ADMIN_CLIENT_ID,
    secrets::INFISICAL_ADMIN_CLIENT_SECRET,
    secrets::INFISICAL_ORG_ID,
    secrets::INFISICAL_PROJECT_ID,
    secrets::INFISICAL_GATEWAY_IDENTITY_ID,
    secrets::INFISICAL_GATEWAY_CLIENT_ID,
    secrets::INFISICAL_GATEWAY_CLIENT_SECRET,
    secrets::INFISICAL_GATEWAY_CLIENT_SECRET_ID,
];

/// `sesh secret reset-store --yes` (FR-018): a new, empty secret store.
pub fn reset_store(ctx: &Ctx, yes: bool) -> Result<Vec<String>> {
    if !yes {
        return Err(refuse(
            "this deletes every credential stored in sesh's secret store (site logins, connected accounts, features' keys); they must be connected again. Run with --yes.",
        ));
    }
    let dir = ctx.dir;
    let _lock = RotationLock::take(dir).map_err(|e| refuse(e.to_string()))?;
    let mut report = vec![];
    let b = secrets::backup(dir)?;
    report.push(format!(
        "backed up secrets.env to {}",
        b.strip_prefix(dir).unwrap_or(&b).display()
    ));
    ctx.compose
        .stop(&["gateway", "infisical", "redis-infisical"])?;
    ctx.compose.exec_sql(
        "postgres",
        "DROP DATABASE IF EXISTS infisical WITH (FORCE);\nCREATE DATABASE infisical OWNER infisical;\n",
    )?;
    ctx.compose
        .remove_volume("redis-infisical", "redis-infisical-data")?;
    report.push("deleted the secret store's database and cache".into());
    let mut s = Secrets::load(dir)?;
    for k in STORE_SETUP_KEYS {
        s.remove(k);
    }
    // An archive restored on a clean machine holds no store key (specs/073
    // US2): the empty store starts with a new one.
    let key = crate::backup::STORE_KEY;
    if s.get(key).is_none() {
        s.set(key, &secrets::new_value(key)?);
        report.push(format!("made a new {key}"));
    }
    s.save(dir)?;
    report.extend(crate::up::run(dir, ctx.compose, ctx.http)?);
    report.push(
        "connect again what was stored: a site's login with `sesh browser add_login <owner> --site <site>`, a person's account with `sesh card <feature> connect <owner>`"
            .into(),
    );
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::compose::ServiceState;
    use crate::host::fake::{FakeCompose, FakeHttp};

    fn tempdir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("sesh-secret-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        crate::init::run(
            &d,
            &crate::init::InitOptions {
                stub: true,
                ..Default::default()
            },
        )
        .unwrap();
        d
    }

    fn up_compose(services: &[&str]) -> FakeCompose {
        let f = FakeCompose::default();
        *f.services.borrow_mut() = services
            .iter()
            .map(|s| ServiceState {
                service: s.to_string(),
                state: "running".into(),
                health: "healthy".into(),
                published: vec![],
                image: String::new(),
            })
            .collect();
        f
    }

    fn none() -> FakeHttp {
        FakeHttp::new(|_, _, _| (404, json!({})))
    }

    fn refusal(e: anyhow::Error) -> String {
        e.downcast_ref::<secrets::Refusal>()
            .unwrap_or_else(|| panic!("not a refusal: {e:#}"))
            .to_string()
    }

    #[test]
    fn keep_and_setup_only_keys_are_refused_and_nothing_changes() {
        // specs/014 FR-008.
        let dir = tempdir("keep");
        let compose = up_compose(&["infisical"]);
        let ctx = Ctx {
            dir: &dir,
            compose: &compose,
            http: &none(),
        };
        let before = std::fs::read(dir.join(secrets::FILE_NAME)).unwrap();
        let m = refusal(rotate(&ctx, "INFISICAL_ENCRYPTION_KEY", true, false).unwrap_err());
        assert!(
            m.contains("can't be rotated: it encrypts every credential"),
            "{m}"
        );
        let m = refusal(rotate(&ctx, "INFISICAL_ADMIN_PASSWORD", true, false).unwrap_err());
        assert!(m.contains("change it in Infisical's settings"), "{m}");
        let m = refusal(rotate(&ctx, "NOPE", true, false).unwrap_err());
        assert!(
            m.starts_with("unknown secret NOPE; known: ") && m.contains("GATEWAY_DB_PASSWORD"),
            "{m}"
        );
        assert_eq!(std::fs::read(dir.join(secrets::FILE_NAME)).unwrap(), before);
        assert!(secrets::backups(&dir).is_empty(), "no backup for a refusal");
        assert!(compose.calls.borrow().is_empty());
    }

    #[test]
    fn signs_out_needs_yes_and_a_stopped_reader_is_refused() {
        // specs/014 FR-013, FR-019.
        let dir = tempdir("signs-out");
        let compose = up_compose(&["postgres"]);
        let ctx = Ctx {
            dir: &dir,
            compose: &compose,
            http: &none(),
        };
        let m = refusal(rotate(&ctx, "WEBUI_SECRET_KEY", false, false).unwrap_err());
        assert!(
            m.contains("signs out everyone signed in to the chat; run again with --yes"),
            "{m}"
        );
        let m = refusal(rotate(&ctx, "GATEWAY_DB_PASSWORD", false, false).unwrap_err());
        assert_eq!(
            m,
            "GATEWAY_DB_PASSWORD is read by gateway, which aren't running; run sesh up first"
        );
        assert!(
            !dir.join(secrets::LOCK_FILE).exists(),
            "refused before the lock"
        );
        let m = refusal(rotate(&ctx, "INFISICAL_AUTH_SECRET", true, false).unwrap_err());
        assert!(m.contains("until sesh has its own admin login"), "{m}");
        let m = refusal(rotate(&ctx, "NTFY_PASSWORD_ZED", true, false).unwrap_err());
        assert!(m.contains("no NTFY_PASSWORD_ZED"), "{m}");
    }

    /// specs/107 T012 (FR-010): with no agent reaching SearXNG or
    /// Miniflux, a secret only settings apply passes the readers check; one
    /// applied through the service is refused, saying why.
    #[test]
    fn a_left_out_services_secret_rotates_when_settings_apply_it() {
        let dir = tempdir("left-out");
        crate::user::add(&dir, "ana", None).unwrap();
        crate::agent::add(&dir, "a", &["memory".into()], "ana", None).unwrap();
        let compose = up_compose(&["postgres", "gateway"]);
        let ctx = Ctx {
            dir: &dir,
            compose: &compose,
            http: &none(),
        };
        let m = refusal(rotate(&ctx, "MINIFLUX_ADMIN_PASSWORD", false, false).unwrap_err());
        assert!(
            m.contains("no agent uses miniflux, so its own account can't be changed"),
            "{m}"
        );
        assert!(
            !dir.join(secrets::LOCK_FILE).exists(),
            "refused before the lock"
        );
        // Past the readers check: whatever stops it later, it isn't that
        // SearXNG doesn't run.
        if let Err(e) = rotate(&ctx, "SEARXNG_SECRET", false, false) {
            let m = format!("{e:#}");
            assert!(!m.contains("aren't running"), "{m}");
        }
    }

    #[test]
    fn the_postgres_superuser_is_changed_on_stdin_before_it_is_saved() {
        // specs/014 T014: no value on a command line.
        let dir = tempdir("pg");
        let compose = up_compose(&["postgres"]);
        let ctx = Ctx {
            dir: &dir,
            compose: &compose,
            http: &none(),
        };
        let old = Secrets::load(&dir)
            .unwrap()
            .get("POSTGRES_PASSWORD")
            .unwrap()
            .to_string();
        let s = Secrets::load(&dir).unwrap();
        let row = secret("POSTGRES_PASSWORD").unwrap();
        let line = apply(&ctx, "POSTGRES_PASSWORD", row, &s, "new-pw-value").unwrap();
        assert_eq!(
            line,
            "applied the new POSTGRES_PASSWORD (Postgres role sesh)"
        );
        let calls = compose.calls.borrow().join("\n");
        assert!(
            !calls.contains("new-pw-value") && !calls.contains(&old),
            "{calls}"
        );
        // Nothing saved by `apply` itself.
        assert_eq!(
            Secrets::load(&dir).unwrap().get("POSTGRES_PASSWORD"),
            Some(old.as_str())
        );
    }

    #[test]
    fn an_admin_password_goes_to_the_gateway_in_the_body() {
        let dir = tempdir("admin");
        let seen = std::rc::Rc::new(std::cell::RefCell::new(vec![]));
        let s2 = seen.clone();
        let http = FakeHttp::new(move |_, url, body| {
            s2.borrow_mut().push((url.to_string(), body.cloned()));
            (200, json!({"ok": true}))
        });
        let compose = up_compose(&[]);
        let ctx = Ctx {
            dir: &dir,
            compose: &compose,
            http: &http,
        };
        let s = Secrets::load(&dir).unwrap();
        let row = secret("MINIFLUX_ADMIN_PASSWORD").unwrap();
        apply(&ctx, "MINIFLUX_ADMIN_PASSWORD", row, &s, "the-new-one").unwrap();
        let seen = seen.borrow();
        assert!(
            seen[0]
                .0
                .ends_with("/admin/credentials/news/ADMIN_PASSWORD"),
            "{:?}",
            seen[0].0
        );
        assert!(!seen[0].0.contains("the-new-one"));
        assert_eq!(seen[0].1.as_ref().unwrap()["value"], "the-new-one");
    }

    #[test]
    fn list_shows_names_classes_and_times_never_values() {
        // specs/014 FR-014.
        let dir = tempdir("list");
        let rows = list(&dir).unwrap();
        let text = list_text(&rows);
        let s = Secrets::load(&dir).unwrap();
        for v in s.values() {
            // The admin's email is shown on purpose: it says where to sign in.
            if v.len() > 8 && Some(v.as_str()) != s.get(secrets::WEBUI_ADMIN_EMAIL) {
                assert!(!text.contains(&v), "a value in the listing");
            }
        }
        let row = |n: &str| rows.iter().find(|r| r.name == n).unwrap().clone();
        assert_eq!(row("INFISICAL_ENCRYPTION_KEY").class, "keep");
        assert_eq!(row("GATEWAY_DB_PASSWORD").readers, vec!["gateway"]);
        assert_eq!(row("GATEWAY_DB_PASSWORD").last_rotated, None);
        assert!(text.contains("GATEWAY_DB_PASSWORD") && text.contains("never"));
        assert!(text.contains("(change in Infisical's settings, as admin@sesh.local)"));
        let json = serde_json::to_string(&rows).unwrap();
        assert!(json.contains("\"class\":\"rotate, signs out\""));
        // The stack tests pick one rotation per way of applying a value.
        assert_eq!(row("POSTGRES_PASSWORD").apply, "postgres superuser");
        assert_eq!(row("GATEWAY_DB_PASSWORD").apply, "settings");
        assert!(json.contains("\"apply\":\"service admin: miniflux\""));
    }

    #[test]
    fn a_failure_after_saving_says_how_to_finish_or_undo() {
        // specs/014 FR-010, FR-011: backed up first, saved after applying;
        // when recreating the readers fails, the report names the way on.
        let dir = tempdir("partial");
        let old = Secrets::load(&dir)
            .unwrap()
            .get("SEARXNG_SECRET")
            .unwrap()
            .to_string();
        let compose = up_compose(&["searxng"]);
        let ctx = Ctx {
            dir: &dir,
            compose: &compose,
            http: &none(),
        };
        let e = rotate(&ctx, "SEARXNG_SECRET", false, false).unwrap_err();
        let m = format!("{e:#}");
        assert!(
            m.starts_with("SEARXNG_SECRET has the new value in secrets.env"),
            "{m}"
        );
        assert!(
            m.contains("finish with: sesh secret rotate SEARXNG_SECRET --resume"),
            "{m}"
        );
        assert!(
            m.contains("or undo with: cp backups/secrets/secrets.env."),
            "{m}"
        );
        let now = Secrets::load(&dir)
            .unwrap()
            .get("SEARXNG_SECRET")
            .unwrap()
            .to_string();
        assert_ne!(now, old, "the new value is saved");
        assert!(
            !m.contains(&now) && !m.contains(&old),
            "no value in the report"
        );
        let b = secrets::backups(&dir);
        let backed = Secrets::parse(&std::fs::read_to_string(&b[0]).unwrap()).unwrap();
        assert_eq!(
            backed.get("SEARXNG_SECRET"),
            Some(old.as_str()),
            "the backup holds the old value"
        );
        assert!(
            !dir.join(secrets::LOCK_FILE).exists(),
            "the lock is released"
        );
        // --resume repeats only the restart and the checks: no new value.
        let _ = rotate(&ctx, "SEARXNG_SECRET", false, true);
        assert_eq!(
            Secrets::load(&dir).unwrap().get("SEARXNG_SECRET"),
            Some(now.as_str())
        );
        assert_eq!(
            secrets::backups(&dir).len(),
            1,
            "no second backup on resume"
        );
    }

    #[test]
    fn readers_name_the_agent() {
        let row = secret("AGENT_HOUSE_BOT_ROUTER_KEY").unwrap();
        assert_eq!(
            readers_of(row, "AGENT_HOUSE_BOT_ROUTER_KEY"),
            vec!["runtime-house-bot"]
        );
    }

    #[test]
    fn reset_store_needs_yes_then_clears_the_store_and_its_setup() {
        // specs/014 FR-018.
        let dir = tempdir("reset");
        let mut s = Secrets::load(&dir).unwrap();
        for k in STORE_SETUP_KEYS {
            s.set(k, "x");
        }
        s.save(&dir).unwrap();
        let key = s.get(crate::backup::STORE_KEY).unwrap().to_string();
        let compose = up_compose(&[]);
        let ctx = Ctx {
            dir: &dir,
            compose: &compose,
            http: &none(),
        };
        let m = refusal(reset_store(&ctx, false).unwrap_err());
        assert!(
            m.contains("deletes every credential") && m.contains("--yes"),
            "{m}"
        );
        assert!(compose.calls.borrow().is_empty());
        // With --yes: the store is cleared; `sesh up` (here failing on the
        // fake router) sets it up again on a real stack.
        let _ = reset_store(&ctx, true);
        let calls = compose.calls.borrow().join("\n");
        let at = |c: &str| calls.find(c).unwrap_or_else(|| panic!("no {c} in {calls}"));
        assert!(at("stop gateway infisical redis-infisical") < at("sql postgres"));
        assert!(at("sql postgres") < at("remove_volume redis-infisical redis-infisical-data"));
        let s = Secrets::load(&dir).unwrap();
        for k in STORE_SETUP_KEYS {
            assert!(s.get(k).is_none(), "{k} kept");
        }
        assert!(!secrets::backups(&dir).is_empty(), "backed up first");
        assert!(
            !Meta::load(&dir)
                .unwrap()
                .unwrap()
                .keys
                .contains_key(secrets::INFISICAL_ADMIN_TOKEN),
            "removed on purpose, so the up guard doesn't stop on it"
        );
        // The store's key is kept: what's left encrypted stays readable.
        assert_eq!(s.get(crate::backup::STORE_KEY), Some(key.as_str()));
    }

    #[test]
    fn reset_store_makes_a_new_store_key_when_there_is_none() {
        // specs/073 US2: an archive restored on a clean machine holds no
        // store key, and the store starts again with a new one.
        let dir = tempdir("reset-key");
        let mut s = Secrets::load(&dir).unwrap();
        s.remove(crate::backup::STORE_KEY);
        s.save(&dir).unwrap();
        let compose = up_compose(&[]);
        // A stack with data, which the up guard protects.
        *compose.volumes.borrow_mut() = vec![crate::up::POSTGRES_VOLUME.to_string()];
        let ctx = Ctx {
            dir: &dir,
            compose: &compose,
            http: &none(),
        };
        let e = reset_store(&ctx, true)
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default();
        assert!(!e.contains("missing keys"), "the up guard stopped it: {e}");
        let key = Secrets::load(&dir)
            .unwrap()
            .get(crate::backup::STORE_KEY)
            .map(str::to_string)
            .expect("a new store key");
        assert_eq!(key.len(), 32, "16 random bytes, hex");
    }
}

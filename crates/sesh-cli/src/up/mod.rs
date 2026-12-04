//! `sesh up` and `sesh down` (contracts/cli.md of features 001 and 002).
//!
//! Order: missing passwords → postgres → the migration (the service
//! logins, their databases, the audit log, then each service database
//! handed to its login: specs/007) → each service's Redis, the alias
//! router, search, the gateway and one executor per agent → the
//! restricted router key for Open WebUI → Open WebUI. Open WebUI never
//! receives the router's master key; executors receive no secrets at all.

use crate::agent;
use crate::config::Config;
use crate::host::compose::{Compose, NetworkRemoval};
use crate::host::http::Http;
use crate::init::is_stub;
use crate::render;
use crate::secrets::{self, Secrets};
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use sesh_core::{AgentsFile, GatewaySettings};
use std::path::{Path, PathBuf};

pub(crate) mod compose;

pub use compose::*;

pub const GATEWAY_SQL: &str = include_str!("../../../../deploy/postgres/gateway.sql");
/// Run in each service database after [`GATEWAY_SQL`] (specs/007 R2).
pub const OWNERS_SQL: &str = include_str!("../../../../deploy/postgres/owners.sql");

/// Each adopted service with its own Postgres login (specs/007 R1,
/// ADR 0010): the role, which is also its database's name, and the
/// `secrets.env` key of its password. `gateway.sql` makes each one.
pub const SERVICE_DATABASES: [(&str, &str); 5] = [
    ("openwebui", "OPENWEBUI_DB_PASSWORD"),
    ("litellm", "LITELLM_DB_PASSWORD"),
    ("infisical", "INFISICAL_DB_PASSWORD"),
    ("paperless", "PAPERLESS_DB_PASSWORD"),
    ("miniflux", "MINIFLUX_DB_PASSWORD"),
];

pub fn router_url(config: &Config) -> String {
    format!("http://127.0.0.1:{}", config.ports.router)
}

/// Restarts `service` when `content` differs from what it last loaded.
fn apply_if_changed(
    compose: &dyn Compose,
    stamp: &Path,
    content: &str,
    service: &str,
    report: &mut Vec<String>,
) -> Result<bool> {
    let previous = std::fs::read_to_string(stamp).ok();
    let restarted = previous.is_some() && previous.as_deref() != Some(content);
    if restarted {
        compose.restart(service)?;
        report.push(format!("{service} config changed: restarted {service}"));
    }
    std::fs::write(stamp, content)?;
    Ok(restarted)
}

/// The migration with its passwords as psql variables, for stdin only:
/// never a command line or a file. `services` is (role, password); after
/// the migration, each role's database is handed to it.
/// sesh's own schema version, from `sesh_core` (specs/017).
pub use sesh_core::SCHEMA_VERSION;

/// Schema steps after version 1, each `deploy/postgres/steps/<n>.sql`,
/// applied in order in one transaction each.
pub const STEPS: &[(u32, &str)] = &[
    (2, include_str!("../../../../deploy/postgres/steps/2.sql")),
    (3, include_str!("../../../../deploy/postgres/steps/3.sql")),
    (4, include_str!("../../../../deploy/postgres/steps/4.sql")),
    (5, include_str!("../../../../deploy/postgres/steps/5.sql")),
    (6, include_str!("../../../../deploy/postgres/steps/6.sql")),
    (7, include_str!("../../../../deploy/postgres/steps/7.sql")),
    (8, include_str!("../../../../deploy/postgres/steps/8.sql")),
    (9, include_str!("../../../../deploy/postgres/steps/9.sql")),
    (10, include_str!("../../../../deploy/postgres/steps/10.sql")),
];

/// Gives `index_passages` its vector column at `dimensions`, or replaces
/// one of another size: its vectors are then gone, every passage waits
/// to be embedded again, and search runs on phrases and words meanwhile
/// (specs/027 research.md R10). Run on every `sesh up`; it changes
/// nothing when the size is the same.
pub fn vector_column_sql(dimensions: u32) -> String {
    format!(
        "DO $$\nDECLARE have int;\nBEGIN\n  \
         SELECT atttypmod INTO have FROM pg_attribute WHERE attrelid = 'index_passages'::regclass AND attname = 'embedding' AND NOT attisdropped;\n  \
         IF have IS DISTINCT FROM {dimensions} THEN\n    \
         ALTER TABLE index_passages DROP COLUMN IF EXISTS embedding;\n    \
         ALTER TABLE index_passages ADD COLUMN embedding vector({dimensions});\n    \
         UPDATE index_passages SET embed_model = NULL;\n    \
         CREATE INDEX index_passages_embedding ON index_passages USING hnsw (embedding vector_cosine_ops);\n  \
         END IF;\nEND $$;\n"
    )
}

/// What the gateway database says about its schema.
#[derive(Debug, PartialEq)]
pub enum Recorded {
    /// No gateway database yet: a new install.
    Fresh,
    /// A gateway database without versions: from before 017.
    Before017,
    Version(u32),
}

pub fn recorded_schema(compose: &dyn Compose) -> Result<Recorded> {
    let n = compose.exec_sql(
        "sesh",
        "SELECT count(*) FROM pg_database WHERE datname = 'gateway';",
    )?;
    if n.trim().is_empty() || n.trim() == "0" {
        return Ok(Recorded::Fresh);
    }
    let v = compose.exec_sql(
        "gateway",
        "SELECT CASE WHEN to_regclass('public.schema_version') IS NULL THEN 0 ELSE coalesce((SELECT max(version) FROM schema_version), 0) END;",
    )?;
    match v.trim().parse::<u32>() {
        Ok(0) => Ok(Recorded::Before017),
        Ok(v) => Ok(Recorded::Version(v)),
        Err(_) => bail!("can't read the stored schema version"),
    }
}

/// The schema a gateway image supports, from its `--version`.
pub fn image_schema(out: &str) -> Option<u32> {
    out.split_whitespace()
        .skip_while(|w| *w != "schema")
        .nth(1)?
        .parse()
        .ok()
}

/// The newest backup's path, for a refusal's fix.
fn newest_backup(dir: &Path) -> String {
    let mut all: Vec<String> = std::fs::read_dir(dir.join(crate::backup::DIR))
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("sesh-") && n.ends_with(".tar.gz"))
        .collect();
    all.sort();
    all.last()
        .map(|n| format!("{}/{n}", crate::backup::DIR))
        .unwrap_or_else(|| "your newest backup".into())
}

/// The migration with this install's passwords (on stdin as psql
/// variables, never on a command line); `sesh up` and `sesh restore` run it.
pub fn migration_for(secrets: &Secrets) -> Result<String> {
    let gateway_pw = secrets
        .get("GATEWAY_DB_PASSWORD")
        .context("GATEWAY_DB_PASSWORD missing; run `sesh init`")?;
    let service_pws = SERVICE_DATABASES
        .iter()
        .map(|(role, key)| {
            secrets
                .get(key)
                .map(|pw| (*role, pw))
                .with_context(|| format!("{key} missing; run `sesh init`"))
        })
        .collect::<Result<Vec<_>>>()?;
    migration_sql(gateway_pw, &service_pws)
}

pub fn migration_sql(gateway_pw: &str, services: &[(&str, &str)]) -> Result<String> {
    let mut out = String::new();
    for (name, pw) in std::iter::once(("gateway", gateway_pw)).chain(services.iter().copied()) {
        // A value that could end the psql literal or line is refused, so
        // a hand-edited secrets.env can't inject SQL.
        if pw.is_empty() || pw.contains(['\'', '\\', '\n', '\r']) {
            bail!(
                "the {name} database password in secrets.env is empty or has a quote, backslash or line break; remove it and run `sesh up` to generate a new one"
            );
        }
        out.push_str(&format!("\\set {name}_pw '{pw}'\n"));
    }
    out.push_str(GATEWAY_SQL);
    for (role, _) in services {
        out.push_str(&format!("\\c {role}\n{OWNERS_SQL}"));
    }
    Ok(out)
}

/// Runs `sesh up`; returns lines to print. The stages, in order:
/// preflight, files, databases, services, router keys, agent runtimes,
/// then Open WebUI and the clean-up of old networks.
pub fn run(dir: &Path, compose: &dyn Compose, http: &dyn Http) -> Result<Vec<String>> {
    require_inference(&Config::load(dir)?)?;
    let mut stages = Stages::default();
    let mut up = Up::preflight(dir, compose, http)?;
    let files = up.write_files()?;
    stages.done("files");
    up.databases()?;
    stages.done("databases");
    let gateway_restarted = up.services(&files)?;
    stages.done("services");
    up.router_keys()?;
    stages.done("router-keys");
    up.agent_runtimes(gateway_restarted)?;
    stages.done("agent-runtimes");
    let report = up.finish()?;
    stages.done("open-webui");
    stages.write();
    Ok(report)
}

/// Where `sesh up` writes how long each of its stages took, when this
/// names a file: a line per run, appended. For measuring (CI adds it to
/// a job's summary); it holds stage names and seconds, nothing else.
pub const TIMINGS_ENV: &str = "SESH_UP_TIMINGS";

#[derive(Default)]
struct Stages {
    last: Option<std::time::Instant>,
    took: Vec<(&'static str, f32)>,
}

impl Stages {
    fn done(&mut self, stage: &'static str) {
        let now = std::time::Instant::now();
        let since = self.last.replace(now).unwrap_or(now);
        self.took.push((stage, (now - since).as_secs_f32()));
    }

    fn line(&self) -> String {
        let total: f32 = self.took.iter().map(|t| t.1).sum();
        let parts: Vec<String> = self
            .took
            .iter()
            .map(|(s, t)| format!("{s} {t:.1}"))
            .collect();
        format!("total {total:.1} | {}\n", parts.join(" | "))
    }

    fn write(&self) {
        use std::io::Write;
        let Ok(path) = std::env::var(TIMINGS_ENV) else {
            return;
        };
        // Best effort: a measurement never fails `sesh up`.
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            let _ = f.write_all(self.line().as_bytes());
        }
    }
}

/// specs/037 d28: every image the Compose files pin for a component in
/// `MINIMUM_VERSIONS` is at or above its minimum.
pub fn require_minimum_versions(files: &[PathBuf]) -> Result<()> {
    let texts = files
        .iter()
        .map(std::fs::read_to_string)
        .collect::<std::io::Result<Vec<String>>>()?;
    let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
    crate::minimum_versions::require_pins(&texts)
}

/// specs/029 FR-004: an install without its whole inference
/// configuration doesn't start. Checked before anything is started,
/// stopped or written; the message holds the lines to add.
pub fn require_inference(config: &Config) -> Result<()> {
    let missing = config.missing_inference();
    if missing.is_empty() {
        return Ok(());
    }
    let list: Vec<&str> = missing.iter().map(|m| m.what).collect();
    bail!(
        "sesh.toml lacks part of the inference configuration ({}); nothing was started or changed. Add these lines to sesh.toml, then run `sesh up` again:\n\n{}",
        list.join(", "),
        crate::config::missing_toml(&missing)
    );
}

/// Postgres's data volume in `deploy/compose.yaml`: when it exists, the
/// stack has data (specs/014 data-model.md).
pub const POSTGRES_VOLUME: &str = "postgres-data";

/// One `sesh up` run's state, passed from stage to stage.
struct Up<'a> {
    dir: &'a Path,
    compose: &'a dyn Compose,
    http: &'a dyn Http,
    config: Config,
    secrets: Secrets,
    agents: AgentsFile,
    /// Agents moved from an older runtime this run (specs/019 FR-014).
    moved: Vec<String>,
    report: Vec<String>,
}

/// What the files stage wrote that later stages compare or restart for.
struct Written {
    litellm: String,
    gateway_toml: String,
    ntfy_changed: bool,
}

impl<'a> Up<'a> {
    /// The config and secrets, any missing passwords made, and the
    /// agents checked.
    fn preflight(dir: &'a Path, compose: &'a dyn Compose, http: &'a dyn Http) -> Result<Self> {
        let config = Config::load(dir)?;
        let mut secrets = Secrets::load(dir)?;
        let (Some(_), Some(_)) = (
            secrets.get("LITELLM_MASTER_KEY"),
            secrets.get("GATEWAY_DB_PASSWORD"),
        ) else {
            bail!("secrets.env is incomplete; run `sesh init`");
        };
        let mut report = Vec::new();
        // A key this stack already uses is never made again (specs/014
        // FR-007, ADR 0021): the guard refuses before anything changes.
        let has_data = secrets.get(secrets::INFISICAL_ORG_ID).is_some()
            || compose.volume_exists(POSTGRES_VOLUME)?;
        report.extend(secrets::guard(dir, &mut secrets, has_data)?);
        // An install from before a feature lacks that feature's passwords
        // (specs/007 FR-007): make them, so upgrading is `sesh up` alone.
        let made = secrets.fill_missing()?;
        if !made.is_empty() || !report.is_empty() {
            secrets.save(dir)?;
            report.extend(made.iter().map(|k| format!("generated {k}")));
        }
        if made.contains(&crate::ntfy::OPERATOR_PASSWORD) {
            report.push(crate::ntfy::operator_hint(
                &config.gateway.audit.operator_topic,
            ));
        }
        // specs/016 FR-008: every agent is a user's. An agent from before
        // (a Household agent) stops `sesh up` before anything changes.
        let ownerless = agent::ownerless(dir)?;
        if !ownerless.is_empty() {
            bail!("{}", ownerless.join("\n"));
        }
        let moved = agent::move_to_current_runtime(dir)?;
        let agents = agent::load(dir)?;
        Ok(Up {
            dir,
            compose,
            http,
            config,
            secrets,
            agents,
            moved,
            report,
        })
    }

    /// The router's config, the Compose files, the gateway's settings and
    /// the approval channels' config.
    fn write_files(&mut self) -> Result<Written> {
        let dir = self.dir;
        let stack = crate::inference_stack::selected(&self.config)?;
        let litellm = render::litellm_config_with(&self.config, &stack);
        std::fs::write(dir.join(render::FILE_NAME), &litellm)?;
        // The constitution's pinned minimum versions (specs/037 d28): the
        // Compose files just written, before anything starts.
        require_minimum_versions(&write_compose_files(dir, &self.config)?)?;
        // The approval channels (specs/004 R3, specs/005 R2, specs/016):
        // each user's own topic, read only by them.
        let users = crate::user::load(dir)?;
        let mut topics = vec![];
        let mut readers = vec![];
        for u in &users.users {
            topics.push(u.topic.clone());
            readers.push(crate::ntfy::Reader {
                user: crate::ntfy::reader_name(&u.name),
                password: self
                    .secrets
                    .get(&crate::user::password_key(&u.name))
                    .with_context(|| {
                        format!("no ntfy password for {}; run `sesh user add` again", u.name)
                    })?
                    .to_string(),
                topics: vec![u.topic.clone()],
            });
        }
        // The operator's refusal alerts (specs/020 R5): its own topic,
        // read only by its own account.
        let operator_topic = self.config.gateway.audit.operator_topic.clone();
        topics.push(operator_topic.clone());
        readers.push(crate::ntfy::Reader {
            user: crate::ntfy::OPERATOR_READER.into(),
            password: self
                .secrets
                .get(crate::ntfy::OPERATOR_PASSWORD)
                .context("NTFY_OPERATOR_PASSWORD missing; run `sesh up` again")?
                .to_string(),
            topics: vec![operator_topic],
        });
        let ntfy_changed = crate::ntfy::write_config(
            &dir.join("compose"),
            &topics,
            self.secrets
                .get("NTFY_GATEWAY_PASSWORD")
                .context("NTFY_GATEWAY_PASSWORD missing; run `sesh init`")?,
            &readers,
            &crate::ntfy::Urls {
                base: &self.config.ntfy.base_url,
                // A stub stack never reaches the public ntfy server.
                upstream: if is_stub(&self.config) {
                    ""
                } else {
                    &self.config.ntfy.upstream_base_url
                },
            },
        )?;
        let gateway_toml = std::fs::read_to_string(agent::gateway_dir(dir).join("gateway.toml"))?;
        Ok(Written {
            litellm,
            gateway_toml,
            ntfy_changed,
        })
    }

    /// Postgres, the migration and its login rules, before any service
    /// that uses it starts.
    fn databases(&mut self) -> Result<()> {
        let compose = self.compose;
        compose.up(&["postgres"])?;
        self.schema()?;
        // Each database login only from its own network's range, before any
        // service starts (specs/008 research.md R10). Fails closed.
        let hba = self.dir.join(crate::pg_hba::DIR).join(crate::pg_hba::FILE);
        let rules = crate::pg_hba::render(&|n| compose.network_subnets(n))?;
        if std::fs::read_to_string(&hba).ok().as_deref() != Some(rules.as_str()) {
            write_readable(&hba, &rules)?;
            compose.exec_sql("sesh", "SELECT pg_reload_conf();")?;
            self.report.push(
                "database login rules updated (each login accepted only from its own network)"
                    .into(),
            );
        }
        Ok(())
    }

    /// The schema version (specs/017 research.md R6): a backup before any
    /// step, the steps in order, then the idempotent migration; refuses
    /// stored data newer than this sesh, and a gateway image older than it.
    fn schema(&mut self) -> Result<()> {
        let compose = self.compose;
        let have = SCHEMA_VERSION;
        let recorded = recorded_schema(compose)?;
        let stored = match recorded {
            Recorded::Fresh => None,
            Recorded::Before017 => Some(0),
            Recorded::Version(v) => Some(v),
        };
        if let Some(v) = stored
            && v > have
        {
            return Err(secrets::refuse(format!(
                "the stored data is schema {v}, newer than this sesh (schema {have}): install the newer sesh, or restore {}",
                newest_backup(self.dir)
            )));
        }
        // The gateway image must read what's stored, before it starts.
        let image =
            std::env::var("SESH_GATEWAY_IMAGE").unwrap_or_else(|_| "sesh-gateway:dev".into());
        if let Ok(out) = compose.image_output(&image, &["--version"])
            && let Some(img) = image_schema(&out)
            && img < have.max(stored.unwrap_or(0))
        {
            return Err(secrets::refuse(format!(
                "the gateway image supports schema {img}, but this sesh needs schema {}: use the matching image ({image} built from this checkout), or restore {}",
                have.max(stored.unwrap_or(0)),
                newest_backup(self.dir)
            )));
        }
        let steps_due = stored.is_some_and(|v| v < have);
        if steps_due {
            let w = crate::backup::backup_unlocked(self.dir, compose, crate::backup::PRE_UPGRADE)?;
            self.report.push(format!(
                "backed up to {} before upgrading the schema",
                w.path.strip_prefix(self.dir).unwrap_or(&w.path).display()
            ));
        }
        // Steps from the recorded version up; a stack from before 017 is
        // recorded at version 1, which `gateway.sql` itself makes.
        if let Some(v) = stored.filter(|v| *v >= 1) {
            for n in v + 1..=have {
                let sql = STEPS
                    .iter()
                    .find(|(k, _)| *k == n)
                    .map(|(_, s)| *s)
                    .with_context(|| format!("schema step {n} is missing from this build"))?;
                compose.exec_sql(
                    "gateway",
                    &format!(
                        "BEGIN;\n{sql}\nINSERT INTO schema_version (version, sesh) VALUES ({n}, '{}') ON CONFLICT DO NOTHING;\nCOMMIT;\n",
                        sesh_core::VERSION
                    ),
                )?;
                self.report.push(format!("schema {} → {n}", n - 1));
            }
        }
        compose.exec_sql("sesh", &migration_for(&self.secrets)?)?;
        // The index's vector column, at the embedding model's size
        // (specs/027): the schema itself names none.
        if let Some(n) = compose::effective_gateway(&self.config).search.dimensions {
            compose.exec_sql("gateway", &vector_column_sql(n))?;
        }
        if stored != Some(have) {
            compose.exec_sql(
                "gateway",
                &format!(
                    "INSERT INTO schema_version (version, sesh) VALUES ({have}, '{}') ON CONFLICT DO NOTHING;",
                    sesh_core::VERSION
                ),
            )?;
            if stored.is_none() {
                self.report.push(format!("schema {have} recorded"));
            } else if stored == Some(0) {
                self.report.push(format!(
                    "schema {have} recorded for a stack from before versions"
                ));
            }
        }
        Ok(())
    }

    /// Every service but the agent runtimes and Open WebUI, then the
    /// secret store's bootstrap and the restarts a changed config needs.
    /// Returns whether the gateway restarted.
    fn services(&mut self, files: &Written) -> Result<bool> {
        let (dir, compose) = (self.dir, self.compose);
        let executors: Vec<String> = self
            .agents
            .agents
            .iter()
            .map(|a| format!("executor-{}", a.name))
            .collect();
        let mut base: Vec<&str> = vec![
            "redis-openwebui",
            "redis-infisical",
            "redis-paperless",
            "litellm",
            "searxng",
            "infisical",
            "ntfy",
            "paperless",
            "miniflux",
        ];
        base.extend(executors.iter().map(String::as_str));
        // A first start: the gateway's login to the secret store and its
        // router key reach it only in its environment, and neither exists
        // yet. It is held back until both do, so it starts once, with
        // them, instead of starting without and being restarted for each.
        // A gateway that already runs (an install from before either) is
        // restarted as before.
        let hold_gateway = (self
            .secrets
            .get(secrets::INFISICAL_GATEWAY_CLIENT_SECRET)
            .is_none()
            || self.secrets.get(secrets::GATEWAY_ROUTER_KEY).is_none())
            && !compose.ps()?.iter().any(|s| s.service == "gateway");
        // The gateway, and what waits for it.
        let mut with_gateway: Vec<&str> = vec!["gateway"];
        // Each agent's browser (specs/010); Compose starts it once the
        // gateway, its only network peer, is healthy.
        let browsers: Vec<String> = self
            .agents
            .agents
            .iter()
            .filter(|a| a.connectors.iter().any(|c| c == "browser"))
            .map(|a| format!("browser-{}", a.name))
            .collect();
        with_gateway.extend(browsers.iter().map(String::as_str));
        if !hold_gateway {
            base.extend(with_gateway.iter().copied());
        }
        if is_stub(&self.config) {
            base.push("stub-llm");
            // Say what stub mode relaxes, so it's never a surprise
            // (specs/013 research.md R8).
            self.report.push(if compose::strict() {
                "stub mode, strict: no testing relaxations".to_string()
            } else {
                let names: Vec<&str> = TEST_RELAXATIONS.iter().map(|(n, _, _)| *n).collect();
                format!(
                    "stub mode, with testing relaxations ({}); SESH_STUB_STRICT=1 leaves them off",
                    names.join(", ")
                )
            });
        }
        // The test-only inference stack (specs/025).
        let stack = crate::inference_stack::selected(&self.config)?;
        if !stack.is_empty() {
            base.push(crate::inference_stack::SERVICE);
            let aliases: Vec<&str> = stack.iter().map(|m| m.alias).collect();
            self.report.push(format!(
                "the test-only inference stack serves {} ({})",
                aliases.join(", "),
                crate::inference_stack::ENV
            ));
        }
        if has_zim_files(dir) {
            base.push("kiwix");
        }
        // Everything is set going at once, and Open WebUI with it as soon
        // as its router key exists: it takes half a minute to start, and
        // used to spend it after everything else was up. It is waited
        // for, and told who sees which agent, last (`finish`).
        compose.start(&base)?;
        if self.secrets.get(secrets::WEBUI_ROUTER_KEY).is_none() {
            // A first start: the key is made once the router answers.
            compose.up(&["litellm"])?;
            self.webui_router_key()?;
        }
        compose.start(&["open-webui"])?;
        compose.up(&base)?;
        let cdir = dir.join("compose");
        // The secret store: bootstrap once, then the gateway restarts with its
        // own credentials (specs/004 research.md R5).
        let mut gateway_restarted = false;
        // Each value is saved as it arrives, so a failed step resumes
        // (specs/014 FR-001).
        let hint = secrets::backup_hint(dir, secrets::INFISICAL_ADMIN_TOKEN);
        if crate::infisical::ensure(self.http, &mut self.secrets, &hint, &mut |s| s.save(dir))? {
            if !hold_gateway {
                compose.restart("gateway")?;
                gateway_restarted = true;
            }
            self.report
                .push("set up the secret store; only the gateway can read it".into());
        }
        if hold_gateway {
            self.gateway_router_key()?;
            compose.up(&with_gateway)?;
        }
        // sesh's own admin login (specs/014), so admin access survives a
        // new INFISICAL_AUTH_SECRET; made once, while the setup's token works.
        match crate::infisical::ensure_admin_login(self.http, &mut self.secrets, &mut |s| s.save(dir)) {
            Ok(true) => self
                .report
                .push("gave sesh its own admin login for the secret store".into()),
            Ok(false) => {}
            // Not fatal: only INFISICAL_AUTH_SECRET's rotation needs it,
            // and that refuses without it.
            Err(e) => self.report.push(format!(
                "warning: couldn't give sesh its own admin login for the secret store ({e:#}); INFISICAL_AUTH_SECRET can't be rotated until it has one"
            )),
        }
        if files.ntfy_changed && cdir.join("gateway.applied").exists() {
            compose.restart("ntfy")?;
            self.report
                .push("approval channel config changed: restarted ntfy".into());
        }
        apply_if_changed(
            compose,
            &cdir.join("litellm.applied"),
            &files.litellm,
            "litellm",
            &mut self.report,
        )?;
        gateway_restarted |= apply_if_changed(
            compose,
            &cdir.join("gateway.applied"),
            &files.gateway_toml,
            "gateway",
            &mut self.report,
        )?;
        Ok(gateway_restarted)
    }

    /// The aliases a client key may use, the router's URL and its master key.
    fn router(&self) -> (Vec<String>, String, String) {
        (
            // Chat aliases only: the `sesh-` ones are the gateway's own
            // (specs/026 research R2).
            self.config.chat_aliases(),
            router_url(&self.config),
            self.secrets
                .get("LITELLM_MASTER_KEY")
                .unwrap_or_default()
                .to_string(),
        )
    }

    /// Open WebUI's key, and the one `sesh eval` uses (specs/003 research
    /// R9): both limited to the aliases, never printed. And the gateway's
    /// own, for its model channel (specs/026): limited to the `sesh-`
    /// aliases, which no other key reaches.
    fn router_keys(&mut self) -> Result<()> {
        let (aliases, _, _) = self.router();
        let aliases: Vec<&str> = aliases.iter().map(String::as_str).collect();
        if self.gateway_router_key()? {
            // The key reaches the gateway through its environment.
            self.compose.up(&["gateway"])?;
        }
        // Open WebUI's was made before it started, on a first start; here
        // it is brought in step with the aliases.
        self.client_key(
            secrets::WEBUI_ROUTER_KEY,
            "open-webui",
            "Open WebUI's",
            &aliases,
        )?;
        self.client_key(
            secrets::EVAL_ROUTER_KEY,
            "sesh-eval",
            "the eval's",
            &aliases,
        )?;
        Ok(())
    }

    /// A client's router key, limited to the chat aliases: made if
    /// missing, else brought in step with them.
    fn client_key(&mut self, name: &str, label: &str, who: &str, aliases: &[&str]) -> Result<()> {
        let (_, url, master) = self.router();
        match self.secrets.get(name) {
            None => {
                let key = create_client_key(self.http, &url, &master, label, aliases)?;
                self.secrets.set(name, &key);
                self.secrets.save(self.dir)?;
                self.report
                    .push(format!("created {who} router key (limited to the aliases)"));
            }
            Some(key) => {
                let key = key.to_string();
                update_client_key(self.http, &url, &master, &key, aliases)?;
            }
        }
        Ok(())
    }

    /// Open WebUI's router key, made before Open WebUI starts.
    fn webui_router_key(&mut self) -> Result<()> {
        let (aliases, _, _) = self.router();
        let aliases: Vec<&str> = aliases.iter().map(String::as_str).collect();
        self.client_key(
            secrets::WEBUI_ROUTER_KEY,
            "open-webui",
            "Open WebUI's",
            &aliases,
        )
    }

    /// The gateway's own router key, for its model channel (specs/026):
    /// made if missing, else brought in step with its aliases. Whether it
    /// was made now (the gateway then needs it in its environment).
    fn gateway_router_key(&mut self) -> Result<bool> {
        let (_, url, master) = self.router();
        let channel = compose::channel_aliases(&self.config)?;
        let channel: Vec<&str> = channel.iter().map(String::as_str).collect();
        match self.secrets.get(secrets::GATEWAY_ROUTER_KEY) {
            None => {
                let key = create_client_key(self.http, &url, &master, "sesh-gateway", &channel)?;
                self.secrets.set(secrets::GATEWAY_ROUTER_KEY, &key);
                self.secrets.save(self.dir)?;
                self.report.push(
                    "created the gateway's router key (limited to its own sesh- aliases)".into(),
                );
                Ok(true)
            }
            Some(key) => {
                let key = key.to_string();
                update_client_key(self.http, &url, &master, &key, &channel)?;
                Ok(false)
            }
        }
    }

    /// Agent runtimes (specs/009): each its own router key, then its
    /// files, then the container, before Open WebUI lists it.
    fn agent_runtimes(&mut self, gateway_restarted: bool) -> Result<()> {
        let (dir, compose, http) = (self.dir, self.compose, self.http);
        let (aliases, url, master) = self.router();
        let aliases: Vec<&str> = aliases.iter().map(String::as_str).collect();
        let runtimes: Vec<sesh_core::Agent> = self
            .agents
            .agents
            .iter()
            .filter(|a| a.runtime.is_some())
            .cloned()
            .collect();
        for a in &runtimes {
            let name = secrets::agent_key(&a.name, secrets::ROUTER_KEY);
            match self.secrets.get(&name) {
                None => {
                    let key = create_client_key(
                        http,
                        &url,
                        &master,
                        &format!("agent-{}", a.name),
                        &aliases,
                    )?;
                    self.secrets.set(&name, &key);
                    self.secrets.save(dir)?;
                    self.report.push(format!(
                        "created {}'s router key (limited to the aliases)",
                        a.name
                    ));
                }
                Some(key) => update_client_key(http, &url, &master, key, &aliases)?,
            }
        }
        // A removed agent's router key (its API key went with `sesh agent remove`).
        let keep: Vec<String> = runtimes
            .iter()
            .map(|a| secrets::agent_key(&a.name, secrets::ROUTER_KEY))
            .collect();
        for (k, v) in self.secrets.agent_router_keys() {
            if !keep.contains(&k) {
                delete_client_key(http, &url, &master, &v)?;
                self.secrets.remove(&k);
                self.secrets.save(dir)?;
                self.report.push(format!(
                    "removed {}'s router key",
                    k.trim_start_matches("AGENT_")
                        .trim_end_matches("_ROUTER_KEY")
                        .to_ascii_lowercase()
                        .replace('_', "-")
                ));
            }
        }
        write_runtime_files(dir, &self.agents)?;
        if !runtimes.is_empty() {
            let svcs: Vec<String> = runtimes
                .iter()
                .map(|a| crate::runtime::service(&a.name))
                .collect();
            compose.up(&svcs.iter().map(String::as_str).collect::<Vec<_>>())?;
            // A runtime's MCP connection to the gateway doesn't outlive
            // the gateway, so a restarted gateway restarts the runtimes.
            if gateway_restarted {
                for s in &svcs {
                    compose.restart(s)?;
                }
            }
            for a in &runtimes {
                self.report.push(format!(
                    "agent {} is up ({}, tools: the gateway's only)",
                    a.name,
                    a.runtime.as_deref().unwrap_or_default()
                ));
            }
        }
        self.remove_old_runtimes()?;
        Ok(())
    }

    /// specs/019 FR-014: once the moved agents run on the current runtime
    /// (Compose removed the old containers as orphans), their old data
    /// volumes go, after a backup that still holds them.
    fn remove_old_runtimes(&mut self) -> Result<()> {
        if self.moved.is_empty() {
            return Ok(());
        }
        let volumes = self.compose.project_volumes()?;
        let old: Vec<(String, Vec<String>)> = self
            .moved
            .iter()
            .map(|a| (a.clone(), agent::old_runtime_volumes(a, &volumes)))
            .collect();
        if old.iter().any(|(_, v)| !v.is_empty()) {
            let w =
                crate::backup::backup_unlocked(self.dir, self.compose, crate::backup::PRE_UPGRADE)?;
            self.report.push(format!(
                "backed up to {} before removing the old runtimes' data",
                w.path.strip_prefix(self.dir).unwrap_or(&w.path).display()
            ));
        }
        for (a, vols) in old {
            for v in &vols {
                self.compose.remove_project_volume(v)?;
            }
            self.report.push(match vols.as_slice() {
                [] => format!("agent {a} moved to the {} runtime", crate::runtime::NAME),
                _ => format!(
                    "agent {a} moved to the {} runtime (its old runtime's data volume {} was removed after the backup)",
                    crate::runtime::NAME,
                    vols.join(", ")
                ),
            });
        }
        Ok(())
    }

    /// Makes sure each linked person who owns an agent with a runtime has
    /// a chat key Open WebUI accepts (specs/022 contracts/webui-chats.md).
    /// A key is issued only when there is none, or Open WebUI refuses the
    /// one there is; never because Open WebUI couldn't be asked. Returns
    /// whether any was issued. No key is ever in the report.
    fn chat_keys(
        &mut self,
        users: &sesh_core::UsersFile,
        admin: &(String, String),
    ) -> Result<bool> {
        let base = crate::webui::base_url(self.config.ports.webui);
        let owners: std::collections::BTreeSet<&str> = self
            .agents
            .agents
            .iter()
            .filter(|a| a.runtime.is_some())
            .map(|a| a.owner.as_str())
            .collect();
        let mut token: Option<String> = None;
        let mut issued = false;
        for u in &users.users {
            let Some(id) = u
                .webui_id
                .as_deref()
                .filter(|_| owners.contains(u.name.as_str()))
            else {
                continue;
            };
            let key = secrets::chat_key(&u.name);
            if let Some(k) = self.secrets.get(&key) {
                match crate::webui::chat_key_works(self.http, &base, k) {
                    Ok(true) => continue,
                    Ok(false) => {}
                    Err(e) => {
                        self.report.push(format!(
                            "warning: couldn't check {}'s Open WebUI chat key ({e}); left as it is",
                            u.name
                        ));
                        continue;
                    }
                }
            }
            if token.is_none() {
                token = Some(crate::webui::sign_in(self.http, &base, &admin.0, &admin.1)?);
            }
            match crate::webui::issue_chat_key(self.http, &base, token.as_deref().unwrap_or(""), id) {
                Ok(new) => {
                    self.secrets.set(&key, &new);
                    issued = true;
                    self.report.push(format!(
                        "issued an Open WebUI chat key for {} (scheduled results post to their chats)",
                        u.name
                    ));
                }
                Err(e) => self.report.push(format!(
                    "warning: no Open WebUI chat key for {}: {e}; schedules can't post to their chats",
                    u.name
                )),
            }
        }
        if issued {
            self.secrets.save(self.dir)?;
        }
        Ok(issued)
    }

    /// Open WebUI, then the networks Compose no longer declares.
    fn finish(mut self) -> Result<Vec<String>> {
        let compose = self.compose;
        compose.up(&["open-webui"])?;
        // specs/016 R6: link users to their accounts, and show each agent to
        // its owner only. The gateway reads the links from users.toml.
        let mut users = crate::user::load(self.dir)?;
        let admin = (
            self.secrets
                .get(secrets::WEBUI_ADMIN_EMAIL)
                .context("WEBUI_ADMIN_EMAIL missing; run `sesh init`")?
                .to_string(),
            self.secrets
                .get("WEBUI_ADMIN_PASSWORD")
                .context("WEBUI_ADMIN_PASSWORD missing; run `sesh init`")?
                .to_string(),
        );
        // Open WebUI limits sign-ins, so a burst of `sesh up` (rotations)
        // reuses a recent sync of the same users and agents.
        let stamp = self.dir.join(crate::webui::SYNC_STAMP);
        let now = secrets::now_secs();
        if !crate::webui::recently_synced(
            &stamp,
            &crate::webui::sync_fingerprint(&users, &self.agents),
            now,
        ) {
            let (changed, lines) = crate::webui::sync(
                self.http,
                &crate::webui::base_url(self.config.ports.webui),
                (&admin.0, &admin.1),
                &mut users,
                &self.agents,
            )
            .context("couldn't set up who sees which agent in Open WebUI")?;
            if changed {
                users.save(&agent::gateway_dir(self.dir))?;
            }
            crate::webui::record_sync(
                &stamp,
                &crate::webui::sync_fingerprint(&users, &self.agents),
                now,
            )?;
            self.report.extend(lines);
        }
        // specs/022 (ADR 0029): a chat key for each linked person whose
        // agent has a runtime. A new key reaches the gateway only in its
        // environment, so the gateway is recreated, and with it the
        // runtimes' connections to it.
        if self.chat_keys(&users, &admin)? {
            compose.up(&["gateway"])?;
            for a in self.agents.agents.iter().filter(|a| a.runtime.is_some()) {
                compose.restart(&crate::runtime::service(&a.name))?;
            }
        }
        // A removed agent's networks: Compose doesn't remove a network it no
        // longer declares.
        let wanted: Vec<String> = self
            .agents
            .agents
            .iter()
            .filter(|a| a.runtime.is_some())
            .flat_map(|a| crate::runtime::networks(&a.name))
            .collect();
        for n in compose.project_networks()? {
            if n.starts_with("agent-") && !wanted.contains(&n) {
                compose.remove_network_if_unused(&n)?;
            }
        }
        // The pre-008 shared network: Compose doesn't remove a network it no
        // longer declares (specs/008 research.md R4).
        match compose.remove_network_if_unused("default")? {
            NetworkRemoval::Removed => self
                .report
                .push("removed the old shared network sesh_default (specs/008)".into()),
            NetworkRemoval::InUse(users) => self.report.push(format!(
                "warning: sesh_default is still used by {}; `sesh doctor` will fail until they're recreated",
                users.join(", ")
            )),
            NetworkRemoval::Absent => {}
        }
        self.report.push(format!(
            "stack is up: Open WebUI on http://127.0.0.1:{}, router on {}, gateway on http://127.0.0.1:7000/mcp ({} agents)",
            self.config.ports.webui,
            router_url(&self.config),
            self.agents.agents.len()
        ));
        Ok(self.report)
    }
}

pub fn down(compose: &dyn Compose) -> Result<()> {
    compose.down(false)
}

fn create_client_key(
    http: &dyn Http,
    url: &str,
    master: &str,
    alias: &str,
    models: &[&str],
) -> Result<String> {
    let body = json!({"key_alias": alias, "models": models});
    let r = http
        .post(&format!("{url}/key/generate"), Some(master), &body)
        .context("can't reach the router to create a key")?;
    if r.status != 200 {
        bail!("router refused to create a key ({}): {}", r.status, r.body);
    }
    r.body
        .get("key")
        .and_then(Value::as_str)
        .map(str::to_string)
        .context("router's key response had no key")
}

/// Moves a key off its alias, so a new key can take it (aliases are
/// unique on the router); the key keeps working until it's deleted
/// (specs/014: a router key's rotation).
pub(crate) fn retire_client_key(
    http: &dyn Http,
    url: &str,
    master: &str,
    key: &str,
    alias: &str,
) -> Result<()> {
    let r = http.post(
        &format!("{url}/key/update"),
        Some(master),
        &json!({"key": key, "key_alias": alias}),
    )?;
    if r.status != 200 {
        bail!("router refused to rename a key ({}): {}", r.status, r.body);
    }
    Ok(())
}

pub(crate) fn delete_client_key(http: &dyn Http, url: &str, master: &str, key: &str) -> Result<()> {
    let r = http.post(
        &format!("{url}/key/delete"),
        Some(master),
        &json!({"keys": [key]}),
    )?;
    // Already gone is fine: the key no longer works either way.
    if r.status != 200 && r.status != 404 {
        bail!("router refused to delete a key ({}): {}", r.status, r.body);
    }
    Ok(())
}

fn update_client_key(
    http: &dyn Http,
    url: &str,
    master: &str,
    key: &str,
    models: &[&str],
) -> Result<()> {
    let r = http.post(
        &format!("{url}/key/update"),
        Some(master),
        &json!({"key": key, "models": models}),
    )?;
    if r.status != 200 {
        bail!(
            "router refused to update the client key ({}): {}",
            r.status,
            r.body
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn passwords() -> Vec<(&'static str, String)> {
        SERVICE_DATABASES
            .iter()
            .enumerate()
            .map(|(i, (role, _))| (*role, format!("pw-{role}-{i}")))
            .collect()
    }

    #[test]
    fn an_install_without_its_inference_configuration_doesnt_start() {
        // specs/029 US2: an install from before names only a chat model.
        let dir = ready("incomplete");
        let mut c = Config::load(&dir).unwrap();
        c.inference.base_url = "http://srv:8080/v1".into();
        c.save(&dir).unwrap();
        let before = std::fs::read_to_string(dir.join(crate::config::FILE_NAME)).unwrap();
        let compose = fake();
        let e = run(&dir, &compose, &router()).unwrap_err().to_string();
        assert!(e.contains("nothing was started or changed"), "{e}");
        for line in [
            "[aliases]\nsesh-embed = ",
            "sesh-rerank = ",
            "[context]\nagent-main = ",
            "[gateway.search]\ndimensions = ",
        ] {
            assert!(e.contains(line), "{line}: {e}");
        }
        // Before the first Compose or database call, and nothing written.
        assert!(
            compose.calls.borrow().is_empty(),
            "{:?}",
            compose.calls.borrow()
        );
        assert_eq!(
            std::fs::read_to_string(dir.join(crate::config::FILE_NAME)).unwrap(),
            before
        );
        // Complete, it proceeds, and the gateway is told each limit.
        Config::load(&dir).unwrap().complete().save(&dir).unwrap();
        run(&dir, &fake(), &router()).unwrap();
        let gw: sesh_core::GatewaySettings = toml::from_str(
            &std::fs::read_to_string(crate::agent::gateway_dir(&dir).join("gateway.toml")).unwrap(),
        )
        .unwrap();
        assert_eq!(gw.channel.context["sesh-embed"], 512);
        assert_eq!(gw.channel.context["agent-main"], 32768);
        assert_eq!(
            gw.channel.context["sesh-vision"], 32768,
            "it follows agent-main"
        );
    }

    #[test]
    fn stub_mode_searches_with_the_stubs_stand_ins() {
        // specs/027: the stub answers sesh-embed and sesh-rerank; a real
        // install names its own models and their size.
        let mut c = Config::load(&ready("embed-stub")).unwrap();
        c.inference.base_url = "https://example.invalid/v1".into();
        let g = effective_gateway(&c);
        assert_eq!(g.channel.aliases, vec!["sesh-vision"]);
        assert_eq!(
            (g.search.dimensions, g.search.embed_model.as_str()),
            (None, "")
        );
        assert_eq!(g.memory.min_similarity, 0.75);
        c.aliases.insert("sesh-embed".into(), "bge-m3".into());
        // Its vector size is among what a real install must say (specs/029).
        assert!(
            c.missing_inference()
                .iter()
                .any(|m| m.flag == "--embed-dimensions")
        );
        c.gateway.search.dimensions = Some(1024);
        c.validate().unwrap();
        let g = effective_gateway(&c);
        assert_eq!(g.search.embed_tag().as_deref(), Some("bge-m3/1024"));
        let mut c = Config::load(&ready("embed-stub2")).unwrap();
        c.inference.base_url = crate::init::STUB_URL.into();
        let g = effective_gateway(&c);
        assert_eq!(
            g.channel.aliases,
            vec!["sesh-embed", "sesh-rerank", "sesh-vision"]
        );
        assert_eq!(g.search.embed_tag().as_deref(), Some("stub-embed/384"));
        assert_eq!(
            (g.memory.min_similarity, g.search.min_similarity),
            (0.2, 0.2)
        );
    }

    #[test]
    fn the_vector_column_takes_its_size_from_the_setting() {
        let sql = vector_column_sql(1024);
        assert!(sql.contains("ADD COLUMN embedding vector(1024)"));
        assert!(sql.contains("IF have IS DISTINCT FROM 1024 THEN"));
        // A replaced column's passages wait to be embedded again.
        assert!(sql.contains("UPDATE index_passages SET embed_model = NULL;"));
        assert!(sql.contains("USING hnsw (embedding vector_cosine_ops)"));
    }

    #[test]
    fn only_the_stub_lets_miniflux_fetch_private_addresses() {
        // ADR 0009: the household stack keeps Miniflux's default refusal
        // of private, loopback and link-local addresses.
        assert!(!super::COMPOSE_YAML.contains("FETCHER_ALLOW_PRIVATE_NETWORKS"));
        assert!(super::COMPOSE_RELAX_YAML.contains("FETCHER_ALLOW_PRIVATE_NETWORKS"));
    }

    #[test]
    fn each_relaxation_is_in_exactly_one_place() {
        // specs/013 FR-014, research.md R8.
        use super::compose::{Place, TEST_RELAXATIONS, relax};
        let source = include_str!("compose.rs");
        let relax_body = source
            .split("pub fn relax(")
            .nth(1)
            .and_then(|r| r.split("\n}\n").next())
            .unwrap();
        for (name, place, weakens) in TEST_RELAXATIONS {
            assert!(!weakens.is_empty());
            assert!(
                !super::COMPOSE_STUB_YAML.contains(name),
                "{name} in the stub file"
            );
            assert!(
                !super::COMPOSE_YAML.contains(&format!("{name}: \"1\"")),
                "{name} relaxed in compose.yaml"
            );
            let in_yaml = super::COMPOSE_RELAX_YAML.contains(name);
            // A gateway setting (`g.x.name =`), or a feature's own
            // (`["name"] =` in its section).
            let assigned = if relax_body.contains(&format!("[\"{name}\"] =")) {
                format!("[\"{name}\"] =")
            } else {
                format!(".{name} =")
            };
            let in_relax = relax_body.contains(&assigned);
            assert_eq!(
                source.matches(&assigned).count(),
                usize::from(in_relax),
                "{name}"
            );
            match place {
                Place::ComposeRelax => assert!(in_yaml && !in_relax, "{name}"),
                Place::Relax => assert!(in_relax && !in_yaml, "{name}"),
            }
        }
        // Nothing else is relaxed: every setting relax() changes is listed.
        let (mut a, b) = (GatewaySettings::default(), GatewaySettings::default());
        relax(&mut a);
        let (a, b) = (toml::to_string(&a).unwrap(), toml::to_string(&b).unwrap());
        let changed: Vec<&str> = a
            .lines()
            .filter(|l| !b.lines().any(|x| x == *l) && !l.starts_with('['))
            .filter_map(|l| l.split(" =").next())
            .collect();
        for c in &changed {
            assert!(
                TEST_RELAXATIONS
                    .iter()
                    .any(|(n, p, _)| n == c && *p == Place::Relax),
                "relax() changes {c}, which TEST_RELAXATIONS doesn't list"
            );
        }
        assert_eq!(changed.len(), 5, "{changed:?}");
        let yaml_names = super::COMPOSE_RELAX_YAML
            .lines()
            .filter(|l| l.trim_start().starts_with(|c: char| c.is_ascii_uppercase()))
            .count();
        assert_eq!(
            yaml_names, 2,
            "compose.relax.yaml sets a variable TEST_RELAXATIONS doesn't list"
        );
    }

    #[test]
    fn the_migration_gives_every_service_its_own_role_and_passes_passwords_as_variables() {
        let pws = passwords();
        let refs: Vec<(&str, &str)> = pws.iter().map(|(r, p)| (*r, p.as_str())).collect();
        let sql = migration_sql("gw-pw-1", &refs).unwrap();
        let (head, rest) = sql
            .split_once(GATEWAY_SQL)
            .expect("the migration follows the variables");
        assert!(head.contains("\\set gateway_pw 'gw-pw-1'\n"), "{head}");
        assert_eq!(sql.matches("gw-pw-1").count(), 1);
        for (role, pw) in &refs {
            assert!(
                head.contains(&format!("\\set {role}_pw '{pw}'\n")),
                "{head}"
            );
            assert_eq!(
                sql.matches(pw).count(),
                1,
                "{role}'s password appears only in its \\set line"
            );
            assert!(
                rest.contains(&format!("\\c {role}\n{OWNERS_SQL}")),
                "specs/007 R2: the hand-over runs in {role}'s database"
            );
        }
        let m = GATEWAY_SQL;
        for (role, _) in SERVICE_DATABASES {
            for needle in [
                format!("CREATE ROLE {role} LOGIN;"),
                format!(
                    "ALTER ROLE {role} LOGIN PASSWORD :'{role}_pw' NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS;"
                ),
                format!(
                    "SELECT 'CREATE DATABASE {role} OWNER {role}' WHERE NOT EXISTS (SELECT FROM pg_database WHERE datname = '{role}') \\gexec"
                ),
                format!("ALTER DATABASE {role} OWNER TO {role};"),
                format!("REVOKE CONNECT ON DATABASE {role} FROM PUBLIC;"),
                format!("GRANT CONNECT ON DATABASE {role} TO {role};"),
            ] {
                assert!(m.contains(&needle), "specs/007 R1: {needle}");
            }
        }
        // The roles exist before their databases are created or handed over.
        assert!(
            m.find("CREATE ROLE openwebui").unwrap() < m.find("CREATE DATABASE openwebui").unwrap()
        );
        assert!(
            !m.contains("pw-") && !m.contains("gw-pw-1"),
            "no password in the file"
        );
        assert!(
            !m.contains("REASSIGN OWNED") && !OWNERS_SQL.contains("REASSIGN OWNED"),
            "R2: never REASSIGN OWNED"
        );
        // FR-009: the gateway's login keeps exactly its rights.
        let grants: Vec<&str> = m
            .lines()
            .filter(|l| l.contains("TO sesh_gateway"))
            .collect();
        assert_eq!(
            grants,
            vec![
                "GRANT CONNECT ON DATABASE gateway TO sesh_gateway;",
                "GRANT INSERT ON audit TO sesh_gateway;",
                "GRANT USAGE ON SEQUENCE audit_id_seq TO sesh_gateway;",
                "GRANT EXECUTE ON FUNCTION audit_prune(int) TO sesh_gateway;",
                "GRANT INSERT, SELECT, UPDATE ON approvals, credential_forms TO sesh_gateway;",
                "GRANT USAGE ON SEQUENCE approvals_seq_seq TO sesh_gateway;",
                "GRANT SELECT, INSERT, UPDATE, DELETE ON memories TO sesh_gateway;",
                "GRANT INSERT, SELECT, UPDATE ON policy_rules TO sesh_gateway;",
                "GRANT USAGE ON SEQUENCE policy_rules_version_seq TO sesh_gateway;",
                "GRANT INSERT, SELECT, UPDATE ON schedules TO sesh_gateway;",
                "GRANT INSERT, SELECT, UPDATE, DELETE ON tasks, main_chats, notify_settings, notify_queue, notify_counts, page_grants TO sesh_gateway;",
                "GRANT USAGE ON SEQUENCE notify_queue_id_seq TO sesh_gateway;",
                "GRANT INSERT, SELECT, UPDATE, DELETE ON long_tasks, task_steps TO sesh_gateway;",
                "GRANT USAGE ON SEQUENCE task_steps_id_seq TO sesh_gateway;",
                "GRANT INSERT, SELECT, UPDATE, DELETE ON index_items, index_passages TO sesh_gateway;",
                "GRANT USAGE ON SEQUENCE index_passages_id_seq TO sesh_gateway;",
                "GRANT INSERT, SELECT, UPDATE, DELETE ON files TO sesh_gateway;",
                "GRANT INSERT, SELECT, DELETE ON memory_changes TO sesh_gateway;",
                "GRANT INSERT, SELECT, UPDATE, DELETE ON site_logins TO sesh_gateway;",
                "GRANT SELECT ON schema_version TO sesh_gateway;",
            ]
        );
    }

    #[test]
    fn the_hand_over_covers_every_kind_of_object_in_its_database_only() {
        let o = OWNERS_SQL;
        for needle in [
            "current_database()",
            "rolsuper",
            "SET lock_timeout",
            "ALTER SCHEMA %I OWNER TO %I",
            "'TABLE'",
            "'VIEW'",
            "'MATERIALIZED VIEW'",
            "'FOREIGN TABLE'",
            "ALTER SEQUENCE %s OWNER TO %I",
            "ALTER ROUTINE %s OWNER TO %I",
            "'TYPE'",
            "'DOMAIN'",
            // Extension members and linked sequences are left alone.
            "d.deptype = 'e'",
            "d.deptype IN ('a', 'i') AND d.refclassid = 'pg_class'::regclass",
        ] {
            assert!(o.contains(needle), "specs/007 R2: {needle}");
        }
        assert!(!o.contains("\\c "), "it never changes database itself");
        assert!(!o.contains(":'"), "it takes no variables");
    }

    #[test]
    fn unsafe_passwords_are_refused() {
        for bad in ["a'b", "a\\b", "a\nb", ""] {
            assert!(
                migration_sql("ok", &[("openwebui", bad)]).is_err(),
                "{bad:?}"
            );
            assert!(migration_sql(bad, &[]).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn every_service_password_is_generated() {
        for (_, key) in SERVICE_DATABASES {
            assert!(secrets::generated().any(|g| g == key), "{key}");
        }
        for key in [
            "REDIS_OPENWEBUI_PASSWORD",
            "REDIS_INFISICAL_PASSWORD",
            "REDIS_PAPERLESS_PASSWORD",
        ] {
            assert!(secrets::generated().any(|g| g == key), "{key}");
        }
        assert!(
            !secrets::generated().any(|g| g == "REDIS_PASSWORD"),
            "the shared Redis is gone"
        );
    }

    /// The text of one top-level service (or network) in the Compose file.
    fn block<'a>(y: &'a str, name: &str) -> &'a str {
        let header = format!("\n  {name}:\n");
        let start = y.find(&header).unwrap_or_else(|| panic!("no {name}")) + header.len();
        let rest = &y[start..];
        let mut end = rest.len();
        let mut at = 0;
        for line in rest.split_inclusive('\n') {
            let top = !line.trim().is_empty() && !line.starts_with("   ");
            if top {
                end = at;
                break;
            }
            at += line.len();
        }
        &rest[..end]
    }

    fn members(y: &str, network: &str) -> Vec<String> {
        let services = &y[y.find("\nservices:\n").unwrap()..y.find("\nvolumes:\n").unwrap()];
        let mut out = vec![];
        let mut current = String::new();
        for line in services.lines() {
            if let Some(name) = line.strip_prefix("  ").and_then(|l| l.strip_suffix(':'))
                && !name.starts_with(' ')
            {
                current = name.to_string();
            }
            if let Some(list) = line.trim().strip_prefix("networks: [")
                && list.trim_end_matches(']').split(", ").any(|n| n == network)
            {
                out.push(current.clone());
            }
        }
        out
    }

    /// Each service's `networks:` list in a Compose text (`["default"]`
    /// when it has none), and each top-level network's `internal` flag.
    /// Each service's text in a Compose file's `services:` section.
    fn service_blocks(y: &str) -> std::collections::BTreeMap<String, String> {
        let start = y.find("\nservices:\n").map(|i| i + 1).unwrap_or(0);
        let end = ["\nvolumes:\n", "\nnetworks:\n"]
            .iter()
            .filter_map(|m| y[start..].find(m).map(|i| start + i))
            .min()
            .unwrap_or(y.len());
        let mut out = std::collections::BTreeMap::new();
        let mut current: Option<String> = None;
        for line in y[start..end].lines() {
            if let Some(name) = line.strip_prefix("  ").and_then(|l| l.strip_suffix(':'))
                && !name.starts_with(' ')
                && !name.starts_with('#')
            {
                current = Some(name.to_string());
                out.insert(name.to_string(), String::new());
            } else if let Some(c) = &current {
                let b: &mut String = out.get_mut(c).unwrap();
                b.push_str(line);
                b.push('\n');
            }
        }
        out
    }

    /// Services that can't run with a read-only root, and why (#30).
    const WRITABLE_ROOT: &[(&str, &str)] = &[(
        "open-webui",
        "copies its branding files into its own app folder on every start",
    )];

    #[test]
    fn every_service_is_hardened() {
        // #30: every service sesh defines drops all capabilities, can't gain
        // privileges, has memory and process limits and a health check, and
        // runs with a read-only root unless WRITABLE_ROOT says why not.
        let anchor = {
            let i = COMPOSE_YAML.find("x-redis: &redis\n").unwrap();
            let j = COMPOSE_YAML[i..].find("\n\n").unwrap();
            &COMPOSE_YAML[i..i + j]
        };
        let mut all = service_blocks(COMPOSE_YAML);
        all.insert(
            "stub-llm".into(),
            service_blocks(COMPOSE_STUB_YAML)["stub-llm"].clone(),
        );
        assert!(all.len() >= 13, "{:?}", all.keys());
        for (name, block) in &all {
            let b = if block.contains("<<: *redis") {
                format!("{block}{anchor}")
            } else {
                block.clone()
            };
            for want in [
                "cap_drop: [ALL]",
                "no-new-privileges:true",
                "mem_limit:",
                "pids_limit:",
                "healthcheck:",
            ] {
                assert!(b.contains(want), "#30: {name} lacks {want}");
            }
            let writable = WRITABLE_ROOT.iter().any(|(n, _)| n == name);
            assert_eq!(
                b.contains("read_only: true"),
                !writable,
                "#30: {name}: read_only must be set unless WRITABLE_ROOT lists it"
            );
        }
    }

    fn compose_layout(
        y: &str,
    ) -> (
        std::collections::BTreeMap<String, Vec<String>>,
        std::collections::BTreeMap<String, bool>,
    ) {
        let svc_start = y.find("\nservices:\n").map(|i| i + 1).unwrap_or(0);
        let svc_end = ["\nvolumes:\n", "\nnetworks:\n"]
            .iter()
            .filter_map(|m| y[svc_start..].find(m).map(|i| svc_start + i))
            .min()
            .unwrap_or(y.len());
        let mut services = std::collections::BTreeMap::new();
        let mut current: Option<String> = None;
        // Inside a map-form `networks:` block: its entries are 6-space keys.
        let mut in_map = false;
        for line in y[svc_start..svc_end].lines() {
            if let Some(name) = line.strip_prefix("  ").and_then(|l| l.strip_suffix(':'))
                && !name.starts_with(' ')
                && !name.starts_with('#')
            {
                current = Some(name.to_string());
                services.insert(name.to_string(), vec!["default".to_string()]);
                in_map = false;
            }
            if line == "    networks:"
                && let Some(c) = &current
            {
                services.insert(c.clone(), vec![]);
                in_map = true;
                continue;
            }
            if in_map {
                if let Some(rest) = line.strip_prefix("      ")
                    && !rest.starts_with(' ')
                    && let Some(n) = rest.split(':').next()
                    && let Some(c) = &current
                {
                    services
                        .get_mut(c)
                        .expect("service")
                        .push(n.trim().to_string());
                    continue;
                }
                if !line.starts_with("       ") {
                    in_map = false;
                }
            }
            if let (Some(c), Some(list)) = (&current, line.trim().strip_prefix("networks: ["))
                && line.starts_with("    networks:")
            {
                let nets: Vec<String> = list
                    .trim_end_matches(']')
                    .split(", ")
                    .map(|n| n.trim().to_string())
                    .filter(|n| !n.is_empty())
                    .collect();
                services.insert(c.clone(), nets);
            }
        }
        let mut networks = std::collections::BTreeMap::new();
        if let Some(i) = y.find("\nnetworks:\n") {
            let mut name: Option<String> = None;
            for line in y[i + "\nnetworks:\n".len()..].lines() {
                if !line.starts_with(' ') && !line.trim().is_empty() {
                    break;
                }
                if let Some(n) = line.strip_prefix("  ").and_then(|l| l.split(':').next())
                    && !line.starts_with("   ")
                    && !n.starts_with('#')
                    && !n.trim().is_empty()
                {
                    name = Some(n.to_string());
                    networks.insert(n.to_string(), false);
                }
                if line.trim() == "internal: true"
                    && let Some(n) = &name
                {
                    networks.insert(n.clone(), true);
                }
            }
        }
        (services, networks)
    }

    #[test]
    fn the_compose_files_match_the_layout_table() {
        use crate::layout;
        let (svc, nets) = compose_layout(COMPOSE_YAML);
        for s in layout::services(false) {
            let mut want = layout::networks_of(s, false);
            want.sort();
            let mut got: Vec<&str> = svc
                .get(s)
                .unwrap_or_else(|| panic!("{s} isn't in compose.yaml"))
                .iter()
                .map(String::as_str)
                .collect();
            got.sort();
            assert_eq!(got, want, "specs/008: {s}'s networks in compose.yaml");
        }
        for (s, n) in &svc {
            assert!(
                !n.iter().any(|x| x == "default"),
                "specs/008: {s} is on default"
            );
        }
        for n in layout::NETWORKS.iter().filter(|n| !n.stub_only) {
            assert_eq!(
                nets.get(n.name),
                Some(&n.internal),
                "network {} (internal: {})",
                n.name,
                n.internal
            );
        }
        assert!(
            !nets.contains_key("default") && !nets.contains_key("stub"),
            "{nets:?}"
        );
        // The stub overlay: `stub` is defined there, and only there.
        let (ssvc, snets) = compose_layout(COMPOSE_STUB_YAML);
        assert_eq!(
            snets.get("stub"),
            Some(&true),
            "stub is internal, in the stub file"
        );
        for s in ["stub-llm", "litellm", "gateway"] {
            let mut want = layout::networks_of(s, true);
            want.sort();
            if let Some(got) = ssvc.get(s).filter(|g| g.as_slice() != ["default"]) {
                let mut got: Vec<&str> = got.iter().map(String::as_str).collect();
                got.sort();
                assert_eq!(got, want, "specs/008: {s}'s networks in stub mode");
            } else {
                panic!("specs/008: compose.stub.yaml must list {s}'s networks");
            }
        }
    }

    #[test]
    fn every_service_has_its_own_login_and_its_own_redis() {
        let y = COMPOSE_YAML;
        assert!(
            !y.contains("://sesh:") && !y.contains("DBUSER: sesh"),
            "specs/007 FR-001: no service logs in as the superuser"
        );
        for (service, url) in [
            (
                "litellm",
                "postgresql://litellm:${LITELLM_DB_PASSWORD:?run sesh init}@postgres:5432/litellm",
            ),
            (
                "open-webui",
                "postgresql://openwebui:${OPENWEBUI_DB_PASSWORD:?run sesh init}@postgres:5432/openwebui",
            ),
            (
                "infisical",
                "postgresql://infisical:${INFISICAL_DB_PASSWORD:?run sesh init}@postgres:5432/infisical",
            ),
            (
                "miniflux",
                "postgres://miniflux:${MINIFLUX_DB_PASSWORD:?run sesh init}@postgres:5432/miniflux",
            ),
        ] {
            assert!(block(y, service).contains(url), "{service}: {url}");
        }
        let p = block(y, "paperless");
        assert!(p.contains("PAPERLESS_DBUSER: paperless\n"));
        assert!(p.contains("PAPERLESS_DBPASS: ${PAPERLESS_DB_PASSWORD:?run sesh init}\n"));
        assert!(!y.contains("\n  redis:\n"), "the shared Redis is gone");
        assert!(!y.contains("@redis:"));
        for (client, redis, network, key) in [
            (
                "open-webui",
                "redis-openwebui",
                "openwebui-redis",
                "REDIS_OPENWEBUI_PASSWORD",
            ),
            (
                "infisical",
                "redis-infisical",
                "infisical-redis",
                "REDIS_INFISICAL_PASSWORD",
            ),
            (
                "paperless",
                "redis-paperless",
                "paperless-redis",
                "REDIS_PAPERLESS_PASSWORD",
            ),
        ] {
            assert!(
                block(y, client).contains(&format!(
                    "redis://:${{{key}:?run sesh init}}@{redis}:6379/0\n"
                )),
                "{client} uses {redis}"
            );
            let r = block(y, redis);
            assert!(r.contains(&format!("REDIS_PASSWORD: ${{{key}:?run sesh init}}\n")));
            assert!(r.contains(&format!("networks: [{network}]\n")), "{redis}");
            assert!(r.contains(&format!("{redis}-data:/data")));
            assert_eq!(
                block(y, network).trim(),
                "internal: true",
                "{network} is internal"
            );
            let mut m = members(y, network);
            m.sort();
            let mut want = vec![client.to_string(), redis.to_string()];
            want.sort();
            assert_eq!(
                m, want,
                "FR-008: only {client} and {redis} are on {network}"
            );
            assert!(
                block(y, client).contains(&format!(
                    "      {redis}:\n        condition: service_healthy"
                )),
                "{client} waits for {redis}"
            );
        }
    }
    use crate::host::fake::{FakeCompose, FakeHttp};
    use crate::init::{self, InitOptions};

    fn ready(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sesh-up-{name}-{}", std::process::id()));
        init::run(
            &dir,
            &InitOptions {
                stub: true,
                ..Default::default()
            },
        )
        .unwrap();
        // Every agent is a user's (specs/016).
        crate::user::add(&dir, "ana", None).unwrap();
        dir
    }

    fn router() -> FakeHttp {
        FakeHttp::new(|_, url, body| {
            if let Some(r) = crate::infisical::tests::reply(url) {
                return r;
            }
            if url.ends_with("/key/generate") {
                // specs/026: the gateway's own key is for the sesh- aliases
                // only; every client key for the chat aliases only.
                let body = body.unwrap();
                if body["key_alias"] == "sesh-gateway" {
                    // In stub mode the stub answers search's two too.
                    assert_eq!(
                        body["models"],
                        json!(["sesh-embed", "sesh-rerank", "sesh-vision"])
                    );
                } else {
                    assert_eq!(body["models"], json!(["agent-main"]));
                }
                (200, json!({"key": "sk-client"}))
            } else if url.ends_with("/api/v1/auths/signin") {
                (200, json!({"token": "webui-admin"}))
            } else if url.contains("/api/v1/users/") {
                (200, json!({"total": 0, "users": []}))
            } else {
                (200, json!({}))
            }
        })
    }

    /// A fake with an address range for every database network.
    fn fake() -> FakeCompose {
        let f = FakeCompose::default();
        for (i, (_, _, net)) in crate::layout::DB_LOGINS.iter().enumerate() {
            f.subnets
                .borrow_mut()
                .insert(net.to_string(), vec![format!("172.{}.0.0/16", 40 + i)]);
        }
        f
    }

    #[test]
    fn the_postgres_volume_is_the_one_the_compose_file_mounts() {
        let yaml = COMPOSE_YAML;
        assert!(
            yaml.contains(&format!("\n  {POSTGRES_VOLUME}:")),
            "a top-level volume"
        );
        assert!(
            yaml.contains(&format!("- {POSTGRES_VOLUME}:/var/lib/postgresql")),
            "postgres mounts it"
        );
    }

    #[test]
    fn up_refuses_compose_files_below_the_minimum_versions() {
        // specs/037 d28: checked from the files, before anything starts.
        let dir = ready("minimums");
        let files = write_compose_files(&dir, &Config::load(&dir).unwrap()).unwrap();
        require_minimum_versions(&files).unwrap();
        let low = dir.join("compose/low.yaml");
        std::fs::write(
            &low,
            "services:\n  litellm:\n    image: ghcr.io/berriai/litellm:v1.99.0\n",
        )
        .unwrap();
        let mut with_low = files.clone();
        with_low.push(low);
        let e = require_minimum_versions(&with_low).unwrap_err().to_string();
        assert!(
            e.contains("LiteLLM v1.99.0 is below sesh's minimum 1.111.0")
                && e.contains("nothing was started"),
            "{e}"
        );
    }

    #[test]
    fn up_refuses_a_lost_key_before_touching_the_stack() {
        // specs/014 FR-007, SC-002.
        let dir = ready("guard");
        let mut s = Secrets::load(&dir).unwrap();
        s.set(secrets::INFISICAL_ORG_ID, "org");
        s.save(&dir).unwrap();
        let text = std::fs::read_to_string(dir.join("secrets.env")).unwrap();
        let without: String = text
            .lines()
            .filter(|l| !l.starts_with("INFISICAL_ENCRYPTION_KEY="))
            .map(|l| format!("{l}\n"))
            .collect();
        std::fs::write(dir.join("secrets.env"), without).unwrap();
        let compose = fake();
        let e = run(&dir, &compose, &router()).unwrap_err();
        assert!(e.downcast_ref::<secrets::Refusal>().is_some(), "{e}");
        assert!(
            e.to_string().contains("INFISICAL_ENCRYPTION_KEY (keep)"),
            "{e}"
        );
        assert!(
            compose.calls.borrow().is_empty(),
            "{:?}",
            compose.calls.borrow()
        );
        assert!(
            !Secrets::load(&dir)
                .unwrap()
                .get("INFISICAL_ENCRYPTION_KEY")
                .is_some(),
            "not regenerated"
        );
    }

    #[test]
    fn an_existing_install_gets_its_salt_key_from_the_master_key() {
        // specs/014 research.md R3: an install from before 014 has data,
        // no salt key and no key record.
        let dir = ready("salt");
        let mut s = Secrets::load(&dir).unwrap();
        s.remove("LITELLM_SALT_KEY");
        s.save(&dir).unwrap();
        std::fs::remove_file(dir.join(secrets::META_FILE)).unwrap();
        let compose = fake();
        compose.volumes.borrow_mut().push(POSTGRES_VOLUME.into());
        let report = run(&dir, &compose, &router()).unwrap();
        let s = Secrets::load(&dir).unwrap();
        assert_eq!(s.get("LITELLM_SALT_KEY"), s.get("LITELLM_MASTER_KEY"));
        assert!(
            report.iter().any(|l| l.starts_with("set LITELLM_SALT_KEY")),
            "{report:?}"
        );
        assert!(
            dir.join(secrets::META_FILE).exists(),
            "the record is started"
        );
    }

    #[test]
    fn up_binds_each_database_login_to_its_network_before_services_start() {
        let dir = ready("hba");
        let compose = fake();
        let report = run(&dir, &compose, &router()).unwrap();
        let calls = compose.calls.borrow().clone();
        let at = |c: &str| {
            calls
                .iter()
                .position(|x| x == c)
                .unwrap_or_else(|| panic!("{c}: {calls:?}"))
        };
        assert!(at("sql sesh") < at("reload postgres"), "{calls:?}");
        assert!(
            at("reload postgres")
                < calls
                    .iter()
                    .position(|c| c.starts_with("up redis"))
                    .unwrap()
        );
        let rules = std::fs::read_to_string(dir.join(crate::pg_hba::DIR).join(crate::pg_hba::FILE))
            .unwrap();
        assert!(
            rules.contains("host litellm litellm 172.40.0.0/16 scram-sha-256"),
            "{rules}"
        );
        assert!(rules.trim_end().ends_with("host all all all reject"));
        assert!(
            report
                .iter()
                .any(|l| l.contains("database login rules updated")),
            "{report:?}"
        );
        // Unchanged ranges: no rewrite, no reload, no message.
        let again = fake();
        let report = run(&dir, &again, &router()).unwrap();
        assert!(!again.calls.borrow().iter().any(|c| c == "reload postgres"));
        assert!(!report.iter().any(|l| l.contains("database login rules")));
    }

    #[test]
    fn up_removes_the_old_shared_network_once_unused() {
        let dir = ready("old-net");
        let compose = fake();
        compose
            .networks
            .borrow_mut()
            .insert("default".into(), vec![]);
        let report = run(&dir, &compose, &router()).unwrap();
        assert!(
            compose
                .calls
                .borrow()
                .iter()
                .any(|c| c == "rm network default")
        );
        assert!(
            report
                .iter()
                .any(|l| l.contains("removed the old shared network sesh_default")),
            "{report:?}"
        );
        // Still in use: a warning naming the containers, not a failure.
        let busy = fake();
        busy.networks
            .borrow_mut()
            .insert("default".into(), vec!["sesh-ntfy-1".into()]);
        let report = run(&dir, &busy, &router()).unwrap();
        assert!(
            report
                .iter()
                .any(|l| l.contains("sesh_default is still used by sesh-ntfy-1")),
            "{report:?}"
        );
        // Absent: nothing said.
        let report = run(&dir, &fake(), &router()).unwrap();
        assert!(!report.iter().any(|l| l.contains("sesh_default")));
    }

    #[test]
    fn an_unreadable_network_range_fails_up_before_any_service_starts() {
        let dir = ready("hba-missing");
        let compose = fake();
        compose.subnets.borrow_mut().remove("paperless-db");
        let e = run(&dir, &compose, &router()).unwrap_err().to_string();
        assert!(
            e.contains("sesh_paperless-db") && e.contains("stay refused"),
            "{e}"
        );
        assert!(
            !compose
                .calls
                .borrow()
                .iter()
                .any(|c| c.starts_with("up redis")),
            "fails closed"
        );
        let rules = std::fs::read_to_string(dir.join(crate::pg_hba::DIR).join(crate::pg_hba::FILE))
            .unwrap();
        assert!(
            !rules.contains("host paperless"),
            "no rule was widened: {rules}"
        );
    }

    #[test]
    fn browsers_have_a_health_check() {
        // #30: Chrome's own debugging port answers, inside the container.
        let b = browser_compose_service("bob");
        assert!(b.contains("exec 3<>/dev/tcp/127.0.0.1/9223"), "{b}");
    }

    #[test]
    fn compose_files_start_postgres_with_local_only_rules() {
        let dir = ready("hba-initial");
        let config = Config::load(&dir).unwrap();
        write_compose_files(&dir, &config).unwrap();
        let rules = std::fs::read_to_string(dir.join(crate::pg_hba::DIR).join(crate::pg_hba::FILE))
            .unwrap();
        assert_eq!(rules, crate::pg_hba::initial());
        let pg = block(COMPOSE_YAML, "postgres");
        assert!(pg.contains("hba_file=/etc/sesh-pg/pg_hba.conf"), "{pg}");
        assert!(
            pg.contains("/postgres-conf:/etc/sesh-pg:ro"),
            "a read-only directory mount: {pg}"
        );
    }

    #[test]
    fn the_operators_stylesheet_is_mounted_read_only_and_never_overwritten() {
        // specs/035 FR-011, FR-012, FR-014.
        let dir = ready("theme");
        let path = dir.join(sesh_core::THEME_FILE);
        // An install from before specs/035 gets the default from `sesh up`
        // (Compose would otherwise mount a directory in its place)...
        std::fs::remove_file(&path).unwrap();
        let config = Config::load(&dir).unwrap();
        write_compose_files(&dir, &config).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            crate::init::DEFAULT_THEME
        );
        // ...and an operator's file is left as it is.
        std::fs::write(&path, ":root{--app-fg:#eee}").unwrap();
        write_compose_files(&dir, &config).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            ":root{--app-fg:#eee}"
        );
        let source = "${SESH_DATA_DIR:?}/custom.css:";
        let webui = block(COMPOSE_YAML, "open-webui");
        assert!(
            webui.contains(&format!("- {source}/app/build/static/custom.css:ro\n")),
            "{webui}"
        );
        let gw = block(COMPOSE_YAML, "gateway");
        assert!(
            gw.contains(&format!("- {source}{}:ro\n", sesh_core::THEME_MOUNT)),
            "{gw}"
        );
        assert!(
            gw.contains(&format!("SESH_THEME_FILE: {}\n", sesh_core::THEME_MOUNT)),
            "{gw}"
        );
        // Mounted nowhere else, and never writable.
        assert_eq!(COMPOSE_YAML.matches(source).count(), 2);
        for y in [COMPOSE_STUB_YAML, COMPOSE_RELAX_YAML] {
            assert!(!y.contains("custom.css"), "{y}");
        }
    }

    /// A fake whose gateway database answers `version` (None: none yet).
    fn schema_fake(gateway_db: bool, version: Option<u32>) -> FakeCompose {
        let f = fake();
        let mut q = f.sql_by_query.borrow_mut();
        q.push((
            "datname = 'gateway'".into(),
            if gateway_db { "1" } else { "0" }.into(),
        ));
        q.push(("to_regclass".into(), version.unwrap_or(0).to_string()));
        drop(q);
        f
    }

    #[test]
    fn the_schema_is_recorded_and_checked_before_the_gateway_starts() {
        // specs/017 US2, research.md R6.
        let dir = ready("schema");
        let sqls = |c: &FakeCompose| c.calls.borrow().clone();
        // A stack from before versions: backed up first, then recorded.
        let c = schema_fake(true, None);
        let out = run(&dir, &c, &router()).unwrap();
        let calls = sqls(&c);
        let backup = calls
            .iter()
            .position(|x| x.starts_with("exec_to_file postgres pg_dump"))
            .expect("a backup");
        let migrate = calls.iter().rposition(|x| x == "sql sesh").unwrap();
        assert!(backup < migrate, "{calls:?}");
        assert!(
            out.iter()
                .any(|l| l.contains("before upgrading the schema")),
            "{out:?}"
        );
        assert!(
            out.iter()
                .any(|l| l.contains("recorded for a stack from before versions")),
            "{out:?}"
        );
        assert!(std::fs::read_dir(dir.join("backups")).unwrap().any(|e| {
            e.unwrap()
                .file_name()
                .to_string_lossy()
                .ends_with("-pre-upgrade.tar.gz")
        }));
        // Up to date: no backup, nothing recorded again.
        let c = schema_fake(true, Some(SCHEMA_VERSION));
        run(&dir, &c, &router()).unwrap();
        assert!(!sqls(&c).iter().any(|x| x.contains("pg_dump")));
        assert_eq!(
            sqls(&c).iter().filter(|x| *x == "sql gateway").count(),
            2,
            "only the read and the vector column's size: nothing recorded again"
        );
        // Newer stored data: refused before the migration.
        let c = schema_fake(true, Some(SCHEMA_VERSION + 1));
        let e = run(&dir, &c, &router()).unwrap_err();
        assert!(e.downcast_ref::<crate::secrets::Refusal>().is_some());
        assert!(e.to_string().contains("newer than this sesh"), "{e}");
        assert!(
            e.to_string().contains("backups/sesh-"),
            "names the backup: {e}"
        );
        assert!(
            !sqls(&c).iter().any(|x| x.starts_with("up redis")),
            "nothing started"
        );
        // An older gateway image: refused before anything starts.
        let c = schema_fake(true, Some(SCHEMA_VERSION));
        *c.image_version.borrow_mut() = Some("sesh-gateway 0.0.1 schema 0\n".into());
        let e = run(&dir, &c, &router()).unwrap_err().to_string();
        assert!(e.contains("supports schema 0"), "{e}");
        assert!(!sqls(&c).iter().any(|x| x.starts_with("up redis")));
        assert_eq!(image_schema("sesh-gateway 0.1.0 schema 3\n"), Some(3));
        assert_eq!(image_schema("garbage"), None);
    }

    #[test]
    fn a_017_stack_is_backed_up_then_stepped_to_the_retention_schema() {
        // specs/020 R4: schema 3 (`audit_prune`) follows 018's 2; specs/022:
        // schema 4 (schedules) follows it; specs/023: schema 5 (long tasks);
        // specs/024: schema 6 (the profile); specs/027: schema 7 (the
        // index); specs/028: schema 8 (files).
        assert_eq!(SCHEMA_VERSION, 10);
        let dir = ready("step2");
        let c = schema_fake(true, Some(1));
        let out = run(&dir, &c, &router()).unwrap();
        let calls = c.calls.borrow().clone();
        let backup = calls
            .iter()
            .position(|x| x.starts_with("exec_to_file postgres pg_dump"))
            .expect("a backup first");
        let step = (backup..calls.len())
            .find(|i| calls[*i] == "sql gateway")
            .expect("the step after the backup");
        let migrate = calls.iter().rposition(|x| x == "sql sesh").unwrap();
        assert!(backup < step && step < migrate, "{calls:?}");
        assert!(out.iter().any(|l| l == "schema 1 → 2"), "{out:?}");
        assert!(out.iter().any(|l| l == "schema 2 → 3"), "{out:?}");
        assert!(out.iter().any(|l| l == "schema 3 → 4"), "{out:?}");
        assert!(STEPS.iter().all(|(n, _)| (2..=SCHEMA_VERSION).contains(n)));
        assert!(
            GATEWAY_SQL.contains("FUNCTION audit_prune(keep_days int)")
                && GATEWAY_SQL.contains("SECURITY DEFINER")
                && GATEWAY_SQL.contains("keep_days < 30"),
            "the function the step marks"
        );
    }

    #[test]
    fn a_022_stack_is_stepped_to_the_long_tasks_schema() {
        // specs/023 data-model.md: from version 4, one step, after a backup.
        let dir = ready("step5");
        let c = schema_fake(true, Some(4));
        let out = run(&dir, &c, &router()).unwrap();
        assert!(out.iter().any(|l| l == "schema 4 → 5"), "{out:?}");
        assert!(!out.iter().any(|l| l == "schema 3 → 4"), "{out:?}");
        let calls = c.calls.borrow().clone();
        let backup = calls
            .iter()
            .position(|x| x.starts_with("exec_to_file postgres pg_dump"))
            .expect("a backup first");
        assert!((backup..calls.len()).any(|i| calls[i] == "sql gateway"));
        for table in ["long_tasks", "task_steps"] {
            assert!(
                GATEWAY_SQL.contains(&format!("CREATE TABLE IF NOT EXISTS {table} (")),
                "{table}"
            );
        }
        // Steps hold content: the gateway may delete them, with their task.
        assert!(GATEWAY_SQL.contains(
            "GRANT INSERT, SELECT, UPDATE, DELETE ON long_tasks, task_steps TO sesh_gateway;"
        ));
    }

    #[test]
    fn a_023_stack_is_stepped_to_the_profile_schema() {
        // specs/024 data-model.md: from version 5, one step, after a backup.
        let dir = ready("step6");
        let c = schema_fake(true, Some(5));
        let out = run(&dir, &c, &router()).unwrap();
        assert!(out.iter().any(|l| l == "schema 5 → 6"), "{out:?}");
        assert!(!out.iter().any(|l| l == "schema 4 → 5"), "{out:?}");
        let calls = c.calls.borrow().clone();
        let backup = calls
            .iter()
            .position(|x| x.starts_with("exec_to_file postgres pg_dump"))
            .expect("a backup first");
        assert!(
            (backup..calls.len()).any(|i| calls[i] == "sql gateway"),
            "{calls:?}"
        );
        // Existing rows take the defaults: an ordinary fact, a schedules grant.
        for column in [
            "ALTER TABLE memories ADD COLUMN IF NOT EXISTS profile boolean NOT NULL DEFAULT false;",
            "ALTER TABLE page_grants ADD COLUMN IF NOT EXISTS page text NOT NULL DEFAULT 'schedules';",
        ] {
            assert!(GATEWAY_SQL.contains(column), "{column}");
        }
        assert_eq!(STEPS.last().map(|s| s.0), Some(SCHEMA_VERSION));
    }

    #[test]
    fn a_026_stack_is_stepped_to_the_index_schema() {
        // specs/027 data-model.md: from version 6, one step, after a backup.
        let dir = ready("step7");
        let c = schema_fake(true, Some(6));
        let out = run(&dir, &c, &router()).unwrap();
        assert!(out.iter().any(|l| l == "schema 6 → 7"), "{out:?}");
        assert!(!out.iter().any(|l| l == "schema 5 → 6"), "{out:?}");
        let calls = c.calls.borrow().clone();
        let backup = calls
            .iter()
            .position(|x| x.starts_with("exec_to_file postgres pg_dump"))
            .expect("a backup first");
        assert!(
            (backup..calls.len()).any(|i| calls[i] == "sql gateway"),
            "{calls:?}"
        );
        for part in [
            "CREATE TABLE IF NOT EXISTS index_items (",
            "CREATE TABLE IF NOT EXISTS index_passages (",
            "UNIQUE (owner, kind, ref)",
            "REFERENCES index_items (id) ON DELETE CASCADE",
            "to_tsvector('simple', text)",
            "CREATE TRIGGER memories_leave_index AFTER DELETE ON memories",
            "GRANT INSERT, SELECT, UPDATE, DELETE ON index_items, index_passages TO sesh_gateway;",
        ] {
            assert!(GATEWAY_SQL.contains(part), "{part}");
        }
        // No model's vector size is written into the schema.
        let index = GATEWAY_SQL
            .split("CREATE TABLE IF NOT EXISTS index_items")
            .nth(1)
            .unwrap();
        assert!(
            !index.contains(" vector("),
            "the index names no vector size"
        );
        assert_eq!(STEPS.last().map(|s| s.0), Some(SCHEMA_VERSION));
    }

    #[test]
    fn a_030_stack_is_stepped_to_the_memory_history_schema() {
        // specs/031 FR-010, FR-013: from version 8, one step, after a backup.
        let dir = ready("step9");
        let c = schema_fake(true, Some(8));
        let out = run(&dir, &c, &router()).unwrap();
        assert!(out.iter().any(|l| l == "schema 8 → 9"), "{out:?}");
        assert!(!out.iter().any(|l| l == "schema 7 → 8"), "{out:?}");
        let calls = c.calls.borrow().clone();
        assert!(
            calls
                .iter()
                .any(|x| x.starts_with("exec_to_file postgres pg_dump")),
            "a backup first"
        );
        let table = GATEWAY_SQL
            .split("CREATE TABLE IF NOT EXISTS memory_changes (")
            .nth(1)
            .and_then(|t| t.split(");").next())
            .expect("the table");
        // It goes with its memory, and has no column for a memory's text.
        assert!(table.contains("REFERENCES memories (id) ON DELETE CASCADE"));
        for column in ["fact", "text NOT NULL,\n  body", "before", "after"] {
            assert!(!table.contains(column), "{column}");
        }
        assert_eq!(STEPS.last().map(|s| s.0), Some(SCHEMA_VERSION));
    }

    #[test]
    fn a_032_stack_is_stepped_to_the_site_logins_schema() {
        // specs/033 US5: from version 9, one step, after a backup.
        let dir = ready("step10");
        let c = schema_fake(true, Some(9));
        let out = run(&dir, &c, &router()).unwrap();
        assert!(out.iter().any(|l| l == "schema 9 → 10"), "{out:?}");
        assert!(!out.iter().any(|l| l == "schema 8 → 9"), "{out:?}");
        let calls = c.calls.borrow().clone();
        assert!(
            calls
                .iter()
                .any(|x| x.starts_with("exec_to_file postgres pg_dump")),
            "a backup first"
        );
        let table = GATEWAY_SQL
            .split("CREATE TABLE IF NOT EXISTS site_logins (")
            .nth(1)
            .and_then(|t| t.split(");").next())
            .expect("the table");
        // A host name and who saved it; no column for a login.
        for column in ["password", "username", "totp", "value", "secret"] {
            assert!(!table.contains(column), "{column}");
        }
        assert_eq!(STEPS.last().map(|s| s.0), Some(SCHEMA_VERSION));
    }

    #[test]
    fn a_027_stack_is_stepped_to_the_files_schema() {
        // specs/028 data-model.md: from version 7, one step, after a backup.
        let dir = ready("step8");
        let c = schema_fake(true, Some(7));
        let out = run(&dir, &c, &router()).unwrap();
        assert!(out.iter().any(|l| l == "schema 7 → 8"), "{out:?}");
        assert!(!out.iter().any(|l| l == "schema 6 → 7"), "{out:?}");
        let calls = c.calls.borrow().clone();
        assert!(
            calls
                .iter()
                .any(|x| x.starts_with("exec_to_file postgres pg_dump")),
            "a backup first"
        );
        for part in [
            "CREATE TABLE IF NOT EXISTS files (",
            "UNIQUE (owner, webui_id)",
            "origin IN ('sent', 'made', 'passed')",
        ] {
            assert!(GATEWAY_SQL.contains(part), "{part}");
        }
        assert_eq!(STEPS.last().map(|s| s.0), Some(SCHEMA_VERSION));
    }

    #[test]
    fn a_021_stack_is_stepped_to_the_schedules_schema() {
        // specs/022 data-model.md: from version 3, one step, after a backup.
        let dir = ready("step4");
        let c = schema_fake(true, Some(3));
        let out = run(&dir, &c, &router()).unwrap();
        assert!(out.iter().any(|l| l == "schema 3 → 4"), "{out:?}");
        assert!(!out.iter().any(|l| l == "schema 2 → 3"), "{out:?}");
        let calls = c.calls.borrow().clone();
        let backup = calls
            .iter()
            .position(|x| x.starts_with("exec_to_file postgres pg_dump"))
            .expect("a backup first");
        let step = (backup..calls.len()).find(|i| calls[*i] == "sql gateway");
        assert!(step.is_some(), "{calls:?}");
        for table in [
            "schedules",
            "tasks",
            "main_chats",
            "notify_settings",
            "notify_queue",
            "notify_counts",
            "page_grants",
        ] {
            assert!(
                GATEWAY_SQL.contains(&format!("CREATE TABLE IF NOT EXISTS {table} (")),
                "{table}"
            );
        }
        // The gateway can't delete a schedule, and nobody else reads any.
        assert!(GATEWAY_SQL.contains("GRANT INSERT, SELECT, UPDATE ON schedules TO sesh_gateway;"));
        assert!(GATEWAY_SQL.contains(
            "REVOKE ALL ON schedules, tasks, main_chats, notify_settings, notify_queue, notify_counts, page_grants FROM PUBLIC;"
        ));
        // A posted task keeps no result.
        assert!(GATEWAY_SQL.contains("CHECK (posted_at IS NULL OR result IS NULL)"));
    }

    #[test]
    fn the_operator_reads_only_the_alert_topic_which_the_gateway_writes() {
        // specs/020 R5: ntfy's access, and how to subscribe, no value shown.
        let dir = ready("operator-topic");
        run(&dir, &fake(), &router()).unwrap();
        let y = std::fs::read_to_string(dir.join("compose").join(crate::ntfy::FILE)).unwrap();
        assert!(y.contains("\"sesh-gateway:sesh_operator:wo\""), "{y}");
        assert!(y.contains("\"sesh_operator:sesh_operator:ro\""), "{y}");
        assert_eq!(
            y.matches("sesh_operator:ro").count(),
            1,
            "nobody else reads it"
        );
        let pw = Secrets::load(&dir).unwrap();
        let pw = pw.get(crate::ntfy::OPERATOR_PASSWORD).unwrap();
        assert!(!y.contains(pw), "only a hash");
        let hint = crate::ntfy::operator_hint("sesh_operator");
        assert!(hint.contains("NTFY_OPERATOR_PASSWORD") && !hint.contains(pw));
    }

    #[test]
    fn first_up_migrates_then_starts_services_and_webui_last() {
        let dir = ready("first");
        crate::agent::add(&dir, "alice", &["search".into()], "ana", None).unwrap();
        let compose = fake();
        run(&dir, &compose, &router()).unwrap();
        assert_eq!(
            *compose.calls.borrow(),
            vec![
                "up postgres",
                // specs/017: the stored schema (none yet), the image's, the
                // migration, the index's vector column at the embedding
                // model's size (specs/027), then the version recorded.
                "sql sesh",
                "image_output sesh-gateway:dev --version",
                "sql sesh",
                "sql gateway",
                "sql gateway",
                "reload postgres",
                // Everything is set going without being waited for. Open
                // WebUI joins as soon as the router answers and its key
                // exists, and starts while the rest come up.
                "start redis-openwebui redis-infisical redis-paperless litellm searxng infisical ntfy paperless miniflux executor-alice stub-llm",
                "up litellm",
                "start open-webui",
                "up redis-openwebui redis-infisical redis-paperless litellm searxng infisical ntfy paperless miniflux executor-alice stub-llm",
                // The gateway is held back until its login to the secret
                // store and its router key (specs/026) exist: it starts
                // once, and is never restarted on a first start.
                "up gateway",
                // Waited for last, then told who sees which agent.
                "up open-webui"
            ]
        );
        assert_eq!(
            Secrets::load(&dir).unwrap().get("WEBUI_ROUTER_KEY"),
            Some("sk-client")
        );
        // The eval's own alias-only key (specs/003 R9).
        assert_eq!(
            Secrets::load(&dir).unwrap().get("EVAL_ROUTER_KEY"),
            Some("sk-client")
        );
        let g = std::fs::read_to_string(dir.join("gateway/gateway.toml")).unwrap();
        assert!(
            g.contains("http://stub-llm:8000"),
            "stub mode points upstreams at the fakes"
        );
    }

    #[test]
    fn an_agent_on_an_older_runtime_moves_and_its_old_volume_goes_after_a_backup() {
        // specs/019 FR-014 and contracts/cli.md.
        let dir = ready("move-runtime");
        crate::agent::add(&dir, "house", &["search".into()], "ana", Some("agents-sdk")).unwrap();
        let mut f = crate::agent::load(&dir).unwrap();
        f.agents[0].runtime = Some("older".into());
        f.save(&crate::agent::gateway_dir(&dir)).unwrap();
        let compose = fake();
        compose.volumes.borrow_mut().extend([
            "older-house-data".to_string(),
            "open-webui-data".to_string(),
        ]);
        let http = router();
        let report = run(&dir, &compose, &http).unwrap();
        let calls = compose.calls.borrow().clone();
        let at = |c: &str| {
            calls
                .iter()
                .position(|x| x.starts_with(c))
                .unwrap_or_else(|| panic!("{c}: {calls:?}"))
        };
        assert!(
            at("up runtime-house") < at("remove_project_volume older-house-data"),
            "{calls:?}"
        );
        assert!(
            calls
                .iter()
                .any(|c| c.contains("volume_to_file older-house-data")),
            "the backup holds the old volume: {calls:?}"
        );
        assert!(
            at("volume_to_file older-house-data") < at("remove_project_volume older-house-data")
        );
        assert!(
            !calls
                .iter()
                .any(|c| c == "remove_project_volume open-webui-data"),
            "{calls:?}"
        );
        assert!(
            report.iter().any(|l| l
                == "agent house moved to the agents-sdk runtime (its old runtime's data volume older-house-data was removed after the backup)"),
            "{report:?}"
        );
        assert_eq!(
            crate::agent::load(&dir).unwrap().agents[0]
                .runtime
                .as_deref(),
            Some("agents-sdk")
        );
        // The next `sesh up` has nothing to move.
        let compose = fake();
        let report = run(&dir, &compose, &router()).unwrap();
        assert!(!report.iter().any(|l| l.contains("moved")), "{report:?}");
    }

    #[test]
    fn a_runtime_agent_is_started_after_its_keys_and_removed_cleanly() {
        let dir = ready("runtime");
        crate::agent::add(&dir, "house", &["search".into()], "ana", Some("agents-sdk")).unwrap();
        let compose = fake();
        let http = router();
        let report = run(&dir, &compose, &http).unwrap();
        let calls = compose.calls.borrow().clone();
        let at = |c: &str| {
            calls
                .iter()
                .position(|x| x == c)
                .unwrap_or_else(|| panic!("{c}: {calls:?}"))
        };
        assert!(at("up runtime-house") < at("up open-webui"), "{calls:?}");
        assert!(
            report
                .iter()
                .any(|l| l == "created house's router key (limited to the aliases)"),
            "{report:?}"
        );
        assert!(
            report
                .iter()
                .any(|l| l == "agent house is up (agents-sdk, tools: the gateway's only)")
        );
        let s = Secrets::load(&dir).unwrap();
        assert_eq!(s.get("AGENT_HOUSE_ROUTER_KEY"), Some("sk-client"));
        let env = std::fs::read_to_string(crate::runtime::env_path(&dir, "house")).unwrap();
        assert!(
            env.contains("SESH_ROUTER_KEY=sk-client\n"),
            "the env file has the new key"
        );
        // specs/030: and its chat model's context limit (the stub's here).
        assert!(env.contains("SESH_CONTEXT_LIMIT=8192\n"), "{env}");
        let token = std::fs::read_to_string(crate::agent::token_path(&dir, "house")).unwrap();
        assert!(env.contains(&format!("SESH_GATEWAY_TOKEN={}\n", token.trim())));
        assert!(env.contains(&format!(
            "SESH_API_KEY={}\n",
            s.get("AGENT_HOUSE_API_KEY").unwrap()
        )));
        assert!(env.contains("SESH_AGENT=house\n"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let m = std::fs::metadata(crate::runtime::env_path(&dir, "house"))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(m & 0o777, 0o600);
        }
        for v in [
            token.trim(),
            "sk-client",
            s.get("AGENT_HOUSE_API_KEY").unwrap(),
        ] {
            assert!(!report.iter().any(|l| l.contains(v)), "never printed");
        }
        let g = std::fs::read_to_string(dir.join("gateway/gateway.toml")).unwrap();
        assert!(
            g.contains("agent_listen = [\"gateway-agent-house\"]"),
            "{g}"
        );
        assert!(
            g.contains("executor_listen = [\"gateway-exec-house\"]"),
            "#25: {g}"
        );
        let overlay = std::fs::read_to_string(dir.join("compose/generated.yaml")).unwrap();
        assert!(!overlay.contains(token.trim()) && !overlay.contains("sk-client"));

        // Remove: the key is deleted in the router, the networks go.
        crate::agent::remove(&dir, "house").unwrap();
        let compose = fake();
        for n in crate::runtime::networks("house") {
            compose.networks.borrow_mut().insert(n, vec![]);
        }
        let http = router();
        let report = run(&dir, &compose, &http).unwrap();
        assert!(
            report.iter().any(|l| l == "removed house's router key"),
            "{report:?}"
        );
        assert!(
            http.calls
                .borrow()
                .iter()
                .any(|c| c.ends_with("/key/delete")),
            "{:?}",
            http.calls.borrow()
        );
        assert!(
            Secrets::load(&dir)
                .unwrap()
                .get("AGENT_HOUSE_ROUTER_KEY")
                .is_none()
        );
        for n in crate::runtime::networks("house") {
            assert!(
                compose.calls.borrow().contains(&format!("rm network {n}")),
                "{n}"
            );
        }
        assert!(
            !compose
                .calls
                .borrow()
                .iter()
                .any(|c| c.contains("runtime-house"))
        );
        assert!(!crate::runtime::env_path(&dir, "house").exists());
    }

    #[test]
    fn the_browsers_seccomp_profile_is_dockers_default_plus_chromiums_sandbox() {
        let p: Value = serde_json::from_str(BROWSER_SECCOMP).unwrap();
        assert_eq!(p["defaultAction"], "SCMP_ACT_ERRNO", "deny by default");
        let rules = p["syscalls"].as_array().unwrap();
        let last = rules.last().unwrap();
        assert_eq!(last["action"], "SCMP_ACT_ALLOW");
        assert_eq!(
            last["names"],
            json!(["clone", "unshare", "setns", "chroot"])
        );
        assert!(last.get("args").is_none() && last.get("includes").is_none());
        // Nothing else is opened up: no other unconditional rule names
        // these, or mount, ptrace, bpf or keyctl.
        for r in &rules[..rules.len() - 1] {
            let names: Vec<&str> = r["names"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(Value::as_str)
                .collect();
            let conditional = r.get("includes").is_some()
                || r.get("args").is_some()
                || r["action"] != "SCMP_ACT_ALLOW";
            for n in [
                "unshare", "setns", "chroot", "mount", "ptrace", "bpf", "keyctl",
            ] {
                assert!(
                    !names.contains(&n) || conditional,
                    "{n} is unconditionally allowed elsewhere"
                );
            }
        }
        let mut f = runtime_agents();
        f.agents[1].connectors.push("browser".into());
        let y = generated_overlay(&f, false);
        let b = block(&y, "browser-bob");
        assert!(
            b.contains("seccomp=${SESH_DATA_DIR:?}/compose/browser-seccomp.json"),
            "{b}"
        );
        assert!(!b.contains("unconfined") && !b.contains("--no-sandbox"));
    }

    #[test]
    fn up_starts_each_agents_browser_with_the_gateway() {
        let dir = ready("browser-up");
        crate::agent::add(&dir, "bob", &["browser".into()], "ana", None).unwrap();
        let compose = fake();
        run(&dir, &compose, &router()).unwrap();
        let calls = compose.calls.borrow().clone();
        // The browser waits for the gateway, its only peer, so on a first
        // start it is held back with it.
        assert!(
            calls.contains(&"up gateway browser-bob".to_string()),
            "{calls:?}"
        );
        let base = calls.iter().find(|c| c.contains(" litellm ")).unwrap();
        assert!(
            base.contains(" executor-bob") && !base.contains("browser-bob"),
            "{base}"
        );
        // Afterwards they start with everything else.
        let compose = fake();
        run(&dir, &compose, &router()).unwrap();
        let calls = compose.calls.borrow().clone();
        let up = calls
            .iter()
            .find(|c| c.contains(" gateway "))
            .unwrap_or_else(|| panic!("{calls:?}"));
        assert!(
            up.contains(" executor-bob") && up.contains(" browser-bob"),
            "{up}"
        );
        let g = std::fs::read_to_string(dir.join("gateway/gateway.toml")).unwrap();
        assert!(
            g.contains("agents = [\"bob\"]"),
            "the gateway's egress proxy for bob: {g}"
        );
    }

    #[test]
    fn up_generates_the_passwords_an_older_install_lacks() {
        let dir = ready("upgrade");
        let mut s = Secrets::load(&dir).unwrap();
        for k in ["OPENWEBUI_DB_PASSWORD", "REDIS_PAPERLESS_PASSWORD"] {
            s.remove(k);
        }
        s.save(&dir).unwrap();
        let compose = fake();
        let report = run(&dir, &compose, &router()).unwrap();
        for k in ["OPENWEBUI_DB_PASSWORD", "REDIS_PAPERLESS_PASSWORD"] {
            assert!(
                report.contains(&format!("generated {k}")),
                "specs/007 FR-007: {report:?}"
            );
        }
        let s = Secrets::load(&dir).unwrap();
        let pw = s.get("OPENWEBUI_DB_PASSWORD").expect("saved");
        assert!(!report.iter().any(|l| l.contains(pw)), "never printed");
        assert_eq!(compose.calls.borrow()[1], "sql sesh", "before services");
        // Nothing missing: nothing generated.
        let report = run(&dir, &fake(), &router()).unwrap();
        assert!(!report.iter().any(|l| l.starts_with("generated")));
    }

    #[test]
    fn a_gateway_that_already_runs_without_its_keys_is_restarted_for_them() {
        // An install from before the secret store or the model channel:
        // its gateway is up, so it can't be held back.
        let dir = ready("running-gateway");
        let compose = fake();
        compose
            .services
            .borrow_mut()
            .push(crate::host::compose::ServiceState {
                service: "gateway".into(),
                state: "running".into(),
                health: "healthy".into(),
                published: vec![],
                image: String::new(),
            });
        run(&dir, &compose, &router()).unwrap();
        let calls = compose.calls.borrow().clone();
        let at = |c: &str| {
            calls
                .iter()
                .position(|x| x == c)
                .unwrap_or_else(|| panic!("no {c:?} in {calls:?}"))
        };
        let base = calls.iter().position(|c| c.contains(" litellm ")).unwrap();
        assert!(calls[base].contains(" gateway"), "{calls:?}");
        assert!(base < at("restart gateway") && at("restart gateway") < at("up gateway"));
    }

    #[test]
    fn open_webui_starts_as_soon_as_its_key_exists_and_is_waited_for_last() {
        let dir = ready("webui-early");
        // A first start: nothing of Open WebUI's before its router key.
        let (compose, http) = (fake(), router());
        run(&dir, &compose, &http).unwrap();
        let calls = compose.calls.borrow().clone();
        let at = |c: &str| {
            calls
                .iter()
                .position(|x| x == c)
                .unwrap_or_else(|| panic!("no {c:?} in {calls:?}"))
        };
        assert!(at("up litellm") < at("start open-webui"));
        assert!(at("start open-webui") < at("up gateway"));
        assert_eq!(calls.last().map(String::as_str), Some("up open-webui"));
        assert!(
            Secrets::load(&dir)
                .unwrap()
                .get("WEBUI_ROUTER_KEY")
                .is_some()
        );
        // Later: the key exists, so the router isn't waited for first.
        let compose = fake();
        run(&dir, &compose, &router()).unwrap();
        let calls = compose.calls.borrow().clone();
        assert!(!calls.contains(&"up litellm".to_string()), "{calls:?}");
        let started = calls.iter().position(|c| c == "start open-webui").unwrap();
        let waited = calls.iter().position(|c| c == "up open-webui").unwrap();
        assert!(started < waited, "{calls:?}");
    }

    #[test]
    fn later_up_restarts_only_what_changed() {
        let dir = ready("later");
        run(&dir, &fake(), &router()).unwrap();
        let compose = fake();
        let http = router();
        run(&dir, &compose, &http).unwrap();
        assert!(
            !compose
                .calls
                .borrow()
                .iter()
                .any(|c| c.starts_with("restart"))
        );
        assert!(
            http.calls
                .borrow()
                .iter()
                .any(|c| c.ends_with("/key/update"))
        );

        init::run(
            &dir,
            &InitOptions {
                inference_url: Some("http://srv/v1".into()),
                model: Some("m".into()),
                ..init::tests::real()
            },
        )
        .unwrap();
        let compose = fake();
        run(&dir, &compose, &router()).unwrap();
        let calls = compose.calls.borrow();
        assert!(calls.contains(&"restart litellm".to_string()));
        // Leaving stub mode changes the gateway's upstreams too.
        assert!(calls.contains(&"restart gateway".to_string()));
    }

    #[test]
    fn overlay_isolates_each_executor() {
        let mut f = AgentsFile::default();
        for n in ["alice", "bob"] {
            f.agents.push(sesh_core::Agent {
                owner: "ana".into(),
                name: n.into(),
                token_sha256: "0".repeat(64),
                connectors: vec!["search".into()],
                runtime: None,
                display_name: None,
                persona: None,
            });
        }
        let y = generated_overlay(&f, false);
        assert!(y.contains("executor-alice:") && y.contains("networks: [exec-alice]"));
        let gw = block(&y, "gateway");
        // #25: the gateway's executor listener binds only on these
        // networks, by its alias there; executors call that alias.
        assert!(
            gw.contains("      exec-alice:\n        aliases: [gateway-exec-alice]\n      exec-bob:\n        aliases: [gateway-exec-bob]\n"),
            "{gw}"
        );
        assert!(y.contains("SESH_GATEWAY_ADDRESS: gateway-exec-alice:7001"));
        assert_eq!(
            executor_listen(&f),
            vec!["gateway-exec-alice", "gateway-exec-bob"]
        );
        // The healthcheck asks workerd itself, not just the supervisor's port.
        assert!(y.contains("/usr/local/bin/sesh-executor-supervisor\", \"health\""));
        assert!(!y.contains("/dev/tcp"));
        assert!(y.contains("exec-bob:\n    internal: true"));
        assert!(!y.contains("kiwix"));
        assert!(generated_overlay(&f, true).contains("kiwix-serve:3.8.2@sha256:"));
        // #30: Kiwix is hardened and health-checked like the static services.
        let k = generated_overlay(&f, true);
        for want in [
            "read_only: true",
            "cap_drop: [ALL]",
            "no-new-privileges:true",
            "mem_limit:",
            "wget -q -O /dev/null http://127.0.0.1:8080/",
        ] {
            assert!(block(&k, "kiwix").contains(want), "kiwix: {want}");
        }
        assert!(generated_overlay(&AgentsFile::default(), false).contains("services: {}"));
    }

    /// Each service's volume mounts in a Compose file: (service, mount).
    fn mounts(yaml: &str) -> Vec<(String, String)> {
        let mut out = vec![];
        let (mut in_services, mut service, mut in_volumes) = (false, String::new(), false);
        for l in yaml.lines() {
            if !l.starts_with(' ') && !l.is_empty() {
                in_services = l == "services:";
                continue;
            }
            if !in_services {
                continue;
            }
            if let Some(name) = l.strip_prefix("  ").and_then(|x| x.strip_suffix(':'))
                && !name.starts_with(' ')
            {
                service = name.to_string();
                in_volumes = false;
            } else if l == "    volumes:" {
                in_volumes = true;
            } else if in_volumes && let Some(m) = l.strip_prefix("      - ") {
                out.push((service.clone(), m.trim().to_string()));
            } else if l.starts_with("    ") && !l.starts_with("      ") {
                in_volumes = false;
            }
        }
        out
    }

    #[test]
    fn the_agent_plane_mounts_nothing_writable_that_sesh_reads() {
        // Principle VI (specs/020 R7.1): what an agent's containers mount
        // from sesh's data folder is read-only, and no volume they write is
        // mounted by anything else, so agent-written files never become
        // configuration.
        let mut f = runtime_agents();
        f.agents[0].connectors.push("browser".into());
        let overlay = generated_overlay(&f, true);
        let all: Vec<(String, String)> = [
            super::COMPOSE_YAML,
            super::COMPOSE_STUB_YAML,
            super::COMPOSE_RELAX_YAML,
            overlay.as_str(),
        ]
        .iter()
        .flat_map(|y| mounts(y))
        .collect();
        let agent_plane = |s: &str| {
            s.starts_with("runtime-") || s.starts_with("executor-") || s.starts_with("browser-")
        };
        // specs/019: an agent runtime mounts nothing at all (stateless,
        // its credentials in its environment).
        assert!(
            !all.iter().any(|(s, _)| s.starts_with("runtime-")),
            "{all:?}"
        );
        assert!(
            all.iter().any(|(s, _)| s.starts_with("browser-")),
            "{all:?}"
        );
        assert!(all.iter().any(|(s, _)| s == "gateway"), "{all:?}");
        let mut agent_volumes = vec![];
        for (s, m) in all.iter().filter(|(s, _)| agent_plane(s)) {
            let source = m.split(':').next().unwrap();
            if source.starts_with("${SESH_DATA_DIR")
                || source.starts_with('/')
                || source.starts_with('.')
            {
                assert!(m.ends_with(":ro"), "{s} mounts {m} writable");
            } else {
                agent_volumes.push(source.to_string());
            }
        }
        assert!(!agent_volumes.is_empty());
        for (s, m) in all.iter().filter(|(s, _)| !agent_plane(s)) {
            let source = m.split(':').next().unwrap();
            assert!(
                !agent_volumes.iter().any(|v| v == source),
                "{s} mounts {source}, which an agent writes"
            );
        }
        // The check itself catches a writable mount.
        let bad = "services:\n  runtime-x:\n    volumes:\n      - ${SESH_DATA_DIR:?}/gateway:/opt/gateway\n";
        assert_eq!(
            mounts(bad),
            vec![(
                "runtime-x".to_string(),
                "${SESH_DATA_DIR:?}/gateway:/opt/gateway".to_string()
            )]
        );
    }

    fn runtime_agents() -> AgentsFile {
        let mut f = AgentsFile::default();
        for (n, rt) in [("house", Some("agents-sdk")), ("bob", None)] {
            f.agents.push(sesh_core::Agent {
                owner: "ana".into(),
                name: n.into(),
                token_sha256: "0".repeat(64),
                connectors: vec!["search".into()],
                runtime: rt.map(String::from),
                display_name: None,
                persona: None,
            });
        }
        f
    }

    #[test]
    fn the_gateway_is_given_each_runtimes_key_and_each_owners_chat_key_by_name() {
        // specs/022 research R1, R3: from secrets.env, never a value here.
        let y = generated_overlay(&runtime_agents(), false);
        let gw = block(&y, "gateway");
        assert!(
            gw.contains("    environment:\n      SESH_RUNTIME_KEY_HOUSE: ${AGENT_HOUSE_API_KEY:-}\n      SESH_CHAT_KEY_ANA: ${WEBUI_CHAT_KEY_ANA:-}\n    networks:\n"),
            "{gw}"
        );
        assert!(!gw.contains("BOB"), "no runtime, no key: {gw}");
        // Two runtimes of one owner: one chat key.
        let mut two = runtime_agents();
        two.agents[1].runtime = Some("agents-sdk".into());
        let gw2 = generated_overlay(&two, false);
        assert_eq!(gw2.matches("SESH_CHAT_KEY_ANA").count(), 1);
        assert_eq!(gw2.matches("SESH_RUNTIME_KEY_").count(), 2);
        // No runtime anywhere: nothing for the gateway to hold.
        let mut none = runtime_agents();
        none.agents.retain(|a| a.runtime.is_none());
        assert!(!generated_overlay(&none, false).contains("_KEY_"));
        let row = secrets::secret("AGENT_HOUSE_API_KEY").unwrap();
        assert!(row.readers.contains(&"gateway"), "the gateway reads it too");
        let row = secrets::secret("WEBUI_CHAT_KEY_ANA").unwrap();
        assert_eq!(row.readers, &["gateway"]);
        assert_eq!(secrets::chat_key("ana-maria"), "WEBUI_CHAT_KEY_ANA_MARIA");
    }

    /// Open WebUI with ana's account, answering chat-key checks with
    /// `check` and issuing `sk-chat-<n>`; `issued` counts the keys.
    fn chat_key_webui(
        check: std::rc::Rc<std::cell::Cell<u16>>,
        issued: std::rc::Rc<std::cell::Cell<u32>>,
    ) -> FakeHttp {
        FakeHttp::new(move |method, url, _| {
            if let Some(r) = crate::infisical::tests::reply(url) {
                return r;
            }
            if url.ends_with("/key/generate") {
                (200, json!({"key": "sk-client"}))
            } else if url.ends_with("/api/v1/auths/signin") {
                (200, json!({"token": "webui-admin"}))
            } else if url.ends_with("/api_key/rotate") {
                assert_eq!(method, "POST");
                assert!(url.contains("/api/v1/users/id-ana/"), "{url}");
                issued.set(issued.get() + 1);
                (200, json!({"api_key": format!("sk-chat-{}", issued.get())}))
            } else if url.ends_with("/api/v1/chats/pinned") {
                (check.get(), json!([]))
            } else if url.contains("/api/v1/users/?page=") {
                (
                    200,
                    json!({"total": 1, "users": [{"id": "id-ana", "email": "ana@example.org"}]}),
                )
            } else {
                (200, json!({}))
            }
        })
    }

    #[test]
    fn a_chat_key_is_issued_when_missing_or_refused_and_never_on_a_guess() {
        // specs/022 contracts/webui-chats.md, "Issuing keys".
        use std::cell::Cell;
        use std::rc::Rc;
        let dir = ready("chat-keys");
        crate::user::link(&dir, "ana", "ana@example.org").unwrap();
        crate::agent::add(&dir, "house", &["search".into()], "ana", Some("agents-sdk")).unwrap();
        let (check, issued) = (Rc::new(Cell::new(200)), Rc::new(Cell::new(0)));
        let http = chat_key_webui(check.clone(), issued.clone());

        // First run: ana is linked and has no key, so one is issued, and
        // the gateway is recreated with it, then the runtime restarted.
        let compose = fake();
        let report = run(&dir, &compose, &http).unwrap();
        assert_eq!(issued.get(), 1);
        let s = Secrets::load(&dir).unwrap();
        assert_eq!(s.get("WEBUI_CHAT_KEY_ANA"), Some("sk-chat-1"));
        assert!(
            report.iter().any(|l| l
                == "issued an Open WebUI chat key for ana (scheduled results post to their chats)"),
            "{report:?}"
        );
        assert!(
            !report.iter().any(|l| l.contains("sk-chat")),
            "no key in the report"
        );
        let calls = compose.calls.borrow().clone();
        let webui = calls.iter().position(|c| c == "up open-webui").unwrap();
        let again = (webui..calls.len())
            .find(|i| calls[*i] == "up gateway")
            .expect("the gateway is recreated with the key");
        assert!(
            (again..calls.len()).any(|i| calls[i] == "restart runtime-house"),
            "{calls:?}"
        );

        // Later runs: Open WebUI accepts the key, so nothing is issued and
        // nothing more is recreated for it.
        let compose = fake();
        run(&dir, &compose, &http).unwrap();
        assert_eq!(issued.get(), 1);
        let calls = compose.calls.borrow().clone();
        let webui = calls.iter().position(|c| c == "up open-webui").unwrap();
        assert!(
            !calls[webui..].iter().any(|c| c == "up gateway"),
            "{calls:?}"
        );

        // Open WebUI can't be asked: the key is left alone, with a warning.
        check.set(503);
        let report = run(&dir, &fake(), &http).unwrap();
        assert_eq!(issued.get(), 1);
        assert!(
            report
                .iter()
                .any(|l| l.starts_with("warning: couldn't check ana's Open WebUI chat key")),
            "{report:?}"
        );

        // The person replaced their key: ours is refused, so a new one is
        // issued.
        check.set(401);
        run(&dir, &fake(), &http).unwrap();
        assert_eq!(issued.get(), 2);
        assert_eq!(
            Secrets::load(&dir).unwrap().get("WEBUI_CHAT_KEY_ANA"),
            Some("sk-chat-2")
        );
    }

    #[test]
    fn nobody_gets_a_chat_key_without_a_linked_account_and_a_runtime() {
        use std::cell::Cell;
        use std::rc::Rc;
        // Not linked: ana has no Open WebUI account to issue a key for.
        let dir = ready("chat-keys-unlinked");
        crate::agent::add(&dir, "house", &["search".into()], "ana", Some("agents-sdk")).unwrap();
        let issued = Rc::new(Cell::new(0));
        let http = chat_key_webui(Rc::new(Cell::new(200)), issued.clone());
        run(&dir, &fake(), &http).unwrap();
        assert_eq!(issued.get(), 0);
        // Linked, but her agent has no runtime: nothing to post for.
        let dir = ready("chat-keys-no-runtime");
        crate::user::link(&dir, "ana", "ana@example.org").unwrap();
        crate::agent::add(&dir, "bob", &["search".into()], "ana", None).unwrap();
        run(&dir, &fake(), &http).unwrap();
        assert_eq!(issued.get(), 0);
        assert_eq!(Secrets::load(&dir).unwrap().get("WEBUI_CHAT_KEY_ANA"), None);
    }

    #[test]
    fn a_runtime_agent_gets_its_container_and_is_reached_through_the_gateway() {
        let y = generated_overlay(&runtime_agents(), false);
        let h = block(&y, "runtime-house");
        assert!(
            h.contains("networks: [agent-house, agent-house-model]"),
            "{h}"
        );
        assert!(
            !y.contains("runtime-bob"),
            "an identity-only agent gets no runtime"
        );
        // The gateway is on the agent's own network and on `chat`, with its
        // aliases there (specs/009 R5, specs/010 R2).
        let gw = block(&y, "gateway");
        assert!(
            gw.contains("      agent-house:\n        aliases: [gateway-agent-house]\n"),
            "{gw}"
        );
        assert!(
            gw.contains("      chat:\n        aliases: [gateway-chat]\n"),
            "{gw}"
        );
        assert!(!gw.contains("agent-house-model"));
        assert!(block(&y, "litellm").contains("networks: [agent-house-model]"));
        let ow = block(&y, "open-webui");
        assert!(
            !ow.contains("networks:"),
            "Open WebUI reaches no runtime directly: {ow}"
        );
        assert!(
            ow.contains("OPENAI_API_BASE_URLS: \"http://litellm:4000/v1;http://gateway-chat:7003/agent/house/v1\""),
            "{ow}"
        );
        assert!(
            ow.contains(
                "OPENAI_API_KEYS: \"${WEBUI_ROUTER_KEY:-pending};${AGENT_HOUSE_API_KEY:-pending}\""
            ),
            "{ow}"
        );
        assert!(ow.contains("ENABLE_FORWARD_USER_INFO_HEADERS: \"true\""));
        assert!(
            ow.contains("FORWARD_USER_INFO_HEADER_JWT_SECRET: ${WEBUI_JWT_SECRET:?run sesh up}")
        );
        for n in ["agent-house", "agent-house-model"] {
            assert!(
                y.contains(&format!("\n  {n}:\n    internal: true\n")),
                "{n}"
            );
        }
        assert!(!y.contains("agent-house-chat"));
        // specs/019: a runtime keeps nothing, so it has no volume.
        assert!(!y.contains("runtime-house-data"), "{y}");
        // Without runtimes, Open WebUI and LiteLLM aren't touched.
        let mut f = runtime_agents();
        f.agents[0].runtime = None;
        let y = generated_overlay(&f, false);
        assert!(!y.contains("open-webui:") && !y.contains("litellm:") && !y.contains("volumes:"));
    }

    #[test]
    fn an_agent_with_the_browser_gets_a_hardened_browser_on_its_own_network() {
        let mut f = runtime_agents();
        f.agents[1].connectors.push("browser".into());
        let y = generated_overlay(&f, false);
        let b = block(&y, "browser-bob");
        for want in [
            "networks: [browser-bob]",
            "read_only: true",
            "cap_drop: [ALL]",
            "no-new-privileges:true",
            "SESH_PROXY: http://gateway-browser-bob:7004",
            "browser-bob-profile:/profile",
        ] {
            assert!(b.contains(want), "{want}: {b}");
        }
        assert!(!b.contains("ports:"));
        assert!(y.contains("\n  browser-bob:\n    internal: true\n"));
        let gw = block(&y, "gateway");
        assert!(
            gw.contains("      browser-bob:\n        aliases: [gateway-browser-bob]\n"),
            "{gw}"
        );
        assert!(
            !y.contains("browser-house:"),
            "only agents granted the browser"
        );
    }

    #[test]
    fn the_gateway_listens_on_each_runtimes_alias_only() {
        assert_eq!(
            agent_listen(&runtime_agents()),
            vec!["gateway-agent-house".to_string()]
        );
    }

    #[test]
    fn the_gateway_gets_its_own_router_key_for_its_own_aliases_only() {
        // specs/026 FR-009, research R1 and R2.
        let dir = ready("channel-key");
        let seen = std::rc::Rc::new(std::cell::RefCell::new(vec![]));
        let seen2 = seen.clone();
        let http = FakeHttp::new(move |_, url, body| {
            if let Some(r) = crate::infisical::tests::reply(url) {
                return r;
            }
            if url.ends_with("/key/generate") {
                let b = body.unwrap();
                seen2.borrow_mut().push((
                    b["key_alias"].as_str().unwrap().to_string(),
                    b["models"].clone(),
                ));
                let key = format!("sk-{}", b["key_alias"].as_str().unwrap());
                (200, json!({"key": key}))
            } else if url.ends_with("/api/v1/auths/signin") {
                (200, json!({"token": "webui-admin"}))
            } else if url.contains("/api/v1/users/") {
                (200, json!({"total": 0, "users": []}))
            } else {
                (200, json!({}))
            }
        });
        let compose = fake();
        run(&dir, &compose, &http).unwrap();
        let seen = seen.borrow();
        let models = |alias: &str| {
            seen.iter()
                .find(|(a, _)| a == alias)
                .unwrap_or_else(|| panic!("no key for {alias}: {seen:?}"))
                .1
                .clone()
        };
        assert_eq!(
            models("sesh-gateway"),
            json!(["sesh-embed", "sesh-rerank", "sesh-vision"])
        );
        assert_eq!(models("open-webui"), json!(["agent-main"]));
        assert_eq!(models("sesh-eval"), json!(["agent-main"]));
        assert_eq!(
            Secrets::load(&dir).unwrap().get("GATEWAY_ROUTER_KEY"),
            Some("sk-sesh-gateway")
        );
        // The gateway's settings name the aliases it may ask for.
        let gw: sesh_core::GatewaySettings = toml::from_str(
            &std::fs::read_to_string(crate::agent::gateway_dir(&dir).join("gateway.toml")).unwrap(),
        )
        .unwrap();
        assert_eq!(
            gw.channel.aliases,
            ["sesh-embed", "sesh-rerank", "sesh-vision"]
        );
        assert!(COMPOSE_YAML.contains("SESH_CHANNEL_KEY: ${GATEWAY_ROUTER_KEY:-}"));
        let row = secrets::secret("GATEWAY_ROUTER_KEY").unwrap();
        assert_eq!(row.readers, ["gateway"]);
    }
}

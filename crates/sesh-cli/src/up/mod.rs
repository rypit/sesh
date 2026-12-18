//! `sesh up` and `sesh down` (contracts/cli.md of features 001 and 002).
//!
//! Order: missing passwords → postgres → the logins and databases (each
//! service's login and database, then the gateway's schema from its
//! image: specs/007, ADR 0043 d25) → each service's Redis, the alias
//! router, search, the gateway and one executor per agent → the
//! restricted router key for Open WebUI → Open WebUI. Open WebUI never
//! receives the router's master key; executors receive no secrets at all.

use crate::agent;
use crate::config::Config;
use crate::host::compose::Compose;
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

/// What the gateway database holds of the schema: the steps `sesh up`
/// applied, by part and number (`schema_steps`, which only the superuser
/// writes and the gateway can't read).
#[derive(Debug, PartialEq)]
pub enum Recorded {
    /// No gateway database yet, or one with nothing in it: a new install.
    Fresh,
    /// The steps applied, as `part/n`.
    Steps(Vec<(String, u32)>),
    /// A gateway database with tables but no record of its steps: one from
    /// before this schema, which nothing migrates (ADR 0043 d30).
    Unrecorded,
}

/// The one read of what the gateway database holds.
pub const RECORDED_SQL: &str = "SELECT CASE WHEN to_regclass('public.schema_steps') IS NULL \
THEN 'tables ' || (SELECT count(*) FROM pg_tables WHERE schemaname = 'public') \
ELSE 'steps ' || coalesce((SELECT string_agg(part || '/' || n, ' ' ORDER BY part, n) FROM schema_steps), '') END;";

pub fn recorded_schema(compose: &dyn Compose) -> Result<Recorded> {
    let n = compose.exec_sql(
        "sesh",
        "SELECT count(*) FROM pg_database WHERE datname = 'gateway';",
    )?;
    if n.trim().is_empty() || n.trim() == "0" {
        return Ok(Recorded::Fresh);
    }
    let out = compose.exec_sql("gateway", RECORDED_SQL)?;
    let out = out.trim();
    let bad = || anyhow::anyhow!("can't read which schema steps the gateway database holds");
    if let Some(n) = out.strip_prefix("tables ") {
        return match n.trim().parse::<u32>().map_err(|_| bad())? {
            0 => Ok(Recorded::Fresh),
            _ => Ok(Recorded::Unrecorded),
        };
    }
    let Some(list) = out.strip_prefix("steps") else {
        return Err(bad());
    };
    let steps = list
        .split_whitespace()
        .map(|w| {
            let (part, n) = w.split_once('/').ok_or_else(bad)?;
            Ok((part.to_string(), n.parse::<u32>().map_err(|_| bad())?))
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(Recorded::Steps(steps))
}

/// Runs one step and records it, in one transaction.
pub fn step_sql(step: &crate::gateway_image::Step) -> Result<String> {
    if !sesh_core::valid_feature_id(&step.part) {
        bail!("a schema part's name isn't plain: {:?}", step.part);
    }
    Ok(format!(
        "BEGIN;\n{}\nINSERT INTO schema_steps (part, n, sesh) VALUES ('{}', {}, '{}');\nCOMMIT;\n",
        step.sql,
        step.part,
        step.n,
        sesh_core::VERSION
    ))
}

/// The newest backup's path, for a refusal's fix.
fn newest_backup(dir: &Path) -> String {
    let mut all: Vec<String> = std::fs::read_dir(dir.join(crate::backup::DIR))
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("sesh-") && n.ends_with(crate::backup::SUFFIX))
        .collect();
    all.sort();
    all.last()
        .map(|n| format!("{}/{n}", crate::backup::DIR))
        .unwrap_or_else(|| "your newest backup".into())
}

/// The logins and databases (`gateway.sql`, then `owners.sql` in each
/// service database) with this install's passwords (on stdin as psql
/// variables, never on a command line); `sesh up` and `sesh restore` run it.
pub fn databases_for(secrets: &Secrets) -> Result<String> {
    let gateway_pw = secrets
        .get("GATEWAY_DB_PASSWORD")
        .context("GATEWAY_DB_PASSWORD missing; run `sesh init`")?;
    let sweeper_pw = secrets
        .get("SWEEPER_DB_PASSWORD")
        .context("SWEEPER_DB_PASSWORD missing; run `sesh init`")?;
    let service_pws = SERVICE_DATABASES
        .iter()
        .map(|(role, key)| {
            secrets
                .get(key)
                .map(|pw| (*role, pw))
                .with_context(|| format!("{key} missing; run `sesh init`"))
        })
        .collect::<Result<Vec<_>>>()?;
    databases_sql(gateway_pw, sweeper_pw, &service_pws)
}

/// The gateway's two logins' passwords (its own and the sweeper's,
/// specs/086) and each service's, then the SQL.
pub fn databases_sql(
    gateway_pw: &str,
    sweeper_pw: &str,
    services: &[(&str, &str)],
) -> Result<String> {
    let mut out = String::new();
    let gateway = [("gateway", gateway_pw), ("sweeper", sweeper_pw)];
    for (name, pw) in gateway.into_iter().chain(services.iter().copied()) {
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
    // An engine older than 28 would make the internal networks without the
    // `isolated` gateway mode and say nothing (ADR 0052): stop first.
    if let crate::host::compose::Engine::Version(v) = compose.engine()
        && crate::setup::too_old(&v)
    {
        bail!(
            "Docker Engine {v} is too old: sesh needs {} or later, for networks with no address on the host's side. Update Docker, then run `sesh up` again",
            crate::setup::MINIMUM_ENGINE
        );
    }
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
        // specs/068: a server on another machine needs its key.
        if let Some(why) = crate::init::inference_key_problem(&config, &|v| std::env::var(v).ok()) {
            bail!("{why}");
        }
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
        // A generated key missing from secrets.env (`sesh init` writes them
        // all; one removed by hand) is made again.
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
        // Every agent is a user's (specs/016 FR-008) and runs on sesh's
        // runtime or none: anything else stops `sesh up` before anything
        // changes.
        let mut wrong = agent::ownerless(dir)?;
        wrong.extend(agent::unknown_runtimes(dir)?);
        if !wrong.is_empty() {
            bail!("{}", wrong.join("\n"));
        }
        let agents = agent::load(dir)?;
        Ok(Up {
            dir,
            compose,
            http,
            config,
            secrets,
            agents,
            report,
        })
    }

    /// The router's config, the Compose files, the gateway's settings and
    /// the approval channels' config.
    fn write_files(&mut self) -> Result<Written> {
        let dir = self.dir;
        let stack = crate::inference_stack::selected(&self.config)?;
        // The inference server through the router's forwarder (specs/073).
        let litellm = render::litellm_config_with(&crate::ways_out::routed(&self.config)?, &stack);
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

    /// Postgres, the logins and databases and the login rules, before any service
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

    /// The gateway's schema, from the gateway image (ADR 0043 d25, d30):
    /// refuses a database holding a step the image doesn't know (data
    /// newer than this sesh) or one from before this schema, naming the
    /// newest backup; backs up first when an existing database has steps
    /// due; then the logins and databases, each due step
    /// once, in order, recorded with it, and every part's rights.
    fn schema(&mut self) -> Result<()> {
        let compose = self.compose;
        let image = crate::gateway_image::schema(compose)?;
        let recorded = recorded_schema(compose)?;
        let have: Vec<(String, u32)> = match &recorded {
            Recorded::Fresh => vec![],
            Recorded::Steps(s) => s.clone(),
            Recorded::Unrecorded => {
                return Err(secrets::refuse(format!(
                    "the gateway database is from before this sesh's schema, which nothing migrates: back it up, remove the stack's data, and start fresh, or restore {}",
                    newest_backup(self.dir)
                )));
            }
        };
        let unknown: Vec<String> = have
            .iter()
            .filter(|(p, n)| !image.has(p, *n))
            .map(|(p, n)| format!("{p} step {n}"))
            .collect();
        if !unknown.is_empty() {
            return Err(secrets::refuse(format!(
                "the stored data is newer than this sesh: its gateway image ({}) doesn't know {}; install the newer sesh and its image, or restore {}",
                compose.gateway_image(),
                unknown.join(", "),
                newest_backup(self.dir)
            )));
        }
        let due: Vec<&crate::gateway_image::Step> = image
            .steps
            .iter()
            .filter(|s| !have.iter().any(|(p, n)| *p == s.part && *n == s.n))
            .collect();
        if !have.is_empty() && !due.is_empty() {
            let w = crate::backup::backup_unlocked(self.dir, compose, crate::backup::PRE_UPGRADE)?;
            self.report.push(format!(
                "backed up to {} before the schema's new steps",
                w.path.strip_prefix(self.dir).unwrap_or(&w.path).display()
            ));
        }
        compose.exec_sql("sesh", &databases_for(&self.secrets)?)?;
        for st in &due {
            compose.exec_sql("gateway", &step_sql(st)?)?;
        }
        if !due.is_empty() {
            self.report.push(if have.is_empty() {
                format!("schema made ({} steps)", due.len())
            } else {
                format!(
                    "schema: {}",
                    due.iter()
                        .map(|s| format!("{} step {}", s.part, s.n))
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            });
        }
        let rights: String = image.rights.iter().map(|(_, r)| r.as_str()).collect();
        if !rights.is_empty() {
            compose.exec_sql("gateway", &rights)?;
        }
        // The index's vector column, at the embedding model's size
        // (specs/027): the schema itself names none.
        if let Some(n) = compose::effective_gateway(&self.config).search.dimensions {
            compose.exec_sql("gateway", &vector_column_sql(n))?;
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
            .filter(|a| a.scripts)
            .map(|a| format!("executor-{}", a.id))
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
            // Their ports and ways out (specs/073): Compose would start
            // each with its service; named, so each is waited for too.
            "router-port",
            "ntfy-port",
            "ntfy-out",
            "searxng-out",
            "feeds-out",
        ];
        if crate::ways_out::household_router_out(&self.config)?.is_some() {
            base.push(crate::layout::ROUTER_OUT);
        }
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
            .filter(|a| a.features.iter().any(|c| c == "browser"))
            .map(|a| format!("browser-{}", a.id))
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
        if !self.config.voice_aliases().is_empty()
            && self.secrets.get(secrets::VOICE_ROUTER_KEY).is_none()
        {
            // Voice turned on (specs/095): its key too is made before
            // Open WebUI starts with it in its environment.
            compose.up(&["litellm"])?;
            self.voice_router_key()?;
        }
        compose.start(&["open-webui"])?;
        compose.up(&base)?;
        let cdir = dir.join("compose");
        // The secret store: bootstrap once, then the gateway restarts with its
        // own credentials (specs/004 research.md R5).
        let mut gateway_restarted = false;
        // Infisical's loopback port is open only for this (specs/067).
        crate::infisical::with_port(compose, || {
            // Each value is saved as it arrives, so a failed step resumes
            // (specs/014 FR-001).
            let hint = secrets::backup_hint(dir, secrets::INFISICAL_ADMIN_TOKEN);
            if crate::infisical::ensure(self.http, &mut self.secrets, &hint, &mut |s| s.save(dir))?
            {
                if !hold_gateway {
                    compose.restart("gateway")?;
                    gateway_restarted = true;
                }
                self.report
                    .push("set up the secret store; only the gateway can read it".into());
            }
            Ok(())
        })?;
        // Outside the port's window: this `up` (with --remove-orphans)
        // names every service but the port.
        if hold_gateway {
            self.gateway_router_key()?;
            compose.up(&with_gateway)?;
        }
        crate::infisical::with_port(compose, || {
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
            Ok(())
        })?;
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
            EVAL_KEY_LABEL,
            "the eval's",
            &aliases,
        )?;
        self.voice_router_key()?;
        Ok(())
    }

    /// Open WebUI's key for speech (specs/095 FR-006 to FR-008): limited
    /// to the voice aliases that are set and the audio route of each.
    /// Made if missing, else brought in step; with no voice alias it is
    /// deleted at the router and taken out of the secrets file. It is
    /// never updated to an empty list of models, which the router reads
    /// as every model.
    fn voice_router_key(&mut self) -> Result<()> {
        let (_, url, master) = self.router();
        let aliases = self.config.voice_aliases();
        let routes: Vec<&str> = aliases
            .iter()
            .filter_map(|a| sesh_core::voice_route(a))
            .collect();
        match (
            self.secrets
                .get(secrets::VOICE_ROUTER_KEY)
                .map(str::to_string),
            aliases.is_empty(),
        ) {
            (None, true) => {}
            (Some(key), true) => {
                delete_client_key(self.http, &url, &master, &key)?;
                self.secrets.remove(secrets::VOICE_ROUTER_KEY);
                self.secrets.save(self.dir)?;
                self.report
                    .push("voice is off: deleted Open WebUI's voice router key".into());
            }
            (None, false) => {
                let key = create_client_key(
                    self.http,
                    &url,
                    &master,
                    crate::webui::voice::KEY_LABEL,
                    &aliases,
                    &routes,
                )?;
                self.secrets.set(secrets::VOICE_ROUTER_KEY, &key);
                self.secrets.save(self.dir)?;
                self.report.push(
                    "created Open WebUI's voice router key (limited to the voice aliases and their audio routes)"
                        .into(),
                );
            }
            (Some(key), false) => {
                update_client_key(self.http, &url, &master, &key, &aliases, &routes)?;
            }
        }
        Ok(())
    }

    /// A client's router key, limited to the chat aliases: made if
    /// missing, else brought in step with them.
    fn client_key(&mut self, name: &str, label: &str, who: &str, aliases: &[&str]) -> Result<()> {
        let (_, url, master) = self.router();
        match self.secrets.get(name) {
            None => {
                let key = create_client_key(self.http, &url, &master, label, aliases, CHAT_ROUTES)?;
                self.secrets.set(name, &key);
                self.secrets.save(self.dir)?;
                self.report
                    .push(format!("created {who} router key (limited to the aliases)"));
            }
            Some(key) => {
                let key = key.to_string();
                update_client_key(self.http, &url, &master, &key, aliases, CHAT_ROUTES)?;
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
                let key = create_client_key(
                    self.http,
                    &url,
                    &master,
                    GATEWAY_KEY_LABEL,
                    &channel,
                    GATEWAY_ROUTES,
                )?;
                self.secrets.set(secrets::GATEWAY_ROUTER_KEY, &key);
                self.secrets.save(self.dir)?;
                self.report.push(
                    "created the gateway's router key (limited to its own sesh- aliases)".into(),
                );
                Ok(true)
            }
            Some(key) => {
                let key = key.to_string();
                update_client_key(self.http, &url, &master, &key, &channel, GATEWAY_ROUTES)?;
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
            let name = secrets::agent_key(&a.id, secrets::ROUTER_KEY);
            match self.secrets.get(&name) {
                None => {
                    let key = create_client_key(
                        http,
                        &url,
                        &master,
                        &format!("agent-{}", a.id),
                        &aliases,
                        CHAT_ROUTES,
                    )?;
                    self.secrets.set(&name, &key);
                    self.secrets.save(dir)?;
                    self.report.push(format!(
                        "created {}'s router key (limited to the aliases)",
                        crate::agent::reference(a)
                    ));
                }
                Some(key) => update_client_key(http, &url, &master, key, &aliases, CHAT_ROUTES)?,
            }
        }
        // A removed agent's router key (its API key went with `sesh agent remove`).
        let keep: Vec<String> = runtimes
            .iter()
            .map(|a| secrets::agent_key(&a.id, secrets::ROUTER_KEY))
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
                .map(|a| crate::runtime::service(&a.id))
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
                    crate::agent::reference(a),
                    a.runtime.as_deref().unwrap_or_default()
                ));
            }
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
                compose.restart(&crate::runtime::service(&a.id))?;
            }
        }
        // A removed agent's networks: Compose doesn't remove a network it no
        // longer declares.
        let wanted: Vec<String> = self
            .agents
            .agents
            .iter()
            .filter(|a| a.runtime.is_some())
            .flat_map(|a| crate::runtime::networks(&a.id))
            .collect();
        for n in compose.project_networks()? {
            if n.starts_with("agent-") && !wanted.contains(&n) {
                compose.remove_network_if_unused(&n)?;
            }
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

/// The two keys an eval run uses on a router: the harness's, as
/// `EVAL_ROUTER_KEY` is, and its gateway's, as `GATEWAY_ROUTER_KEY` is.
pub(crate) struct EvalRouterKeys {
    pub eval: String,
    pub gateway: String,
}

/// Makes them on the eval's own router (test-only, ADR 0043 d34) exactly
/// as `sesh up` makes the household's: the same labels, the eval's key
/// limited to the chat aliases and the gateway's to its own `sesh-`
/// aliases.
pub(crate) fn eval_router_keys(
    http: &dyn Http,
    url: &str,
    master: &str,
    config: &Config,
) -> Result<EvalRouterKeys> {
    let chat = config.chat_aliases();
    let channel = compose::channel_aliases(config)?;
    fn refs(v: &[String]) -> Vec<&str> {
        v.iter().map(String::as_str).collect()
    }
    Ok(EvalRouterKeys {
        eval: create_client_key(http, url, master, EVAL_KEY_LABEL, &refs(&chat), CHAT_ROUTES)?,
        gateway: create_client_key(
            http,
            url,
            master,
            GATEWAY_KEY_LABEL,
            &refs(&channel),
            GATEWAY_ROUTES,
        )?,
    })
}

/// The routes a client's router key may call (specs/073 US4): a chat
/// client lists its models and chats, nothing of the router's own API.
const CHAT_ROUTES: &[&str] = &["/v1/chat/completions", "/v1/models"];
/// The routes the gateway's model channel calls (specs/026): one for each
/// kind of channel alias.
const GATEWAY_ROUTES: &[&str] = &[
    sesh_core::ChannelKind::Text.route(),
    sesh_core::ChannelKind::Vectors.route(),
    sesh_core::ChannelKind::Scores.route(),
];

/// The router's labels for the eval's and the gateway's keys.
const EVAL_KEY_LABEL: &str = "sesh-eval";
const GATEWAY_KEY_LABEL: &str = "sesh-gateway";

/// How often a key call is made of a router whose database is away
/// (503), and how long between: about a minute in all.
const ROUTER_TRIES: u32 = 30;

fn router_pause() -> std::time::Duration {
    // A test's fake router answers at once.
    std::time::Duration::from_secs(if cfg!(test) { 0 } else { 2 })
}

/// A call of the router's key API. The router keeps its keys in
/// Postgres, and answers 503 while that link is down: for a moment
/// after Postgres is recreated, as when its password rotates. That
/// answer is asked again, a bounded while; any other is the caller's.
fn router_post(
    http: &dyn Http,
    url: &str,
    master: &str,
    body: &Value,
) -> Result<crate::host::http::Reply> {
    let mut tries = 1;
    loop {
        let r = http.post(url, Some(master), body)?;
        if r.status != 503 || tries >= ROUTER_TRIES {
            return Ok(r);
        }
        tries += 1;
        std::thread::sleep(router_pause());
    }
}

fn create_client_key(
    http: &dyn Http,
    url: &str,
    master: &str,
    alias: &str,
    models: &[&str],
    routes: &[&str],
) -> Result<String> {
    let body = json!({"key_alias": alias, "models": models, "allowed_routes": routes});
    let r = router_post(http, &format!("{url}/key/generate"), master, &body)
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
    let r = router_post(
        http,
        &format!("{url}/key/update"),
        master,
        &json!({"key": key, "key_alias": alias}),
    )?;
    if r.status != 200 {
        bail!("router refused to rename a key ({}): {}", r.status, r.body);
    }
    Ok(())
}

pub(crate) fn delete_client_key(http: &dyn Http, url: &str, master: &str, key: &str) -> Result<()> {
    let r = router_post(
        http,
        &format!("{url}/key/delete"),
        master,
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
    routes: &[&str],
) -> Result<()> {
    let r = router_post(
        http,
        &format!("{url}/key/update"),
        master,
        &json!({"key": key, "models": models, "allowed_routes": routes}),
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
    fn a_router_whose_database_is_away_for_a_moment_is_asked_again() {
        // L-OPS-022: Postgres is recreated when its password rotates, and
        // the router answers 503 "retry shortly" until its database link
        // is back. Every key call waits for it, a bounded while.
        use std::cell::Cell;
        for path in ["/key/generate", "/key/update", "/key/delete"] {
            let asked = std::rc::Rc::new(Cell::new(0));
            let n = asked.clone();
            let http = crate::host::fake::FakeHttp::new(move |_, _, _| {
                n.set(n.get() + 1);
                if n.get() < 3 {
                    (503, json!({"error": {"type": "no_db_connection"}}))
                } else {
                    (200, json!({"key": "sk-client"}))
                }
            });
            match path {
                "/key/generate" => {
                    create_client_key(&http, "http://r", "m", "a", &["agent-main"], CHAT_ROUTES)
                        .unwrap();
                }
                "/key/update" => {
                    update_client_key(&http, "http://r", "m", "k", &["agent-main"], CHAT_ROUTES)
                        .unwrap();
                    retire_client_key(&http, "http://r", "m", "k", "old").unwrap();
                }
                _ => delete_client_key(&http, "http://r", "m", "k").unwrap(),
            }
            assert!(asked.get() >= 3, "{path}: asked {} times", asked.get());
        }
        // A router that stays away is given up on, with its answer.
        let asked = std::rc::Rc::new(Cell::new(0));
        let n = asked.clone();
        let http = crate::host::fake::FakeHttp::new(move |_, _, _| {
            n.set(n.get() + 1);
            (503, json!({"error": {"type": "no_db_connection"}}))
        });
        let e = update_client_key(&http, "http://r", "m", "k", &["agent-main"], CHAT_ROUTES)
            .unwrap_err();
        assert!(e.to_string().contains("503"), "{e}");
        assert_eq!(asked.get(), ROUTER_TRIES);
        // Any other refusal is not asked again.
        let asked = std::rc::Rc::new(Cell::new(0));
        let n = asked.clone();
        let http = crate::host::fake::FakeHttp::new(move |_, _, _| {
            n.set(n.get() + 1);
            (401, json!({}))
        });
        assert!(
            update_client_key(&http, "http://r", "m", "k", &["agent-main"], CHAT_ROUTES).is_err()
        );
        assert_eq!(asked.get(), 1);
    }

    #[test]
    fn an_engine_older_than_28_stops_up_before_anything_changes() {
        // ADR 0052: an older engine would make the internal networks
        // without the `isolated` gateway mode, and say nothing.
        let dir = ready("old-engine");
        let compose = fake();
        *compose.engine.borrow_mut() = Some(crate::host::compose::Engine::Version("27.5.1".into()));
        let e = run(&dir, &compose, &router()).unwrap_err().to_string();
        assert!(
            e.contains("27.5.1 is too old") && e.contains("28 or later"),
            "{e}"
        );
        assert!(
            compose.calls.borrow().is_empty(),
            "{:?}",
            compose.calls.borrow()
        );
    }

    #[test]
    fn an_install_without_its_inference_configuration_doesnt_start() {
        // specs/029 US2: a configuration naming only a chat model.
        let dir = ready("incomplete");
        let mut c = Config::load(&dir).unwrap();
        c.inference.base_url = "http://host.docker.internal:8080/v1".into();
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
    fn stub_mode_gives_no_feature_a_home() {
        // specs/053: there is no home; an agent gives the place it means.
        let mut c = Config::load(&ready("home-stub")).unwrap();
        c.inference.base_url = crate::init::STUB_URL.into();
        let g = effective_gateway(&c);
        for (f, section) in &g.features {
            assert!(section.get("latitude").is_none(), "{f}");
            assert!(section.get("longitude").is_none(), "{f}");
        }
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
        assert!(!g.features.contains_key("memory"));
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
            (
                &g.features["memory"]["min_similarity"],
                g.search.min_similarity
            ),
            (&json!(0.2), 0.2)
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
        // ADR 0009, specs/073: the household's Miniflux reaches public
        // addresses only, through its proxy; only a relaxed stub stack's
        // proxy opens the fake publisher too.
        let y = super::COMPOSE_YAML;
        assert!(!y.contains("FETCHER_ALLOW_PRIVATE_NETWORKS"));
        assert!(block(y, "miniflux").contains("      HTTPS_PROXY: http://feeds-out:3128\n"));
        assert!(block(y, "feeds-out").contains("    command: [\"proxy\", \"3128\", \"public\"]\n"));
        let r = super::COMPOSE_RELAX_YAML;
        assert!(!r.contains("FETCHER_ALLOW_PRIVATE_NETWORKS"));
        assert!(r.contains(
            "  feeds-out:\n    command: [\"proxy\", \"3128\", \"public\", \"stub-llm:8000\"]\n"
        ));
    }

    #[test]
    fn searxng_and_ntfy_go_out_only_through_their_proxies() {
        // specs/073 US1.
        let y = super::COMPOSE_YAML;
        assert!(
            block(y, "searxng-out").contains("    command: [\"proxy\", \"3128\", \"public:brave.com\", \"public:duckduckgo.com\", \"public:wikipedia.org\"]\n")
        );
        assert!(
            super::SEARXNG_SETTINGS
                .contains("outgoing:\n  proxies:\n    all://:\n      - http://searxng-out:3128\n")
        );
        assert!(block(y, "ntfy").contains("      HTTPS_PROXY: http://ntfy-out:3128\n"));
        // Opens nothing until `sesh up` names ntfy's upstream.
        assert!(block(y, "ntfy-out").contains("    command: [\"proxy\", \"3128\", \"none\"]\n"));
        for (proxy, _) in crate::layout::PROXIES {
            let b = block(y, proxy);
            assert!(b.contains("    <<: *proxy\n"), "{proxy}");
            assert!(
                !b.contains("ports:") && !b.contains("environment:") && !b.contains("volumes:"),
                "{proxy}"
            );
        }
        assert!(
            !y.contains("host-gateway"),
            "no service reaches the host by name"
        );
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
        // A variable, or a proxy's command (specs/073).
        let yaml_names = super::COMPOSE_RELAX_YAML
            .lines()
            .map(str::trim_start)
            .filter(|l| {
                l.starts_with(|c: char| c.is_ascii_uppercase()) || l.starts_with("command:")
            })
            .count();
        assert_eq!(
            yaml_names, 2,
            "compose.relax.yaml sets something TEST_RELAXATIONS doesn't list"
        );
    }

    #[test]
    fn the_databases_give_every_service_its_own_role_and_passes_passwords_as_variables() {
        let pws = passwords();
        let refs: Vec<(&str, &str)> = pws.iter().map(|(r, p)| (*r, p.as_str())).collect();
        let sql = databases_sql("gw-pw-1", "sw-pw-1", &refs).unwrap();
        let (head, rest) = sql
            .split_once(GATEWAY_SQL)
            .expect("the SQL follows the variables");
        assert!(head.contains("\\set gateway_pw 'gw-pw-1'\n"), "{head}");
        assert!(head.contains("\\set sweeper_pw 'sw-pw-1'\n"), "{head}");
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
                "specs/007 R2: the ownership pass runs in {role}'s database"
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
                format!("REVOKE CONNECT ON DATABASE {role} FROM PUBLIC;"),
                format!("GRANT CONNECT ON DATABASE {role} TO {role};"),
            ] {
                assert!(m.contains(&needle), "specs/007 R1: {needle}");
            }
        }
        // Built as if fresh (ADR 0043 d30): each database is made with its
        // owner, and nothing hands over an earlier version's.
        assert!(!m.contains("ALTER DATABASE"), "no hand-over of a database");
        // The roles exist before their databases are created.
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
        // FR-009: the gateway's login gets only its database here; its
        // rights are the schema's, from the gateway image.
        let grants: Vec<&str> = m
            .lines()
            .filter(|l| l.contains("TO sesh_gateway"))
            .collect();
        assert_eq!(
            grants,
            vec!["GRANT CONNECT ON DATABASE gateway TO sesh_gateway;"]
        );
        // No table of the gateway's but the record of its steps.
        assert_eq!(m.matches("CREATE TABLE").count(), 1);
        assert!(m.contains("CREATE TABLE IF NOT EXISTS schema_steps ("));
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
                databases_sql("ok", "ok", &[("openwebui", bad)]).is_err(),
                "{bad:?}"
            );
            assert!(databases_sql(bad, "ok", &[]).is_err(), "{bad:?}");
            assert!(databases_sql("ok", bad, &[]).is_err(), "{bad:?}");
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
        let anchor = |name: &str| {
            let i = COMPOSE_YAML.find(&format!("x-{name}: &{name}\n")).unwrap();
            let j = COMPOSE_YAML[i..].find("\n\n").unwrap();
            COMPOSE_YAML[i..i + j].to_string()
        };
        let mut all = service_blocks(COMPOSE_YAML);
        all.insert(
            "stub-llm".into(),
            service_blocks(COMPOSE_STUB_YAML)["stub-llm"].clone(),
        );
        // A household's forwarder to its inference server (specs/073).
        let household = Config::new("http://host.docker.internal:8000/v1", "m");
        all.insert(
            crate::layout::ROUTER_OUT.into(),
            service_blocks(&crate::ways_out::overlay(&household).unwrap())
                [crate::layout::ROUTER_OUT]
                .clone(),
        );
        assert!(all.len() >= 13, "{:?}", all.keys());
        for (name, block) in &all {
            let b = match ["redis", "forwarder", "proxy"]
                .into_iter()
                .find(|a| block.contains(&format!("<<: *{a}")))
            {
                Some(a) => format!("{block}{}", anchor(a)),
                None => block.clone(),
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

    /// Every `internal: true` network in `y` and whether it is isolated
    /// (specs/054): its `driver_opts` set the IPv4 gateway mode `isolated`,
    /// directly or through compose.yaml's `*isolated` anchor.
    fn internal_networks(y: &str) -> Vec<(String, bool)> {
        let Some(i) = y.find("\nnetworks:\n") else {
            return vec![];
        };
        let body = &y[i + "\nnetworks:\n".len()..];
        let mut out = vec![];
        let mut name: Option<String> = None;
        let mut block = String::new();
        let mut flush = |name: &Option<String>, block: &str| {
            if let Some(n) = name
                && block.contains("    internal: true\n")
            {
                let isolated = block.contains("    driver_opts: *isolated\n")
                    || block.contains("    driver_opts:\n")
                        && block.contains(&format!("      {}\n", super::compose::ISOLATED));
                out.push((n.clone(), isolated));
            }
        };
        for line in body.lines() {
            if !line.starts_with(' ') && !line.trim().is_empty() {
                break;
            }
            if let Some(n) = line.strip_prefix("  ").and_then(|l| l.strip_suffix(':'))
                && !n.starts_with(' ')
                && !n.starts_with('#')
            {
                flush(&name, &block);
                name = Some(n.to_string());
                block.clear();
                continue;
            }
            block.push_str(line);
            block.push('\n');
        }
        flush(&name, &block);
        out
    }

    #[test]
    fn every_internal_network_is_isolated() {
        // specs/054 FR-002: no internal network sesh defines has an
        // address on the host's side, so a container on internal networks
        // only reaches nothing of the host's (the Docker VM's included).
        assert!(
            COMPOSE_YAML.contains(&format!("x-isolated: &isolated\n  {}\n", compose::ISOLATED)),
            "compose.yaml's anchor"
        );
        let mut agents = runtime_agents();
        agents.agents[0].scripts = true;
        agents.agents[0].features.push("browser".into());
        let overlay = compose::generated_overlay(&agents, true);
        let ways_out =
            crate::ways_out::overlay(&Config::new("http://192.168.1.20:8000/v1", "m")).unwrap();
        for (file, y) in [
            ("ways-out.yaml", ways_out.as_str()),
            ("compose.yaml", COMPOSE_YAML),
            ("compose.stub.yaml", COMPOSE_STUB_YAML),
            (
                "compose.inference.yaml",
                crate::inference_stack::COMPOSE_INFERENCE_YAML,
            ),
            ("eval/compose.yaml", crate::eval::EVAL_COMPOSE),
            ("eval/compose.router.yaml", crate::eval::EVAL_ROUTER_COMPOSE),
            (
                "eval/compose.scripts.yaml",
                crate::eval::EVAL_SCRIPTS_COMPOSE,
            ),
            ("generated.yaml", overlay.as_str()),
        ] {
            let nets = internal_networks(y);
            assert!(!nets.is_empty(), "{file} defines internal networks");
            for (n, isolated) in nets {
                assert!(isolated, "{file}: {n} is internal but not isolated");
            }
        }
        assert_eq!(internal_networks(&overlay).len(), 4, "{overlay}");
    }

    #[test]
    fn services_with_no_way_out_publish_nothing_themselves() {
        // specs/054 FR-001, FR-003, specs/073: their ports are their
        // forwarders', each the gateway's image forwarding to the one
        // service.
        let y = COMPOSE_YAML;
        for svc in crate::layout::NO_WAY_OUT {
            assert!(!block(y, svc).contains("    ports:"), "{svc} publishes");
            assert!(!block(y, svc).contains("extra_hosts"), "{svc}");
        }
        for (fwd, svc, port) in crate::layout::FORWARDERS {
            let f = block(y, fwd);
            assert!(f.contains("    <<: *forwarder\n"), "{fwd}");
            assert!(
                f.contains(&format!(
                    "    command: [\"forward\", \"8080\", \"{svc}:{port}\"]\n"
                )),
                "{fwd} forwards to {svc}"
            );
            assert!(
                f.contains("      - \"127.0.0.1:"),
                "{fwd} publishes on loopback"
            );
            let starts = format!("      {fwd}:\n        condition: service_started\n");
            if crate::layout::ON_DEMAND.contains(fwd) {
                // specs/067: only a `sesh` command that talks to it
                // starts it, by name; its profile keeps it out of every
                // other `up`.
                assert!(
                    !block(y, svc).contains(&starts),
                    "starting {svc} starts {fwd}"
                );
                assert!(
                    f.contains(&format!(
                        "    profiles: [{}]\n",
                        crate::layout::ON_DEMAND_PROFILE
                    )),
                    "{fwd}'s profile"
                );
            } else {
                assert!(
                    block(y, svc).contains(&starts),
                    "starting {svc} starts {fwd}"
                );
                assert!(!f.contains("profiles:"), "{fwd}");
            }
            assert!(
                !f.contains("environment:") && !f.contains("volumes:"),
                "{fwd}"
            );
        }
        let anchor = &y[y.find("x-forwarder: &forwarder\n").unwrap()..];
        let anchor = &anchor[..anchor.find("\n\n").unwrap()];
        assert!(anchor.contains("image: ${SESH_GATEWAY_IMAGE:-sesh-gateway:dev}"));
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
                "internal: true\n    driver_opts: *isolated",
                "{network} is internal and isolated"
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
                    // specs/073 US4: and only the routes its model channel calls.
                    assert_eq!(
                        body["allowed_routes"],
                        json!(["/v1/chat/completions", "/v1/embeddings", "/v1/rerank"])
                    );
                } else {
                    assert_eq!(body["models"], json!(["agent-main"]));
                    assert_eq!(
                        body["allowed_routes"],
                        json!(["/v1/chat/completions", "/v1/models"])
                    );
                }
                (200, json!({"key": "sk-client"}))
            } else if url.ends_with("/key/update") && body.unwrap().get("models").is_some() {
                // Bringing a key in step sets its routes too.
                assert!(body.unwrap()["allowed_routes"].is_array(), "{body:?}");
                (200, json!({}))
            } else if url.ends_with("/api/v1/auths/signin") {
                (200, json!({"token": "webui-admin"}))
            } else if url.contains("/api/v1/users/") {
                (200, json!({"total": 0, "users": []}))
            } else {
                (200, json!({}))
            }
        })
    }

    #[test]
    fn the_voice_key_follows_the_voice_aliases_and_goes_when_they_do() {
        // specs/095 FR-006 to FR-008, FR-011, FR-019.
        use std::cell::RefCell;
        use std::rc::Rc;
        let dir = ready("voice-key");
        let voice_file = dir.join("compose").join(crate::webui::voice::FILE);
        let gateway_toml = dir.join("gateway/gateway.toml");
        // Nothing set: no key, no overlay, and the agent isn't told
        // that replies are heard.
        run(&dir, &fake(), &router()).unwrap();
        assert_eq!(Secrets::load(&dir).unwrap().get("VOICE_ROUTER_KEY"), None);
        assert!(!voice_file.exists());
        assert!(
            !std::fs::read_to_string(&gateway_toml)
                .unwrap()
                .contains("spoken")
        );

        // Each call the router gets about the voice key.
        let seen: Rc<RefCell<Vec<(String, Value)>>> = Rc::default();
        let http = {
            let seen = seen.clone();
            FakeHttp::new(move |_, url, body| {
                if let Some(r) = crate::infisical::tests::reply(url) {
                    return r;
                }
                let path = url.rsplit_once("/key/").map(|(_, p)| p.to_string());
                let body = body.cloned().unwrap_or_default();
                let voice = body["key_alias"] == "open-webui-voice"
                    || body["key"] == "sk-voice"
                    || body["keys"] == json!(["sk-voice"]);
                match path.as_deref() {
                    Some(path) if voice => {
                        seen.borrow_mut().push((path.to_string(), body));
                        (200, json!({"key": "sk-voice"}))
                    }
                    Some("generate") => (200, json!({"key": "sk-client"})),
                    _ if url.ends_with("/api/v1/auths/signin") => {
                        (200, json!({"token": "webui-admin"}))
                    }
                    _ if url.contains("/api/v1/users/") => (200, json!({"total": 0, "users": []})),
                    _ => (200, json!({})),
                }
            })
        };
        let set = |voice_in: bool, voice_out: bool| {
            let mut c = Config::load(&dir).unwrap();
            c.aliases.remove("voice-in");
            c.aliases.remove("voice-out");
            c.voice = None;
            if voice_in {
                c.aliases.insert("voice-in".into(), "a-whisper".into());
            }
            if voice_out {
                c.aliases.insert("voice-out".into(), "a-kokoro".into());
                c.voice = Some(crate::config::Voice {
                    name: "af_heart".into(),
                });
            }
            c.save(&dir).unwrap();
        };

        // Voice on: the key is made before Open WebUI starts with it.
        set(true, true);
        let compose = fake();
        let report = run(&dir, &compose, &http).unwrap();
        assert_eq!(
            Secrets::load(&dir).unwrap().get("VOICE_ROUTER_KEY"),
            Some("sk-voice")
        );
        assert!(
            report.iter().any(|l| l.contains("voice router key")),
            "{report:?}"
        );
        assert!(!report.iter().any(|l| l.contains("sk-voice")), "{report:?}");
        let both = json!(["voice-in", "voice-out"]);
        let routes = json!(["/v1/audio/transcriptions", "/v1/audio/speech"]);
        {
            let seen = seen.borrow();
            assert_eq!(seen[0].0, "generate");
            assert_eq!(seen[0].1["models"], both);
            assert_eq!(seen[0].1["allowed_routes"], routes);
            // Then brought in step, with the other keys.
            assert_eq!(seen[1].0, "update");
            assert_eq!(seen[1].1["models"], both);
        }
        let calls = compose.calls.borrow().clone();
        let made = calls.iter().rposition(|c| c == "up litellm").unwrap();
        let started = calls.iter().position(|c| c == "start open-webui").unwrap();
        assert!(made < started, "{calls:?}");
        let overlay = std::fs::read_to_string(&voice_file).unwrap();
        assert!(overlay.contains("AUDIO_TTS_VOICE: 'af_heart'"), "{overlay}");
        assert!(!overlay.contains("sk-voice"), "only Compose's variable");
        assert!(
            std::fs::read_to_string(&gateway_toml)
                .unwrap()
                .contains("spoken = true")
        );
        let litellm = std::fs::read_to_string(dir.join(render::FILE_NAME)).unwrap();
        assert!(litellm.contains("model_name: \"voice-in\""), "{litellm}");

        // One alias: the key's models and routes are that one's.
        seen.borrow_mut().clear();
        set(true, false);
        run(&dir, &fake(), &http).unwrap();
        {
            let seen = seen.borrow();
            assert_eq!(seen.len(), 1, "{seen:?}");
            assert_eq!(seen[0].0, "update");
            assert_eq!(seen[0].1["models"], json!(["voice-in"]));
            assert_eq!(
                seen[0].1["allowed_routes"],
                json!(["/v1/audio/transcriptions"])
            );
        }
        assert!(
            !std::fs::read_to_string(&gateway_toml)
                .unwrap()
                .contains("spoken"),
            "nothing is read aloud through voice-in"
        );

        // Voice off: the key is deleted, never emptied (an empty list of
        // models is every model), and its file and line go.
        seen.borrow_mut().clear();
        set(false, false);
        let report = run(&dir, &fake(), &http).unwrap();
        {
            let seen = seen.borrow();
            assert_eq!(seen.len(), 1, "{seen:?}");
            assert_eq!(seen[0].0, "delete");
            assert_eq!(seen[0].1["keys"], json!(["sk-voice"]));
        }
        assert!(
            report.iter().any(|l| l.contains("voice is off")),
            "{report:?}"
        );
        assert_eq!(Secrets::load(&dir).unwrap().get("VOICE_ROUTER_KEY"), None);
        assert!(!voice_file.exists());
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
            e.contains("LiteLLM v1.99.0 is below sesh's minimum 1.113.4")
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
        // specs/073 US2: no archive holds it, so the guard names the way on.
        assert!(
            e.to_string().contains("sesh secret reset-store --yes"),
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
    fn a_lost_salt_key_stops_up_and_nothing_derives_it() {
        // specs/014 FR-007; ADR 0043 d30: nothing fills a lost key from
        // another one.
        let dir = ready("salt");
        let mut s = Secrets::load(&dir).unwrap();
        s.remove("LITELLM_SALT_KEY");
        s.save(&dir).unwrap();
        let compose = fake();
        compose.volumes.borrow_mut().push(POSTGRES_VOLUME.into());
        let e = run(&dir, &compose, &router()).unwrap_err().to_string();
        assert!(e.contains("LITELLM_SALT_KEY"), "{e}");
        assert!(
            Secrets::load(&dir)
                .unwrap()
                .get("LITELLM_SALT_KEY")
                .is_none()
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
    fn the_browser_runs_headed_on_a_display_of_its_own_and_is_not_disguised() {
        // specs/049 FR-001 to FR-004 (ADR 0050 d1, d2): the image's
        // Chromium runs through the display wrapper with no headless
        // flag; the display listens on no network; nothing changes what
        // the browser says it is, and its sandbox stays on.
        let start = include_str!("../../../../deploy/browser/start.sh");
        let display = include_str!("../../../../deploy/browser/display.sh");
        let image = include_str!("../../../../deploy/browser.Dockerfile");
        assert!(
            start.contains(
                "exec sesh-browser-display chromium \\
"
            ),
            "{start}"
        );
        assert!(
            display.contains("-nolisten tcp -nolisten local"),
            "{display}"
        );
        assert!(display.contains("exec \"$@\""), "{display}");
        assert!(image.contains(" xvfb "), "{image}");
        assert!(image.contains("deploy/browser/display.sh /usr/local/bin/sesh-browser-display"));
        for file in [start, display, image] {
            // Flags only: a comment may say what isn't done.
            let flags: String = file
                .lines()
                .filter(|l| !l.trim_start().starts_with('#'))
                .collect::<Vec<_>>()
                .join(
                    "
",
                );
            for never in [
                "--headless",
                "--no-sandbox",
                "--user-agent",
                "--disable-blink-features",
                "AutomationControlled",
                "--enable-automation",
                "--load-extension",
                "stealth",
                "x11vnc",
                "-listen tcp",
            ] {
                assert!(!flags.contains(never), "{never}");
            }
        }
        // The service is as it was: the same protections, no port.
        let b = browser_compose_service("bob");
        for want in [
            "read_only: true",
            "cap_drop: [ALL]",
            "no-new-privileges:true",
        ] {
            assert!(b.contains(want), "{want}");
        }
        assert!(!b.contains("ports:") && !b.contains("DISPLAY"));
    }

    #[test]
    fn the_browser_sends_everything_to_the_egress_port_and_takes_no_page_as_its_driver() {
        // specs/072 FR-001, FR-008 (threat model F1, F30): every request,
        // loopback too, goes to the egress port, WebSockets as SOCKS5 to
        // the same port; no page's Origin may open the CDP port.
        let start = include_str!("../../../../deploy/browser/start.sh");
        let flags: String = start
            .lines()
            .filter(|l| !l.trim_start().starts_with('#'))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(!flags.contains("remote-allow-origins"), "{start}");
        assert!(
            flags.contains(
                "--proxy-server=\"http=$SESH_PROXY;https=$SESH_PROXY;socks=socks5://$HOSTPORT\""
            ),
            "{start}"
        );
        assert!(
            flags.contains("HOSTPORT=\"${SESH_PROXY#http://}\""),
            "{start}"
        );
        assert!(
            flags.contains("--proxy-bypass-list=\"<-loopback>\""),
            "{start}"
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
    fn the_list_of_bad_sites_is_mounted_read_only_and_never_overwritten() {
        // specs/090: the default once, then the operator's; read by the
        // gateway alone.
        let dir = ready("bad-sites");
        let path = dir.join(sesh_core::BAD_SITES_FILE);
        let _ = std::fs::remove_file(&path);
        let config = Config::load(&dir).unwrap();
        write_compose_files(&dir, &config).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            crate::init::DEFAULT_BAD_SITES
        );
        std::fs::write(&path, "bad.example\n").unwrap();
        write_compose_files(&dir, &config).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "bad.example\n");
        let source = "${SESH_DATA_DIR:?}/bad-sites.txt:";
        let gw = block(COMPOSE_YAML, "gateway");
        assert!(
            gw.contains(&format!("- {source}{}:ro\n", sesh_core::BAD_SITES_MOUNT)),
            "{gw}"
        );
        assert!(
            gw.contains(&format!(
                "SESH_BAD_SITES_FILE: {}\n",
                sesh_core::BAD_SITES_MOUNT
            )),
            "{gw}"
        );
        assert_eq!(COMPOSE_YAML.matches(source).count(), 1);
    }

    #[test]
    fn the_operators_stylesheet_is_mounted_read_only_and_never_overwritten() {
        // specs/035 FR-011, FR-012, FR-014.
        let dir = ready("theme");
        let path = dir.join(sesh_core::THEME_FILE);
        // A data directory without one gets the default from `sesh up`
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

    /// A fake whose gateway database holds `steps` (`None`: no database).
    fn schema_fake(steps: Option<&str>) -> FakeCompose {
        let f = fake();
        let mut q = f.sql_by_query.borrow_mut();
        q.push((
            "datname = 'gateway'".into(),
            if steps.is_some() { "1" } else { "0" }.into(),
        ));
        q.push((
            "schema_steps".into(),
            steps.map(String::from).unwrap_or_else(|| "tables 0".into()),
        ));
        drop(q);
        f
    }

    #[test]
    fn the_schema_comes_from_the_gateway_image_and_each_step_runs_once() {
        // ADR 0043 d25, d30; L-OPS-017, L-OPS-018 (as the new schema has
        // them): a fresh install gets every step, recorded, and no backup;
        // an up-to-date one runs no step; a new step is backed up first.
        let dir = ready("schema");
        let calls = |c: &FakeCompose| c.calls.borrow().clone();
        let steps = |c: &FakeCompose| calls(c).iter().filter(|x| *x == "sql gateway").count();
        // Fresh: the logins and databases, then the core's step and memory's two, each
        // recorded, then the rights; no backup.
        let c = schema_fake(None);
        let out = run(&dir, &c, &router()).unwrap();
        assert!(out.iter().any(|l| l == "schema made (3 steps)"), "{out:?}");
        assert!(!calls(&c).iter().any(|x| x.contains("pg_dump")));
        assert!(
            calls(&c)
                .iter()
                .any(|x| x == "image_output sesh-gateway:dev schema")
        );
        let migrate = calls(&c).iter().position(|x| x == "sql sesh").unwrap();
        let first = calls(&c).iter().position(|x| x == "sql gateway").unwrap();
        assert!(migrate < first, "{:?}", calls(&c));
        // Three steps, the rights, the vector column.
        assert_eq!(steps(&c), 5, "{:?}", calls(&c));
        // Up to date: no step and no backup; the rights are given again.
        let c = schema_fake(Some("steps core/1 memory/1 memory/2"));
        let out = run(&dir, &c, &router()).unwrap();
        assert!(!out.iter().any(|l| l.starts_with("schema")), "{out:?}");
        assert!(!calls(&c).iter().any(|x| x.contains("pg_dump")));
        assert_eq!(steps(&c), 3, "the read, the rights, the vector column");
        // A new step: backed up first, then only that step.
        let c = schema_fake(Some("steps core/1 memory/1"));
        let out = run(&dir, &c, &router()).unwrap();
        assert!(out.iter().any(|l| l == "schema: memory step 2"), "{out:?}");
        let backup = calls(&c)
            .iter()
            .position(|x| x.starts_with("exec_to_file postgres pg_dump"))
            .expect("a backup first");
        let step = calls(&c).iter().rposition(|x| x == "sql gateway").unwrap();
        assert!(backup < step);
        assert_eq!(
            steps(&c),
            4,
            "the read, one step, the rights, the vector column"
        );
    }

    #[test]
    fn data_newer_than_the_gateway_image_or_from_before_it_is_refused_before_anything_starts() {
        // L-OPS-017: refused before the logins and databases, naming the backup.
        let dir = ready("newer");
        for held in [
            "steps core/1 core/2 memory/1",
            "steps core/1 gone/1",
            "tables 12",
        ] {
            let c = schema_fake(Some(held));
            let e = run(&dir, &c, &router()).unwrap_err();
            assert!(
                e.downcast_ref::<crate::secrets::Refusal>().is_some(),
                "{held}"
            );
            let m = e.to_string();
            assert!(
                m.contains("backups/sesh-") || m.contains("your newest backup"),
                "{m}"
            );
            if held.starts_with("steps") {
                assert!(m.contains("newer than this sesh"), "{m}");
            }
            let calls = c.calls.borrow().clone();
            assert_eq!(
                calls.iter().filter(|x| *x == "sql sesh").count(),
                1,
                "only the read: no logins or databases"
            );
            assert!(
                !calls.iter().any(|x| x.starts_with("start")),
                "nothing started"
            );
        }
        // Each step runs in its own transaction, with its record.
        let sql = step_sql(&crate::gateway_image::Step {
            part: "memory".into(),
            n: 2,
            sql: "ALTER TABLE x ADD COLUMN y int;".into(),
        })
        .unwrap();
        assert!(sql.starts_with("BEGIN;\nALTER TABLE x"));
        assert!(sql.contains("INSERT INTO schema_steps (part, n, sesh) VALUES ('memory', 2, "));
        assert!(sql.ends_with("COMMIT;\n"));
        assert!(
            step_sql(&crate::gateway_image::Step {
                part: "x'); DROP".into(),
                n: 1,
                sql: String::new(),
            })
            .is_err()
        );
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

    /// The id of the agent `reference` names.
    fn id_of(dir: &Path, reference: &str) -> String {
        crate::agent::load(dir)
            .unwrap()
            .find(reference)
            .unwrap()
            .id
            .clone()
    }

    #[test]
    fn first_up_makes_the_databases_then_starts_services_and_webui_last() {
        let dir = ready("first");
        crate::agent::add(&dir, "alice", &["web".into()], "ana", None).unwrap();
        // Granted scripts, so it has an executor (specs/038).
        let scripts = crate::agent::Identity::default().with_scripts(Some(true));
        crate::agent::set(&dir, "ana/alice", &scripts).unwrap();
        let executor = format!("executor-{}", id_of(&dir, "ana/alice"));
        let compose = fake();
        run(&dir, &compose, &router()).unwrap();
        let calls: Vec<String> = compose
            .calls
            .borrow()
            .iter()
            .map(|c| c.replace(&executor, "executor-alice"))
            .collect();
        assert_eq!(
            calls,
            vec![
                "up postgres",
                // ADR 0043 d25: the image's schema, the stored one (none
                // yet), the logins and databases, each of the schema's steps (the
                // fake's three), the rights, the index's vector column at
                // the embedding model's size (specs/027).
                "image_output sesh-gateway:dev schema",
                "sql sesh",
                "sql sesh",
                "sql gateway",
                "sql gateway",
                "sql gateway",
                "sql gateway",
                "sql gateway",
                "reload postgres",
                // Everything is set going without being waited for. Open
                // WebUI joins as soon as the router answers and its key
                // exists, and starts while the rest come up.
                "start redis-openwebui redis-infisical redis-paperless litellm searxng infisical ntfy paperless miniflux router-port ntfy-port ntfy-out searxng-out feeds-out executor-alice stub-llm",
                "up litellm",
                "start open-webui",
                "up redis-openwebui redis-infisical redis-paperless litellm searxng infisical ntfy paperless miniflux router-port ntfy-port ntfy-out searxng-out feeds-out executor-alice stub-llm",
                // Infisical's loopback port, open only while sesh sets the
                // store up (specs/067).
                "up infisical-port",
                "stop infisical-port",
                // The gateway is held back until its login to the secret
                // store and its router key (specs/026) exist: it starts
                // once, and is never restarted on a first start.
                "up gateway",
                // And again for sesh's own admin login.
                "up infisical-port",
                "stop infisical-port",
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
    fn an_agent_on_a_runtime_sesh_doesnt_run_stops_up_before_anything_changes() {
        // ADR 0043 d30: nothing moves an agent from another runtime.
        let dir = ready("other-runtime");
        crate::agent::add(&dir, "house", &["web".into()], "ana", Some("agents-sdk")).unwrap();
        let mut f = crate::agent::load(&dir).unwrap();
        f.agents[0].runtime = Some("older".into());
        f.save(&crate::agent::gateway_dir(&dir)).unwrap();
        let compose = fake();
        let e = run(&dir, &compose, &router()).unwrap_err().to_string();
        assert!(e.contains("agent ana/house has runtime \"older\""), "{e}");
        assert!(
            compose.calls.borrow().iter().all(|c| !c.starts_with("up ")),
            "{:?}",
            compose.calls.borrow()
        );
    }

    #[test]
    fn a_runtime_agent_is_started_after_its_keys_and_removed_cleanly() {
        let dir = ready("runtime");
        crate::agent::add(&dir, "house", &["web".into()], "ana", Some("agents-sdk")).unwrap();
        let house = id_of(&dir, "ana/house");
        let router_key = crate::secrets::agent_key(&house, crate::secrets::ROUTER_KEY);
        let api_key = crate::secrets::agent_key(&house, crate::secrets::API_KEY);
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
        assert!(
            at(&format!("up runtime-{house}")) < at("up open-webui"),
            "{calls:?}"
        );
        assert!(
            report
                .iter()
                .any(|l| l == "created ana/house's router key (limited to the aliases)"),
            "{report:?}"
        );
        assert!(
            report
                .iter()
                .any(|l| l == "agent ana/house is up (agents-sdk, tools: the gateway's only)")
        );
        let s = Secrets::load(&dir).unwrap();
        assert_eq!(s.get(&router_key), Some("sk-client"));
        let env = std::fs::read_to_string(crate::runtime::env_path(&dir, &house)).unwrap();
        assert!(
            env.contains("SESH_ROUTER_KEY=sk-client\n"),
            "the env file has the new key"
        );
        // specs/030: and its chat model's context limit (the stub's here).
        assert!(env.contains("SESH_CONTEXT_LIMIT=32768\n"), "{env}");
        let token = std::fs::read_to_string(crate::agent::token_path(&dir, &house)).unwrap();
        assert!(env.contains(&format!("SESH_GATEWAY_TOKEN={}\n", token.trim())));
        assert!(env.contains(&format!("SESH_API_KEY={}\n", s.get(&api_key).unwrap())));
        assert!(env.contains(&format!("SESH_AGENT={house}\n")));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let m = std::fs::metadata(crate::runtime::env_path(&dir, &house))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(m & 0o777, 0o600);
        }
        for v in [token.trim(), "sk-client", s.get(&api_key).unwrap()] {
            assert!(!report.iter().any(|l| l.contains(v)), "never printed");
        }
        let g = std::fs::read_to_string(dir.join("gateway/gateway.toml")).unwrap();
        assert!(
            g.contains(&format!("agent_listen = [\"gateway-agent-{house}\"]")),
            "{g}"
        );
        assert!(
            g.contains("executor_listen = []"),
            "no scripts, no executor listener (specs/038): {g}"
        );
        let overlay = std::fs::read_to_string(dir.join("compose/generated.yaml")).unwrap();
        assert!(!overlay.contains(token.trim()) && !overlay.contains("sk-client"));

        // Remove: the key is deleted in the router, the networks go.
        crate::agent::remove(&dir, "ana/house").unwrap();
        let compose = fake();
        for n in crate::runtime::networks(&house) {
            compose.networks.borrow_mut().insert(n, vec![]);
        }
        let http = router();
        let report = run(&dir, &compose, &http).unwrap();
        assert!(
            report
                .iter()
                .any(|l| *l == format!("removed {house}'s router key")),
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
        assert!(Secrets::load(&dir).unwrap().get(&router_key).is_none());
        for n in crate::runtime::networks(&house) {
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
                .any(|c| c.contains(&format!("runtime-{house}")))
        );
        assert!(!crate::runtime::env_path(&dir, &house).exists());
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
        f.agents[1].features.push("browser".into());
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
        let bob = id_of(&dir, "ana/bob");
        let compose = fake();
        run(&dir, &compose, &router()).unwrap();
        let calls = compose.calls.borrow().clone();
        // The browser waits for the gateway, its only peer, so on a first
        // start it is held back with it.
        assert!(
            calls.contains(&format!("up gateway browser-{bob}")),
            "{calls:?}"
        );
        let base = calls.iter().find(|c| c.contains(" litellm ")).unwrap();
        // bob isn't granted scripts: no executor is started (specs/038).
        assert!(
            !base.contains("executor-") && !base.contains(&format!("browser-{bob}")),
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
            !up.contains("executor-") && up.contains(&format!(" browser-{bob}")),
            "{up}"
        );
        let g = std::fs::read_to_string(dir.join("gateway/gateway.toml")).unwrap();
        assert!(
            g.contains(&format!("agents = [\"{bob}\"]")),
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
        assert_eq!(compose.calls.borrow()[2], "sql sesh", "before services");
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
    fn a_server_on_another_machine_without_a_key_doesnt_start() {
        // specs/068 FR-001: refused before any Compose call.
        let dir = ready("lan");
        let mut c = Config::load(&dir).unwrap().complete();
        c.inference.base_url = "http://192.168.1.20:11434/v1".into();
        c.save(&dir).unwrap();
        let compose = fake();
        let e = run(&dir, &compose, &router()).unwrap_err().to_string();
        assert!(e.contains("api_key_env"), "{e}");
        assert!(
            compose.calls.borrow().is_empty(),
            "{:?}",
            compose.calls.borrow()
        );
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
                inference_url: Some("http://host.docker.internal/v1".into()),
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
    fn every_name_made_from_an_agents_id_fits_a_dns_label() {
        // specs/075 FR-007: a UUID is 36 characters; each service,
        // network, alias and volume named from it, with Compose's project
        // prefix and its container suffix, stays within 63.
        let id = sesh_core::new_agent_id().unwrap();
        let f = AgentsFile {
            agents: vec![sesh_core::Agent {
                id: id.clone(),
                name: "sesh".into(),
                owner: "ana".into(),
                token_sha256: "0".repeat(64),
                features: vec!["browser".into()],
                runtime: Some(crate::runtime::NAME.into()),
                scripts: true,
                persona: None,
            }],
        };
        let mut y = generated_overlay(&f, false);
        y.push_str(&crate::runtime::compose_service(&id));
        let names: std::collections::BTreeSet<&str> = y
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
            .filter(|w| w.contains(&id))
            .collect();
        assert!(names.len() >= 6, "{names:?}");
        for n in names {
            assert!(
                n.len() + "sesh_".len() + "-1".len() <= 63,
                "{n} is {} characters",
                n.len()
            );
        }
    }

    #[test]
    fn overlay_isolates_each_executor() {
        let mut f = AgentsFile::default();
        for n in ["alice", "bob"] {
            f.agents.push(sesh_core::Agent {
                owner: "ana".into(),
                id: n.into(),
                name: "sesh".into(),
                token_sha256: "0".repeat(64),
                features: vec!["search".into()],
                runtime: None,
                scripts: true,
                persona: None,
            });
        }
        // carol isn't granted scripts: nothing of an executor is hers
        // (specs/038 FR-009).
        let mut carol = f.agents[0].clone();
        carol.id = "carol".into();
        carol.scripts = false;
        f.agents.push(carol);
        let y = generated_overlay(&f, false);
        assert!(y.contains("executor-alice:") && y.contains("networks: [exec-alice]"));
        assert!(!y.contains("executor-carol") && !y.contains("exec-carol"));
        let none = AgentsFile {
            agents: vec![f.agents[2].clone()],
        };
        assert!(!generated_overlay(&none, false).contains("exec"));
        assert!(executor_listen(&none).is_empty());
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
        f.agents[0].features.push("browser".into());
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
                id: n.into(),
                name: "sesh".into(),
                token_sha256: "0".repeat(64),
                features: vec!["search".into()],
                runtime: rt.map(String::from),
                scripts: false,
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
        crate::agent::add(&dir, "house", &["web".into()], "ana", Some("agents-sdk")).unwrap();
        let restart = format!("restart runtime-{}", id_of(&dir, "ana/house"));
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
            (again..calls.len()).any(|i| calls[i] == restart),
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
        crate::agent::add(&dir, "house", &["web".into()], "ana", Some("agents-sdk")).unwrap();
        let issued = Rc::new(Cell::new(0));
        let http = chat_key_webui(Rc::new(Cell::new(200)), issued.clone());
        run(&dir, &fake(), &http).unwrap();
        assert_eq!(issued.get(), 0);
        // Linked, but her agent has no runtime: nothing to post for.
        let dir = ready("chat-keys-no-runtime");
        crate::user::link(&dir, "ana", "ana@example.org").unwrap();
        crate::agent::add(&dir, "bob", &["web".into()], "ana", None).unwrap();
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
        f.agents[1].features.push("browser".into());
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
        // ADR 0043 d34: the eval's own router gets the same two keys, made
        // by the same code, with the same labels and aliases.
        let made = seen.borrow().len();
        let keys = eval_router_keys(
            &http,
            "http://127.0.0.1:7140",
            "master",
            &Config::load(&dir).unwrap(),
        )
        .unwrap();
        assert_eq!(
            (keys.eval.as_str(), keys.gateway.as_str()),
            ("sk-sesh-eval", "sk-sesh-gateway")
        );
        {
            let seen = seen.borrow();
            let (up, eval) = seen.split_at(made);
            assert_eq!(eval.len(), 2);
            for k in eval {
                assert!(up.contains(k), "{k:?} isn't as `sesh up` made it: {up:?}");
            }
        }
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

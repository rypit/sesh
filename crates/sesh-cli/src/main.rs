//! sesh admin CLI (specs/001-foundation/contracts/cli.md).
//!
//! Exit codes: 0 success; 1 a check or operation failed; 2 usage error
//! (from clap); 3 a prerequisite is missing.

mod admin;
mod agent;
mod audit;
mod backup;
mod build;
mod commands;
mod config;
mod doctor;
mod eval;
mod gateway_image;
mod host;
mod inference_stack;
mod infisical;
mod init;
mod minimum_versions;
mod runtime;
// The network layout (specs/008), shared with the stack tests.
use sesh_core::layout;
mod ntfy;
mod pg_hba;
mod render;
mod secret_cmd;
mod secrets;
mod setup;
mod up;
mod user;
mod ways_out;

use anyhow::Result;
use clap::{Parser, Subcommand};
use host::compose::{Compose, DockerCompose};
use host::http::UreqHttp;
use host::tailscale::TailscaleCli;
use host::time_machine::Tmutil;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

#[derive(Parser)]
#[command(
    name = "sesh",
    version,
    about = "Operate the sesh household agent stack"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Create or update sesh's config and secrets in the data directory.
    Init {
        /// Base URL of an OpenAI-compatible inference server, e.g. http://host:11434/v1
        #[arg(long)]
        inference_url: Option<String>,
        /// The server's model name behind the agent-main alias.
        #[arg(long)]
        model: Option<String>,
        /// Use the stub model server (development and CI).
        #[arg(long, conflicts_with_all = ["inference_url", "model"])]
        stub: bool,
        /// How many tokens the chat model takes in one call.
        #[arg(long, conflicts_with = "stub")]
        context: Option<u32>,
        /// The server's embedding model, behind the sesh-embed alias.
        #[arg(long, conflicts_with = "stub")]
        embed_model: Option<String>,
        /// The embedding model's vector size.
        #[arg(long, conflicts_with = "stub")]
        embed_dimensions: Option<u32>,
        /// How many tokens the embedding model takes in one call.
        #[arg(long, conflicts_with = "stub")]
        embed_context: Option<u32>,
        /// The server's reranking model, behind the sesh-rerank alias.
        #[arg(long, conflicts_with = "stub")]
        rerank_model: Option<String>,
        /// How many tokens the reranking model takes in one call.
        #[arg(long, conflicts_with = "stub")]
        rerank_context: Option<u32>,
        /// The environment variable that holds the inference server's key (its name, never the key).
        #[arg(long, conflicts_with = "stub")]
        api_key_env: Option<String>,
    },
    /// Set sesh up by answering questions: the models, the first person and their agent; then start it.
    Setup {
        /// Use the stub model server (development and CI).
        #[arg(long)]
        stub: bool,
    },
    /// Check that a model can use sesh's resources (runs the eval suite).
    #[command(args_conflicts_with_subcommands = true)]
    Eval {
        #[command(subcommand)]
        command: Option<EvalCommand>,
        /// The router alias to test.
        #[arg(long, default_value = "agent-main")]
        alias: String,
        /// Tasks that must pass (default: all).
        #[arg(long)]
        threshold: Option<usize>,
        /// Model turns per task (default 8).
        #[arg(long)]
        turns: Option<u32>,
        /// Tool calls per task (default 6).
        #[arg(long)]
        tool_calls: Option<u32>,
        /// Seconds per task (default 120).
        #[arg(long)]
        timeout: Option<u64>,
        /// Print the run as JSON.
        #[arg(long)]
        json: bool,
        /// Run the eval's agent without scripts (and without an executor), to compare with a run with them, which is the default.
        #[arg(long)]
        no_scripts: bool,
        /// Run only these: `long` for the long tasks, `bench` for the bench (specs/108), or one task's id.
        #[arg(long)]
        only: Option<String>,
        /// Times each long task and bench case is run (default 3); its result is the spread.
        #[arg(long)]
        times: Option<u32>,
        /// Your own name for the run (e.g. main), shown by `sesh eval compare`.
        #[arg(long)]
        label: Option<String>,
    },
    /// Read the audit log (what agents did, and what was refused), or prune it.
    #[command(args_conflicts_with_subcommands = true)]
    Audit {
        #[command(subcommand)]
        command: Option<AuditCommand>,
        /// One user's agents.
        #[arg(long)]
        owner: Option<String>,
        /// One agent (or `unknown`: failed logins).
        #[arg(long)]
        agent: Option<String>,
        /// One feature (or the core's `rules`, `run`).
        #[arg(long)]
        feature: Option<String>,
        /// allowed, attempted, failed, refused, asked, approved, denied or
        /// delivered.
        #[arg(long)]
        outcome: Option<String>,
        /// From: 2026-11-30, 2026-11-30T08:00:00Z, or 30m, 24h, 7d ago.
        #[arg(long)]
        since: Option<String>,
        /// Until, in the same forms.
        #[arg(long)]
        until: Option<String>,
        /// At most this many rows, newest first.
        #[arg(long, default_value_t = 50)]
        limit: u32,
        #[arg(long)]
        json: bool,
    },
    /// List secrets, rotate one, or rebuild the secret store (values are never shown).
    Secret {
        #[command(subcommand)]
        command: SecretCommand,
    },
    /// Manage users (each has their own approval topic and agents).
    User {
        #[command(subcommand)]
        command: UserCommand,
    },
    /// Manage the agents the gateway accepts.
    Agent {
        #[command(subcommand)]
        command: AgentCommand,
    },
    /// Start or update the stack.
    Up,
    /// Stop the stack (data is kept).
    Down,
    /// Write one archive of everything sesh holds (operator-only; it holds every secret).
    Backup,
    /// Rebuild a stack from an archive on this machine, then run `sesh up`.
    Restore {
        archive: PathBuf,
        /// Restore over existing data, backing it up first.
        #[arg(long)]
        replace: bool,
        /// The file holding the archive's passphrase (default
        /// ~/.config/sesh/backup-passphrase).
        #[arg(long)]
        passphrase_file: Option<PathBuf>,
    },
    /// Check that the stack is healthy and safe.
    Doctor {
        /// Print the checks as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Print a link that opens one feature's card as a person's own page.
    Card {
        /// The feature, as the gateway lists it (`sesh <feature>`).
        feature: String,
        /// The card, as the gateway lists it.
        card: String,
        /// The person it is for: the link opens their card only.
        owner: String,
        /// The one thing the card is about, for a card about one thing.
        #[arg(long)]
        about: Option<String>,
    },
    /// A feature's command, as the gateway lists them:
    /// `sesh <feature> <action> <owner> [--argument value]...`.
    #[command(external_subcommand)]
    Feature(Vec<String>),
}

#[derive(Subcommand)]
enum AuditCommand {
    /// Delete rows older than gateway.audit.retention_days now (the gateway
    /// also does this daily).
    Prune,
}

#[derive(Subcommand)]
enum SecretCommand {
    /// Every secret: what uses it, whether it can be rotated, and when it last was.
    List {
        #[arg(long)]
        json: bool,
    },
    /// Give one secret a new value, everywhere it's used.
    Rotate {
        name: String,
        /// Confirm a rotation that signs people out.
        #[arg(long)]
        yes: bool,
        /// Finish a rotation that stopped after saving the new value.
        #[arg(long)]
        resume: bool,
    },
    /// Start the secret store again, empty: every stored credential is deleted.
    ResetStore {
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Subcommand)]
enum UserCommand {
    /// Add a user and their approval topic, and print the link they first sign in with.
    Add { name: String },
    /// Print a new first sign-in link for a user; every older one stops working.
    Link { name: String },
    /// Set what a user's agents know of them: reply language, units and
    /// date order. `--no-…` clears one.
    Set {
        name: String,
        /// The language their agents reply in (default: the one they write in).
        #[arg(long, conflicts_with = "no_language")]
        language: Option<String>,
        #[arg(long)]
        no_language: bool,
        /// metric (the default) or imperial.
        #[arg(long, value_parser = user::parse_units, conflicts_with = "no_units")]
        units: Option<sesh_core::Units>,
        #[arg(long)]
        no_units: bool,
        /// dmy (the default), mdy or ymd.
        #[arg(long, value_parser = user::parse_dates, conflicts_with = "no_dates")]
        dates: Option<sesh_core::Dates>,
        #[arg(long)]
        no_dates: bool,
        /// Their time zone, an IANA name (Europe/Oslo), until their browser sends one.
        #[arg(long)]
        zone: Option<String>,
    },
    /// Remove a user who owns no agents.
    Remove { name: String },
    /// List users and how each signs in.
    List,
}

#[derive(Subcommand)]
enum EvalCommand {
    /// List saved runs, newest first.
    List {
        #[arg(long)]
        json: bool,
    },
    /// Compare two runs task by task (default: the latest two).
    Compare {
        a: Option<String>,
        b: Option<String>,
    },
    /// Show one task's transcript (untrusted model output).
    Show { run: String, task: String },
    /// List the suite's tasks by id, one a line (what `--only` takes).
    Tasks,
}

#[derive(Subcommand)]
enum AgentCommand {
    /// Add an agent: sesh makes its id and its token (never printed).
    Add {
        /// Features the agent may use, comma-separated: those the gateway serves (`sesh agent add` names them when one is unknown).
        #[arg(long, value_delimiter = ',', required = true)]
        features: Vec<String>,
        /// Whose agent this is: a user (`sesh user add`). Required.
        #[arg(long)]
        owner: Option<String>,
        /// Also run an agent runtime for it (agents-sdk), to chat with in the chat app.
        #[arg(long)]
        runtime: Option<String>,
        /// What its owner calls it, any text on one line; one of their agents only.
        #[arg(long, default_value = sesh_core::DEFAULT_AGENT_NAME)]
        name: String,
        /// A line or two on its role and manner.
        #[arg(long)]
        persona: Option<String>,
        /// Don't let it send scripts that call several tools in one go, so it gets no executor. It may send them unless given.
        #[arg(long)]
        no_scripts: bool,
    },
    /// Change an agent's name, its persona, or whether it may send
    /// scripts. Its id, token and data don't change.
    Set {
        /// The agent: <owner>/<name>, its id, or 8 or more of the id's first characters.
        agent: String,
        /// Its new name, any text on one line.
        #[arg(long)]
        name: Option<String>,
        /// A line or two on its role and manner.
        #[arg(long, conflicts_with = "no_persona")]
        persona: Option<String>,
        /// Back to the default persona.
        #[arg(long)]
        no_persona: bool,
        /// Whether it may send scripts (and so has an executor): on or off.
        #[arg(long, value_parser = ["on", "off"])]
        scripts: Option<String>,
    },
    /// Remove an agent; its token stops working at once.
    Remove {
        /// The agent: <owner>/<name>, its id, or 8 or more of the id's first characters.
        agent: String,
    },
    /// List agents: owner/name, id, features, runtime and scripts.
    List,
}

/// The variables that name another image than sesh's own (specs/073
/// US3): a test stack's (stub mode's) alone.
const IMAGE_OVERRIDES: [&str; 4] = [
    "SESH_GATEWAY_IMAGE",
    "SESH_EXECUTOR_IMAGE",
    runtime::IMAGE_VAR,
    "SESH_BROWSER_IMAGE",
];

/// The image overrides set in the operator's shell (read by `get`):
/// passed to a test stack, refused for a household's, which runs the
/// images sesh names.
fn image_overrides(
    stub: bool,
    get: impl Fn(&str) -> Option<String>,
) -> Result<Vec<(String, String)>> {
    let set: Vec<(String, String)> = IMAGE_OVERRIDES
        .iter()
        .filter_map(|k| get(k).map(|v| (k.to_string(), v)))
        .collect();
    if !stub && let Some((k, _)) = set.first() {
        anyhow::bail!(
            "{k} is set in this shell, but only a test stack (stub mode) runs another image than sesh names; run `unset {k}` and try again"
        );
    }
    Ok(set)
}

fn compose_for(dir: &Path) -> Result<DockerCompose> {
    let config = config::Config::load(dir)?;
    let files = up::write_compose_files(dir, &config)?;
    let mut vars = vec![
        ("SESH_DATA_DIR".to_string(), dir.display().to_string()),
        ("SESH_APP_PORT".to_string(), config.ports.app.to_string()),
        (
            "SESH_ROUTER_PORT".to_string(),
            config.ports.router.to_string(),
        ),
        (
            "SESH_ADMIN_PORT".to_string(),
            config.ports.admin.to_string(),
        ),
        // specs/123: the origin the cards are served from, which the
        // chat app's page may frame.
        ("SESH_CARD_ORIGINS".to_string(), config.card_origins()),
    ];
    // Compose gets nothing else of the shell (specs/073 US3): these by
    // name, each a port on loopback or the stub's own.
    for var in [
        "SESH_GATEWAY_PORT",
        "STUB_SCRIPT",
        "STUB_TOOLS",
        "STUB_TESTCRED_SHA256",
        "SESH_APPROVALS_PORT",
        "SESH_INFISICAL_PORT",
        "SESH_NTFY_PORT",
    ] {
        if let Ok(value) = std::env::var(var) {
            vars.push((var.to_string(), value));
        }
    }
    vars.extend(image_overrides(init::is_stub(&config), |k| {
        std::env::var(k).ok()
    })?);
    if let Some(name) = &config.inference.api_key_env
        && let Ok(value) = std::env::var(name)
    {
        vars.push(("SESH_INFERENCE_API_KEY".to_string(), value));
    }
    let mut compose = DockerCompose {
        project: "sesh".into(),
        files,
        env_file: dir.join(secrets::FILE_NAME),
        vars,
    };
    // The gateway image by its id, resolved once (specs/073 US6): the
    // image whose schema `sesh up` runs is the one that then serves, even
    // if its tag moves meanwhile.
    let gateway = compose.gateway_image();
    if let Some(id) = compose.image_id(&gateway) {
        compose.vars.retain(|(k, _)| k != "SESH_GATEWAY_IMAGE");
        compose.vars.push(("SESH_GATEWAY_IMAGE".to_string(), id));
    }
    Ok(compose)
}

fn run(cli: Cli) -> Result<ExitCode> {
    let dir = init::data_dir()?;
    match cli.command {
        Command::Init {
            inference_url,
            model,
            stub,
            context,
            embed_model,
            embed_dimensions,
            embed_context,
            rerank_model,
            rerank_context,
            api_key_env,
        } => {
            let opts = init::InitOptions {
                inference_url,
                model,
                stub,
                context,
                embed_model,
                embed_dimensions,
                embed_context,
                rerank_model,
                rerank_context,
                api_key_env,
            };
            for line in init::run(&dir, &opts)? {
                println!("{line}");
            }
        }
        Command::Setup { stub } => {
            // Asked with no Compose file: there may be no install yet.
            let probe = DockerCompose {
                project: "sesh".into(),
                files: vec![],
                env_file: dir.join(secrets::FILE_NAME),
                vars: vec![],
            };
            let served = match setup::prerequisites(&probe, stub) {
                Ok(served) => served,
                Err(e) => {
                    eprintln!("{e}");
                    return Ok(ExitCode::from(3));
                }
            };
            let http = UreqHttp::new(Duration::from_secs(30));
            {
                use std::io::IsTerminal;
                let mode = setup::banner::mode(
                    std::io::stdout().is_terminal(),
                    std::env::var("NO_COLOR").ok().as_deref(),
                    std::env::var("TERM").ok().as_deref(),
                );
                // A different showing each time: which nodes its pulses start from.
                let seed = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.subsec_nanos() as usize)
                    .unwrap_or(0);
                setup::banner::play(&mut std::io::stdout(), mode, seed, &std::thread::sleep)?;
            }
            let stdin = std::io::stdin();
            let mut input = stdin.lock();
            let mut out = std::io::stdout();
            let mut io = setup::Io {
                input: &mut input,
                out: &mut out,
            };
            let plan = setup::plan(
                &dir,
                &mut io,
                &http,
                &served,
                &setup::Options { stub },
                &|name| std::env::var(name).ok(),
            )?;
            for line in plan.lines(&dir) {
                io.say(&line)?;
            }
            if plan.writes() {
                setup::confirm(&mut io)?;
            }
            for line in setup::apply(&dir, &plan, &served)? {
                println!("{line}");
            }
            println!(
                "starting the stack (the first start pulls images and can take several minutes)"
            );
            let started = up::run(&dir, &compose_for(&dir)?, &http).map_err(|e| {
                e.context(
                    "the stack didn't start. What is set up is kept: fix what this says, then run `sesh setup` again",
                )
            })?;
            for line in started {
                println!("{line}");
            }
            let checks = doctor_checks(&dir)?;
            print!("{}", doctor::render_text(&checks));
            if doctor::failed(&checks) {
                eprintln!(
                    "the stack is up, but a check failed (above); `sesh doctor` runs them again"
                );
                return Ok(ExitCode::from(1));
            }
            let first = plan.person.as_ref().map(|p| p.name.as_str());
            for line in setup::closing(&dir, &http, first)? {
                println!("{line}");
            }
        }
        Command::Up => {
            if !dir.join(config::FILE_NAME).exists() {
                eprintln!("no sesh config in {}; run `sesh init` first", dir.display());
                return Ok(ExitCode::from(3));
            }
            let compose = compose_for(&dir)?;
            let http = UreqHttp::new(Duration::from_secs(30));
            for line in up::run(&dir, &compose, &http)? {
                println!("{line}");
            }
        }
        Command::Eval {
            command,
            alias,
            threshold,
            turns,
            tool_calls,
            timeout,
            json,
            no_scripts,
            only,
            times,
            label,
        } => {
            let opts = eval::Options {
                alias,
                threshold,
                turns,
                tool_calls,
                timeout,
                json,
                scripts: !no_scripts,
                only,
                times,
                label,
            };
            return eval_command(&dir, command, opts);
        }
        Command::Audit {
            command,
            owner,
            agent,
            feature,
            outcome,
            since,
            until,
            limit,
            json,
        } => {
            let compose = compose_for(&dir)?;
            if let Some(AuditCommand::Prune) = command {
                let days = config::Config::load(&dir)?.gateway.audit.retention_days;
                println!("{}", audit::prune(&compose, days)?);
            } else {
                let f = audit::Filter {
                    owner,
                    agent,
                    feature,
                    outcome,
                    since,
                    until,
                    limit,
                };
                let rows = audit::rows(&dir, &compose, &f)?;
                if json {
                    println!("{}", serde_json::to_string_pretty(&rows)?);
                } else {
                    for line in audit::lines(&rows) {
                        println!("{line}");
                    }
                }
            }
        }
        Command::Secret { command } => {
            let lines = match command {
                SecretCommand::List { json } => {
                    let rows = secret_cmd::list(&dir)?;
                    if json {
                        vec![serde_json::to_string_pretty(&rows)?]
                    } else {
                        vec![secret_cmd::list_text(&rows).trim_end().to_string()]
                    }
                }
                SecretCommand::Rotate { name, yes, resume } => {
                    let compose = compose_for(&dir)?;
                    let http = UreqHttp::new(Duration::from_secs(30));
                    let ctx = secret_cmd::Ctx {
                        dir: &dir,
                        compose: &compose,
                        http: &http,
                    };
                    secret_cmd::rotate(&ctx, &name, yes, resume)?
                }
                SecretCommand::ResetStore { yes } => {
                    let compose = compose_for(&dir)?;
                    let http = UreqHttp::new(Duration::from_secs(30));
                    let ctx = secret_cmd::Ctx {
                        dir: &dir,
                        compose: &compose,
                        http: &http,
                    };
                    secret_cmd::reset_store(&ctx, yes)?
                }
            };
            for line in lines {
                println!("{line}");
            }
        }
        Command::User { command } => {
            let http = UreqHttp::new(Duration::from_secs(30));
            let lines = match command {
                UserCommand::Add { name } => user::add(&dir, &http, &name)?,
                UserCommand::Link { name } => user::link(&dir, &http, &name)?,
                UserCommand::Set {
                    name,
                    language,
                    no_language,
                    units,
                    no_units,
                    dates,
                    no_dates,
                    zone,
                } => {
                    let settings = user::Settings {
                        language: user::option(language, no_language),
                        units: user::option(units, no_units),
                        dates: user::option(dates, no_dates),
                    };
                    let mut lines = vec![];
                    if let Some(z) = &zone {
                        lines.push(user::set_zone(&dir, &http, &name, z)?);
                    }
                    if zone.is_none() || settings != user::Settings::default() {
                        lines.push(user::set(&dir, &name, &settings)?);
                    }
                    lines
                }
                UserCommand::Remove { name } => vec![user::remove(&dir, &name)?],
                UserCommand::List => user::list(&dir, &http)?,
            };
            for line in lines {
                println!("{line}");
            }
        }
        Command::Agent { command } => match command {
            AgentCommand::Add {
                features,
                owner,
                runtime,
                name,
                persona,
                no_scripts,
            } => println!(
                "{}",
                agent::add_with(
                    &dir,
                    &name,
                    &features,
                    &gateway_image::features(&compose_for(&dir)?)?,
                    owner.as_deref().unwrap_or(""),
                    runtime.as_deref(),
                    &agent::Identity::from_options(None, persona, false)
                        .with_scripts(no_scripts.then_some(false)),
                )?
            ),
            AgentCommand::Set {
                agent: reference,
                name,
                persona,
                no_persona,
                scripts,
            } => println!(
                "{}",
                agent::set(
                    &dir,
                    &reference,
                    &agent::Identity::from_options(name, persona, no_persona)
                        .with_scripts(scripts.map(|s| s == "on")),
                )?
            ),
            AgentCommand::Remove { agent: reference } => {
                println!("{}", agent::remove(&dir, &reference)?)
            }
            AgentCommand::List => {
                for line in agent::list(&dir)? {
                    println!("{line}");
                }
            }
        },
        Command::Card {
            feature,
            card,
            owner,
            about,
        } => {
            let http = UreqHttp::new(Duration::from_secs(30));
            for line in commands::card(&dir, &http, &feature, &card, &owner, about.as_deref())? {
                println!("{line}");
            }
        }
        Command::Feature(words) => {
            let http = UreqHttp::new(Duration::from_secs(120));
            for line in commands::run(&dir, &http, &words)? {
                println!("{line}");
            }
        }
        Command::Down => up::down(&compose_for(&dir)?)?,
        Command::Backup => {
            let w = backup::backup(&dir, &compose_for(&dir)?, "")?;
            for line in w.report(&dir) {
                println!("{line}");
            }
        }
        Command::Restore {
            archive,
            replace,
            passphrase_file,
        } => {
            // Everything is checked before anything changes (FR-004).
            let checked = backup::check(&dir, &archive, passphrase_file.as_deref())?;
            let probe = DockerCompose {
                project: "sesh".into(),
                files: vec![],
                env_file: dir.join(secrets::FILE_NAME),
                vars: vec![],
            };
            if backup::has_data(&dir, &probe)? {
                if !replace {
                    return Err(backup::existing_data());
                }
                if !dir.join(config::FILE_NAME).exists() {
                    return Err(secrets::refuse(
                        "the stack's volumes exist but its data folder doesn't, so they can't be backed up first; remove them (`docker volume ls -q --filter label=com.docker.compose.project=sesh`) and restore again",
                    ));
                }
                let compose = compose_for(&dir)?;
                for line in backup::backup(&dir, &compose, "-before-restore")?.report(&dir) {
                    println!("{line}");
                }
                compose.down(true)?;
            }
            let _lock = secrets::RotationLock::take(&dir)?;
            backup::restore_files(&dir, &checked)?;
            let mut compose = compose_for(&dir)?;
            // The archive holds no store key (specs/073 US2). On a machine
            // without its own, Compose still reads the whole file to start
            // Postgres alone: a stand-in for this one call, never written,
            // and the secret store isn't started.
            if secrets::Secrets::load(&dir)?
                .get(backup::STORE_KEY)
                .is_none()
            {
                compose
                    .vars
                    .push((backup::STORE_KEY.into(), "none-until-restored".into()));
            }
            backup::restore_data(&dir, &compose, &checked)?;
            for line in backup::restored(&dir, &archive, &checked) {
                println!("{line}");
            }
        }
        Command::Doctor { json } => {
            let checks = doctor_checks(&dir)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&checks)?);
            } else {
                print!("{}", doctor::render_text(&checks));
            }
            if doctor::failed(&checks) {
                return Ok(ExitCode::from(1));
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// The doctor's checks of the install in `dir`.
fn doctor_checks(dir: &Path) -> Result<Vec<doctor::Check>> {
    let config = config::Config::load(dir)?;
    let secrets = secrets::Secrets::load(dir)?;
    let http = UreqHttp::new(Duration::from_secs(config.inference.timeout_secs.min(60)));
    let all = agent::load(dir)?.agents;
    let runtimes: Vec<String> = all
        .iter()
        .filter(|a| a.runtime.is_some())
        .map(|a| a.id.clone())
        .collect();
    let browsers: Vec<String> = all
        .iter()
        .filter(|a| a.features.iter().any(|c| c == "browser"))
        .map(|a| a.id.clone())
        .collect();
    let runtime_owners: Vec<String> = all
        .iter()
        .filter(|a| a.runtime.is_some())
        .map(|a| a.owner.clone())
        .collect();
    let scripted: Vec<String> = all
        .iter()
        .filter(|a| a.scripts)
        .map(|a| a.id.clone())
        .collect();
    let users = user::load(dir)?;
    Ok(doctor::run_with(
        &config,
        &secrets,
        doctor::Agents {
            scripts: &scripted,
            runtimes: &runtimes,
            browsers: &browsers,
            users: Some(&users),
            runtime_owners: &runtime_owners,
            records: &all,
        },
        &compose_for(dir)?,
        &http,
        &TailscaleCli,
        Some(doctor::Folder {
            dir,
            time_machine: &Tmutil,
        }),
    ))
}

fn eval_command(dir: &Path, command: Option<EvalCommand>, opts: eval::Options) -> Result<ExitCode> {
    match command {
        None => match eval::run(dir, &opts) {
            Ok(true) => Ok(ExitCode::SUCCESS),
            Ok(false) => Ok(ExitCode::from(1)),
            Err(e) if e.downcast_ref::<eval::Prerequisite>().is_some() => {
                eprintln!("{e}");
                Ok(ExitCode::from(3))
            }
            Err(e) => Err(e),
        },
        Some(EvalCommand::Tasks) => {
            for id in eval::suite::ids() {
                println!("{id}");
            }
            Ok(ExitCode::SUCCESS)
        }
        Some(EvalCommand::List { json }) => {
            let runs = eval::store::list(dir)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&runs)?);
            } else {
                for line in eval::store::list_lines(&runs) {
                    println!("{line}");
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Some(EvalCommand::Compare { a, b }) => {
            let complete: Vec<_> = eval::store::list(dir)?
                .into_iter()
                .filter(|r| r.complete)
                .collect();
            let pick = |id: &str| eval::store::load(dir, id);
            let (ra, rb) = match (a, b) {
                (Some(a), Some(b)) => (pick(&a)?, pick(&b)?),
                (Some(a), None) => {
                    let latest = complete
                        .first()
                        .cloned()
                        .ok_or_else(|| anyhow::anyhow!("no complete runs"))?;
                    (pick(&a)?, latest)
                }
                (None, _) => {
                    if complete.len() < 2 {
                        anyhow::bail!("need two complete runs to compare");
                    }
                    (complete[1].clone(), complete[0].clone())
                }
            };
            for line in eval::store::compare(&ra, &rb)? {
                println!("{line}");
            }
            Ok(ExitCode::SUCCESS)
        }
        Some(EvalCommand::Show { run, task }) => {
            print!("{}", eval::store::show(dir, &run, &task)?);
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(code) => code,
        // A refusal that changed nothing (specs/014 contracts/cli.md).
        Err(e) if e.downcast_ref::<secrets::Refusal>().is_some() => {
            eprintln!("{e}");
            ExitCode::from(2)
        }
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_features_command_is_passed_on_whole_and_the_clis_own_stay() {
        // specs/037 contract §11: any word that is not one of the CLI's
        // own commands is a feature's, for the generic client.
        let c = Cli::try_parse_from(["sesh", "notes", "add", "ana", "--text", "x y", "--pinned"])
            .unwrap();
        let Command::Feature(words) = c.command else {
            panic!("not a feature's command");
        };
        assert_eq!(words, ["notes", "add", "ana", "--text", "x y", "--pinned"]);
        let c = Cli::try_parse_from(["sesh", "doctor", "--json"]).unwrap();
        assert!(matches!(c.command, Command::Doctor { json: true }));
    }

    #[test]
    fn the_evals_tasks_are_listed_without_a_run() {
        // specs/094 FR-003.
        let c = Cli::try_parse_from(["sesh", "eval", "tasks"]).unwrap();
        assert!(matches!(
            c.command,
            Command::Eval {
                command: Some(EvalCommand::Tasks),
                ..
            }
        ));
    }

    #[test]
    fn scripts_are_on_unless_the_command_says_no() {
        // specs/099 FR-002, FR-006 (ADR 0097 d2, d4).
        let add = |args: &[&str]| {
            let c = Cli::try_parse_from(args).unwrap();
            let Command::Agent {
                command: AgentCommand::Add { no_scripts, .. },
            } = c.command
            else {
                panic!("not `sesh agent add`");
            };
            no_scripts
        };
        let base = [
            "sesh",
            "agent",
            "add",
            "--features",
            "web",
            "--owner",
            "ana",
        ];
        assert!(!add(&base));
        assert!(add(&[&base[..], &["--no-scripts"]].concat()));
        // No alias for the old flag (ADR 0043 d30).
        assert!(Cli::try_parse_from([&base[..], &["--scripts"]].concat()).is_err());
        let eval = |args: &[&str]| {
            let Command::Eval { no_scripts, .. } = Cli::try_parse_from(args).unwrap().command
            else {
                panic!("not `sesh eval`");
            };
            no_scripts
        };
        assert!(!eval(&["sesh", "eval"]));
        assert!(eval(&["sesh", "eval", "--no-scripts"]));
        assert!(Cli::try_parse_from(["sesh", "eval", "--scripts"]).is_err());
    }

    #[test]
    fn a_new_agent_is_called_sesh_unless_named() {
        // ADR 0073: what an agent is called when its owner gives no name.
        let name = |args: &[&str]| {
            let c = Cli::try_parse_from(args).unwrap();
            let Command::Agent {
                command: AgentCommand::Add { name, .. },
            } = c.command
            else {
                panic!("not `sesh agent add`");
            };
            name
        };
        let base = [
            "sesh",
            "agent",
            "add",
            "--owner",
            "ana",
            "--features",
            "web",
        ];
        assert_eq!(name(&base), "sesh");
        assert_eq!(name(&[&base[..], &["--name", "Max"]].concat()), "Max");
    }

    #[test]
    fn users_sign_in_by_a_link_and_have_no_email() {
        // specs/123 contracts/cli.md: `user link <name>` makes a new
        // first sign-in link; `user unlink`, `--email` and init's admin
        // account are gone, with no alias (ADR 0043 d30).
        let c = Cli::try_parse_from(["sesh", "user", "link", "ana"]).unwrap();
        assert!(matches!(
            c.command,
            Command::User {
                command: UserCommand::Link { ref name }
            } if name == "ana"
        ));
        assert!(Cli::try_parse_from(["sesh", "user", "add", "ana"]).is_ok());
        for gone in [
            &["sesh", "user", "add", "ana", "--email", "a@x.org"][..],
            &["sesh", "user", "link", "ana", "--email", "a@x.org"],
            &["sesh", "user", "unlink", "ana"],
            &["sesh", "init", "--stub", "--admin-email", "a@x.org"],
            &["sesh", "init", "--stub", "--admin-name", "RJ"],
        ] {
            assert!(Cli::try_parse_from(gone).is_err(), "{gone:?}");
        }
    }

    #[test]
    fn only_a_test_stack_runs_another_image() {
        // specs/073 US3 (F22).
        let shell = |k: &str| (k == "SESH_BROWSER_IMAGE").then(|| "evil:latest".to_string());
        let e = image_overrides(false, shell).unwrap_err().to_string();
        assert!(
            e.contains("SESH_BROWSER_IMAGE") && e.contains("unset"),
            "{e}"
        );
        assert_eq!(
            image_overrides(true, shell).unwrap(),
            [("SESH_BROWSER_IMAGE".to_string(), "evil:latest".to_string())]
        );
        assert!(image_overrides(false, |_| None).unwrap().is_empty());
    }
}

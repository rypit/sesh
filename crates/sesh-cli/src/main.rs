//! sesh admin CLI (specs/001-foundation/contracts/cli.md).
//!
//! Exit codes: 0 success; 1 a check or operation failed; 2 usage error
//! (from clap); 3 a prerequisite is missing.

mod agent;
mod audit;
mod backup;
mod commands;
mod config;
mod credential;
mod doctor;
mod eval;
mod feed;
mod files;
mod host;
mod inference_stack;
mod infisical;
mod init;
mod memory;
mod minimum_versions;
mod policy;
mod runtime;
mod schedule;
mod search;
mod task;
// The network layout (specs/008), shared with the stack tests.
use sesh_core::layout;
mod ntfy;
mod pg_hba;
mod render;
mod secret_cmd;
mod secrets;
mod up;
mod user;
mod webui;

use anyhow::Result;
use clap::{Parser, Subcommand};
use host::compose::{Compose, DockerCompose};
use host::http::UreqHttp;
use host::tailscale::TailscaleCli;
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
        /// Email of the first Open WebUI admin account.
        #[arg(long)]
        admin_email: Option<String>,
        /// Home location for the geo connector, as LAT,LON.
        #[arg(long, value_parser = parse_home)]
        home: Option<(f64, f64)>,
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
    },
    /// Ask for a credential through a one-time form, or list credentials.
    Credential {
        #[command(subcommand)]
        command: CredentialCommand,
    },
    /// The agents' browser: store a login an agent may use on one site.
    Browser {
        #[command(subcommand)]
        command: BrowserCommand,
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
        #[arg(long)]
        connector: Option<String>,
        /// allowed, refused, failed or attempted.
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
    /// Add, remove or list the feeds (RSS, Atom) a user follows.
    Feed {
        #[command(subcommand)]
        command: FeedCommand,
    },
    /// List secrets, rotate one, or rebuild the secret store (values are never shown).
    Secret {
        #[command(subcommand)]
        command: SecretCommand,
    },
    /// See or forget what agents remember for a user.
    Memory {
        #[command(subcommand)]
        command: MemoryCommand,
    },
    /// List or remove a user's files (the ones they sent and their agents made).
    Files {
        #[command(subcommand)]
        command: FilesCommand,
    },
    /// See the index's status, rebuild its vectors, or check search's quality.
    Search {
        #[command(subcommand)]
        command: SearchCommand,
    },
    /// List, make or revoke a person's standing rules (always allow, always deny).
    Policy {
        #[command(subcommand)]
        command: PolicyCommand,
    },
    /// List, pause, resume, extend, cancel or run a person's schedules.
    Schedule {
        #[command(subcommand)]
        command: ScheduleCommand,
    },
    /// List or cancel a person's background tasks.
    Task {
        #[command(subcommand)]
        command: TaskCommand,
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
    },
    /// Check that the stack is healthy and safe.
    Doctor {
        /// Print the checks as JSON.
        #[arg(long)]
        json: bool,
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
enum FeedCommand {
    /// Add a feed for a user (public http/https addresses only).
    Add {
        owner: String,
        url: String,
        /// A short name (a-z, 0-9, -); default: from the host.
        #[arg(long)]
        name: Option<String>,
    },
    /// Remove a feed.
    Remove { owner: String, name: String },
    /// List feeds, with who added each and its last fetch.
    List { owner: Option<String> },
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
enum MemoryCommand {
    /// List an owner's memories, newest first.
    List {
        owner: String,
        #[arg(long, default_value_t = 50)]
        limit: u32,
    },
    /// Put one memory in an owner's profile (sent to their agents on
    /// every turn), or take it out with --off.
    Profile {
        owner: String,
        id: String,
        #[arg(long)]
        off: bool,
    },
    /// Print a link to an owner's memories page, good for a day.
    Link { owner: String },
    /// Forget one memory by id, or all of an owner's with --all.
    Forget {
        owner: String,
        #[arg(required_unless_present = "all", conflicts_with = "all")]
        id: Option<String>,
        #[arg(long)]
        all: bool,
    },
}

#[derive(Subcommand)]
enum FilesCommand {
    /// List an owner's files, oldest first: reference, date, origin,
    /// kind and size. Never a name.
    List { owner: String },
    /// Remove one file by its reference, or all of an owner's with
    /// --all: from their files in Open WebUI and from the gateway.
    Remove {
        owner: String,
        #[arg(required_unless_present = "all", conflicts_with = "all")]
        r#ref: Option<String>,
        #[arg(long)]
        all: bool,
    },
}

#[derive(Subcommand)]
enum SearchCommand {
    /// What is indexed per person and kind, and which models serve search.
    Status,
    /// Embed passages again with the current model: one person's with
    /// --owner, or everyone's. Search keeps answering meanwhile.
    Rebuild {
        #[arg(long)]
        owner: Option<String>,
    },
    /// Run the fixed question set against the configured models.
    Check,
}

/// A rule's action, owner, agent and scope (specs/015 contracts/admin-api.md).
#[derive(clap::Args)]
struct RuleArgs {
    /// The action, such as feeds.add, browser.submit or browser.login.
    action: String,
    #[arg(long)]
    owner: String,
    /// One agent of the owner's; all their agents when left out.
    #[arg(long)]
    agent: Option<String>,
    /// A host, or *.host (feeds.add, browser.submit, browser.login).
    #[arg(long)]
    site: Vec<String>,
    #[arg(long, hide = true)]
    note: Vec<String>,
    /// Expire after this many days, like 30d.
    #[arg(long)]
    expires: Option<String>,
}

#[derive(Subcommand)]
enum PolicyCommand {
    /// List the active rules, of one owner or everyone's (--all adds revoked and expired).
    List {
        owner: Option<String>,
        #[arg(long)]
        all: bool,
    },
    /// Always allow a scope without asking.
    Allow(RuleArgs),
    /// Always refuse a scope without asking.
    Deny(RuleArgs),
    /// Revoke a rule: the next matching call asks again.
    Revoke { id: String },
}

#[derive(Subcommand)]
enum ScheduleCommand {
    /// One owner's schedules (--all adds cancelled and ended ones; --full shows what each asks).
    List {
        owner: String,
        #[arg(long)]
        all: bool,
        #[arg(long)]
        full: bool,
    },
    /// Stop a schedule running until it is resumed.
    Pause { owner: String, id: String },
    /// Let a paused schedule run again, from its next time.
    Resume { owner: String, id: String },
    /// Move a schedule's end date on by its own period.
    Extend { owner: String, id: String },
    /// End a schedule: it never runs again.
    Cancel { owner: String, id: String },
    /// Run a schedule now, without moving its next time.
    Run { owner: String, id: String },
}

#[derive(Subcommand)]
enum TaskCommand {
    /// One owner's tasks in progress (--all adds ended ones; --full shows what was asked).
    List {
        owner: String,
        #[arg(long)]
        all: bool,
        #[arg(long)]
        full: bool,
    },
    /// Stop a task: it does nothing more.
    Cancel { owner: String, id: String },
}

#[derive(Subcommand)]
enum UserCommand {
    /// Add a user and their approval topic.
    Add {
        name: String,
        /// The email of their Open WebUI account, to link it (specs/016).
        #[arg(long)]
        email: Option<String>,
    },
    /// Link a user to their Open WebUI account, by its email.
    Link {
        name: String,
        #[arg(long)]
        email: String,
    },
    /// Set what a user's agents know of them: home place, reply
    /// language, units and date order. `--no-…` clears one.
    Set {
        name: String,
        /// Where "near me" is, such as a town.
        #[arg(long, conflicts_with = "no_home")]
        home: Option<String>,
        #[arg(long)]
        no_home: bool,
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
    },
    /// Forget a user's Open WebUI link; nobody can chat with their agents.
    Unlink { name: String },
    /// Remove a user who owns no agents.
    Remove { name: String },
    /// List users and their Open WebUI links.
    List,
}

#[derive(Subcommand)]
enum CredentialCommand {
    /// Print a one-time link where the person pastes a credential (never shown here).
    Request { connector: String, name: String },
    /// List the credentials connectors need, and whether each is set.
    List,
}

#[derive(Subcommand)]
enum BrowserCommand {
    /// Print a one-time link where the person enters their login for a site
    /// (the agent can use it only on that site and never sees it).
    Login { owner: String, site: String },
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
}

#[derive(Subcommand)]
enum AgentCommand {
    /// Add an agent and generate its token (never printed).
    Add {
        name: String,
        /// Connectors the agent may use, comma-separated (search, geo, docs, feeds, browser, memory, library, files, schedule, task).
        #[arg(long, value_delimiter = ',', required = true)]
        connectors: Vec<String>,
        /// Whose agent this is: a user (`sesh user add`). Required.
        #[arg(long)]
        owner: Option<String>,
        /// Also run an agent runtime for it (agents-sdk), chatting in Open WebUI.
        #[arg(long)]
        runtime: Option<String>,
        /// The name it is shown under, to the model and in the chat (default: sesh).
        #[arg(long)]
        display_name: Option<String>,
        /// A line or two on its role and manner.
        #[arg(long)]
        persona: Option<String>,
    },
    /// Change the name an agent is shown under, or its persona. Its id,
    /// token and data don't change.
    Set {
        /// The agent's id.
        name: String,
        /// The name it is shown under, to the model and in the chat.
        #[arg(long, conflicts_with = "no_display_name")]
        display_name: Option<String>,
        /// Back to the default name, sesh.
        #[arg(long)]
        no_display_name: bool,
        /// A line or two on its role and manner.
        #[arg(long, conflicts_with = "no_persona")]
        persona: Option<String>,
        /// Back to the default persona.
        #[arg(long)]
        no_persona: bool,
    },
    /// Remove an agent; its token stops working at once.
    Remove { name: String },
    /// List agents: id, owner, connectors, runtime and the name each is shown under.
    List,
}

fn parse_home(s: &str) -> Result<(f64, f64), String> {
    let (lat, lon) = s.split_once(',').ok_or("expected LAT,LON")?;
    let lat: f64 = lat.trim().parse().map_err(|_| "bad latitude")?;
    let lon: f64 = lon.trim().parse().map_err(|_| "bad longitude")?;
    Ok((lat, lon))
}

fn compose_for(dir: &Path) -> Result<DockerCompose> {
    let config = config::Config::load(dir)?;
    let files = up::write_compose_files(dir, &config)?;
    let mut vars = vec![
        ("SESH_DATA_DIR".to_string(), dir.display().to_string()),
        (
            "SESH_WEBUI_PORT".to_string(),
            config.ports.webui.to_string(),
        ),
        (
            "SESH_ROUTER_PORT".to_string(),
            config.ports.router.to_string(),
        ),
        (
            "SESH_ADMIN_PORT".to_string(),
            config.ports.admin.to_string(),
        ),
        // specs/018 R5: depends on where the gateway's live window is.
        (
            "SESH_WEBUI_CSP".to_string(),
            webui::content_security_policy(&config.gateway.approvals_base_url),
        ),
    ];
    for var in [
        "SESH_GATEWAY_PORT",
        "SESH_GATEWAY_IMAGE",
        "SESH_EXECUTOR_IMAGE",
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
    if let Some(name) = &config.inference.api_key_env
        && let Ok(value) = std::env::var(name)
    {
        vars.push(("SESH_INFERENCE_API_KEY".to_string(), value));
    }
    Ok(DockerCompose {
        project: "sesh".into(),
        files,
        env_file: dir.join(secrets::FILE_NAME),
        vars,
    })
}

fn run(cli: Cli) -> Result<ExitCode> {
    let dir = init::data_dir()?;
    match cli.command {
        Command::Init {
            inference_url,
            model,
            stub,
            admin_email,
            home,
            context,
            embed_model,
            embed_dimensions,
            embed_context,
            rerank_model,
            rerank_context,
        } => {
            let opts = init::InitOptions {
                inference_url,
                model,
                stub,
                admin_email,
                home,
                context,
                embed_model,
                embed_dimensions,
                embed_context,
                rerank_model,
                rerank_context,
            };
            for line in init::run(&dir, &opts)? {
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
        } => {
            let opts = eval::Options {
                alias,
                threshold,
                turns,
                tool_calls,
                timeout,
                json,
            };
            return eval_command(&dir, command, opts);
        }
        Command::Credential { command } => {
            let http = UreqHttp::new(Duration::from_secs(15));
            let lines = match command {
                CredentialCommand::Request { connector, name } => {
                    credential::request(&dir, &http, &connector, &name)?
                }
                CredentialCommand::List => credential::list(&dir, &http)?,
            };
            for line in lines {
                println!("{line}");
            }
        }
        Command::Browser { command } => {
            let http = UreqHttp::new(Duration::from_secs(15));
            let BrowserCommand::Login { owner, site } = command;
            for line in credential::site_login(&dir, &http, &owner, &site)? {
                println!("{line}");
            }
        }
        Command::Audit {
            command,
            owner,
            agent,
            connector,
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
                    connector,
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
        Command::Feed { command } => {
            // Longer than the gateway waits for Miniflux to add a feed (35 s).
            let http = UreqHttp::new(Duration::from_secs(45));
            let lines = match command {
                FeedCommand::Add { owner, url, name } => {
                    vec![feed::add(&dir, &http, &owner, &url, name.as_deref())?]
                }
                FeedCommand::Remove { owner, name } => {
                    vec![feed::remove(&dir, &http, &owner, &name)?]
                }
                FeedCommand::List { owner } => feed::list(&dir, &http, owner.as_deref())?,
            };
            for line in lines {
                println!("{line}");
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
        Command::Schedule { command } => {
            // A run waits for the agent's reply, up to its time limit.
            let http = UreqHttp::new(Duration::from_secs(3700));
            let lines = match command {
                ScheduleCommand::List { owner, all, full } => {
                    schedule::list(&dir, &http, &owner, all, full)?
                }
                ScheduleCommand::Pause { owner, id } => {
                    vec![schedule::act(&dir, &http, "pause", &owner, &id)?]
                }
                ScheduleCommand::Resume { owner, id } => {
                    vec![schedule::act(&dir, &http, "resume", &owner, &id)?]
                }
                ScheduleCommand::Extend { owner, id } => {
                    vec![schedule::act(&dir, &http, "extend", &owner, &id)?]
                }
                ScheduleCommand::Cancel { owner, id } => {
                    vec![schedule::act(&dir, &http, "cancel", &owner, &id)?]
                }
                ScheduleCommand::Run { owner, id } => {
                    vec![schedule::act(&dir, &http, "run", &owner, &id)?]
                }
            };
            for line in lines {
                println!("{line}");
            }
        }
        Command::Task { command } => {
            let http = UreqHttp::new(Duration::from_secs(30));
            let lines = match command {
                TaskCommand::List { owner, all, full } => {
                    task::list(&dir, &http, &owner, all, full)?
                }
                TaskCommand::Cancel { owner, id } => vec![task::cancel(&dir, &http, &owner, &id)?],
            };
            for line in lines {
                println!("{line}");
            }
        }
        Command::Policy { command } => {
            let http = UreqHttp::new(Duration::from_secs(15));
            let lines = match command {
                PolicyCommand::List { owner, all } => {
                    policy::list(&dir, &http, owner.as_deref(), all)?
                }
                PolicyCommand::Allow(a) => vec![make_rule(&dir, &http, "allow", &a)?],
                PolicyCommand::Deny(a) => vec![make_rule(&dir, &http, "deny", &a)?],
                PolicyCommand::Revoke { id } => vec![policy::revoke(&dir, &http, &id)?],
            };
            for line in lines {
                println!("{line}");
            }
        }
        Command::Search { command } => {
            // The check embeds and asks forty questions: give it time.
            let http = UreqHttp::new(Duration::from_secs(600));
            let lines = match command {
                SearchCommand::Status => search::status(&dir, &http)?,
                SearchCommand::Rebuild { owner } => {
                    vec![search::rebuild(&dir, &http, owner.as_deref())?]
                }
                SearchCommand::Check => search::check(&dir, &http)?,
            };
            for line in lines {
                println!("{line}");
            }
        }
        Command::Files { command } => {
            // Removing all of a person's files asks Open WebUI once each.
            let http = UreqHttp::new(Duration::from_secs(300));
            let lines = match command {
                FilesCommand::List { owner } => files::list(&dir, &http, &owner)?,
                FilesCommand::Remove { owner, r#ref, .. } => {
                    vec![files::remove(&dir, &http, &owner, r#ref.as_deref())?]
                }
            };
            for line in lines {
                println!("{line}");
            }
        }
        Command::Memory { command } => {
            let http = UreqHttp::new(Duration::from_secs(15));
            let lines = match command {
                MemoryCommand::List { owner, limit } => memory::list(&dir, &http, &owner, limit)?,
                MemoryCommand::Profile { owner, id, off } => {
                    vec![memory::profile(&dir, &http, &owner, &id, !off)?]
                }
                MemoryCommand::Link { owner } => memory::link(&dir, &http, &owner)?,
                MemoryCommand::Forget { owner, id, .. } => {
                    vec![memory::forget(&dir, &http, &owner, id.as_deref())?]
                }
            };
            for line in lines {
                println!("{line}");
            }
        }
        Command::User { command } => {
            let lines = match command {
                UserCommand::Add { name, email } => user::add(&dir, &name, email.as_deref())?,
                UserCommand::Link { name, email } => vec![user::link(&dir, &name, &email)?],
                UserCommand::Set {
                    name,
                    home,
                    no_home,
                    language,
                    no_language,
                    units,
                    no_units,
                    dates,
                    no_dates,
                } => vec![user::set(
                    &dir,
                    &name,
                    &user::Settings {
                        home: user::option(home, no_home),
                        language: user::option(language, no_language),
                        units: user::option(units, no_units),
                        dates: user::option(dates, no_dates),
                    },
                )?],
                UserCommand::Unlink { name } => vec![user::unlink(&dir, &name)?],
                UserCommand::Remove { name } => vec![user::remove(&dir, &name)?],
                UserCommand::List => user::list(&dir)?,
            };
            for line in lines {
                println!("{line}");
            }
        }
        Command::Agent { command } => match command {
            AgentCommand::Add {
                name,
                connectors,
                owner,
                runtime,
                display_name,
                persona,
            } => println!(
                "{}",
                agent::add_with(
                    &dir,
                    &name,
                    &connectors,
                    owner.as_deref().unwrap_or(""),
                    runtime.as_deref(),
                    &agent::Identity::from_options(display_name, false, persona, false),
                )?
            ),
            AgentCommand::Set {
                name,
                display_name,
                no_display_name,
                persona,
                no_persona,
            } => println!(
                "{}",
                agent::set(
                    &dir,
                    &name,
                    &agent::Identity::from_options(
                        display_name,
                        no_display_name,
                        persona,
                        no_persona
                    ),
                )?
            ),
            AgentCommand::Remove { name } => println!("{}", agent::remove(&dir, &name)?),
            AgentCommand::List => {
                for line in agent::list(&dir)? {
                    println!("{line}");
                }
            }
        },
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
        Command::Restore { archive, replace } => {
            // Everything is checked before anything changes (FR-004).
            let checked = backup::check(&dir, &archive)?;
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
            backup::restore_data(&dir, &compose_for(&dir)?, &checked)?;
            for line in backup::restored(&archive, &checked) {
                println!("{line}");
            }
        }
        Command::Doctor { json } => {
            let config = config::Config::load(&dir)?;
            let secrets = secrets::Secrets::load(&dir)?;
            let http = UreqHttp::new(Duration::from_secs(config.inference.timeout_secs.min(60)));
            let all = agent::load(&dir)?.agents;
            let runtimes: Vec<String> = all
                .iter()
                .filter(|a| a.runtime.is_some())
                .map(|a| a.name.clone())
                .collect();
            let browsers: Vec<String> = all
                .iter()
                .filter(|a| a.connectors.iter().any(|c| c == "browser"))
                .map(|a| a.name.clone())
                .collect();
            let runtime_owners: Vec<String> = all
                .iter()
                .filter(|a| a.runtime.is_some())
                .map(|a| a.owner.clone())
                .collect();
            let agents: Vec<String> = all.iter().map(|a| a.name.clone()).collect();
            let users = user::load(&dir)?;
            let checks = doctor::run_with(
                &config,
                &secrets,
                doctor::Agents {
                    all: &agents,
                    runtimes: &runtimes,
                    browsers: &browsers,
                    users: Some(&users),
                    runtime_owners: &runtime_owners,
                    records: &all,
                },
                &compose_for(&dir)?,
                &http,
                &TailscaleCli,
            );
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

fn make_rule(
    dir: &Path,
    http: &dyn host::http::Http,
    effect: &str,
    a: &RuleArgs,
) -> Result<String> {
    policy::make(
        dir,
        http,
        effect,
        &a.action,
        &a.owner,
        a.agent.as_deref(),
        &policy::ScopeArgs {
            site: &a.site,
            note: &a.note,
        },
        a.expires.as_deref(),
    )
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
}

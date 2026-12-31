//! sesh-gateway binary (specs/037 contract §1, §14): builds the core's
//! kernel with its real seams, registers [`sesh_features::REGISTRY`] and serves
//! every port under one supervisor (`core::ports::serve`).
//!
//! `sesh-gateway schema` prints every schema step, and the rights each
//! part gives the gateway's role, as JSON for `sesh up`;
//! `sesh-gateway features` prints the features it serves (and the
//! test-only ones) for the CLI and the eval; `sesh-gateway --version`
//! names the version and the schema it serves.
//!
//! Configuration from the environment (`sesh up` writes it):
//!
//! - `SESH_GATEWAY_CONFIG`: `gateway.toml` ([`sesh_core::GatewaySettings`]),
//!   with a `[features.<id>]` table of each feature's own settings and an
//!   `[outside]` table of the outside services' addresses (each checked
//!   against the declarations; an unknown key stops the gateway)
//! - `SESH_AGENTS_FILE`, `SESH_USERS_FILE`: the agents and users files
//!   (default `/etc/sesh/agents.toml`, `/etc/sesh/users.toml`), read again
//!   when they change
//! - `SESH_AUDIT_DATABASE_URL`: the gateway database, as the gateway's
//!   role (Postgres only): the actions' pool and the audit log's own
//! - `SESH_SWEEP_DATABASE_URL`: the same database as the sweeper's login
//!   (`sesh_sweeper`, specs/086), for the core's sweeps across every owner
//! - `SESH_EXECUTOR_URL`: the executors, `{agent}` replaced (default
//!   `http://executor-{agent}:8000`)
//! - `SESH_ALLOWED_HOSTS`: extra Host names for the MCP endpoint
//! - `SESH_AGENT_LISTEN`, `SESH_APPROVALS_LISTEN`, `SESH_ADMIN_LISTEN`:
//!   the agent, people's and admin ports' addresses (comma separated);
//!   default loopback and the default route's address
//! - `SESH_CONVERTER_URL`: the converter, which reads every file
//!   (default `http://converter:8000`; specs/106)
//! - `SESH_FILES_DIR`: the volume where files' bytes are kept (default
//!   `/var/lib/sesh/files`; specs/106, ADR 0102)
//! - `SESH_FOLDERS_DIR`: where each person's folder is kept on that
//!   volume (default `/var/lib/sesh/folders`; specs/119, ADR 0113)
//! - `SESH_EXECUTOR_LISTEN`: the executor port's address when
//!   `gateway.toml` lists no `executor_listen` aliases (unset, and none
//!   listed: no executor port, since no agent has an executor)
//! - `SESH_NTFY_URL`, `SESH_NTFY_USER`, `SESH_NTFY_PASSWORD`: notifications
//!   (none set: every ask is refused, as the channel is down)
//! - `SESH_INFISICAL_URL`, `SESH_INFISICAL_CLIENT_ID`,
//!   `SESH_INFISICAL_CLIENT_SECRET`, `SESH_INFISICAL_PROJECT_ID`: the
//!   secret store (any unset: no credential is set)
//! - `SESH_CREDENTIAL_<FEATURE>__<NAME>`: an install's credential that
//!   `sesh up` gives (a service's admin password), read as the store's
//!   `<FEATURE>__<NAME>` (`core::seams::secrets::Given`)
//! - `SESH_GATEWAY_ADMIN_TOKEN`: the operator's token
//! - `SESH_CHANNEL_KEY`: the gateway's key on the model channel
//! - `SESH_GATEWAY_TEST_FEATURES=1`: a test stack's gateway, which
//!   serves the test-only features too (`sesh_features::TESTS`) and, on its
//!   admin port, starts a chat for an agent (`Settings::test_stack`); only
//!   stub mode's relaxations and the eval set it
//! - `SESH_THEME_FILE`: the operator's stylesheet
//! - `SESH_BAD_SITES_FILE`: the operator's list of bad sites (specs/090),
//!   read once as the gateway starts
//! - `gateway.toml`'s `[browser]`: the agents with a session container
//!   (the egress port listens on the gateway's alias on each one's
//!   network), how long an agent waits while its owner is in control,
//!   the live view's grant, and a test stack's egress allowance
//! - `SESH_RUNTIME_KEY_<AGENT>`: each runtime's key
//!   (`core::seams::keys`)

#![forbid(unsafe_code)]

use sesh_core::GatewaySettings;
use sesh_gateway_core::agents::{self, Surface};
use sesh_gateway_core::alerts::Alerts;
use sesh_gateway_core::audit::Audit;
use sesh_gateway_core::data::Pool;
use sesh_gateway_core::declare::{check_addresses, check_settings, schema_json};
use sesh_gateway_core::deferred::Periods;
use sesh_gateway_core::directory::{Directory, Files};
use sesh_gateway_core::effects::NotifyAsks;
use sesh_gateway_core::kernel::{Clock, Kernel, Seams, Settings};
use sesh_gateway_core::notify::{Limited, Links};
use sesh_gateway_core::ports::{self, Gateway, Listeners, Where};
use sesh_gateway_core::relay::Relay;
use sesh_gateway_core::runs::handed::Handed;
use sesh_gateway_core::runs::scheduler::{Runtime, Scheduler};
use sesh_gateway_core::seams::executor::Executors;
use sesh_gateway_core::seams::keys::Keys;
use sesh_gateway_core::seams::model::Channel;
use sesh_gateway_core::seams::ntfy::Ntfy;
use sesh_gateway_core::seams::runtime::Runtimes;
use sesh_gateway_core::seams::secrets::{
    Given, InMemory, Infisical, NoStore, SecretStore, SecretValue,
};
use sesh_gateway_core::tables;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

fn env(k: &str) -> Option<String> {
    std::env::var(k).ok().filter(|v| !v.is_empty())
}

/// The features this gateway serves: a test stack's has the test-only
/// ones too.
fn registry() -> &'static [&'static sesh_gateway_core::declare::Feature] {
    sesh_features::registry(env("SESH_GATEWAY_TEST_FEATURES").as_deref() == Some("1"))
}

/// The settings file: the gateway's settings, with each feature's own
/// section and the outside services' addresses checked against the
/// declarations.
fn settings() -> anyhow::Result<GatewaySettings> {
    let Some(path) = env("SESH_GATEWAY_CONFIG") else {
        return Ok(GatewaySettings::default());
    };
    let s: GatewaySettings = toml::from_str(&std::fs::read_to_string(&path)?)?;
    s.validate()?;
    sesh_gateway_core::outside::set_own_addresses(&s.own_addresses);
    check_settings(registry(), &s.features).map_err(anyhow::Error::msg)?;
    check_addresses(registry(), &s.outside).map_err(anyhow::Error::msg)?;
    Ok(s)
}

/// The kernel's settings, from the gateway's.
fn kernel_settings(s: &GatewaySettings) -> Settings {
    Settings {
        ask_ttl_secs: s.approval_ttl_secs as i64,
        pending_max: s.approvals_pending_max as i64,
        per_hour: s.approvals_per_hour as i64,
        hold: Duration::from_secs(s.approval_wait_secs),
        outcome_hold_secs: s.approval_outcome_hold_secs as i64,
        admin_token: env("SESH_GATEWAY_ADMIN_TOKEN"),
        run_secs: s.schedules.run_secs,
        runs_at_once: s.schedules.runs_at_once as usize,
        calls: i64::from(s.sitting.calls),
        hand_over: i64::from(s.sitting.hand_over),
        search: s.search.clone(),
        ref_ttl_secs: s.ref_ttl_secs as i64,
        login_card_secs: s.form_ttl_secs as i64,
        cards_base: s.approvals_base_url.clone(),
        app_origins: app_origins(s),
        features: s.features.clone(),
        outside: s.outside.clone(),
        // A session's container (`[browser]`'s settings name the agents
        // that have one): the egress port as it reaches it, and the test
        // stack's allowance.
        egress_at: format!("http://{}:{}", s.browser.gateway_alias, ports::EGRESS_PORT),
        egress_allow: s.browser.egress_allow.clone(),
        session_wait: Duration::from_secs(s.browser.wait_secs),
        takeover_max: Duration::from_secs(s.browser.takeover_max_secs),
        live_secs: s.browser.live_ttl_secs as i64,
        session_unwatched: Duration::from_secs(s.browser.unwatched_secs),
        test_stack: env("SESH_GATEWAY_TEST_FEATURES").as_deref() == Some("1"),
        bad_sites: sesh_gateway_core::links::BadSites::load(std::path::Path::new(
            &env("SESH_BAD_SITES_FILE").unwrap_or_else(|| sesh_core::BAD_SITES_MOUNT.into()),
        )),
        ..Settings::default()
    }
}

/// The chat app's addresses (contract §1): the operator's, and the
/// host's own loopback address at the chat app's port, which may be
/// plain http.
fn app_origins(s: &GatewaySettings) -> Vec<String> {
    let port = env("SESH_APP_PORT").unwrap_or_else(|| sesh_core::layout::APP_PORT.to_string());
    let mut out = s.app_origins.clone();
    for host in ["127.0.0.1", "localhost"] {
        let o = format!("http://{host}:{port}");
        if !out.contains(&o) {
            out.push(o);
        }
    }
    out
}

/// The secret store: Infisical when all four are set. Without it, none;
/// or, on a test stack only (the eval's project, which runs no
/// Infisical and holds only the fakes' values), this process's memory.
fn secret_store() -> Arc<dyn SecretStore> {
    match (
        env("SESH_INFISICAL_URL"),
        env("SESH_INFISICAL_CLIENT_ID"),
        env("SESH_INFISICAL_CLIENT_SECRET"),
        env("SESH_INFISICAL_PROJECT_ID"),
    ) {
        (Some(u), Some(id), Some(secret), Some(p)) => {
            Arc::new(Infisical::new(&u, &id, SecretValue::new(secret), &p))
        }
        _ if env("SESH_GATEWAY_TEST_FEATURES").as_deref() == Some("1") => {
            Arc::new(InMemory::default())
        }
        _ => Arc::new(NoStore),
    }
}

/// Where each port binds: `gateway.toml`'s aliases resolved on their
/// networks, the configured lists, loopback and the default route.
async fn listeners(s: &GatewaySettings) -> anyhow::Result<Listeners> {
    let agent_nets = ports::resolve(&s.agent_listen).await;
    let executor_nets = match &s.executor_listen {
        Some(aliases) => ports::resolve(aliases).await,
        None => vec![],
    };
    let chat_net = if s.browser.chat_alias.is_empty() {
        vec![]
    } else {
        ports::resolve(std::slice::from_ref(&s.browser.chat_alias)).await
    };
    // Each agent with a session container: the egress port on the
    // gateway's alias on that container's network.
    let mut egress_nets = vec![];
    for agent in &s.browser.agents {
        let alias = s.browser.gateway_alias.replace("{agent}", agent);
        for (_, ips) in ports::resolve(std::slice::from_ref(&alias)).await {
            egress_nets.push((agent.clone(), ips));
        }
    }
    let (agent, people, admin) = (
        env("SESH_AGENT_LISTEN"),
        env("SESH_APPROVALS_LISTEN"),
        env("SESH_ADMIN_LISTEN"),
    );
    let mut plan = ports::plan(&Where {
        agent: agent.as_deref(),
        people: people.as_deref(),
        admin: admin.as_deref(),
        route_ip: ports::default_route_ip(),
        agent_nets: &agent_nets,
        executor_nets: &executor_nets,
        chat_net: &chat_net,
        egress_nets: &egress_nets,
    })
    .map_err(anyhow::Error::msg)?;
    if s.executor_listen.is_none()
        && let Some(a) = env("SESH_EXECUTOR_LISTEN")
    {
        // No executor networks listed, and an address given (the eval
        // stack with scripts): that one address. Neither: no agent has
        // an executor, and nothing listens for one (ADR 0044 d4).
        plan.executor = vec![a.parse::<SocketAddr>()?];
    }
    tracing::info!(?plan, "sesh-gateway listening");
    Ok(Listeners::bind(&plan).await?)
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    if std::env::args().any(|a| a == "--version") {
        println!(
            "sesh-gateway {} schema {}",
            sesh_core::VERSION,
            sesh_core::SCHEMA_VERSION
        );
        return Ok(());
    }
    // `sesh up` asks the image for every schema step before any
    // configuration is read (ADR 0043 d25).
    if std::env::args().nth(1).as_deref() == Some("schema") {
        let all = schema_json(&tables::SCHEMA, registry(), sesh_core::GATEWAY_DB_ROLE)
            .map_err(anyhow::Error::msg)?;
        println!("{all}");
        return Ok(());
    }
    // The features this gateway serves, and the test-only ones, for the
    // CLI and the eval: no other list names them (d10, d25).
    if std::env::args().nth(1).as_deref() == Some("features") {
        println!("{}", sesh_features::list_json());
        return Ok(());
    }
    // The port of a service with no way out (specs/054, ADR 0052): no
    // setting, secret or database, only the route it was started with.
    if std::env::args().nth(1).as_deref() == Some("forward") {
        let args: Vec<String> = std::env::args().skip(2).collect();
        let route = sesh_gateway::forward::parse(&args).map_err(anyhow::Error::msg)?;
        sesh_gateway::forward::run(route).await?;
        return Ok(());
    }
    // The chat app's server (specs/123, ADR 0117): the page's files and
    // a way to the gateway's chat listener; no setting, secret or data.
    if std::env::args().nth(1).as_deref() == Some("app") {
        let args: Vec<String> = std::env::args().skip(2).collect();
        let route = sesh_gateway::app::parse(&args).map_err(anyhow::Error::msg)?;
        sesh_gateway::app::run(route).await?;
        return Ok(());
    }
    // The way out of a service that fetches from the internet (specs/073,
    // ADR 0071): no setting, secret or database, only what it opens.
    if std::env::args().nth(1).as_deref() == Some("proxy") {
        let args: Vec<String> = std::env::args().skip(2).collect();
        let route = sesh_gateway::proxy::parse(&args).map_err(anyhow::Error::msg)?;
        sesh_gateway::proxy::run(route).await?;
        return Ok(());
    }
    // The log is the operator's: each line's time is UTC's, ending in `Z`
    // (specs/124 contracts/cli.md).
    tracing_subscriber::fmt()
        .with_timer(tracing_subscriber::fmt::time::SystemTime)
        .with_target(false)
        .init();
    let s = settings()?;
    let Some(url) = env("SESH_AUDIT_DATABASE_URL").filter(|u| u.starts_with("postgres")) else {
        anyhow::bail!("SESH_AUDIT_DATABASE_URL must name the gateway's Postgres database");
    };
    let directory: Arc<dyn Directory> = Arc::new(Files::new(
        env("SESH_AGENTS_FILE").unwrap_or_else(|| "/etc/sesh/agents.toml".into()),
        env("SESH_USERS_FILE").unwrap_or_else(|| "/etc/sesh/users.toml".into()),
    ));
    let clock = Clock::system();
    let Some(sweep_url) = env("SESH_SWEEP_DATABASE_URL").filter(|u| u.starts_with("postgres"))
    else {
        anyhow::bail!("SESH_SWEEP_DATABASE_URL must name the gateway's Postgres database");
    };
    let pool = Pool::new(url.clone(), 16).with_sweeper(sweep_url, 4);
    let settings = kernel_settings(&s);
    let publish = Arc::new(match env("SESH_NTFY_URL") {
        Some(u) => Ntfy::new(
            &u,
            &env("SESH_NTFY_USER").unwrap_or_default(),
            &env("SESH_NTFY_PASSWORD").unwrap_or_default(),
        ),
        // No channel: every notification fails, so every ask is refused.
        None => Ntfy::new("", "", ""),
    });
    let notifier = Arc::new(Limited::new(
        pool.clone(),
        publish.clone(),
        directory.clone(),
        clock.clone(),
        Links {
            chats_base: s.app_origin().unwrap_or_default().to_string(),
        },
    ));
    let keys = Arc::new(Keys::Env);
    // The operator's refusal alert, on their own topic.
    let alerts = Arc::new(Alerts::new(
        s.audit.alert_refusals,
        s.audit.alert_window_minutes,
        &s.audit.operator_topic,
        publish.clone(),
    ));
    let kernel = Arc::new(
        Kernel::new(
            pool,
            Audit::new(Pool::new(url, 4)).with_alerts(alerts),
            directory,
            registry(),
            Arc::new(NotifyAsks::new(notifier.clone())),
            notifier.clone(),
            settings,
            clock,
        )
        .with_seams(Seams {
            secrets: Arc::new(Given::from_env(secret_store())),
            model: Arc::new(Channel::new(&s.channel, env("SESH_CHANNEL_KEY"))),
            converter: Arc::new(sesh_gateway_core::seams::converter::Http::new(
                &env("SESH_CONVERTER_URL").unwrap_or_else(|| "http://converter:8000".into()),
            )),
            blobs: Arc::new(sesh_gateway_core::blobs::Blobs::at(
                env("SESH_FILES_DIR").unwrap_or_else(|| "/var/lib/sesh/files".into()),
            )),
            folders: Arc::new(sesh_gateway_core::folders::Folders::at(
                env("SESH_FOLDERS_DIR").unwrap_or_else(|| "/var/lib/sesh/folders".into()),
            )),
        }),
    );
    let runtimes = Arc::new(Runtimes::new(&s.browser.chat_upstream, keys.clone()));
    let mut surface = Surface::new(
        kernel.clone(),
        Arc::new(Executors::new(
            &env("SESH_EXECUTOR_URL").unwrap_or_else(|| "http://executor-{agent}:8000".into()),
        )),
        agents::Settings {
            deadline: Duration::from_secs(s.deadline_secs),
            max_calls: s.max_calls,
            max_result_bytes: s.max_result_bytes,
            peer_check: true,
            status_base: s.approvals_base_url.clone(),
        },
    );
    surface.logins =
        agents::auth::LoginLimiter::new(s.login_failures_per_minute, Duration::from_secs(60));
    // A test stack's harness plays a background run's runtime
    // (specs/093 FR-057); a household's runs go to the runtimes untouched.
    let handed = (env("SESH_GATEWAY_TEST_FEATURES").as_deref() == Some("1"))
        .then(|| Arc::new(Handed::new(runtimes.clone())));
    let background: Arc<dyn Runtime> = match &handed {
        Some(h) => h.clone(),
        None => runtimes.clone(),
    };
    let theme: Option<std::path::PathBuf> = Some(
        env("SESH_THEME_FILE")
            .unwrap_or_else(|| sesh_core::THEME_MOUNT.into())
            .into(),
    );
    let gateway = Gateway {
        kernel: kernel.clone(),
        surface: Arc::new(surface),
        relay: Arc::new(Relay::new(kernel.clone(), runtimes.clone()).with_theme(theme.clone())),
        scheduler: Arc::new(Scheduler::new(
            kernel.clone(),
            background,
            Arc::new(sesh_gateway_core::runs::post::InFolder(kernel)),
        )),
        handed,
        notifier: Some(notifier),
        origins: s.app_origins.clone(),
        theme,
        mcp_hosts: env("SESH_ALLOWED_HOSTS")
            .map(|h| h.split(',').map(|s| s.trim().to_string()).collect())
            .unwrap_or_default(),
    };
    let l = listeners(&s).await?;
    let served = ports::serve(
        gateway,
        l,
        Periods {
            audit_keep_days: s.audit.retention_days as i32,
            ..Periods::default()
        },
    )
    .await;
    // Until the container is stopped.
    let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    tokio::select! {
        r = tokio::signal::ctrl_c() => r?,
        _ = term.recv() => {}
    }
    served.stop();
    Ok(())
}

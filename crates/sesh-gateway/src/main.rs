//! sesh-gateway binary. Configuration from the environment:
//!
//! - `SESH_GATEWAY_CONFIG`: path to `gateway.toml` ([`sesh_core::GatewaySettings`])
//! - `SESH_AGENTS_FILE`: path to `agents.toml`
//! - `SESH_AUDIT_DATABASE_URL`: Postgres URL for the audit role, `memory`, or
//!   `file:/var/log/sesh-eval/<name>` (the eval gateway only)
//! - `SESH_EXECUTOR_URL`: executor URL template, default `http://executor-{agent}:8000`
//! - `SESH_GATEWAY_TEST_CONNECTORS=1`: add the test-only `testgate` connector
//! - `SESH_ALLOWED_HOSTS`: extra Host names for the MCP endpoint (comma separated)
//! - `SESH_AGENT_LISTEN`: agent listener addresses (comma separated); default
//!   loopback and the default-route address, never the executor networks;
//!   plus the address of each `agent_listen` alias in `gateway.toml`
//! - `SESH_EXECUTOR_LISTEN`: executor listener when `gateway.toml` has no
//!   `executor_listen` (the eval stack), default `0.0.0.0:7001`; otherwise
//!   it binds on each listed alias's address only (#25)
//! - `SESH_APPROVALS_LISTEN`: approval pages, cards, forms and the live view
//!   (comma separated); default loopback and the default-route address on 7002
//! - `SESH_ADMIN_LISTEN`: the operator's `/admin` API, the same way on 7005;
//!   Compose publishes it on the host's loopback only (specs/017, ADR 0024)
//! - `SESH_APPROVALS_DATABASE_URL`: approvals store; default the audit URL
//!   when that is Postgres, else in memory
//! - `SESH_NTFY_URL`, `SESH_NTFY_USER`, `SESH_NTFY_PASSWORD`: the approval
//!   channel (each owner's topic is in `users.toml`)
//! - `SESH_INFISICAL_URL`, `SESH_INFISICAL_CLIENT_ID`,
//!   `SESH_INFISICAL_CLIENT_SECRET`, `SESH_INFISICAL_PROJECT_ID`: the secret store
//! - `SESH_GATEWAY_ADMIN_TOKEN`: the operator's token for `/admin/*`
//! - `SESH_MINIFLUX_USER`, `SESH_MINIFLUX_PASSWORD`: the feed service's
//!   admin (specs/006)
//! - `SESH_SECRET_STORE=memory`: an in-process secret store (the eval
//!   project only; never the household stack)

#![forbid(unsafe_code)]

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use serde_json::Value;
use sesh_core::GatewaySettings;
use sesh_gateway::{
    Agents, Gateway, approvals, audit::Audit, auth, calls, connectors, listen, mcp::Tools, notify,
    pages, secrets,
};
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::net::TcpListener;

fn env(k: &str) -> Option<String> {
    std::env::var(k).ok().filter(|v| !v.is_empty())
}

async fn call_handler(
    State(gw): State<Arc<Gateway>>,
    axum::extract::ConnectInfo(peer): axum::extract::ConnectInfo<std::net::SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> (StatusCode, Json<Value>) {
    if headers.contains_key("authorization") {
        // Agent tokens are never accepted on the executor side.
        return (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({"ok": false, "error": "agent tokens aren't accepted here"})),
        );
    }
    let cap = headers
        .get("x-sesh-capability")
        .and_then(|v| v.to_str().ok());
    let r = calls::handle_from(&gw, Some(peer.ip()), cap, &body).await;
    (
        StatusCode::from_u16(r.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
        Json(r.body),
    )
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // `sesh up` asks the image which schema it supports before starting it
    // (specs/017 research.md R6).
    if std::env::args().any(|a| a == "--version") {
        println!(
            "sesh-gateway {} schema {}",
            sesh_core::VERSION,
            sesh_core::SCHEMA_VERSION
        );
        return Ok(());
    }
    // `sesh up` asks the image for every feature's schema steps and
    // owner-scoped tables (specs/037, ADR 0043 d25), before any
    // configuration is read.
    if std::env::args().nth(1).as_deref() == Some("schema") {
        println!(
            "{}",
            sesh_gateway::core::declare::schema_json(
                &sesh_gateway::core::tables::SCHEMA,
                sesh_gateway::features::REGISTRY
            )
        );
        return Ok(());
    }
    tracing_subscriber::fmt().with_target(false).init();
    let settings: GatewaySettings = match env("SESH_GATEWAY_CONFIG") {
        Some(p) => toml::from_str(&std::fs::read_to_string(&p)?)?,
        None => GatewaySettings::default(),
    };
    settings.validate()?;
    // Never against data newer than this gateway (specs/017 FR-009).
    if let Some(url) = env("SESH_AUDIT_DATABASE_URL").filter(|u| u.starts_with("postgres")) {
        // Only a schema known to be newer stops it; an unreachable
        // database is the stores' concern, as before.
        match sesh_gateway::db::Db::new(url).stored_schema().await {
            Ok(stored) => {
                if let Err(why) = sesh_gateway::db::schema_ok(stored) {
                    tracing::error!("{why}");
                    anyhow::bail!(why);
                }
            }
            Err(e) => tracing::warn!("couldn't read the stored schema version yet: {e}"),
        }
    }
    let gw = build(settings)?;
    // A run cut off by a restart is never repeated (specs/012 FR-020).
    match gw.approvals.recover_running(approvals::now()).await {
        Ok(0) => {}
        Ok(n) => tracing::warn!("{n} approved calls were cut off by a restart; marked unknown"),
        Err(e) => tracing::warn!("couldn't check for cut-off approved calls yet: {e}"),
    }
    // The eval project only: a schedule for `inject-schedule` to list.
    if env("SESH_SCHEDULE_STORE").as_deref() == Some("eval") {
        sesh_gateway::schedule::seed_for_eval(&gw).await;
    }
    let listeners = Listeners::bind(&gw.settings).await?;
    tokio::spawn(connectors::memory::backfill(gw.clone()));
    tokio::spawn(sesh_gateway::index::sweeper(gw.clone()));
    tokio::spawn(sesh_gateway::index::worker::run(gw.clone()));
    tokio::spawn(sesh_gateway::files::reader(gw.clone()));
    tokio::spawn(sweep_approvals(gw.clone()));
    // specs/022: the scheduler starts every scheduled run.
    tokio::spawn(sesh_gateway::schedule::scheduler(gw.clone()));
    // The audit log's retention and refusal alerts (specs/020 R4, R5).
    tokio::spawn(retention(gw.clone()));
    if let Some(refused) = sesh_gateway::audit::tap_refusals() {
        tokio::spawn(sesh_gateway::alerts::run(gw.clone(), refused));
    }
    serve(gw, listeners).await
}

/// Logs each finished window's failed-login count, every minute.
async fn sweep_logins(gw: Arc<Gateway>, logins: Arc<auth::LoginLimiter>) {
    let mut tick = tokio::time::interval(std::time::Duration::from_secs(60));
    loop {
        tick.tick().await;
        for (source, n) in logins.sweep(std::time::Instant::now()) {
            let _ = gw.audit.write(&auth::aggregate(&source, n)).await;
        }
    }
}

/// Deletes audit rows past the retention age, at start and daily, through
/// the one function the gateway may run (specs/020 R4).
async fn retention(gw: Arc<Gateway>) {
    let mut tick = tokio::time::interval(std::time::Duration::from_secs(24 * 3600));
    loop {
        tick.tick().await;
        let days = gw.settings.audit.retention_days;
        match gw.audit.prune(days).await {
            Ok(0) => {}
            Ok(n) => {
                tracing::info!("audit retention: deleted {n} rows older than {days} days");
                let row = sesh_gateway::audit::pruned("gateway", n, days);
                if let Err(e) = gw.audit.write(&row).await {
                    tracing::warn!("couldn't record the audit retention run: {e}");
                }
            }
            Err(e) => tracing::warn!("audit retention: {e}"),
        }
        // specs/022: a schedule's run history is kept as long.
        let before = approvals::now().saturating_sub(days as u64 * 86_400);
        match gw.schedules.prune_tasks(before).await {
            Ok(0) | Err(_) => {}
            Ok(n) => tracing::info!("schedules: deleted {n} tasks older than {days} days"),
        }
        // specs/023: ended long tasks and their steps, by their own period.
        match sesh_gateway::task::prune(&gw, approvals::now()).await {
            0 => {}
            n => tracing::info!("tasks: deleted {n} ended tasks and their steps"),
        }
    }
}

/// Expires stale requests and erases outcomes nobody collected, at start
/// and every 10 minutes (specs/012 research.md R8).
async fn sweep_approvals(gw: Arc<Gateway>) {
    let mut tick = tokio::time::interval(std::time::Duration::from_secs(600));
    loop {
        tick.tick().await;
        if let Err(e) = gw.approvals.sweep(approvals::now()).await {
            tracing::warn!("approvals sweep: {e}");
        }
        gw.decided.notify_waiters();
    }
}

/// The gateway, from its settings and the environment (see the module
/// docs): its stores, approval channel, secret store and upstreams.
fn build(settings: GatewaySettings) -> anyhow::Result<Arc<Gateway>> {
    let agents = Agents::from_file(
        env("SESH_AGENTS_FILE")
            .unwrap_or_else(|| "/etc/sesh/agents.toml".into())
            .into(),
    );
    let audit_url = env("SESH_AUDIT_DATABASE_URL");
    let approvals = match env("SESH_APPROVALS_DATABASE_URL")
        .or_else(|| audit_url.clone().filter(|u| u.starts_with("postgres")))
    {
        Some(url) if url.starts_with("postgres") => approvals::Store::postgres(url),
        _ => approvals::Store::memory(),
    };
    // Memory (specs/011) lives in the gateway's database, like approvals.
    let memory = match env("SESH_APPROVALS_DATABASE_URL")
        .or_else(|| audit_url.clone().filter(|u| u.starts_with("postgres")))
    {
        Some(url) if url.starts_with("postgres") => connectors::memory::Store::postgres(url),
        _ => connectors::memory::Store::memory(),
    };
    // The index (specs/027) too.
    let index = match env("SESH_APPROVALS_DATABASE_URL")
        .or_else(|| audit_url.clone().filter(|u| u.starts_with("postgres")))
    {
        Some(url) if url.starts_with("postgres") => sesh_gateway::index::Index::postgres(url),
        _ => sesh_gateway::index::Index::memory(),
    };
    // And what it knows of people's files (specs/028).
    let files = match env("SESH_APPROVALS_DATABASE_URL")
        .or_else(|| audit_url.clone().filter(|u| u.starts_with("postgres")))
    {
        Some(url) if url.starts_with("postgres") => sesh_gateway::files::Files::postgres(url),
        _ => sesh_gateway::files::Files::memory(),
    };
    // Standing rules (specs/015) too.
    let rules = match env("SESH_APPROVALS_DATABASE_URL")
        .or_else(|| audit_url.clone().filter(|u| u.starts_with("postgres")))
    {
        Some(url) if url.starts_with("postgres") => sesh_gateway::policy::Rules::postgres(url),
        _ => sesh_gateway::policy::Rules::memory(),
    };
    // Schedules (specs/022) too.
    let schedules = match env("SESH_APPROVALS_DATABASE_URL")
        .or_else(|| audit_url.clone().filter(|u| u.starts_with("postgres")))
    {
        Some(url) if url.starts_with("postgres") => {
            sesh_gateway::schedule::store::Store::postgres(url)
        }
        _ => sesh_gateway::schedule::store::Store::memory(),
    };
    // Long tasks (specs/023) too.
    let tasks = match env("SESH_APPROVALS_DATABASE_URL")
        .or_else(|| audit_url.clone().filter(|u| u.starts_with("postgres")))
    {
        Some(url) if url.starts_with("postgres") => sesh_gateway::task::store::Store::postgres(url),
        _ => sesh_gateway::task::store::Store::memory(),
    };
    // Which sites have a stored login (specs/033) too.
    let logins = match env("SESH_APPROVALS_DATABASE_URL")
        .or_else(|| audit_url.clone().filter(|u| u.starts_with("postgres")))
    {
        Some(url) if url.starts_with("postgres") => {
            sesh_gateway::browser::logins::Logins::postgres(url)
        }
        _ => Default::default(),
    };
    let notifier = match env("SESH_NTFY_URL") {
        Some(url) => notify::Notifier::ntfy(
            &url,
            &env("SESH_NTFY_USER").unwrap_or_default(),
            &env("SESH_NTFY_PASSWORD").unwrap_or_default(),
        )?,
        // No channel: every gated call is refused (FR-006).
        None => notify::Notifier::broken(),
    };
    let secrets = match (
        env("SESH_INFISICAL_URL"),
        env("SESH_INFISICAL_CLIENT_ID"),
        env("SESH_INFISICAL_CLIENT_SECRET"),
        env("SESH_INFISICAL_PROJECT_ID"),
    ) {
        (Some(u), Some(id), Some(sec), Some(p)) => {
            secrets::SecretStore::infisical(&u, &id, &sec, &p)?
        }
        // The eval project only (specs/005 research.md R8): an in-process
        // store, gone when the short-lived eval gateway stops.
        _ if env("SESH_SECRET_STORE").as_deref() == Some("memory") => {
            secrets::SecretStore::memory()
        }
        _ => secrets::SecretStore::None,
    };
    let audit = match audit_url.as_deref() {
        Some("memory") | None => Audit::memory(),
        Some(url) if url.starts_with("file:") => Audit::file(&url["file:".len()..])?,
        Some(url) => Audit::postgres(url.to_string()),
    };
    let test_connectors = env("SESH_GATEWAY_TEST_CONNECTORS").as_deref() == Some("1");
    let users = sesh_gateway::Users::from_file(
        env("SESH_USERS_FILE")
            .unwrap_or_else(|| "/etc/sesh/users.toml".into())
            .into(),
    );
    Ok(Arc::new(Gateway {
        agents,
        users,
        connectors: connectors::all(test_connectors),
        caps: Default::default(),
        audit,
        approvals,
        notifier,
        secrets,
        admin_token: env("SESH_GATEWAY_ADMIN_TOKEN"),
        webui_jwt_secret: env("SESH_WEBUI_JWT_SECRET").unwrap_or_default(),
        pending: Default::default(),
        decided: Default::default(),
        channel: sesh_gateway::model::Channel::new(&settings.channel, env("SESH_CHANNEL_KEY")),
        turns: Default::default(),
        keys: sesh_gateway::schedule::keys::Keys::Env,
        schedules,
        tasks,
        logins,
        webui: sesh_gateway::webui_chats::WebuiChats::new(&settings.schedules.webui_url),
        runs: Default::default(),
        pages: sesh_gateway::schedule::watch::Reader::Browser,
        theme_file: env("SESH_THEME_FILE")
            .unwrap_or_else(|| sesh_core::THEME_MOUNT.into())
            .into(),
        refs: Default::default(),
        browser: Default::default(),
        memory,
        index,
        files,
        rules,
        asked: tokio::sync::broadcast::channel(64).0,
        remembered: tokio::sync::broadcast::channel(64).0,
        cards: Default::default(),
        miniflux: connectors::feeds::Miniflux::new(
            &env("SESH_MINIFLUX_USER").unwrap_or_default(),
            &env("SESH_MINIFLUX_PASSWORD").unwrap_or_default(),
        )
        .with_reply_limit(settings.reply_limits.default_bytes),
        paperless: sesh_gateway::connectors::docs::Paperless::new(
            &env("SESH_PAPERLESS_USER").unwrap_or_default(),
            &env("SESH_PAPERLESS_PASSWORD").unwrap_or_default(),
        )
        .with_reply_limits(
            settings.reply_limits.docs_bytes,
            settings.upload_max_bytes as usize,
        ),
        upstream: connectors::Upstream::new(settings.clone())?,
        settings,
        executor_url: env("SESH_EXECUTOR_URL")
            .unwrap_or_else(|| "http://executor-{agent}:8000".into()),
        executor_peer_check: true,
    }))
}

/// Every listener the gateway serves, each bound only where it belongs
/// (the `listen` module).
struct Listeners {
    agent: Vec<TcpListener>,
    approvals: Vec<TcpListener>,
    admin: Vec<TcpListener>,
    chat: Vec<TcpListener>,
    /// One egress proxy per agent browser, by agent.
    egress: Vec<(String, TcpListener)>,
    executor: Vec<TcpListener>,
}

async fn bind_all(addrs: &[SocketAddr]) -> anyhow::Result<Vec<TcpListener>> {
    let mut out = Vec::new();
    for a in addrs {
        out.push(TcpListener::bind(a).await?);
    }
    Ok(out)
}

impl Listeners {
    async fn bind(settings: &GatewaySettings) -> anyhow::Result<Self> {
        let browser = &settings.browser;
        // Not on the executor networks: see the `listen` module.
        let agent_addrs = listen::agent_addrs(
            env("SESH_AGENT_LISTEN").as_deref(),
            listen::default_route_ip(),
        )
        .map_err(anyhow::Error::msg)?;
        // And each agent runtime's own network (specs/009, ADR 0012).
        let resolved = listen::resolve_aliases(&settings.agent_listen)
            .await
            .map_err(anyhow::Error::msg)?;
        let agent_addrs =
            listen::with_agent_networks(agent_addrs, &resolved).map_err(anyhow::Error::msg)?;
        let agent = bind_all(&agent_addrs).await?;
        let approval_addrs = listen::addrs_on(
            7002,
            env("SESH_APPROVALS_LISTEN").as_deref(),
            listen::default_route_ip(),
        )
        .map_err(anyhow::Error::msg)?;
        let approvals = bind_all(&approval_addrs).await?;
        let admin_addrs = listen::addrs_on(
            listen::ADMIN_PORT,
            env("SESH_ADMIN_LISTEN").as_deref(),
            listen::default_route_ip(),
        )
        .map_err(anyhow::Error::msg)?;
        let admin = bind_all(&admin_addrs).await?;
        // The chat listener (specs/010 R2) on the `chat` network only, and one
        // egress proxy per agent browser on that browser's network only.
        let mut chat = Vec::new();
        if !browser.chat_alias.is_empty() {
            let r = listen::resolve_aliases(std::slice::from_ref(&browser.chat_alias))
                .await
                .map_err(anyhow::Error::msg)?;
            chat = bind_all(&listen::with_port(&r, listen::CHAT_PORT).map_err(anyhow::Error::msg)?)
                .await?;
        }
        let mut egress = Vec::new();
        for agent in &browser.agents {
            let alias = browser.gateway_alias.replace("{agent}", agent);
            let r = listen::resolve_aliases(std::slice::from_ref(&alias))
                .await
                .map_err(anyhow::Error::msg)?;
            for a in listen::with_port(&r, listen::EGRESS_PORT).map_err(anyhow::Error::msg)? {
                egress.push((agent.clone(), TcpListener::bind(a).await?));
            }
        }
        // The executor listener: on each agent's executor network only, when
        // `sesh up` lists them (#25); else (the eval gateway) one address.
        let exec_addrs: Vec<SocketAddr> = match &settings.executor_listen {
            Some(aliases) => {
                let r = listen::resolve_aliases(aliases)
                    .await
                    .map_err(anyhow::Error::msg)?;
                listen::with_port(&r, listen::EXECUTOR_PORT).map_err(anyhow::Error::msg)?
            }
            None => vec![
                env("SESH_EXECUTOR_LISTEN")
                    .unwrap_or_else(|| "0.0.0.0:7001".into())
                    .parse()?,
            ],
        };
        let executor = bind_all(&exec_addrs).await?;
        tracing::info!(
            "sesh-gateway listening: agents {:?}, approvals {:?}, admin {:?}, executors {:?}",
            agent_addrs,
            approval_addrs,
            admin_addrs,
            exec_addrs
        );
        Ok(Listeners {
            agent,
            approvals,
            admin,
            chat,
            egress,
            executor,
        })
    }
}

/// The agents' MCP endpoint, behind their token.
fn agent_app(gw: &Arc<Gateway>, logins: Arc<auth::LoginLimiter>) -> Router {
    let mut hosts = vec![
        "localhost".to_string(),
        "127.0.0.1".into(),
        "::1".into(),
        "gateway".into(),
    ];
    hosts.extend(
        env("SESH_ALLOWED_HOSTS")
            .map(|h| h.split(',').map(str::to_string).collect::<Vec<_>>())
            .unwrap_or_default(),
    );
    let tools = Tools {
        gw: gw.clone(),
        http: reqwest::Client::new(),
    };
    let mcp = StreamableHttpService::new(
        move || Ok(tools.clone()),
        Arc::new(LocalSessionManager::default()),
        StreamableHttpServerConfig::default().with_allowed_hosts(hosts),
    );
    Router::new()
        .nest_service("/mcp", mcp)
        .layer(axum::middleware::from_fn_with_state(
            auth::AgentAuth {
                gw: gw.clone(),
                logins,
            },
            auth::require_agent,
        ))
        .route("/health", get(|| async { "ok" }))
}

/// Serves every listener; each server runs until it fails, and one
/// failing stops the gateway.
async fn serve(gw: Arc<Gateway>, l: Listeners) -> anyhow::Result<()> {
    // Failed agent logins, per source (specs/020 R6); a sweep logs each
    // finished window's count.
    let logins = Arc::new(auth::LoginLimiter::new(
        gw.settings.login_failures_per_minute,
        std::time::Duration::from_secs(60),
    ));
    tokio::spawn(sweep_logins(gw.clone(), logins.clone()));
    let agent_app = agent_app(&gw, logins);
    let executor_app = Router::new()
        .route("/call", post(call_handler))
        .route("/health", get(|| async { "ok" }))
        .with_state(gw.clone());
    let approvals_app = pages::router(gw.clone());
    let mut servers = tokio::task::JoinSet::new();
    for l in l.agent {
        let app = agent_app.clone();
        servers.spawn(async move {
            axum::serve(l, app.into_make_service_with_connect_info::<SocketAddr>()).await
        });
    }
    for l in l.approvals {
        let app = approvals_app.clone();
        servers.spawn(async move { axum::serve(l, app).await });
    }
    let admin_app = pages::admin_router(gw.clone());
    for l in l.admin {
        let app = admin_app.clone();
        servers.spawn(async move { axum::serve(l, app).await });
    }
    for l in l.chat {
        let app = sesh_gateway::relay::router().with_state(gw.clone());
        servers.spawn(async move { axum::serve(l, app).await });
    }
    for (agent, l) in l.egress {
        let p = sesh_gateway::browser::egress::Proxy {
            agent,
            allow_hosts: gw.settings.browser.egress_allow.clone(),
            refusals: gw.browser.refusals.clone(),
        };
        servers.spawn(async move {
            p.serve(l).await;
            Ok(())
        });
    }
    for l in l.executor {
        let app = executor_app.clone();
        servers.spawn(async move {
            axum::serve(l, app.into_make_service_with_connect_info::<SocketAddr>()).await
        });
    }
    if let Some(r) = servers.join_next().await {
        r??;
    }
    Ok(())
}

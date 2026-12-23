//! The gateway's listeners (specs/037 contract §1; ADR 0004, ADR 0011,
//! ADR 0024; `sesh_core::layout`): one function, [`serve`], serves the
//! whole gateway from a `Kernel` and what was built around it, each port
//! with exactly its routes.
//!
//! - **Agent** (`:7000`): the MCP tools behind the agent's token, and
//!   `/health`. Binds loopback, the default-route address and the
//!   gateway's address on each agent runtime's network; never a wildcard.
//! - **Executor** (`:7001`): `/call`, with an execution's capability from
//!   the agent's own executor; an agent's token is refused there. Binds
//!   on each executor network's alias only.
//! - **People** (`:7002`): the cards, the theme, the icon font, an ask's
//!   status page and `/health`. No `/admin` route; an agent's token is
//!   refused (403, audited) on every route.
//! - **Chat** (`:7003`): the relay, on the chat network only.
//! - **Admin** (`:7005`): the operator's commands, the supervisor's
//!   report, the model and secret-store checks, behind the admin token;
//!   published on the host's loopback only.
//!
//! - **Egress** (`:7004`): the one way out of a session's container
//!   (`core/egress.rs`), one listener an agent, on the gateway's address
//!   on that agent's container network only.
//!
//! Every background job starts under one [`Supervisor`]: the
//! core's (`start_core_jobs`), the failed-login windows' audit and the
//! release of what waited for quiet hours.

use super::agents::mcp::Tools;
use super::agents::{self, Surface};
use super::audit::{Entry, Outcome as Logged, Who};
use super::cards::routes::{self as card_routes, Site};
use super::commands::{self, Admin, Hand};
use super::deferred::{Periods, Supervisor, start_core_jobs};
use super::kernel::Kernel;
use super::notify::Limited;
use super::relay::{self, Relay};
use super::runs::handed::Handed;
use super::runs::scheduler::Scheduler;
use axum::Router;
use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpListener;

pub const AGENT_PORT: u16 = 7000;
pub const EXECUTOR_PORT: u16 = 7001;
pub const PEOPLE_PORT: u16 = 7002;
pub const CHAT_PORT: u16 = sesh_core::layout::CHAT_PORT;
pub const ADMIN_PORT: u16 = sesh_core::layout::ADMIN_PORT;
pub const EGRESS_PORT: u16 = sesh_core::layout::EGRESS_PORT;

/// Everything the ports serve from.
pub struct Gateway {
    pub kernel: Arc<Kernel>,
    pub surface: Arc<Surface>,
    pub relay: Arc<Relay>,
    pub scheduler: Arc<Scheduler>,
    /// A test stack's hand-over of background runs to its harness
    /// (`core/runs/handed.rs`); none on a household's gateway.
    pub handed: Option<Arc<Handed>>,
    /// The core's notifier, whose quiet hours' release is a job.
    pub notifier: Option<Arc<Limited>>,
    /// The cards' framing origins and the operator's stylesheet.
    pub origins: Vec<String>,
    pub theme: Option<std::path::PathBuf>,
    /// Host names the MCP endpoint answers to, beside the usual ones.
    pub mcp_hosts: Vec<String>,
}

/// The bound listeners, one list a port.
#[derive(Default)]
pub struct Listeners {
    pub agent: Vec<TcpListener>,
    pub executor: Vec<TcpListener>,
    pub people: Vec<TcpListener>,
    pub chat: Vec<TcpListener>,
    pub admin: Vec<TcpListener>,
    /// The egress port's listeners, each with the agent whose container
    /// reaches it.
    pub egress: Vec<(String, TcpListener)>,
}

/// The served gateway: its jobs' supervisor and its servers.
pub struct Served {
    pub supervisor: Arc<Supervisor>,
    servers: Vec<tokio::task::JoinHandle<()>>,
}

impl Served {
    /// Stops every server and job.
    pub fn stop(&self) {
        self.supervisor.stop();
        for s in &self.servers {
            s.abort();
        }
    }
}

impl Drop for Served {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Refuses an agent's token on the people's port: 403, audited against
/// the agent (L-ISO-055, L-EGR-009).
async fn no_agent_tokens(State(k): State<Arc<Kernel>>, req: Request, next: Next) -> Response {
    if let Some(a) = agents::auth::bearer(req.headers()).and_then(|t| k.directory.agent_by_token(t))
    {
        let mut e = Entry::new(Who::Agent(a.id), Logged::Refused);
        e.reason = Some("an agent's token on the people's port".into());
        let _ = k.audit.write(&e).await;
        return (StatusCode::FORBIDDEN, "agent tokens aren't accepted here").into_response();
    }
    next.run(req).await
}

/// The agent port's routes.
pub fn agent_router(g: &Gateway) -> Router {
    let mut hosts = vec![
        "localhost".to_string(),
        "127.0.0.1".into(),
        "::1".into(),
        "gateway".into(),
    ];
    hosts.extend(g.mcp_hosts.iter().cloned());
    let tools = Tools {
        surface: g.surface.clone(),
    };
    let mcp = StreamableHttpService::new(
        move || Ok(tools.clone()),
        Arc::new(LocalSessionManager::default()),
        StreamableHttpServerConfig::default().with_allowed_hosts(hosts),
    );
    Router::new()
        .nest_service("/mcp", mcp)
        .layer(axum::middleware::from_fn_with_state(
            g.surface.clone(),
            agents::auth::require_agent,
        ))
        .route("/health", get(|| async { "ok" }))
}

/// The executor port's routes.
pub fn executor_router(g: &Gateway) -> Router {
    Router::new()
        .route("/call", post(agents::call::handler))
        .with_state(g.surface.clone())
}

/// The people's port's routes.
pub fn people_router(g: &Gateway) -> Router {
    card_routes::router(Site {
        kernel: g.kernel.clone(),
        origins: g.origins.clone(),
        theme: g.theme.clone(),
    })
    .merge(
        Router::new()
            .route("/status/{id}/{token}", get(agents::status::status))
            .with_state(g.kernel.clone()),
    )
    .route("/health", get(|| async { "ok" }))
    .layer(axum::middleware::from_fn_with_state(
        g.kernel.clone(),
        no_agent_tokens,
    ))
}

/// Serves every port, and starts every job under one supervisor.
pub async fn serve(g: Gateway, l: Listeners, periods: Periods) -> Served {
    let supervisor = Arc::new(Supervisor::new(g.kernel.clone(), Duration::from_secs(5)));
    start_core_jobs(&supervisor, g.scheduler.clone(), periods).await;
    {
        let s = g.surface.clone();
        supervisor.every("logins", Duration::from_secs(60), move || {
            let s = s.clone();
            Box::pin(async move {
                agents::auth::sweep(&s).await;
                s.kernel.live_sweep(std::time::Instant::now()).await;
            })
        });
    }
    if let Some(n) = g.notifier.clone() {
        supervisor.every("notify", Duration::from_secs(60), move || {
            let n = n.clone();
            Box::pin(async move {
                n.release().await;
            })
        });
    }
    let apps = [
        (l.agent, agent_router(&g)),
        (l.executor, executor_router(&g)),
        (l.people, people_router(&g)),
        (l.chat, relay::router(g.relay.clone())),
        (
            l.admin,
            commands::router(Admin {
                kernel: g.kernel.clone(),
                supervisor: Some(supervisor.clone()),
                hand: g
                    .handed
                    .clone()
                    .map(|handed| Hand::new(g.kernel.clone(), g.scheduler.clone(), handed)),
            }),
        ),
    ];
    let mut servers = vec![];
    for (agent, listener) in l.egress {
        let proxy = super::egress::Proxy {
            agent,
            allow: g.kernel.settings.egress_allow.clone(),
            refusals: g.kernel.egress.clone(),
            gate: Some(g.kernel.clone()),
        };
        servers.push(tokio::spawn(proxy.serve(listener)));
    }
    for (listeners, app) in apps {
        for listener in listeners {
            let app = app.clone();
            servers.push(tokio::spawn(async move {
                let _ = axum::serve(
                    listener,
                    app.into_make_service_with_connect_info::<SocketAddr>(),
                )
                .await;
            }));
        }
    }
    Served {
        supervisor,
        servers,
    }
}

// ---------------------------------------------------------------------------
// Where each port binds (L-ISO-019, L-EGR-008)

/// What decides the addresses: configured lists (comma separated), the
/// default route's address, and the aliases resolved on each network.
#[derive(Default)]
pub struct Where<'a> {
    pub agent: Option<&'a str>,
    pub people: Option<&'a str>,
    pub admin: Option<&'a str>,
    pub route_ip: Option<IpAddr>,
    /// The gateway's alias on each agent runtime's network.
    pub agent_nets: &'a [(String, Vec<IpAddr>)],
    /// Its alias on each executor network.
    pub executor_nets: &'a [(String, Vec<IpAddr>)],
    /// Its alias on the chat network.
    pub chat_net: &'a [(String, Vec<IpAddr>)],
    /// Its alias on each agent's session container network, by agent.
    pub egress_nets: &'a [(String, Vec<IpAddr>)],
}

/// The addresses of each port.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Plan {
    pub agent: Vec<SocketAddr>,
    pub executor: Vec<SocketAddr>,
    pub people: Vec<SocketAddr>,
    pub chat: Vec<SocketAddr>,
    pub admin: Vec<SocketAddr>,
    /// Each agent's egress address.
    pub egress: Vec<(String, SocketAddr)>,
}

/// A configured list wins (a malformed one is an error); otherwise
/// loopback and the default route's address.
pub fn addrs_on(
    port: u16,
    configured: Option<&str>,
    route_ip: Option<IpAddr>,
) -> Result<Vec<SocketAddr>, String> {
    if let Some(list) = configured {
        return list
            .split(',')
            .map(str::trim)
            .filter(|a| !a.is_empty())
            .map(|a| a.parse().map_err(|_| format!("bad listen address {a}")))
            .collect();
    }
    let mut addrs = vec![SocketAddr::from((Ipv4Addr::LOCALHOST, port))];
    if let Some(ip) = route_ip.filter(|ip| !ip.is_unspecified() && !ip.is_loopback()) {
        addrs.push(SocketAddr::new(ip, port));
    }
    Ok(addrs)
}

/// Each alias's usable addresses on `port`: an alias with none (only a
/// wildcard, loopback or nothing) stops the gateway, naming it.
pub fn on_nets(resolved: &[(String, Vec<IpAddr>)], port: u16) -> Result<Vec<SocketAddr>, String> {
    let mut out = vec![];
    for (alias, ips) in resolved {
        let usable: Vec<&IpAddr> = ips
            .iter()
            .filter(|ip| ip.is_ipv4() && !ip.is_unspecified() && !ip.is_loopback())
            .collect();
        if usable.is_empty() {
            return Err(format!(
                "the network alias {alias} has no address on this container; not starting"
            ));
        }
        for ip in usable {
            let a = SocketAddr::new(*ip, port);
            if !out.contains(&a) {
                out.push(a);
            }
        }
    }
    Ok(out)
}

/// Every port's addresses, as `sesh_core::layout` puts the gateway on
/// its networks.
pub fn plan(w: &Where) -> Result<Plan, String> {
    let mut agent = addrs_on(AGENT_PORT, w.agent, w.route_ip)?;
    for a in on_nets(w.agent_nets, AGENT_PORT)? {
        if !agent.contains(&a) {
            agent.push(a);
        }
    }
    Ok(Plan {
        agent,
        executor: on_nets(w.executor_nets, EXECUTOR_PORT)?,
        people: addrs_on(PEOPLE_PORT, w.people, w.route_ip)?,
        chat: on_nets(w.chat_net, CHAT_PORT)?,
        admin: addrs_on(ADMIN_PORT, w.admin, w.route_ip)?,
        egress: {
            let mut out = vec![];
            for (agent, ips) in w.egress_nets {
                for a in on_nets(&[(agent.clone(), ips.clone())], EGRESS_PORT)? {
                    out.push((agent.clone(), a));
                }
            }
            out
        },
    })
}

/// The local address the kernel would use to reach the outside, if any
/// (connecting a UDP socket sends nothing).
pub fn default_route_ip() -> Option<IpAddr> {
    let s = std::net::UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    s.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    let ip = s.local_addr().ok()?.ip();
    (!ip.is_unspecified() && !ip.is_loopback()).then_some(ip)
}

/// Resolves each alias, retrying while Docker attaches the networks.
pub async fn resolve(aliases: &[String]) -> Vec<(String, Vec<IpAddr>)> {
    let mut out = vec![];
    for alias in aliases {
        let mut ips = vec![];
        for _ in 0..30 {
            if let Ok(found) = tokio::net::lookup_host((alias.as_str(), 0)).await {
                ips = found.map(|a| a.ip()).collect();
            }
            if !ips.is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        out.push((alias.clone(), ips));
    }
    out
}

impl Listeners {
    /// Binds every address of `p`.
    pub async fn bind(p: &Plan) -> std::io::Result<Listeners> {
        async fn all(addrs: &[SocketAddr]) -> std::io::Result<Vec<TcpListener>> {
            let mut out = vec![];
            for a in addrs {
                out.push(TcpListener::bind(a).await?);
            }
            Ok(out)
        }
        Ok(Listeners {
            agent: all(&p.agent).await?,
            executor: all(&p.executor).await?,
            people: all(&p.people).await?,
            chat: all(&p.chat).await?,
            admin: all(&p.admin).await?,
            egress: {
                let mut out = vec![];
                for (agent, a) in &p.egress {
                    out.push((agent.clone(), TcpListener::bind(a).await?));
                }
                out
            },
        })
    }
}

#[cfg(test)]
mod tests;

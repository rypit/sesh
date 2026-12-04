//! sesh-gateway: the only way out for agents (constitution II, ADR 0004).
//!
//! Two listeners: agents reach the MCP tools on `:7000` with their token;
//! executors reach `/call` on `:7001` with a per-execution capability.

#![forbid(unsafe_code)]

pub mod alerts;
pub mod approvals;
pub mod audit;
pub mod auth;
pub mod browser;
pub mod calls;
pub mod capability;
pub mod connectors;
// The core and the features (specs/037, ADR 0043): the rewrite's two
// parts, which replace the modules around them as each is ported.
pub mod core;
pub mod db;
pub mod executor;
pub mod features;
pub mod files;
pub mod index;
pub mod limits;
pub mod listen;
pub mod mcp;
pub mod model;
pub mod netaddr;
pub mod notify;
pub mod owners;
pub mod pages;
pub mod policy;
pub mod redact;
pub mod refs;
pub mod relay;
pub mod schedule;
pub mod schema;
pub mod secrets;
pub mod task;
pub mod webui_chats;

use sesh_core::util::Locked;
use sesh_core::{Agent, AgentsFile, ConnectorDescriptor, GatewaySettings, User, UsersFile};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

/// Reloads `agents.toml` when its modification time changes, so
/// `sesh agent add/remove` takes effect without a restart.
pub struct Agents {
    path: Option<PathBuf>,
    cached: Mutex<(Option<SystemTime>, AgentsFile)>,
}

impl Agents {
    pub fn from_file(path: PathBuf) -> Self {
        Agents {
            path: Some(path),
            cached: Mutex::new((None, AgentsFile::default())),
        }
    }

    pub fn fixed(file: AgentsFile) -> Self {
        Agents {
            path: None,
            cached: Mutex::new((None, file)),
        }
    }

    fn current(&self) -> AgentsFile {
        let mut c = self.cached.locked();
        if let Some(path) = &self.path {
            let mtime = std::fs::metadata(path).and_then(|m| m.modified()).ok();
            if mtime != c.0 {
                match std::fs::read_to_string(path).map(|t| AgentsFile::parse(&t)) {
                    Ok(Ok(f)) => *c = (mtime, f),
                    // An unreadable file means no agents: fail closed.
                    _ => *c = (mtime, AgentsFile::default()),
                }
            }
        }
        c.1.clone()
    }

    pub fn by_token(&self, token: &str) -> Option<Agent> {
        self.current().by_token(token).cloned()
    }

    pub fn get(&self, name: &str) -> Option<Agent> {
        self.current().get(name).cloned()
    }

    pub fn all(&self) -> Vec<Agent> {
        self.current().agents
    }
}

/// Reloads `users.toml` when it changes (specs/005); fails closed.
pub struct Users {
    path: Option<PathBuf>,
    cached: Mutex<(Option<SystemTime>, UsersFile)>,
}

impl Users {
    pub fn from_file(path: PathBuf) -> Self {
        Users {
            path: Some(path),
            cached: Mutex::new((None, UsersFile::default())),
        }
    }

    pub fn fixed(file: UsersFile) -> Self {
        Users {
            path: None,
            cached: Mutex::new((None, file)),
        }
    }

    pub fn get(&self, name: &str) -> Option<User> {
        self.current().get(name).cloned()
    }

    pub fn all(&self) -> Vec<User> {
        self.current().users
    }

    /// The whole file as last read (empty when unreadable: fail closed).
    pub fn file(&self) -> UsersFile {
        self.current()
    }

    fn current(&self) -> UsersFile {
        let mut c = self.cached.locked();
        if let Some(path) = &self.path {
            let mtime = std::fs::metadata(path).and_then(|m| m.modified()).ok();
            if mtime != c.0 {
                match std::fs::read_to_string(path).map(|t| UsersFile::parse(&t)) {
                    Ok(Ok(f)) => *c = (mtime, f),
                    _ => *c = (mtime, UsersFile::default()),
                }
            }
        }
        c.1.clone()
    }
}

pub struct Gateway {
    pub agents: Agents,
    pub users: Users,
    pub settings: GatewaySettings,
    pub connectors: Vec<ConnectorDescriptor>,
    pub caps: capability::Capabilities,
    pub audit: audit::Audit,
    pub upstream: connectors::Upstream,
    /// `{agent}` is replaced by the agent's name.
    pub executor_url: String,
    /// Accept a call only from the address the calling agent's executor
    /// host resolves to (ADR 0009): a capability is useless from anywhere
    /// else, such as an adopted service sharing a network with the gateway.
    pub executor_peer_check: bool,
    /// Approval requests and credential forms (specs/004).
    pub approvals: approvals::Store,
    pub notifier: notify::Notifier,
    pub secrets: secrets::SecretStore,
    /// The operator's token for `/admin/*` on the approvals listener.
    pub admin_token: Option<String>,
    /// The secret Open WebUI signs its user header with (specs/010 R2);
    /// empty refuses every chat.
    pub webui_jwt_secret: String,
    pub refs: std::sync::Arc<refs::Refs>,
    /// The browser (specs/010): sessions, egress refusals, live grants.
    pub browser: browser::Hub,
    /// Memory (specs/011): facts per owner, in the gateway's database.
    pub memory: connectors::memory::Store,
    /// What the gateway knows of each person's files (specs/028).
    pub files: files::Files,
    /// The index (specs/027): everything a person has that can be found.
    pub index: index::Index,
    /// Standing rules (specs/015), in the gateway's database.
    pub rules: policy::Rules,
    /// Requests just asked, by agent (specs/015 R6): the chat relay adds
    /// a card for each to the owner's reply.
    pub asked: tokio::sync::broadcast::Sender<(String, String)>,
    /// Memory changes just made, by agent (specs/024 R5): the chat relay
    /// counts them for the turn in progress and adds a note to the reply.
    pub remembered: tokio::sync::broadcast::Sender<(String, connectors::memory::Change)>,
    /// Approval cards' grants.
    pub cards: approvals::cards::Cards,
    pub paperless: connectors::docs::Paperless,
    /// The feed service (specs/006): one Miniflux user per owner.
    pub miniflux: connectors::feeds::Miniflux,
    /// Approvals a running execution is waiting for, by execution id.
    pub pending: Mutex<std::collections::HashMap<String, Vec<approvals::Request>>>,
    /// The gateway's model channel (specs/026): its only way to a model.
    pub channel: model::Channel,
    /// Woken whenever a request is decided, finishes running or expires,
    /// so a waiting `execute` reply re-reads its requests (specs/021 R1).
    pub decided: tokio::sync::Notify,
    /// Chat turns in progress, and the chat each approval request was
    /// asked in (specs/022 R4, R10).
    pub turns: std::sync::Arc<relay::turns::Turns>,
    /// Each runtime's API key and each person's chat key (specs/022).
    pub keys: schedule::keys::Keys,
    /// Schedules and their tasks (specs/022), in the gateway's database.
    pub schedules: schedule::store::Store,
    /// Open WebUI's chats, where a schedule's results are posted.
    pub webui: webui_chats::WebuiChats,
    /// Scheduled runs and long tasks' pieces in progress, by agent.
    pub runs: schedule::run::Runs,
    /// Long tasks and the steps of tasks and scheduled runs (specs/023).
    pub tasks: task::store::Store,
    /// Which sites each person has a login stored for (specs/033).
    pub logins: browser::logins::Logins,
    /// How a watched page is read (the agent's browser).
    pub pages: schedule::watch::Reader,
    /// The operator's stylesheet, mounted read-only, served to cards at
    /// `/theme.css` (specs/035; `sesh_core::THEME_MOUNT` in the stack).
    pub theme_file: std::path::PathBuf,
}

impl Gateway {
    /// The descriptors of the connectors `agent` may use.
    pub fn connectors_for(&self, agent: &Agent) -> Vec<ConnectorDescriptor> {
        self.connectors
            .iter()
            .filter(|c| agent.connectors.contains(&c.name))
            .cloned()
            .collect()
    }

    pub fn deadline(&self) -> Duration {
        Duration::from_secs(self.settings.deadline_secs)
    }

    pub fn executor_url_for(&self, agent: &str) -> String {
        self.executor_url.replace("{agent}", agent)
    }

    pub fn approval_limits(&self) -> approvals::Limits {
        approvals::Limits {
            ttl_secs: self.settings.approval_ttl_secs,
            pending_max: self.settings.approvals_pending_max,
            per_hour: self.settings.approvals_per_hour,
            base_url: self.settings.approvals_base_url.clone(),
        }
    }

    /// Records that `execution` is waiting for `r`.
    pub fn note_pending(&self, execution: &str, r: &approvals::Request) {
        let mut p = self.pending.locked();
        let list = p.entry(execution.to_string()).or_default();
        if !list.iter().any(|x| x.id == r.id) {
            list.push(r.clone());
        }
    }

    pub fn take_pending(&self, execution: &str) -> Vec<approvals::Request> {
        self.pending.locked().remove(execution).unwrap_or_default()
    }
}

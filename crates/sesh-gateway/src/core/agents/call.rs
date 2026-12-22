//! The executor's `/call` (contracts/executor.md; ADR 0004; L-ISO-009,
//! L-ISO-011, L-ISO-012, L-ISO-013): every call a script makes arrives
//! here with its execution's capability, from the agent's executor. The
//! executor is untrusted, so everything is checked again: the capability
//! (missing, forged, expired, revoked or used up is refused and
//! audited, a window's first for each reason on its own and the rest as
//! one count), the peer's address (only the agent's own executor's; no
//! address goes into the audit log), then `Kernel::act` as that agent in
//! the run the execution belongs to. An agent's token is not accepted in
//! a capability's place.
//!
//! The script gets the result and the gate's lines for it (`gate`,
//! specs/093 FR-003); what the core said of the call's effects, the
//! agent's notices and the gate's lines about the sitting are kept for
//! the `execute` reply.

use super::Surface;
use super::mcp::NO_RECORD;
use super::observe::{self, Back, Before, Label, Tool};
use crate::core::audit::{Entry, Outcome as Logged, Who, summarize};
use crate::core::kernel::Kernel;
use axum::Json;
use axum::extract::{ConnectInfo, State};
use axum::http::{HeaderMap, StatusCode};
use serde_json::{Value, json};
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;

/// The header the capability comes in.
pub const CAPABILITY_HEADER: &str = "x-sesh-capability";

/// What `/call` answers: a status and `{ok, result}` or `{ok, error}`.
#[derive(Debug, PartialEq)]
pub struct Reply {
    pub status: u16,
    pub body: Value,
}

fn refuse(status: u16, why: &str) -> Reply {
    Reply {
        status,
        body: json!({"ok": false, "error": why}),
    }
}

/// An id-shaped name, or nothing: what the audit keeps of a feature or
/// action an unchecked call named.
fn id_or_none(s: &str) -> Option<String> {
    (!s.is_empty() && s.len() <= 40 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
        .then(|| s.to_string())
}

/// Whether `peer` is an address `host` resolves to.
async fn is_host(host: Option<String>, peer: Option<IpAddr>) -> bool {
    let (Some(host), Some(peer)) = (host, peer) else {
        return false;
    };
    let mapped = |ip: IpAddr| match ip {
        IpAddr::V4(v4) => IpAddr::V6(v4.to_ipv6_mapped()),
        v6 => v6,
    };
    match tokio::net::lookup_host((host.as_str(), 0)).await {
        Ok(addrs) => addrs
            .map(|a| a.ip())
            .any(|ip| ip == peer || mapped(ip) == peer),
        Err(_) => false,
    }
}

impl Surface {
    /// One forwarded call. `peer` is the connection's source address.
    pub async fn call(
        &self,
        peer: Option<IpAddr>,
        capability: Option<&str>,
        token: bool,
        body: &Value,
    ) -> Reply {
        let k = &self.kernel;
        let feature = body["feature"].as_str().unwrap_or("");
        let action = body["action"].as_str().unwrap_or("");
        let args = body.get("args").cloned().unwrap_or(json!({}));
        let refused_row = |who: Who, why: &str| {
            let mut e = Entry::new(who, Logged::Refused);
            e.feature = id_or_none(feature);
            e.action = id_or_none(action);
            e.args = summarize(&args);
            e.reason = Some(why.to_string());
            e
        };
        if token {
            let why = "an agent's token on the executor port";
            if self.first_refusal(why).await {
                let _ = k.audit.write(&refused_row(Who::Core, why)).await;
            }
            return refuse(403, "agent tokens aren't accepted here");
        }
        let grant = match self.caps.use_for_call(capability) {
            Ok(g) => g,
            Err(bad) => {
                if !self.first_refusal(bad.reason()).await {
                    return refuse(bad.status(), bad.reason());
                }
                let e = refused_row(Who::Core, bad.reason());
                return match k.audit.write(&e).await {
                    Ok(()) => refuse(bad.status(), bad.reason()),
                    Err(_) => refuse(503, "audit log unavailable; call not completed"),
                };
            }
        };
        if self.settings.peer_check && !is_host(self.executor.host(&grant.agent.0), peer).await {
            let mut e = refused_row(
                Who::Agent(grant.agent.0.clone()),
                "call from outside the agent's executor",
            );
            e.run = Some(grant.run.0);
            return match k.audit.write(&e).await {
                Ok(()) => refuse(403, "call from outside the agent's executor"),
                Err(_) => refuse(503, "audit log unavailable; call not completed"),
            };
        }
        // Scripts are a grant (ADR 0044 d4): a capability outlives no
        // change to it.
        if !k.directory.agent(&grant.agent.0).is_some_and(|a| a.scripts) {
            let mut e = refused_row(
                Who::Agent(grant.agent.0.clone()),
                "a script's call for an agent without scripts",
            );
            e.run = Some(grant.run.0);
            return match k.audit.write(&e).await {
                Ok(()) => refuse(403, "scripts are not enabled for this agent"),
                Err(_) => refuse(503, "audit log unavailable; call not completed"),
            };
        }
        // The gate (specs/093 FR-003): a script's call takes its place in
        // the sitting as any call does, and its answer carries the
        // gateway's lines in `gate`. A run that has ended is the
        // kernel's to refuse.
        let record = k.directory.agent(&grant.agent.0);
        let run = k.running_run(&grant.agent, grant.run).await;
        let gate = match (&record, &run) {
            (Some(record), Some(run)) => {
                let mut tool = Tool::of(k.registry, feature, action, &args);
                tool.from_script = true;
                match k.gate_before(run, &tool).await {
                    Ok(Before::Go(place)) => Some((record, run, tool, place)),
                    Ok(Before::Closed(why)) => {
                        let line = k.shut_line(record, run, why);
                        self.caps
                            .gate(&grant.execution, std::slice::from_ref(&line));
                        return Reply {
                            status: 429,
                            body: json!({"ok": false, "error": line, "gate": [line]}),
                        };
                    }
                    Err(_) => return refuse(503, NO_RECORD),
                }
            }
            _ => None,
        };
        let who = Kernel::agent_in(grant.agent.clone(), grant.run);
        let written = args.to_string();
        match k.act(&who, feature, action, args).await {
            Ok(o) => {
                // What the script read this turn, but none it wrote in the
                // call (specs/090 FR-003).
                k.reads
                    .note_except(grant.run.0, &o.result.to_string(), &written);
                self.caps.say(
                    &grant.execution,
                    o.told.iter().map(|w| w.text()).collect(),
                    o.notices.iter().map(|w| w.text()).collect(),
                );
                let mut body = json!({"ok": true, "result": o.result});
                if let Some((record, run, tool, place)) = gate {
                    let back = Back {
                        failed: false,
                        asked: observe::asked(&o.result),
                        line: false,
                        cut: false,
                        hold: k.holds(record, run),
                        result: o.result,
                    };
                    let (label, lines) = k.gate_after(record, run, &tool, place, back).await;
                    self.said(&grant.execution, label, &lines);
                    body["gate"] = json!(lines);
                }
                Reply { status: 200, body }
            }
            Err(r) => {
                let mut reply = refuse(r.status, &r.message);
                if let Some((record, run, tool, place)) = gate {
                    let back = Back {
                        failed: true,
                        asked: false,
                        line: tool.takes,
                        cut: false,
                        hold: false,
                        result: Value::String(r.message),
                    };
                    let (label, lines) = k.gate_after(record, run, &tool, place, back).await;
                    self.said(&grant.execution, label, &lines);
                    reply.body["gate"] = json!(lines);
                }
                reply
            }
        }
    }

    /// Whether a refused token or capability is audited on its own: a
    /// window's first for its reason. The rest are counted and written as
    /// one row a window, as the agent port's failed logins are
    /// (`auth.rs`); no address goes into either.
    async fn first_refusal(&self, why: &str) -> bool {
        let key = format!("the executor port: {why}");
        let f = self.logins.failed(&key, std::time::Instant::now());
        for (src, n) in f.counts {
            let row = super::auth::failed_row(&src, Some(n), why);
            let _ = self.kernel.audit.write(&row).await;
        }
        f.audit_this
    }

    /// Keeps the lines about the sitting (all but the label's own) for
    /// the script's `execute` reply: the model reads them there.
    fn said(&self, execution: &str, label: Label, lines: &[String]) {
        let own = usize::from(label.line().is_some());
        self.caps.gate(execution, lines.get(own..).unwrap_or(&[]));
    }
}

/// `POST /call` on the executor port.
pub async fn handler(
    State(s): State<Arc<Surface>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> (StatusCode, Json<Value>) {
    let cap = headers.get(CAPABILITY_HEADER).and_then(|v| v.to_str().ok());
    let token = headers.contains_key("authorization");
    let r = s.call(Some(peer.ip()), cap, token, &body).await;
    (
        StatusCode::from_u16(r.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
        Json(r.body),
    )
}

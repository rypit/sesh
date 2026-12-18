//! The executor's `/call` (contracts/executor.md; ADR 0004; L-ISO-009,
//! L-ISO-011, L-ISO-012, L-ISO-013): every call a script makes arrives
//! here with its execution's capability, from the agent's executor. The
//! executor is untrusted, so everything is checked again: the capability
//! (missing, forged, expired, revoked or used up is refused and
//! audited), the peer's address (only the agent's own executor's; no
//! address goes into the audit log), then `Kernel::act` as that agent in
//! the run the execution belongs to. An agent's token is not accepted in
//! a capability's place.
//!
//! The script gets the result only; what the core said of the call's
//! effects and the agent's notices are kept for the `execute` reply.

use super::{Surface, gate};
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
            let e = refused_row(Who::Core, "an agent's token on the executor port");
            let _ = k.audit.write(&e).await;
            return refuse(403, "agent tokens aren't accepted here");
        }
        let grant = match self.caps.use_for_call(capability, self.settings.max_calls) {
            Ok(g) => g,
            Err(bad) => {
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
        let who = Kernel::agent_in(grant.agent.clone(), grant.run);
        let written = args.to_string();
        // Every result passes the gate (specs/092 FR-030 to FR-038), in
        // the run the capability is bound to, while it runs.
        let Some(run) = k.running_run(&grant.agent, grant.run).await else {
            // The kernel refuses and audits a call in a run that ended.
            let (r, entry) = k.act_recorded(&who, feature, action, args).await;
            return match r {
                Ok(o) => {
                    let env = gate::Envelope::new(entry, gate::Came::Done);
                    Reply {
                        status: 200,
                        body: json!({"ok": true, "gate": env.line(), "entry": entry, "result": o.result}),
                    }
                }
                Err(r) => {
                    let env =
                        gate::Envelope::new(entry, gate::Came::Failed(gate::Failed::of(r.status)));
                    gated_refusal(r.status, &r.message, &env)
                }
            };
        };
        if let Some(why) = self
            .stopped(
                &run,
                id_or_none(feature).as_deref(),
                id_or_none(action).as_deref(),
            )
            .await
        {
            return refuse(409, &why);
        }
        let acted = k.act_recorded(&who, feature, action, args.clone()).await;
        let gated = self.gate(&run, feature, action, &args, acted, None).await;
        let line = gated.envelope.line();
        self.caps.saw(&grant.execution, &gated.envelope);
        match gated.result {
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
                Reply {
                    status: 200,
                    body: json!({
                        "ok": true,
                        "gate": line,
                        "entry": gated.envelope.entry,
                        "result": o.result,
                    }),
                }
            }
            Err(r) => gated_refusal(r.status, &r.message, &gated.envelope),
        }
    }
}

/// A refusal with the gate's envelope: its line in the gateway's words.
fn gated_refusal(status: u16, why: &str, env: &gate::Envelope) -> Reply {
    Reply {
        status,
        body: json!({"ok": false, "gate": env.line(), "entry": env.entry, "error": why}),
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

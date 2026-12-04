//! Executor-facing `/call` (contracts/executor.md): every connector call a
//! script makes arrives here with the execution's capability. The executor
//! is untrusted, so everything is checked again here.

use crate::Gateway;
use crate::approvals::{self, Ask, Gate, Outcome, fields};
use crate::audit::Entry;
use crate::capability::Refusal;
use crate::connectors::{self, CallCx, Connector};
use crate::redact::summarize;
use crate::schema;
use serde_json::{Value, json};

#[derive(Debug, PartialEq)]
pub struct Reply {
    pub status: u16,
    pub body: Value,
}

fn refuse(status: u16, reason: &str) -> Reply {
    Reply {
        status,
        body: json!({"ok": false, "error": reason}),
    }
}

/// Handles one forwarded call. `capability` comes from the
/// `X-Sesh-Capability` header; `body` is `{connector, method, args}`.
pub async fn handle(gw: &Gateway, capability: Option<&str>, body: &Value) -> Reply {
    handle_from(gw, None, capability, body).await
}

/// Whether `peer` is the address of `agent`'s executor.
async fn from_own_executor(gw: &Gateway, agent: &str, peer: Option<std::net::IpAddr>) -> bool {
    let Some(peer) = peer else {
        return false;
    };
    let url = gw.executor_url_for(agent);
    let Some(host) = reqwest::Url::parse(&url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
    else {
        return false;
    };
    let host = host
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_string();
    match tokio::net::lookup_host((host.as_str(), 0)).await {
        // An IPv4 peer can arrive as an IPv4-mapped IPv6 address.
        Ok(addrs) => addrs.map(|a| a.ip()).any(|ip| {
            ip == peer
                || std::net::IpAddr::V6(match ip {
                    std::net::IpAddr::V4(v4) => v4.to_ipv6_mapped(),
                    std::net::IpAddr::V6(v6) => v6,
                }) == peer
        }),
        Err(_) => false,
    }
}

/// One executor call. `peer` is the connection's source address.
pub async fn handle_from(
    gw: &Gateway,
    peer: Option<std::net::IpAddr>,
    capability: Option<&str>,
    body: &Value,
) -> Reply {
    let call = Call {
        connector: body["connector"].as_str().unwrap_or("").to_string(),
        method: body["method"].as_str().unwrap_or("").to_string(),
        args: body.get("args").cloned().unwrap_or(json!({})),
    };
    let mut entry = Entry {
        agent: "unknown".into(),
        execution: None,
        connector: Some(call.connector.clone()).filter(|c| !c.is_empty()),
        method: Some(call.method.clone()).filter(|m| !m.is_empty()),
        // No content, for any connector: lengths, ids and hosts (ADR 0016).
        args_summary: summarize(&call.args),
        outcome: "refused",
        reason: None,
        call_id: None,
    };

    // Whether the call acted, and if so whether it succeeded.
    let mut acted: Option<bool> = None;
    // A change this task already made (specs/023 R5): answered, not run.
    let mut repeated = false;
    let outcome = async {
        let r = resolve(gw, peer, capability, &call, &mut entry).await?;
        let args = (call.connector.as_str(), call.method.as_str(), &call.args);
        if crate::task::already_made(gw, &r.agent, r.conn, args).await {
            repeated = true;
            entry.outcome = "allowed";
            entry.reason = Some("already made in this task; not run again".into());
            return Ok(json!({
                "already_done": true,
                "note": "This task already made this change; it was not made again.",
            }));
        }
        // An identical call after an approved run collects its outcome,
        // once, without running again (specs/012 FR-015).
        let note = match gate(gw, &r, &call).await? {
            Passage::Collected(id, result) => {
                entry.outcome = "allowed";
                entry.reason = Some(format!("outcome of approval {id} delivered; not run again"));
                return Ok(result);
            }
            Passage::Run(note) => note,
        };
        attempt(gw, &call, &mut entry).await?;
        let result = execute(gw, &r, &call).await;
        acted = Some(result.is_ok());
        record(&mut entry, &r, &call, note, result)
    }
    .await
    .map_err(|stop: Stop| {
        entry.reason = Some(stop.audit);
        (stop.status, stop.message)
    });

    // specs/023 R4: during a scheduled run or a task's piece, the call is
    // a step of it, for its owner to read. Content stays out of the audit
    // entry above.
    crate::task::record_step(
        gw,
        &entry.agent,
        (&call.connector, &call.method, &call.args),
        outcome
            .as_ref()
            .map_err(|(status, message)| (*status, message.as_str())),
        repeated,
    )
    .await;

    if gw.audit.write(&entry).await.is_err() {
        let name = format!("{}.{}", call.connector, call.method);
        return match (entry.call_id.is_some(), acted) {
            // A change that acted (specs/013 FR-003): say so, so the agent
            // doesn't repeat it, and still hand back nothing unrecorded.
            (true, Some(true)) => refuse(
                500,
                &format!(
                    "{name} was done, but the audit log couldn't record it; don't do it again"
                ),
            ),
            (true, Some(false)) => refuse(
                500,
                &format!("{name} failed, and the audit log couldn't record it"),
            ),
            // Never hand back a result that wasn't recorded (specs/002 FR-010).
            _ => refuse(503, "audit log unavailable; call not completed"),
        };
    }
    match outcome {
        Ok(result) => Reply {
            status: 200,
            body: json!({"ok": true, "result": result}),
        },
        Err((status, reason)) => refuse(status, &reason),
    }
}

/// One call as the executor sent it.
struct Call {
    connector: String,
    method: String,
    args: Value,
}

/// Why a call stops before it runs, or fails: the status and message the
/// executor gets, and the reason the audit log records.
struct Stop {
    status: u16,
    message: String,
    audit: String,
}

/// A refusal: the executor and the audit log get the same reason.
fn refused(status: u16, reason: &str) -> Stop {
    Stop {
        status,
        message: reason.into(),
        audit: reason.into(),
    }
}

/// Everything a checked call runs with.
struct Resolved<'g> {
    agent: String,
    execution: String,
    scope: crate::owners::Scope,
    /// The connector that serves this call (#31).
    conn: &'static dyn Connector,
    desc: &'g sesh_core::MethodDescriptor,
    creds: std::collections::BTreeMap<String, String>,
    /// The person's choices on the approval this call runs under; never
    /// set for a call an agent makes (specs/022 R10).
    chosen: Option<Value>,
    /// The approval request an approved call runs under.
    approval: Option<String>,
}

impl Resolved<'_> {
    /// The call as its connector sees it.
    fn cx<'a>(&'a self, call: &'a Call) -> CallCx<'a> {
        CallCx {
            scope: &self.scope,
            agent: &self.agent,
            connector: &call.connector,
            method: &call.method,
            args: &call.args,
            creds: &self.creds,
            chosen: self.chosen.as_ref(),
            approval: self.approval.as_deref(),
        }
    }
}

/// The capability and the calling executor, then `check_agent_call`.
/// Records the agent and execution in `entry` once the capability names
/// them.
async fn resolve<'g>(
    gw: &'g Gateway,
    peer: Option<std::net::IpAddr>,
    capability: Option<&str>,
    call: &Call,
    entry: &mut Entry,
) -> Result<Resolved<'g>, Stop> {
    let Some(cap) = capability.filter(|c| !c.is_empty()) else {
        return Err(refused(403, "missing capability"));
    };
    let grant = gw
        .caps
        .use_for_call(cap, gw.settings.max_calls)
        .map_err(|r| match r {
            Refusal::Unknown => refused(403, "invalid capability"),
            Refusal::Expired => refused(403, "expired capability"),
            Refusal::TooManyCalls => refused(429, "too many connector calls in one execution"),
        })?;
    entry.agent = grant.agent.clone();
    entry.execution = Some(grant.execution.clone());
    // specs/022 R3: while this agent has a scheduled run in progress, its
    // calls name the schedule. Calls carry only the agent's token, so if
    // its owner is chatting with it too, the row says it could be either.
    if let (Some(run), Some(o)) = (gw.runs.of(&grant.agent), entry.args_summary.as_object_mut()) {
        // specs/023: or the long task whose piece is in progress.
        if run.long_task.is_empty() {
            o.insert("schedule".into(), json!(run.schedule));
        } else {
            o.insert("task".into(), json!(run.long_task));
        }
        if gw.turns.agent_busy(&grant.agent) {
            o.insert("schedule_or_chat".into(), json!(true));
        }
    }
    if gw.executor_peer_check && !from_own_executor(gw, &grant.agent, peer).await {
        return Err(refused(403, "call from outside the agent's executor"));
    }
    check_agent_call(gw, &grant.agent, &grant.execution, call).await
}

/// The checks every call passes, from an agent's script or run on the
/// person's approval (specs/012 FR-010): the agent, its connector, the
/// scope from its current owner, the method, the arguments, the feeds
/// pre-check, and the connector's credentials.
async fn check_agent_call<'g>(
    gw: &'g Gateway,
    agent_name: &str,
    execution: &str,
    call: &Call,
) -> Result<Resolved<'g>, Stop> {
    let Call {
        connector,
        method,
        args,
    } = call;
    let Some(agent) = gw.agents.get(agent_name) else {
        return Err(refused(403, "agent no longer exists"));
    };
    let scope = crate::owners::scope(gw, &agent).map_err(|why| refused(403, &why))?;
    if !agent.connectors.contains(connector) {
        return Err(refused(403, "connector not granted to this agent"));
    }
    let (Some(cdesc), Some(conn)) = (
        gw.connectors.iter().find(|c| &c.name == connector),
        connectors::of(connector),
    ) else {
        return Err(refused(404, "no such method"));
    };
    let Some(desc) = cdesc.methods.get(method) else {
        return Err(refused(404, "no such method"));
    };
    schema::validate(&desc.input, args).map_err(|problem| refused(400, &problem))?;
    // Credentials the connector declares, read only here (FR-011).
    let mut creds = std::collections::BTreeMap::new();
    for name in &cdesc.credentials {
        match gw
            .secrets
            .get(&sesh_core::credential_key(connector, name))
            .await
        {
            Ok(Some(v)) => {
                creds.insert(name.clone(), v);
            }
            Ok(None) => {
                return Err(refused(
                    409,
                    &format!("{connector} is not set up yet (credential {name} is missing)"),
                ));
            }
            Err(_) => return Err(refused(503, "credential store unavailable")),
        }
    }
    Ok(Resolved {
        chosen: None,
        approval: None,
        agent: agent.name.clone(),
        execution: execution.into(),
        conn,
        scope,
        desc,
        creds,
    })
}

/// What the gate lets through.
enum Passage {
    /// The call runs now; the note is why, for its audit row (a rule).
    Run(Option<String>),
    /// An approved run's outcome, collected once: the request and result.
    Collected(String, Value),
}

/// Approval-gated methods: the gateway decides, whatever the executor
/// claims (ADRs 0007, 0018). A call that would ask goes first to the
/// owner's standing rules (specs/015): one allows or denies it, or the
/// person is asked as before. Asking makes a request storing the call,
/// which runs when they approve. An identical call later gets the
/// request's state, or collects its outcome once.
async fn gate(gw: &Gateway, r: &Resolved<'_>, call: &Call) -> Result<Passage, Stop> {
    let Call {
        connector,
        method,
        args,
    } = call;
    let limits = gw.approval_limits();
    let now = approvals::now();
    // An earlier identical request answers first, before anything that
    // checks the world again: an approved feed now exists, yet the agent
    // still collects its outcome. A browser click or upload is identified
    // by the page target it acts on, so the browser reads the page first.
    let reads_first = r.conn.identified_by_what_it_reads(method);
    let can_ask = r.desc.requires_approval || r.conn.may_ask(method);
    if can_ask && !reads_first {
        let probe = Ask {
            agent: &r.agent,
            shown: None,
            execution: &r.execution,
            topic: &r.scope.topic,
            connector,
            method,
            description: "",
            args,
            fields: Value::Null,
            target: None,
            choices: None,
            quiet_until: None,
        };
        if let Some(g) = approvals::lookup(&gw.approvals, &limits, &probe, now).await {
            return answer(gw, r, call, g);
        }
    }
    let dynamic = if r.conn.may_ask(method) {
        r.conn
            .asked(gw, &r.cx(call))
            .await
            .map_err(|why| refused(400, &why))?
    } else {
        None
    };
    if !(r.desc.requires_approval || dynamic.is_some()) {
        return Ok(Passage::Run(None));
    }
    let (description, read, target, choices, restated) = match dynamic {
        Some(a) => (a.description, a.read, a.target, a.choices, a.restated),
        None => (r.desc.description.clone(), vec![], None, vec![], vec![]),
    };
    if reads_first {
        let probe = Ask {
            agent: &r.agent,
            shown: None,
            execution: &r.execution,
            topic: &r.scope.topic,
            connector,
            method,
            description: "",
            args,
            fields: Value::Null,
            target: target.clone(),
            choices: None,
            quiet_until: None,
        };
        if let Some(g) = approvals::lookup(&gw.approvals, &limits, &probe, now).await {
            return answer(gw, r, call, g);
        }
    }
    precheck(gw, r, call).await?;
    if let Some(row) = crate::policy::row_for(r.conn.policies(), connector, method) {
        use crate::policy::Decision;
        let scope = crate::policy::scope_of(row, args, target.as_ref());
        match crate::policy::decide(&gw.rules, &r.scope.owner, &r.agent, row, &scope, now).await {
            Decision::Allow(rule) => {
                return Ok(Passage::Run(Some(format!(
                    "allowed by rule {} (v{})",
                    rule.id, rule.version
                ))));
            }
            Decision::Deny(rule) => {
                return Err(Stop {
                    status: 403,
                    message: format!(
                        "{connector}.{method} is refused by the person's rule; don't retry it"
                    ),
                    audit: format!("denied by rule {} (v{})", rule.id, rule.version),
                });
            }
            Decision::Ask(_) => {}
        }
    }
    let shown = approvals::display_name(&gw.agents, &r.agent);
    let ask = Ask {
        agent: &r.agent,
        shown: shown.as_deref(),
        execution: &r.execution,
        topic: &r.scope.topic,
        connector,
        method,
        description: &description,
        args,
        fields: fields::to_json(&fields::shown_fields(r.desc, &read, &restated, args)),
        target,
        // What only the person chooses (specs/022 R10).
        choices: (!choices.is_empty()).then(|| fields::choices_to_json(&choices)),
        // A scheduled run's request waits out its owner's quiet hours.
        quiet_until: crate::notify::approval_held_until(gw, &r.scope.owner, &r.agent, now).await,
    };
    let g = approvals::ask_person(&gw.approvals, &gw.notifier, &limits, &ask, now).await;
    answer(gw, r, call, g)
}

/// A request that can't be granted never reaches a person (specs/006
/// research.md R8); checked again when the approved call runs.
async fn precheck(gw: &Gateway, r: &Resolved<'_>, call: &Call) -> Result<(), Stop> {
    r.conn
        .precheck(gw, &r.cx(call))
        .await
        .map_err(|why| refused(400, &why))
}

/// What the gate's answer means for this call.
fn answer(gw: &Gateway, r: &Resolved<'_>, call: &Call, g: Gate) -> Result<Passage, Stop> {
    let name = format!("{}.{}", call.connector, call.method);
    match g {
        Gate::Pending(req) => {
            gw.note_pending(&r.execution, &req);
            // A chat reply for this agent shows it as a card (specs/015).
            gw.turns.note_request(&r.agent, &req.id);
            let _ = gw.asked.send((r.agent.clone(), req.id.clone()));
            Err(Stop {
                status: 202,
                message: format!(
                    "{name} needs the person's approval; they have been asked (request {})",
                    req.id
                ),
                audit: format!("approval pending {}", req.id),
            })
        }
        Gate::Waiting(req) => {
            gw.note_pending(&r.execution, &req);
            // Asked again during a chat: the card shows there too.
            gw.turns.note_request(&r.agent, &req.id);
            let _ = gw.asked.send((r.agent.clone(), req.id.clone()));
            Err(Stop {
                status: 202,
                message: format!(
                    "{name} is still waiting for the person's approval (request {})",
                    req.id
                ),
                audit: format!("approval pending {} (still waiting)", req.id),
            })
        }
        Gate::Running(req) => Err(Stop {
            status: 202,
            message: format!(
                "{name} was approved and is running now (request {})",
                req.id
            ),
            audit: format!("approval {} running", req.id),
        }),
        Gate::Outcome(req) if req.outcome.as_deref() == Some("done") => Ok(Passage::Collected(
            req.id,
            req.result.unwrap_or(Value::Null),
        )),
        Gate::Outcome(req) => Err(Stop {
            status: 409,
            message: format!(
                "{name} was approved, but {} (request {}). It wasn't done; making the call again asks the person again.",
                req.outcome_text
                    .as_deref()
                    .unwrap_or("its outcome is unknown")
                    .to_lowercase()
                    .trim_end_matches('.'),
                req.id
            ),
            audit: format!("outcome of approval {} delivered; not run again", req.id),
        }),
        Gate::Refused(why) => Err(refused(403, &why)),
    }
}

/// Runs a request the person just approved (specs/012 research.md R6):
/// the same checks as an agent's call, the browser's page re-check, the
/// connector, and the audit entry, under the execution that asked. Never
/// runs a request twice: the caller has won `start_run`.
pub async fn run_approved(
    gw: &Gateway,
    req: &approvals::Request,
    chosen: Option<&Value>,
) -> Outcome {
    let refused_outcome = |why: &str| Outcome {
        kind: "refused",
        text: format!("Refused: {why}; nothing was done."),
        result: None,
    };
    let Some(args) = req.args.clone() else {
        return refused_outcome(
            "this request was made before sesh stored approved calls; ask again",
        );
    };
    let call = Call {
        connector: req.connector.clone(),
        method: req.method.clone(),
        args,
    };
    let execution = req.execution.clone().unwrap_or_default();
    let mut entry = Entry {
        agent: req.agent.clone(),
        execution: Some(execution.clone()).filter(|e| !e.is_empty()),
        connector: Some(call.connector.clone()),
        method: Some(call.method.clone()),
        args_summary: summarize(&call.args),
        outcome: "refused",
        reason: None,
        call_id: None,
    };
    let mut word = "done".to_string();
    let mut attempt_failed = false;
    let res = async {
        let mut r = check_agent_call(gw, &req.agent, &execution, &call).await?;
        r.chosen = chosen.cloned();
        r.approval = Some(req.id.clone());
        word = r.desc.done_word.clone().unwrap_or(word.clone());
        precheck(gw, &r, &call).await?;
        if let Some(t) = &req.target {
            r.conn
                .still_as_shown(gw, &r.cx(&call), t)
                .await
                .map_err(|why| refused(409, &why))?;
        }
        if let Err(stop) = attempt(gw, &call, &mut entry).await {
            attempt_failed = true;
            return Err(stop);
        }
        let result = execute(gw, &r, &call).await;
        record(
            &mut entry,
            &r,
            &call,
            Some(format!("approved {}", req.id)),
            result,
        )
    }
    .await;
    if attempt_failed {
        // Nothing ran, and the audit log can't take the refusal either.
        return refused_outcome("the audit log is unavailable");
    }
    let outcome = match &res {
        Ok(v) => Outcome {
            kind: "done",
            text: format!("Done: {word}."),
            result: Some(if v.to_string().len() > gw.settings.max_result_bytes {
                json!({"note": "the result was too large to keep"})
            } else {
                v.clone()
            }),
        },
        Err(stop) if entry.outcome == "failed" => Outcome {
            kind: "failed",
            text: format!("Failed: {}; it wasn't retried.", stop.audit),
            result: None,
        },
        Err(stop) => refused_outcome(&stop.message),
    };
    if let Err(stop) = &res {
        entry.reason = Some(match entry.outcome {
            "failed" => format!("approved {}, failed: {}", req.id, stop.audit),
            _ => format!("approved {}, not run: {}", req.id, stop.audit),
        });
    }
    if gw.audit.write(&entry).await.is_err() {
        // FR-011: a run that can't be recorded is never reported as done.
        return Outcome {
            kind: "unknown",
            text: "Unknown: the gateway couldn't record the call; check before trying again."
                .into(),
            result: None,
        };
    }
    outcome
}

/// Before a call that changes something acts (specs/013 FR-002, ADR 0020):
/// its attempt row, under a call id its outcome row will carry. If the row
/// can't be written, nothing acts. Reads write no attempt.
async fn attempt(gw: &Gateway, call: &Call, entry: &mut Entry) -> Result<(), Stop> {
    if connectors::effect(&call.connector, &call.method) != Some(sesh_core::Effect::Change) {
        return Ok(());
    }
    let id = approvals::new_id();
    let row = Entry {
        outcome: "attempted",
        reason: Some("attempt".into()),
        call_id: Some(id.clone()),
        ..entry.clone()
    };
    if gw.audit.write(&row).await.is_err() {
        return Err(Stop {
            status: 503,
            message: "the audit log is unavailable; nothing was done".into(),
            audit: "not run: the attempt couldn't be recorded".into(),
        });
    }
    entry.call_id = Some(id);
    Ok(())
}

/// Runs the call in its connector.
async fn execute(gw: &Gateway, r: &Resolved<'_>, call: &Call) -> Result<Value, String> {
    r.conn.call(gw, &r.cx(call)).await
}

/// The audit entry's outcome and notes for a call that ran: its approval,
/// the credentials it used and the owner whose data it reached.
fn record(
    entry: &mut Entry,
    r: &Resolved<'_>,
    call: &Call,
    why: Option<String>,
    result: Result<Value, String>,
) -> Result<Value, Stop> {
    let connector = &call.connector;
    match result {
        Ok(v) => {
            entry.outcome = "allowed";
            let mut notes = vec![];
            // An approval, or the rule that allowed it.
            if let Some(why) = why {
                notes.push(why);
            }
            for name in r.creds.keys() {
                notes.push(format!("credential {connector}/{name}"));
            }
            if r.conn.reaches_owner_data() {
                notes.push(format!("owner {}", r.scope.owner));
            }
            notes.extend(r.conn.audit_note(&call.method, &v));
            entry.reason = (!notes.is_empty()).then(|| notes.join("; "));
            Ok(v)
        }
        // A reply over its limit is refused, never cut (specs/020 FR-003).
        Err(e) if crate::limits::is_too_large(&e) => {
            entry.outcome = "refused";
            Err(Stop {
                status: 502,
                audit: crate::limits::AUDIT_REASON.into(),
                message: e,
            })
        }
        Err(e) => {
            entry.outcome = "failed";
            Err(Stop {
                status: 502,
                audit: crate::redact::reason(&e),
                message: e,
            })
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::audit::Audit;
    use crate::capability::Capabilities;
    use crate::connectors::{self, Upstream};
    use crate::{Agents, Gateway};
    use sesh_core::{Agent, AgentsFile, GatewaySettings, Home, token_hash};
    use std::time::Duration;

    pub fn gateway(audit: Audit, settings: GatewaySettings) -> Gateway {
        // Every agent is a user's (specs/016): alice and bob are ana's.
        let agent = |n: &str, c: &[&str]| Agent {
            owner: "ana".into(),
            name: n.into(),
            token_sha256: token_hash(&format!("tok-{n}")),
            connectors: c.iter().map(|s| s.to_string()).collect(),
            runtime: None,
            display_name: None,
            persona: None,
        };
        Gateway {
            agents: Agents::fixed(AgentsFile {
                agents: vec![
                    agent("alice", &["search", "geo", "testgate", "testcred"]),
                    agent("bob", &["search"]),
                ],
            }),
            connectors: connectors::all(true),
            caps: Capabilities::default(),
            audit,
            upstream: Upstream::new(settings.clone()).unwrap(),
            settings,
            users: crate::Users::fixed(sesh_core::UsersFile {
                users: vec![sesh_core::User {
                    name: "ana".into(),
                    topic: "ana-topic".into(),
                    email: None,
                    webui_id: None,
                    home: None,
                    language: None,
                    units: None,
                    dates: None,
                }],
            }),
            executor_url: "http://executor-{agent}:8000".into(),
            executor_peer_check: false,
            approvals: crate::approvals::Store::memory(),
            notifier: crate::notify::Notifier::memory(),
            secrets: crate::secrets::SecretStore::memory(),
            admin_token: Some("admin-token".into()),
            webui_jwt_secret: String::new(),
            google: Default::default(),
            refs: Default::default(),
            browser: Default::default(),
            memory: crate::connectors::memory::Store::memory(),
            index: crate::index::Index::memory(),
            files: crate::files::Files::memory(),
            rules: crate::policy::Rules::memory(),
            asked: tokio::sync::broadcast::channel(64).0,
            remembered: tokio::sync::broadcast::channel(64).0,
            cards: Default::default(),
            paperless: crate::connectors::docs::Paperless::new("", ""),
            miniflux: crate::connectors::feeds::Miniflux::new("", ""),
            pending: Default::default(),
            decided: Default::default(),
            channel: crate::model::Channel::none(),
            turns: Default::default(),
            keys: Default::default(),
            schedules: crate::schedule::store::Store::memory(),
            tasks: crate::task::store::Store::memory(),
            logins: Default::default(),
            webui: crate::webui_chats::WebuiChats::new(""),
            runs: Default::default(),
            pages: Default::default(),
            theme_file: Default::default(),
            card_grants: Default::default(),
        }
    }

    fn settings_with(base: &str) -> GatewaySettings {
        let mut s = GatewaySettings {
            home: Some(Home {
                latitude: 59.9,
                longitude: 10.7,
            }),
            ..Default::default()
        };
        s.upstreams.open_meteo = base.into();
        s.upstreams.searxng = base.into();
        s.upstreams.test = base.into();
        s
    }

    async fn fake_upstream() -> String {
        use axum::{Json, Router, routing::get};
        let app = Router::new()
            .route(
                "/search",
                get(|| async {
                    Json(json!({"results": [{"title": "T", "url": "u", "content": "c"}]}))
                }),
            )
            .route(
                "/testcred",
                get(|h: axum::http::HeaderMap| async move {
                    let ok = h.get("authorization").and_then(|v| v.to_str().ok())
                        == Some("Bearer right-value");
                    if ok {
                        axum::http::StatusCode::OK
                    } else {
                        axum::http::StatusCode::UNAUTHORIZED
                    }
                }),
            )
            .route(
                "/v1/forecast",
                get(|| async {
                    Json(
                        json!({"daily": {"time": ["2026-11-27"], "temperature_2m_max": [5.0],
                    "temperature_2m_min": [1.0], "precipitation_sum": [0.0], "weather_code": [0]}}),
                    )
                }),
            );
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
        format!("http://{addr}")
    }

    fn call(c: &str, m: &str, args: Value) -> Value {
        json!({"connector": c, "method": m, "args": args})
    }

    #[tokio::test]
    async fn a_call_is_accepted_only_from_the_agents_own_executor() {
        let mut gw = gateway(Audit::memory(), settings_with(&fake_upstream().await));
        gw.executor_peer_check = true;
        // `localhost` stands in for `executor-<agent>`: it resolves to loopback.
        gw.executor_url = "http://localhost:8000".into();
        let body = call("geo", "forecast", json!({}));
        let ours: std::net::IpAddr = "127.0.0.1".parse().unwrap();
        let other: std::net::IpAddr = "172.30.0.7".parse().unwrap();
        let cap = gw.caps.issue("alice", "exec_p", Duration::from_secs(30));
        let r = handle_from(&gw, Some(other), Some(&cap), &body).await;
        assert_eq!(r.status, 403, "{:?}", r.body);
        assert_eq!(r.body["error"], "call from outside the agent's executor");
        let r = handle_from(&gw, None, Some(&cap), &body).await;
        assert_eq!(r.status, 403, "no peer address: refused");
        let r = handle_from(&gw, Some(ours), Some(&cap), &body).await;
        assert_eq!(r.status, 200, "{:?}", r.body);
        let e = gw.audit.entries();
        assert!(
            e.iter()
                .any(|x| x.reason.as_deref() == Some("call from outside the agent's executor")),
            "refusals are audited"
        );
        assert!(
            !format!("{e:?}").contains("172.30.0.7"),
            "no address in the audit log"
        );
    }

    #[tokio::test]
    async fn allowed_call_reaches_upstream_and_is_audited_once() {
        let gw = gateway(Audit::memory(), settings_with(&fake_upstream().await));
        let cap = gw.caps.issue("alice", "exec_1", Duration::from_secs(30));
        let r = handle(&gw, Some(&cap), &call("geo", "forecast", json!({}))).await;
        assert_eq!(r.status, 200, "{:?}", r.body);
        assert_eq!(r.body["result"]["days"][0]["summary"], "clear");
        let r = handle(
            &gw,
            Some(&cap),
            &call("search", "web", json!({"query": "x"})),
        )
        .await;
        assert_eq!(r.body["result"][0]["title"], "T");
        let e = gw.audit.entries();
        assert_eq!(e.len(), 2);
        assert_eq!((e[0].agent.as_str(), e[0].outcome), ("alice", "allowed"));
        assert_eq!(e[0].execution.as_deref(), Some("exec_1"));
    }

    #[tokio::test]
    async fn a_reply_over_its_limit_is_refused_and_audited() {
        // specs/020 US1: the fake search answers 1 KiB+; the limit is 1 KiB.
        use axum::{Router, routing::get};
        let app = Router::new().route("/search", get(|| async { vec![b' '; 4096] }));
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
        let mut s = settings_with(&base);
        s.reply_limits.default_bytes = 1024;
        let gw = gateway(Audit::memory(), s);
        let cap = gw.caps.issue("alice", "exec_1", Duration::from_secs(30));
        let r = handle(
            &gw,
            Some(&cap),
            &call("search", "web", json!({"query": "x"})),
        )
        .await;
        assert_eq!(r.status, 502, "{:?}", r.body);
        assert_eq!(
            r.body["error"],
            "the reply from the search service was larger than 1 KB"
        );
        let e = gw.audit.entries();
        let last = e.last().unwrap();
        assert_eq!(
            (last.outcome, last.reason.as_deref()),
            ("refused", Some("reply too large"))
        );
    }

    #[tokio::test]
    async fn every_refusal_is_refused_and_audited() {
        let gw = gateway(Audit::memory(), settings_with("http://127.0.0.1:9"));
        let alice = gw.caps.issue("alice", "exec_a", Duration::from_secs(30));
        let bob = gw.caps.issue("bob", "exec_b", Duration::from_secs(30));
        let expired = gw.caps.issue("alice", "exec_x", Duration::from_millis(1));
        tokio::time::sleep(Duration::from_millis(5)).await;
        let cases = [
            (
                None,
                call("search", "web", json!({"query": "x"})),
                403,
                "missing capability",
            ),
            (
                Some("forged"),
                call("search", "web", json!({"query": "x"})),
                403,
                "invalid capability",
            ),
            (
                Some(expired.as_str()),
                call("search", "web", json!({"query": "x"})),
                403,
                "expired",
            ),
            (
                Some(bob.as_str()),
                call("geo", "forecast", json!({})),
                403,
                "not granted",
            ),
            (
                Some(alice.as_str()),
                call("geo", "launch", json!({})),
                404,
                "no such method",
            ),
            (
                Some(alice.as_str()),
                call("testgate", "act", json!({"approved": true})),
                400,
                "not allowed",
            ),
            (
                Some(alice.as_str()),
                call("search", "web", json!({"query": "x", "user": "bob"})),
                400,
                "not allowed",
            ),
            (
                Some(alice.as_str()),
                call("search", "web", json!({})),
                400,
                "required",
            ),
        ];
        for (cap, body, status, why) in &cases {
            let r = handle(&gw, *cap, body).await;
            assert_eq!(r.status, *status, "{body}: {:?}", r.body);
            assert!(
                r.body["error"].as_str().unwrap().contains(why),
                "{:?}",
                r.body
            );
        }
        let e = gw.audit.entries();
        assert_eq!(e.len(), cases.len());
        assert!(
            e.iter()
                .all(|x| x.outcome == "refused" && x.reason.is_some())
        );
        // The capability string never reaches the audit log.
        assert!(!format!("{e:?}").contains(&alice));
    }

    #[tokio::test]
    async fn call_limit_and_broken_audit_refuse() {
        let mut s = settings_with(&fake_upstream().await);
        s.max_calls = 1;
        let gw = gateway(Audit::memory(), s.clone());
        let cap = gw.caps.issue("alice", "e", Duration::from_secs(30));
        assert_eq!(
            handle(&gw, Some(&cap), &call("geo", "forecast", json!({})))
                .await
                .status,
            200
        );
        assert_eq!(
            handle(&gw, Some(&cap), &call("geo", "forecast", json!({})))
                .await
                .status,
            429
        );

        let broken = Gateway {
            audit: Audit::Memory {
                entries: Default::default(),
                broken: true,
                fails_after: None,
            },
            ..gateway(Audit::memory(), s)
        };
        let cap = broken.caps.issue("alice", "e", Duration::from_secs(30));
        let r = handle(&broken, Some(&cap), &call("geo", "forecast", json!({}))).await;
        assert_eq!(r.status, 503);
        assert!(r.body.get("result").is_none());
    }

    /// Approves request `id` the way the approval page does: decide, win
    /// the run, run it, store the outcome.
    pub async fn approve_as_the_page_does(gw: &Gateway, id: &str, secret: &str) -> Outcome {
        let now = crate::approvals::now();
        let crate::approvals::Decided::Approved(r) =
            crate::approvals::decide(&gw.approvals, id, secret, true, now)
                .await
                .unwrap()
        else {
            panic!("not approvable")
        };
        assert!(gw.approvals.start_run(id, now).await.unwrap());
        let o = run_approved(gw, &r, None).await;
        gw.approvals.finish_run(id, &o, now + 86_400).await.unwrap();
        o
    }

    pub fn last_secret(gw: &Gateway) -> String {
        gw.notifier
            .sent()
            .last()
            .unwrap()
            .link
            .rsplit('#')
            .next()
            .unwrap()
            .to_string()
    }

    #[tokio::test]
    async fn approving_runs_the_call_and_the_agent_collects_the_outcome_once() {
        let gw = gateway(Audit::memory(), settings_with(&fake_upstream().await));
        let cap = gw.caps.issue("alice", "exec_g", Duration::from_secs(30));
        let act = call("testgate", "act", json!({"note": "hi"}));
        let r = handle(&gw, Some(&cap), &act).await;
        assert_eq!(r.status, 202, "{:?}", r.body);
        assert_eq!(gw.notifier.sent().len(), 1);
        let pending = gw.take_pending("exec_g");
        assert_eq!(pending.len(), 1);
        let id = pending[0].id.clone();
        // An identical call while it waits: still waiting, nobody asked again.
        let r = handle(&gw, Some(&cap), &act).await;
        assert_eq!(r.status, 202);
        assert!(
            r.body["error"].as_str().unwrap().contains("still waiting"),
            "{:?}",
            r.body
        );
        assert_eq!(gw.notifier.sent().len(), 1);
        let secret = last_secret(&gw);
        // The person approves: the gateway runs it (FR-009), audited under
        // the execution that asked (FR-011).
        let o = approve_as_the_page_does(&gw, &id, &secret).await;
        assert_eq!((o.kind, o.text.as_str()), ("done", "Done: done."));
        let runs = |gw: &Gateway| {
            gw.audit
                .entries()
                .iter()
                .filter(|e| {
                    e.outcome == "allowed"
                        && e.reason
                            .as_deref()
                            .is_some_and(|r| r.starts_with(&format!("approved {id}")))
                })
                .count()
        };
        assert_eq!(runs(&gw), 1);
        let e = gw.audit.entries();
        let run = e
            .iter()
            .find(|e| e.reason.as_deref() == Some(&format!("approved {id}")))
            .unwrap();
        assert_eq!(run.execution.as_deref(), Some("exec_g"));
        // The agent's next identical call collects the outcome, once.
        let r = handle(&gw, Some(&cap), &act).await;
        assert_eq!(r.body, json!({"ok": true, "result": {"done": true}}));
        assert!(gw.audit.entries().iter().any(|e| e.reason.as_deref()
            == Some(&format!(
                "outcome of approval {id} delivered; not run again"
            ))));
        // After that it is a new request: the person is asked again.
        let r = handle(&gw, Some(&cap), &act).await;
        assert_eq!(r.status, 202);
        assert!(
            r.body["error"]
                .as_str()
                .unwrap()
                .contains("needs the person's approval")
        );
        assert_eq!(gw.notifier.sent().len(), 2);
        assert_eq!(runs(&gw), 1, "it ran once");
        assert!(!format!("{:?}", gw.audit.entries()).contains(&secret));
    }

    fn note_rule(owner: &str, note: &str, effect: crate::policy::Effect) -> crate::policy::Rule {
        crate::policy::Rule {
            id: crate::policy::new_rule_id(),
            owner: owner.into(),
            agent: None,
            action: "testgate.act".into(),
            scope: [("note".to_string(), vec![note.to_string()])].into(),
            effect,
            expires_at: None,
            created_at: 1,
            created_via: "cli".into(),
            created_by: "operator".into(),
            revoked_at: None,
            last_matched_at: None,
            version: 0,
        }
    }

    #[tokio::test]
    async fn a_standing_rule_decides_a_call_that_would_ask() {
        // specs/015 FR-006, FR-007, FR-018.
        use crate::policy::Effect;
        let gw = gateway(Audit::memory(), settings_with(&fake_upstream().await));
        let cap = gw.caps.issue("alice", "exec_r", Duration::from_secs(30));
        let allowed = gw
            .rules
            .insert(&note_rule("ana", "water the plants", Effect::Allow))
            .await
            .unwrap();
        let r = handle(
            &gw,
            Some(&cap),
            &call("testgate", "act", json!({"note": "water the plants"})),
        )
        .await;
        assert_eq!(r.status, 200, "allowed by the rule: {:?}", r.body);
        assert!(gw.notifier.sent().is_empty(), "nobody was asked");
        let reason = format!("allowed by rule {} (v{})", allowed.id, allowed.version);
        assert!(
            gw.audit.entries().iter().any(|e| e.outcome == "allowed"
                && e.reason.as_deref().is_some_and(|r| r.starts_with(&reason))),
            "{:?}",
            gw.audit.entries()
        );
        let r = handle(
            &gw,
            Some(&cap),
            &call("testgate", "act", json!({"note": "something else"})),
        )
        .await;
        assert_eq!(r.status, 202, "another note asks: {:?}", r.body);
        let denied = gw
            .rules
            .insert(&note_rule("ana", "order a car", Effect::Deny))
            .await
            .unwrap();
        let r = handle(
            &gw,
            Some(&cap),
            &call("testgate", "act", json!({"note": "order a car"})),
        )
        .await;
        assert_eq!(r.status, 403);
        assert!(
            r.body["error"]
                .as_str()
                .unwrap()
                .contains("refused by the person's rule")
        );
        assert!(gw.audit.entries().iter().any(|e| e.reason.as_deref()
            == Some(&format!(
                "denied by rule {} (v{})",
                denied.id, denied.version
            ))));
        assert_eq!(gw.notifier.sent().len(), 1, "a denied call asks nobody");
        // Another owner's rule never applies.
        gw.rules
            .insert(&note_rule("ben", "feed the cat", Effect::Allow))
            .await
            .unwrap();
        let r = handle(
            &gw,
            Some(&cap),
            &call("testgate", "act", json!({"note": "feed the cat"})),
        )
        .await;
        assert_eq!(r.status, 202, "ben's rule isn't ana's: {:?}", r.body);
    }

    #[tokio::test]
    async fn when_rules_cant_be_read_the_call_asks() {
        let mut gw = gateway(Audit::memory(), settings_with(&fake_upstream().await));
        gw.rules = crate::policy::Rules::broken();
        let cap = gw.caps.issue("alice", "exec_b", Duration::from_secs(30));
        let r = handle(
            &gw,
            Some(&cap),
            &call("testgate", "act", json!({"note": "x"})),
        )
        .await;
        assert_eq!(r.status, 202, "FR-009: {:?}", r.body);
    }

    #[tokio::test]
    async fn a_failed_outcome_is_reported_once_then_asks_again() {
        let gw = gateway(Audit::memory(), settings_with(&fake_upstream().await));
        let cap = gw.caps.issue("bob", "exec_f", Duration::from_secs(30));
        // bob lacks testgate, so the ask itself is refused, never gated:
        let act = call("testgate", "act", json!({"note": "x"}));
        assert_eq!(handle(&gw, Some(&cap), &act).await.status, 403);
        // alice's request, approved after she lost the connector:
        let cap = gw.caps.issue("alice", "exec_f", Duration::from_secs(30));
        let r = handle(&gw, Some(&cap), &act).await;
        assert_eq!(r.status, 202);
        let id = gw.take_pending("exec_f")[0].id.clone();
        let now = crate::approvals::now();
        let crate::approvals::Decided::Approved(mut req) =
            crate::approvals::decide(&gw.approvals, &id, &last_secret(&gw), true, now)
                .await
                .unwrap()
        else {
            panic!()
        };
        gw.approvals.start_run(&id, now).await.unwrap();
        req.agent = "bob".into(); // as if the grant had gone
        let o = run_approved(&gw, &req, None).await;
        gw.approvals
            .finish_run(&id, &o, now + 86_400)
            .await
            .unwrap();
        assert_eq!(o.kind, "refused");
        let r = handle(&gw, Some(&cap), &act).await;
        assert_eq!(r.status, 409, "{:?}", r.body);
        let msg = r.body["error"].as_str().unwrap();
        assert!(
            msg.contains("was approved, but refused") && msg.contains("asks the person again"),
            "{msg}"
        );
        assert_eq!(
            handle(&gw, Some(&cap), &act).await.status,
            202,
            "then a new request"
        );
    }

    /// alice with memory too: `memory.remember` is an ungated change.
    fn with_memory(mut gw: Gateway) -> Gateway {
        gw.agents = Agents::fixed(AgentsFile {
            agents: vec![Agent {
                owner: "ana".into(),
                name: "alice".into(),
                token_sha256: token_hash("tok-alice"),
                connectors: vec!["memory".into(), "testcred".into(), "testgate".into()],
                runtime: None,
                display_name: None,
                persona: None,
            }],
        });
        gw
    }

    #[tokio::test]
    async fn a_change_is_recorded_before_it_acts_and_after() {
        // specs/013 FR-002/FR-003, ADR 0020.
        let gw = with_memory(gateway(
            Audit::memory(),
            settings_with(&fake_upstream().await),
        ));
        let cap = gw.caps.issue("alice", "exec_m", Duration::from_secs(30));
        let r = handle(
            &gw,
            Some(&cap),
            &call(
                "memory",
                "remember",
                json!({"fact": "The boat is at pier 7"}),
            ),
        )
        .await;
        assert_eq!(r.status, 200, "{:?}", r.body);
        let e = gw.audit.entries();
        assert_eq!(e.len(), 2, "{e:?}");
        assert_eq!(
            (e[0].outcome, e[0].reason.as_deref()),
            ("attempted", Some("attempt"))
        );
        assert_eq!(e[1].outcome, "allowed");
        assert!(
            e[0].call_id.is_some() && e[0].call_id == e[1].call_id,
            "linked"
        );
        assert!(!format!("{e:?}").contains("pier 7"), "ADR 0016: no content");
        // A read: one row, no call id.
        let r = handle(&gw, Some(&cap), &call("testcred", "check", json!({}))).await;
        assert_ne!(r.status, 503);
        let e = gw.audit.entries();
        assert_eq!(e.len(), 3);
        assert!(e[2].call_id.is_none() && e[2].outcome != "attempted");
    }

    #[tokio::test]
    async fn calls_during_a_run_or_a_piece_are_recorded_as_steps() {
        // specs/023 FR-008, research R4; data-model.md `task_steps`.
        use crate::task::store::Of;
        let gw = gateway(Audit::memory(), settings_with(&fake_upstream().await));
        let cap = gw.caps.issue("alice", "exec_s", Duration::from_secs(30));
        // Outside a run or a piece, nothing is recorded.
        handle(&gw, Some(&cap), &call("geo", "forecast", json!({}))).await;
        // A scheduled run: its calls are steps of the run.
        gw.runs.begin("alice", "sched-1", "run-1");
        handle(&gw, Some(&cap), &call("geo", "forecast", json!({}))).await;
        gw.runs.end("alice");
        let steps = gw.tasks.steps(Of::Run("run-1")).await.unwrap();
        assert_eq!(steps.len(), 1, "{steps:?}");
        let s = &steps[0];
        assert_eq!(
            (
                s.connector.as_str(),
                s.method.as_str(),
                s.effect.as_str(),
                s.outcome.as_str()
            ),
            ("geo", "forecast", "read", "ok")
        );
        assert!(s.summary.contains("clear"), "what came back: {}", s.summary);
        assert!(s.digest.is_empty() && !s.confirmed, "a read");
        let audit = format!("{:?}", gw.audit.entries());
        assert!(!audit.contains("clear"), "FR-032: {audit}");

        // A task's piece: steps of the task, with the piece's number.
        let gw = with_memory(gateway(
            Audit::memory(),
            settings_with(&fake_upstream().await),
        ));
        let cap = gw.caps.issue("alice", "exec_t", Duration::from_secs(30));
        gw.runs.begin_piece("alice", "task-1", 2);
        let remember = call(
            "memory",
            "remember",
            json!({"fact": "The boat is at pier 7"}),
        );
        let r = handle(&gw, Some(&cap), &remember).await;
        assert_eq!(r.status, 200, "{:?}", r.body);
        // Not granted to this agent, and one that asks the person.
        handle(&gw, Some(&cap), &call("geo", "forecast", json!({}))).await;
        handle(
            &gw,
            Some(&cap),
            &call("testgate", "act", json!({"note": "n"})),
        )
        .await;
        gw.runs.end("alice");
        let steps = gw.tasks.steps(Of::Task("task-1")).await.unwrap();
        assert_eq!(steps.len(), 3, "{steps:?}");
        let s = &steps[0];
        assert_eq!(
            (s.piece, s.effect.as_str(), s.outcome.as_str()),
            (2, "change", "ok")
        );
        assert!(s.confirmed, "memory.remember's reply confirms it");
        assert_eq!(
            s.digest,
            crate::task::digest("memory", "remember", &remember["args"])
        );
        assert_eq!(s.digest.len(), 64);
        assert_eq!(steps[1].outcome, "refused");
        // Asked of the person: the step keeps the request's id only.
        assert_eq!(
            (steps[2].outcome.as_str(), steps[2].confirmed),
            ("pending", false)
        );
        assert!(
            steps[2].summary.starts_with("request ") && steps[2].summary.len() == 40,
            "{}",
            steps[2].summary
        );
        assert!(gw.tasks.steps(Of::Run("run-1")).await.unwrap().is_empty());
        let audit = format!("{:?}", gw.audit.entries());
        assert!(!audit.contains("pier 7"), "FR-032: {audit}");
    }

    #[tokio::test]
    async fn a_change_a_task_already_made_is_not_made_again() {
        // specs/023 FR-010, SC-003, research R5.
        use crate::task::store::Of;
        let gw = with_memory(gateway(
            Audit::memory(),
            settings_with(&fake_upstream().await),
        ));
        let cap = gw.caps.issue("alice", "exec_r", Duration::from_secs(30));
        let remember = call(
            "memory",
            "remember",
            json!({"fact": "The boat is at pier 7"}),
        );
        gw.runs.begin_piece("alice", "task-1", 1);
        let first = handle(&gw, Some(&cap), &remember).await;
        assert_eq!(first.status, 200, "{:?}", first.body);
        gw.runs.end("alice");
        // A later piece repeats it: the recorded outcome, and nothing runs.
        gw.runs.begin_piece("alice", "task-1", 2);
        let rows = gw.audit.entries().len();
        let again = handle(&gw, Some(&cap), &remember).await;
        assert_eq!(again.status, 200, "{:?}", again.body);
        assert_eq!(
            again.body["result"]["already_done"], true,
            "{:?}",
            again.body
        );
        let e = gw.audit.entries();
        assert_eq!(e.len(), rows + 1, "one row, and no attempt");
        assert_eq!(e.last().unwrap().outcome, "allowed");
        assert!(
            e.last()
                .unwrap()
                .reason
                .as_deref()
                .unwrap()
                .contains("not run again"),
            "{:?}",
            e.last()
        );
        // The same change with other arguments is another change.
        let other = call(
            "memory",
            "remember",
            json!({"fact": "The boat is at pier 9"}),
        );
        let r = handle(&gw, Some(&cap), &other).await;
        assert!(
            r.body["result"].get("already_done").is_none(),
            "{:?}",
            r.body
        );
        gw.runs.end("alice");
        let steps = gw.tasks.steps(Of::Task("task-1")).await.unwrap();
        let outcomes: Vec<&str> = steps.iter().map(|s| s.outcome.as_str()).collect();
        assert_eq!(outcomes, ["ok", "repeated", "ok"]);
        // Outside the task, and in another task, it runs as usual.
        let r = handle(&gw, Some(&cap), &remember).await;
        assert!(r.body["result"].get("already_done").is_none());
        gw.runs.begin_piece("alice", "task-2", 1);
        let r = handle(&gw, Some(&cap), &remember).await;
        assert!(r.body["result"].get("already_done").is_none());
        // A read is never held back.
        gw.runs.end("alice");
    }

    #[tokio::test]
    async fn no_attempt_row_means_nothing_acts() {
        let gw = with_memory(gateway(
            Audit::failing_after(0),
            settings_with(&fake_upstream().await),
        ));
        let cap = gw.caps.issue("alice", "exec_m", Duration::from_secs(30));
        let r = handle(
            &gw,
            Some(&cap),
            &call("memory", "remember", json!({"fact": "never saved"})),
        )
        .await;
        assert_eq!(r.status, 503, "{:?}", r.body);
        assert!(
            r.body["error"].as_str().unwrap().contains("not completed")
                || r.body["error"]
                    .as_str()
                    .unwrap()
                    .contains("nothing was done")
        );
        let saved = gw.memory.list("ana", 10).await.unwrap_or_default();
        assert!(saved.is_empty(), "SC-001: nothing was saved: {saved:?}");
    }

    #[tokio::test]
    async fn a_change_whose_outcome_cant_be_recorded_says_it_was_done() {
        // The attempt is written, the outcome isn't (FR-003).
        let gw = with_memory(gateway(
            Audit::failing_after(1),
            settings_with(&fake_upstream().await),
        ));
        let cap = gw.caps.issue("alice", "exec_m", Duration::from_secs(30));
        let r = handle(
            &gw,
            Some(&cap),
            &call("memory", "remember", json!({"fact": "saved anyway"})),
        )
        .await;
        assert_eq!(r.status, 500, "{:?}", r.body);
        let msg = r.body["error"].as_str().unwrap();
        assert!(
            msg.contains("memory.remember was done") && msg.contains("don't do it again"),
            "{msg}"
        );
        assert!(r.body.get("result").is_none(), "no unrecorded result");
        // A read whose row can't be written still hands back nothing.
        let r = handle(&gw, Some(&cap), &call("testcred", "check", json!({}))).await;
        assert_eq!(r.status, 503);
        assert!(r.body["error"].as_str().unwrap().contains("not completed"));
    }

    #[tokio::test]
    async fn an_approved_run_is_recorded_before_and_after_or_not_run() {
        // specs/013 FR-006: decision row (the page's), attempt, outcome.
        let gw = gateway(Audit::memory(), settings_with(&fake_upstream().await));
        let cap = gw.caps.issue("alice", "exec_a", Duration::from_secs(30));
        let act = call("testgate", "act", json!({"note": "n"}));
        assert_eq!(handle(&gw, Some(&cap), &act).await.status, 202);
        let id = gw.take_pending("exec_a")[0].id.clone();
        let o = approve_as_the_page_does(&gw, &id, &last_secret(&gw)).await;
        assert_eq!(o.kind, "done");
        let e = gw.audit.entries();
        let attempt = e
            .iter()
            .position(|x| x.outcome == "attempted")
            .expect("an attempt row");
        let run = e
            .iter()
            .position(|x| x.reason.as_deref() == Some(&format!("approved {id}")))
            .unwrap();
        assert!(attempt < run && e[attempt].call_id == e[run].call_id);
        // With the audit log gone before the attempt, nothing runs.
        let gw = gateway(Audit::memory(), settings_with(&fake_upstream().await));
        let cap = gw.caps.issue("alice", "exec_b", Duration::from_secs(30));
        assert_eq!(handle(&gw, Some(&cap), &act).await.status, 202);
        let id = gw.take_pending("exec_b")[0].id.clone();
        let now = crate::approvals::now();
        let crate::approvals::Decided::Approved(req) =
            crate::approvals::decide(&gw.approvals, &id, &last_secret(&gw), true, now)
                .await
                .unwrap()
        else {
            panic!()
        };
        let mut broken = gateway(
            Audit::failing_after(0),
            settings_with(&fake_upstream().await),
        );
        broken.approvals = gw.approvals;
        let o = run_approved(&broken, &req, None).await;
        assert_eq!(o.kind, "refused");
        assert!(
            o.text.contains("audit log is unavailable") && o.text.contains("nothing was done"),
            "{}",
            o.text
        );
    }

    #[tokio::test]
    async fn credentials_reach_only_their_upstream() {
        let gw = gateway(Audit::memory(), settings_with(&fake_upstream().await));
        let cap = gw.caps.issue("alice", "exec_c", Duration::from_secs(30));
        let check = call("testcred", "check", json!({}));
        let r = handle(&gw, Some(&cap), &check).await;
        assert_eq!(r.status, 409);
        assert!(r.body["error"].as_str().unwrap().contains("not set up yet"));
        gw.secrets
            .put("TESTCRED__TOKEN", "right-value")
            .await
            .unwrap();
        let r = handle(&gw, Some(&cap), &check).await;
        assert_eq!(r.body, json!({"ok": true, "result": {"ok": true}}));
        assert!(!r.body.to_string().contains("right-value"));
        let e = gw.audit.entries();
        assert_eq!(e[1].reason.as_deref(), Some("credential testcred/TOKEN"));
        assert!(!format!("{e:?}").contains("right-value"));
        let mut broken = gateway(Audit::memory(), settings_with("http://127.0.0.1:9"));
        broken.secrets = crate::secrets::SecretStore::broken();
        let cap = broken
            .caps
            .issue("alice", "exec_d", Duration::from_secs(30));
        let r = handle(&broken, Some(&cap), &check).await;
        assert_eq!(
            (r.status, r.body["error"].as_str().unwrap()),
            (503, "credential store unavailable")
        );
        // Calls that need no credential still work without the store.
        let r = handle(&broken, Some(&cap), &call("geo", "forecast", json!({}))).await;
        assert_ne!(r.status, 503);
    }
}

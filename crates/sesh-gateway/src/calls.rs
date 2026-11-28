//! Executor-facing `/call` (contracts/executor.md): every connector call a
//! script makes arrives here with the execution's capability. The executor
//! is untrusted, so everything is checked again here.

use crate::Gateway;
use crate::approvals::{self, Ask, Gate};
use crate::audit::Entry;
use crate::capability::Refusal;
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
    };

    let outcome = async {
        let r = resolve(gw, peer, capability, &call, &mut entry).await?;
        let approved = gate(gw, &r, &call).await?;
        let result = execute(gw, &r, &call).await;
        record(&mut entry, &r, &call, approved, result)
    }
    .await
    .map_err(|stop: Stop| {
        entry.reason = Some(stop.audit);
        (stop.status, stop.message)
    });

    if gw.audit.write(&entry).await.is_err() {
        // Never hand back a result that wasn't recorded (FR-010).
        return refuse(503, "audit log unavailable; call not completed");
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
    grant: crate::capability::Grant,
    scope: crate::owners::Scope,
    desc: &'g sesh_core::MethodDescriptor,
    creds: std::collections::BTreeMap<String, String>,
}

/// The capability, the calling executor, the agent and its scope, the
/// method and its arguments, and the connector's credentials. Records the
/// agent and execution in `entry` once the capability names them.
async fn resolve<'g>(
    gw: &'g Gateway,
    peer: Option<std::net::IpAddr>,
    capability: Option<&str>,
    call: &Call,
    entry: &mut Entry,
) -> Result<Resolved<'g>, Stop> {
    let Call {
        connector,
        method,
        args,
    } = call;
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
    if gw.executor_peer_check && !from_own_executor(gw, &grant.agent, peer).await {
        return Err(refused(403, "call from outside the agent's executor"));
    }
    let Some(agent) = gw.agents.get(&grant.agent) else {
        return Err(refused(403, "agent no longer exists"));
    };
    let scope = crate::owners::scope(gw, &agent).map_err(|why| refused(403, &why))?;
    if !agent.connectors.contains(connector) {
        return Err(refused(403, "connector not granted to this agent"));
    }
    let Some(cdesc) = gw.connectors.iter().find(|c| &c.name == connector) else {
        return Err(refused(404, "no such method"));
    };
    let Some(desc) = cdesc.methods.get(method) else {
        return Err(refused(404, "no such method"));
    };
    schema::validate(&desc.input, args).map_err(|problem| refused(400, &problem))?;
    // A request that can't be granted never reaches a person
    // (specs/006 research.md R8).
    if connector == "feeds" {
        crate::connectors::feeds::precheck(gw, &scope, method, args)
            .await
            .map_err(|why| refused(400, &why))?;
    }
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
        grant,
        scope,
        desc,
        creds,
    })
}

/// Approval-gated methods: the gateway decides, whatever the executor
/// claims (ADR 0007). The browser decides per call: a click that submits
/// a form, a first login, an upload (specs/010 FR-006/7/19). Returns the
/// approved request's id, if the call needed one.
async fn gate(gw: &Gateway, r: &Resolved<'_>, call: &Call) -> Result<Option<String>, Stop> {
    let Call {
        connector,
        method,
        args,
    } = call;
    let agent = &r.grant.agent;
    let dynamic = match connector.as_str() {
        "browser" => crate::browser::gate_reason(gw, &r.scope, agent, method, args)
            .await
            .map_err(|why| refused(400, &why))?,
        "memory" => crate::connectors::memory::gate_reason(&r.scope, method, args),
        _ => None,
    };
    if !(r.desc.requires_approval || dynamic.is_some()) {
        return Ok(None);
    }
    let ask = Ask {
        agent,
        topic: &r.scope.topic,
        connector,
        method,
        description: dynamic.as_deref().unwrap_or(&r.desc.description),
        args,
    };
    match approvals::gate(
        &gw.approvals,
        &gw.notifier,
        &gw.approval_limits(),
        &ask,
        approvals::now(),
    )
    .await
    {
        Gate::Run(req) => Ok(Some(req.id)),
        Gate::Pending(req) => {
            gw.note_pending(&r.grant.execution, &req);
            Err(Stop {
                status: 202,
                message: format!(
                    "{connector}.{method} needs the person's approval; they have been asked (request {})",
                    req.id
                ),
                audit: format!("approval pending {}", req.id),
            })
        }
        Gate::Refused(why) => Err(refused(403, &why)),
    }
}

/// Runs the call in its connector.
async fn execute(gw: &Gateway, r: &Resolved<'_>, call: &Call) -> Result<Value, String> {
    let Call {
        connector,
        method,
        args,
    } = call;
    let (scope, agent) = (&r.scope, r.grant.agent.as_str());
    match connector.as_str() {
        "mail" | "calendar" | "contacts" => {
            crate::connectors::google::call(gw, scope, agent, connector, method, args).await
        }
        "docs" => crate::connectors::docs::call(gw, scope, agent, method, args).await,
        "feeds" => crate::connectors::feeds::call(gw, scope, agent, method, args).await,
        "browser" => crate::browser::call(gw, scope, agent, method, args).await,
        "memory" => crate::connectors::memory::call(gw, scope, agent, method, args).await,
        _ => gw.upstream.call(connector, method, args, &r.creds).await,
    }
}

/// The audit entry's outcome and notes for a call that ran: its approval,
/// the credentials it used and the owner whose data it reached.
fn record(
    entry: &mut Entry,
    r: &Resolved<'_>,
    call: &Call,
    approved: Option<String>,
    result: Result<Value, String>,
) -> Result<Value, Stop> {
    let connector = &call.connector;
    match result {
        Ok(v) => {
            entry.outcome = "allowed";
            let mut notes = vec![];
            if let Some(id) = &approved {
                notes.push(format!("approved {id}"));
            }
            for name in r.creds.keys() {
                notes.push(format!("credential {connector}/{name}"));
            }
            if ["mail", "calendar", "contacts", "docs", "feeds"].contains(&connector.as_str()) {
                notes.push(format!("owner {}", r.scope.owner));
            }
            entry.reason = (!notes.is_empty()).then(|| notes.join("; "));
            Ok(v)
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
        let agent = |n: &str, c: &[&str]| Agent {
            owner: sesh_core::HOUSEHOLD.into(),
            name: n.into(),
            token_sha256: token_hash(&format!("tok-{n}")),
            connectors: c.iter().map(|s| s.to_string()).collect(),
            runtime: None,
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
            users: crate::Users::fixed(Default::default()),
            executor_url: "http://executor-{agent}:8000".into(),
            executor_peer_check: false,
            approvals: crate::approvals::Store::memory(),
            notifier: crate::notify::Notifier::memory(),
            secrets: crate::secrets::SecretStore::memory(),
            admin_token: Some("admin-token".into()),
            google: Default::default(),
            refs: Default::default(),
            browser: Default::default(),
            memory: crate::connectors::memory::Store::memory(),
            paperless: crate::connectors::docs::Paperless::new("", ""),
            miniflux: crate::connectors::feeds::Miniflux::new("", ""),
            pending: Default::default(),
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
            },
            ..gateway(Audit::memory(), s)
        };
        let cap = broken.caps.issue("alice", "e", Duration::from_secs(30));
        let r = handle(&broken, Some(&cap), &call("geo", "forecast", json!({}))).await;
        assert_eq!(r.status, 503);
        assert!(r.body.get("result").is_none());
    }

    #[tokio::test]
    async fn gated_calls_wait_then_run_once() {
        let gw = gateway(Audit::memory(), settings_with(&fake_upstream().await));
        let cap = gw.caps.issue("alice", "exec_g", Duration::from_secs(30));
        let act = call("testgate", "act", json!({"note": "hi"}));
        let r = handle(&gw, Some(&cap), &act).await;
        assert_eq!(r.status, 202, "{:?}", r.body);
        assert_eq!(gw.notifier.sent().len(), 1);
        let pending = gw.take_pending("exec_g");
        assert_eq!(pending.len(), 1);
        let id = pending[0].id.clone();
        let secret = gw.notifier.sent()[0]
            .link
            .rsplit('#')
            .next()
            .unwrap()
            .to_string();
        crate::approvals::decide(&gw.approvals, &id, &secret, true, crate::approvals::now())
            .await
            .unwrap();
        let r = handle(&gw, Some(&cap), &act).await;
        assert_eq!(r.body["result"]["done"], true, "{:?}", r.body);
        let r = handle(&gw, Some(&cap), &act).await;
        assert_eq!(r.status, 202, "an approval runs once");
        let e = gw.audit.entries();
        assert_eq!(
            e[0].reason.as_deref(),
            Some(format!("approval pending {id}").as_str())
        );
        assert_eq!(e[1].outcome, "allowed");
        assert_eq!(
            e[1].reason.as_deref(),
            Some(format!("approved {id}").as_str())
        );
        assert!(!format!("{e:?}").contains(&secret));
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

//! The chat listener (specs/010 research.md R2, ADR 0014): Open WebUI
//! talks to each agent runtime through the gateway, which forwards the
//! request unchanged and streams the reply back, adding one `embeds`
//! event (the live browser window) when the agent uses its browser during
//! the request. The runtime checks its own API key. The relay forwards a
//! chat only from the agent's owner, verified from the signed
//! `X-OpenWebUI-User-Jwt` header and the owner's linked account (specs/016,
//! ADR 0022); anything else is refused and audited, and reaches nothing.

use crate::Gateway;
use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use base64::Engine;
use futures_util::StreamExt;
use hmac::{Hmac, KeyInit, Mac};
use serde_json::{Value, json};
use sesh_core::{Agent, UsersFile};
use sha2::Sha256;
use std::sync::Arc;
use std::time::Duration;

pub const USER_HEADER: &str = "x-openwebui-user-jwt";

/// The Open WebUI user id from its signed header (HS256, `sub`, `exp`).
pub fn verify_user(token: &str, secret: &str, now: u64) -> Option<String> {
    if secret.is_empty() {
        return None;
    }
    let mut parts = token.split('.');
    let (h, p, sig) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() {
        return None;
    }
    let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let header: Value = serde_json::from_slice(&b64.decode(h).ok()?).ok()?;
    if header["alg"] != "HS256" {
        return None;
    }
    let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(secret.as_bytes()).ok()?;
    mac.update(format!("{h}.{p}").as_bytes());
    mac.verify_slice(&b64.decode(sig).ok()?).ok()?;
    let claims: Value = serde_json::from_slice(&b64.decode(p).ok()?).ok()?;
    if claims["exp"].as_u64().is_none_or(|e| e < now) {
        return None;
    }
    claims["sub"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(String::from)
}

/// What the relay does with a chat request (specs/016 data-model.md).
#[derive(Debug, PartialEq, Eq)]
pub enum Access {
    Forward,
    /// Refused, with the audit reason (no content, no account id).
    Refuse(String),
}

/// Whether `sub` (the verified Open WebUI account, if any) may chat with
/// `agent`: only when it is the account linked to the agent's owner.
pub fn chat_access(agent: &Agent, sub: Option<&str>, users: &UsersFile) -> Access {
    let Some(owner) = users.get(&agent.owner) else {
        return Access::Refuse("the agent's owner was removed".into());
    };
    if owner.webui_id.is_none() {
        return Access::Refuse("not linked".into());
    }
    let Some(sub) = sub else {
        return Access::Refuse("no verified user".into());
    };
    match users.by_webui_id(sub) {
        Some(u) if u.name == owner.name => Access::Forward,
        Some(u) => Access::Refuse(format!("not the owner ({})", u.name)),
        None => Access::Refuse("not the owner (unknown account)".into()),
    }
}

/// The relay's refusal: 403, after one content-free audit row.
async fn refuse(gw: &Gateway, agent: &str, reason: String) -> Response {
    let _ = gw
        .audit
        .write(&crate::audit::Entry {
            agent: agent.to_string(),
            execution: None,
            connector: Some("chat".into()),
            method: Some("relay".into()),
            args_summary: json!({}),
            outcome: "refused",
            reason: Some(reason),
            call_id: None,
        })
        .await;
    (
        StatusCode::FORBIDDEN,
        axum::Json(json!({"error": "this agent belongs to someone else"})),
    )
        .into_response()
}

/// Splits an SSE byte stream into whole events, so an injected event
/// never lands inside another.
#[derive(Default)]
pub struct Events {
    buf: Vec<u8>,
}

impl Events {
    /// Adds bytes; returns the complete events (each ending in a blank
    /// line) now available.
    pub fn push(&mut self, chunk: &[u8]) -> Vec<Vec<u8>> {
        self.buf.extend_from_slice(chunk);
        let mut out = vec![];
        loop {
            let pos = find_boundary(&self.buf);
            let Some((end, len)) = pos else { break };
            out.push(self.buf.drain(..end + len).collect());
        }
        out
    }

    /// Whatever is left when the stream ends.
    pub fn rest(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.buf)
    }
}

fn find_boundary(b: &[u8]) -> Option<(usize, usize)> {
    let lf = b.windows(2).position(|w| w == b"\n\n").map(|i| (i, 2));
    let crlf = b.windows(4).position(|w| w == b"\r\n\r\n").map(|i| (i, 4));
    match (lf, crlf) {
        (Some(a), Some(c)) => Some(if a.0 <= c.0 { a } else { c }),
        (a, c) => a.or(c),
    }
}

/// The address of an approval card (the embed's URL).
pub fn card_url(gw: &Gateway, id: &str, secret: &str) -> String {
    format!(
        "{}/card/{id}#{secret}",
        gw.settings.approvals_base_url.trim_end_matches('/')
    )
}

/// The SSE event that adds the live window to the Open WebUI message.
pub fn embed_event(url: &str) -> Vec<u8> {
    format!(
        "data: {}\n\n",
        json!({"event": {"type": "embeds", "data": {"embeds": [url]}}})
    )
    .into_bytes()
}

pub fn router() -> Router<Arc<Gateway>> {
    Router::new()
        .route("/agent/{agent}/v1/chat/completions", post(chat))
        .route("/agent/{agent}/v1/models", get(models))
        .route("/health", get(|| async { "ok" }))
}

fn upstream(gw: &Gateway, agent: &str) -> Option<String> {
    // Only agents that exist and have a runtime.
    let a = gw.agents.get(agent)?;
    a.runtime.as_ref()?;
    Some(gw.settings.browser.chat_upstream.replace("{agent}", agent))
}

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .no_proxy()
        .build()
        .expect("http client")
}

fn forwarded(headers: &HeaderMap) -> reqwest::header::HeaderMap {
    let mut out = reqwest::header::HeaderMap::new();
    for (k, v) in headers {
        let n = k.as_str();
        if n == "authorization"
            || n == "content-type"
            || n == "accept"
            || n.starts_with("x-hermes-")
        {
            out.insert(k.clone(), v.clone());
        }
    }
    out
}

async fn models(
    State(gw): State<Arc<Gateway>>,
    Path(agent): Path<String>,
    headers: HeaderMap,
) -> Response {
    let Some(up) = upstream(&gw, &agent) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match client()
        .get(format!("{up}/v1/models"))
        .headers(forwarded(&headers))
        .send()
        .await
    {
        Ok(r) => {
            let status =
                StatusCode::from_u16(r.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
            (
                status,
                [("content-type", "application/json")],
                r.bytes().await.unwrap_or_default(),
            )
                .into_response()
        }
        Err(_) => StatusCode::BAD_GATEWAY.into_response(),
    }
}

async fn chat(
    State(gw): State<Arc<Gateway>>,
    Path(agent): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let (Some(up), Some(record)) = (upstream(&gw, &agent), gw.agents.get(&agent)) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let now = crate::approvals::now();
    let secret = std::env::var("SESH_WEBUI_JWT_SECRET").unwrap_or_default();
    let user = headers
        .get(USER_HEADER)
        .and_then(|v| v.to_str().ok())
        .and_then(|t| verify_user(t, &secret, now));
    // The owner check comes before anything reaches the runtime.
    if let Access::Refuse(reason) = chat_access(&record, user.as_deref(), &gw.users.file()) {
        return refuse(&gw, &agent, reason).await;
    }
    // Listen before forwarding, so a browser call or an approval early in
    // the turn counts.
    let mut in_use = gw.browser.in_use.subscribe();
    let mut asked = gw.asked.subscribe();
    let r = match client()
        .post(format!("{up}/v1/chat/completions"))
        .headers(forwarded(&headers))
        .body(body)
        .send()
        .await
    {
        Ok(r) => r,
        Err(_) => return (StatusCode::BAD_GATEWAY, "the agent isn't reachable").into_response(),
    };
    let status = StatusCode::from_u16(r.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
    let ctype = r
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("application/json")
        .to_string();
    let streaming = ctype.starts_with("text/event-stream");
    if !status.is_success() || !streaming {
        // Nothing to add: pass the reply through as it is.
        let stream = r.bytes_stream().map(|c| c.map_err(std::io::Error::other));
        return Response::builder()
            .status(status)
            .header("content-type", ctype)
            .body(Body::from_stream(stream))
            .unwrap_or_else(|_| StatusCode::BAD_GATEWAY.into_response());
    }
    let user = user.unwrap_or_default();
    let (tx, rx) = tokio::sync::mpsc::channel::<Result<Bytes, std::io::Error>>(64);
    let gw2 = gw.clone();
    tokio::spawn(async move {
        let mut upstream = r.bytes_stream();
        let mut events = Events::default();
        let mut pending_embeds: Vec<Vec<u8>> = vec![];
        let mut embedded = false;
        let mut carded = std::collections::HashSet::new();
        let ttl = Duration::from_secs(gw2.settings.browser.live_ttl_secs);
        loop {
            tokio::select! {
                used = in_use.recv(), if !embedded => {
                    if matches!(used, Ok(ref a) if *a == agent) {
                        let (id, secret) = gw2.browser.live.issue(&agent, &user, ttl);
                        pending_embeds.push(embed_event(&crate::browser::live::url(&gw2, &id, &secret)));
                        embedded = true;
                    }
                }
                // specs/015 R6: a card for each request this agent asked
                // during the reply, bound to the owner chatting.
                a = asked.recv() => {
                    if let Ok((a, request)) = a
                        && a == agent
                        && carded.insert(request.clone())
                    {
                        let (id, secret) = gw2.cards.issue(&request, &agent, &user, ttl);
                        pending_embeds.push(embed_event(&card_url(&gw2, &id, &secret)));
                    }
                }
                chunk = upstream.next() => {
                    let Some(chunk) = chunk else { break };
                    let Ok(chunk) = chunk else { break };
                    for ev in events.push(&chunk) {
                        if tx.send(Ok(Bytes::from(ev))).await.is_err() { return; }
                        for e in pending_embeds.drain(..) {
                            if tx.send(Ok(Bytes::from(e))).await.is_err() { return; }
                        }
                    }
                }
            }
        }
        for e in pending_embeds.drain(..) {
            let _ = tx.send(Ok(Bytes::from(e))).await;
        }
        let rest = events.rest();
        if !rest.is_empty() {
            let _ = tx.send(Ok(Bytes::from(rest))).await;
        }
    });
    let stream = tokio_stream_from(rx);
    Response::builder()
        .status(status)
        .header("content-type", ctype)
        .header("cache-control", "no-cache")
        .body(Body::from_stream(stream))
        .unwrap_or_else(|_| StatusCode::BAD_GATEWAY.into_response())
}

fn tokio_stream_from(
    mut rx: tokio::sync::mpsc::Receiver<Result<Bytes, std::io::Error>>,
) -> impl futures_util::Stream<Item = Result<Bytes, std::io::Error>> {
    futures_util::stream::poll_fn(move |cx| rx.poll_recv(cx))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jwt(secret: &str, claims: Value) -> String {
        let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
        let h = b64.encode(json!({"alg": "HS256", "typ": "JWT"}).to_string());
        let p = b64.encode(claims.to_string());
        let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(secret.as_bytes()).unwrap();
        mac.update(format!("{h}.{p}").as_bytes());
        format!("{h}.{p}.{}", b64.encode(mac.finalize().into_bytes()))
    }

    #[test]
    fn the_user_header_must_be_signed_and_current() {
        let t = jwt("s3cret", json!({"sub": "u1", "exp": 2000}));
        assert_eq!(verify_user(&t, "s3cret", 1000).as_deref(), Some("u1"));
        assert_eq!(verify_user(&t, "other", 1000), None, "wrong secret");
        assert_eq!(verify_user(&t, "s3cret", 3000), None, "expired");
        assert_eq!(verify_user(&t, "", 1000), None, "no secret configured");
        let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
        let parts: Vec<&str> = t.split('.').collect();
        let forged = format!(
            "{}.{}.{}",
            parts[0],
            b64.encode(json!({"sub": "admin", "exp": 2000}).to_string()),
            parts[2]
        );
        assert_eq!(
            verify_user(&forged, "s3cret", 1000),
            None,
            "tampered claims"
        );
        let none = format!(
            "{}.{}.",
            b64.encode(json!({"alg": "none"}).to_string()),
            parts[1]
        );
        assert_eq!(verify_user(&none, "s3cret", 1000), None, "alg none");
        assert_eq!(verify_user("garbage", "s3cret", 1000), None);
    }

    fn users() -> UsersFile {
        let u = |name: &str, id: Option<&str>| sesh_core::User {
            name: name.into(),
            topic: format!("t-{name}"),
            email: id.map(|_| format!("{name}@x.org")),
            webui_id: id.map(String::from),
        };
        UsersFile {
            users: vec![
                u("ana", Some("id-ana")),
                u("ben", Some("id-ben")),
                u("cy", None),
            ],
        }
    }

    fn agent_of(owner: &str) -> Agent {
        Agent {
            name: format!("{owner}-bot"),
            token_sha256: "0".repeat(64),
            connectors: vec![],
            owner: owner.into(),
            runtime: Some("hermes".into()),
        }
    }

    #[test]
    fn only_the_owners_linked_account_may_chat() {
        let u = users();
        let ana = agent_of("ana");
        assert_eq!(chat_access(&ana, Some("id-ana"), &u), Access::Forward);
        let refused = |a: &Agent, sub: Option<&str>| match chat_access(a, sub, &u) {
            Access::Refuse(r) => r,
            Access::Forward => panic!("forwarded {sub:?} to {}", a.name),
        };
        assert_eq!(refused(&ana, Some("id-ben")), "not the owner (ben)");
        assert_eq!(
            refused(&ana, Some("id-admin")),
            "not the owner (unknown account)",
            "the Open WebUI admin is no one's owner"
        );
        assert_eq!(refused(&ana, None), "no verified user");
        assert_eq!(refused(&ana, Some("")), "not the owner (unknown account)");
        assert_eq!(refused(&agent_of("cy"), Some("id-ana")), "not linked");
        assert_eq!(refused(&agent_of("cy"), None), "not linked");
        assert_eq!(
            refused(&agent_of("household"), Some("id-ana")),
            "the agent's owner was removed",
            "no Household: an ownerless agent reaches no one"
        );
        assert!(
            matches!(
                chat_access(&ana, Some("id-ana"), &UsersFile::default()),
                Access::Refuse(_)
            ),
            "an unreadable users file refuses everyone"
        );
    }

    #[tokio::test]
    async fn a_refused_chat_reaches_nothing_and_is_audited_without_content() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let hits = Arc::new(AtomicUsize::new(0));
        let h = hits.clone();
        let fake = Router::new().route(
            "/v1/chat/completions",
            post(move || {
                h.fetch_add(1, Ordering::SeqCst);
                async { "{}" }
            }),
        );
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let up = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(l, fake).await });
        let mut settings = sesh_core::GatewaySettings::default();
        settings.browser.chat_upstream = up;
        let mut gw = crate::calls::tests::gateway(crate::audit::Audit::memory(), settings);
        gw.agents = crate::Agents::fixed(sesh_core::AgentsFile {
            agents: vec![agent_of("ana")],
        });
        gw.users = crate::Users::fixed(users());
        let gw = Arc::new(gw);
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        let app = router().with_state(gw.clone());
        tokio::spawn(async move { axum::serve(l, app).await });
        let http = reqwest::Client::new();
        for header in [None, Some("forged.jwt.value")] {
            let mut req = http
                .post(format!("{url}/agent/ana-bot/v1/chat/completions"))
                .body(r#"{"messages":[{"role":"user","content":"read ana's mail"}]}"#);
            if let Some(h) = header {
                req = req.header(USER_HEADER, h);
            }
            let r = req.send().await.unwrap();
            assert_eq!(r.status(), 403);
            let v: Value = r.json().await.unwrap();
            assert_eq!(v["error"], "this agent belongs to someone else");
        }
        let r = http
            .post(format!("{url}/agent/nobody/v1/chat/completions"))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 404);
        assert_eq!(
            hits.load(Ordering::SeqCst),
            0,
            "nothing reached the runtime"
        );
        let e = gw.audit.entries();
        assert_eq!(e.len(), 2);
        for x in &e {
            assert_eq!(
                (x.agent.as_str(), x.connector.as_deref(), x.outcome),
                ("ana-bot", Some("chat"), "refused")
            );
            assert_eq!(x.reason.as_deref(), Some("no verified user"));
        }
        assert!(
            !format!("{e:?}").contains("mail"),
            "no content in the audit"
        );
    }

    #[test]
    fn events_are_split_whole_whatever_the_chunking() {
        let stream = b"data: {\"a\":1}\n\ndata: {\"b\":2}\r\n\r\ndata: [DONE]\n\n";
        for size in [1, 3, 7, stream.len()] {
            let mut e = Events::default();
            let mut out = vec![];
            for c in stream.chunks(size) {
                out.extend(e.push(c));
            }
            assert_eq!(out.len(), 3, "chunk size {size}");
            assert_eq!(out.concat(), stream.to_vec());
            assert!(e.rest().is_empty());
        }
    }

    #[test]
    fn the_embed_event_is_what_open_webui_reads() {
        let e = String::from_utf8(embed_event("https://h/live/x#s")).unwrap();
        assert!(e.starts_with("data: ") && e.ends_with("\n\n"));
        let v: Value = serde_json::from_str(e.trim_start_matches("data: ").trim()).unwrap();
        assert_eq!(v["event"]["type"], "embeds");
        assert_eq!(v["event"]["data"]["embeds"][0], "https://h/live/x#s");
        assert!(v.get("choices").is_none(), "no content for the model");
    }
}

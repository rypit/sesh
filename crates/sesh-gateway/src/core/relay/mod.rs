//! The chat relay (specs/037 contract §6, §7, §12; ADR 0043 d6, d7; ADR
//! 0014, ADR 0025): the chat listener, where Open WebUI talks to each
//! agent's runtime through the gateway. A chat is a run.
//!
//! - **Who may chat.** Only the agent's owner, as Open WebUI's signed user
//!   header says ([`verify_user`]: HS256 with the shared secret, signed
//!   lately and short-lived, not expired) and the owner's linked account
//!   confirms ([`chat_access`]). Anything else is refused 403 before
//!   anything else happens, audited once with no content, and reaches
//!   nothing.
//! - **The model list** wants the same signed header, for any account:
//!   Open WebUI keeps one model list for all its accounts, replaced by
//!   each account's listing, so it answers every one the same (ADR 0077
//!   d5). Without a header that verifies it is 404 and reaches nothing.
//! - **A chat is a run.** The relay starts it ([`Kernel::start_chat`])
//!   once the person is checked and ends it ([`Kernel::end_chat`]) when the
//!   reply ends, however it ends (a guard ends it failed if the relay
//!   stops before). One chat of an agent at a time; a chat waits for the
//!   agent's background run to end. So an agent's calls belong to its one
//!   run in progress.
//! - **An answer to an ask's card** (`core/answers.rs`, threat model F6):
//!   a message carrying one is the person's, signed in, and is answered
//!   by the gateway's own fixed words; it starts no run and never reaches
//!   the runtime, nor does it in a later turn's history ([`strip_answers`]).
//! - **What reaches the runtime**: the request without Open WebUI's tools
//!   ([`TOOL_FIELDS`]), without any file or image part, without any
//!   message's cards (their addresses carry secrets), with the identity
//!   block first (`sesh_core::identity::block`), then the line with the
//!   time (`identity::now`), then the features' before-a-turn context
//!   (`Kernel::before_turn`), then the agent's notices
//!   (`effects::notices_block` of what [`Kernel::start_chat`] took: what
//!   came of its earlier asks, told once, as a background run is told;
//!   specs/111). Only the key, the
//!   body's type and what it accepts are forwarded as headers.
//! - **What reaches the person**: the runtime's reply as a plain reply
//!   only ([`reply`]), what was dropped audited by kind and count; the
//!   run's deliveries as cards, each `embeds` event carrying all of the
//!   reply's cards so far, in order ([`Frames`]); never text the gateway
//!   wrote beside a card. The after-a-turn hooks run before the reply's
//!   end, so their cards ride on it. The files the run handed over follow
//!   the end, in one `files` event of the chat app's own items
//!   ([`files_event`], `Kernel::attachments`); a runtime's own is dropped.

mod links;
pub mod reply;

use super::audit::{Entry, Outcome as Logged, Who};
use super::cx::{AgentId, Owner, RunId};
use super::effects::Delivery;
use super::kernel::Kernel;
use super::seams::runtime::Runtimes;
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
use sesh_core::User;
use sha2::Sha256;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The header Open WebUI signs its user into.
pub const USER_HEADER: &str = "x-openwebui-user-jwt";
/// The header Open WebUI names its chat in: only ever a hint.
pub const CHAT_HEADER: &str = "x-openwebui-chat-id";

/// Request fields Open WebUI offers its own tools in: removed.
pub const TOOL_FIELDS: [&str; 5] = [
    "tools",
    "tool_choice",
    "functions",
    "function_call",
    "parallel_tool_calls",
];

/// What the relay says to a chat it refuses.
pub const NOT_YOURS: &str = "this agent belongs to someone else";
/// The audit's reason for content dropped from a reply.
pub const DROPPED: &str = "dropped runtime content";

/// How long Open WebUI's signed header may be signed to last, and how
/// long ago it may have been signed: Open WebUI v0.14 signs `iat` = now
/// and `exp` = now + 300 (`FORWARD_USER_INFO_HEADER_JWT_EXPIRES_SECONDS`,
/// by default), so this leaves it twice that (ADR 0077 d6).
pub const USER_JWT_MAX_SECS: i64 = 600;
/// How far ahead of the gateway's clock a header may say it was signed.
pub const USER_JWT_SKEW_SECS: i64 = 60;

/// The Open WebUI account from its signed header: HS256 with `secret`,
/// `sub`, `exp` not passed, and `iat` at most [`USER_JWT_MAX_SECS`] ago,
/// at most [`USER_JWT_SKEW_SECS`] ahead, and no more than
/// [`USER_JWT_MAX_SECS`] before `exp`.
pub fn verify_user(token: &str, secret: &str, now: i64) -> Option<String> {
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
    let (iat, exp) = (claims["iat"].as_i64()?, claims["exp"].as_i64()?);
    if exp < now
        || exp - iat > USER_JWT_MAX_SECS
        || now - iat > USER_JWT_MAX_SECS
        || iat - now > USER_JWT_SKEW_SECS
    {
        return None;
    }
    claims["sub"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(String::from)
}

/// Whether the verified account `sub` may chat with an agent of `owner`:
/// only the account linked to that owner. The reason when not, with no
/// content and no account id.
pub fn chat_access(owner: Option<&User>, sub: Option<&str>, users: &[User]) -> Result<(), String> {
    let Some(owner) = owner else {
        return Err("the agent's owner was removed".into());
    };
    if owner.webui_id.as_deref().is_none_or(str::is_empty) {
        return Err("not linked".into());
    }
    let Some(sub) = sub.filter(|s| !s.is_empty()) else {
        return Err("no verified user".into());
    };
    match users.iter().find(|u| u.webui_id.as_deref() == Some(sub)) {
        Some(u) if u.name == owner.name => Ok(()),
        Some(_) => Err("not the owner".into()),
        None => Err("not the owner (unknown account)".into()),
    }
}

/// A stored chat's id from the header: none for a temporary chat, or
/// anything that isn't shaped like an id (L-UNT-018).
pub fn stored_chat(header: Option<&str>) -> Option<String> {
    let v = header?.trim();
    let ok =
        !v.is_empty() && v.len() <= 64 && v.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    ok.then(|| v.to_string())
}

/// Removes every image, file and other non-text part from a request's
/// messages: no file's bytes reach a runtime. How many went.
pub fn strip_attachments(v: &mut Value) -> usize {
    let mut gone = 0;
    for m in v
        .get_mut("messages")
        .and_then(Value::as_array_mut)
        .into_iter()
        .flatten()
    {
        if let Some(o) = m.as_object_mut() {
            for k in ["images", "files", "attachments", "embeds"] {
                gone += usize::from(o.remove(k).is_some());
            }
        }
        if let Some(parts) = m.get_mut("content").and_then(Value::as_array_mut) {
            let before = parts.len();
            parts.retain(|p| p.get("type").and_then(Value::as_str) == Some("text"));
            gone += before - parts.len();
        }
    }
    gone
}

/// The request as it reaches the runtime: no Open WebUI tools, no files,
/// no cards, and the gateway's `blocks` first, in order, before anything
/// the chat app sent. `None` when the body isn't a JSON object.
pub fn forwarded_body(body: &[u8], blocks: &[&str]) -> Option<Vec<u8>> {
    let mut v: Value = serde_json::from_slice(body).ok()?;
    let obj = v.as_object_mut()?;
    for f in TOOL_FIELDS {
        obj.remove(f);
    }
    strip_attachments(&mut v);
    strip_answers(&mut v);
    let first: Vec<Value> = blocks
        .iter()
        .map(|b| json!({"role": "system", "content": b}))
        .collect();
    match v.get_mut("messages").and_then(Value::as_array_mut) {
        Some(m) => {
            m.splice(0..0, first);
        }
        None => v["messages"] = json!(first),
    }
    serde_json::to_vec(&v).ok()
}

/// A message's text: a string, or its text parts joined.
fn text_of(m: &Value) -> String {
    match &m["content"] {
        Value::String(s) => s.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter(|p| p["type"] == "text")
            .filter_map(|p| p["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

/// Removes every answer the person sent to an ask's card, and the
/// gateway's reply to each, from a request's history: an agent never
/// sees one (`core/answers.rs`). How many went.
pub fn strip_answers(v: &mut Value) -> usize {
    let Some(m) = v.get_mut("messages").and_then(Value::as_array_mut) else {
        return 0;
    };
    let mut out = Vec::with_capacity(m.len());
    let mut gone = 0;
    let mut skip_reply = false;
    for x in m.drain(..) {
        if skip_reply && x["role"] == "assistant" {
            skip_reply = false;
            continue;
        }
        skip_reply = false;
        if x["role"] == "user" && super::answers::is_answer(&text_of(&x)) {
            gone += 1;
            skip_reply = true;
            continue;
        }
        out.push(x);
    }
    *m = out;
    gone
}

/// The gateway's own reply to an answer sent in the chat, as the chat
/// asked for it: a stream of one chunk (and the card it now waits on, if
/// any), or one completion.
fn answer_reply(stream: bool, model: &str, said: &str, card: Option<String>) -> Response {
    if !stream {
        let mut v = json!({
            "id": "sesh-answer",
            "object": "chat.completion",
            "model": model,
            "choices": [{"index": 0, "message": {"role": "assistant", "content": said},
                "finish_reason": "stop"}],
        });
        if let Some(c) = card {
            v["embeds"] = json!([c]);
        }
        return (StatusCode::OK, axum::Json(v)).into_response();
    }
    let mut out = String::new();
    let chunk = |delta: Value, finish: Value| {
        json!({"id": "sesh-answer", "object": "chat.completion.chunk", "model": model,
            "choices": [{"index": 0, "delta": delta, "finish_reason": finish}]})
    };
    out.push_str(&format!(
        "data: {}\n\n",
        chunk(json!({"role": "assistant", "content": said}), Value::Null)
    ));
    if let Some(c) = card {
        let mut f = Frames::default();
        f.add(c);
        if let Some(e) = f.event() {
            out.push_str(&String::from_utf8_lossy(&e));
        }
    }
    out.push_str(&format!("data: {}\n\n", chunk(json!({}), json!("stop"))));
    out.push_str("data: [DONE]\n\n");
    (
        StatusCode::OK,
        [(axum::http::header::CONTENT_TYPE, "text/event-stream")],
        out,
    )
        .into_response()
}

/// The text of the person's latest message.
pub fn latest_message(body: &[u8]) -> String {
    let v: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    v["messages"]
        .as_array()
        .and_then(|m| m.iter().rev().find(|m| m["role"] == "user"))
        .map(text_of)
        .unwrap_or_default()
}

/// The most one event of a streamed reply may hold before it ends: a
/// delta is a few hundred bytes, and a whole reply that isn't streamed
/// is read under two of these.
pub const EVENT_MAX: usize = 1 << 20;

/// The most a streamed reply may hold in all: hours of a model's words,
/// and an end to what a runtime that never stops can make the gateway
/// keep for it.
pub const STREAM_MAX: usize = 64 << 20;

/// What the relay's audit row says of a streamed reply it cut.
pub const TOO_LONG: &str = "the runtime's reply was too long; cut";

/// Splits an SSE byte stream into whole events, so an added event never
/// lands inside another. The runtime is untrusted, so what is kept for it
/// is bounded: an event longer than [`EVENT_MAX`] or a stream longer than
/// [`STREAM_MAX`] is over, and nothing more is taken.
#[derive(Default)]
pub struct Events {
    buf: Vec<u8>,
    /// How much of `buf` has been searched for an event's end.
    searched: usize,
    /// Every byte taken so far.
    total: usize,
    over: bool,
}

impl Events {
    /// Adds bytes; the complete events now available. Each byte is
    /// searched once: a search starts where the last one ended, less the
    /// three bytes an end may have had there already.
    pub fn push(&mut self, chunk: &[u8]) -> Vec<Vec<u8>> {
        if self.over {
            return vec![];
        }
        self.total = self.total.saturating_add(chunk.len());
        if self.total > STREAM_MAX {
            self.stop();
            return vec![];
        }
        self.buf.extend_from_slice(chunk);
        let mut out = vec![];
        let mut start = 0;
        let mut from = self.searched.saturating_sub(3);
        while let Some((end, len)) = boundary(&self.buf, from) {
            if end + len - start > EVENT_MAX {
                self.stop();
                return out;
            }
            out.push(self.buf[start..end + len].to_vec());
            start = end + len;
            from = start;
        }
        self.buf.drain(..start);
        self.searched = self.buf.len();
        if self.buf.len() > EVENT_MAX {
            self.stop();
        }
        out
    }

    /// Whether the stream was cut for its length: its run has failed.
    pub fn over(&self) -> bool {
        self.over
    }

    fn stop(&mut self) {
        self.over = true;
        self.buf = Vec::new();
        self.searched = 0;
    }

    /// Whatever is left when the stream ends.
    pub fn rest(&mut self) -> Vec<u8> {
        self.searched = 0;
        std::mem::take(&mut self.buf)
    }
}

/// The first event end in `b` at or after `from`: where it starts and
/// how long it is (a blank line, by either line ending).
fn boundary(b: &[u8], from: usize) -> Option<(usize, usize)> {
    (from..b.len().saturating_sub(1)).find_map(|i| {
        if b[i] == b'\n' && b[i + 1] == b'\n' {
            Some((i, 2))
        } else if b[i..].starts_with(b"\r\n\r\n") {
            Some((i, 4))
        } else {
            None
        }
    })
}

/// The cards on one streamed reply. Open WebUI shows only the list of a
/// message's latest `embeds` event, so whenever a card is added the whole
/// list goes again, in order, replacing what was shown; the first goes
/// alone. A card is never added twice, nothing is sent when nothing is
/// new, and no text goes with a card.
#[derive(Debug, Default)]
pub struct Frames {
    cards: Vec<String>,
    sent: usize,
}

impl Frames {
    pub fn add(&mut self, card: String) {
        if !self.cards.contains(&card) {
            self.cards.push(card);
        }
    }

    /// The event that shows every card so far, if one was added since.
    pub fn event(&mut self) -> Option<Vec<u8>> {
        if self.cards.len() == self.sent {
            return None;
        }
        self.sent = self.cards.len();
        let data = match self.cards.as_slice() {
            [one] => json!({"embeds": [one]}),
            all => json!({"embeds": all, "replace": true}),
        };
        Some(
            format!(
                "data: {}\n\n",
                json!({"event": {"type": "embeds", "data": data}})
            )
            .into_bytes(),
        )
    }

    pub fn cards(&self) -> &[String] {
        &self.cards
    }
}

/// The relay's state.
pub struct Relay {
    pub kernel: Arc<Kernel>,
    pub runtimes: Arc<Runtimes>,
    /// The secret Open WebUI signs its user header with; empty refuses
    /// every chat.
    pub jwt_secret: String,
    /// How long a chat waits for the agent's background run to end.
    pub wait_busy: Duration,
    /// One chat of an agent at a time.
    turns: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
}

impl Relay {
    pub fn new(kernel: Arc<Kernel>, runtimes: Arc<Runtimes>, jwt_secret: String) -> Relay {
        let wait_busy = Duration::from_secs(kernel.settings.run_secs + 5);
        Relay {
            kernel,
            runtimes,
            jwt_secret,
            wait_busy,
            turns: Mutex::default(),
        }
    }

    fn turn_lock(&self, agent: &str) -> Arc<tokio::sync::Mutex<()>> {
        let mut m = self.turns.lock().unwrap_or_else(|p| p.into_inner());
        m.entry(agent.to_string()).or_default().clone()
    }
}

/// The chat listener's routes.
pub fn router(relay: Arc<Relay>) -> Router {
    Router::new()
        .route("/agent/{agent}/v1/chat/completions", post(chat))
        .route("/agent/{agent}/v1/models", get(models))
        .route("/health", get(|| async { "ok" }))
        .with_state(relay)
}

/// The only request headers a runtime gets.
fn passed_on(h: &HeaderMap) -> reqwest::header::HeaderMap {
    let mut out = reqwest::header::HeaderMap::new();
    for (k, v) in h {
        if matches!(k.as_str(), "authorization" | "content-type" | "accept") {
            out.insert(k.clone(), v.clone());
        }
    }
    out
}

impl Kernel {
    /// One content-free audit row of the relay's.
    async fn audit_relay(&self, agent: &str, owner: Option<&str>, reason: &str, args: Value) {
        let mut e = Entry::new(Who::Core, Logged::Refused);
        e.agent = Some(agent.to_string());
        e.owner = owner.map(str::to_string);
        e.feature = Some("chat".into());
        e.action = Some("relay".into());
        e.reason = Some(reason.to_string());
        e.args = args;
        let _ = self.audit.write(&e).await;
    }

    /// Every person in the users file.
    fn people(&self) -> Vec<User> {
        self.directory
            .owners()
            .iter()
            .filter_map(|n| self.directory.user(n))
            .collect()
    }
}

async fn models(
    State(r): State<Arc<Relay>>,
    Path(agent): Path<String>,
    headers: HeaderMap,
) -> Response {
    // Only Open WebUI, for an account it signed in (ADR 0077 d5): 404,
    // as for no such agent, otherwise. Not audited: the chat app asks on
    // every page.
    let signed = headers
        .get(USER_HEADER)
        .and_then(|v| v.to_str().ok())
        .and_then(|t| verify_user(t, &r.jwt_secret, r.kernel.now()))
        .is_some();
    if !signed
        || r.kernel
            .directory
            .agent(&agent)
            .is_none_or(|a| a.runtime.is_none())
    {
        return StatusCode::NOT_FOUND.into_response();
    }
    match r.runtimes.models(&agent, passed_on(&headers)).await {
        Ok((s, body)) => (
            StatusCode::from_u16(s).unwrap_or(StatusCode::BAD_GATEWAY),
            [("content-type", "application/json")],
            body,
        )
            .into_response(),
        Err(_) => StatusCode::BAD_GATEWAY.into_response(),
    }
}

/// Ends a chat's run when dropped, unless it was ended: a relay that stops
/// early never leaves a run in progress.
struct EndGuard {
    kernel: Arc<Kernel>,
    owner: Owner,
    run: RunId,
    done: bool,
}

impl EndGuard {
    async fn end(mut self, failed: bool) {
        self.done = true;
        let _ = self.kernel.end_chat(&self.owner, self.run, failed).await;
    }
}

impl Drop for EndGuard {
    fn drop(&mut self) {
        if self.done {
            return;
        }
        let (k, o, r) = (self.kernel.clone(), self.owner.clone(), self.run);
        if let Ok(h) = tokio::runtime::Handle::try_current() {
            h.spawn(async move {
                let _ = k.end_chat(&o, r, true).await;
            });
        }
    }
}

fn refused(status: StatusCode, message: &str) -> Response {
    (status, axum::Json(json!({"error": {"message": message}}))).into_response()
}

async fn chat(
    State(r): State<Arc<Relay>>,
    Path(agent): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let k = r.kernel.clone();
    let Some(record) = k.directory.agent(&agent).filter(|a| a.runtime.is_some()) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    // The owner check comes before anything else.
    let sub = headers
        .get(USER_HEADER)
        .and_then(|v| v.to_str().ok())
        .and_then(|t| verify_user(t, &r.jwt_secret, k.now()));
    let owner_user = k.directory.user(&record.owner);
    if let Err(why) = chat_access(owner_user.as_ref(), sub.as_deref(), &k.people()) {
        k.audit_relay(&agent, None, &why, json!({})).await;
        return refused(StatusCode::FORBIDDEN, NOT_YOURS);
    }
    let Some(user) = owner_user else {
        return refused(StatusCode::FORBIDDEN, NOT_YOURS);
    };
    if serde_json::from_slice::<Value>(&body)
        .ok()
        .filter(Value::is_object)
        .is_none()
    {
        k.audit_relay(
            &agent,
            Some(&user.name),
            "not a JSON chat request",
            json!({}),
        )
        .await;
        return refused(StatusCode::BAD_REQUEST, "not a JSON chat request");
    }
    // An answer to an ask's card, sent signed in as the person: the
    // gateway's own business, never the agent's (threat model F6).
    let latest = latest_message(&body);
    if super::answers::is_answer(&latest) {
        let stream = serde_json::from_slice::<Value>(&body)
            .ok()
            .and_then(|v| v["stream"].as_bool())
            .unwrap_or(false);
        let owner = Owner(user.name.clone());
        let (said, card) = match k.answer_in_chat(&owner, &latest).await {
            Some(Ok(a)) => (
                a.said.to_string(),
                a.card.map(|c| c.address(&k.settings.cards_base)),
            ),
            Some(Err(e)) => (e.message, None),
            None => (super::answers::LAPSED.to_string(), None),
        };
        let card = card.filter(|_| !k.settings.cards_base.is_empty());
        return answer_reply(stream, &agent, &said, card);
    }
    // One chat of this agent at a time, and none beside its background run.
    let lock = r.turn_lock(&agent).lock_owned().await;
    let chat = stored_chat(headers.get(CHAT_HEADER).and_then(|v| v.to_str().ok()));
    let deadline = tokio::time::Instant::now() + r.wait_busy;
    let id = AgentId(agent.clone());
    let started = loop {
        match k.start_chat(&id, chat.as_deref()).await {
            Ok(s) => break s,
            Err(e) if e.status == 409 && tokio::time::Instant::now() < deadline => {
                // The agent's background run makes way for its chat; asked
                // again each time, as it may have started meanwhile
                // (specs/104 FR-001).
                k.make_way(&id);
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
            Err(e) => {
                let status =
                    StatusCode::from_u16(e.status).unwrap_or(StatusCode::SERVICE_UNAVAILABLE);
                return refused(status, &e.message);
            }
        }
    };
    let guard = EndGuard {
        kernel: k.clone(),
        owner: started.owner.clone(),
        run: started.run,
        done: false,
    };
    // The addresses the person wrote pass (specs/090 FR-003).
    links::note_person(&k, started.run, &body);
    let identity = sesh_core::identity::block(&record, &user, sesh_core::identity::Kind::Chat);
    // The time apart from the block, so the block reads the same all day
    // (specs/104 FR-007): the runtime opens the person's turn with it.
    let now = sesh_core::identity::now(k.now().max(0) as u64, k.settings.zone.as_deref());
    // Whether the person sent files or images, which never reach the
    // runtime: a hook may say what became of them.
    let attached = serde_json::from_slice::<Value>(&body)
        .map(|mut v| strip_attachments(&mut v) > 0)
        .unwrap_or(false);
    let context = k
        .before_turn(
            &started.owner,
            started.run,
            &latest_message(&body),
            attached,
        )
        .await;
    // What came of the agent's earlier asks, and the core's other news
    // since it last heard: the start took them and marked them told, so
    // this request is where the agent hears (specs/111).
    let told = super::effects::notices_block(&started.notices);
    let blocks: Vec<&str> = [identity.as_str(), now.as_str()]
        .into_iter()
        .chain(context.as_deref())
        .chain(told.as_deref())
        .collect();
    let Some(forward) = forwarded_body(&body, &blocks) else {
        guard.end(true).await;
        return refused(StatusCode::BAD_REQUEST, "not a JSON chat request");
    };
    let resp = match r
        .runtimes
        .chat(&agent, started.run, passed_on(&headers), forward)
        .await
    {
        Ok(resp) => resp,
        Err(_) => {
            guard.end(true).await;
            return refused(StatusCode::BAD_GATEWAY, "the agent isn't reachable");
        }
    };
    let status = StatusCode::from_u16(resp.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
    let ctype = resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("application/json")
        .to_string();
    if !status.is_success() {
        let b = super::outside::read(resp, 64 << 10)
            .await
            .unwrap_or_default();
        guard.end(true).await;
        return (status, axum::Json(reply::reduce_error(&b))).into_response();
    }
    if !ctype.starts_with("text/event-stream") {
        // A whole reply carries no events: its cards wait for nobody.
        let b = super::outside::read(resp, 2 << 20).await;
        let failed = b.is_err();
        let (out, kinds) = reply::reduce_json(&b.unwrap_or_default());
        // Its links checked before the run ends (specs/090).
        let out = links::whole(&k, &started.owner, &id, started.run, out).await;
        audit_dropped(&k, &agent, &user.name, &kinds).await;
        k.after_turn(&started.owner, started.run).await;
        guard.end(failed).await;
        drop(lock);
        return (status, axum::Json(out)).into_response();
    }
    let (tx, rx) = tokio::sync::mpsc::channel::<Result<Bytes, std::io::Error>>(64);
    let base = k.settings.cards_base.clone();
    tokio::spawn(async move {
        let _lock = lock;
        let owner = started.owner.clone();
        let run = started.run;
        let mut cards = Cards {
            kernel: k.clone(),
            owner: owner.clone(),
            agent: id.clone(),
            run,
            base,
            seen: vec![],
            frames: Frames::default(),
        };
        let mut up = resp.bytes_stream();
        let mut events = Events::default();
        // Its links checked as it streams (specs/090).
        let mut linked = links::Linked::new(k.clone(), owner.clone(), id.clone(), run);
        let mut dropped: Vec<reply::Kind> = vec![];
        let mut ended_turn = false;
        let mut failed = false;
        'stream: loop {
            let woken = k.delivered.notified();
            tokio::select! {
                () = woken => {
                    if let Some(e) = cards.refresh().await
                        && tx.send(Ok(Bytes::from(e))).await.is_err() { break 'stream; }
                }
                () = tokio::time::sleep(Duration::from_millis(500)) => {
                    if let Some(e) = cards.refresh().await
                        && tx.send(Ok(Bytes::from(e))).await.is_err() { break 'stream; }
                }
                chunk = up.next() => {
                    let Some(Ok(chunk)) = chunk else {
                        failed = chunk.is_some();
                        break 'stream;
                    };
                    for ev in events.push(&chunk) {
                        let (ev, kinds) = reply::reduce_event(&ev);
                        dropped.extend(kinds);
                        let Some(ev) = ev else { continue };
                        let end = reply::is_end(&ev) && !ended_turn;
                        let checked = linked.event(ev).await;
                        if end {
                            // What was held goes first, then the turn's
                            // end: its hooks, then every card, before the
                            // reply's end.
                            for e in &checked[..checked.len() - 1] {
                                if tx.send(Ok(Bytes::from(e.clone()))).await.is_err() { break 'stream; }
                            }
                            ended_turn = true;
                            k.after_turn(&owner, run).await;
                            if let Some(e) = cards.refresh().await
                                && tx.send(Ok(Bytes::from(e))).await.is_err() { break 'stream; }
                            if let Some(e) = checked.last()
                                && tx.send(Ok(Bytes::from(e.clone()))).await.is_err() { break 'stream; }
                        } else {
                            for e in checked {
                                if tx.send(Ok(Bytes::from(e))).await.is_err() { break 'stream; }
                            }
                        }
                        // The files handed over in the turn, after its end,
                        // as the chat app takes them (L-FIL-013).
                        if end
                            && let Some(e) = files_event(k.attachments(&owner, run).await)
                            && tx.send(Ok(Bytes::from(e))).await.is_err()
                        {
                            break 'stream;
                        }
                    }
                    // An event or a stream too long: nothing more is
                    // read, and the run has failed (#251).
                    if events.over() {
                        failed = true;
                        k.audit_relay(&id.0, Some(owner.as_str()), TOO_LONG, json!({})).await;
                        break 'stream;
                    }
                }
            }
        }
        let rest = events.rest();
        if !rest.is_empty() {
            let (ev, kinds) = reply::reduce_event(&rest);
            dropped.extend(kinds);
            if let Some(ev) = ev {
                for e in linked.event(ev).await {
                    let _ = tx.send(Ok(Bytes::from(e))).await;
                }
            }
        }
        // A reply that ended without `[DONE]`: what was held, checked.
        if let Some(e) = linked.flush().await {
            let _ = tx.send(Ok(Bytes::from(e))).await;
        }
        if !ended_turn {
            k.after_turn(&owner, run).await;
            if let Some(e) = cards.refresh().await {
                let _ = tx.send(Ok(Bytes::from(e))).await;
            }
            if let Some(e) = files_event(k.attachments(&owner, run).await) {
                let _ = tx.send(Ok(Bytes::from(e))).await;
            }
        }
        // The run ends, and what was dropped is audited, before the reply
        // does.
        audit_dropped(&k, &id.0, owner.as_str(), &dropped).await;
        guard.end(failed).await;
        drop(tx);
    });
    let stream = futures_util::stream::unfold(rx, |mut rx| async move {
        rx.recv().await.map(|item| (item, rx))
    });
    Response::builder()
        .status(status)
        .header("content-type", ctype)
        .header("cache-control", "no-cache")
        .body(Body::from_stream(stream))
        .unwrap_or_else(|_| StatusCode::BAD_GATEWAY.into_response())
}

/// The event that shows a reply's handed-over files, all of them at once:
/// the chat app's own file items, only the core's. None for none.
pub fn files_event(items: Vec<Value>) -> Option<Vec<u8>> {
    if items.is_empty() {
        return None;
    }
    let ev = json!({"event": {"type": "files", "data": {"files": items}}});
    Some(format!("data: {ev}\n\n").into_bytes())
}

/// One row per kind dropped from a reply, with its count; no content.
async fn audit_dropped(k: &Kernel, agent: &str, owner: &str, kinds: &[reply::Kind]) {
    let mut counts: BTreeMap<String, u64> = BTreeMap::new();
    for kind in kinds {
        *counts.entry(kind.name()).or_default() += 1;
    }
    for (kind, n) in counts {
        k.audit_relay(
            agent,
            Some(owner),
            DROPPED,
            json!({"kind": kind, "count": n}),
        )
        .await;
    }
}

/// A chat's cards: the run's deliveries, each given its address once.
struct Cards {
    kernel: Arc<Kernel>,
    owner: Owner,
    agent: AgentId,
    run: RunId,
    base: String,
    seen: Vec<Delivery>,
    frames: Frames,
}

impl Cards {
    /// Adds the run's new deliveries that are cards; the event that shows
    /// them all, if any was added.
    async fn refresh(&mut self) -> Option<Vec<u8>> {
        for d in self.kernel.deliveries(&self.owner, self.run).await {
            if self.seen.contains(&d) {
                continue;
            }
            self.seen.push(d.clone());
            if self.base.is_empty() {
                continue;
            }
            if let Some(link) = self
                .kernel
                .card_address(&self.owner, Some(&self.agent), &d)
                .await
            {
                self.frames.add(link.address(&self.base));
            }
        }
        self.frames.event()
    }
}

#[cfg(test)]
mod tests;

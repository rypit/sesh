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
//! - **A chat is a run, and its turn is the turn's.** The relay starts
//!   the run ([`Kernel::chat`]) once the person is checked, and hands
//!   the turn to `runs::turn` (specs/114, ADR 0109): what the gateway
//!   says first, asking the runtime, reducing and checking its reply,
//!   the steps after it and the run's end, however it ends. A chat has
//!   its agent to itself: it starts when the agent has no run in
//!   progress, and while it waits the agent's background runs give way
//!   (`runs::slot`, specs/117, ADR 0111). The relay keeps no lock of its
//!   own: the chat's run in progress is what keeps the next chat out.
//! - **An answer to an ask's card** (`core/answers.rs`, threat model F6):
//!   a message carrying one is the person's, signed in, and is answered
//!   by the gateway's own fixed words; it starts no run and never reaches
//!   the runtime, nor does it in a later turn's history ([`strip_answers`]).
//! - **What the relay takes out of the chat app's request** ([`cleaned`]):
//!   Open WebUI's tools ([`TOOL_FIELDS`]), every file or image part, every
//!   message's cards (their addresses carry secrets), every answer to an
//!   ask's card. Only the key, the body's type and what it accepts are
//!   passed on as headers.
//! - **What the relay adds to the reply**: the run's deliveries as cards,
//!   each `embeds` event carrying all of the reply's cards so far, in
//!   order ([`Frames`]), sent when the relay is woken for a delivery
//!   while the reply streams (and looked for every
//!   `Settings::look_again` as a guard), and once more when the turn's
//!   steps have run, before the
//!   reply's end; never text the gateway wrote beside a card. The files
//!   the run handed over follow the end, in one `files` event of the chat
//!   app's own items ([`files_event`], `Kernel::attachments`). A reply the
//!   runtime gave whole is answered whole.

use super::audit::{Entry, Outcome as Logged, Who};
use super::cx::{AgentId, Owner, RunId};
use super::effects::Delivery;
use super::kernel::Kernel;
use super::runs::turn::{self, Asked, Piece, Turns};
use super::seams::runtime::{Failed, Runtimes};
use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use base64::Engine;
use hmac::{Hmac, KeyInit, Mac};
use serde_json::{Value, json};
use sesh_core::User;
use sha2::Sha256;
use std::sync::Arc;
use std::time::Duration;

/// The header Open WebUI signs its user into.
pub const USER_HEADER: &str = "x-openwebui-user-jwt";
/// The header Open WebUI names its chat in: only ever a hint.
pub const CHAT_HEADER: &str = "x-openwebui-chat-id";

/// What the relay says to a chat it refuses.
pub const NOT_YOURS: &str = "this agent belongs to someone else";

/// Request fields Open WebUI offers its own tools in: removed.
pub const TOOL_FIELDS: [&str; 5] = [
    "tools",
    "tool_choice",
    "functions",
    "function_call",
    "parallel_tool_calls",
];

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

/// The chat app's request as the relay hands it to the turn: no Open
/// WebUI tools, no files, no cards, no answer to an ask's card; and
/// whether files or images were taken out. `None` when the body isn't a
/// JSON object. What the gateway says first is the turn's to add
/// (`runs::turn`).
pub fn cleaned(body: &[u8]) -> Option<(Value, bool)> {
    cleaned_marked(body).map(|(v, attached, _)| (v, attached))
}

/// [`cleaned`], with what was taken out of each remaining message (a
/// card's feature, a file's name) read before it went, in the order of
/// the cleaned messages (specs/122 contracts/said.md).
pub fn cleaned_marked(body: &[u8]) -> Option<(Value, bool, Vec<Vec<crate::declare::Mark>>)> {
    let mut v: Value = serde_json::from_slice(body).ok()?;
    let obj = v.as_object_mut()?;
    for f in TOOL_FIELDS {
        obj.remove(f);
    }
    strip_answers(&mut v);
    let marks = turn::said::marks(&v);
    let attached = strip_attachments(&mut v) > 0;
    Some((v, attached, marks))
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
        if x["role"] == "user" && super::answers::is_answer(&turn::request::text_of(&x)) {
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
    serde_json::from_slice(body)
        .map(|v| turn::request::latest(&v))
        .unwrap_or_default()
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
    /// The runtimes' model lists.
    pub runtimes: Arc<Runtimes>,
    /// Where a chat's turn is made.
    turns: Turns,
    /// The secret Open WebUI signs its user header with; empty refuses
    /// every chat.
    pub jwt_secret: String,
    /// How long a chat waits for the agent's background runs to end.
    pub wait_busy: Duration,
}

impl Relay {
    pub fn new(kernel: Arc<Kernel>, runtimes: Arc<Runtimes>, jwt_secret: String) -> Relay {
        let wait_busy = Duration::from_secs(kernel.settings.run_secs + 5);
        Relay {
            turns: Turns::new(kernel.clone(), runtimes.clone()),
            kernel,
            runtimes,
            jwt_secret,
            wait_busy,
        }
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
        self.audit.note(&e).await;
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
    // The request as it may reach a runtime: cleaned here, before
    // anything is started.
    let Some((clean, attached, marks)) = cleaned_marked(&body) else {
        k.audit_relay(
            &agent,
            Some(&user.name),
            "not a JSON chat request",
            json!({}),
        )
        .await;
        return refused(StatusCode::BAD_REQUEST, "not a JSON chat request");
    };
    // An answer to an ask's card, sent signed in as the person: the
    // gateway's own business, never the agent's (threat model F6).
    let latest = latest_message(&body);
    if super::answers::is_answer(&latest) {
        let stream = clean["stream"].as_bool().unwrap_or(false);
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
    // The agent's place (`runs::slot`): the chat starts when its agent
    // has no run in progress, and while it waits the agent's background
    // runs give way. A person who leaves while it waits waits no more.
    let chat = stored_chat(headers.get(CHAT_HEADER).and_then(|v| v.to_str().ok()));
    let id = AgentId(agent.clone());
    let started = match k.chat(&id, chat.as_deref(), r.wait_busy).await {
        Ok(s) => s,
        Err(e) => {
            let status = StatusCode::from_u16(e.status).unwrap_or(StatusCode::SERVICE_UNAVAILABLE);
            return refused(status, &e.message);
        }
    };
    // The turn: what the gateway says first, the runtime asked, its
    // reply checked, the steps after it and the run's end (`runs::turn`).
    // It is begun in a task of its own, so a person who leaves meanwhile
    // leaves no run in progress: a turn that was begun ends its run when
    // it is dropped, and one that could not begin ends it here.
    let asked = Asked::Chat {
        body: clean,
        passed: passed_on(&headers),
        attached,
        marks,
    };
    let begun = {
        let (r, k) = (r.clone(), k.clone());
        let (row, owner, run) = (started.row.clone(), started.owner.clone(), started.run);
        tokio::spawn(async move {
            match r.turns.begin(&row, asked).await {
                Ok(turn) => Some(turn),
                Err(_) => {
                    let _ = k.end_chat(&owner, run, true).await;
                    None
                }
            }
        })
    };
    let Ok(Some(mut turn)) = begun.await else {
        return refused(StatusCode::FORBIDDEN, "agent no longer exists");
    };
    if let Err(failed) = turn.ask().await {
        // The run ends, failed, after the steps every turn ends with.
        turn.end().await;
        return match failed {
            Failed::Refused { status, message } => (
                StatusCode::from_u16(status).unwrap_or(StatusCode::BAD_GATEWAY),
                axum::Json(json!({"error": {"message": message}})),
            )
                .into_response(),
            _ => refused(StatusCode::BAD_GATEWAY, "the agent isn't reachable"),
        };
    }
    if !turn.streamed() {
        // A whole reply carries no events: its cards wait for nobody.
        let mut whole = Whole::default();
        while let Some(p) = turn.next().await {
            if let Piece::Said(chunk) = p {
                whole.add(chunk);
            }
        }
        turn.end().await;
        return (StatusCode::OK, axum::Json(whole.reply())).into_response();
    }
    // The turn's pieces come from a task of its own, which ends the run
    // when they are over or nobody listens: the cards' refresh below
    // never waits on the runtime, and a piece is never half taken.
    let (said, mut pieces) = tokio::sync::mpsc::channel::<Piece>(1);
    tokio::spawn(async move {
        while let Some(p) = turn.next().await {
            if said.send(p).await.is_err() {
                break;
            }
        }
        // The run ends before the reply does.
        turn.end().await;
    });
    let (tx, rx) = tokio::sync::mpsc::channel::<Result<Bytes, std::io::Error>>(64);
    let base = k.settings.cards_base.clone();
    tokio::spawn(async move {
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
        // Whether the files handed over in the turn went: once, after
        // the reply's end, as the chat app takes them (L-FIL-013).
        let mut files = false;
        // Woken when a run gains a delivery (specs/117 FR-022): armed
        // before the cards are read, and again each time it fires, so a
        // card delivered between a read and the next wait still wakes
        // this. The slow look beside it is only a guard.
        let look = k.settings.look_again;
        let mut woken = Box::pin(k.delivered.notified());
        woken.as_mut().enable();
        'stream: loop {
            let piece = tokio::select! {
                () = &mut woken => None,
                () = tokio::time::sleep(look) => None,
                p = pieces.recv() => match p {
                    Some(p) => Some(p),
                    None => break 'stream,
                },
            };
            if piece.is_none() {
                woken = Box::pin(k.delivered.notified());
                woken.as_mut().enable();
            }
            let mut out: Vec<Vec<u8>> = vec![];
            match piece {
                // A card delivered meanwhile, or nothing new.
                None => out.extend(cards.refresh().await),
                Some(Piece::Said(chunk)) => out.push(format!("data: {chunk}\n\n").into_bytes()),
                Some(Piece::Quiet(comment)) => out.push(format!("{comment}\n\n").into_bytes()),
                // The turn's end: its hooks have run, so every card goes
                // before the reply's end.
                Some(Piece::Turned) => out.extend(cards.refresh().await),
                Some(Piece::Done) => {
                    out.push(b"data: [DONE]\n\n".to_vec());
                    files = true;
                    out.extend(files_event(k.attachments(&owner, run).await));
                }
            }
            for e in out {
                if tx.send(Ok(Bytes::from(e))).await.is_err() {
                    break 'stream;
                }
            }
        }
        // A reply that ended without `[DONE]`.
        if !files && let Some(e) = files_event(k.attachments(&owner, run).await) {
            let _ = tx.send(Ok(Bytes::from(e))).await;
        }
        // The pieces are over once the turn's task has ended the run,
        // so the run ends before the reply does.
        drop(tx);
    });
    let stream = futures_util::stream::unfold(rx, |mut rx| async move {
        rx.recv().await.map(|item| (item, rx))
    });
    Response::builder()
        .status(StatusCode::OK)
        .header("content-type", "text/event-stream")
        .header("cache-control", "no-cache")
        .body(Body::from_stream(stream))
        .unwrap_or_else(|_| StatusCode::BAD_GATEWAY.into_response())
}

/// A reply the runtime gave whole, put back together from the turn's
/// pieces: the first carries the reply (each choice's message as its
/// `delta`); a later one only adds text the link check had held.
#[derive(Default)]
struct Whole(Option<Value>);

impl Whole {
    fn add(&mut self, chunk: Value) {
        let Some(reply) = &mut self.0 else {
            self.0 = Some(chunk);
            return;
        };
        for c in chunk["choices"].as_array().into_iter().flatten() {
            let Some(mine) = reply["choices"]
                .as_array_mut()
                .into_iter()
                .flatten()
                .find(|m| m["index"] == c["index"])
            else {
                continue;
            };
            for (field, more) in c["delta"].as_object().into_iter().flatten() {
                if let Some(more) = more.as_str() {
                    let had = mine["delta"][field].as_str().unwrap_or("");
                    mine["delta"][field] = json!(format!("{had}{more}"));
                }
            }
        }
    }

    /// The reply as a chat completion; one with no choice for none.
    fn reply(self) -> Value {
        let Some(mut reply) = self.0 else {
            return json!({"object": "chat.completion", "choices": []});
        };
        for c in reply["choices"].as_array_mut().into_iter().flatten() {
            if let Some(c) = c.as_object_mut()
                && let Some(d) = c.remove("delta")
            {
                c.insert("message".into(), d);
            }
        }
        reply
    }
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

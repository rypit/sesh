//! A person's chats and a reply's events (contracts/app-api.md §4, §5).

use super::{Relay, field, json_body, refused, who};
use crate::chats::parts::{Message, Who};
use crate::cx::{AgentId, Owner, Refusal, RunId};
use crate::effects::Delivery;
use crate::kernel::Kernel;
use crate::runs::turn::{Asked, Piece};
use axum::body::{Body, Bytes};
use axum::extract::{Path, Query, Request, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};
use std::sync::Arc;

/// The most characters of a message the person sends.
pub const MESSAGE_MAX: usize = 32_000;
/// The most files one message carries.
pub const FILES_MAX: usize = 10;

fn chat_refused(e: Refusal) -> Response {
    match e {
        Refusal::NotFound => refused(StatusCode::NOT_FOUND, "not_found"),
        Refusal::Conflict(_) => refused(StatusCode::CONFLICT, "main"),
        Refusal::Invalid(_) => refused(StatusCode::BAD_REQUEST, "invalid"),
        _ => refused(StatusCode::SERVICE_UNAVAILABLE, "unavailable"),
    }
}

#[derive(serde::Deserialize, Default)]
pub(super) struct ListQuery {
    agent: Option<String>,
    q: Option<String>,
}

/// `GET /api/chats?agent=&q=`: main chats first, then the newest; the
/// owner's only. `q` matches names here and words through the library.
pub(super) async fn list(
    State(r): State<Arc<Relay>>,
    Query(q): Query<ListQuery>,
    req: Request,
) -> Response {
    let Some(s) = who(&req) else {
        return refused(StatusCode::FORBIDDEN, "signin");
    };
    let k = &r.kernel;
    let mut all = match k.chats(&s.owner).await {
        Ok(c) => c,
        Err(e) => return chat_refused(e),
    };
    if let Some(a) = q.agent.as_deref().filter(|a| !a.is_empty()) {
        all.retain(|c| c.agent == a);
    }
    if let Some(words) = q.q.as_deref().map(str::trim).filter(|w| !w.is_empty()) {
        let words: String = words.chars().take(200).collect();
        let found = k.chats_with(&s.owner, &words).await;
        let lower = words.to_lowercase();
        all.retain(|c| c.name.to_lowercase().contains(&lower) || found.contains(&c.id));
    }
    axum::Json(json!(all)).into_response()
}

/// `POST /api/chats` `{agent}`: a new chat with one of the owner's
/// agents.
pub(super) async fn make(State(r): State<Arc<Relay>>, req: Request) -> Response {
    let Some(s) = who(&req) else {
        return refused(StatusCode::FORBIDDEN, "signin");
    };
    let Some(b) = json_body(req).await else {
        return refused(StatusCode::BAD_REQUEST, "body");
    };
    let Some(agent) = field(&b, "agent", 64) else {
        return refused(StatusCode::BAD_REQUEST, "body");
    };
    match r
        .kernel
        .new_chat(&s.owner, &AgentId(agent.into()), false)
        .await
    {
        Ok(c) => (StatusCode::CREATED, axum::Json(json!({"id": c.id}))).into_response(),
        Err(e) => chat_refused(e),
    }
}

/// One message as the page reads it.
async fn message_json(
    k: &Kernel,
    owner: &Owner,
    agent: &AgentId,
    n: usize,
    m: &Message,
    run: Option<RunId>,
) -> Value {
    let tz = jiff::tz::TimeZone::get(&k.zone_of(owner).await).unwrap_or(jiff::tz::TimeZone::UTC);
    let (cards, files) = match run {
        Some(run) => (
            cards_of(k, owner, agent, run).await,
            k.attachments(owner, run).await,
        ),
        None => (vec![], vec![]),
    };
    let (who, from) = match &m.who {
        Who::Person => ("person", Value::Null),
        Who::Agent(_) => ("agent", Value::Null),
        Who::Post(called) => ("post", json!(called)),
    };
    json!({
        "n": n,
        "who": who,
        "from": from,
        "at": crate::chats::moment(&m.at, &tz),
        "text": m.text,
        "cards": cards,
        "files": files.iter().map(file_json).collect::<Vec<_>>(),
    })
}

/// A file item as the page shows it.
fn file_json(f: &Value) -> Value {
    f.clone()
}

/// A run's cards, each addressed afresh for the page.
async fn cards_of(k: &Kernel, owner: &Owner, agent: &AgentId, run: RunId) -> Vec<Value> {
    let mut out = vec![];
    if k.settings.cards_base.is_empty() {
        return out;
    }
    for d in k.deliveries(owner, run).await {
        if let Some(c) = card_json(k, owner, agent, &d).await {
            out.push(c);
        }
    }
    out
}

/// A delivery that is a card, as the page frames it: its grant's id and
/// its address (the secret in the fragment).
async fn card_json(k: &Kernel, owner: &Owner, agent: &AgentId, d: &Delivery) -> Option<Value> {
    let link = k.card_address(owner, Some(agent), d).await?;
    let id = link.path.rsplit('/').next().unwrap_or("").to_string();
    Some(json!({"id": id, "address": link.address(&k.settings.cards_base)}))
}

/// `GET /api/chats/{id}`.
pub(super) async fn open(
    State(r): State<Arc<Relay>>,
    Path(id): Path<String>,
    req: Request,
) -> Response {
    let Some(s) = who(&req) else {
        return refused(StatusCode::FORBIDDEN, "signin");
    };
    let k = &r.kernel;
    let (info, msgs) = match k.open_chat(&s.owner, &id).await {
        Ok(Some(c)) => c,
        Ok(None) => return refused(StatusCode::NOT_FOUND, "not_found"),
        Err(e) => return chat_refused(e),
    };
    let runs = k.chat_runs(&s.owner, &id).await;
    let sent = k.chat_files(&s.owner, &id).await;
    let agent = AgentId(info.agent.clone());
    let mut messages = Vec::with_capacity(msgs.len());
    for (i, m) in msgs.iter().enumerate() {
        let run = runs.iter().find(|(n, _)| *n == i + 1).map(|(_, r)| *r);
        let mut v = message_json(k, &s.owner, &agent, i + 1, m, run).await;
        for (_, f) in sent.iter().filter(|(n, _)| *n == i + 1) {
            if let Ok(Some(f)) = k.sent_find(&s.owner, f).await
                && let Some(a) = v["files"].as_array_mut()
            {
                a.push(crate::refs::file_item(&f));
            }
        }
        messages.push(v);
    }
    axum::Json(json!({
        "id": info.id,
        "agent": info.agent,
        "name": info.name,
        "main": info.main,
        "messages": messages,
    }))
    .into_response()
}

/// `PATCH /api/chats/{id}` `{name}`.
pub(super) async fn rename(
    State(r): State<Arc<Relay>>,
    Path(id): Path<String>,
    req: Request,
) -> Response {
    let Some(s) = who(&req) else {
        return refused(StatusCode::FORBIDDEN, "signin");
    };
    let Some(b) = json_body(req).await else {
        return refused(StatusCode::BAD_REQUEST, "body");
    };
    let Some(name) = field(&b, "name", 400).filter(|n| !n.trim().is_empty()) else {
        return refused(StatusCode::BAD_REQUEST, "body");
    };
    match r.kernel.rename_chat(&s.owner, &id, name).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => chat_refused(e),
    }
}

/// `DELETE /api/chats/{id}`: 409 for a main chat.
pub(super) async fn delete(
    State(r): State<Arc<Relay>>,
    Path(id): Path<String>,
    req: Request,
) -> Response {
    let Some(s) = who(&req) else {
        return refused(StatusCode::FORBIDDEN, "signin");
    };
    match r.kernel.delete_chat(&s.owner, &id).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => chat_refused(e),
    }
}

/// `POST /api/chats/{id}/stop`: the reply ends; what was said stays.
pub(super) async fn stop(
    State(r): State<Arc<Relay>>,
    Path(id): Path<String>,
    req: Request,
) -> Response {
    let Some(s) = who(&req) else {
        return refused(StatusCode::FORBIDDEN, "signin");
    };
    let tx = r
        .running
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .get(&(s.owner.0.clone(), id))
        .cloned();
    match tx {
        Some(tx) => {
            let _ = tx.send(true);
            StatusCode::NO_CONTENT.into_response()
        }
        None => refused(StatusCode::NOT_FOUND, "not_found"),
    }
}

/// The request the runtime is asked: the chat's messages, the person's
/// as `user`, the agent's and the core's posts as `assistant`.
fn body_of(agent: &str, msgs: &[Message]) -> Value {
    let messages: Vec<Value> = msgs
        .iter()
        .map(|m| {
            let role = if m.who == Who::Person {
                "user"
            } else {
                "assistant"
            };
            json!({"role": role, "content": m.text})
        })
        .collect();
    json!({"model": agent, "stream": true, "messages": messages})
}

/// One server-sent event.
fn sse(name: &str, data: Value) -> Bytes {
    Bytes::from(format!("event: {name}\ndata: {data}\n\n"))
}

/// The text and thinking of a checked chunk, choice 0.
fn pieces_of(v: &Value) -> (String, String) {
    let mut text = String::new();
    let mut thinking = String::new();
    for c in v["choices"].as_array().into_iter().flatten() {
        if c["index"].as_i64().unwrap_or(0) != 0 {
            continue;
        }
        text.push_str(c["delta"]["content"].as_str().unwrap_or(""));
        thinking.push_str(c["delta"]["reasoning_content"].as_str().unwrap_or(""));
    }
    (text, thinking)
}

/// `POST /api/chats/{id}/messages` `{text, files}`: the person's message
/// written to the chat, the turn, its reply as events (§5).
pub(super) async fn send(
    State(r): State<Arc<Relay>>,
    Path(id): Path<String>,
    req: Request,
) -> Response {
    let Some(s) = who(&req) else {
        return refused(StatusCode::FORBIDDEN, "signin");
    };
    let Some(b) = json_body(req).await else {
        return refused(StatusCode::BAD_REQUEST, "body");
    };
    let text: String = b["text"]
        .as_str()
        .unwrap_or("")
        .chars()
        .take(MESSAGE_MAX)
        .collect();
    if text.trim().is_empty() {
        return refused(StatusCode::BAD_REQUEST, "empty");
    }
    let k = r.kernel.clone();
    let owner = s.owner.clone();
    // The files sent with it: each the owner's, or the chat is no one's.
    let ids: Vec<&str> = b["files"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    if ids.len() > FILES_MAX {
        return refused(StatusCode::BAD_REQUEST, "files");
    }
    let mut marks = vec![];
    let mut sent = vec![];
    for f in &ids {
        match k.sent_find(&owner, f).await {
            Ok(Some(s)) => {
                marks.push(crate::declare::Mark::File(Some(s.name)));
                sent.push(s.id);
            }
            Ok(None) => return refused(StatusCode::NOT_FOUND, "not_found"),
            Err(_) => return refused(StatusCode::SERVICE_UNAVAILABLE, "unavailable"),
        }
    }
    let info = match k.open_chat(&owner, &id).await {
        Ok(Some((info, _))) => info,
        Ok(None) => return refused(StatusCode::NOT_FOUND, "not_found"),
        Err(e) => return chat_refused(e),
    };
    let agent = AgentId(info.agent.clone());
    let Some(record) = k.directory.agent(&agent.0).filter(|a| a.owner == owner.0) else {
        return refused(StatusCode::NOT_FOUND, "not_found");
    };
    if record.runtime.is_none() {
        return refused(StatusCode::CONFLICT, "no_runtime");
    }
    // A chat has its agent to itself: one turn at a time.
    if k.chat_going(&owner, &agent).await {
        return refused(StatusCode::CONFLICT, "busy");
    }
    let started = match k.chat(&agent, Some(&id), r.wait_busy).await {
        Ok(st) => st,
        Err(e) if e.status == 409 => return refused(StatusCode::CONFLICT, "busy"),
        Err(_) => return refused(StatusCode::SERVICE_UNAVAILABLE, "unavailable"),
    };
    // The person's message first, so it stays whatever comes of the turn.
    let attached = !marks.is_empty();
    let said = Message {
        who: Who::Person,
        at: String::new(),
        text,
        marks,
    };
    let mine = match k.chat_add(&owner, &id, vec![said], None).await {
        Ok(n) => n,
        Err(e) => {
            let _ = k.end_chat(&owner, started.run, true).await;
            return chat_refused(e);
        }
    };
    k.chat_attach(&owner, &id, mine, &sent).await;
    let msgs = match k.open_chat(&owner, &id).await {
        Ok(Some((_, m))) => m,
        _ => {
            let _ = k.end_chat(&owner, started.run, true).await;
            return refused(StatusCode::SERVICE_UNAVAILABLE, "unavailable");
        }
    };
    let asked = Asked::Chat {
        body: body_of(&agent.0, &msgs),
        chat: Some(id.clone()),
        attached,
    };
    // The turn is begun in a task of its own: a person who leaves
    // meanwhile leaves no run in progress.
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
        return refused(StatusCode::NOT_FOUND, "not_found");
    };
    let (stop_tx, mut stop_rx) = tokio::sync::watch::channel(false);
    let key = (owner.0.clone(), id.clone());
    r.running
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .insert(key.clone(), stop_tx);
    let run = started.run;
    // The turn's pieces come from a task of its own, which runs the turn
    // to its end whether or not anyone listens (what it says is written
    // to the chat) and is the only one to read it: a piece is never half
    // taken. Only a stop cuts a read short, and the runtime is read no
    // further then.
    let (ptx, mut prx) = tokio::sync::mpsc::channel::<Piece>(1);
    let pump = tokio::spawn(async move {
        let asked = turn.ask().await;
        if asked.is_ok() {
            loop {
                let p = tokio::select! {
                    biased;
                    r = stop_rx.changed(), if !turn.stopped() => {
                        if r.is_ok() && *stop_rx.borrow() {
                            turn.stop();
                        }
                        continue;
                    }
                    p = turn.next() => p,
                };
                let Some(p) = p else { break };
                // Nobody listening: the turn still ends as it would.
                let _ = ptx.send(p).await;
            }
        }
        let how = if turn.stopped() {
            "stopped"
        } else if asked.is_err() || turn.failed() {
            "failed"
        } else {
            "done"
        };
        turn.close().await;
        let n = turn.written();
        turn.end().await;
        (how, n)
    });
    let (tx, rx) = tokio::sync::mpsc::channel::<Result<Bytes, std::io::Error>>(64);
    let relay = r.clone();
    tokio::spawn(async move {
        let send = |b: Bytes| {
            let tx = tx.clone();
            async move {
                let _ = tx.send(Ok(b)).await;
            }
        };
        send(sse("started", json!({"n": mine}))).await;
        let mut seen: Vec<Delivery> = vec![];
        let look = k.settings.look_again;
        let mut woken = Box::pin(k.delivered.notified());
        woken.as_mut().enable();
        loop {
            let piece = tokio::select! {
                () = &mut woken => {
                    woken = Box::pin(k.delivered.notified());
                    woken.as_mut().enable();
                    None
                }
                () = tokio::time::sleep(look) => None,
                p = prx.recv() => match p {
                    Some(p) => Some(p),
                    None => break,
                },
            };
            match piece {
                Some(Piece::Said(v)) => {
                    let (t, th) = pieces_of(&v);
                    if !th.is_empty() {
                        send(sse("thinking", json!({"text": th}))).await;
                    }
                    if !t.is_empty() {
                        send(sse("text", json!({"text": t}))).await;
                    }
                }
                Some(Piece::Quiet(_)) => send(Bytes::from_static(b": keep-alive\n\n")).await,
                Some(Piece::Turned) | Some(Piece::Done) | None => {}
            }
            // Cards delivered meanwhile, each once.
            if k.settings.cards_base.is_empty() {
                continue;
            }
            for d in k.deliveries(&owner, run).await {
                if seen.contains(&d) {
                    continue;
                }
                seen.push(d.clone());
                if let Some(c) = card_json(&k, &owner, &agent, &d).await {
                    send(sse("card", c)).await;
                }
            }
        }
        let (how, n) = pump.await.unwrap_or(("failed", None));
        if !k.settings.cards_base.is_empty() {
            for d in k.deliveries(&owner, run).await {
                if !seen.contains(&d)
                    && let Some(c) = card_json(&k, &owner, &agent, &d).await
                {
                    seen.push(d);
                    send(sse("card", c)).await;
                }
            }
        }
        for f in k.attachments(&owner, run).await {
            send(sse("file", file_json(&f))).await;
        }
        relay
            .running
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(&key);
        send(sse("ended", json!({"how": how, "n": n.unwrap_or(mine)}))).await;
    });
    let stream = futures_util::stream::unfold(rx, |mut rx| async move {
        rx.recv().await.map(|item| (item, rx))
    });
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/event-stream")
        .header(header::CACHE_CONTROL, "no-cache")
        .body(Body::from_stream(stream))
        .unwrap_or_else(|_| StatusCode::BAD_GATEWAY.into_response())
}

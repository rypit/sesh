//! A small Open WebUI for tests: each person's key, their chats as trees,
//! and Open WebUI's answers (401 for a chat that isn't the key's person's
//! or doesn't exist).

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[derive(Default, Clone)]
pub struct Chat {
    pub user: String,
    pub title: String,
    pub pinned: bool,
    pub current: Option<String>,
    pub messages: Map<String, Value>,
}

#[derive(Default)]
pub struct State_ {
    /// key -> person.
    pub keys: HashMap<String, String>,
    pub chats: HashMap<String, Chat>,
    /// Pin requests made.
    pub pins: u32,
    /// A message the person sends while the next update lands: (chat, text).
    pub person_next: Option<(String, String)>,
    pub n: u32,
}

pub type St = Arc<Mutex<State_>>;

impl State_ {
    /// The chat's messages from its first to its newest, by content.
    pub fn thread(&self, chat: &str) -> Vec<(String, String)> {
        let Some(c) = self.chats.get(chat) else {
            return vec![];
        };
        let mut out = vec![];
        let mut at = c.current.clone();
        while let Some(id) = at {
            let m = &c.messages[&id];
            out.push((
                m["role"].as_str().unwrap_or("").to_string(),
                m["content"].as_str().unwrap_or("").to_string(),
            ));
            at = m["parentId"].as_str().map(str::to_string);
        }
        out.reverse();
        out
    }

    /// The newest message of a chat.
    pub fn last(&self, chat: &str) -> Value {
        let c = &self.chats[chat];
        c.messages[c.current.as_deref().unwrap()].clone()
    }

    /// Makes a chat of `user`'s with one message of theirs.
    pub fn new_chat(&mut self, user: &str, id: &str) {
        let mut messages = Map::new();
        messages.insert(
            "m0".into(),
            json!({"id": "m0", "parentId": null, "childrenIds": [], "role": "user", "content": "hello"}),
        );
        self.chats.insert(
            id.into(),
            Chat {
                user: user.into(),
                title: "chat".into(),
                pinned: false,
                current: Some("m0".into()),
                messages,
            },
        );
    }
}

fn who(s: &State_, h: &HeaderMap) -> Option<String> {
    let k = h
        .get("authorization")?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")?;
    s.keys.get(k).cloned()
}

fn no() -> Response {
    (StatusCode::UNAUTHORIZED, Json(json!({"detail": "no"}))).into_response()
}

pub async fn serve(st: St) -> String {
    let app = Router::new()
        .route(
            "/api/v1/chats/pinned",
            get(|State(st): State<St>, h: HeaderMap| async move {
                let s = st.lock().unwrap();
                match who(&s, &h) {
                    Some(_) => Json(json!([])).into_response(),
                    None => no(),
                }
            }),
        )
        .route(
            "/api/v1/chats/new",
            post(|State(st): State<St>, h: HeaderMap, Json(b): Json<Value>| async move {
                let mut s = st.lock().unwrap();
                let Some(user) = who(&s, &h) else { return no() };
                s.n += 1;
                let id = format!("chat-{}", s.n);
                let h = &b["chat"]["history"];
                let c = Chat {
                    user,
                    title: b["chat"]["title"].as_str().unwrap_or("").into(),
                    pinned: false,
                    current: h["currentId"].as_str().map(str::to_string),
                    messages: h["messages"].as_object().cloned().unwrap_or_default(),
                };
                s.chats.insert(id.clone(), c);
                Json(json!({"id": id})).into_response()
            }),
        )
        .route(
            "/api/v1/chats/{id}",
            get(|State(st): State<St>, h: HeaderMap, Path(id): Path<String>| async move {
                let s = st.lock().unwrap();
                let Some(user) = who(&s, &h) else { return no() };
                match s.chats.get(&id) {
                    Some(c) if c.user == user => Json(json!({"id": id, "chat": {"history": {
                        "currentId": c.current, "messages": c.messages}}}))
                    .into_response(),
                    _ => no(),
                }
            })
            .post(
                |State(st): State<St>, h: HeaderMap, Path(id): Path<String>, Json(b): Json<Value>| async move {
                    let mut s = st.lock().unwrap();
                    let Some(user) = who(&s, &h) else { return no() };
                    let racing = s.person_next.take();
                    let Some(c) = s.chats.get_mut(&id).filter(|c| c.user == user) else {
                        return no();
                    };
                    let old = c.current.clone();
                    let h = &b["chat"]["history"];
                    for (k, v) in h["messages"].as_object().cloned().unwrap_or_default() {
                        c.messages.insert(k, v);
                    }
                    if let Some(cur) = h["currentId"].as_str() {
                        c.current = Some(cur.into());
                    }
                    if let Some((chat, text)) = racing {
                        if chat == id {
                            let mid = "person-meanwhile".to_string();
                            if let Some(p) = old.as_deref().and_then(|p| c.messages.get_mut(p)) {
                                let mut kids = p["childrenIds"].as_array().cloned().unwrap_or_default();
                                kids.push(json!(mid));
                                p["childrenIds"] = json!(kids);
                            }
                            c.messages.insert(
                                mid.clone(),
                                json!({"id": mid, "parentId": old, "childrenIds": [], "role": "user", "content": text}),
                            );
                        } else {
                            s.person_next = Some((chat, text));
                        }
                    }
                    Json(json!({"id": id})).into_response()
                },
            ),
        )
        .route(
            "/api/v1/chats/{id}/pinned",
            get(|State(st): State<St>, h: HeaderMap, Path(id): Path<String>| async move {
                let s = st.lock().unwrap();
                let Some(user) = who(&s, &h) else { return no() };
                match s.chats.get(&id) {
                    Some(c) if c.user == user => Json(json!(c.pinned)).into_response(),
                    _ => no(),
                }
            }),
        )
        .route(
            "/api/v1/chats/{id}/pin",
            post(|State(st): State<St>, h: HeaderMap, Path(id): Path<String>| async move {
                let mut s = st.lock().unwrap();
                let Some(user) = who(&s, &h) else { return no() };
                s.pins += 1;
                match s.chats.get_mut(&id) {
                    Some(c) if c.user == user => {
                        c.pinned = !c.pinned;
                        Json(json!({})).into_response()
                    }
                    _ => no(),
                }
            }),
        )
        .with_state(st);
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await });
    base
}

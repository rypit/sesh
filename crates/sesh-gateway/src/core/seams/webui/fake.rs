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
    /// Each person's files, by Open WebUI's id.
    pub files: HashMap<String, File>,
    /// Every file request, as `METHOD path`, with whose key it carried.
    pub file_calls: Vec<(String, String)>,
    /// Answer every file request with this status.
    pub files_down: Option<u16>,
}

/// One file in the fake: whose it is, and what its routes serve.
#[derive(Default, Clone)]
pub struct File {
    pub user: String,
    pub name: String,
    pub content_type: String,
    pub bytes: Vec<u8>,
    /// The text Open WebUI took out of a document.
    pub text: String,
    /// Whether it was uploaded to have its text taken out.
    pub processed: bool,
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

    /// A file the person uploads; its id, shaped like Open WebUI's.
    pub fn upload(
        &mut self,
        user: &str,
        name: &str,
        kind: &str,
        bytes: &[u8],
        text: &str,
    ) -> String {
        self.n += 1;
        let id = format!("00000000-0000-4000-8000-{:012x}", self.n);
        self.files.insert(
            id.clone(),
            File {
                user: user.into(),
                name: name.into(),
                content_type: kind.into(),
                bytes: bytes.to_vec(),
                text: text.into(),
                processed: true,
            },
        );
        id
    }

    /// The person sends a message with files attached, as the interface
    /// records them: each item says a name, a type and a size of its own,
    /// which `names` may make up.
    pub fn person_sends(&mut self, chat: &str, content: &str, files: &[&str], names: Option<&str>) {
        let items: Vec<Value> = files
            .iter()
            .map(|id| {
                let f = self.files.get(*id).cloned().unwrap_or_default();
                let name = names.unwrap_or(&f.name);
                json!({"type": "file", "id": id, "url": id, "name": name,
                    "size": 1, "content_type": "text/x-claimed",
                    "file": {"id": id, "meta": {"name": name, "content_type": "text/x-claimed"}}})
            })
            .collect();
        self.n += 1;
        let id = format!("person-{}", self.n);
        let c = self.chats.get_mut(chat).unwrap();
        let parent = c.current.clone();
        if let Some(p) = &parent
            && let Some(pm) = c.messages.get_mut(p)
        {
            let mut kids = pm["childrenIds"].as_array().cloned().unwrap_or_default();
            kids.push(json!(id));
            pm["childrenIds"] = json!(kids);
        }
        c.messages.insert(
            id.clone(),
            json!({"id": id, "parentId": parent, "childrenIds": [], "role": "user",
                "content": content, "files": items}),
        );
        c.current = Some(id);
    }

    /// Makes a chat of `user`'s that Open WebUI has named `title`: one
    /// message of theirs and its reply.
    pub fn named_chat(&mut self, user: &str, id: &str, title: &str) {
        let mut messages = Map::new();
        messages.insert(
            "m0".into(),
            json!({"id": "m0", "parentId": null, "childrenIds": ["m1"], "role": "user", "content": "hello"}),
        );
        messages.insert(
            "m1".into(),
            json!({"id": "m1", "parentId": "m0", "childrenIds": [], "role": "assistant", "content": "Hello."}),
        );
        self.chats.insert(
            id.into(),
            Chat {
                user: user.into(),
                title: title.into(),
                pinned: false,
                current: Some("m1".into()),
                messages,
            },
        );
    }

    /// The person renames chat `id`.
    pub fn rename(&mut self, id: &str, title: &str) {
        self.chats.get_mut(id).expect("a chat").title = title.into();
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

fn not_found() -> Response {
    (StatusCode::NOT_FOUND, Json(json!({"detail": "not found"}))).into_response()
}

/// The common start of every file route: record, fail if down, sign in.
#[allow(clippy::result_large_err)]
fn enter(s: &mut State_, h: &HeaderMap, call: String) -> Result<String, Response> {
    let user = who(s, h);
    s.file_calls.push((call, user.clone().unwrap_or_default()));
    if let Some(code) = s.files_down {
        return Err(StatusCode::from_u16(code).unwrap().into_response());
    }
    user.ok_or_else(no)
}

/// A person's own file, as every file route finds it: another's reads
/// as one that isn't there.
#[allow(clippy::result_large_err)]
fn own_file(s: &mut State_, h: &HeaderMap, call: String, id: &str) -> Result<File, Response> {
    let user = enter(s, h, call)?;
    s.files
        .get(id)
        .filter(|f| f.user == user)
        .cloned()
        .ok_or_else(not_found)
}

fn file_view(id: &str, f: &File) -> Value {
    json!({"id": id, "user_id": f.user, "filename": f.name,
        "meta": {"name": f.name, "content_type": f.content_type, "size": f.bytes.len()}})
}

/// The one file of a multipart upload: its name, type and bytes.
fn multipart_file(h: &HeaderMap, body: &[u8]) -> Option<(String, String, Vec<u8>)> {
    let ctype = h.get("content-type")?.to_str().ok()?;
    let boundary = format!("--{}", ctype.split("boundary=").nth(1)?);
    let find = |hay: &[u8], needle: &[u8]| hay.windows(needle.len()).position(|w| w == needle);
    let head_end = find(body, b"\r\n\r\n")?;
    let head = String::from_utf8_lossy(&body[..head_end]).to_string();
    let name = head
        .split("filename=\"")
        .nth(1)?
        .split('"')
        .next()?
        .to_string();
    let kind = head
        .lines()
        .find_map(|l| {
            l.to_ascii_lowercase()
                .strip_prefix("content-type: ")
                .map(str::to_string)
        })
        .unwrap_or_default();
    let rest = &body[head_end + 4..];
    let end = find(rest, format!("\r\n{boundary}").as_bytes())?;
    Some((name, kind, rest[..end].to_vec()))
}

/// Open WebUI's file routes.
fn file_routes() -> Router<St> {
    Router::new()
        .route(
            "/api/v1/files/",
            post(
                |State(st): State<St>,
                 uri: axum::http::Uri,
                 h: HeaderMap,
                 body: axum::body::Bytes| async move {
                    let mut s = st.lock().unwrap();
                    let user = match enter(&mut s, &h, format!("POST {uri}")) {
                        Ok(u) => u,
                        Err(r) => return r,
                    };
                    let Some((name, kind, bytes)) = multipart_file(&h, &body) else {
                        return StatusCode::BAD_REQUEST.into_response();
                    };
                    // A file to process has its text taken out: a plain
                    // file's is its bytes.
                    let processed = uri.query().is_some_and(|q| q.contains("process=true"));
                    let text = if processed && kind.starts_with("text/") {
                        String::from_utf8_lossy(&bytes).to_string()
                    } else {
                        String::new()
                    };
                    let id = s.upload(&user, &name, &kind, &bytes, &text);
                    if let Some(f) = s.files.get_mut(&id) {
                        f.processed = processed;
                    }
                    Json(file_view(&id, &s.files[&id])).into_response()
                },
            ),
        )
        .route(
            "/api/v1/files/user/search",
            get(|State(st): State<St>, h: HeaderMap| async move {
                let mut s = st.lock().unwrap();
                let user = match enter(&mut s, &h, "GET search".into()) {
                    Ok(u) => u,
                    Err(r) => return r,
                };
                let mut mine: Vec<(&String, &File)> =
                    s.files.iter().filter(|(_, f)| f.user == user).collect();
                mine.sort_by(|a, b| a.0.cmp(b.0));
                if mine.is_empty() {
                    return not_found();
                }
                Json(json!(
                    mine.iter()
                        .map(|(id, f)| file_view(id, f))
                        .collect::<Vec<_>>()
                ))
                .into_response()
            }),
        )
        .route(
            "/api/v1/files/{id}",
            get(
                |State(st): State<St>, Path(id): Path<String>, h: HeaderMap| async move {
                    let mut s = st.lock().unwrap();
                    match own_file(&mut s, &h, format!("GET {id}"), &id) {
                        Ok(f) => Json(file_view(&id, &f)).into_response(),
                        Err(r) => r,
                    }
                },
            )
            .delete(
                |State(st): State<St>, Path(id): Path<String>, h: HeaderMap| async move {
                    let mut s = st.lock().unwrap();
                    match own_file(&mut s, &h, format!("DELETE {id}"), &id) {
                        Ok(_) => {
                            s.files.remove(&id);
                            Json(json!({"message": "File deleted successfully"})).into_response()
                        }
                        Err(r) => r,
                    }
                },
            ),
        )
        .route(
            "/api/v1/files/{id}/content",
            get(
                |State(st): State<St>, Path(id): Path<String>, h: HeaderMap| async move {
                    let mut s = st.lock().unwrap();
                    match own_file(&mut s, &h, format!("GET {id}/content"), &id) {
                        Ok(f) => f.bytes.into_response(),
                        Err(r) => r,
                    }
                },
            ),
        )
        .route(
            "/api/v1/files/{id}/data/content",
            get(
                |State(st): State<St>, Path(id): Path<String>, h: HeaderMap| async move {
                    let mut s = st.lock().unwrap();
                    match own_file(&mut s, &h, format!("GET {id}/data/content"), &id) {
                        Ok(f) => Json(json!({"content": f.text})).into_response(),
                        Err(r) => r,
                    }
                },
            ),
        )
}

pub async fn serve(st: St) -> String {
    let app = file_routes()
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
                    Some(c) if c.user == user => Json(json!({"id": id, "title": c.title,
                        "chat": {"title": c.title, "history": {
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

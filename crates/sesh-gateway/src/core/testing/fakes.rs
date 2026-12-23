//! Fakes of the outside services the core reaches through its seams
//! (specs/037 contract §13): an agent's runtime that plays a script, and
//! Open WebUI's chats. ntfy's is `world::Recorder`.

use crate::core::cx::RunId;
use crate::core::runs::post::{Chats, Post, PostFailed, Posted};
use crate::core::runs::scheduler::{Reply, RunRequest, Runtime, RuntimeFailed};
use crate::core::seams::runtime::reply::Event;
use crate::core::seams::runtime::{Cut, Failed, Heard};
use futures_util::future::BoxFuture;
use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

/// One run's script: what the agent does, given its request.
pub(crate) type Script =
    Box<dyn FnOnce(RunRequest) -> BoxFuture<'static, Result<Reply, RuntimeFailed>> + Send>;

/// A script that answers a turn with events of its own.
type Hears = Box<dyn FnOnce(RunRequest) -> BoxFuture<'static, Result<Heard, Failed>> + Send>;

enum Plays {
    /// A text or a failure: heard as one chunk that carries its finish,
    /// then the end marker.
    Says(Script),
    Hears(Hears),
}

/// Each agent's runtime: plays one script a turn of that agent, in
/// order; with none left it replies with nothing. It keeps every
/// request.
#[derive(Default)]
pub(crate) struct FakeRuntime {
    scripts: Mutex<HashMap<String, VecDeque<Plays>>>,
    seen: Mutex<Vec<RunRequest>>,
}

impl FakeRuntime {
    fn plays(&self, agent: &str, script: Plays) {
        self.scripts
            .lock()
            .unwrap()
            .entry(agent.to_string())
            .or_default()
            .push_back(script);
    }

    /// `agent`'s next turn plays `script`.
    pub fn then<F>(&self, agent: &str, script: F)
    where
        F: FnOnce(RunRequest) -> BoxFuture<'static, Result<Reply, RuntimeFailed>> + Send + 'static,
    {
        self.plays(agent, Plays::Says(Box::new(script)));
    }

    /// `agent`'s next turn replies `text` and calls nothing.
    pub fn reply(&self, agent: &str, text: &'static str) {
        self.then(agent, move |_| {
            Box::pin(async move {
                Ok(Reply {
                    text: text.to_string(),
                })
            })
        });
    }

    /// `agent`'s next turn is answered by `script`, with events of its
    /// own or a failure (specs/114).
    pub fn hears<F>(&self, agent: &str, script: F)
    where
        F: FnOnce(RunRequest) -> BoxFuture<'static, Result<Heard, Failed>> + Send + 'static,
    {
        self.plays(agent, Plays::Hears(Box::new(script)));
    }

    /// `agent`'s next turn hears `events`, as a stream.
    pub fn hears_events(&self, agent: &str, events: Vec<Result<Event, Cut>>) {
        self.hears(agent, move |_| {
            Box::pin(async move { Ok(Heard::of(true, events)) })
        });
    }

    /// Every request, in order.
    pub fn seen(&self) -> Vec<RunRequest> {
        self.seen.lock().unwrap().clone()
    }

    /// The runs it was asked to do.
    pub fn runs(&self) -> Vec<RunId> {
        self.seen().iter().map(|r| r.run).collect()
    }
}

impl Runtime for FakeRuntime {
    fn run<'a>(&'a self, req: &'a RunRequest) -> BoxFuture<'a, Result<Reply, RuntimeFailed>> {
        Box::pin(async move {
            let mut heard = self.turn(req).await.map_err(|_| RuntimeFailed)?;
            let mut text = String::new();
            while let Some(e) = heard.next().await {
                match e {
                    Ok(Event::Chunk(c)) => {
                        text.push_str(crate::core::seams::runtime::reply::answer(&c).unwrap_or(""))
                    }
                    Ok(_) => {}
                    Err(_) => return Err(RuntimeFailed),
                }
            }
            Ok(Reply { text })
        })
    }

    fn turn<'a>(&'a self, req: &'a RunRequest) -> BoxFuture<'a, Result<Heard, Failed>> {
        self.seen.lock().unwrap().push(req.clone());
        let next = self
            .scripts
            .lock()
            .unwrap()
            .get_mut(&req.agent.0)
            .and_then(VecDeque::pop_front);
        let req = req.clone();
        Box::pin(async move {
            match next {
                Some(Plays::Says(s)) => match s(req).await {
                    Ok(reply) => Ok(Heard::said(&reply.text)),
                    Err(RuntimeFailed) => Err(Failed::Unreachable),
                },
                Some(Plays::Hears(s)) => s(req).await,
                None => Ok(Heard::said("")),
            }
        })
    }
}

/// Open WebUI's chats: each person's chats, by id; a main chat per agent
/// made on the first post that has none. Can be down, or refuse the key.
#[derive(Default)]
pub(crate) struct FakeChats {
    /// chat id -> owner.
    chats: Mutex<HashMap<String, String>>,
    posts: Mutex<Vec<(Post, String)>>,
    pub down: AtomicBool,
    pub key_refused: AtomicBool,
}

impl FakeChats {
    /// `owner` has a chat `chat`.
    pub fn own(&self, owner: &str, chat: &str) {
        self.chats
            .lock()
            .unwrap()
            .insert(chat.to_string(), owner.to_string());
    }

    /// The chat `chat` is deleted.
    pub fn delete(&self, chat: &str) {
        self.chats.lock().unwrap().remove(chat);
    }

    /// Every post, with the chat it went to.
    pub fn posts(&self) -> Vec<(Post, String)> {
        self.posts.lock().unwrap().clone()
    }
}

impl Chats for FakeChats {
    fn post<'a>(&'a self, post: &'a Post) -> BoxFuture<'a, Result<Posted, PostFailed>> {
        Box::pin(async move {
            if self.down.load(Ordering::SeqCst) {
                return Err(PostFailed::Down);
            }
            if self.key_refused.load(Ordering::SeqCst) {
                return Err(PostFailed::KeyRefused);
            }
            let mut chats = self.chats.lock().unwrap();
            let chat = match &post.chat {
                Some(c) if chats.get(c) == Some(&post.owner.0) => c.clone(),
                Some(_) => return Err(PostFailed::Gone),
                None => {
                    // A new chat each time one is made.
                    let base = format!("main-{}-{}", post.owner.0, post.agent.0);
                    let mut main = base.clone();
                    let mut n = 1;
                    while chats.contains_key(&main) {
                        n += 1;
                        main = format!("{base}-{n}");
                    }
                    chats.insert(main.clone(), post.owner.0.clone());
                    main
                }
            };
            self.posts
                .lock()
                .unwrap()
                .push((post.clone(), chat.clone()));
            Ok(Posted { chat })
        })
    }
}

// ---------------------------------------------------------------------------
// The secret store and the model router

use crate::core::seams::secrets::{SecretStore, SecretValue, StoreDown};
use serde_json::{Value, json};

/// The secret store (Infisical, faked): values in memory; can be down.
#[derive(Default)]
pub(crate) struct FakeStore {
    values: Mutex<HashMap<String, String>>,
    pub down: AtomicBool,
}

impl FakeStore {
    /// Every key and value, sorted: what a test reads back.
    pub fn all(&self) -> Vec<(String, String)> {
        let mut v: Vec<(String, String)> = self
            .values
            .lock()
            .unwrap()
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        v.sort();
        v
    }

    /// Forgets every value.
    pub fn clear(&self) {
        self.values.lock().unwrap().clear();
    }

    /// Sets a value, as the operator would.
    pub fn set(&self, key: &str, value: &str) {
        self.values
            .lock()
            .unwrap()
            .insert(key.to_string(), value.to_string());
    }
}

impl SecretStore for FakeStore {
    fn get<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<Option<SecretValue>, StoreDown>> {
        Box::pin(async move {
            if self.down.load(Ordering::SeqCst) {
                return Err(StoreDown);
            }
            Ok(self
                .values
                .lock()
                .unwrap()
                .get(key)
                .map(|v| SecretValue::new(v.clone())))
        })
    }
    fn put<'a>(
        &'a self,
        key: &'a str,
        value: &'a SecretValue,
    ) -> BoxFuture<'a, Result<(), StoreDown>> {
        Box::pin(async move {
            if self.down.load(Ordering::SeqCst) {
                return Err(StoreDown);
            }
            self.set(key, value.expose());
            Ok(())
        })
    }
    fn delete<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<(), StoreDown>> {
        Box::pin(async move {
            if self.down.load(Ordering::SeqCst) {
                return Err(StoreDown);
            }
            self.values.lock().unwrap().remove(key);
            Ok(())
        })
    }
    fn check(&self) -> BoxFuture<'_, Result<(), String>> {
        Box::pin(async move {
            if self.down.load(Ordering::SeqCst) {
                Err("credential store unavailable".into())
            } else {
                Ok(())
            }
        })
    }
}

/// The alias router (LiteLLM, faked): it records what it was sent and
/// answers chat, embeddings and rerank. Its vectors mean something: one
/// axis for boats, one for engines, so a question in other words finds
/// its passage.
#[derive(Default)]
pub(crate) struct FakeRouter {
    pub seen: Mutex<Vec<(String, axum::http::HeaderMap, Value)>>,
    pub chat: Mutex<Value>,
    /// Chat replies chosen by the request: the first whose text is found
    /// in the request's body answers it, before `chat` (specs/103: a
    /// reading per file, the image's own bytes or the document's words).
    pub chat_by: Mutex<Vec<(String, Value)>>,
    pub status: Mutex<u16>,
    pub delay_ms: Mutex<u64>,
    in_flight: std::sync::atomic::AtomicUsize,
    pub most: std::sync::atomic::AtomicUsize,
    /// Stand-in models in place of the boat-and-engine ones: each word
    /// hashed into one of [`HASHED`] dimensions, and reranking by how
    /// many words a passage shares with the question.
    pub hashed: std::sync::atomic::AtomicBool,
}

/// The stand-in models' vector size.
pub(crate) const HASHED: usize = 384;

/// A stand-in model's vector for `t`: each word of two or more letters
/// hashed into one of [`HASHED`] dimensions, normalised.
pub(crate) fn hashed_vector(t: &str) -> Vec<f64> {
    let mut v = vec![0.0f64; HASHED];
    for w in crate::core::index::query::tokens(t)
        .iter()
        .filter(|w| w.chars().count() > 1)
    {
        let mut h: u64 = 0xcbf29ce484222325;
        for b in w.bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
        v[(h % HASHED as u64) as usize] += 1.0;
    }
    let n = v.iter().map(|x| x * x).sum::<f64>().sqrt();
    if n > 0.0 {
        v.iter_mut().for_each(|x| *x /= n);
    }
    v
}

fn cosine(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// A fake model's vector for `t`.
pub(crate) fn fake_vector(t: &str) -> Vec<f64> {
    let t = t.to_lowercase();
    let has = |ws: &[&str]| f64::from(u8::from(ws.iter().any(|w| t.contains(w))));
    vec![
        has(&["ferry", "boat", "harbour", "quay"]),
        has(&["oil", "engine", "dipstick", "motor"]),
        0.05,
    ]
}

pub(crate) fn says(text: &str) -> Value {
    json!({"choices": [{"finish_reason": "stop", "message": {"role": "assistant", "content": text}}]})
}

async fn route(
    axum::extract::State(r): axum::extract::State<std::sync::Arc<FakeRouter>>,
    uri: axum::http::Uri,
    headers: axum::http::HeaderMap,
    axum::Json(body): axum::Json<Value>,
) -> (axum::http::StatusCode, axum::Json<Value>) {
    let n = r.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
    r.most.fetch_max(n, Ordering::SeqCst);
    let delay = *r.delay_ms.lock().unwrap();
    if delay > 0 {
        tokio::time::sleep(std::time::Duration::from_millis(delay)).await;
    }
    r.seen
        .lock()
        .unwrap()
        .push((uri.path().to_string(), headers, body.clone()));
    r.in_flight.fetch_sub(1, Ordering::SeqCst);
    let status = axum::http::StatusCode::from_u16(*r.status.lock().unwrap()).unwrap();
    let hashed = r.hashed.load(Ordering::SeqCst);
    let strings = |v: &Value| -> Vec<String> {
        v.as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default()
    };
    let reply = match uri.path() {
        "/v1/embeddings" if hashed => {
            json!({"data": strings(&body["input"]).iter().map(|t| json!({"embedding": hashed_vector(t)})).collect::<Vec<_>>()})
        }
        "/v1/rerank" if hashed => {
            let q = hashed_vector(body["query"].as_str().unwrap_or(""));
            json!({"results": strings(&body["documents"]).iter().enumerate().map(|(i, d)| json!({
                "index": i, "relevance_score": cosine(&q, &hashed_vector(d))})).collect::<Vec<_>>()})
        }
        "/v1/embeddings" => {
            let input: Vec<String> = body["input"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default();
            json!({"data": input.iter().map(|t| json!({"embedding": fake_vector(t)})).collect::<Vec<_>>()})
        }
        "/v1/rerank" => {
            // The longest passage first: something a fake can tell.
            let docs: Vec<String> = body["documents"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default();
            json!({"results": docs.iter().enumerate().map(|(i, d)| json!({
                "index": i, "relevance_score": d.len() as f64 / 1000.0})).collect::<Vec<_>>()})
        }
        _ => {
            let text = body.to_string();
            let by = r.chat_by.lock().unwrap();
            match by.iter().find(|(needle, _)| text.contains(needle.as_str())) {
                Some((_, reply)) => reply.clone(),
                None => r.chat.lock().unwrap().clone(),
            }
        }
    };
    (status, axum::Json(reply))
}

impl FakeRouter {
    /// A router on a local port: its address, and what it records.
    pub async fn start() -> (String, std::sync::Arc<FakeRouter>) {
        let r = std::sync::Arc::new(FakeRouter::default());
        *r.status.lock().unwrap() = 200;
        *r.chat.lock().unwrap() = says("red");
        let app = axum::Router::new()
            .route("/v1/chat/completions", axum::routing::post(route))
            .route("/v1/embeddings", axum::routing::post(route))
            .route("/v1/rerank", axum::routing::post(route))
            .with_state(r.clone());
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(l, app).await });
        (url, r)
    }
}

/// An outside service, faked on loopback for a feature's tests at its
/// seam: it answers each request with what its `answer` gives for the
/// request's path and query, and keeps every request. A world reaches it
/// once the test puts its address in `Settings::outside`.
pub(crate) struct FakeService {
    /// Its address: `http://127.0.0.1:<port>`.
    pub url: String,
    seen: Mutex<Vec<Asked>>,
}

/// One request a [`FakeService`] was sent.
#[derive(Clone, Debug)]
pub(crate) struct Asked {
    pub method: String,
    pub path: String,
    /// The query's pairs, decoded, in order.
    pub query: Vec<(String, String)>,
    /// What it said it was (its User-Agent).
    pub agent: Option<String>,
    /// Its basic authentication: user name and password.
    pub basic: Option<(String, String)>,
    /// Its bearer token.
    pub bearer: Option<String>,
    /// Its `Content-Type`.
    pub content_type: Option<String>,
    /// Every header, its name in lower case.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Asked {
    /// The query's value of `key`.
    pub fn param(&self, key: &str) -> Option<&str> {
        self.query
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    /// The value of header `name` (lower case).
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    /// What Google's MCP servers answer a request whose headers do not
    /// repeat its body (specs/044 contracts/mcp-request.md): `Mcp-Method`
    /// is the body's method, and `Mcp-Name` a call's tool. `None` when
    /// they match.
    pub fn mcp_mismatch(&self) -> Option<(u16, Vec<u8>)> {
        let b: serde_json::Value = serde_json::from_slice(&self.body).unwrap_or_default();
        let method = b["method"].as_str();
        let name = match method {
            Some("tools/call") => b["params"]["name"].as_str(),
            _ => None,
        };
        if method.is_some()
            && self.header("mcp-method") == method
            && self.header("mcp-name") == name
        {
            return None;
        }
        let said = serde_json::json!({"jsonrpc": "2.0", "id": b["id"],
            "error": {"code": -32020, "message": "Header mismatch"}});
        Some((400, said.to_string().into_bytes()))
    }

    /// The body as a form's pairs, decoded.
    pub fn form(&self) -> Vec<(String, String)> {
        url::form_urlencoded::parse(&self.body)
            .into_owned()
            .collect()
    }

    /// The form's value of `key`.
    pub fn field(&self, key: &str) -> Option<String> {
        self.form()
            .into_iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v)
    }

    /// The body as JSON (`Null` when it isn't).
    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }

    /// The user name it authenticated as, if any.
    pub fn user(&self) -> Option<&str> {
        self.basic.as_ref().map(|(u, _)| u.as_str())
    }
}

/// What a fake service answers: a status and a body.
pub(crate) type Answer = std::sync::Arc<dyn Fn(&Asked) -> (u16, Vec<u8>) + Send + Sync>;

impl FakeService {
    /// Starts one on a free loopback port.
    pub async fn start(
        answer: impl Fn(&Asked) -> (u16, Vec<u8>) + Send + Sync + 'static,
    ) -> std::sync::Arc<FakeService> {
        use axum::extract::State;
        use axum::http::{HeaderMap, Method, StatusCode, Uri};
        use base64::Engine;
        let answer: Answer = std::sync::Arc::new(answer);
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let svc = std::sync::Arc::new(FakeService {
            url: format!("http://{}", l.local_addr().unwrap()),
            seen: Mutex::new(Vec::new()),
        });
        type Shared = (std::sync::Arc<FakeService>, Answer);
        async fn serve(
            State((svc, answer)): State<Shared>,
            method: Method,
            uri: Uri,
            h: HeaderMap,
            body: axum::body::Bytes,
        ) -> (StatusCode, Vec<u8>) {
            let header = |k: &str| h.get(k).and_then(|v| v.to_str().ok()).map(str::to_string);
            let basic = header("authorization")
                .and_then(|v| v.strip_prefix("Basic ").map(str::to_string))
                .and_then(|b| base64::engine::general_purpose::STANDARD.decode(b).ok())
                .and_then(|d| String::from_utf8(d).ok())
                .and_then(|d| {
                    d.split_once(':')
                        .map(|(u, p)| (u.to_string(), p.to_string()))
                });
            let asked = Asked {
                method: method.to_string(),
                bearer: header("authorization")
                    .and_then(|v| v.strip_prefix("Bearer ").map(str::to_string)),
                basic,
                content_type: header("content-type"),
                headers: h
                    .iter()
                    .filter_map(|(k, v)| {
                        Some((k.as_str().to_string(), v.to_str().ok()?.to_string()))
                    })
                    .collect(),
                body: body.to_vec(),
                path: uri.path().to_string(),
                query: url::form_urlencoded::parse(uri.query().unwrap_or("").as_bytes())
                    .into_owned()
                    .collect(),
                agent: h
                    .get("user-agent")
                    .and_then(|v| v.to_str().ok())
                    .map(str::to_string),
            };
            let (status, body) = answer(&asked);
            svc.seen.lock().unwrap().push(asked);
            (
                StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
                body,
            )
        }
        let app = axum::Router::new()
            .fallback(serve)
            .with_state((svc.clone(), answer));
        tokio::spawn(async move { axum::serve(l, app).await });
        svc
    }

    /// Every request, in order.
    pub fn seen(&self) -> Vec<Asked> {
        self.seen.lock().unwrap().clone()
    }

    /// The last request.
    pub fn last(&self) -> Asked {
        self.seen().last().cloned().expect("a request was made")
    }
}

// ---------------------------------------------------------------------------
// The converter (specs/106)

use crate::core::seams::converter::{self, Ask, Converter, Down};

/// One call to the fake converter: what was asked, and of which bytes.
#[derive(Debug, Clone, PartialEq)]
pub struct Converted {
    pub sha256: String,
    pub kind: String,
    pub from: u32,
    pub pages: u32,
    pub strip: bool,
}

/// The converter, faked: it answers a file by its bytes' SHA-256 with
/// the contract's JSON a test gave it, or by a plain default (text as
/// text, a picture as a tiny JPEG, a PDF as one page with no text,
/// anything else unreadable). It strips a picture by the answer a test
/// gave, or hands back the same bytes. Every call is recorded.
#[derive(Default)]
pub struct FakeConverter {
    pub answers: Mutex<HashMap<String, Value>>,
    pub stripped: Mutex<HashMap<String, Vec<u8>>>,
    pub calls: Mutex<Vec<Converted>>,
    pub down: AtomicBool,
    /// Reads answered before it is down, when set.
    pub reads_left: Mutex<Option<usize>>,
    /// When set, the next read says it has begun (the first) and waits
    /// to be let go (the second): to change a file while it is read.
    pub pause: Mutex<Option<std::sync::Arc<(tokio::sync::Notify, tokio::sync::Notify)>>>,
}

/// The SHA-256 of `b`, in hex.
pub fn sha256_hex(b: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(b)
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect()
}

/// A JPEG's first bytes: enough to pass the seam's check.
pub const TINY_JPEG: &[u8] = &[0xff, 0xd8, 0xff, 0xe0, 0, 0x10, b'J', b'F', b'I', b'F'];

impl FakeConverter {
    /// The converter's answer for these bytes.
    pub fn answer(&self, bytes: &[u8], v: Value) {
        self.answers.lock().unwrap().insert(sha256_hex(bytes), v);
    }

    /// The converter's answer for these bytes sent as `kind`: the same
    /// bytes may be one thing as a picture and refused as a PDF.
    pub fn answer_as(&self, bytes: &[u8], kind: &str, v: Value) {
        self.answers
            .lock()
            .unwrap()
            .insert(format!("{} {kind}", sha256_hex(bytes)), v);
    }

    fn default_for(bytes: &[u8], kind: &str) -> Value {
        use base64::Engine;
        if bytes.is_empty() {
            return json!({"refused": "empty"});
        }
        if kind.starts_with("text/") {
            return json!({"is": "text", "text": String::from_utf8_lossy(bytes)});
        }
        if kind.starts_with("image/") {
            return json!({"is": "picture",
                "image": base64::engine::general_purpose::STANDARD.encode(TINY_JPEG),
                "ocr_text": ""});
        }
        if kind == "application/pdf" {
            return json!({"is": "pdf", "text": "", "pages": 1, "read": [1, 1]});
        }
        json!({"refused": "unknown_kind"})
    }

    pub fn calls(&self) -> Vec<Converted> {
        self.calls.lock().unwrap().clone()
    }
}

impl Converter for FakeConverter {
    fn read<'a>(
        &'a self,
        bytes: &'a [u8],
        ask: Ask<'a>,
    ) -> BoxFuture<'a, Result<converter::Reading, Down>> {
        Box::pin(async move {
            let sha256 = sha256_hex(bytes);
            self.calls.lock().unwrap().push(Converted {
                sha256: sha256.clone(),
                kind: ask.kind.into(),
                from: ask.from,
                pages: ask.pages,
                strip: false,
            });
            let pause = self.pause.lock().unwrap().take();
            if let Some(p) = pause {
                p.0.notify_one();
                p.1.notified().await;
            }
            if self.down.load(Ordering::SeqCst) {
                return Err(Down);
            }
            if let Some(n) = self.reads_left.lock().unwrap().as_mut() {
                if *n == 0 {
                    return Err(Down);
                }
                *n -= 1;
            }
            let given = {
                let a = self.answers.lock().unwrap();
                a.get(&format!("{sha256} {}", ask.kind))
                    .or_else(|| a.get(&sha256))
                    .cloned()
            };
            let mut v = given.unwrap_or_else(|| Self::default_for(bytes, ask.kind));
            // A PDF answer given whole is cut to the batch asked for, by
            // its `by_page` list when it has one.
            if let Some(pages) = v.get("by_page").and_then(Value::as_array).cloned() {
                let total = pages.len() as u32;
                let first = ask.from.max(1);
                let last = (first + ask.pages.max(1) - 1).min(total);
                let text: Vec<String> = (first..=last)
                    .filter_map(|p| pages.get(p as usize - 1))
                    .filter_map(|t| t.as_str().map(str::to_string))
                    .collect();
                v["text"] = json!(text.join("\n\n"));
                v["pages"] = json!(total);
                v["read"] = json!([first, last]);
            }
            Ok(converter::interpret(&v))
        })
    }

    fn strip<'a>(
        &'a self,
        bytes: &'a [u8],
        kind: &'a str,
    ) -> BoxFuture<'a, Result<Option<Vec<u8>>, Down>> {
        Box::pin(async move {
            let sha256 = sha256_hex(bytes);
            self.calls.lock().unwrap().push(Converted {
                sha256: sha256.clone(),
                kind: kind.into(),
                from: 0,
                pages: 0,
                strip: true,
            });
            if self.down.load(Ordering::SeqCst) {
                return Err(Down);
            }
            Ok(Some(
                self.stripped
                    .lock()
                    .unwrap()
                    .get(&sha256)
                    .cloned()
                    .unwrap_or_else(|| bytes.to_vec()),
            ))
        })
    }
}

//! The browser feature's seam to Chromium (constitution VIII; specs/010
//! research.md R5; ADR 0013): the one module that speaks the Chrome
//! DevTools Protocol. Commands by id over one WebSocket, events broadcast,
//! flat sessions (`sessionId`) for a page; the debugger's address from
//! the browser's own `/json/version`, read here under a limit.
//!
//! - [`Page`] is one agent's browser as the gateway drives it: its page,
//!   the gateway's own script ([`PAGE_JS`], in an isolated world the
//!   page can't see), the live view's pictures, and the downloads it
//!   captures. The agent supplies no script: every expression evaluated
//!   is `PAGE_JS` called with one of its fixed operations.
//! - The browser is headed (specs/049, ADR 0050), so the gateway keeps
//!   it to its one page: the window is sized around a page of
//!   [`WIDTH`] by [`HEIGHT`] and brought to the front; a window a page
//!   opens is attached to before it loads, its first request failed, the
//!   window closed and its address opened in the one page if the page
//!   may go there; a page's own dialog, which no picture shows, is
//!   dismissed at once.
//! - The page's main frame goes only to a site the agent's chat opened
//!   (specs/074, ADR 0072): any other document it starts for, by a
//!   redirect, a refresh or a script, is failed at Fetch's pause and its
//!   address kept for the agent's next reply, unless the page may send
//!   there now (the person drives, or an approved submit or login sends
//!   there).
//! - Every target the page starts (a frame in its own process, a worker)
//!   and every service or shared worker is attached to as it starts, and
//!   its requests pass the held sends as the page's own do.
//! - The live view's marks come from here: where the pointer goes (the
//!   agent's clicks and the fields it types in, the person's pointer in
//!   a takeover), as a fraction of the page, and the page's address.
//!   Nothing is drawn in the page for them.
//! - [`read_fresh`] reads a page in a fresh browser context, with none of
//!   the agent's logins, through the egress port, and disposes of it; its
//!   page, too, goes only to the sites it is given, and nothing it, its
//!   frames or its workers send leaves (specs/079).
//! - A request whose address is longer than [`REQUEST_URL_MAX`] is failed
//!   unless the page may send there now (specs/079, threat model F2).
//! - At most [`HELD_MAX`] sends are held for a page at once: one more
//!   fails, a WebSocket is refused (#255).
//! - Downloads never land in the container: a document response that is
//!   a download is taken here (its body read in pieces, refused past the
//!   limit) and the request failed, so the page never gets it.
//! - Pages are kept by the container's address ([`HUB`]): one connection
//!   an agent's browser, made again when it closed.

use base64::Engine;
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex as StdMutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::{Mutex, broadcast, mpsc, oneshot, watch};
use tokio_tungstenite::tungstenite::Message;

use super::downloads::{self, Captured, TOO_LARGE, TOO_MANY};
use super::sites;
use sesh_gateway_core::sessions::{Button, Edit, Mark, Mods, Until};

/// The page's size in CSS pixels: what the window is sized around.
pub const WIDTH: f64 = 1280.0;
pub const HEIGHT: f64 = 800.0;

/// The gateway's own page script: the only script ever evaluated in the
/// agent's browser.
pub const PAGE_JS: &str = include_str!("page.js");
const B64: base64::engine::general_purpose::GeneralPurpose =
    base64::engine::general_purpose::STANDARD;

// ---------------------------------------------------------------------------
// The protocol

/// One CDP event: its method, params and session.
#[derive(Debug, Clone)]
pub struct Event {
    pub method: String,
    pub params: Value,
    pub session: Option<String>,
}

type Pending = Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value, String>>>>>;

/// A command sent whose answer isn't yet waited for.
pub struct Sent {
    id: u64,
    rx: oneshot::Receiver<Result<Value, String>>,
}

/// A connection to one browser.
#[derive(Clone)]
pub struct Cdp {
    next: Arc<AtomicU64>,
    out: mpsc::Sender<String>,
    pending: Pending,
    events: broadcast::Sender<Event>,
    closed: Arc<AtomicBool>,
}

impl Cdp {
    /// Connects to a browser's WebSocket debugger address.
    pub async fn connect(ws_url: &str) -> Result<Cdp, String> {
        let (ws, _) = tokio::time::timeout(
            Duration::from_secs(10),
            tokio_tungstenite::connect_async(ws_url),
        )
        .await
        .map_err(|_| "the browser didn't answer".to_string())?
        .map_err(|_| "the browser can't be reached".to_string())?;
        let (mut sink, mut stream) = ws.split();
        let (out, mut rx) = mpsc::channel::<String>(256);
        let pending: Pending = Arc::default();
        let (events, _) = broadcast::channel(1024);
        let closed = Arc::new(AtomicBool::new(false));
        tokio::spawn(async move {
            while let Some(m) = rx.recv().await {
                if sink.send(Message::Text(m.into())).await.is_err() {
                    break;
                }
            }
        });
        let (p, ev, c) = (pending.clone(), events.clone(), closed.clone());
        tokio::spawn(async move {
            while let Some(Ok(msg)) = stream.next().await {
                let Message::Text(t) = msg else { continue };
                let Ok(v) = serde_json::from_str::<Value>(&t) else {
                    continue;
                };
                if let Some(id) = v.get("id").and_then(Value::as_u64) {
                    if let Some(tx) = p.lock().await.remove(&id) {
                        let r = match v.get("error") {
                            Some(e) => {
                                Err(e["message"].as_str().unwrap_or("CDP error").to_string())
                            }
                            None => Ok(v.get("result").cloned().unwrap_or(Value::Null)),
                        };
                        let _ = tx.send(r);
                    }
                } else if let Some(m) = v.get("method").and_then(Value::as_str) {
                    let _ = ev.send(Event {
                        method: m.to_string(),
                        params: v.get("params").cloned().unwrap_or(Value::Null),
                        session: v.get("sessionId").and_then(Value::as_str).map(String::from),
                    });
                }
            }
            c.store(true, Ordering::SeqCst);
            for (_, tx) in p.lock().await.drain() {
                let _ = tx.send(Err("the browser connection closed".into()));
            }
        });
        Ok(Cdp {
            next: Arc::new(AtomicU64::new(1)),
            out,
            pending,
            events,
            closed,
        })
    }

    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.events.subscribe()
    }

    /// Sends a command (to a page's session when `session` is set) and
    /// waits up to `timeout` for its result.
    pub async fn call_in(
        &self,
        session: Option<&str>,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> Result<Value, String> {
        let sent = self.send_in(session, method, params).await?;
        self.answer(sent, method, timeout).await
    }

    /// Sends a command without waiting for its answer, so a later one
    /// is sent after it: the browser takes them in the order sent.
    pub async fn send_in(
        &self,
        session: Option<&str>,
        method: &str,
        params: Value,
    ) -> Result<Sent, String> {
        if self.is_closed() {
            return Err("the browser connection closed".into());
        }
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = oneshot::channel();
        self.pending.lock().await.insert(id, tx);
        let mut msg = json!({"id": id, "method": method, "params": params});
        if let Some(s) = session {
            msg["sessionId"] = json!(s);
        }
        if self.out.send(msg.to_string()).await.is_err() {
            self.pending.lock().await.remove(&id);
            return Err("the browser connection closed".into());
        }
        Ok(Sent { id, rx })
    }

    /// The answer to a command sent, waited for up to `timeout`.
    pub async fn answer(
        &self,
        sent: Sent,
        method: &str,
        timeout: Duration,
    ) -> Result<Value, String> {
        let Sent { id, rx } = sent;
        match tokio::time::timeout(timeout, rx).await {
            Ok(Ok(r)) => r,
            Ok(Err(_)) => Err("the browser connection closed".into()),
            Err(_) => {
                self.pending.lock().await.remove(&id);
                Err(format!("the browser didn't answer {method} in time"))
            }
        }
    }

    pub async fn call(&self, method: &str, params: Value) -> Result<Value, String> {
        self.call_in(None, method, params, Duration::from_secs(30))
            .await
    }
}

/// The most of the browser's `/json/version` answer read.
const VERSION_MAX: usize = 64 * 1024;

/// The browser's WebSocket debugger address, from its `/json/version` at
/// `at` (`host:port`). Chromium takes only an address or `localhost` as
/// the Host, so the host is resolved first and the debugger's address
/// rewritten to it. The answer is read under a limit; one past it is
/// refused, never cut.
pub async fn ws_url(at: &str) -> Result<String, String> {
    let addr = tokio::net::lookup_host(at)
        .await
        .map_err(|_| "the browser can't be found".to_string())?
        .find(|a| a.is_ipv4())
        .ok_or_else(|| "the browser has no address".to_string())?;
    let read = async {
        let mut s = tokio::net::TcpStream::connect(addr).await.ok()?;
        s.write_all(
            format!("GET /json/version HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n")
                .as_bytes(),
        )
        .await
        .ok()?;
        let mut body = Vec::new();
        let mut chunk = [0u8; 4096];
        loop {
            let n = s.read(&mut chunk).await.ok()?;
            if n == 0 {
                break;
            }
            body.extend_from_slice(&chunk[..n]);
            if body.len() > VERSION_MAX {
                return None;
            }
            // Chromium may keep the connection open: its answer is whole
            // once its announced length has come.
            if let Some(end) = body.windows(4).position(|w| w == b"\r\n\r\n") {
                let head = String::from_utf8_lossy(&body[..end]).to_ascii_lowercase();
                let len = head
                    .lines()
                    .find_map(|l| l.strip_prefix("content-length:"))
                    .and_then(|v| v.trim().parse::<usize>().ok());
                if len.is_some_and(|n| body.len() >= end + 4 + n) {
                    break;
                }
            }
        }
        Some(body)
    };
    let raw = tokio::time::timeout(Duration::from_secs(5), read)
        .await
        .ok()
        .flatten()
        .ok_or_else(|| "the browser isn't running".to_string())?;
    let text = String::from_utf8_lossy(&raw);
    let (head, body) = text
        .split_once("\r\n\r\n")
        .ok_or_else(|| "the browser's answer wasn't understood".to_string())?;
    if !head.starts_with("HTTP/1.1 200") && !head.starts_with("HTTP/1.0 200") {
        return Err("the browser's answer wasn't understood".into());
    }
    let v: Value = serde_json::from_str(body.trim())
        .map_err(|_| "the browser's answer wasn't understood".to_string())?;
    let ws = v["webSocketDebuggerUrl"]
        .as_str()
        .ok_or("the browser gave no debugger address")?;
    let path = ws
        .split_once("/devtools/")
        .map(|(_, p)| p)
        .ok_or("unexpected debugger address")?;
    Ok(format!("ws://{addr}/devtools/{path}"))
}

// ---------------------------------------------------------------------------
// One agent's browser

/// A request that sends (not GET, HEAD or OPTIONS) the page made with no
/// yes behind it, paused until the person says (threat model F1).
#[derive(Clone)]
pub struct Held {
    id: Value,
    /// The session it was paused on: the page's, a frame's or a worker's.
    session: String,
    pub method: String,
    /// The host it sends to.
    pub to: String,
    /// Already in a reply to the agent: let go once it moves on.
    reported: bool,
}

/// When a page may send without asking: while an approved submit or
/// login runs, to its host, and a while after each of the person's own
/// inputs in a takeover, anywhere.
#[derive(Default)]
struct Sends {
    held: Vec<Held>,
    /// Until when, and to which host (`None`: any host).
    open: Option<(Instant, Option<String>)>,
    /// The WebSockets held, by the number in their `Held`'s id: each
    /// waits at the egress port for the answer (ADR 0070 d1), and is told
    /// with a yes until when it stays open.
    sockets: HashMap<u64, oneshot::Sender<Option<Until>>>,
    next_socket: u64,
    /// The WebSockets open now, by what let them open: each closes with
    /// it (specs/079 FR-004).
    live: Vec<(Under, watch::Sender<bool>)>,
}

/// What let a WebSocket open, and so what closes it.
#[derive(Clone, Copy, PartialEq)]
enum Under {
    /// The person's input in a takeover: closed when they hand back.
    Person,
    /// An approved submit or login: closed when it ends.
    Agent,
    /// The person's yes to `browser.send`: closed when the agent moves on.
    Released,
}

/// The most sends held for one page at once: a person answers a few,
/// and a page that makes more is failed the rest (#255).
pub const HELD_MAX: usize = 256;

impl Sends {
    /// Holds a send until the person says; false when [`HELD_MAX`] are
    /// held already, and this one must fail.
    fn hold(&mut self, h: Held) -> bool {
        if self.held.len() >= HELD_MAX {
            return false;
        }
        self.held.push(h);
        true
    }

    /// A WebSocket opens under `under`: until when it stays open.
    fn live(&mut self, under: Under) -> Until {
        self.live.retain(|(_, tx)| !tx.is_closed());
        let (tx, rx) = watch::channel(false);
        self.live.push((under, tx));
        Until::closed_by(rx)
    }

    /// Closes the WebSockets open under what `which` names.
    fn close_live(&mut self, which: impl Fn(Under) -> bool) {
        self.live.retain(|(u, tx)| {
            if which(*u) {
                let _ = tx.send(true);
            }
            !which(*u)
        });
    }

    /// Whether the page may send to `to` now.
    fn open_to(&self, to: &str) -> bool {
        match &self.open {
            Some((until, host)) if Instant::now() < *until => host.as_ref().is_none_or(|h| h == to),
            _ => false,
        }
    }
}

/// What a held WebSocket's `Held` shows as its method.
pub const WEBSOCKET: &str = "WEBSOCKET";

/// How long the person's input in a takeover lets the page send.
pub const PERSON_SENDS: Duration = Duration::from_secs(30);

/// The methods that only fetch.
fn fetches(method: &str) -> bool {
    matches!(
        method.to_ascii_uppercase().as_str(),
        "GET" | "HEAD" | "OPTIONS"
    )
}

/// Whether a paused request sends: a method that doesn't only fetch, or
/// one that carries a body whatever its method (specs/079 FR-003).
fn sends(request: &Value) -> bool {
    !fetches(request["method"].as_str().unwrap_or("GET")) || request["hasPostData"] == true
}

/// The longest address a page's own request may have, unless the page
/// may send there now (specs/079 FR-002, threat model F2): twice what
/// `browser.open` takes, room for any page's own and not for much of
/// what the page read.
pub const REQUEST_URL_MAX: usize = 2048;

/// Whether `url` is a web address too long to leave the browser. A
/// `data:` or `blob:` address never leaves it.
fn too_long(url: &str) -> bool {
    (url.starts_with("https:") || url.starts_with("http:")) && url.len() > REQUEST_URL_MAX
}

/// How a target is attached to: as it starts, waiting until the gateway
/// has paused its requests (specs/074 FR-004, FR-007).
fn auto_attach() -> Value {
    json!({"autoAttach": true, "waitForDebuggerOnStart": true, "flatten": true})
}

/// The browser's own auto-attach. Chrome keeps each page under a tab
/// target and won't attach pages from the browser itself: its tabs are
/// attached to, and each tab's page from there, before it loads.
pub fn auto_attach_browser() -> Value {
    json!({"autoAttach": true, "waitForDebuggerOnStart": true, "flatten": true,
        "filter": [{"type": "page", "exclude": true}, {}]})
}

/// How long a window the browser told of but no attach caught is left
/// before it is closed anyway.
const WINDOW_GRACE: Duration = Duration::from_millis(500);

/// The most windows' targets remembered as taken; past it, all are let go.
const WINDOWS_KEPT: usize = 256;

/// Fetch's pause for every request of a frame, a worker or a read's page.
fn every_request() -> Value {
    json!({"patterns": [{"urlPattern": "*", "requestStage": "Request"}]})
}

/// Fetch's pause for documents only: a window's first.
fn documents() -> Value {
    json!({"patterns": [{"urlPattern": "*", "resourceType": "Document", "requestStage": "Request"}]})
}

/// Where the page's main frame may go without asking (specs/074): the
/// sites opened in the agent's chat, not those the person was on (F10),
/// as the agent's last call gave them; and the addresses stopped since a
/// reply last named them.
#[derive(Default)]
struct Guard {
    opened: Vec<String>,
    persons: Vec<String>,
    /// The site the person asked for again, and until when its load may
    /// take the main frame there (specs/126 FR-014): the agent's next
    /// call ends it.
    again: Option<(String, Instant)>,
    stopped: Vec<String>,
    /// The hosts a request with too long an address went to, failed
    /// (specs/079 FR-002).
    long: Vec<String>,
}

/// How long a load the person asked for again may take the main frame to
/// its own site (its redirects within the site come inside it).
const AGAIN: Duration = Duration::from_secs(30);

/// The most addresses kept stopped; past it, the oldest go.
const STOPPED_KEPT: usize = 16;

/// How long a window the page opened is waited on for its first request,
/// and a new tab for the page under it (past it, the agent's tab is
/// closed; specs/079 FR-005).
const WINDOW_WAIT: Duration = Duration::from_secs(2);

/// A request's host, as the held list keeps it.
fn host_of(url: &str) -> String {
    url::Url::parse(url)
        .ok()
        .and_then(|u| {
            u.host_str()
                .map(|h| h.trim_end_matches('.').to_ascii_lowercase())
        })
        .unwrap_or_default()
}

/// One agent's browser, as the gateway drives it.
pub struct Page {
    pub cdp: Cdp,
    /// The page's target, and its session.
    target: String,
    page: String,
    world: Mutex<Option<(String, i64)>>,
    /// JPEG pictures for the live view.
    pub frames: broadcast::Sender<Arc<Vec<u8>>>,
    /// What the live view draws beside them.
    pub marks: broadcast::Sender<Mark>,
    last_frame: StdMutex<Option<Arc<Vec<u8>>>>,
    viewers: AtomicUsize,
    taken: StdMutex<downloads::Waiting>,
    /// The main frame's id and the page's address, as Chromium last said.
    main_frame: StdMutex<String>,
    place: StdMutex<String>,
    /// The page's visible size, kept a moment (a pointer's moves ask often).
    size: StdMutex<Option<(Instant, (f64, f64))>>,
    /// The button the person holds down: 0 none, else `buttons_of`.
    held: AtomicI64,
    /// The sends paused, and when the page may send without asking.
    sends: StdMutex<Sends>,
    /// The hosts the person was on while they drove, not yet kept by the
    /// feature (threat model F10): what they signed in to there the agent
    /// uses only after asking.
    person_sites: StdMutex<Vec<String>>,
    /// What each form a submit asked about sends, as the person's card
    /// shows it, by the form's token (threat model F7, specs/072 FR-004):
    /// the approved submit runs only while the form still sends that.
    forms: StdMutex<Vec<(String, Value)>>,
    /// The page's browser context: a window opened in it is the page's.
    context: String,
    /// The sessions of the frames and workers attached to, whose requests
    /// are paused as the page's are (specs/074 FR-007), with each one's
    /// target: a target is paused on one session only.
    children: StdMutex<HashMap<String, String>>,
    /// The windows the page opened that were taken to be closed, by
    /// target.
    windows: StdMutex<HashSet<String>>,
    /// The sessions of tab targets attached to as they start: the page
    /// under each is attached to from there.
    /// Each is held paused until the page under it has been taken (a
    /// window's requests paused first), so the page can't load before.
    tabs: StdMutex<HashMap<String, Arc<tokio::sync::Notify>>>,
    /// Where the main frame may go, and where it was stopped.
    guard: StdMutex<Guard>,
}

/// The most forms kept frozen for a page; the oldest goes first.
const FORMS_KEPT: usize = 32;

/// CDP's modifier bits: Alt 1, Ctrl 2, Shift 8. The person's command key
/// is Ctrl here: the browser runs on Linux.
fn modifiers(m: Mods) -> i64 {
    i64::from(m.alt) | i64::from(m.command) << 1 | i64::from(m.shift) << 3
}

/// A button's name and its bit in CDP's `buttons`.
fn button_of(b: Button) -> (&'static str, i64) {
    match b {
        Button::Left => ("left", 1),
        Button::Right => ("right", 2),
    }
}

/// An editing command as the key chord Chromium acts on (on Linux): its
/// key, code, virtual key code and modifiers.
pub fn edit_chord(e: Edit) -> (&'static str, &'static str, i64, i64) {
    const CTRL: i64 = 2;
    const SHIFT: i64 = 8;
    match e {
        Edit::SelectAll => ("a", "KeyA", 65, CTRL),
        Edit::Copy => ("c", "KeyC", 67, CTRL),
        Edit::Cut => ("x", "KeyX", 88, CTRL),
        Edit::Undo => ("z", "KeyZ", 90, CTRL),
        Edit::Redo => ("z", "KeyZ", 90, CTRL | SHIFT),
    }
}

enum BodyError {
    TooLarge,
    Failed,
}

fn header<'a>(headers: &'a Value, name: &str) -> &'a str {
    headers
        .as_array()
        .into_iter()
        .flatten()
        .find(|h| {
            h["name"]
                .as_str()
                .is_some_and(|n| n.eq_ignore_ascii_case(name))
        })
        .and_then(|h| h["value"].as_str())
        .unwrap_or("")
}

impl Page {
    /// Connects to the browser at `ws_url` and prepares its page.
    pub async fn open(ws_url: &str) -> Result<Arc<Page>, String> {
        let cdp = Cdp::connect(ws_url).await?;
        let targets = cdp.call("Target.getTargets", json!({})).await?;
        let found = targets["targetInfos"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|t| t["type"] == "page" && t["browserContextId"].is_string())
            .and_then(|t| {
                Some((
                    t["targetId"].as_str()?.to_string(),
                    t["browserContextId"].as_str()?.to_string(),
                ))
            });
        let (target, context) = match found {
            Some(t) => t,
            None => {
                let target = cdp
                    .call("Target.createTarget", json!({"url": "about:blank"}))
                    .await?["targetId"]
                    .as_str()
                    .ok_or("no page")?
                    .to_string();
                let info = cdp
                    .call("Target.getTargetInfo", json!({"targetId": target}))
                    .await?;
                let context = info["targetInfo"]["browserContextId"]
                    .as_str()
                    .unwrap_or("")
                    .to_string();
                (target, context)
            }
        };
        let page = cdp
            .call(
                "Target.attachToTarget",
                json!({"targetId": target, "flatten": true}),
            )
            .await?["sessionId"]
            .as_str()
            .ok_or("the page can't be attached to")?
            .to_string();
        // Downloads never land in the container: the gateway takes them.
        let _ = cdp
            .call("Browser.setDownloadBehavior", json!({"behavior": "deny"}))
            .await;
        let p = Arc::new(Page {
            cdp,
            target,
            page,
            world: Mutex::new(None),
            frames: broadcast::channel(4).0,
            marks: broadcast::channel(64).0,
            last_frame: StdMutex::new(None),
            viewers: AtomicUsize::new(0),
            taken: StdMutex::default(),
            main_frame: StdMutex::default(),
            place: StdMutex::default(),
            size: StdMutex::new(None),
            held: AtomicI64::new(0),
            sends: StdMutex::default(),
            person_sites: StdMutex::default(),
            forms: StdMutex::default(),
            context,
            children: StdMutex::default(),
            windows: StdMutex::default(),
            tabs: StdMutex::default(),
            guard: StdMutex::default(),
        });
        for m in ["Page.enable", "Runtime.enable"] {
            p.page_call(m, json!({})).await?;
        }
        if let Ok(tree) = p.page_call("Page.getFrameTree", json!({})).await {
            let frame = &tree["frameTree"]["frame"];
            p.moved(frame["id"].as_str(), frame["url"].as_str().unwrap_or(""));
        }
        p.fit().await;
        p.page_call(
            "Fetch.enable",
            // Every request at its start, so one that sends can be held
            // (F1); a document again at its response, for downloads.
            json!({"patterns": [
                {"urlPattern": "*", "requestStage": "Request"},
                {"urlPattern": "*", "resourceType": "Document", "requestStage": "Response"},
            ]}),
        )
        .await?;
        let me = Arc::downgrade(&p);
        let mut events = p.cdp.subscribe();
        tokio::spawn(async move {
            loop {
                let ev = match events.recv().await {
                    Ok(ev) => ev,
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => break,
                };
                let Some(p) = me.upgrade() else { break };
                match ev.session.as_deref() {
                    // The browser's own: a target it starts (a window, a
                    // service worker, a read's page).
                    None => {
                        if !p.on_target(&ev, false) && ev.method == "Target.targetCreated" {
                            p.on_created(&ev.params["targetInfo"]);
                        }
                    }
                    Some(s) if p.is_tab(s) => {
                        p.on_target(&ev, false);
                    }
                    Some(s) if s == p.page => {
                        if !p.on_target(&ev, true) {
                            p.on_event(ev).await;
                        }
                    }
                    Some(s) if p.is_child(s) => {
                        if !p.on_target(&ev, true) && ev.method == "Fetch.requestPaused" {
                            let (p, s) = (p.clone(), s.to_string());
                            tokio::spawn(async move { p.on_request(&s, ev.params).await });
                        }
                    }
                    Some(_) => {}
                }
            }
        });
        // Every target is attached to as it starts, waiting until its
        // requests are paused: the page's frames and workers, and the
        // browser's windows and service workers (specs/074).
        let _ = p.page_call("Target.setAutoAttach", auto_attach()).await;
        if let Err(e) = p
            .cdp
            .call("Target.setAutoAttach", auto_attach_browser())
            .await
        {
            tracing::warn!("the browser's windows can't be attached to as they start: {e}");
        }
        // A window no attach caught is still closed (`on_created`).
        let _ = p
            .cdp
            .call("Target.setDiscoverTargets", json!({"discover": true}))
            .await;
        Ok(p)
    }

    /// The session's call, with the usual time.
    async fn call_on(&self, session: &str, method: &str, params: Value) -> Result<Value, String> {
        self.cdp
            .call_in(Some(session), method, params, Duration::from_secs(30))
            .await
    }

    fn is_tab(&self, session: &str) -> bool {
        self.tab(session).is_some()
    }

    /// The hold on a tab attached to as it started, by its session.
    fn tab(&self, session: &str) -> Option<Arc<tokio::sync::Notify>> {
        self.tabs
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(session)
            .cloned()
    }

    /// Takes a window's target to be closed, once: whether it was new.
    fn take_window(&self, id: &str) -> bool {
        let mut w = self.windows.lock().unwrap_or_else(|p| p.into_inner());
        if w.len() >= WINDOWS_KEPT {
            w.clear();
        }
        w.insert(id.to_string())
    }

    /// A target the browser tells of: a window the page opened that no
    /// attach has caught within [`WINDOW_GRACE`] is closed as it is, and
    /// its address kept as stopped.
    fn on_created(self: &Arc<Self>, info: &Value) {
        let id = info["targetId"].as_str().unwrap_or("").to_string();
        let ours = info["browserContextId"].as_str() == Some(self.context.as_str());
        if info["type"] != "page" || id.is_empty() || id == self.target {
            return;
        }
        if !(ours || info["openerId"].is_string()) {
            return;
        }
        let p = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(WINDOW_GRACE).await;
            if !p.take_window(&id) {
                return;
            }
            let url = p
                .cdp
                .call("Target.getTargetInfo", json!({"targetId": id}))
                .await
                .ok()
                .and_then(|v| v["targetInfo"]["url"].as_str().map(String::from))
                .unwrap_or_default();
            let _ = p
                .cdp
                .call("Target.closeTarget", json!({"targetId": id}))
                .await;
            let _ = p.page_call("Page.bringToFront", json!({})).await;
            if ours && !url.is_empty() && url != "about:blank" {
                p.stop(&url);
            }
        });
    }

    fn is_child(&self, session: &str) -> bool {
        self.children
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .contains_key(session)
    }

    /// A target attached to, or one gone; `under_page`: told on the
    /// page's session or a child's, so the page's own. Whether `ev` was
    /// one of these.
    fn on_target(self: &Arc<Self>, ev: &Event, under_page: bool) -> bool {
        match ev.method.as_str() {
            "Target.attachedToTarget" => {}
            "Target.detachedFromTarget" => {
                if let Some(s) = ev.params["sessionId"].as_str() {
                    self.children
                        .lock()
                        .unwrap_or_else(|p| p.into_inner())
                        .remove(s);
                    let tab = self
                        .tabs
                        .lock()
                        .unwrap_or_else(|p| p.into_inner())
                        .remove(s);
                    if let Some(n) = tab {
                        n.notify_one();
                    }
                }
                return true;
            }
            _ => return false,
        }
        let info = &ev.params["targetInfo"];
        let Some(session) = ev.params["sessionId"].as_str().map(String::from) else {
            return true;
        };
        // A session someone asked for (the page's own, a read's), which
        // the browser tells its own session of too, is theirs: only one
        // the browser attached as the target started is the gateway's.
        // A page under a tab is told as not waiting, though its tab, which
        // the gateway holds, is: it is the gateway's all the same.
        let tab = ev.session.as_deref().and_then(|s| self.tab(s));
        if !under_page && tab.is_none() && ev.params["waitingForDebugger"] != json!(true) {
            return true;
        }
        let kind = info["type"].as_str().unwrap_or("");
        let id = info["targetId"].as_str().unwrap_or("").to_string();
        let ours = info["browserContextId"].as_str() == Some(self.context.as_str());
        let p = self.clone();
        let on = ev.session.clone();
        let parent = on.clone();
        // A target told twice (Chrome tells a page's service worker, or a
        // window it opens, to the browser and to the page) is taken once:
        // the second session is let go. Paused twice, a send let go on one
        // would be held again on the other.
        let let_go = |session: String| {
            let p = self.clone();
            tokio::spawn(async move {
                let _ = p
                    .cdp
                    .call_in(
                        on.as_deref(),
                        "Target.detachFromTarget",
                        json!({"sessionId": session}),
                        Duration::from_secs(30),
                    )
                    .await;
            });
        };
        if kind == "tab" {
            // A tab starts: the page under it is attached to as it starts
            // (a window's is closed), then the tab goes on.
            let ready = Arc::new(tokio::sync::Notify::new());
            self.tabs
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .insert(session.clone(), ready.clone());
            let windows = ours || info["openerId"].is_string();
            tokio::spawn(async move {
                // Not waited for: Chrome may answer only once the tab goes
                // on, and the page under it is told before that.
                let _ = p
                    .cdp
                    .send_in(Some(&session), "Target.setAutoAttach", auto_attach())
                    .await;
                // The tab goes on once the page under it is taken. If
                // Chrome tells of none within the wait, the agent's tab
                // (a window) is closed, never let go to load (specs/079
                // FR-005); another (a read's page) goes on.
                let caught = tokio::time::timeout(WINDOW_WAIT, ready.notified())
                    .await
                    .is_ok();
                if caught || !windows {
                    let _ = p
                        .call_on(&session, "Runtime.runIfWaitingForDebugger", json!({}))
                        .await;
                    return;
                }
                p.tabs
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .remove(&session);
                let url = p
                    .cdp
                    .call("Target.getTargetInfo", json!({"targetId": id}))
                    .await
                    .ok()
                    .and_then(|v| v["targetInfo"]["url"].as_str().map(String::from))
                    .unwrap_or_default();
                let _ = p
                    .cdp
                    .call("Target.closeTarget", json!({"targetId": id}))
                    .await;
                let _ = p.page_call("Page.bringToFront", json!({})).await;
                if ours && !url.is_empty() && url != "about:blank" {
                    p.stop(&url);
                }
            });
        } else if kind == "page" && id != self.target && (ours || info["openerId"].is_string()) {
            if self.take_window(&id) {
                tokio::spawn(async move { p.on_window(session, id, ours, tab).await });
            } else {
                let_go(session);
                if let Some(n) = tab {
                    n.notify_one();
                }
            }
        } else if under_page
            || matches!(
                kind,
                "iframe" | "worker" | "service_worker" | "shared_worker"
            )
        {
            // Its requests are paused as the page's are, then it runs.
            let again = {
                let mut c = self.children.lock().unwrap_or_else(|p| p.into_inner());
                let again = !id.is_empty() && c.values().any(|t| *t == id);
                if !again {
                    c.insert(session.clone(), id.clone());
                }
                again
            };
            if again {
                let_go(session);
                if let Some(n) = tab {
                    n.notify_one();
                }
                return true;
            }
            tokio::spawn(async move {
                let _ = p.call_on(&session, "Fetch.enable", every_request()).await;
                let _ = p
                    .call_on(&session, "Target.setAutoAttach", auto_attach())
                    .await;
                let _ = p
                    .call_on(&session, "Runtime.runIfWaitingForDebugger", json!({}))
                    .await;
                if let Some(n) = tab {
                    n.notify_one();
                }
            });
        } else {
            // The page itself, a read's page, anything else: it runs, and
            // is left to whoever drives it.
            if let Some(n) = tab {
                n.notify_one();
            }
            tokio::spawn(async move {
                let _ = p
                    .call_on(&session, "Runtime.runIfWaitingForDebugger", json!({}))
                    .await;
                let _ = p
                    .cdp
                    .call_in(
                        parent.as_deref(),
                        "Target.detachFromTarget",
                        json!({"sessionId": session}),
                        Duration::from_secs(30),
                    )
                    .await;
            });
        }
        true
    }

    pub fn is_closed(&self) -> bool {
        self.cdp.is_closed()
    }

    async fn page_call(&self, method: &str, params: Value) -> Result<Value, String> {
        self.cdp
            .call_in(Some(&self.page), method, params, Duration::from_secs(30))
            .await
    }

    async fn on_event(self: &Arc<Self>, ev: Event) {
        match ev.method.as_str() {
            "Fetch.requestPaused" => {
                let p = self.clone();
                let response = [
                    "responseStatusCode",
                    "responseHeaders",
                    "responseErrorReason",
                ]
                .iter()
                .any(|k| !ev.params[*k].is_null());
                if response {
                    tokio::spawn(async move { p.on_response(ev.params).await });
                } else {
                    let s = p.page.clone();
                    tokio::spawn(async move { p.on_request(&s, ev.params).await });
                }
            }
            "Page.screencastFrame" => {
                let id = ev.params["sessionId"].clone();
                let _ = self
                    .cdp
                    .call_in(
                        Some(&self.page),
                        "Page.screencastFrameAck",
                        json!({"sessionId": id}),
                        Duration::from_secs(5),
                    )
                    .await;
                if let Some(Ok(jpeg)) = ev.params["data"].as_str().map(|d| B64.decode(d)) {
                    let f = Arc::new(jpeg);
                    *self.last_frame.lock().unwrap_or_else(|p| p.into_inner()) = Some(f.clone());
                    let _ = self.frames.send(f);
                }
            }
            "Page.frameNavigated" if ev.params["frame"]["parentId"].is_null() => {
                *self.world.lock().await = None;
                let frame = &ev.params["frame"];
                // A page that didn't load is at the address it was sent to.
                let url = frame["unreachableUrl"]
                    .as_str()
                    .or(frame["url"].as_str())
                    .unwrap_or("");
                self.moved(frame["id"].as_str(), url);
            }
            "Page.navigatedWithinDocument" => {
                let main = self
                    .main_frame
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .clone();
                if ev.params["frameId"].as_str() == Some(main.as_str()) {
                    self.moved(None, ev.params["url"].as_str().unwrap_or(""));
                }
            }
            // A page's own dialog is the browser's window, which no
            // picture shows: nobody could answer it. Dismissed at once
            // ("no"); "leave this page?" is accepted, so a page never
            // holds a navigation (ADR 0050 d3).
            "Page.javascriptDialogOpening" => {
                let leave = ev.params["type"] == "beforeunload";
                let p = self.clone();
                tokio::spawn(async move {
                    let _ = p
                        .page_call("Page.handleJavaScriptDialog", json!({"accept": leave}))
                        .await;
                });
            }
            _ => {}
        }
    }

    /// The page is at `url` (and its main frame is `frame`, when said):
    /// kept, and told to the live view.
    fn moved(&self, frame: Option<&str>, url: &str) {
        if let Some(f) = frame {
            *self.main_frame.lock().unwrap_or_else(|p| p.into_inner()) = f.to_string();
        }
        *self.place.lock().unwrap_or_else(|p| p.into_inner()) = url.to_string();
        self.mark(Mark::Place(url.to_string()));
        // Where the person's own input took the page is theirs (F10).
        if self.person_driving() {
            self.note_person_site(url);
        }
    }

    /// Whether the person's input lets the page send now: they drive.
    fn person_driving(&self) -> bool {
        matches!(
            self.sends.lock().unwrap_or_else(|p| p.into_inner()).open,
            Some((until, None)) if until > Instant::now()
        )
    }

    /// The person was on `url` while they drove (F10): its host is kept
    /// until the person lets the agent use it.
    pub fn note_person_site(&self, url: &str) {
        if !(url.starts_with("https:") || url.starts_with("http:")) {
            return;
        }
        let host = host_of(url);
        if host.is_empty() {
            return;
        }
        let mut s = self.person_sites.lock().unwrap_or_else(|p| p.into_inner());
        if !s.contains(&host) {
            s.push(host);
        }
    }

    /// The hosts the person was on, until the person lets the agent use
    /// them (the feature keeps them in its rows too).
    pub fn person_sites(&self) -> Vec<String> {
        self.person_sites
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }

    /// What the form named `token` sends, as frozen when a submit first
    /// asked about it.
    pub fn frozen(&self, token: &str) -> Option<Value> {
        self.forms
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .iter()
            .find(|(t, _)| t == token)
            .map(|(_, v)| v.clone())
    }

    /// Freezes what the form named `token` sends.
    pub fn freeze(&self, token: &str, sends: Value) {
        let mut f = self.forms.lock().unwrap_or_else(|p| p.into_inner());
        f.retain(|(t, _)| t != token);
        if f.len() >= FORMS_KEPT {
            f.remove(0);
        }
        f.push((token.to_string(), sends));
    }

    /// Forgets the form named `token`.
    pub fn unfreeze(&self, token: &str) {
        self.forms
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .retain(|(t, _)| t != token);
    }

    /// The person let the agent use these hosts.
    pub fn forget_person_sites(&self, hosts: &[String]) {
        self.person_sites
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .retain(|h| !hosts.contains(h));
    }

    /// The page's address, as Chromium last said it.
    pub fn place(&self) -> String {
        self.place.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }

    fn mark(&self, m: Mark) {
        // No viewer: nobody to tell.
        let _ = self.marks.send(m);
    }

    /// The window sized around a page of `WIDTH` by `HEIGHT`, whatever
    /// the browser's own bars take, and the page brought to the front,
    /// which gives it the focus (there is no window manager to). Each
    /// step as far as the browser answers: one that can't still works.
    async fn fit(&self) {
        let window = self
            .cdp
            .call(
                "Browser.getWindowForTarget",
                json!({"targetId": self.target}),
            )
            .await
            .unwrap_or(Value::Null);
        let (w, h) = (
            window["bounds"]["width"].as_f64(),
            window["bounds"]["height"].as_f64(),
        );
        if let (Some(w), Some(h), Ok((vw, vh))) = (w, h, self.measure().await)
            && (vw != WIDTH || vh != HEIGHT)
        {
            let _ = self
                .cdp
                .call(
                    "Browser.setWindowBounds",
                    json!({"windowId": window["windowId"], "bounds": {
                        "width": (w + WIDTH - vw).round() as i64,
                        "height": (h + HEIGHT - vh).round() as i64}}),
                )
                .await;
            *self.size.lock().unwrap_or_else(|p| p.into_inner()) = None;
        }
        let _ = self.page_call("Page.bringToFront", json!({})).await;
    }

    /// A window a page opened (a link's `target`, `window.open`, a click
    /// with a modifier), attached to before it loads (specs/074 FR-004):
    /// its first document is failed, so nothing reaches its site, and the
    /// window closed; left open it would hide the page the agent drives
    /// and the live view shows (ADR 0050 d3). Its address is opened in
    /// the one page if the page may go there, and is otherwise kept as
    /// stopped. A window of a read's page (`ours` false) goes nowhere.
    async fn on_window(
        self: Arc<Self>,
        session: String,
        id: String,
        ours: bool,
        tab: Option<Arc<tokio::sync::Notify>>,
    ) {
        let mut events = self.cdp.subscribe();
        // Sent, not waited for: under a tab that waits, Chrome may answer
        // only once the tab goes on. The tab's own go-on is sent after
        // these, so the window's requests are paused before it loads.
        let enable = self
            .cdp
            .send_in(Some(&session), "Fetch.enable", documents())
            .await;
        let run = self
            .cdp
            .send_in(Some(&session), "Runtime.runIfWaitingForDebugger", json!({}))
            .await;
        if let Some(n) = tab {
            n.notify_one();
        }
        for (sent, method) in [
            (enable, "Fetch.enable"),
            (run, "Runtime.runIfWaitingForDebugger"),
        ] {
            // Not waited on: Chrome was seen to hold these answers while
            // the window's first request sat paused, so that request is
            // watched for at once.
            if let Ok(sent) = sent {
                let p = self.clone();
                tokio::spawn(async move {
                    let _ = p.cdp.answer(sent, method, Duration::from_secs(30)).await;
                });
            }
        }
        let first = tokio::time::timeout(WINDOW_WAIT, async {
            loop {
                match events.recv().await {
                    Ok(ev)
                        if ev.session.as_deref() == Some(session.as_str())
                            && ev.method == "Fetch.requestPaused" =>
                    {
                        let url = ev.params["request"]["url"].as_str().unwrap_or("");
                        return Some((ev.params["requestId"].clone(), url.to_string()));
                    }
                    Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => {}
                    Err(broadcast::error::RecvError::Closed) => return None,
                }
            }
        })
        .await
        .ok()
        .flatten();
        if let Some((rid, _)) = &first {
            let _ = self
                .call_on(
                    &session,
                    "Fetch.failRequest",
                    json!({"requestId": rid, "errorReason": "BlockedByClient"}),
                )
                .await;
        }
        let _ = self
            .cdp
            .call("Target.closeTarget", json!({"targetId": id}))
            .await;
        let _ = self.page_call("Page.bringToFront", json!({})).await;
        let Some((_, url)) = first.filter(|_| ours) else {
            return;
        };
        if sites::check_url(&url).is_ok() && self.may_go(&url) {
            self.go(&url);
        } else {
            self.stop(&url);
        }
    }

    /// The sites the page's main frame may go to: those opened in the
    /// agent's chat, and not those the person was on (`persons`, and the
    /// page's own), as the agent's call gives them (specs/074 FR-001).
    pub fn guard(&self, opened: Vec<String>, persons: Vec<String>) {
        let mut g = self.guard.lock().unwrap_or_else(|p| p.into_inner());
        g.opened = opened;
        g.persons = persons;
        g.again = None;
    }

    /// Whether the main frame may go to `url` now: the page may send
    /// there (the person drives, or an approved submit or login sends
    /// there), or it is a site opened in the chat the person wasn't on.
    pub fn may_go(&self, url: &str) -> bool {
        let host = host_of(url);
        if host.is_empty() {
            return false;
        }
        if self
            .sends
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .open_to(&host)
        {
            return true;
        }
        let persons = self.person_sites();
        let g = self.guard.lock().unwrap_or_else(|p| p.into_inner());
        // The load the person asked for again, on its own site.
        // (That site, a subdomain of it, or the bare name a `www.`
        // address goes on to: never another parent.)
        if let Some((site, until)) = &g.again
            && Instant::now() < *until
            && (sites::covered(&host, std::slice::from_ref(site))
                || site.strip_prefix("www.") == Some(host.as_str()))
        {
            return true;
        }
        !persons
            .iter()
            .chain(g.persons.iter())
            .any(|s| sites::related(&host, s))
            && sites::covered(&host, &g.opened)
    }

    /// The main frame was stopped on its way to `url`.
    fn stop(&self, url: &str) {
        let mut g = self.guard.lock().unwrap_or_else(|p| p.into_inner());
        if g.stopped.iter().any(|u| u == url) {
            return;
        }
        if g.stopped.len() >= STOPPED_KEPT {
            g.stopped.remove(0);
        }
        g.stopped.push(url.to_string());
    }

    /// The addresses stopped since they were last taken.
    pub fn stopped(&self) -> Vec<String> {
        self.guard
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .stopped
            .clone()
    }

    /// The addresses stopped, taken: a reply names them once.
    pub fn take_stopped(&self) -> Vec<String> {
        std::mem::take(&mut self.guard.lock().unwrap_or_else(|p| p.into_inner()).stopped)
    }

    /// A request to `host` was failed for too long an address.
    fn note_long(&self, host: &str) {
        let mut g = self.guard.lock().unwrap_or_else(|p| p.into_inner());
        if g.long.iter().any(|h| h == host) {
            return;
        }
        if g.long.len() >= STOPPED_KEPT {
            g.long.remove(0);
        }
        g.long.push(host.to_string());
    }

    /// The hosts of the requests failed for too long an address since
    /// they were last taken: a reply names them once.
    pub fn take_long(&self) -> Vec<String> {
        std::mem::take(&mut self.guard.lock().unwrap_or_else(|p| p.into_inner()).long)
    }

    fn refuse(&self, why: String) {
        self.taken
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .refuse(why);
    }

    /// A request at its start: one that only fetches goes on (the egress
    /// port still checks where); one that sends goes on only while the
    /// page may send there, and is otherwise held until the person says.
    /// The page's own document going to a site it may not is failed
    /// there, and its address kept (specs/074 FR-001); so is a request
    /// whose address is too long, unless the page may send there now,
    /// and its host kept (specs/079 FR-002). `session` is the one it was
    /// paused on: the page's, a frame's or a worker's.
    async fn on_request(&self, session: &str, p: Value) {
        let id = p["requestId"].clone();
        let url = p["request"]["url"].as_str().unwrap_or("");
        let main = {
            let m = self.main_frame.lock().unwrap_or_else(|p| p.into_inner());
            p["frameId"]
                .as_str()
                .is_some_and(|f| f == m.as_str() || f == self.target)
        };
        if session == self.page && p["resourceType"] == "Document" && main && !self.may_go(url) {
            self.stop(url);
            let _ = self
                .call_on(
                    session,
                    "Fetch.failRequest",
                    json!({"requestId": id, "errorReason": "BlockedByClient"}),
                )
                .await;
            return;
        }
        let method = p["request"]["method"].as_str().unwrap_or("GET").to_string();
        let to = host_of(url);
        let open = || {
            self.sends
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .open_to(&to)
        };
        if too_long(url) && !open() {
            self.note_long(&to);
            let _ = self
                .call_on(
                    session,
                    "Fetch.failRequest",
                    json!({"requestId": id, "errorReason": "BlockedByClient"}),
                )
                .await;
            return;
        }
        // Goes on, is held, or (too many held already) fails.
        let go = if sends(&p["request"]) {
            let mut s = self.sends.lock().unwrap_or_else(|p| p.into_inner());
            if s.open_to(&to) {
                Some(true)
            } else {
                let held = s.hold(Held {
                    id: id.clone(),
                    session: session.to_string(),
                    method: method.to_ascii_uppercase(),
                    to,
                    reported: false,
                });
                (!held).then_some(false)
            }
        } else {
            Some(true)
        };
        let _ = match go {
            Some(true) => {
                self.call_on(session, "Fetch.continueRequest", json!({"requestId": id}))
                    .await
            }
            Some(false) => {
                self.call_on(
                    session,
                    "Fetch.failRequest",
                    json!({"requestId": id, "errorReason": "BlockedByClient"}),
                )
                .await
            }
            None => return,
        };
    }

    /// The page's address as the browser process has it (threat model
    /// F30): what the gateway checks a site against, never what a script
    /// in the page says its location is.
    pub async fn url_now(&self) -> Result<String, String> {
        let v = self
            .cdp
            .call("Target.getTargetInfo", json!({"targetId": self.target}))
            .await?;
        Ok(v["targetInfo"]["url"].as_str().unwrap_or("").to_string())
    }

    /// A WebSocket the page opens to `host`, which Fetch never sees and
    /// the egress port hands here (threat model F1, ADR 0070 d1): it opens
    /// as a send does, at once while the page may send there, and is
    /// otherwise held with the sends until the person says. Open, it stays
    /// open until what let it closes (specs/079 FR-004). With
    /// [`HELD_MAX`] sends held already it is refused.
    pub async fn hold_socket(&self, host: &str) -> Option<Until> {
        let to = host.trim_end_matches('.').to_ascii_lowercase();
        let rx = {
            let mut s = self.sends.lock().unwrap_or_else(|p| p.into_inner());
            if s.open_to(&to) {
                let under = match s.open {
                    Some((_, None)) => Under::Person,
                    _ => Under::Agent,
                };
                return Some(s.live(under));
            }
            let n = s.next_socket;
            // Too many held already: this one is refused.
            if !s.hold(Held {
                id: json!({"socket": n}),
                session: String::new(),
                method: WEBSOCKET.into(),
                to,
                reported: false,
            }) {
                return None;
            }
            s.next_socket += 1;
            let (tx, rx) = oneshot::channel();
            s.sockets.insert(n, tx);
            rx
        };
        rx.await.ok().flatten()
    }

    /// Answers held requests: a WebSocket at the egress port, any other
    /// through Fetch.
    async fn answer_held(&self, held: Vec<Held>, go: bool) {
        for h in held {
            if let Some(n) = h.id["socket"].as_u64() {
                let mut s = self.sends.lock().unwrap_or_else(|p| p.into_inner());
                if let Some(tx) = s.sockets.remove(&n) {
                    let _ = tx.send(go.then(|| s.live(Under::Released)));
                }
            } else if go {
                let _ = self
                    .call_on(
                        &h.session,
                        "Fetch.continueRequest",
                        json!({"requestId": h.id}),
                    )
                    .await;
            } else {
                let _ = self
                    .call_on(
                        &h.session,
                        "Fetch.failRequest",
                        json!({"requestId": h.id, "errorReason": "BlockedByClient"}),
                    )
                    .await;
            }
        }
    }

    /// The page may send to `host` (or anywhere, with `None`) for `ttl`.
    pub fn open_sends(&self, host: Option<&str>, ttl: Duration) {
        self.sends.lock().unwrap_or_else(|p| p.into_inner()).open =
            Some((Instant::now() + ttl, host.map(str::to_ascii_lowercase)));
    }

    /// The page may send nowhere without asking again: the WebSockets
    /// opened while it could close (specs/079 FR-004).
    pub fn close_sends(&self) {
        let mut s = self.sends.lock().unwrap_or_else(|p| p.into_inner());
        s.open = None;
        s.close_live(|u| u != Under::Released);
    }

    /// The person handed the browser back: what their input let the page
    /// send ends now (specs/074 FR-006), and the WebSockets it let open
    /// close (specs/079 FR-004). An approved submit's or login's window,
    /// to its one host, is the agent's and stays.
    pub fn close_person_sends(&self) {
        let mut s = self.sends.lock().unwrap_or_else(|p| p.into_inner());
        if matches!(s.open, Some((_, None))) {
            s.open = None;
        }
        s.close_live(|u| u == Under::Person);
    }

    /// The sends held now, each marked as told to the agent.
    pub fn held_sends(&self) -> Vec<Held> {
        let mut s = self.sends.lock().unwrap_or_else(|p| p.into_inner());
        for h in &mut s.held {
            h.reported = true;
        }
        s.held.clone()
    }

    /// Lets the held sends to `host` go on; how many there were.
    pub async fn release_sends(&self, host: &str) -> usize {
        let host = host.trim_end_matches('.').to_ascii_lowercase();
        let go: Vec<Held> = {
            let mut s = self.sends.lock().unwrap_or_else(|p| p.into_inner());
            let (go, keep) = s.held.drain(..).partition(|h| h.to == host);
            s.held = keep;
            go
        };
        let n = go.len();
        self.answer_held(go, true).await;
        n
    }

    /// The held sends the agent was told of and moved on from fail: the
    /// page sees a network error, and nothing was sent. The WebSockets the
    /// person let go with `browser.send` close (specs/079 FR-004).
    pub async fn drop_told_sends(&self) {
        let gone: Vec<Held> = {
            let mut s = self.sends.lock().unwrap_or_else(|p| p.into_inner());
            s.close_live(|u| u == Under::Released);
            let (gone, keep) = s.held.drain(..).partition(|h| h.reported);
            s.held = keep;
            gone
        };
        self.answer_held(gone, false).await;
    }

    /// A document response: taken as a download, or passed on to the page.
    async fn on_response(&self, p: Value) {
        let id = p["requestId"].clone();
        let headers = &p["responseHeaders"];
        let disposition = header(headers, "content-disposition");
        let content_type = header(headers, "content-type");
        let url = p["request"]["url"].as_str().unwrap_or("");
        if !downloads::is_download(disposition, content_type) {
            let _ = self
                .page_call("Fetch.continueRequest", json!({"requestId": id}))
                .await;
            return;
        }
        let name = downloads::name(disposition, url);
        let fail = || async {
            let _ = self
                .page_call(
                    "Fetch.failRequest",
                    json!({"requestId": id, "errorReason": "Aborted"}),
                )
                .await;
        };
        let Some(mime) = downloads::kind(content_type, &name) else {
            self.refuse(format!("{name}: that kind of file isn't allowed"));
            return fail().await;
        };
        let declared: u64 = header(headers, "content-length").parse().unwrap_or(0);
        if declared > downloads::MAX_BYTES {
            self.refuse(format!("{name}: {TOO_LARGE}"));
            return fail().await;
        }
        // The captures waiting for the agent's next reply are limited
        // (issue #189): with no room left, nothing of the body is read.
        let room = self.taken.lock().unwrap_or_else(|p| p.into_inner()).room();
        let Some(room) = room.filter(|r| declared <= *r) else {
            self.refuse(format!("{name}: {TOO_MANY}"));
            return fail().await;
        };
        // Read as a stream, 1 MB at a time, stopping past the room left: a
        // server may not say the size (research.md R9).
        match self.read_body(&id, room).await {
            Ok(bytes) => {
                let mut t = self.taken.lock().unwrap_or_else(|p| p.into_inner());
                let c = Captured {
                    name,
                    mime: mime.to_string(),
                    bytes,
                };
                if let Err(c) = t.hold(c) {
                    t.refuse(format!("{}: {TOO_MANY}", c.name));
                }
            }
            Err(BodyError::TooLarge) if room < downloads::MAX_BYTES => {
                self.refuse(format!("{name}: {TOO_MANY}"));
            }
            Err(BodyError::TooLarge) => {
                self.refuse(format!("{name}: {TOO_LARGE}"));
            }
            Err(BodyError::Failed) => {
                self.refuse(format!("{name}: the download didn't arrive"));
            }
        }
        fail().await;
    }

    /// A paused response's body through a stream, in pieces small enough
    /// for one CDP message each, refused past `limit` bytes.
    async fn read_body(&self, id: &Value, limit: u64) -> Result<Vec<u8>, BodyError> {
        let handle = self
            .page_call("Fetch.takeResponseBodyAsStream", json!({"requestId": id}))
            .await
            .map_err(|_| BodyError::Failed)?["stream"]
            .clone();
        let mut out = Vec::new();
        let result = loop {
            let chunk = match self
                .page_call("IO.read", json!({"handle": handle, "size": 1024 * 1024}))
                .await
            {
                Ok(c) => c,
                Err(_) => break Err(BodyError::Failed),
            };
            let data = chunk["data"].as_str().unwrap_or("");
            if chunk["base64Encoded"] == true {
                match B64.decode(data) {
                    Ok(b) => out.extend_from_slice(&b),
                    Err(_) => break Err(BodyError::Failed),
                }
            } else {
                out.extend_from_slice(data.as_bytes());
            }
            if out.len() as u64 > limit {
                break Err(BodyError::TooLarge);
            }
            if chunk["eof"] == true {
                break Ok(out);
            }
        };
        let _ = self.page_call("IO.close", json!({"handle": handle})).await;
        result
    }

    /// The downloads taken, and the refusals, since the last call.
    pub fn take_downloads(&self) -> (Vec<Captured>, Vec<String>) {
        self.taken.lock().unwrap_or_else(|p| p.into_inner()).take()
    }

    /// The gateway's isolated world in the current document.
    async fn world(&self) -> Result<i64, String> {
        let tree = self.page_call("Page.getFrameTree", json!({})).await?;
        let frame = &tree["frameTree"]["frame"];
        let loader = frame["loaderId"].as_str().unwrap_or("").to_string();
        let mut w = self.world.lock().await;
        if let Some((l, id)) = w.as_ref()
            && *l == loader
        {
            return Ok(*id);
        }
        let ctx = self
            .page_call(
                "Page.createIsolatedWorld",
                json!({"frameId": frame["id"], "worldName": "sesh", "grantUniveralAccess": false}),
            )
            .await?["executionContextId"]
            .as_i64()
            .ok_or("no script context")?;
        *w = Some((loader, ctx));
        Ok(ctx)
    }

    /// Runs one of `PAGE_JS`'s operations: `op` is the gateway's, `args`
    /// plain values. An `error` it returns is its own fixed words.
    pub async fn run(&self, op: &str, args: Value) -> Result<Value, String> {
        let mut last = String::new();
        for _ in 0..3 {
            let ctx = self.world().await?;
            let expr = expression(op, &args);
            let r = self
                .page_call(
                    "Runtime.evaluate",
                    json!({"expression": expr, "contextId": ctx, "returnByValue": true, "awaitPromise": false}),
                )
                .await;
            match r {
                Ok(v) if v.get("exceptionDetails").is_none() => {
                    let out = v["result"]["value"].clone();
                    if let Some(e) = out.get("error").and_then(Value::as_str) {
                        return Err(e.to_string());
                    }
                    return Ok(out);
                }
                // The document changed under it: a new world next time.
                Ok(_) => last = "script error".into(),
                Err(e) => last = e,
            }
            *self.world.lock().await = None;
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        Err(format!("the page couldn't be read ({last})"))
    }

    /// Waits until the document has loaded, up to `limit`.
    pub async fn settle(&self, limit: Duration) {
        let start = Instant::now();
        tokio::time::sleep(Duration::from_millis(250)).await;
        while start.elapsed() < limit {
            if let Ok(v) = self.run("ready", json!({})).await
                && v["state"] == "complete"
            {
                return;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }

    /// Opens `url` in the agent's page.
    pub async fn navigate(&self, url: &str, timeout: Duration) -> Result<(), String> {
        let r = self.page_call("Page.navigate", json!({"url": url})).await?;
        if let Some(e) = r["errorText"].as_str()
            && !e.is_empty()
            && e != "net::ERR_ABORTED"
        {
            return Err("the page didn't load".into());
        }
        self.settle(timeout).await;
        Ok(())
    }

    /// Opens `url` without waiting for it: the person's own navigation,
    /// which must not hold their window. A page that doesn't load shows
    /// the browser's own page for that.
    pub fn go(self: &Arc<Self>, url: &str) {
        let (p, url) = (self.clone(), url.to_string());
        tokio::spawn(async move {
            let _ = p.page_call("Page.navigate", json!({"url": url})).await;
        });
    }

    /// The person asks for `url` again (specs/126 FR-014): the main
    /// frame may go to its site for this load, whatever the agent's
    /// chat has opened, and it is opened without waiting. No sends are
    /// opened and no site is noted as the person's: they typed nothing.
    pub fn again(self: &Arc<Self>, url: &url::Url) {
        let site = host_of(url.as_str());
        self.guard.lock().unwrap_or_else(|p| p.into_inner()).again =
            Some((site, Instant::now() + AGAIN));
        self.go(url.as_str());
    }

    /// The page is put away (specs/126 FR-012): what it could send is
    /// closed and it loads the blank page. The browser keeps its one
    /// page (ADR 0050 d3).
    pub async fn blank(&self) {
        self.close_sends();
        self.guard.lock().unwrap_or_else(|p| p.into_inner()).again = None;
        let _ = self
            .page_call("Page.navigate", json!({"url": "about:blank"}))
            .await;
    }

    /// The history entry `by` steps from this one (-1 is back): its id
    /// and address, or none there.
    pub async fn history(&self, by: i64) -> Result<Option<(i64, String)>, String> {
        let h = self
            .page_call("Page.getNavigationHistory", json!({}))
            .await?;
        let at = h["currentIndex"].as_i64().unwrap_or(0) + by;
        let entry = usize::try_from(at).ok().and_then(|i| h["entries"].get(i));
        Ok(entry.and_then(|e| {
            Some((
                e["id"].as_i64()?,
                e["url"].as_str().unwrap_or("").to_string(),
            ))
        }))
    }

    /// Goes to a history entry `history` gave.
    pub async fn to_entry(&self, id: i64) -> Result<(), String> {
        self.page_call("Page.navigateToHistoryEntry", json!({"entryId": id}))
            .await
            .map(|_| ())
    }

    pub async fn reload(&self) -> Result<(), String> {
        self.page_call("Page.reload", json!({})).await.map(|_| ())
    }

    /// One mouse event. `button` is the one that changed (none for a
    /// move), `buttons` every one held.
    async fn mouse(
        &self,
        kind: &str,
        (x, y): (f64, f64),
        button: &str,
        buttons: i64,
        count: u8,
        mods: Mods,
    ) -> Result<(), String> {
        self.page_call(
            "Input.dispatchMouseEvent",
            json!({"type": kind, "x": x, "y": y, "button": button, "buttons": buttons,
                "clickCount": count, "modifiers": modifiers(mods)}),
        )
        .await
        .map(|_| ())
    }

    /// The agent's click at a point of the page, which the live view is
    /// told first, so its pointer is there when the page answers.
    pub async fn click_at(&self, x: f64, y: f64) -> Result<(), String> {
        self.point(x, y, true).await;
        // Whatever a takeover left held is let go.
        self.held.store(0, Ordering::SeqCst);
        let none = Mods::default();
        self.mouse("mouseMoved", (x, y), "none", 0, 0, none).await?;
        self.mouse("mousePressed", (x, y), "left", 1, 1, none)
            .await?;
        self.mouse("mouseReleased", (x, y), "left", 0, 1, none)
            .await
    }

    /// Tells the live view the pointer went to a point of the page (CSS
    /// pixels), if anyone is watching. Nothing is done to the page.
    pub async fn point(&self, x: f64, y: f64, click: bool) {
        if self.marks.receiver_count() == 0 {
            return;
        }
        if let Ok((w, h)) = self.viewport().await
            && w > 0.0
            && h > 0.0
        {
            self.mark(Mark::Pointer {
                fx: (x / w).clamp(0.0, 1.0),
                fy: (y / h).clamp(0.0, 1.0),
                click,
            });
        }
    }

    /// The person's pointer, at a fraction of the page: moved, with what
    /// they hold.
    pub async fn move_to(&self, fx: f64, fy: f64) -> Result<(), String> {
        let (w, h) = self.viewport().await?;
        let held = self.held.load(Ordering::SeqCst);
        let button = match held {
            1 => "left",
            2 => "right",
            _ => "none",
        };
        self.mark(Mark::Pointer {
            fx,
            fy,
            click: false,
        });
        self.mouse(
            "mouseMoved",
            (fx * w, fy * h),
            button,
            held,
            0,
            Mods::default(),
        )
        .await
    }

    /// The person presses a button.
    pub async fn press(
        &self,
        (fx, fy): (f64, f64),
        b: Button,
        count: u8,
        mods: Mods,
    ) -> Result<(), String> {
        let (w, h) = self.viewport().await?;
        let (name, bit) = button_of(b);
        self.held.store(bit, Ordering::SeqCst);
        self.mark(Mark::Pointer {
            fx,
            fy,
            click: true,
        });
        self.mouse("mousePressed", (fx * w, fy * h), name, bit, count, mods)
            .await
    }

    /// And lets it go.
    pub async fn release(
        &self,
        (fx, fy): (f64, f64),
        b: Button,
        count: u8,
        mods: Mods,
    ) -> Result<(), String> {
        let (w, h) = self.viewport().await?;
        self.held.store(0, Ordering::SeqCst);
        self.mouse(
            "mouseReleased",
            (fx * w, fy * h),
            button_of(b).0,
            0,
            count,
            mods,
        )
        .await
    }

    pub async fn insert_text(&self, text: &str) -> Result<(), String> {
        self.page_call("Input.insertText", json!({"text": text}))
            .await
            .map(|_| ())
    }

    /// Presses and lets go of a key: `code` is its place on the
    /// keyboard, `modifiers` CDP's bits.
    async fn chord(
        &self,
        (key, code, vk): (&str, &str, i64),
        text: Option<&str>,
        modifiers: i64,
    ) -> Result<(), String> {
        let mut down = json!({"type": if text.is_some() { "keyDown" } else { "rawKeyDown" },
            "key": key, "code": code, "windowsVirtualKeyCode": vk, "modifiers": modifiers});
        if let Some(t) = text {
            down["text"] = json!(t);
        }
        self.page_call("Input.dispatchKeyEvent", down).await?;
        self.page_call(
            "Input.dispatchKeyEvent",
            json!({"type": "keyUp", "key": key, "code": code, "windowsVirtualKeyCode": vk,
                "modifiers": modifiers}),
        )
        .await
        .map(|_| ())
    }

    /// Presses and lets go of a special key, with what is held.
    pub async fn key(
        &self,
        key: sesh_gateway_core::sessions::Key,
        mods: Mods,
    ) -> Result<(), String> {
        let (vk, text) = key_code(key);
        // With the command key or Alt held, a key types nothing.
        let text = text.filter(|_| !mods.command && !mods.alt);
        self.chord((key.name(), key.name(), vk), text, modifiers(mods))
            .await
    }

    /// One of the editing commands, as its chord.
    pub async fn edit(&self, e: Edit) -> Result<(), String> {
        let (key, code, vk, modifiers) = edit_chord(e);
        self.chord((key, code, vk), None, modifiers).await
    }

    /// The page's visible size in CSS pixels, for the live view's input
    /// and marks: asked at most once a second.
    pub async fn viewport(&self) -> Result<(f64, f64), String> {
        let kept = *self.size.lock().unwrap_or_else(|p| p.into_inner());
        if let Some((at, size)) = kept
            && at.elapsed() < Duration::from_secs(1)
        {
            return Ok(size);
        }
        let size = self.measure().await?;
        *self.size.lock().unwrap_or_else(|p| p.into_inner()) = Some((Instant::now(), size));
        Ok(size)
    }

    async fn measure(&self) -> Result<(f64, f64), String> {
        let m = self.page_call("Page.getLayoutMetrics", json!({})).await?;
        let v = &m["cssVisualViewport"];
        Ok((
            v["clientWidth"].as_f64().unwrap_or(WIDTH),
            v["clientHeight"].as_f64().unwrap_or(HEIGHT),
        ))
    }

    /// The wheel, at a fraction of the page.
    pub async fn scroll(&self, (fx, fy): (f64, f64), dx: f64, dy: f64) -> Result<(), String> {
        let (w, h) = self.viewport().await?;
        self.page_call(
            "Input.dispatchMouseEvent",
            json!({"type": "mouseWheel", "x": fx * w, "y": fy * h, "deltaX": dx, "deltaY": dy}),
        )
        .await
        .map(|_| ())
    }

    /// A viewer joined: the pictures start with the first.
    pub async fn add_viewer(&self) -> Result<(), String> {
        if self.viewers.fetch_add(1, Ordering::SeqCst) == 0 {
            self.page_call(
                "Page.startScreencast",
                json!({"format": "jpeg", "quality": 60, "maxWidth": WIDTH as i64, "maxHeight": HEIGHT as i64, "everyNthFrame": 1}),
            )
            .await?;
        }
        Ok(())
    }

    /// A viewer left. If it was the window that drove, whatever it held
    /// down is let go.
    pub async fn remove_viewer(&self) {
        self.held.store(0, Ordering::SeqCst);
        if self
            .viewers
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
            == Ok(1)
        {
            let _ = self.page_call("Page.stopScreencast", json!({})).await;
        }
    }

    /// The latest picture, or a one-off one.
    pub async fn picture(&self) -> Option<Vec<u8>> {
        if let Some(f) = self
            .last_frame
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
        {
            return Some(f.as_ref().clone());
        }
        self.shot().await
    }

    /// A picture of the page as it is now, taken now (specs/126
    /// FR-003): never the live view's kept frame, which is as old as the
    /// last time someone watched.
    pub async fn shot(&self) -> Option<Vec<u8>> {
        let v = self
            .page_call(
                "Page.captureScreenshot",
                json!({"format": "jpeg", "quality": 60}),
            )
            .await
            .ok()?;
        B64.decode(v["data"].as_str().unwrap_or("")).ok()
    }
}

/// The one expression ever evaluated: `PAGE_JS` with one of its fixed
/// operations and plain arguments.
fn expression(op: &str, args: &Value) -> String {
    format!("({PAGE_JS})({}, {})", json!(op), args)
}

/// Chromium's proxy rules for the egress port at `proxy`
/// (`http://host:port`), as `deploy/browser/start.sh` gives the agent's
/// own browser: http and https through it as an HTTP proxy, and
/// WebSockets, which Chromium sends to the `socks=` proxy, through it as
/// SOCKS5 (specs/072 FR-001).
pub fn proxy_rules(proxy: &str) -> String {
    let at = proxy.strip_prefix("http://").unwrap_or(proxy);
    format!("http={proxy};https={proxy};socks=socks5://{at}")
}

/// What a read came back with.
#[derive(Debug)]
pub enum Read {
    /// The page's main text as Markdown, and where it was.
    Page(Value),
    /// The page went on to a site it wasn't given, and was stopped at this
    /// address before anything reached it (specs/074 FR-005).
    Stopped(String),
}

/// Reads `url` in a fresh browser context that shares nothing with the
/// agent's profile, through `proxy` (the egress port), and disposes of it:
/// the page's main text as Markdown, at most `max_bytes` of it. Its main
/// frame goes only to `sites` (or their subdomains): a document for any
/// other is failed at Fetch's pause, and the read is `Read::Stopped`; the
/// address it ends at is checked as one the agent names. Nothing the page,
/// its frames or its workers send leaves (specs/079 FR-001).
pub async fn read_fresh(
    cdp: &Cdp,
    proxy: &str,
    url: &str,
    sites: &[String],
    max_bytes: usize,
    timeout: Duration,
) -> Result<Read, String> {
    let ctx = cdp
        .call(
            "Target.createBrowserContext",
            json!({"disposeOnDetach": true, "proxyServer": proxy_rules(proxy),
                "proxyBypassList": "<-loopback>"}),
        )
        .await?["browserContextId"]
        .as_str()
        .ok_or("no browser context")?
        .to_string();
    let out = async {
        let _ = cdp
            .call(
                "Browser.setDownloadBehavior",
                json!({"behavior": "deny", "browserContextId": ctx}),
            )
            .await;
        let target = cdp
            .call(
                "Target.createTarget",
                json!({"url": "about:blank", "browserContextId": ctx}),
            )
            .await?["targetId"]
            .as_str()
            .ok_or("no page")?
            .to_string();
        let sess = cdp
            .call(
                "Target.attachToTarget",
                json!({"targetId": target, "flatten": true}),
            )
            .await?["sessionId"]
            .as_str()
            .ok_or("the page can't be attached to")?
            .to_string();
        let call = |m: &'static str, p: Value| {
            let sess = sess.clone();
            async move {
                cdp.call_in(Some(&sess), m, p, Duration::from_secs(30))
                    .await
            }
        };
        // Every request of the read's page waits at Fetch's pause, and its
        // frames' and workers', each attached to as it starts. A document
        // in its main frame for a site it wasn't given is stopped
        // (specs/074); a send, a frame's document for such a site and an
        // address too long are failed (specs/079 FR-001).
        let tree = call("Page.getFrameTree", json!({})).await?;
        let main = tree["frameTree"]["frame"]["id"]
            .as_str()
            .unwrap_or(&target)
            .to_string();
        let stopped: Arc<StdMutex<Option<String>>> = Arc::default();
        let mut events = cdp.subscribe();
        let (c, on, given, kept) = (cdp.clone(), sess.clone(), sites.to_vec(), stopped.clone());
        let pauses = tokio::spawn(async move {
            // The read's sessions: its page's, and its frames' and workers'.
            let mut reads = HashSet::from([on.clone()]);
            loop {
                let ev = match events.recv().await {
                    Ok(ev) => ev,
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => break,
                };
                let Some(at) = ev.session.clone().filter(|s| reads.contains(s)) else {
                    continue;
                };
                match ev.method.as_str() {
                    "Target.attachedToTarget" => {
                        let Some(child) = ev.params["sessionId"].as_str().map(String::from) else {
                            continue;
                        };
                        reads.insert(child.clone());
                        let c = c.clone();
                        tokio::spawn(async move {
                            for (m, p) in [
                                ("Fetch.enable", every_request()),
                                ("Target.setAutoAttach", auto_attach()),
                                ("Runtime.runIfWaitingForDebugger", json!({})),
                            ] {
                                let _ =
                                    c.call_in(Some(&child), m, p, Duration::from_secs(30)).await;
                            }
                        });
                    }
                    "Target.detachedFromTarget" => {
                        if let Some(gone) = ev.params["sessionId"].as_str() {
                            reads.remove(gone);
                        }
                    }
                    "Fetch.requestPaused" => {
                        let req = &ev.params["request"];
                        let to = req["url"].as_str().unwrap_or("");
                        let doc = ev.params["resourceType"] == "Document";
                        let in_main =
                            at == on && ev.params["frameId"].as_str() == Some(main.as_str());
                        let elsewhere = !sites::covered(&host_of(to), &given);
                        let fail = if doc && in_main && elsewhere {
                            kept.lock()
                                .unwrap_or_else(|p| p.into_inner())
                                .get_or_insert_with(|| to.to_string());
                            true
                        } else {
                            sends(req) || too_long(to) || (doc && elsewhere)
                        };
                        let id = ev.params["requestId"].clone();
                        let (m, p) = if fail {
                            (
                                "Fetch.failRequest",
                                json!({"requestId": id, "errorReason": "BlockedByClient"}),
                            )
                        } else {
                            ("Fetch.continueRequest", json!({"requestId": id}))
                        };
                        // Answered apart, so the read's end can't cut it short.
                        let c = c.clone();
                        tokio::spawn(async move {
                            let _ = c.call_in(Some(&at), m, p, Duration::from_secs(30)).await;
                        });
                    }
                    _ => {}
                }
            }
        });
        let stop = || stopped.lock().unwrap_or_else(|p| p.into_inner()).clone();
        let r = async {
            call("Fetch.enable", every_request()).await?;
            call("Target.setAutoAttach", auto_attach()).await?;
            let nav = call("Page.navigate", json!({"url": url})).await?;
            if let Some(at) = stop() {
                return Ok(Read::Stopped(at));
            }
            if nav["errorText"].as_str().is_some_and(|e| !e.is_empty()) {
                return Err("the page didn't load".to_string());
            }
        let start = Instant::now();
        loop {
            let r = call(
                "Runtime.evaluate",
                json!({"expression": expression("ready", &json!({})), "returnByValue": true}),
            )
            .await;
            if r.as_ref()
                .is_ok_and(|v| v["result"]["value"]["state"] == "complete")
                || start.elapsed() > timeout
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        let frame = call("Page.getFrameTree", json!({})).await?;
        let world = call(
            "Page.createIsolatedWorld",
            json!({"frameId": frame["frameTree"]["frame"]["id"], "worldName": "sesh"}),
        )
        .await?["executionContextId"]
            .clone();
        let v = call(
            "Runtime.evaluate",
            json!({"expression": expression("extract", &json!({"max_bytes": max_bytes})), "contextId": world, "returnByValue": true}),
        )
        .await?;
        let page = v["result"]["value"].clone();
        if let Some(at) = stop() {
            return Ok(Read::Stopped(at));
        }
        if page["url"]
            .as_str()
            .is_some_and(|u| u.starts_with("chrome-error:"))
        {
            return Err("the page didn't load".into());
        }
        // Where the read ended, as the browser process has it (F30), is
        // checked as an address the agent names (specs/074 FR-005).
        let info = cdp
            .call("Target.getTargetInfo", json!({"targetId": target}))
            .await?;
        let at = info["targetInfo"]["url"].as_str().unwrap_or("");
        match sites::check_url(at) {
            Ok(u) if sites::covered(u.host_str().unwrap_or(""), sites) => Ok(Read::Page(page)),
            _ => Ok(Read::Stopped(at.to_string())),
        }
        }
        .await;
        pauses.abort();
        r
    };
    let r = out.await;
    let _ = cdp
        .call(
            "Target.disposeBrowserContext",
            json!({"browserContextId": ctx}),
        )
        .await;
    r
}

// ---------------------------------------------------------------------------
// The pages, by their container's address

/// Every agent's browser the gateway holds open, by its container's
/// address.
#[derive(Default)]
pub struct Hub {
    pages: Mutex<HashMap<String, Arc<Page>>>,
}

/// The gateway's pages.
pub static HUB: LazyLock<Hub> = LazyLock::new(Hub::default);

impl Hub {
    /// The page at `at`, connecting (again) as needed.
    pub async fn page(&self, at: &str) -> Result<Arc<Page>, String> {
        let mut m = self.pages.lock().await;
        if let Some(p) = m.get(at)
            && !p.is_closed()
        {
            return Ok(p.clone());
        }
        let ws = ws_url(at).await?;
        let p = Page::open(&ws).await?;
        m.insert(at.to_string(), p.clone());
        Ok(p)
    }

    /// The page at `at`, if it is open now.
    pub async fn existing(&self, at: &str) -> Option<Arc<Page>> {
        self.pages
            .lock()
            .await
            .get(at)
            .filter(|p| !p.is_closed())
            .cloned()
    }
}

/// A special key's CDP code and text.
pub fn key_code(key: sesh_gateway_core::sessions::Key) -> (i64, Option<&'static str>) {
    use sesh_gateway_core::sessions::Key as K;
    match key {
        K::Enter => (13, Some("\r")),
        K::Backspace => (8, None),
        K::Tab => (9, None),
        K::Escape => (27, None),
        K::Delete => (46, None),
        K::ArrowLeft => (37, None),
        K::ArrowUp => (38, None),
        K::ArrowRight => (39, None),
        K::ArrowDown => (40, None),
        K::Home => (36, None),
        K::End => (35, None),
        K::PageUp => (33, None),
        K::PageDown => (34, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;

    /// A fake browser: answers `Echo` with its params, `Fail` with an
    /// error, sends one event first, and never answers `Slow`.
    async fn fake() -> String {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        tokio::spawn(async move {
            let (s, _) = l.accept().await.unwrap();
            let mut ws = tokio_tungstenite::accept_async(s).await.unwrap();
            while let Some(Ok(Message::Text(t))) = ws.next().await {
                let v: Value = serde_json::from_str(&t).unwrap();
                let id = v["id"].clone();
                let reply = match v["method"].as_str().unwrap() {
                    "Echo" => {
                        ws.send(Message::Text(
                            json!({"method": "Page.loaded", "params": {"n": 1}, "sessionId": v["sessionId"]})
                                .to_string()
                                .into(),
                        ))
                        .await
                        .unwrap();
                        json!({"id": id, "result": {"got": v["params"], "session": v["sessionId"]}})
                    }
                    "Slow" => continue,
                    _ => json!({"id": id, "error": {"code": -32000, "message": "no such thing"}}),
                };
                ws.send(Message::Text(reply.to_string().into()))
                    .await
                    .unwrap();
            }
        });
        format!("ws://{addr}/devtools/browser/x")
    }

    #[test]
    fn so_many_sends_are_held_for_a_page_and_one_more_is_not() {
        // #255 (CWE-770): a page can make requests without end; each one
        // held was kept, and a held WebSocket kept its connection at the
        // egress port.
        let held = |n: usize| Held {
            id: json!(n),
            session: "s".into(),
            method: "POST".into(),
            to: "a.example".into(),
            reported: false,
        };
        let mut s = Sends::default();
        for n in 0..HELD_MAX {
            assert!(s.hold(held(n)), "{n}");
        }
        assert!(!s.hold(held(HELD_MAX)), "one more is not held");
        assert_eq!(s.held.len(), HELD_MAX);
        // One answered makes room for one.
        s.held.pop();
        assert!(s.hold(held(HELD_MAX)));
        assert!(!s.hold(held(HELD_MAX + 1)));
    }

    #[tokio::test]
    async fn commands_get_their_results_and_events_are_broadcast() {
        // L-OTH-016 (the CDP client)
        let c = Cdp::connect(&fake().await).await.unwrap();
        let mut ev = c.subscribe();
        let r = c
            .call_in(Some("s1"), "Echo", json!({"a": 1}), Duration::from_secs(5))
            .await
            .unwrap();
        assert_eq!(r, json!({"got": {"a": 1}, "session": "s1"}));
        let e = ev.recv().await.unwrap();
        assert_eq!(
            (e.method.as_str(), e.session.as_deref()),
            ("Page.loaded", Some("s1"))
        );
        assert_eq!(
            c.call("Fail", json!({})).await.unwrap_err(),
            "no such thing"
        );
        let slow = c
            .call_in(None, "Slow", json!({}), Duration::from_millis(100))
            .await
            .unwrap_err();
        assert!(slow.contains("in time"), "{slow}");
    }

    #[tokio::test]
    async fn an_unreachable_browser_is_an_error() {
        assert!(
            Cdp::connect("ws://127.0.0.1:9/devtools/browser/x")
                .await
                .is_err()
        );
        assert!(ws_url("127.0.0.1:9").await.is_err());
    }

    #[tokio::test]
    async fn the_debuggers_address_is_read_under_a_limit_and_pointed_at_the_address() {
        async fn answer(body: Vec<u8>) -> String {
            let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let at = l.local_addr().unwrap().to_string();
            tokio::spawn(async move {
                let (mut s, _) = l.accept().await.unwrap();
                let mut buf = [0u8; 1024];
                let _ = s.read(&mut buf).await;
                let _ = s.write_all(&body).await;
            });
            at
        }
        let ok = answer(
            b"HTTP/1.1 200 OK\r\n\r\n{\"webSocketDebuggerUrl\":\"ws://localhost:9222/devtools/browser/abc\"}".to_vec(),
        )
        .await;
        let got = ws_url(&ok).await.unwrap();
        assert_eq!(got, format!("ws://{ok}/devtools/browser/abc"));
        let mut big = b"HTTP/1.1 200 OK\r\n\r\n".to_vec();
        big.resize(VERSION_MAX + 100, b' ');
        assert!(ws_url(&answer(big).await).await.is_err(), "past its limit");
        let bad = answer(b"HTTP/1.1 500 Oops\r\n\r\n{}".to_vec()).await;
        assert!(ws_url(&bad).await.is_err());
    }

    #[test]
    fn only_the_gateways_own_script_is_ever_evaluated() {
        // L-UNT-031: every expression is `PAGE_JS` called with an
        // operation and its arguments as JSON values.
        let e = expression("focus", &json!({"n": 3}));
        assert!(e.starts_with(&format!("({PAGE_JS})(\"focus\", ")));
        assert!(e.ends_with("{\"n\":3})"));
        let hostile = expression("x\"); alert(1); (\"", &json!({}));
        assert!(
            hostile.contains(r#"("x\"); alert(1); (\"", {})"#),
            "{hostile}"
        );
        assert!(PAGE_JS.contains("default: return { error: 'unknown op' }"));
        assert!(!PAGE_JS.contains("eval(") && !PAGE_JS.contains("Function("));
    }
}

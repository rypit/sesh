//! The chat app's API (specs/123 contracts/app-api.md; ADR 0117): the
//! gateway's chat listener, which the chat app's server forwards `/api/`
//! to. Who is signed in, every chat, every answer to a card and every
//! scope are decided here; the page decides nothing.
//!
//! - **Every request** ([`checked`]): its `Origin` is one of `[gateway]
//!   app_origins`, it carries `X-Sesh-Page: 1` (a header no cross-site
//!   form can send), and, but for signing in, the `__Host-sesh` cookie of
//!   a live sign-in. Anything else is refused 403 before anything else,
//!   audited once with no content. Plain http off the host's own address
//!   is refused with `{"error": "https"}`.
//! - **The owner is the sign-in's.** No route takes an owner, a user or
//!   a scope; an agent, a chat, a file or a code a request names must be
//!   the owner's, or the answer is 404, as for one that doesn't exist.
//! - **A chat is a run, and its turn is the turn's** (`runs::turn`, ADR
//!   0109): the person's message is written to the chat first, the turn
//!   is put together from the chat's files alone, its reply streams to
//!   the page as events ([`chats`]) and is written after. A chat has its
//!   agent to itself (`runs::slot`): a second message while its turn runs
//!   is `409 busy`.
//! - **A press on a card is the answer** ([`answer`]): its one-use code,
//!   sent by the owner's own signed-in page. The card's frame has no
//!   cookie; the code decides nothing without the sign-in (threat model
//!   F6).

mod account;
mod chats;
mod events;
mod sent;
mod whereabouts;

use super::audit::{Entry, Outcome as Logged, Who};
use super::kernel::Kernel;
use super::runs::turn::Turns;
use super::seams::runtime::Runtimes;
use super::signin::{Refused as SigninRefused, SignedIn};
use axum::Router;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The sign-in's cookie.
pub const COOKIE: &str = "__Host-sesh";
/// The header only the chat app's own page sends.
pub const PAGE_HEADER: &str = "x-sesh-page";
/// The browser's zone, which the page sends with every signed-in request
/// (specs/124 contracts/app-api.md §1).
pub const ZONE_HEADER: &str = "x-sesh-zone";
/// The most bytes of a JSON body.
pub const BODY_MAX: usize = 64 * 1024;

/// The relay's state.
pub struct Relay {
    pub kernel: Arc<Kernel>,
    /// Where a chat's turn is made.
    turns: Turns,
    /// How long a chat waits for the agent's background runs to end.
    pub wait_busy: Duration,
    /// The turns streaming now, by owner and chat: what stops one.
    running: Mutex<HashMap<(String, String), tokio::sync::watch::Sender<bool>>>,
    /// The operator's stylesheet, read fresh for each request.
    theme: Option<std::path::PathBuf>,
}

impl Relay {
    pub fn new(kernel: Arc<Kernel>, runtimes: Arc<Runtimes>) -> Relay {
        let wait_busy = Duration::from_secs(kernel.settings.run_secs + 5);
        Relay {
            turns: Turns::new(kernel.clone(), runtimes),
            kernel,
            wait_busy,
            running: Mutex::new(HashMap::new()),
            theme: None,
        }
    }

    /// The relay with a runtime of a test's.
    pub fn with_runtime(
        kernel: Arc<Kernel>,
        runtime: Arc<dyn super::seams::runtime::Runtime>,
    ) -> Relay {
        let wait_busy = Duration::from_secs(kernel.settings.run_secs + 5);
        Relay {
            turns: Turns::new(kernel.clone(), runtime),
            kernel,
            wait_busy,
            running: Mutex::new(HashMap::new()),
            theme: None,
        }
    }
}

impl Relay {
    /// The relay serving the operator's stylesheet at `path`.
    pub fn with_theme(mut self, path: Option<std::path::PathBuf>) -> Relay {
        self.theme = path;
        self
    }
}

/// The chat listener's routes.
pub fn router(relay: Arc<Relay>) -> Router {
    let signed = Router::new()
        .route("/api/signout", post(account::sign_out))
        .route("/api/signout/others", post(account::sign_out_others))
        .route("/api/me", get(account::me))
        .route("/api/methods/password", post(account::set_password))
        .route(
            "/api/methods/passkey/begin",
            post(account::add_passkey_begin),
        )
        .route(
            "/api/methods/passkey/finish",
            post(account::add_passkey_finish),
        )
        .route("/api/methods/{id}", delete(account::remove_method))
        .route("/api/chats", get(chats::list).post(chats::make))
        .route(
            "/api/chats/{id}",
            get(chats::open).patch(chats::rename).delete(chats::delete),
        )
        .route("/api/chats/{id}/messages", post(chats::send))
        .route("/api/chats/{id}/stop", post(chats::stop))
        .route("/api/events", get(events::events))
        .route("/api/answers", post(answer))
        .route(
            "/api/files",
            post(sent::send).layer(axum::extract::DefaultBodyLimit::max(
                crate::sent::MAX_BYTES + 64 * 1024,
            )),
        )
        .route("/api/files/{id}", get(sent::get))
        .route(
            "/api/whereabouts",
            get(whereabouts::read).post(whereabouts::keep),
        )
        .route("/api/whereabouts/location", delete(whereabouts::clear))
        .route("/api/whereabouts/location_on", put(whereabouts::switch))
        .layer(middleware::from_fn_with_state(relay.clone(), signed_in));
    let open = Router::new()
        .route("/api/signin/password", post(account::sign_in_password))
        .route("/api/signin/passkey/begin", post(account::passkey_begin))
        .route("/api/signin/passkey/finish", post(account::passkey_finish))
        .route("/api/first/check", post(account::first_check))
        .route("/api/first/password", post(account::first_password))
        .route(
            "/api/first/passkey/begin",
            post(account::first_passkey_begin),
        )
        .route(
            "/api/first/passkey/finish",
            post(account::first_passkey_finish),
        );
    Router::new()
        .merge(signed)
        .merge(open)
        .fallback(|| async { refused(StatusCode::NOT_FOUND, "not_found") })
        .layer(middleware::from_fn_with_state(relay.clone(), from_the_page))
        .route("/theme.css", get(theme))
        .route("/health", get(|| async { "ok" }))
        .with_state(relay)
}

/// A refusal's body: one word, never a person's anything.
pub(crate) fn refused(status: StatusCode, word: &str) -> Response {
    (status, axum::Json(json!({"error": word}))).into_response()
}

impl Kernel {
    /// One content-free audit row of the relay's.
    pub(crate) async fn audit_relay(&self, owner: Option<&str>, action: &str, reason: &str) {
        let mut e = Entry::new(Who::Person, Logged::Refused);
        e.owner = owner.map(str::to_string);
        e.feature = Some("chat".into());
        e.action = Some(action.into());
        e.reason = Some(reason.to_string());
        e.args = json!({});
        self.audit.note(&e).await;
    }
}

/// The request's `Origin`, if it is one of the chat app's.
fn origin_ok(k: &Kernel, method: &Method, h: &HeaderMap) -> Result<(), &'static str> {
    let Some(o) = h.get(header::ORIGIN).and_then(|v| v.to_str().ok()) else {
        // A browser sends no `Origin` on a same-origin GET; its own
        // `Sec-Fetch-Site`, which no page can set, says where the read
        // came from. Every other method needs its `Origin`.
        let same = h.get("sec-fetch-site").is_some_and(|v| v == "same-origin");
        return if (method == Method::GET || method == Method::HEAD) && same {
            Ok(())
        } else {
            Err("no origin")
        };
    };
    if o.starts_with("http://") && !sesh_core::is_loopback_origin(o) {
        return Err("https");
    }
    if !k.settings.app_origins.iter().any(|a| a == o) {
        return Err("another origin");
    }
    Ok(())
}

/// Every `/api` request: from the chat app's own page, at one of its
/// addresses.
async fn from_the_page(State(r): State<Arc<Relay>>, req: Request, next: Next) -> Response {
    let h = req.headers();
    let page = h.get(PAGE_HEADER).is_some_and(|v| v == "1");
    match (origin_ok(&r.kernel, req.method(), h), page) {
        (Ok(()), true) => next.run(req).await,
        (Err("https"), _) => {
            r.kernel.audit_relay(None, "request", "plain http").await;
            refused(StatusCode::FORBIDDEN, "https")
        }
        (Err(why), _) => {
            r.kernel.audit_relay(None, "request", why).await;
            refused(StatusCode::FORBIDDEN, "refused")
        }
        (Ok(()), false) => {
            r.kernel.audit_relay(None, "request", "not the page").await;
            refused(StatusCode::FORBIDDEN, "refused")
        }
    }
}

/// The sign-in's token in the request's cookie, if any.
pub(crate) fn cookie_token(h: &HeaderMap) -> Option<String> {
    h.get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|c| c.trim().split_once('='))
        .find(|(k, _)| *k == COOKIE)
        .map(|(_, v)| v.to_string())
}

/// The cookie that keeps a new sign-in's token.
pub(crate) fn set_cookie(token: &str) -> HeaderValue {
    HeaderValue::from_str(&format!(
        "{COOKIE}={token}; HttpOnly; Secure; SameSite=Strict; Path=/; Max-Age={}",
        super::signin::LASTS_SECS
    ))
    .unwrap_or_else(|_| HeaderValue::from_static(""))
}

/// The cookie that takes one away.
pub(crate) fn clear_cookie() -> HeaderValue {
    HeaderValue::from_static("__Host-sesh=; HttpOnly; Secure; SameSite=Strict; Path=/; Max-Age=0")
}

/// A signed-in request: its sign-in goes with it; anything else is 403.
async fn signed_in(State(r): State<Arc<Relay>>, mut req: Request, next: Next) -> Response {
    let token = cookie_token(req.headers());
    let s = match token {
        Some(t) => r.kernel.signed_in(&t).await,
        None => None,
    };
    let Some(s) = s else {
        r.kernel.audit_relay(None, "request", "not signed in").await;
        return refused(StatusCode::FORBIDDEN, "signin");
    };
    // The browser's zone becomes the person's (specs/124 FR-009); an
    // unknown or missing one changes nothing.
    if let Some(z) = req.headers().get(ZONE_HEADER).and_then(|v| v.to_str().ok()) {
        r.kernel.page_zone(&s.owner, z.trim()).await;
    }
    req.extensions_mut().insert(s);
    next.run(req).await
}

/// A sign-in step's refusal as the page reads it.
pub(crate) fn signin_refused(e: SigninRefused) -> Response {
    match e {
        SigninRefused::Wrong => refused(StatusCode::UNAUTHORIZED, "signin"),
        SigninRefused::Slowed(s) => (
            StatusCode::TOO_MANY_REQUESTS,
            [(header::RETRY_AFTER, s.to_string())],
            axum::Json(json!({"error": "slowed", "retry_after": s})),
        )
            .into_response(),
        SigninRefused::Link => refused(StatusCode::GONE, "link"),
        SigninRefused::Weak => refused(StatusCode::BAD_REQUEST, "weak"),
        SigninRefused::Last => refused(StatusCode::CONFLICT, "last"),
        SigninRefused::Fresh => refused(StatusCode::UNAUTHORIZED, "fresh"),
        SigninRefused::NotFound => refused(StatusCode::NOT_FOUND, "not_found"),
        SigninRefused::Down => refused(StatusCode::SERVICE_UNAVAILABLE, "unavailable"),
    }
}

/// A request's JSON body, at most [`BODY_MAX`] bytes; none for anything
/// else.
pub(crate) async fn json_body(req: Request) -> Option<Value> {
    let b = axum::body::to_bytes(req.into_body(), BODY_MAX).await.ok()?;
    if b.is_empty() {
        return Some(json!({}));
    }
    serde_json::from_slice::<Value>(&b)
        .ok()
        .filter(Value::is_object)
}

/// A string field of a body, at most `max` bytes.
pub(crate) fn field<'a>(v: &'a Value, k: &str, max: usize) -> Option<&'a str> {
    v.get(k).and_then(Value::as_str).filter(|s| s.len() <= max)
}

/// The signed-in request's sign-in.
pub(crate) fn who(req: &Request) -> Option<SignedIn> {
    req.extensions().get::<SignedIn>().cloned()
}

/// `POST /api/answers` (§7): a press on an ask's or a confirmation's card,
/// by its one-use code, from the owner's own page.
async fn answer(State(r): State<Arc<Relay>>, req: Request) -> Response {
    let Some(s) = who(&req) else {
        return refused(StatusCode::FORBIDDEN, "signin");
    };
    let Some(body) = json_body(req).await else {
        return refused(StatusCode::BAD_REQUEST, "body");
    };
    let Some(code) = field(&body, "code", 64) else {
        return refused(StatusCode::BAD_REQUEST, "body");
    };
    match r.kernel.answer_pressed(&s.owner, code).await {
        Ok(_) => StatusCode::NO_CONTENT.into_response(),
        Err(e) if e.status == 410 => refused(StatusCode::GONE, "lapsed"),
        Err(e) => refused(
            StatusCode::from_u16(e.status).unwrap_or(StatusCode::CONFLICT),
            "refused",
        ),
    }
}

/// `GET /theme.css`: the operator's stylesheet, for the page.
async fn theme(State(r): State<Arc<Relay>>) -> Response {
    let css = match &r.theme {
        Some(p) => tokio::fs::read(p).await.unwrap_or_default(),
        None => vec![],
    };
    (
        [
            (header::CONTENT_TYPE, "text/css; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        ],
        css,
    )
        .into_response()
}

#[cfg(test)]
mod tests;

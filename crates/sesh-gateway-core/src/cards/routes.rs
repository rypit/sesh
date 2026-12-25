//! The card routes, written once for every card (specs/037 contract §8;
//! contracts/card-page.md; ADR 0037, ADR 0040, ADR 0041), on the
//! approvals listener:
//!
//! - `GET /c/<feature>/<card>/<grant>`: the shell, which holds nothing of
//!   the card and not its secret;
//! - `GET /p/<feature>/<card>/<grant>`: the person's own page, the same
//!   card in a larger shell (ADR 0043 d3), opened by the same kind of
//!   grant (the operator's `sesh card` issues one); never framed;
//! - `POST …/state` with `{secret}`: the card, drawn for the grant's owner
//!   (under either address);
//! - `POST …/act` with `{secret, action, …}`: the button pressed; for an
//!   ask's or a confirmation's answer, the words the chat sends for it
//!   (`chat`), which count only once sent there signed in (threat model
//!   F6); for a live view's "Open", its larger window's own address
//!   (`control`);
//! - `/theme.css` (the operator's stylesheet, read fresh, never written)
//!   and `/card-icons.woff2` (compiled in).
//!
//! Who may frame a page is said in one place, [`who_may_frame`]: a card's
//! address names exactly the install's Open WebUI origins (none set,
//! nothing), and every other page refuses every frame. A sandboxed frame's
//! calls (origin `null`) get CORS for POST and `content-type` only, never
//! with credentials ([`framed_calls`]).

use super::model::icon::{FONT, Icon};
use super::model::words::Words;
use super::model::{Own, render, shell};
use super::{ASK, CONFIRM, CONNECT, CORE, LINK, LIVE, LOGIN};
use crate::kernel::{Kernel, Refused};
use axum::extract::{Path, Request, State};
use axum::http::{HeaderValue, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;

/// What a card says once a press waits for the chat to send it.
pub const CONFIRM_IN_CHAT: &str =
    "Confirm in your chat to send your answer: it counts once it is sent there.";

/// What the card routes serve from.
pub struct Site {
    pub kernel: Arc<Kernel>,
    /// The install's Open WebUI origins: the only ones that may frame a
    /// card. Each must be a bare origin; anything else is dropped.
    pub origins: Vec<String>,
    /// The operator's stylesheet, mounted read-only; none is empty.
    pub theme: Option<PathBuf>,
}

/// Whether `o` is a bare origin: a scheme, a host and an optional port,
/// nothing else (L-CRD-003).
pub fn bare_origin(o: &str) -> bool {
    let Ok(u) = url::Url::parse(o) else {
        return false;
    };
    matches!(u.scheme(), "http" | "https")
        && u.host_str().is_some()
        && u.username().is_empty()
        && u.password().is_none()
        && u.query().is_none()
        && u.fragment().is_none()
        && u.origin().ascii_serialization() == o
}

/// The card routes, the theme and the icon font, with the framing rule
/// over all of them.
pub fn router(site: Site) -> Router {
    let site = Arc::new(Site {
        origins: site
            .origins
            .into_iter()
            .filter(|o| bare_origin(o))
            .collect(),
        ..site
    });
    Router::new()
        .route("/c/{feature}/{card}/{grant}", get(card_shell))
        .route("/p/{feature}/{card}/{grant}", get(page_shell))
        .route("/p/{feature}/{card}/{grant}/state", post(card_state))
        .route("/p/{feature}/{card}/{grant}/act", post(card_act))
        .merge(
            Router::new()
                .route("/c/{feature}/{card}/{grant}/state", post(card_state))
                .route("/c/{feature}/{card}/{grant}/act", post(card_act))
                .route("/card-icons.woff2", get(card_icons))
                .route("/card-map/{version}/{file}", get(card_map))
                .layer(axum::middleware::from_fn(framed_calls)),
        )
        .route("/c/{feature}/{card}/{grant}/control", get(live_control))
        .route("/c/{feature}/{card}/{grant}/ws", get(live_ws))
        .route("/grant/go/{nonce}", get(grant_go))
        .route(crate::grants::BACK, get(grant_back))
        .route("/theme.css", get(theme_css))
        .layer(axum::middleware::from_fn_with_state(
            site.clone(),
            who_may_frame,
        ))
        .with_state(site)
}

/// Whether `path` is a card's address: `/c/<feature>/<card>/<grant>`, of
/// a declared card or one of the core's, and nothing under or beside it.
pub fn is_card_page(k: &Kernel, path: &str) -> bool {
    let Some(rest) = path.strip_prefix("/c/") else {
        return false;
    };
    let parts: Vec<&str> = rest.split('/').collect();
    matches!(parts.as_slice(), [f, c, g] if !g.is_empty() && k.is_card(f, c))
}

/// Says, on every response, who may show it in a frame: a card's address
/// names the install's Open WebUI and nobody else; anything else refuses
/// every frame. No page sets such a rule itself.
async fn who_may_frame(State(site): State<Arc<Site>>, req: Request, next: Next) -> Response {
    let framed = is_card_page(&site.kernel, req.uri().path());
    let mut resp = next.run(req).await;
    let policy = resp
        .headers()
        .get(header::CONTENT_SECURITY_POLICY)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    let mut kept: Vec<String> = policy
        .split(';')
        .map(str::trim)
        .filter(|d| !d.is_empty() && !d.starts_with("frame-ancestors"))
        .map(str::to_string)
        .collect();
    kept.push(if framed && !site.origins.is_empty() {
        format!("frame-ancestors {}", site.origins.join(" "))
    } else {
        "frame-ancestors 'none'".to_string()
    });
    let h = resp.headers_mut();
    if let Ok(v) = HeaderValue::from_str(&kept.join("; ")) {
        h.insert(header::CONTENT_SECURITY_POLICY, v);
    }
    if framed {
        h.remove(header::X_FRAME_OPTIONS);
    } else {
        h.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    }
    resp
}

/// Lets a card in a sandboxed frame (origin `null`) call back: a
/// preflight for POST with `content-type`, and the answer readable by
/// that origin only. Nothing is granted by it: the routes take no cookie,
/// only the secret in the body.
async fn framed_calls(req: Request, next: Next) -> Response {
    let framed = req
        .headers()
        .get(header::ORIGIN)
        .is_some_and(|o| o.as_bytes() == b"null");
    let mut resp = if framed && req.method() == Method::OPTIONS {
        let mut r = StatusCode::NO_CONTENT.into_response();
        let h = r.headers_mut();
        h.insert(
            header::ACCESS_CONTROL_ALLOW_METHODS,
            HeaderValue::from_static("POST"),
        );
        h.insert(
            header::ACCESS_CONTROL_ALLOW_HEADERS,
            HeaderValue::from_static("content-type"),
        );
        h.insert(
            header::ACCESS_CONTROL_MAX_AGE,
            HeaderValue::from_static("600"),
        );
        r
    } else {
        next.run(req).await
    };
    let h = resp.headers_mut();
    h.insert(header::VARY, HeaderValue::from_static("Origin"));
    if framed {
        h.insert(
            header::ACCESS_CONTROL_ALLOW_ORIGIN,
            HeaderValue::from_static("null"),
        );
    }
    resp
}

fn refused(r: Refused) -> Response {
    let status = StatusCode::from_u16(r.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    (status, Json(json!({"message": r.message}))).into_response()
}

/// `GET /c/<feature>/<card>/<grant>`: the shell. It knows the card's icon
/// and label from the declaration, and nothing of the grant: an ask's
/// icon waits for its secret.
async fn card_shell(
    State(site): State<Arc<Site>>,
    Path((feature, card, _grant)): Path<(String, String, String)>,
) -> Response {
    shell_of(&site.kernel, &feature, &card, false)
}

/// `GET /p/<feature>/<card>/<grant>`: the person's own page, the same
/// card's shell filling a page of its own. Who may frame it: nobody.
async fn page_shell(
    State(site): State<Arc<Site>>,
    Path((feature, card, _grant)): Path<(String, String, String)>,
) -> Response {
    shell_of(&site.kernel, &feature, &card, true)
}

fn shell_of(k: &Kernel, feature: &str, card: &str, full: bool) -> Response {
    match (feature, card) {
        (CORE, ASK) => shell(None, Words::new("Approval"), "", full, Own::Ask),
        (CORE, LOGIN) => shell(
            Some(Icon::Password),
            Words::new("Login needed"),
            "",
            full,
            Own::Plain,
        ),
        (CORE, CONFIRM) => shell(
            Some(super::confirm::ICON),
            super::confirm::LABEL,
            "",
            full,
            Own::Plain,
        ),
        (CORE, LINK) => shell(
            Some(super::link::ICON),
            super::link::LABEL,
            "",
            full,
            Own::Plain,
        ),
        (CORE, super::folder::FOLDER) => shell(
            Some(super::folder::ICON),
            super::folder::LABEL,
            "",
            full,
            Own::Plain,
        ),
        (CORE, CONNECT) => shell(
            Some(super::connect::ICON),
            super::connect::LABEL,
            "",
            full,
            Own::Plain,
        ),
        // A live view's shell knows nothing of its session until the
        // secret is proved; its stream comes before the card script.
        (CORE, LIVE) => shell(
            None,
            Words::new("Live view"),
            crate::sessions::STREAM_JS,
            full,
            Own::Live,
        ),
        _ => match k.card_decl(feature, card) {
            Some((_, c)) => {
                let own = if c.forecast {
                    Own::Forecast
                } else if c.map {
                    Own::Map
                } else {
                    Own::Plain
                };
                shell(Some(c.icon), c.label.clone(), "", full, own)
            }
            None => StatusCode::NOT_FOUND.into_response(),
        },
    }
}

/// `POST …/state`: the card now, for the grant's owner.
async fn card_state(
    State(site): State<Arc<Site>>,
    Path((feature, card, grant)): Path<(String, String, String)>,
    Json(b): Json<Value>,
) -> Response {
    let k = &site.kernel;
    let secret = b["secret"].as_str().unwrap_or("");
    let o = match k.open_card(&feature, &card, &grant, secret).await {
        Ok(o) => o,
        Err(r) => return refused(r),
    };
    match k.draw_card(&o).await {
        Ok(c) => Json(json!({"html": render::card(&c)})).into_response(),
        Err(r) => refused(r),
    }
}

/// `POST …/act`: the button pressed, then the card again.
async fn card_act(
    State(site): State<Arc<Site>>,
    Path((feature, card, grant)): Path<(String, String, String)>,
    Json(b): Json<Value>,
) -> Response {
    let k = &site.kernel;
    let secret = b["secret"].as_str().unwrap_or("");
    let o = match k.open_card(&feature, &card, &grant, secret).await {
        Ok(o) => o,
        Err(r) => return refused(r),
    };
    let verb = b["action"].as_str().unwrap_or("");
    let mut leave = None;
    let mut chat = None;
    let mut out = None;
    let message = match k.act_on_card(&o, verb, &b).await {
        Ok(super::Acted::Said(m)) => m,
        // Words for the chat to send, signed in as the person: only then
        // does the press count (threat model F6).
        Ok(super::Acted::Chat(words)) => {
            chat = Some(words);
            CONFIRM_IN_CHAT.to_string()
        }
        // A window of the gateway's own opens; the card stays.
        Ok(super::Acted::Leave(path)) => {
            leave = Some(json!({"address": path}));
            "A window has opened for you to sign in.".to_string()
        }
        // An outside address the person chose to open: the script opens
        // it only if it is a web one (specs/090 FR-008).
        Ok(super::Acted::Out(address)) => {
            out = Some(json!({"address": address}));
            "Opening it.".to_string()
        }
        // A live view's larger window, by its own grant: the stream
        // opens it, the secret in the fragment only (ADR 0077 d3).
        Ok(super::Acted::Control(link)) => {
            return Json(
                json!({"control": {"address": format!("{}/control#{}", link.path, link.secret)}}),
            )
            .into_response();
        }
        // Another card in this one's place: its address, the secret in
        // the fragment only.
        Ok(super::Acted::Open(link)) => {
            return Json(json!({"replace": {"address": format!("{}#{}", link.path, link.secret)}}))
                .into_response();
        }
        Err(r) => return refused(r),
    };
    // Drawn again with the grant as it is now (a one-time card is used).
    let o = match k.open_card(&feature, &card, &grant, secret).await {
        Ok(o) => o,
        Err(_) => return Json(json!({"message": message})).into_response(),
    };
    let mut answer = match k.draw_card(&o).await {
        Ok(c) => json!({"html": render::card(&c), "message": message}),
        Err(_) => json!({"message": message}),
    };
    if let Some(l) = leave {
        answer["leave"] = l;
    }
    if let Some(c) = chat {
        answer["chat"] = json!(c);
    }
    if let Some(a) = out {
        answer["out"] = a;
    }
    Json(answer).into_response()
}

/// A page of the gateway's own fixed words, with no script, no style
/// from elsewhere and nothing of the request: what a consent window
/// shows when it isn't sent on.
fn plain_page(status: StatusCode, heading: Words, said: Words) -> Response {
    let html = format!(
        "<!doctype html><html lang=en><meta charset=utf-8>\
<meta name=viewport content='width=device-width,initial-scale=1'>\
<meta name=color-scheme content=\"light dark\"><meta name=referrer content=no-referrer>\
<title>sesh</title><body style=\"font:16px system-ui,sans-serif;max-width:32em;margin:15vh auto;padding:0 1em\">\
<h1 style=\"font-size:1.25em\">{}</h1><p>{}</p>",
        heading.html(),
        said.html()
    );
    (
        status,
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
            (header::REFERRER_POLICY, "no-referrer"),
            (
                header::CONTENT_SECURITY_POLICY,
                "default-src 'none'; style-src 'unsafe-inline'",
            ),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        ],
        html,
    )
        .into_response()
}

/// `GET /grant/go/<nonce>`: a consent window's first address, good once:
/// on to the authority's consent page for the consent the card began.
async fn grant_go(State(site): State<Arc<Site>>, Path(nonce): Path<String>) -> Response {
    match site.kernel.grant_go(&nonce).await {
        // The consent is bound to this browser: only it carries the
        // cookie back from the authority (threat model F31). Lax, so the
        // authority's redirect back, a top-level navigation, carries it.
        Some(went) => {
            let secure = if site.kernel.settings.cards_base.starts_with("https://") {
                "; Secure"
            } else {
                ""
            };
            let cookie = format!(
                "{}={}; Path={}; Max-Age={}; HttpOnly; SameSite=Lax{secure}",
                crate::grants::BINDER,
                went.binder,
                crate::grants::BACK,
                crate::grants::CONSENT_SECS
            );
            (
                StatusCode::SEE_OTHER,
                [
                    (header::LOCATION, went.to),
                    (header::SET_COOKIE, cookie),
                    (header::CACHE_CONTROL, "no-store".into()),
                    (header::REFERRER_POLICY, "no-referrer".into()),
                ],
            )
                .into_response()
        }
        None => plain_page(
            StatusCode::GONE,
            Words::new("This link has lapsed"),
            Words::new("Close this window and press Connect on the card again."),
        ),
    }
}

/// `GET /grant/back?state=…&code=…`: the authority sent the person back.
/// Only the state and the code are read; the answer is fixed words.
async fn grant_back(
    State(site): State<Arc<Site>>,
    headers: axum::http::HeaderMap,
    axum::extract::Query(q): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> Response {
    use crate::cards::model::words::Slot;
    use crate::grants::Back;
    let state = q.get("state").map(String::as_str).unwrap_or("");
    let code = q.get("code").map(String::as_str);
    // What the authority says in place of a code: matched against what
    // its setup declares, never shown (specs/096 FR-008).
    let error = q
        .get("error")
        .map(String::as_str)
        .filter(|e| !e.is_empty() && e.len() <= 64 && e.bytes().all(|b| b.is_ascii_graphic()));
    if state.is_empty() || state.len() > 128 {
        return plain_page(
            StatusCode::BAD_REQUEST,
            Words::new("Nothing was connected"),
            Words::new("Close this window and press Connect on the card again."),
        );
    }
    let binder = headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|c| c.trim().split_once('='))
        .find(|(k, _)| *k == crate::grants::BINDER)
        .map(|(_, v)| v.to_string());
    match site
        .kernel
        .grant_back(state, code, error, binder.as_deref())
        .await
    {
        Back::Connected(service) => plain_page(
            StatusCode::OK,
            Words::fill("{} is connected", vec![Slot::Words(service)]),
            Words::new("You can close this window and go back to your chat."),
        ),
        Back::Not(why) => plain_page(StatusCode::OK, Words::new("Nothing was connected"), why),
    }
}

/// `GET /c/core/live/<grant>/control`: a live view's larger window, where
/// the person takes over. Nothing of the grant is in it; its socket wants
/// the secret first. Never framed.
async fn live_control(Path((feature, card, _grant)): Path<(String, String, String)>) -> Response {
    if (feature.as_str(), card.as_str()) != (CORE, LIVE) {
        return StatusCode::NOT_FOUND.into_response();
    }
    crate::sessions::control_page()
}

/// `GET /c/core/live/<grant>/ws`: a live window's socket.
async fn live_ws(
    State(site): State<Arc<Site>>,
    Path((feature, card, grant)): Path<(String, String, String)>,
    up: axum::extract::ws::WebSocketUpgrade,
) -> Response {
    if (feature.as_str(), card.as_str()) != (CORE, LIVE) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let k = site.kernel.clone();
    up.max_message_size(64 * 1024)
        .on_upgrade(move |socket| k.live_socket(grant, socket))
}

/// The operator's stylesheet: the mounted file's bytes, read fresh each
/// time, never written; empty if there is none.
async fn theme_css(State(site): State<Arc<Site>>) -> Response {
    let css = match &site.theme {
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

/// The cards' icon font, compiled in.
/// `GET /card-map/<version>/<file>`: a route card's map files (ADR 0095
/// d3), at the vendored version only, cached for good; a sandboxed
/// frame's module fetch may read them (`framed_calls`).
async fn card_map(Path((version, file)): Path<(String, String)>) -> Response {
    let Some((kind, bytes)) = (version == super::map::VERSION)
        .then(|| super::map::file(&file))
        .flatten()
    else {
        return StatusCode::NOT_FOUND.into_response();
    };
    (
        [
            (header::CONTENT_TYPE, kind),
            (header::CACHE_CONTROL, "public, max-age=31536000, immutable"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        ],
        bytes,
    )
        .into_response()
}

async fn card_icons() -> Response {
    (
        [
            (header::CONTENT_TYPE, "font/woff2"),
            (header::CACHE_CONTROL, "public, max-age=31536000, immutable"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        ],
        FONT,
    )
        .into_response()
}

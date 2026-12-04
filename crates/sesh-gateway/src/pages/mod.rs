//! The approvals listener (`:7002`; contracts/approvals.md and
//! credentials.md): the person's approval page and one-time credential
//! form, and the operator's `/admin/*`. Loopback and Tailscale only, never
//! on an agent or executor network; agent tokens are refused here.
//! Secrets come in the URL fragment and are POSTed, so they are never in
//! a request line or a log.

use crate::Gateway;
use crate::approvals::{self, Decided, Form};
use crate::audit::Entry;
use crate::auth::bearer;
use axum::extract::{Path, Query, Request, State};
use axum::http::{HeaderMap, StatusCode};
use axum::middleware::Next;
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use card::words::escape;
use serde_json::{Value, json};
use sesh_core::FieldKind;
use sesh_core::util::Locked;
use std::collections::HashMap;
use std::sync::Arc;

mod admin;
mod agenda_card;
mod approve;
pub(crate) mod card;
mod card_grants;
mod credential_card;
mod credentials;
mod draft_card;
mod feeds;
mod files;
mod google;
mod logins_card;
mod memory;
mod my_memories;
mod my_schedules;
mod policy;
mod schedules;
mod schedules_card;
mod search;
mod status;
mod tasks;

use admin::*;
pub use agenda_card::agenda_card;
use agenda_card::{agenda_card_page, agenda_card_state};
use approve::*;
pub use card_grants::CardGrants;
use credential_card::{
    credential_card, credential_card_cancel, credential_card_decline, credential_card_forget,
    credential_card_save, credential_card_state, google_card_decline, google_card_page,
    google_card_state, task_login_frame, task_login_state,
};
pub use credential_card::{google_card, login_card};
use credentials::*;
pub use draft_card::draft_card;
use draft_card::{draft_card_act, draft_card_page, draft_card_state};
use feeds::*;
use google::*;
pub use logins_card::logins_card;
use logins_card::{logins_card_act, logins_card_page, logins_card_state};
use memory::*;
pub use my_memories::{CARD_SECS, card_for, count, note_for, note_text, note_url};
use my_memories::{
    memories_act, memories_card, memories_note, memories_note_state, memories_page, memories_state,
};
use my_schedules::*;
use policy::*;
use schedules::*;
pub use schedules_card::{Focus, TASKS_SHOWN, schedules_card, task_login_card};
use schedules_card::{schedules_card_page, schedules_card_state};
use search::*;
use status::*;
use tasks::*;

/// The approvals listener's pages (`:7002`, the one the phone reaches):
/// approval pages and cards, one-time forms, Google consent and the live
/// view. No `/admin` route: those are on the admin listener only (specs/017,
/// ADR 0024).
pub fn router(gw: Arc<Gateway>) -> Router {
    // The card runs in a frame in the chat, which Open WebUI sandboxes
    // with no origin of its own: its calls back here are cross-origin.
    let card = Router::new()
        .route("/card/{id}", get(card_page).post(card_decide))
        .route("/card/{id}/state", post(card_state))
        .layer(axum::middleware::from_fn(framed_calls));
    // specs/024, specs/031: a person's own memories, as a page of its
    // own and as a card in the chat (a sandboxed frame, as above), and
    // the note that opens the card.
    let memories = Router::new()
        .route("/note/{grant}", get(memories_note))
        .route("/note/{grant}/state", post(memories_note_state))
        .route("/memories/{grant}", get(memories_page))
        .route("/memories/{grant}/state", post(memories_state))
        .route("/memories/{grant}/act", post(memories_act))
        .route("/memory-card/{grant}", get(memories_card))
        .route("/memory-card/{grant}/state", post(memories_state))
        .route("/memory-card/{grant}/act", post(memories_act))
        .layer(axum::middleware::from_fn(framed_calls));
    // specs/033: a credential card, typed into in a frame in the chat.
    let credentials = Router::new()
        .route(
            "/credential-card/{id}",
            get(credential_card).post(credential_card_save),
        )
        .route("/credential-card/{id}/state", post(credential_card_state))
        .route(
            "/credential-card/{id}/decline",
            post(credential_card_decline),
        )
        .route("/credential-card/{id}/forget", post(credential_card_forget))
        .route("/credential-card/{id}/cancel", post(credential_card_cancel))
        // specs/035: a waiting task's login card asks for its form here.
        .route("/task-login/{grant}/{task}/state", post(task_login_state))
        .route("/logins-card/{grant}", get(logins_card_page))
        .route("/logins-card/{grant}/state", post(logins_card_state))
        .route("/logins-card/{grant}/act", post(logins_card_act))
        .route("/google-card/{id}/decline", post(google_card_decline))
        .route("/google-card/{id}", get(google_card_page))
        .route("/google-card/{id}/state", post(google_card_state))
        .layer(axum::middleware::from_fn(framed_calls));
    // specs/034: a person's schedules and tasks, as a card in the chat
    // (a sandboxed frame, as above). `/frame/` is the address the frames
    // already in people's chats hold. Its changes go through the page's
    // own handlers.
    let schedules = Router::new()
        .route("/frame/{grant}", get(schedules_card_page))
        .route("/schedules-card/{grant}", get(schedules_card_page))
        .route("/schedules-card/{grant}/state", post(schedules_card_state))
        .route("/schedules-card/{grant}/act", post(schedules_person_act))
        .route("/schedules-card/{grant}/settings", post(schedules_settings))
        .layer(axum::middleware::from_fn(framed_calls));
    // specs/035: the agenda card, in a frame in the chat (sandboxed, as
    // above).
    let agenda = Router::new()
        .route("/agenda-card/{grant}", get(agenda_card_page))
        .route("/agenda-card/{grant}/state", post(agenda_card_state))
        .route("/draft-card/{grant}", get(draft_card_page))
        .route("/draft-card/{grant}/state", post(draft_card_state))
        .route("/draft-card/{grant}/act", post(draft_card_act))
        .layer(axum::middleware::from_fn(framed_calls));
    Router::new()
        .route("/approve/{id}", get(approve_page).post(approve))
        .merge(card)
        .merge(agenda)
        .merge(memories)
        .merge(credentials)
        .merge(schedules)
        .route("/status/{id}", get(status_page))
        // specs/022: a person's own schedules page.
        .route("/schedules/{grant}", get(schedules_page))
        .route("/schedules/{grant}/state", post(schedules_state))
        .route("/schedules/{grant}/act", post(schedules_person_act))
        .route("/schedules/{grant}/settings", post(schedules_settings))
        // specs/023: the card of a task that waits for a site login.
        .route("/task-login/{grant}/{task}", get(task_login_frame))
        .route("/form/{id}", get(form_page).post(form_submit))
        .route(
            "/google/start/{id}",
            get(google_start_page).post(google_start),
        )
        .route("/google/callback", get(google_callback))
        .route("/health", get(|| async { "ok" }))
        // specs/035: the operator's stylesheet, for the cards.
        .route("/theme.css", get(theme_css))
        // specs/035: the cards' icon font, compiled in. A font is fetched
        // in CORS mode, and a card's frame has no origin of its own.
        .merge(
            Router::new()
                .route("/card-icons.woff2", get(card_icons))
                .layer(axum::middleware::from_fn(framed_calls)),
        )
        .merge(crate::browser::live::router())
        .layer(axum::middleware::from_fn_with_state(
            gw.clone(),
            who_may_frame,
        ))
        .layer(axum::middleware::from_fn_with_state(
            gw.clone(),
            refuse_agent_tokens,
        ))
        .with_state(gw)
}

/// The pages the chat shows in a frame (specs/031 FR-003): each is a
/// card (specs/034, `every_frame_in_the_chat_is_a_card`). Everything
/// else on this listener is a page of its own. Here, those whose address
/// is the prefix and one segment more.
pub(crate) const FRAMED_CARDS: &[&str] = &[
    "/live/",
    "/memory-card/",
    "/credential-card/",
    "/google-card/",
    "/logins-card/",
    "/schedules-card/",
    "/agenda-card/",
    "/draft-card/",
];

/// The framed pages whose address starts with the prefix: the approval
/// card, the schedules card at the address older messages hold, the
/// memory note under a reply, and a task's login card.
pub(crate) const FRAMED_TREES: &[&str] = &["/card/", "/frame/", "/note/", "/task-login/"];

pub(crate) fn framed_page(path: &str) -> bool {
    FRAMED_CARDS.iter().any(|p| {
        path.strip_prefix(p)
            .is_some_and(|g| !g.is_empty() && !g.contains('/'))
    }) || FRAMED_TREES.iter().any(|p| path.starts_with(p))
}

/// Says, on every page of this listener, who may show it in a frame: a
/// framed page names the household's Open WebUI and nobody else, and
/// any other page refuses every frame. A page sets no such rule itself,
/// so there is one place to get it right.
async fn who_may_frame(State(gw): State<Arc<Gateway>>, req: Request, next: Next) -> Response {
    use axum::http::{HeaderValue, header};
    let framed = framed_page(req.uri().path());
    let mut resp = next.run(req).await;
    // A reply with no policy of its own (an error, a JSON answer) gets
    // the rule alone.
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
    let rule = if framed {
        gw.settings.frame_ancestors()
    } else {
        "frame-ancestors 'none'".to_string()
    };
    kept.push(rule);
    let policy = kept.join("; ");
    let h = resp.headers_mut();
    if let Ok(v) = HeaderValue::from_str(&policy) {
        h.insert(header::CONTENT_SECURITY_POLICY, v);
    }
    if framed {
        h.remove(header::X_FRAME_OPTIONS);
    } else {
        h.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    }
    resp
}

/// The operator's stylesheet (specs/035 FR-012, contracts/card-page.md):
/// the bytes of the `custom.css` Compose mounts read-only, which Open
/// WebUI loads too, so an install-wide theme reaches the cards; an empty
/// stylesheet if none is mounted. One file at one address: the gateway
/// never writes it, and no request names another.
async fn theme_css(State(gw): State<Arc<Gateway>>) -> Response {
    use axum::http::header;
    let css = tokio::fs::read(&gw.theme_file).await.unwrap_or_default();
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

/// The cards' icon font (specs/035 FR-032, contracts/card-page.md): the
/// committed subset of Material Symbols, compiled in, so nothing fetches
/// it from anywhere else. Cached a year: its bytes change only with a
/// release.
async fn card_icons() -> Response {
    use axum::http::header;
    (
        [
            (header::CONTENT_TYPE, "font/woff2"),
            (header::CACHE_CONTROL, "public, max-age=31536000, immutable"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        ],
        card::icon::FONT,
    )
        .into_response()
}

/// Lets a page of sesh's that runs in a sandboxed frame call back to the
/// gateway. Such a frame's origin is `null`, so the browser treats the
/// call as cross-origin: it asks first (a preflight) for a JSON POST,
/// and lets the page read the answer only if the gateway names that
/// origin. Nothing is granted by this: the routes behind it take no
/// cookie and no stored login, only the one-time secret in the body,
/// which a caller either has or hasn't. Only `null` is named, and only on
/// the routes this wraps.
pub(crate) async fn framed_calls(req: Request, next: Next) -> Response {
    use axum::http::{HeaderValue, Method, header};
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

/// The operator's API, on its own listener, reachable only from the
/// server's loopback (specs/017, ADR 0024). Every route needs the admin
/// token; agent tokens are refused before any route.
pub fn admin_router(gw: Arc<Gateway>) -> Router {
    Router::new()
        .route("/admin/version", get(admin_version))
        .route("/admin/forms", post(admin_form))
        .route("/admin/browser/login-form", post(admin_site_login_form))
        .route("/admin/credentials", get(admin_credentials))
        .route("/admin/google/consent", post(google_consent))
        .route("/admin/google/disconnect", post(google_disconnect))
        .route("/admin/google/status", get(google_status))
        .route("/admin/paperless", get(paperless_status))
        .route(
            "/admin/paperless/admin-password",
            post(paperless_admin_password),
        )
        .route("/admin/feeds/admin-password", post(feeds_admin_password))
        .route("/admin/secret-store", get(secret_store_status))
        .route("/admin/feeds", get(feeds_list))
        .route("/admin/feeds/add", post(feeds_add))
        .route("/admin/feeds/remove", post(feeds_remove))
        .route("/admin/files", get(files::files_list))
        .route("/admin/files/remove", post(files::files_remove))
        .route("/admin/files/status", get(files::files_status))
        .route("/admin/memory", get(memory_list))
        .route("/admin/memory/forget", post(memory_forget))
        .route("/admin/memory/status", get(memory_status))
        .route("/admin/model/check", get(model_check))
        .route("/admin/search/status", get(search_status))
        .route("/admin/search/rebuild", post(search_rebuild))
        .route("/admin/search/check", post(search_check))
        .route("/admin/memory/profile", post(memory_profile))
        .route("/admin/memory/link", post(memory_link))
        .route("/admin/policy", get(policy_list).post(policy_create))
        .route("/admin/policy/revoke", post(policy_revoke))
        .route("/admin/schedules", get(schedules_list))
        .route("/admin/schedules/status", get(schedules_status))
        .route("/admin/schedules/{action}", post(schedules_act))
        // specs/023: long tasks, for `sesh task` and the doctor.
        .route("/admin/tasks", get(tasks_list))
        .route("/admin/tasks/status", get(tasks_status))
        .route("/admin/tasks/cancel", post(tasks_cancel))
        .layer(axum::middleware::from_fn_with_state(
            gw.clone(),
            refuse_agent_tokens,
        ))
        .with_state(gw)
}

/// `sesh doctor`'s `versions` check (specs/017 research.md R7).
async fn admin_version(State(gw): State<Arc<Gateway>>, headers: HeaderMap) -> Response {
    if !admin_ok(&gw, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    Json(json!({"version": sesh_core::VERSION, "schema": sesh_core::SCHEMA_VERSION}))
        .into_response()
}

async fn audit(
    gw: &Gateway,
    agent: &str,
    connector: Option<&str>,
    method: Option<&str>,
    outcome: &'static str,
    reason: String,
) -> bool {
    gw.audit
        .write(&Entry {
            agent: agent.into(),
            execution: None,
            connector: connector.map(str::to_string),
            method: method.map(str::to_string),
            args_summary: json!({}),
            outcome,
            reason: Some(reason),
            call_id: None,
        })
        .await
        .is_ok()
}

/// FR-007: an agent's token is never accepted on this listener.
async fn refuse_agent_tokens(State(gw): State<Arc<Gateway>>, req: Request, next: Next) -> Response {
    if let Some(t) = bearer(req.headers())
        && let Some(agent) = gw.agents.by_token(t)
    {
        audit(
            &gw,
            &agent.name,
            None,
            None,
            "refused",
            "agent token on the approvals listener".into(),
        )
        .await;
        return (StatusCode::FORBIDDEN, "agent tokens aren't accepted here").into_response();
    }
    next.run(req).await
}

const PAGE_JS: &str = r#"<script>
const secret = location.hash.slice(1);
async function send(body) {
  const r = await fetch(location.pathname, {method: "POST", headers: {"content-type": "application/json"},
    body: JSON.stringify(Object.assign({secret}, body))});
  const t = await r.json().catch(() => ({}));
  document.getElementById("result").textContent = t.message || ("Error " + r.status);
  for (const b of document.querySelectorAll("button, input")) b.disabled = true;
}
</script>"#;

fn page(title: &str, body: &str) -> Html<String> {
    Html(format!(
        "<!doctype html><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'>\
<title>{t}</title><style>body{{font:16px system-ui;margin:24px;max-width:640px}}pre{{white-space:pre-wrap;background:#f0efec;padding:12px;border-radius:8px}}\
button{{font-size:18px;padding:10px 20px;margin-right:12px}}@media(prefers-color-scheme:dark){{body{{background:#111;color:#eee}}pre{{background:#222}}}}</style>\
<h1>{t}</h1>{body}<p id=result></p>{PAGE_JS}",
        t = escape(title, FieldKind::Text)
    ))
}

/// The approval page's script (specs/035): the card's buttons, wired by
/// their data attributes as the card script wires them, posting to the
/// page's own address with the request's secret; times in the person's
/// own language. The page's policy allows no inline handlers.
const STRICT_JS: &str = r##"const secret = location.hash.slice(1);
function value(name) {
  const els = [...document.querySelectorAll("#card input")].filter(e => e.name === name);
  if (!els.length) return undefined;
  if (els[0].type === "radio") { const c = els.find(x => x.checked); return c ? c.value : null; }
  return els[0].type === "checkbox" ? els[0].checked : els[0].value;
}
const rel = new Intl.RelativeTimeFormat(undefined, {numeric: "auto"});
for (const t of document.querySelectorAll("time[data-at]")) {
  const d = new Date(t.dataset.at), m = Math.round((d - Date.now()) / 60000);
  if (isNaN(d)) continue;
  t.textContent = t.dataset.style === "relative" ? (Math.abs(m) < 60 ? rel.format(m, "minute") : rel.format(Math.round(m / 60), "hour"))
    : d.toLocaleString(undefined, {dateStyle: "medium", timeStyle: "short"});
}
for (const b of document.querySelectorAll("#card button[data-act]"))
  b.addEventListener("click", async () => {
    const body = {secret, action: b.dataset.act};
    for (const n of (b.dataset.collect || "").split(" ").filter(Boolean)) body[n] = value(n);
    for (const x of document.querySelectorAll("button")) x.disabled = true;
    const out = document.getElementById("result");
    out.textContent = "Working…";
    const r = await fetch(location.pathname, {method: "POST", headers: {"content-type": "application/json"},
      body: JSON.stringify(body)});
    const t = await r.json().catch(() => ({}));
    out.textContent = t.message || ("Error " + r.status);
  });"##;

/// A page that shows values an agent wrote (specs/012 research.md R4): a
/// policy that allows only its own script, no framing, no other origin.
/// `title` names the tab; `card` is the drawn card (the approval's, the
/// same as in the chat: specs/035), laid out as a page.
fn strict_page(title: &str, card: &str) -> Response {
    let nonce = sesh_core::util::random_hex(16).unwrap_or_default();
    let html = format!(
        "<!doctype html><html lang=en class=page><meta charset=utf-8>\
<meta name=viewport content='width=device-width,initial-scale=1'>\
<meta name=color-scheme content=\"light dark\"><title>{t}</title><style>{style}</style>\
{card}<script nonce={nonce}>{STRICT_JS}</script>",
        t = escape(title, FieldKind::Text),
        style = card::STYLE,
    );
    let csp = format!(
        "default-src 'none'; style-src 'unsafe-inline'; script-src 'nonce-{nonce}'; connect-src 'self'; font-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"
    );
    (
        [
            (axum::http::header::CONTENT_SECURITY_POLICY, csp),
            (axum::http::header::X_FRAME_OPTIONS, "DENY".to_string()),
        ],
        Html(html),
    )
        .into_response()
}

fn msg(status: StatusCode, m: &str) -> Response {
    (status, Json(json!({"message": m}))).into_response()
}

fn admin_ok(gw: &Gateway, h: &HeaderMap) -> bool {
    match (&gw.admin_token, bearer(h)) {
        (Some(want), Some(got)) => approvals::ct_eq(want, got),
        _ => false,
    }
}

/// A page grant's owner, the grant's secret in `b`, or the one answer
/// every bad grant gets: a wrong secret, an expired grant and a grant
/// for another page alike (`said.0`), and the store down (`said.1`).
async fn page_owner(
    gw: &Gateway,
    grant: &str,
    b: &Value,
    page: crate::schedule::store::Page,
    said: (&str, &str),
) -> Result<String, Response> {
    let secret = b["secret"].as_str().unwrap_or("");
    match gw
        .schedules
        .grant_owner_for(grant, secret, page, approvals::now())
        .await
    {
        Ok(Some(owner)) => Ok(owner),
        Ok(None) => Err(msg(StatusCode::FORBIDDEN, said.0)),
        Err(_) => Err(msg(StatusCode::SERVICE_UNAVAILABLE, said.1)),
    }
}

/// Every owner is a user (specs/016: there is no Household).
fn known_owner(gw: &Gateway, owner: &str) -> bool {
    gw.users.get(owner).is_some()
}

/// Every card fixture as `(<connector>/<card>[-<state>], page)`, for
/// `examples/card-gallery.rs` (specs/035 research.md R11): the one way
/// the fixtures leave the crate, so they stay beside their cards.
pub fn card_gallery() -> Vec<(String, String)> {
    card::fixtures::all()
        .iter()
        .map(|f| (f.stem(), card::fixtures::page(f)))
        .collect()
}

fn owners(gw: &Gateway) -> Vec<String> {
    gw.users.all().into_iter().map(|u| u.name).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit::Audit;
    use crate::calls::tests::gateway;
    use sesh_core::GatewaySettings;

    /// Both listeners' routers on one address, for these tests.
    async fn serve(gw: Arc<Gateway>) -> String {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        let app = router(gw.clone()).merge(admin_router(gw));
        tokio::spawn(async move { axum::serve(l, app).await });
        url
    }

    #[tokio::test]
    async fn the_operators_stylesheet_is_served_as_it_is_and_nothing_else() {
        // specs/035 FR-012, FR-013, FR-014; contracts/card-page.md.
        let dir = std::env::temp_dir().join(format!("sesh-theme-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("custom.css");
        let css = "html.dark iframe{color-scheme:dark}\n:root{--app-bg:#0b1020}\n";
        std::fs::write(&file, css).unwrap();
        std::fs::write(dir.join("other.css"), "secret{}").unwrap();
        let gw = Arc::new(Gateway {
            theme_file: file.clone(),
            ..gateway(Audit::memory(), GatewaySettings::default())
        });
        let url = serve(gw).await;
        let http = reqwest::Client::new();
        let r = http.get(format!("{url}/theme.css")).send().await.unwrap();
        assert_eq!(r.status(), 200);
        let h = r.headers().clone();
        assert_eq!(h["content-type"], "text/css; charset=utf-8");
        assert_eq!(h["cache-control"], "no-cache");
        assert_eq!(h["x-content-type-options"], "nosniff");
        // Who may frame it is unchanged: nobody, like every page that
        // isn't a card.
        assert_eq!(h["x-frame-options"], "DENY");
        let csp = h["content-security-policy"].to_str().unwrap();
        assert_eq!(csp.matches("frame-ancestors").count(), 1, "{csp}");
        assert!(csp.ends_with("frame-ancestors 'none'"), "{csp}");
        assert_eq!(r.bytes().await.unwrap().as_ref(), css.as_bytes());
        assert!(!framed_page("/theme.css"));
        // An operator's change is served at once; nothing here writes it.
        std::fs::write(&file, ":root{--app-fg:#fff}").unwrap();
        let r = http.get(format!("{url}/theme.css")).send().await.unwrap();
        assert_eq!(r.text().await.unwrap(), ":root{--app-fg:#fff}");
        // Only that one address: nothing under it or beside it, and no
        // way to name another file.
        for path in [
            "/theme.css/",
            "/theme.css/other.css",
            "/theme.css?f=other.css",
            "/other.css",
            "/theme.css/../other.css",
            "/%2e%2e/other.css",
        ] {
            let r = http.get(format!("{url}{path}")).send().await.unwrap();
            let (s, body) = (r.status().as_u16(), r.text().await.unwrap());
            assert!(!body.contains("secret"), "{path}: {body}");
            if path.starts_with("/theme.css?") {
                assert_eq!(s, 200, "{path}");
            } else {
                assert_eq!(s, 404, "{path}");
            }
        }
        let r = http
            .post(format!("{url}/theme.css"))
            .body("x")
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 405);
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            ":root{--app-fg:#fff}"
        );
        // None mounted: an empty stylesheet, not an error.
        std::fs::remove_file(&file).unwrap();
        let r = http.get(format!("{url}/theme.css")).send().await.unwrap();
        assert_eq!(r.status(), 200);
        assert_eq!(r.headers()["content-type"], "text/css; charset=utf-8");
        assert_eq!(r.text().await.unwrap(), "");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn the_icon_font_is_served_as_compiled_in_and_nothing_else() {
        // specs/035 FR-032, contracts/card-page.md `/card-icons.woff2`.
        let gw = Arc::new(gateway(Audit::memory(), GatewaySettings::default()));
        let url = serve(gw).await;
        let http = reqwest::Client::new();
        let r = http
            .get(format!("{url}/card-icons.woff2"))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 200);
        let h = r.headers().clone();
        assert_eq!(h["content-type"], "font/woff2");
        assert_eq!(h["cache-control"], "public, max-age=31536000, immutable");
        assert_eq!(h["x-content-type-options"], "nosniff");
        // Who may frame it is unchanged: nobody, like every page that
        // isn't a card.
        assert_eq!(h["x-frame-options"], "DENY");
        let csp = h["content-security-policy"].to_str().unwrap();
        assert_eq!(csp.matches("frame-ancestors").count(), 1, "{csp}");
        assert!(csp.ends_with("frame-ancestors 'none'"), "{csp}");
        assert!(!framed_page("/card-icons.woff2"));
        assert_eq!(r.bytes().await.unwrap().as_ref(), card::icon::FONT);
        // A card's frame is sandboxed, with no origin of its own, and a
        // font is fetched in CORS mode: it may read it, as it may call.
        let r = http
            .get(format!("{url}/card-icons.woff2"))
            .header("origin", "null")
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 200);
        assert_eq!(r.headers()["access-control-allow-origin"], "null");
        assert_eq!(r.bytes().await.unwrap().as_ref(), card::icon::FONT);
        // Only that one address, and only to read.
        for path in [
            "/card-icons.woff2/",
            "/card-icons.woff2/x",
            "/card-icons.woff",
            "/card-icons.ttf",
            "/assets/card-icons.woff2",
            "/DejaVuSans.ttf",
        ] {
            let r = http.get(format!("{url}{path}")).send().await.unwrap();
            assert_eq!(r.status(), 404, "{path}");
        }
        let r = http
            .post(format!("{url}/card-icons.woff2"))
            .body("x")
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 405);
    }

    #[tokio::test]
    async fn a_person_sees_and_changes_only_their_own_memories() {
        // specs/024 US3; contracts/pages-and-cli.md, "The page".
        use crate::schedule::store::{GRANT_SECS, Page};
        let mut settings = GatewaySettings::default();
        settings.memory.profile_max_facts = 1;
        let gw = Arc::new(gateway(Audit::memory(), settings));
        let home = gw
            .memory
            .insert("ana", "ana-main", "Lives in <b>Tromsø</b> & likes it")
            .await
            .unwrap();
        let milk = gw
            .memory
            .insert("ana", "ana-main", "Prefers oat milk")
            .await
            .unwrap();
        let bens = gw
            .memory
            .insert("ben", "ben-main", "Ben's code word is marigold")
            .await
            .unwrap();
        let now = approvals::now();
        let grant = async |owner: &str, page: Page| {
            gw.schedules
                .grant_for(owner, page, GRANT_SECS, now)
                .await
                .unwrap()
        };
        let (g, secret) = grant("ana", Page::Memories).await;
        let (ben_g, ben_secret) = grant("ben", Page::Memories).await;
        let (sched_g, sched_secret) = grant("ana", Page::Schedules).await;
        let url = serve(gw.clone()).await;
        let http = reqwest::Client::new();
        let post = |path: String, body: Value| {
            let r = http.post(format!("{url}{path}")).json(&body).send();
            async move {
                let r = r.await.unwrap();
                (
                    r.status().as_u16(),
                    r.json::<Value>().await.unwrap_or(Value::Null),
                )
            }
        };
        let state = |g: &str, s: &str| post(format!("/memories/{g}/state"), json!({"secret": s}));
        let act = |g: &str, s: &str, mut body: Value| {
            body["secret"] = json!(s);
            post(format!("/memories/{g}/act"), body)
        };

        // Her facts and no one else's, each with who wrote it and when.
        let (s, v) = state(&g, &secret).await;
        assert_eq!(s, 200);
        let facts = v["facts"].as_array().unwrap();
        assert_eq!(facts.len(), 2);
        assert!(
            facts
                .iter()
                .all(|f| f["agent"] == "ana-main" && f["profile"] == false)
        );
        assert!(
            facts
                .iter()
                .all(|f| f["updated"].as_str().is_some_and(|u| !u.is_empty()))
        );
        let html = v["html"].as_str().unwrap();
        assert!(!v.to_string().contains("marigold"), "ben's fact: {v}");
        // A fact is shown as text, never as markup.
        assert!(
            html.contains("Lives in &lt;b&gt;Tromsø&lt;/b&gt; &amp; likes it")
                && !html.contains("<b>Tromsø"),
            "{html}"
        );
        assert_eq!(
            v["profile"],
            json!({"facts": 0, "chars": 0, "max_facts": 1, "max_chars": 2000})
        );

        // One answer for every bad way in, and it shows nothing.
        let denied = "This link has expired. Ask your agent to show your memories again.";
        for (grant, sec) in [
            (g.as_str(), "wrong"),
            (g.as_str(), ben_secret.as_str()),
            ("no-such-grant", secret.as_str()),
            (sched_g.as_str(), sched_secret.as_str()),
        ] {
            let (s, v) = state(grant, sec).await;
            assert_eq!((s, v["message"].as_str()), (403, Some(denied)), "{grant}");
            assert!(v.get("facts").is_none() && v.get("html").is_none());
            let (s, v) = act(grant, sec, json!({"action": "forget", "fact": home})).await;
            assert_eq!((s, v["message"].as_str()), (403, Some(denied)));
        }
        // An expired grant gets the same.
        let (old, old_secret) = gw
            .schedules
            .grant_for("ana", Page::Memories, 10, now - 60)
            .await
            .unwrap();
        assert_eq!(state(&old, &old_secret).await.0, 403);
        // The memories grant doesn't open her schedules either.
        let (s, _) = post(format!("/schedules/{g}/state"), json!({"secret": secret})).await;
        assert_eq!(s, 403);

        // The profile, within its bound.
        let (s, v) = act(&g, &secret, json!({"action": "profile_on", "fact": home})).await;
        assert_eq!(s, 200, "{v}");
        assert_eq!(v["profile"]["facts"], 1);
        assert!(
            v["html"]
                .as_str()
                .unwrap()
                .contains("<h2>Your profile</h2>")
        );
        let (s, v) = act(&g, &secret, json!({"action": "profile_on", "fact": milk})).await;
        assert_eq!(s, 409);
        assert!(
            v["message"]
                .as_str()
                .unwrap()
                .contains("at most 1 facts and 2000 characters"),
            "{v}"
        );
        assert_eq!(
            gw.memory.profile("ana").await.unwrap().len(),
            1,
            "nothing changed"
        );
        let (s, _) = act(&g, &secret, json!({"action": "profile_off", "fact": home})).await;
        assert_eq!(s, 200);
        assert!(gw.memory.profile("ana").await.unwrap().is_empty());
        assert_eq!(
            gw.memory.list("ana", 10).await.unwrap().len(),
            2,
            "still remembered"
        );

        // Another person's fact is "no longer there" through her grant,
        // and hers through his.
        for action in ["forget", "profile_on", "profile_off"] {
            let (s, _) = act(&g, &secret, json!({"action": action, "fact": bens})).await;
            assert_eq!(s, 404, "{action}");
            let (s, _) = act(&ben_g, &ben_secret, json!({"action": action, "fact": home})).await;
            assert_eq!(s, 404, "{action}");
        }
        assert_eq!(gw.memory.list("ben", 10).await.unwrap().len(), 1);

        // Deleting one; forgetting everything only with the words.
        let (s, v) = act(&g, &secret, json!({"action": "forget", "fact": milk})).await;
        assert_eq!((s, v["facts"].as_array().map(Vec::len)), (200, Some(1)));
        for confirm in [json!(null), json!("yes"), json!("forget")] {
            let (s, _) = act(
                &g,
                &secret,
                json!({"action": "forget_all", "confirm": confirm}),
            )
            .await;
            assert_eq!(s, 400);
        }
        assert_eq!(gw.memory.list("ana", 10).await.unwrap().len(), 1);
        let (s, v) = act(
            &g,
            &secret,
            json!({"action": "forget_all", "confirm": "forget everything"}),
        )
        .await;
        assert_eq!(s, 200);
        assert!(
            v["html"]
                .as_str()
                .unwrap()
                .contains("remember nothing about you yet")
        );
        assert_eq!(
            gw.memory.list("ben", 10).await.unwrap().len(),
            1,
            "never ben's"
        );
        assert_eq!(act(&g, &secret, json!({"action": "rename"})).await.0, 400);

        // An agent's token is refused on every route, even with the secret.
        for (m, path) in [
            ("GET", format!("/memories/{g}")),
            ("GET", format!("/note/{g}?added=1")),
            ("POST", format!("/memories/{g}/state")),
            ("POST", format!("/memories/{g}/act")),
        ] {
            let r = http
                .request(m.parse().unwrap(), format!("{url}{path}"))
                .bearer_auth("tok-alice")
                .json(&json!({"secret": secret}))
                .send()
                .await
                .unwrap();
            assert_eq!(r.status(), 403, "{m} {path}");
        }

        // Each change is audited with the owner and the id, never the text.
        let e = format!("{:?}", gw.audit.entries());
        for want in [
            format!("memory.page.profile ana {home} on"),
            format!("memory.page.profile ana {home} off"),
            format!("memory.page.forgotten ana 1 {milk}"),
            "memory.page.forgotten ana all".to_string(),
        ] {
            assert!(e.contains(&want), "{want}: {e}");
        }
        for text in ["Tromsø", "oat milk", "marigold"] {
            assert!(!e.contains(text), "{text} in the audit log");
        }
    }

    #[tokio::test]
    async fn the_card_edits_and_forgets_and_says_who_changed_what() {
        // specs/031 US1, US2; FR-005, FR-006, FR-010, FR-011, FR-014, FR-015.
        use crate::connectors::memory::{Source, call};
        use crate::schedule::store::Page;
        let settings = GatewaySettings {
            webui_origins: vec!["https://chat.example.net".into()],
            ..Default::default()
        };
        let gw = Arc::new(gateway(Audit::memory(), settings));
        let scope = crate::owners::Scope {
            owner: "ana".into(),
            topic: "t-ana".into(),
        };
        let saved = async |fact: &str| {
            call(&gw, &scope, "alice", "remember", &json!({"fact": fact}))
                .await
                .unwrap()["id"]
                .as_str()
                .unwrap()
                .to_string()
        };
        let home = saved("Lives in <img src=x onerror=alert(1)> Tromsø").await;
        let milk = saved("Prefers oat milk").await;
        let old = gw
            .memory
            .insert("ana", "alice", "From before")
            .await
            .unwrap();
        let (g, secret) = gw
            .schedules
            .grant_for("ana", Page::Memories, CARD_SECS, approvals::now())
            .await
            .unwrap();
        let url = serve(gw.clone()).await;
        let http = reqwest::Client::new();
        let post = |path: String, mut body: Value| {
            body["secret"] = json!(secret);
            let r = http.post(format!("{url}{path}")).json(&body).send();
            async move {
                let r = r.await.unwrap();
                (
                    r.status().as_u16(),
                    r.json::<Value>().await.unwrap_or(Value::Null),
                )
            }
        };
        let act = |body: Value| post(format!("/memory-card/{g}/act"), body);

        // The card is a page for a frame, and holds nothing itself.
        let r = http
            .get(format!("{url}/memory-card/{g}"))
            .send()
            .await
            .unwrap();
        let csp = r.headers()["content-security-policy"]
            .to_str()
            .unwrap()
            .to_string();
        assert!(
            csp.ends_with("frame-ancestors https://chat.example.net"),
            "{csp}"
        );
        let page = r.text().await.unwrap();
        assert!(!page.contains("Tromsø") && !page.contains(&secret));
        // It tells the chat its height and listens to nothing (FR-007).
        assert!(page.contains("iframe:height") && !page.contains("addEventListener(\"message\""));
        assert!(!page.contains("onmessage"));

        // Each memory: its text as text, who changed it last, its history.
        let (s, v) = post(format!("/memory-card/{g}/state"), json!({})).await;
        assert_eq!(s, 200, "{v}");
        let html = v["html"].as_str().unwrap();
        assert!(
            html.contains("&lt;img src=x onerror=alert(1)&gt;") && !html.contains("<img"),
            "{html}"
        );
        assert!(
            html.contains("<bdi dir=auto>sesh</bdi> added this · <time "),
            "{html}"
        );
        assert!(
            html.contains("<li><bdi dir=auto>sesh</bdi> added this in a chat · "),
            "{html}"
        );
        // One from before its history was kept says what the store holds.
        assert!(
            html.contains("Saved by <bdi dir=auto>sesh</bdi> · last changed "),
            "{html}"
        );
        // specs/035: each memory is a group with its id; its editor, a tap
        // away in its place, holds the text exactly, as a value; Forget
        // takes a second tap; its buttons are 36 pixels (specs/031 SC-005).
        card::render::check(html).unwrap();
        assert!(html.starts_with("<div id=card class=touch>"), "{html}");
        assert!(
            html.contains(&format!("<div class=group data-id={home}><div class=view>")),
            "{html}"
        );
        assert!(
            html.contains(
                "<textarea id=text name=text maxlength=500>Lives in &lt;img src=x \
onerror=alert(1)&gt; Tromsø</textarea>"
            ),
            "{html}"
        );
        assert!(
            html.contains("data-act=edit_open data-toggle")
                && html.contains("data-act=edit data-collect=\"text\" data-path=act>Save")
                && html.contains("data-act=forget data-path=act class=danger data-danger"),
            "{html}"
        );
        // A frame can't ask for the words: no forgetting everything here.
        assert!(!html.contains("forget_all"), "{html}");
        let fact = |v: &Value, id: &str| {
            v["facts"]
                .as_array()
                .unwrap()
                .iter()
                .find(|f| f["id"] == id)
                .cloned()
                .unwrap_or(Value::Null)
        };
        assert_eq!(
            fact(&v, &home)["last"],
            json!({"kind": "added", "by": "alice", "place": "chat", "name": "",
                "at": fact(&v, &home)["last"]["at"]})
        );
        assert_eq!(fact(&v, &old)["history"], json!([]));

        // Her edit: the new text, and the latest entry says she did it.
        let (s, v) =
            act(json!({"action": "edit", "fact": milk, "text": " Prefers soy milk "})).await;
        assert_eq!(s, 200, "{v}");
        assert_eq!(fact(&v, &milk)["fact"], "Prefers soy milk");
        assert_eq!(fact(&v, &milk)["agent"], "alice", "who saved it stays");
        assert_eq!(fact(&v, &milk)["last"]["kind"], "edited");
        assert_eq!(fact(&v, &milk)["last"]["by"], "person");
        assert_eq!(fact(&v, &milk)["history"].as_array().unwrap().len(), 2);
        assert!(v["html"].as_str().unwrap().contains("You edited this · "));
        // Past the limit, or empty: refused in plain words, nothing changes.
        for text in ["x".repeat(501), "  ".to_string()] {
            let (s, v) = act(json!({"action": "edit", "fact": milk, "text": text})).await;
            assert_eq!(s, 400);
            assert!(
                v["message"]
                    .as_str()
                    .unwrap()
                    .contains("1 to 500 characters")
            );
        }
        // The same text as another: the two are one, and the card says so.
        let (s, v) = act(json!({"action": "edit", "fact": old, "text": "prefers soy milk."})).await;
        assert_eq!(s, 200);
        assert!(
            v["message"]
                .as_str()
                .unwrap()
                .contains("the other was kept")
        );
        assert_eq!(v["facts"].as_array().unwrap().len(), 2);
        assert_eq!(fact(&v, &old), Value::Null);

        // The profile mark is in the history too; forgetting takes it all.
        let (s, v) = act(json!({"action": "profile_on", "fact": home})).await;
        assert_eq!(s, 200);
        assert_eq!(fact(&v, &home)["last"]["kind"], "profile_on");
        assert!(
            v["html"]
                .as_str()
                .unwrap()
                .contains("<li>You put this in your profile · ")
        );
        // The line under it still says who wrote it.
        assert!(
            v["html"]
                .as_str()
                .unwrap()
                .contains("<p class=note><bdi dir=auto>sesh</bdi> added this · ")
        );
        let (s, v) = act(json!({"action": "forget", "fact": home})).await;
        assert_eq!(s, 200);
        assert_eq!(fact(&v, &home), Value::Null);
        let left = gw.memory.history("ana").await.unwrap();
        assert!(left.iter().all(|e| e.memory == milk), "{left:?}");
        let (s, _) = act(json!({"action": "forget_all", "confirm": "forget everything"})).await;
        assert_eq!(s, 400, "not from a frame");
        // An id that isn't one never reaches the audit log.
        let (s, _) = act(json!({"action": "forget", "fact": "Tromsø is home"})).await;
        assert_eq!(s, 404);
        // The card script sends the group's id as `id` (specs/035).
        let (s, v) = act(json!({"action": "profile_on", "id": milk})).await;
        assert_eq!((s, fact(&v, &milk)["profile"].as_bool()), (200, Some(true)));
        let (s, _) = act(json!({"action": "profile_off", "id": milk})).await;
        assert_eq!(s, 200);

        // Audited as hers, with ids and no text; the operator's mark says so.
        let e = format!("{:?}", gw.audit.entries());
        for want in [
            format!("memory.page.edited ana {milk}"),
            format!("memory.page.profile ana {home} on"),
            format!("memory.page.forgotten ana 1 {home}"),
        ] {
            assert!(e.contains(&want), "{want}: {e}");
        }
        for text in ["Tromsø", "soy milk", "oat milk"] {
            assert!(!e.contains(text), "{text} in the audit log");
        }
        crate::connectors::memory::set_profile(&gw, "ana", &milk, true, &Source::operator())
            .await
            .unwrap();
        let (_, v) = post(format!("/memory-card/{g}/state"), json!({})).await;
        assert!(
            v["html"]
                .as_str()
                .unwrap()
                .contains("<li>The operator put this in your profile · "),
            "{v}"
        );
    }

    #[tokio::test]
    async fn a_change_on_the_card_is_audited_first_or_not_made() {
        // specs/031 FR-014.
        use crate::schedule::store::Page;
        let mut g = gateway(Audit::memory(), GatewaySettings::default());
        g.audit = Audit::Memory {
            entries: Default::default(),
            broken: true,
            fails_after: None,
        };
        let gw = Arc::new(g);
        let id = gw
            .memory
            .insert("ana", "alice", "Prefers oat milk")
            .await
            .unwrap();
        let (grant, secret) = gw
            .schedules
            .grant_for("ana", Page::Memories, CARD_SECS, approvals::now())
            .await
            .unwrap();
        let url = serve(gw.clone()).await;
        let http = reqwest::Client::new();
        for body in [
            json!({"action": "forget", "fact": id}),
            json!({"action": "edit", "fact": id, "text": "Prefers soy milk"}),
            json!({"action": "profile_on", "fact": id}),
        ] {
            let mut body = body;
            body["secret"] = json!(secret);
            let r = http
                .post(format!("{url}/memory-card/{grant}/act"))
                .json(&body)
                .send()
                .await
                .unwrap();
            assert_eq!(r.status(), 503, "{body}");
        }
        let facts = gw.memory.list("ana", 10).await.unwrap();
        assert_eq!(facts.len(), 1);
        assert_eq!(facts[0].fact, "Prefers oat milk");
        assert!(!facts[0].profile);
    }

    /// A gateway where ana's one agent is shown as "Max" and ben has one
    /// of his own, with schedules and tasks for both (specs/034).
    async fn schedules_world() -> Arc<Gateway> {
        let settings = GatewaySettings {
            webui_origins: vec!["https://chat.example.net".into()],
            ..Default::default()
        };
        let mut g = gateway(Audit::memory(), settings);
        let agent = |name: &str, owner: &str, shown: Option<&str>| sesh_core::Agent {
            owner: owner.into(),
            name: name.into(),
            token_sha256: sesh_core::token_hash(&format!("tok-{name}")),
            connectors: vec!["schedule".into()],
            runtime: None,
            display_name: shown.map(String::from),
            persona: None,
        };
        g.agents = crate::Agents::fixed(sesh_core::AgentsFile {
            agents: vec![
                agent("alice", "ana", Some("Max")),
                agent("benbot", "ben", None),
                agent("cybot", "cy", Some("Juno")),
            ],
        });
        let gw = Arc::new(g);
        let sched = |owner: &str, id: &str, agent: &str, name: &str, request: &str| {
            let mut s = crate::schedule::store::tests::sample(owner, id);
            (s.agent, s.name, s.request) = (agent.into(), name.into(), request.into());
            s
        };
        let now = approvals::now();
        let mut weekly = sched(
            "ana",
            "s-weekly",
            "alice",
            "<b>Weekly</b> brief",
            "Sum up my <script>week</script> & mail",
        );
        weekly.ends_at = now + 60 * 86_400;
        let mut tides = sched("ana", "s-tides", "alice", "Tides", "The tides.");
        tides.ends_at = now + 3 * 86_400;
        let bens = sched("ben", "s-bens", "benbot", "Ben's ferries", "Ben's request");
        for s in [&weekly, &tides, &bens] {
            gw.schedules.insert(s, 20).await.unwrap();
        }
        gw.schedules
            .change(
                "ana",
                "s-tides",
                crate::schedule::store::Change::Pause(crate::schedule::store::PausedWhy::Person),
            )
            .await
            .unwrap();
        let task = |owner: &str, id: &str, agent: &str, title: &str| {
            crate::task::store::LongTask::new(
                id,
                owner,
                agent,
                "",
                title,
                "Compare <i>them</i>.",
                now,
                24,
            )
        };
        gw.tasks
            .insert(&task("ana", "t-cross", "alice", "<i>Crossings</i>"), 5)
            .await
            .unwrap();
        let mut done = task("ana", "t-done", "alice", "Old errand");
        gw.tasks.insert(&done, 5).await.unwrap();
        {
            use crate::task::store::State as T;
            done.state = T::Running;
            gw.tasks.save(&done, T::Due).await.unwrap();
            done.end(T::Done, "agent", now);
            gw.tasks.save(&done, T::Running).await.unwrap();
        }
        gw.tasks
            .insert(&task("ben", "t-bens", "benbot", "Ben's errand"), 5)
            .await
            .unwrap();
        gw.tasks
            .add_step(&crate::task::store::Step {
                long_task: Some("t-cross".into()),
                connector: "search".into(),
                method: "web".into(),
                effect: "read".into(),
                outcome: "ok".into(),
                summary: "<b>Nordline</b> 240 kr".into(),
                at: now,
                ..Default::default()
            })
            .await
            .unwrap();
        gw
    }

    #[tokio::test]
    async fn the_schedules_card_shows_and_changes_only_the_persons_own() {
        // specs/034 US1; FR-004 to FR-010.
        use crate::schedule::store::{Page, State as Sched};
        let gw = schedules_world().await;
        let now = approvals::now();
        let (g, secret) = gw.schedules.grant("ana", now).await.unwrap();
        let url = serve(gw.clone()).await;
        let http = reqwest::Client::new();
        let post = |path: String, mut body: Value| {
            if body.get("secret").is_none() {
                body["secret"] = json!(secret);
            }
            let r = http.post(format!("{url}{path}")).json(&body).send();
            async move {
                let r = r.await.unwrap();
                (
                    r.status().as_u16(),
                    r.json::<Value>().await.unwrap_or(Value::Null),
                )
            }
        };
        let state = |focus: Value| post(format!("/schedules-card/{g}/state"), focus);
        let html = |v: &Value| v["html"].as_str().unwrap_or_default().to_string();

        // The card is a page for a frame, and holds nothing itself. The
        // old frame's address serves the same card (FR-004).
        for path in [format!("/schedules-card/{g}"), format!("/frame/{g}")] {
            let r = http.get(format!("{url}{path}")).send().await.unwrap();
            let csp = r.headers()["content-security-policy"]
                .to_str()
                .unwrap()
                .to_string();
            assert!(
                csp.ends_with("frame-ancestors https://chat.example.net"),
                "{path}: {csp}"
            );
            let page = r.text().await.unwrap();
            assert!(page.contains(card::STYLE), "{path}: {page}");
            assert!(
                page.contains("<title>Schedules and tasks</title>"),
                "{page}"
            );
            assert!(
                !page.contains("Weekly") && !page.contains(&secret),
                "{page}"
            );
            assert!(!page.to_ascii_lowercase().contains("<a "), "{page}");
            // It tells the chat its height, also when a section opens or
            // closes, and listens to nothing the chat sends (FR-010).
            assert!(page.contains("iframe:height") && page.contains("\"toggle\""));
            assert!(!page.contains("\"message\"") && !page.contains("onmessage"));
        }
        // Its calls come from a frame with no origin of its own.
        let ask = http
            .request(
                reqwest::Method::OPTIONS,
                format!("{url}/schedules-card/{g}/act"),
            )
            .header("origin", "null")
            .header("access-control-request-method", "POST")
            .header("access-control-request-headers", "content-type")
            .send()
            .await
            .unwrap();
        assert_eq!(ask.status(), 204);
        assert_eq!(ask.headers()["access-control-allow-origin"], "null");
        // So a task's login card asks as the card does, not as the page:
        // its grant is the card's, and an expired one gets the card's
        // words (specs/035: the gateway asks for it, at the card's own
        // address).
        let (s, v) = post(format!("/task-login/{g}/t-cross/state"), json!({})).await;
        assert_eq!(s, 200, "{v}");
        assert_eq!(v["message"], "This task isn't waiting for a login.");
        let (_, v) = post(
            format!("/task-login/{g}/t-cross/state"),
            json!({"secret": "wrong"}),
        )
        .await;
        assert_eq!(v["message"], schedules_card::GONE, "{v}");

        // No focus: everything of hers, nothing of ben's (FR-007).
        let (s, v) = state(json!({})).await;
        assert_eq!(s, 200, "{v}");
        let all = html(&v);
        assert!(
            all.contains("<p class=who><span class=\"ico ico-event_repeat\" aria-hidden=true></span>Schedules and tasks</p>"),
            "{all}"
        );
        assert!(all.contains("<h1>Your schedules and tasks</h1>"), "{all}");
        assert!(all.contains("<h2>Schedules (2)</h2>") && all.contains("<h2>Tasks (2)</h2>"));
        for theirs in ["Ben", "s-bens", "t-bens"] {
            assert!(!all.contains(theirs), "{theirs}: {all}");
        }
        // What an agent or a person wrote is text, set apart (FR-008).
        assert!(
            all.contains("<bdi dir=auto>&lt;b&gt;Weekly&lt;/b&gt; brief</bdi>")
                && all.contains("<bdi dir=auto>&lt;i&gt;Crossings&lt;/i&gt;</bdi>")
                && !all.contains("<b>Weekly")
                && !all.contains("<i>Crossings"),
            "{all}"
        );
        // A row's buttons, by its id: the page's, small; a cancel or a
        // delete takes a second tap, with its question (specs/035).
        let row = |id: &str| -> String {
            let from = format!("<div class=item data-id={id}>");
            let at = all.find(&from).unwrap_or_else(|| panic!("{id}: {all}"));
            let rest = &all[at + from.len()..];
            rest[..rest.find("<div class=item").unwrap_or(rest.len())].to_string()
        };
        let small = |act: &str, label: &str| {
            format!("<button type=button data-act={act} data-path=act class=sm>{label}</button>")
        };
        assert!(row("s-weekly").contains(&small("pause", "Pause")), "{all}");
        assert!(row("s-tides").contains(&small("resume", "Resume")), "{all}");
        assert!(row("s-tides").contains(&small("extend", "Extend")), "{all}");
        assert!(
            !row("s-weekly").contains("data-act=extend"),
            "not in its last week"
        );
        assert!(
            row("s-weekly").contains(
                "<button type=button data-act=cancel data-path=act class=danger data-danger \
data-ask=\"Cancel this schedule? It won&#39;t run again.\" data-go=\"Cancel it\" \
data-keep=\"Keep\">Cancel</button>"
            ),
            "{all}"
        );
        assert!(
            row("t-cross").contains(
                "data-act=cancel_task data-path=act class=danger data-danger \
data-ask=\"Cancel this task? It does nothing more.\" data-go=\"Cancel it\""
            ),
            "{all}"
        );
        assert!(
            row("t-done").contains(
                "data-act=delete_task data-path=act class=danger data-danger \
data-ask=\"Delete this task&#39;s record and its steps?\" data-go=\"Delete it\" \
data-keep=\"Keep\">Delete this record</button>"
            ),
            "{all}"
        );
        // Activity and the notification settings, folded.
        assert!(
            all.contains("<summary>Activity</summary>")
                && all.contains(
                    "<bdi dir=auto>search.web</bdi>: <bdi dir=auto>ok</bdi> — \
<bdi dir=auto>&lt;b&gt;Nordline&lt;/b&gt; 240 kr</bdi>"
                ),
            "{all}"
        );
        assert!(all.contains("<summary>Notifications</summary>") && all.contains("id=daily_max"));
        assert!(!all.contains("<a ") && !all.contains("<script"), "{all}");
        card::render::check(&all).unwrap();

        // A schedule first: its name, its state and its details (FR-011).
        let (_, v) = state(json!({"schedule": "s-weekly"})).await;
        let one = html(&v);
        assert!(
            one.contains("<h1><bdi dir=auto>&lt;b&gt;Weekly&lt;/b&gt; brief</bdi></h1>"),
            "{one}"
        );
        assert!(one.contains("Next run: "), "{one}");
        assert!(one.contains("<summary>Details</summary>") && one.contains("<div class=quote><bdi dir=auto>Sum up my &lt;script&gt;week&lt;/script&gt; &amp; mail</bdi></div>"), "{one}");
        assert!(
            one.contains("Asked of <bdi dir=auto>Max</bdi>"),
            "the display name: {one}"
        );
        assert!(
            one.contains("<div class=group data-id=s-weekly><div class=row><button type=button data-act=loud_on"),
            "{one}"
        );
        assert!(
            one.contains("<h2>Other schedules (1)</h2>") && one.contains("<h2>Tasks (2)</h2>"),
            "{one}"
        );
        // A task first.
        let (_, v) = state(json!({"task": "t-cross"})).await;
        let one = html(&v);
        assert!(
            one.contains("<h1><bdi dir=auto>&lt;i&gt;Crossings&lt;/i&gt;</bdi></h1>"),
            "{one}"
        );
        assert!(
            one.contains("<h2>Schedules (2)</h2>") && one.contains("<h2>Other tasks (1)</h2>"),
            "{one}"
        );
        // A finished task says so once, on the card and on the page.
        let (_, v) = state(json!({"task": "t-done"})).await;
        let one = html(&v);
        assert!(
            one.contains("<p class=note><bdi dir=auto>Finished, nothing was changed</bdi>.</p>"),
            "{one}"
        );
        let (_, v) = post(format!("/schedules/{g}/state"), json!({})).await;
        for h in [one.as_str(), all.as_str(), html(&v).as_str()] {
            assert!(!h.contains("Finished. Finished"), "said twice: {h}");
        }
        // The card script sends the focus in the frame's query (specs/035).
        let (_, v) = post(format!("/schedules-card/{g}/state?s=s-weekly"), json!({})).await;
        assert!(html(&v).contains("<h2>Other schedules (1)</h2>"), "{v}");
        let (_, v) = post(format!("/schedules-card/{g}/state?t=t-cross"), json!({})).await;
        assert!(html(&v).contains("<h2>Other tasks (1)</h2>"), "{v}");
        let (_, v) = post(format!("/schedules-card/{g}/state?s=s-bens"), json!({})).await;
        assert_eq!(html(&v), all, "not hers: no focus");
        // A row's id, as the card script sends it, is the schedule's or
        // the task's (specs/035).
        let (s, _) = post(
            format!("/schedules-card/{g}/act"),
            json!({"id": "s-bens", "action": "pause"}),
        )
        .await;
        assert_eq!(s, 404, "not hers");
        // Ben's ids are no focus: her own card, nothing of his.
        for focus in [
            json!({"schedule": "s-bens"}),
            json!({"task": "t-bens"}),
            json!({"schedule": "nope"}),
        ] {
            let (s, v) = state(focus.clone()).await;
            assert_eq!(s, 200);
            assert_eq!(html(&v), all, "{focus}");
        }

        // Every wrong way in gets one answer, on every route (FR-006).
        let (mem, mem_secret) = gw
            .schedules
            .grant_for("ana", Page::Memories, 3600, now)
            .await
            .unwrap();
        let (old, old_secret) = gw
            .schedules
            .grant_for("ana", Page::Schedules, 10, now - 60)
            .await
            .unwrap();
        for (grant, sec) in [
            (g.as_str(), "wrong"),
            ("nope", secret.as_str()),
            (mem.as_str(), mem_secret.as_str()),
            (old.as_str(), old_secret.as_str()),
        ] {
            for route in ["state", "act", "settings"] {
                let (s, v) = post(
                    format!("/schedules-card/{grant}/{route}"),
                    json!({"secret": sec, "schedule": "s-weekly", "action": "cancel", "daily_max": 1, "results_on": true}),
                )
                .await;
                assert_eq!(
                    (s, v["message"].as_str()),
                    (403, Some(schedules_card::GONE)),
                    "{grant} {route}"
                );
                assert!(v.get("html").is_none());
            }
        }
        assert_eq!(
            gw.schedules.get("ana", "s-weekly").await.unwrap().state,
            Sched::Active
        );

        // Her changes, by the page's own rules, audited as on the page.
        let act = |body: Value| post(format!("/schedules-card/{g}/act"), body);
        let (s, v) = act(json!({"schedule": "s-weekly", "action": "pause"})).await;
        assert_eq!(
            (s, v["message"].as_str()),
            (200, Some("Paused. It won't run until you resume it."))
        );
        assert_eq!(
            gw.schedules.get("ana", "s-weekly").await.unwrap().state,
            Sched::Paused
        );
        let (s, _) = act(json!({"schedule": "s-bens", "action": "cancel"})).await;
        assert_eq!(s, 404, "not hers");
        assert_eq!(
            gw.schedules.get("ben", "s-bens").await.unwrap().state,
            Sched::Active
        );
        let (s, _) = act(json!({"task": "t-bens", "action": "cancel_task"})).await;
        assert_eq!(s, 404, "not hers");
        let (s, v) = act(json!({"task": "t-cross", "action": "cancel_task"})).await;
        assert_eq!(
            (s, v["message"].as_str()),
            (200, Some("Cancelled. It does nothing more.")),
            "{v}"
        );
        let (s, v) = post(
            format!("/schedules-card/{g}/settings"),
            json!({"quiet_from": "22:00", "quiet_to": "07:00", "daily_max": 3, "results_on": false}),
        )
        .await;
        assert_eq!((s, v["message"].as_str()), (200, Some("Saved.")));
        assert_eq!(
            gw.schedules.notify_settings("ana").await.unwrap().daily_max,
            3
        );
        let e = format!("{:?}", gw.audit.entries());
        for want in [
            "schedule s-weekly pause by its owner",
            "task t-cross cancel_task by its owner",
            "notification settings changed by ana",
        ] {
            assert!(e.contains(want), "{want}: {e}");
        }
        for text in ["Weekly", "Sum up", "Crossings", "Nordline"] {
            assert!(!e.contains(text), "{text} in the audit log");
        }
        // The card shows the new state.
        let (_, v) = state(json!({"schedule": "s-weekly"})).await;
        assert!(html(&v).contains("Paused by you"), "{v}");
    }

    #[tokio::test]
    async fn a_task_that_did_not_finish_never_says_finished() {
        // specs/034 follow-up: every task state against what its steps
        // changed, on the page and on the card's focused task. The status
        // line comes from the steps alone (FR-019); the state's words say
        // how it ended, and only a finished task says "Finished".
        use crate::task::store::{LongTask, State as T, Step};
        let gw = schedules_world().await;
        let now = approvals::now();
        fn change(id: &str, outcome: &str, confirmed: bool) -> Step {
            Step {
                long_task: Some(id.into()),
                connector: "testgate".into(),
                method: "act".into(),
                effect: "change".into(),
                outcome: outcome.into(),
                confirmed,
                digest: "testgate.act".into(),
                ..Default::default()
            }
        }
        fn read(id: &str) -> Step {
            Step {
                long_task: Some(id.into()),
                connector: "search".into(),
                method: "web".into(),
                effect: "read".into(),
                outcome: "ok".into(),
                ..Default::default()
            }
        }
        // What the steps came to: nothing (a read, and a change refused),
        // a change waiting for the person, and a change made.
        fn nothing(id: &str) -> Vec<Step> {
            vec![read(id), change(id, "denied", false)]
        }
        fn waits(id: &str) -> Vec<Step> {
            vec![read(id), change(id, "pending", false)]
        }
        fn made(id: &str) -> Vec<Step> {
            vec![read(id), change(id, "approved", true)]
        }
        type Steps = fn(&str) -> Vec<Step>;
        const WAIT: &str = "…Decide on the card in the chat, or from the notification";
        // (state, ended by, its steps, the line as shown); a line that
        // starts with "…" is the end of one that starts with a time.
        let table: Vec<(T, &str, Steps, String)> = vec![
            (
                T::Done,
                "agent",
                nothing,
                "Finished, nothing was changed".into(),
            ),
            (T::Done, "agent", waits, "Finished. Prepared".into()),
            (T::Done, "agent", made, "Finished. Confirmed".into()),
            (
                T::Failed,
                "agent_gone",
                nothing,
                "Stopped: it failed. Nothing was changed".into(),
            ),
            (
                T::Failed,
                "agent_gone",
                waits,
                "Stopped: it failed. Nothing was changed".into(),
            ),
            (
                T::Failed,
                "agent_gone",
                made,
                "Stopped: it failed. Confirmed".into(),
            ),
            (
                T::Cancelled,
                "person",
                nothing,
                "Cancelled by you. Nothing was changed".into(),
            ),
            (
                T::Cancelled,
                "person",
                waits,
                "Cancelled by you. Nothing was changed".into(),
            ),
            (
                T::Cancelled,
                "person",
                made,
                "Cancelled by you. Confirmed".into(),
            ),
            (
                T::Cancelled,
                "operator",
                nothing,
                "Cancelled by the operator. Nothing was changed".into(),
            ),
            (
                T::Cancelled,
                "operator",
                made,
                "Cancelled by the operator. Confirmed".into(),
            ),
            (
                T::Expired,
                "deadline",
                nothing,
                "Stopped at its limit. Nothing was changed".into(),
            ),
            (
                T::Expired,
                "deadline",
                made,
                "Stopped at its limit. Confirmed".into(),
            ),
            (
                T::Waiting,
                "",
                nothing,
                format!("{WAIT}. Nothing has been changed yet"),
            ),
            (T::Waiting, "", waits, format!("{WAIT}. Prepared")),
            (T::Waiting, "", made, format!("{WAIT}. Confirmed")),
            (
                T::Due,
                "",
                nothing,
                "In progress. Nothing has been changed yet".into(),
            ),
            (T::Due, "", waits, "In progress. Prepared".into()),
            (T::Due, "", made, "In progress. Confirmed".into()),
        ];
        for (i, (state, by, steps, _)) in table.iter().enumerate() {
            let id = format!("t-k{i}");
            let mut t = LongTask::new(&id, "ana", "alice", "", &format!("K{i}"), "Do it.", now, 24);
            gw.tasks.insert(&t, 100).await.unwrap();
            if matches!(state, T::Waiting | T::Done) {
                t.state = T::Running;
                gw.tasks.save(&t, T::Due).await.unwrap();
            }
            let from = t.state;
            if *state == T::Waiting {
                t.wait("approval", "ap-1", now);
            } else if !state.live() {
                t.end(*state, by, now);
            }
            gw.tasks.save(&t, from).await.unwrap();
            for mut s in steps(&id) {
                s.at = now;
                gw.tasks.add_step(&s).await.unwrap();
            }
        }
        let url = serve(gw.clone()).await;
        let http = reqwest::Client::new();
        let (g, secret) = gw.schedules.grant("ana", now).await.unwrap();
        let html = |path: String, mut body: Value| {
            body["secret"] = json!(secret);
            let r = http.post(format!("{url}{path}")).json(&body).send();
            async move {
                let v: Value = r.await.unwrap().json().await.unwrap();
                v["html"].as_str().unwrap_or_default().to_string()
            }
        };
        // The text after `open` (itself after `from`), up to its `</p>`.
        let between = |h: &str, from: &str, open: &str| -> String {
            let at = h.find(from).unwrap_or_else(|| panic!("{from} in {h}")) + from.len();
            let rest = &h[at..];
            let rest = &rest[rest.find(open).unwrap() + open.len()..];
            rest[..rest.find("</p>").unwrap()]
                .replace("<bdi dir=auto>", "")
                .replace("</bdi>", "")
        };
        let agrees = |got: &str, want: &str| match want.strip_prefix('…') {
            Some(end) => got.starts_with("Waiting for your approval since ") && got.ends_with(end),
            None => got == want,
        };
        let page = html(format!("/schedules/{g}/state"), json!({})).await;
        for (i, (state, by, _, want)) in table.iter().enumerate() {
            let want = format!("{want}.");
            let on_page = between(
                &page,
                &format!("<b><bdi dir=auto>K{i}</bdi></b>"),
                "</div><p class=note>",
            );
            assert!(
                agrees(&on_page, &want),
                "page, {state:?} by {by:?}: {on_page:?}, not {want:?}"
            );
            let focus = json!({"task": format!("t-k{i}")});
            let card = html(format!("/schedules-card/{g}/state"), focus).await;
            let on_card = between(
                &card,
                &format!("<h1><bdi dir=auto>K{i}</bdi></h1>"),
                "<p class=note>",
            );
            assert!(
                agrees(&on_card, &want),
                "card, {state:?} by {by:?}: {on_card:?}, not {want:?}"
            );
            if *state != T::Done {
                for said in [&on_page, &on_card] {
                    assert!(!said.contains("Finished"), "{state:?}: {said}");
                }
            }
        }
    }

    #[tokio::test]
    async fn the_schedules_card_with_nothing_says_whom_to_ask() {
        // specs/034 Edge Cases: the agent by the name the person knows,
        // or "your agent" when there isn't just one.
        let gw = schedules_world().await;
        let now = approvals::now();
        let url = serve(gw.clone()).await;
        let http = reqwest::Client::new();
        for (owner, want) in [
            (
                "cy",
                "You have no schedules or tasks. Ask <bdi dir=auto>Juno</bdi> to set one up.",
            ),
            (
                "dee",
                "You have no schedules or tasks. Ask your agent to set one up.",
            ),
        ] {
            let (g, secret) = gw.schedules.grant(owner, now).await.unwrap();
            let v: Value = http
                .post(format!("{url}/schedules-card/{g}/state"))
                .json(&json!({"secret": secret}))
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            let html = v["html"].as_str().unwrap();
            assert!(html.contains(want), "{html}");
            assert!(!html.contains("<h2>"), "no empty sections: {html}");
        }
    }

    #[tokio::test]
    async fn the_note_holds_a_count_and_a_way_in_and_only_it_may_be_framed() {
        // specs/024 R5; contracts/pages-and-cli.md, "The note".
        let gw = Arc::new(gateway(Audit::memory(), GatewaySettings::default()));
        gw.memory
            .insert("ana", "ana-main", "Lives in Tromsø")
            .await
            .unwrap();
        assert_eq!(note_text("sesh", 2, 0, 0), "sesh saved 2 memories");
        assert_eq!(
            note_text("max", 1, 1, 1),
            "max saved 1 memory, updated 1 memory, forgot 1 memory"
        );
        assert_eq!(note_text("sesh", 0, 0, 3), "sesh forgot 3 memories");
        let link = note_url(&gw, "g1", "s3cret", "Måns & co", (2, 0, 1));
        assert!(
            link.ends_with("/note/g1?added=2&updated=0&forgotten=1&by=M%C3%A5ns+%26+co#s3cret"),
            "{link}"
        );
        let url = serve(gw.clone()).await;
        let http = reqwest::Client::new();
        let r = http
            .get(format!(
                "{url}/note/g1?added=2&updated=0&forgotten=1&by=%3Cb%3Emax"
            ))
            .send()
            .await
            .unwrap();
        let csp = r.headers()["content-security-policy"]
            .to_str()
            .unwrap()
            .to_string();
        // The note sits in the chat; with no Open WebUI address known
        // here, nobody may frame it (specs/031).
        assert!(csp.ends_with("frame-ancestors 'none'"), "{csp}");
        let html = r.text().await.unwrap();
        // specs/035: the note is a card on the model: its shell, then
        // its /state with the counts and the name from the address's
        // query, which are shown, never trusted.
        assert!(html.contains(card::STYLE), "{html}");
        assert!(
            html.contains(
                "<p class=who><span class=\"ico ico-psychology\" aria-hidden=true></span>Memory</p>"
            ),
            "{html}"
        );
        assert!(
            !html.contains("&lt;b&gt;max") && !html.contains("Tromsø"),
            "{html}"
        );
        let state = |q: &'static str| {
            let (http, url) = (http.clone(), url.clone());
            async move {
                let v: Value = http
                    .post(format!("{url}/note/g1/state{q}"))
                    .header("origin", "null")
                    .json(&json!({"secret": "anything"}))
                    .send()
                    .await
                    .unwrap()
                    .json()
                    .await
                    .unwrap();
                v["html"].as_str().unwrap_or_default().to_string()
            }
        };
        let html = state("?added=2&updated=0&forgotten=1&by=%3Cb%3Emax").await;
        assert!(
            html.contains("<bdi dir=auto>&lt;b&gt;max</bdi> saved 2 memories, forgot 1 memory."),
            "{html}"
        );
        // specs/031 FR-009, specs/034 FR-012: its button puts the memory
        // card in its place, with the same grant. No link.
        assert!(
            html.contains(
                "<p class=who><span class=\"ico ico-psychology\" aria-hidden=true></span>Memory</p>"
            ),
            "{html}"
        );
        assert!(
            html.contains(
                "<button type=button data-act=open data-replace=/memory-card/ class=sm>\
See what I remember</button>"
            ),
            "{html}"
        );
        card::render::check(&html).unwrap();
        assert!(!html.contains("Tromsø"), "the note holds no fact");
        // No name given: the default; counts that aren't numbers: none.
        let html = state("?added=x").await;
        assert!(
            html.contains("<bdi dir=auto>sesh</bdi> changed no memories."),
            "{html}"
        );
        // The page itself is never framed, and shows nothing without the secret.
        let r = http.get(format!("{url}/memories/g1")).send().await.unwrap();
        let csp = r.headers()["content-security-policy"]
            .to_str()
            .unwrap()
            .to_string();
        assert!(csp.contains("frame-ancestors 'none'"), "{csp}");
        assert!(!r.text().await.unwrap().contains("Tromsø"));
    }

    #[tokio::test]
    async fn the_operator_marks_a_profile_fact_and_issues_a_link() {
        // specs/024 FR-023, FR-034.
        let mut settings = GatewaySettings::default();
        settings.memory.profile_max_facts = 1;
        settings.approvals_base_url = "http://sesh.test:7002".into();
        let gw = Arc::new(gateway(Audit::memory(), settings));
        let a = gw
            .memory
            .insert("ana", "ana-main", "Lives in Tromsø")
            .await
            .unwrap();
        let b = gw
            .memory
            .insert("ana", "ana-main", "Prefers oat milk")
            .await
            .unwrap();
        let url = serve(gw.clone()).await;
        let http = reqwest::Client::new();
        let post = |path: &str, token: &str, body: Value| {
            let r = http
                .post(format!("{url}{path}"))
                .bearer_auth(token)
                .json(&body)
                .send();
            async move {
                let r = r.await.unwrap();
                (
                    r.status().as_u16(),
                    r.json::<Value>().await.unwrap_or(Value::Null),
                )
            }
        };
        for path in ["/admin/memory/profile", "/admin/memory/link"] {
            assert_eq!(
                post(path, "wrong", json!({"owner": "ana"})).await.0,
                401,
                "{path}"
            );
            assert_eq!(
                post(path, "tok-alice", json!({"owner": "ana"})).await.0,
                403,
                "{path}"
            );
            assert_eq!(
                post(path, "admin-token", json!({"owner": "zed"})).await.0,
                404,
                "{path}"
            );
        }
        let mark = |id: &str, on: bool| {
            post(
                "/admin/memory/profile",
                "admin-token",
                json!({"owner": "ana", "id": id, "on": on}),
            )
        };
        assert_eq!(mark(&a, true).await.0, 200);
        assert_eq!(
            mark(&b, true).await.0,
            409,
            "the same bound as the person's"
        );
        assert_eq!(mark("no-such-id", true).await.0, 404);
        let list: Value = http
            .get(format!("{url}/admin/memory?owner=ana"))
            .bearer_auth("admin-token")
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let marks: Vec<(String, bool)> = list["facts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| {
                (
                    f["id"].as_str().unwrap().to_string(),
                    f["profile"].as_bool().unwrap(),
                )
            })
            .collect();
        assert!(
            marks.contains(&(a.clone(), true)) && marks.contains(&(b.clone(), false)),
            "{marks:?}"
        );
        assert_eq!(mark(&a, false).await.0, 200);
        assert!(gw.memory.profile("ana").await.unwrap().is_empty());

        // The link opens her memories page, and only that.
        let (s, v) = post("/admin/memory/link", "admin-token", json!({"owner": "ana"})).await;
        assert_eq!((s, v["hours"].as_u64()), (200, Some(24)));
        let link = v["url"].as_str().unwrap();
        let (page, secret) = link.split_once('#').unwrap();
        let grant = page
            .strip_prefix("http://sesh.test:7002/memories/")
            .unwrap();
        let state: Value = http
            .post(format!("{url}/memories/{grant}/state"))
            .json(&json!({"secret": secret}))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(state["facts"].as_array().unwrap().len(), 2);
        let r = http
            .post(format!("{url}/schedules/{grant}/state"))
            .json(&json!({"secret": secret}))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 403);
        let e = format!("{:?}", gw.audit.entries());
        assert!(
            e.contains(&format!("memory.profile.set ana {a} on")) && e.contains("memory.link ana"),
            "{e}"
        );
        assert!(
            !e.contains("Tromsø") && !e.contains(secret),
            "no fact and no secret in the audit log"
        );
    }

    #[tokio::test]
    async fn the_operator_lists_and_forgets_one_owners_memories() {
        let gw = Arc::new(gateway(Audit::memory(), GatewaySettings::default()));
        let keep = gw
            .memory
            .insert("ana", "house", "the bins go out on Tuesday")
            .await
            .unwrap();
        let gone = gw
            .memory
            .insert("ana", "house", "the gate code changed")
            .await
            .unwrap();
        let url = serve(gw.clone()).await;
        let http = reqwest::Client::new();
        let r = http
            .get(format!("{url}/admin/memory?owner=ana"))
            .bearer_auth("tok-alice")
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 403, "agents never reach the operator's view");
        let l: Value = http
            .get(format!("{url}/admin/memory?owner=ana"))
            .bearer_auth("admin-token")
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(l["facts"].as_array().unwrap().len(), 2);
        assert_eq!(l["facts"][0]["id"], gone.as_str(), "newest first");
        let none = http
            .get(format!("{url}/admin/memory?owner=zed"))
            .bearer_auth("admin-token")
            .send()
            .await
            .unwrap();
        assert_eq!(none.status(), 404);
        let f: Value = http
            .post(format!("{url}/admin/memory/forget"))
            .bearer_auth("admin-token")
            .json(&json!({"owner": "ana", "id": gone}))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(f["forgotten"], 1);
        let l = gw.memory.list("ana", 10).await.unwrap();
        assert_eq!(
            l.iter().map(|f| f.id.clone()).collect::<Vec<_>>(),
            vec![keep]
        );
        let e = format!("{:?}", gw.audit.entries());
        assert!(
            e.contains("memory.forgotten ana 1") && !e.contains("gate code"),
            "no fact text in the audit log: {e}"
        );
        let st: Value = http
            .get(format!("{url}/admin/memory/status"))
            .bearer_auth("admin-token")
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        // No embedding model here: nothing is embedded, so nothing waits
        // (specs/027: a fact's vector is its passage's, in the index).
        assert_eq!(
            (
                st["state"].as_str(),
                st["missing"].as_u64(),
                st["embed"].as_bool()
            ),
            (Some("ok"), Some(0), Some(false))
        );
        let all: Value = http
            .post(format!("{url}/admin/memory/forget"))
            .bearer_auth("admin-token")
            .json(&json!({"owner": "ana", "all": true}))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(all["forgotten"], 1);
    }

    #[tokio::test]
    async fn agent_tokens_are_refused_and_admin_needs_its_token() {
        let gw = Arc::new(gateway(Audit::memory(), GatewaySettings::default()));
        let url = serve(gw.clone()).await;
        let http = reqwest::Client::new();
        let r = http
            .get(format!("{url}/admin/credentials"))
            .bearer_auth("tok-alice")
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 403);
        assert!(
            gw.audit
                .entries()
                .iter()
                .any(|e| e.reason.as_deref() == Some("agent token on the approvals listener"))
        );
        let r = http
            .get(format!("{url}/admin/credentials"))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 401);
        let r = http
            .get(format!("{url}/admin/credentials"))
            .bearer_auth("admin-token")
            .send()
            .await
            .unwrap();
        let list: Value = r.json().await.unwrap();
        assert_eq!(list[0]["name"], "TOKEN");
        assert_eq!(list[0]["state"], "missing");
    }

    #[tokio::test]
    async fn a_site_login_form_stores_one_owners_login_for_one_site() {
        let gw = Arc::new(gateway(Audit::memory(), GatewaySettings::default()));
        let url = serve(gw.clone()).await;
        let http = reqwest::Client::new();
        let ask = |b: Value| {
            http.post(format!("{url}/admin/browser/login-form"))
                .bearer_auth("admin-token")
                .json(&b)
                .send()
        };
        assert_eq!(
            ask(json!({"owner": "ana", "site": "https://x.org"}))
                .await
                .unwrap()
                .status(),
            400
        );
        assert_eq!(
            ask(json!({"owner": "zed", "site": "x.org"}))
                .await
                .unwrap()
                .status(),
            404
        );
        let r: Value = ask(json!({"owner": "ana", "site": "fake-bank.test"}))
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let (path, secret) = r["url"]
            .as_str()
            .unwrap()
            .trim_start_matches("http://127.0.0.1:7002")
            .split_once('#')
            .unwrap();
        let page = http
            .get(format!("{url}{path}"))
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        assert!(
            page.contains("fake-bank.test") && page.contains("Password"),
            "{page}"
        );
        let post = |v: Value| {
            http.post(format!("{url}{path}"))
                .json(&json!({"secret": secret, "value": v.to_string()}))
                .send()
        };
        assert_eq!(
            post(json!({"username": "ana"})).await.unwrap().status(),
            400,
            "a password is needed"
        );
        assert_eq!(
            post(json!({"username": "ana", "password": "pw", "totp": "not base32!"}))
                .await
                .unwrap()
                .status(),
            400
        );
        assert_eq!(
            post(json!({"username": "ana", "password": "hunter2-x", "totp": ""}))
                .await
                .unwrap()
                .status(),
            200
        );
        let key = sesh_core::credential_key(
            "browser",
            &crate::browser::sites::credential_name("ana", "fake-bank.test"),
        );
        let v: Value = serde_json::from_str(&gw.secrets.get(&key).await.unwrap().unwrap()).unwrap();
        assert_eq!(v["password"], "hunter2-x");
        assert!(!format!("{:?}", gw.audit.entries()).contains("hunter2-x"));
    }

    #[tokio::test]
    async fn a_form_stores_once_and_never_echoes() {
        let gw = Arc::new(gateway(Audit::memory(), GatewaySettings::default()));
        let url = serve(gw.clone()).await;
        let http = reqwest::Client::new();
        let r = http
            .post(format!("{url}/admin/forms"))
            .bearer_auth("admin-token")
            .json(&json!({"connector": "search", "name": "TOKEN"}))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 404, "only declared credentials");
        let r: Value = http
            .post(format!("{url}/admin/forms"))
            .bearer_auth("admin-token")
            .json(&json!({"connector": "testcred", "name": "TOKEN"}))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let link = r["url"].as_str().unwrap();
        let (path, secret) = link
            .trim_start_matches("http://127.0.0.1:7002")
            .split_once('#')
            .unwrap();
        let post = |s: &str, v: &str| {
            http.post(format!("{url}{path}"))
                .json(&json!({"secret": s, "value": v}))
                .send()
        };
        assert_eq!(post("wrong", "x").await.unwrap().status(), 403);
        let ok = post(secret, "s3cret-value-1").await.unwrap();
        assert_eq!(ok.status(), 200);
        assert!(!ok.text().await.unwrap().contains("s3cret-value-1"));
        assert_eq!(
            post(secret, "other").await.unwrap().status(),
            409,
            "one use"
        );
        assert_eq!(
            gw.secrets.get("TESTCRED__TOKEN").await.unwrap().as_deref(),
            Some("s3cret-value-1")
        );
        assert!(!format!("{:?}", gw.audit.entries()).contains("s3cret-value-1"));
        assert!(!format!("{:?}", gw.audit.entries()).contains(secret));
    }

    /// Asks for `testgate.act` as alice's script would, with `args`.
    async fn ask_act(gw: &Gateway, args: Value) -> approvals::Request {
        let desc = gw
            .connectors
            .iter()
            .find(|c| c.name == "testgate")
            .unwrap()
            .methods["act"]
            .clone();
        let shown = approvals::display_name(&gw.agents, "alice");
        let ask = approvals::Ask {
            choices: None,
            quiet_until: None,
            agent: "alice",
            shown: shown.as_deref(),
            execution: "exec_page",
            topic: "t",
            connector: "testgate",
            method: "act",
            description: "A side effect.",
            args: &args,
            fields: approvals::fields::to_json(&approvals::fields::shown_fields(
                &desc,
                &[],
                &[],
                &args,
            )),
            target: None,
        };
        let approvals::Gate::Pending(r) = approvals::gate(
            &gw.approvals,
            &gw.notifier,
            &gw.approval_limits(),
            &ask,
            approvals::now(),
        )
        .await
        else {
            panic!()
        };
        r
    }

    fn last_secret(gw: &Gateway) -> String {
        gw.notifier
            .sent()
            .last()
            .unwrap()
            .link
            .rsplit('#')
            .next()
            .unwrap()
            .to_string()
    }

    #[tokio::test]
    async fn the_phones_port_serves_no_admin_route() {
        // specs/017 FR-011: every /admin path is "not found" on :7002.
        let gw = Arc::new(gateway(Audit::memory(), GatewaySettings::default()));
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        let app = router(gw.clone());
        tokio::spawn(async move { axum::serve(l, app).await });
        let http = reqwest::Client::new();
        for (m, path) in [
            ("GET", "/admin/version"),
            ("GET", "/admin/policy"),
            ("POST", "/admin/policy"),
            ("POST", "/admin/forms"),
            ("GET", "/admin/credentials"),
            ("POST", "/admin/google/consent"),
            ("GET", "/admin/memory"),
            ("POST", "/admin/memory/profile"),
            ("POST", "/admin/memory/link"),
            ("GET", "/admin/feeds"),
            ("GET", "/admin/secret-store"),
            ("GET", "/admin/schedules"),
            ("GET", "/admin/schedules/status"),
            ("POST", "/admin/schedules/run"),
            ("POST", "/admin/schedules/cancel"),
            ("GET", "/admin/tasks"),
            ("GET", "/admin/tasks/status"),
            ("POST", "/admin/tasks/cancel"),
        ] {
            let r = http
                .request(m.parse().unwrap(), format!("{url}{path}"))
                .bearer_auth("admin-token")
                .json(&json!({}))
                .send()
                .await
                .unwrap();
            assert_eq!(r.status(), 404, "{m} {path}");
        }
        // The admin listener's router has them.
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let admin = format!("http://{}", l.local_addr().unwrap());
        let app = admin_router(gw);
        tokio::spawn(async move { axum::serve(l, app).await });
        let v: Value = http
            .get(format!("{admin}/admin/version"))
            .bearer_auth("admin-token")
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(
            v,
            json!({"version": sesh_core::VERSION, "schema": sesh_core::SCHEMA_VERSION})
        );
        let r = http
            .get(format!("{admin}/admin/version"))
            .bearer_auth("tok-alice")
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 403, "an agent token, refused");
    }

    #[tokio::test]
    async fn the_operator_lists_makes_and_revokes_rules() {
        // specs/015 US3, contracts/admin-api.md.
        let gw = Arc::new(gateway(Audit::memory(), GatewaySettings::default()));
        let url = serve(gw.clone()).await;
        let http = reqwest::Client::new();
        let post = |path: &str, tok: &str, body: Value| {
            http.post(format!("{url}{path}"))
                .bearer_auth(tok)
                .json(&body)
                .send()
        };
        let ok = json!({"owner": "ana", "agent": "alice", "action": "testgate.act",
            "scope": {"note": ["water the plants"]}, "effect": "allow"});
        assert_eq!(
            post("/admin/policy", "tok-alice", ok.clone())
                .await
                .unwrap()
                .status(),
            403,
            "SC-005: never an agent"
        );
        assert_eq!(
            post("/admin/policy", "wrong", ok.clone())
                .await
                .unwrap()
                .status(),
            401
        );
        for (patch, why) in [
            (
                json!({"action": "browser.upload", "scope": {"site": ["x.org"]}}),
                "uploads never stand",
            ),
            (json!({"action": "mail.draft"}), "not a standing row"),
            (json!({"scope": {"site": ["x.org"]}}), "an undeclared field"),
            (json!({"owner": "zed"}), "no such user"),
            (json!({"agent": "nobody"}), "not the owner's agent"),
            (json!({"effect": "maybe"}), "bad effect"),
        ] {
            let mut b = ok.clone();
            for (k, v) in patch.as_object().unwrap() {
                b[k] = v.clone();
            }
            let r = post("/admin/policy", "admin-token", b).await.unwrap();
            assert_eq!(r.status(), 400, "{why}");
        }
        let made: Value = post("/admin/policy", "admin-token", ok)
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let id = made["rule"]["id"].as_str().unwrap().to_string();
        assert_eq!(made["rule"]["state"], "active");
        let list: Value = http
            .get(format!("{url}/admin/policy?owner=ana"))
            .bearer_auth("admin-token")
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(list["rules"][0]["id"], id.as_str());
        let r = post("/admin/policy/revoke", "admin-token", json!({"id": id}))
            .await
            .unwrap();
        assert_eq!(r.status(), 200);
        let r = post("/admin/policy/revoke", "admin-token", json!({"id": id}))
            .await
            .unwrap();
        assert_eq!(r.status(), 200, "revoking twice is fine");
        let list: Value = http
            .get(format!("{url}/admin/policy?owner=ana"))
            .bearer_auth("admin-token")
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(
            list["rules"].as_array().unwrap().is_empty(),
            "only active rules"
        );
        let e = format!("{:?}", gw.audit.entries());
        assert!(
            e.contains(&format!("policy.rule {id} created"))
                && e.contains(&format!("policy.rule {id} revoked"))
        );
        assert!(!e.contains("water the plants"));
    }

    #[tokio::test]
    async fn only_the_households_open_webui_may_frame_a_card_and_nothing_frames_a_page() {
        // specs/031 FR-003, US3 scenario 3.
        assert!(framed_page("/card/x") && framed_page("/note/g") && framed_page("/frame/g"));
        assert!(framed_page("/task-login/g/t") && framed_page("/live/abc"));
        assert!(framed_page("/credential-card/f1") && framed_page("/google-card/c1"));
        assert!(framed_page("/logins-card/g1") && !framed_page("/logins-card/g1/act"));
        assert!(!framed_page("/credential-card/f1/state") && !framed_page("/google/start/c1"));
        assert!(framed_page("/memory-card/g"));
        assert!(framed_page("/schedules-card/g") && !framed_page("/schedules-card/g/state"));
        for own in [
            "/approve/x",
            "/memories/g",
            "/schedules/g",
            "/live/abc/control",
            "/memory-card/g/act",
            "/memory-card/",
            "/schedules-card/",
            "/schedules-card/g/act",
            "/form/x",
            "/live/",
        ] {
            assert!(!framed_page(own), "{own}");
        }
        let settings = GatewaySettings {
            webui_origins: vec![
                "https://chat.example.net".into(),
                "http://127.0.0.1:3000".into(),
            ],
            ..Default::default()
        };
        let gw = Arc::new(gateway(Audit::memory(), settings));
        let r = ask_act(&gw, json!({"note": "n"})).await;
        let ttl = std::time::Duration::from_secs(60);
        let (card, _) = gw.cards.issue(&r.id, "alice", "id-ana", ttl);
        let url = serve(gw.clone()).await;
        let policy = |path: String| {
            let url = url.clone();
            async move {
                let r = reqwest::get(format!("{url}{path}")).await.unwrap();
                (
                    r.headers()
                        .get("content-security-policy")
                        .map(|v| v.to_str().unwrap().to_string())
                        .unwrap_or_default(),
                    r.headers().contains_key("x-frame-options"),
                )
            }
        };
        let who = "frame-ancestors https://chat.example.net http://127.0.0.1:3000";
        for framed in [
            format!("/card/{card}"),
            "/note/g1?added=1".to_string(),
            "/frame/g1".to_string(),
            "/schedules-card/g1".to_string(),
            "/task-login/g1/t1".to_string(),
            "/live/abc".to_string(),
        ] {
            let (csp, xfo) = policy(framed.clone()).await;
            assert!(csp.ends_with(who), "{framed}: {csp}");
            assert_eq!(csp.matches("frame-ancestors").count(), 1, "{framed}: {csp}");
            assert!(!xfo, "{framed}");
        }
        for own in [
            format!("/approve/{}", r.id),
            "/memories/g1".to_string(),
            "/schedules/g1".to_string(),
            "/live/abc/control".to_string(),
        ] {
            let (csp, xfo) = policy(own.clone()).await;
            assert!(csp.ends_with("frame-ancestors 'none'"), "{own}: {csp}");
            assert_eq!(csp.matches("frame-ancestors").count(), 1, "{own}: {csp}");
            assert!(xfo, "{own}");
        }
        // No address known: nobody frames anything.
        assert_eq!(
            GatewaySettings::default().frame_ancestors(),
            "frame-ancestors 'none'"
        );
    }

    /// What a card shows when the person's data holds
    /// `text` in every outside place it has: each card's arm seeds its
    /// store with `text` as the owner's, makes a grant and returns the
    /// `html` of its `/state`. A new card adds its arm.
    async fn hostile_state(gw: &Arc<Gateway>, url: &str, prefix: &str, text: &str) -> String {
        // The `html` of `POST {path}/state` with `body`.
        async fn state_of(url: &str, path: &str, query: String, body: Value) -> String {
            let v: Value = reqwest::Client::new()
                .post(format!("{url}{path}/state{query}"))
                .json(&body)
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            v["html"]
                .as_str()
                .unwrap_or_else(|| panic!("{path}: no html: {v}"))
                .to_string()
        }
        // A card's address on the test listener: its path and its secret.
        fn at(card: &str) -> (String, String) {
            let (path, secret) = card.split_once('#').unwrap();
            let path = path.split_once("://").map_or(path, |(_, p)| p);
            (path[path.find('/').unwrap()..].to_string(), secret.into())
        }
        match prefix {
            // Its own gateway, whose Google is a fake with `text` in every
            // event's title and place.
            "/agenda-card/" => agenda_card::hostile_state(text).await,
            // Its own gateway, whose Google is a fake with `text` in each
            // of a draft's fields.
            "/draft-card/" => draft_card::hostile_state(text).await,
            "/logins-card/" => {
                // A site is a validated host name when it is saved; one
                // that isn't is still drawn as outside text.
                gw.logins.saved("ana", text, "person", 1).await.unwrap();
                let (path, secret) = at(&logins_card(gw, "ana").await.unwrap());
                state_of(url, &path, String::new(), json!({"secret": secret})).await
            }
            "/google-card/" => {
                // Nothing on it is from outside: every word is the
                // gateway's, in each of its states.
                let _ = text;
                let (path, secret) = at(&google_card(gw, "ana"));
                state_of(url, &path, String::new(), json!({"secret": secret})).await
            }
            "/credential-card/" => {
                // A card is made only for a validated host name; one that
                // isn't is still drawn as outside text.
                let (path, secret) = at(&login_card(gw, "ana", text, true).await.unwrap());
                state_of(url, &path, String::new(), json!({"secret": secret})).await
            }
            "/task-login/" => {
                // A task waiting on a "site" that is hostile text: its card
                // is the site login card made for it.
                use crate::task::store::{LongTask, State as T};
                let now = approvals::now();
                let id = format!("t-{}", &approvals::sha256_hex(text)[..12]);
                let mut t = LongTask::new(&id, "ana", "alice", "", "Errand", "Do it", now, 24);
                gw.tasks.insert(&t, 100).await.unwrap();
                t.state = T::Running;
                gw.tasks.save(&t, T::Due).await.unwrap();
                t.wait("login", text, now);
                gw.tasks.save(&t, T::Running).await.unwrap();
                let (g, secret) = gw.schedules.grant("ana", now).await.unwrap();
                let html = state_of(
                    url,
                    &format!("/task-login/{g}/{id}"),
                    String::new(),
                    json!({"secret": secret}),
                )
                .await;
                assert!(html.contains("a task is waiting"), "{html}");
                html
            }
            "/live/" => {
                // Nothing on it is from outside: the agent's display name
                // is the operator's, and the stream's words are written as
                // text by its script.
                let _ = text;
                let ttl = std::time::Duration::from_secs(60);
                let (id, secret) = gw.browser.live.issue("alice", "u1", ttl);
                let html = state_of(
                    url,
                    &format!("/live/{id}"),
                    String::new(),
                    json!({"secret": secret}),
                )
                .await;
                assert!(html.contains("<div class=live><img id=live"), "{html}");
                html
            }
            // The name in the address's query is shown, never trusted.
            // A request's argument and an extra argument's name and
            // value; its summary, its details and its standing rule's
            // scope all show them.
            "/card/" => {
                // Its own gateway: a few pending requests are all one
                // agent may have.
                let gw = &Arc::new(gateway(Audit::memory(), GatewaySettings::default()));
                let url = &serve(gw.clone()).await;
                let mut args = serde_json::Map::new();
                args.insert("note".into(), json!(text));
                args.insert(text.into(), json!(text));
                let r = ask_act(gw, Value::Object(args)).await;
                let ttl = std::time::Duration::from_secs(60);
                let (card, secret) = gw.cards.issue(&r.id, "alice", "id-ana", ttl);
                let path = format!("/card/{card}");
                state_of(url, &path, String::new(), json!({"secret": secret})).await
            }
            "/note/" => {
                let by: String = url::form_urlencoded::byte_serialize(text.as_bytes()).collect();
                state_of(url, "/note/g1", "?added=1&by=".to_string() + &by, json!({})).await
            }
            // A memory's text, hers; and the history's name of a run.
            "/memory-card/" => {
                use crate::connectors::memory::Source;
                let id = gw.memory.insert("ana", "alice", text).await.unwrap();
                let by = Source {
                    agent: Some("alice".into()),
                    place: "schedule",
                    name: text.into(),
                };
                crate::connectors::memory::set_profile(gw, "ana", &id, true, &by)
                    .await
                    .unwrap();
                let now = approvals::now();
                let (g, secret) = gw
                    .schedules
                    .grant_for("ana", crate::schedule::store::Page::Memories, 3600, now)
                    .await
                    .unwrap();
                let path = format!("/memory-card/{g}");
                state_of(url, &path, String::new(), json!({"secret": secret})).await
            }
            // A schedule's name and request, a task's title, request,
            // what it waits for and a step's summary, all hers.
            "/schedules-card/" | "/frame/" => {
                use std::sync::atomic::{AtomicUsize, Ordering};
                static N: AtomicUsize = AtomicUsize::new(0);
                let n = N.fetch_add(1, Ordering::Relaxed);
                let now = approvals::now();
                let mut s = crate::schedule::store::tests::sample("ana", &format!("s-h{n}"));
                // A name is at most 60 characters; the request holds all of it.
                let name: String = text.chars().take(60).collect();
                (s.agent, s.name, s.request) = ("alice".into(), name.clone(), text.into());
                gw.schedules.insert(&s, 1000).await.unwrap();
                let mut t = crate::task::store::LongTask::new(
                    &format!("t-h{n}"),
                    "ana",
                    "alice",
                    "",
                    &name,
                    text,
                    now,
                    24,
                );
                gw.tasks.insert(&t, 1000).await.unwrap();
                {
                    use crate::task::store::State as T;
                    t.state = T::Running;
                    gw.tasks.save(&t, T::Due).await.unwrap();
                    t.wait("login", text, now);
                    gw.tasks.save(&t, T::Running).await.unwrap();
                }
                gw.tasks
                    .add_step(&crate::task::store::Step {
                        long_task: Some(t.id.clone()),
                        connector: text.into(),
                        method: "web".into(),
                        effect: "read".into(),
                        outcome: text.into(),
                        summary: text.into(),
                        at: now,
                        ..Default::default()
                    })
                    .await
                    .unwrap();
                let (g, secret) = gw.schedules.grant("ana", now).await.unwrap();
                let mut all = String::new();
                for q in [String::new(), format!("?s=s-h{n}"), format!("?t=t-h{n}")] {
                    let path = format!("/schedules-card/{g}");
                    all.push_str(&state_of(url, &path, q, json!({"secret": secret})).await);
                }
                all
            }
            _ => panic!(
                "{prefix} is on the model, but its /state isn't drawn with hostile text here"
            ),
        }
    }

    /// specs/035 FR-022: a card drawn with hostile outside text holds no
    /// link, script, event or style attribute, no tag or attribute the
    /// renderer doesn't write, no unescaped markup from the text and no
    /// unmarked hidden character.
    fn a_safe_card(what: &str, text: &str, html: &str) {
        card::render::check(html).unwrap_or_else(|e| panic!("{what}: {e}\n{text:?}\n{html}"));
        if text.contains('<') {
            assert!(!html.contains(text), "{what}: {text} drawn as markup");
        }
    }

    /// specs/034 FR-003, US4: every page a frame in the chat may show is
    /// a card: the one frame rule and the shared base, and no link.
    /// specs/035 FR-022: and every card's `/state`, drawn with hostile
    /// outside text, is safe.
    #[tokio::test]
    async fn every_frame_in_the_chat_is_a_card() {
        // Each kind of framed page, by its prefix, with an address of it.
        let frames = [
            ("/card/", "/card/c1"),
            ("/note/", "/note/g1?added=2&by=max"),
            ("/frame/", "/frame/g1"),
            ("/task-login/", "/task-login/g1/t1"),
            ("/live/", "/live/abc"),
            ("/memory-card/", "/memory-card/g1"),
            ("/credential-card/", "/credential-card/f1"),
            ("/google-card/", "/google-card/c1"),
            ("/logins-card/", "/logins-card/g1"),
            ("/schedules-card/", "/schedules-card/g1"),
            ("/agenda-card/", "/agenda-card/g1"),
            ("/draft-card/", "/draft-card/g1"),
        ];
        for p in FRAMED_CARDS.iter().chain(FRAMED_TREES) {
            assert!(
                frames.iter().any(|(q, _)| q == p),
                "{p} is a framed page this test doesn't check"
            );
        }
        // The check itself catches what it must, on every hostile card.
        let texts = card::fixtures::hostile_texts();
        for (f, text) in card::fixtures::hostile().iter().zip(&texts) {
            a_safe_card("a hostile fixture", text, &card::render::card(&f.content));
        }
        let gw = Arc::new(gateway(Audit::memory(), GatewaySettings::default()));
        let url = serve(gw.clone()).await;
        for (prefix, path) in frames {
            assert!(framed_page(path.split('?').next().unwrap()), "{path}");
            let html = reqwest::get(format!("{url}{path}"))
                .await
                .unwrap()
                .text()
                .await
                .unwrap();
            {
                // contracts/card-page.md: the shared style, the colour
                // scheme, and no script but the nonce'd card script.
                assert!(html.contains(card::STYLE), "{path}: the style\n{html}");
                assert!(
                    html.contains("<meta name=color-scheme content=\"light dark\">"),
                    "{path}"
                );
                assert_eq!(html.matches("<script").count(), 1, "{path}: one script");
                // The live view's stream is the one script of a card's
                // own (spec FR-008), before the card script in its tag.
                let own = if prefix == "/live/" {
                    crate::browser::live::STREAM_JS
                } else {
                    ""
                };
                assert!(
                    html.contains(&format!(">{own}{}</script>", card::CARD_JS)),
                    "{path}: the card script"
                );
                for text in &texts {
                    let state = hostile_state(&gw, &url, prefix, text).await;
                    a_safe_card(path, text, &state);
                }
            }
            assert!(
                !html.to_ascii_lowercase().contains("<a "),
                "{path}: a link\n{html}"
            );
            // Every card says what it is above its title (specs/034).
            if path.starts_with("/memory-card/") {
                assert!(
                    html.contains("<p class=who><span class=\"ico ico-psychology\" aria-hidden=true></span>Memory</p>"),
                    "{path}: its label\n{html}"
                );
            }
        }
    }

    #[tokio::test]
    async fn the_page_the_card_and_the_push_name_the_agent_by_its_display_name() {
        // specs/034 follow-up (specs/024 FR-003): where the id was shown
        // to the person, the display name is, with the id in brackets;
        // the stored request and the audit keep the id.
        let mut g = gateway(Audit::memory(), GatewaySettings::default());
        let mut agents = g.agents.all();
        agents
            .iter_mut()
            .find(|a| a.name == "alice")
            .unwrap()
            .display_name = Some("max".into());
        g.agents = crate::Agents::fixed(sesh_core::AgentsFile { agents });
        let gw = Arc::new(g);
        let r = ask_act(&gw, json!({"note": "water the plants"})).await;
        let push = gw.notifier.sent().last().unwrap().clone();
        assert_eq!(push.title, "Approve: max wants to run testgate.act");
        assert_eq!(
            push.message,
            "max (alice) wants to run testgate.act. Tap to review."
        );
        let url = serve(gw.clone()).await;
        let page = reqwest::get(format!("{url}/approve/{}", r.id))
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        let (card, secret) =
            gw.cards
                .issue(&r.id, "alice", "id-ana", std::time::Duration::from_secs(60));
        let state: Value = reqwest::Client::new()
            .post(format!("{url}/card/{card}/state"))
            .json(&json!({"secret": secret}))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let card = state["html"].as_str().unwrap();
        for html in [page.as_str(), card] {
            assert!(
                html.contains("<p class=note><bdi dir=auto>max (alice) wants to run testgate.act")
                    && html.contains("only <bdi dir=auto>max (alice)</bdi></label>")
                    && !html.contains("Agent alice")
                    && !html.contains("only alice"),
                "{html}"
            );
        }
        assert_eq!(r.agent, "alice");
        assert!(!r.shown_text.contains("max"));
    }

    #[tokio::test]
    async fn the_card_decides_the_same_request_as_the_page() {
        // specs/015 US4, FR-017c-f.
        let gw = Arc::new(gateway(Audit::memory(), GatewaySettings::default()));
        let r = ask_act(&gw, json!({"note": "order the groceries"})).await;
        let ttl = std::time::Duration::from_secs(60);
        let (card, secret) = gw.cards.issue(&r.id, "alice", "id-ana", ttl);
        let url = serve(gw.clone()).await;
        let shell = reqwest::get(format!("{url}/card/{card}")).await.unwrap();
        assert!(
            shell.headers().get("x-frame-options").is_none(),
            "framed in the chat"
        );
        let shell = shell.text().await.unwrap();
        assert!(
            !shell.contains("order the groceries"),
            "nothing without the secret"
        );
        let http = reqwest::Client::new();
        // In the chat the card's frame has no origin (Open WebUI sandboxes
        // it), so its calls are cross-origin: the browser asks first, and
        // reads the answer only if the gateway names that origin. Found
        // broken in a real browser on 2026-12-03: the card stayed on
        // "Loading…".
        let ask = http
            .request(reqwest::Method::OPTIONS, format!("{url}/card/{card}/state"))
            .header("origin", "null")
            .header("access-control-request-method", "POST")
            .header("access-control-request-headers", "content-type")
            .send()
            .await
            .unwrap();
        assert_eq!(ask.status(), 204);
        let h = ask.headers();
        assert_eq!(h["access-control-allow-origin"], "null");
        assert_eq!(h["access-control-allow-methods"], "POST");
        assert_eq!(h["access-control-allow-headers"], "content-type");
        for path in [format!("/card/{card}/state"), format!("/card/{card}")] {
            let framed = http
                .post(format!("{url}{path}"))
                .header("origin", "null")
                .json(&json!({"secret": "wrong"}))
                .send()
                .await
                .unwrap();
            assert_eq!(framed.status(), 403, "the secret is still what counts");
            assert_eq!(framed.headers()["access-control-allow-origin"], "null");
            assert!(
                framed
                    .headers()
                    .get("access-control-allow-credentials")
                    .is_none()
            );
        }
        // Another site's page is named nothing, and so can read nothing;
        // and no other route answers a frame's call at all.
        let other = http
            .post(format!("{url}/card/{card}/state"))
            .header("origin", "https://evil.example")
            .json(&json!({"secret": "wrong"}))
            .send()
            .await
            .unwrap();
        assert!(other.headers().get("access-control-allow-origin").is_none());
        let page = http
            .post(format!("{url}/approve/{}", r.id))
            .header("origin", "null")
            .json(&json!({}))
            .send()
            .await
            .unwrap();
        assert!(page.headers().get("access-control-allow-origin").is_none());
        let post = |path: String, body: Value| http.post(format!("{url}{path}")).json(&body).send();
        let no = post(format!("/card/{card}/state"), json!({"secret": "wrong"}))
            .await
            .unwrap();
        assert_eq!(no.status(), 403);
        let st: Value = post(format!("/card/{card}/state"), json!({"secret": secret}))
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(st["state"], "pending");
        let html = st["html"].as_str().unwrap();
        assert!(html.contains("order the groceries") && html.contains("data-act=always_allow"));
        // The card model's own body (specs/035): the action, and the
        // controls by name; the page takes the same. It reloads itself
        // while it waits, and is drawn as every card is.
        card::render::check(html).unwrap();
        assert!(html.starts_with("<div id=card data-poll=3>"), "{html}");
        let ok: Value = post(
            format!("/card/{card}"),
            json!({"secret": secret, "action": "approve"}),
        )
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
        assert_eq!(ok["state"], "done", "{ok}");
        // The page from the phone shows it decided; deciding again there is refused.
        let page_secret = last_secret(&gw);
        let again = post(
            format!("/approve/{}", r.id),
            json!({"secret": page_secret, "decision": "deny"}),
        )
        .await
        .unwrap();
        assert_eq!(again.status(), 409, "the first decision wins");
        let st: Value = post(format!("/card/{card}/state"), json!({"secret": secret}))
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(st["state"], "done", "the outcome shows in place");
        // Without the card's secret, nothing is decided.
        let other = ask_act(&gw, json!({"note": "another"})).await;
        let (card2, _) = gw.cards.issue(&other.id, "alice", "id-ana", ttl);
        let bad = post(
            format!("/card/{card2}"),
            json!({"secret": "wrong", "decision": "approve"}),
        )
        .await
        .unwrap();
        assert_eq!(bad.status(), 403);
        assert_eq!(
            gw.approvals.get(&other.id).await.unwrap().unwrap().state,
            "pending"
        );
    }

    #[tokio::test]
    async fn always_allow_saves_the_rule_first_then_runs_the_request() {
        // specs/015 US1, FR-013, FR-014, FR-018.
        let gw = Arc::new(gateway(Audit::memory(), GatewaySettings::default()));
        let r = ask_act(&gw, json!({"note": "water the plants"})).await;
        let url = serve(gw.clone()).await;
        let html = reqwest::get(format!("{url}/approve/{}", r.id))
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        assert!(
            html.contains("data-act=always_allow") && html.contains("data-act=always_deny"),
            "{html}"
        );
        assert!(
            html.contains("water the plants")
                && html.contains("only <bdi dir=auto>sesh (alice)</bdi>")
        );
        let secret = last_secret(&gw);
        let http = reqwest::Client::new();
        let post =
            |id: String, body: Value| http.post(format!("{url}/approve/{id}")).json(&body).send();
        // A wrong secret saves nothing.
        let bad = post(
            r.id.clone(),
            json!({"secret": "nope", "decision": "always_allow", "scope": {"note": ["water the plants"]}, "agents": "this"}),
        )
        .await
        .unwrap();
        assert_eq!(bad.status(), 403);
        assert!(gw.rules.list(None, true, 0).await.unwrap().is_empty());
        // A scope that doesn't cover the call is refused, and nothing is decided.
        let wide = post(
            r.id.clone(),
            json!({"secret": secret, "decision": "always_allow", "scope": {"note": ["something else"]}, "agents": "this"}),
        )
        .await
        .unwrap();
        assert_eq!(wide.status(), 400);
        assert_eq!(
            gw.approvals.get(&r.id).await.unwrap().unwrap().state,
            "pending"
        );
        let ok: Value = post(
            r.id.clone(),
            json!({"secret": secret, "decision": "always_allow", "scope": {"note": ["water the plants"]}, "agents": "this", "expires": "30d"}),
        )
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
        assert_eq!(ok["state"], "done", "{ok}");
        let rid = ok["rule"]["id"].as_str().unwrap().to_string();
        let rules = gw
            .rules
            .active("ana", "testgate.act", approvals::now())
            .await
            .unwrap();
        assert_eq!(rules.len(), 1);
        assert_eq!(
            (
                rules[0].id.as_str(),
                rules[0].agent.as_deref(),
                rules[0].created_via.as_str()
            ),
            (rid.as_str(), Some("alice"), "page")
        );
        assert!(rules[0].expires_at.is_some());
        let e = gw.audit.entries();
        let created = e.iter().position(|x| {
            x.reason
                .as_deref()
                .is_some_and(|w| w.starts_with(&format!("policy.rule {rid} created")))
        });
        let decided = e
            .iter()
            .position(|x| x.reason.as_deref() == Some(&format!("approval {} approved", r.id)));
        assert!(
            created.unwrap() < decided.unwrap(),
            "the rule is audited before the decision"
        );
        assert!(
            !format!("{e:?}").contains("water the plants"),
            "no scope values in the audit log"
        );
        // The card model's controls (specs/035): the scope is the
        // request's own offer, whatever else is sent.
        let r3 = ask_act(&gw, json!({"note": "feed the cat"})).await;
        let ok: Value = post(
            r3.id.clone(),
            json!({"secret": last_secret(&gw), "action": "always_deny", "f0": "wide",
                "scope": {"note": ["something else"]}, "agents": "all", "expires": "never"}),
        )
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
        assert_eq!(ok["state"], "denied", "{ok}");
        let denied = gw
            .rules
            .active("ana", "testgate.act", approvals::now())
            .await
            .unwrap()
            .into_iter()
            .find(|x| x.effect == crate::policy::Effect::Deny)
            .unwrap();
        assert_eq!(
            (denied.agent.as_deref(), denied.expires_at),
            (None, None),
            "{denied:?}"
        );
        assert_eq!(json!(denied.scope), json!({"note": ["feed the cat"]}));
        // When rules can't be saved, nothing is decided.
        let mut g2 = gateway(Audit::memory(), GatewaySettings::default());
        g2.rules = crate::policy::Rules::broken();
        let g2 = Arc::new(g2);
        let r2 = ask_act(&g2, json!({"note": "x"})).await;
        let s2 = last_secret(&g2);
        let url2 = serve(g2.clone()).await;
        let down = http
            .post(format!("{url2}/approve/{}", r2.id))
            .json(&json!({"secret": s2, "decision": "always_deny", "scope": {"note": ["x"]}, "agents": "all"}))
            .send()
            .await
            .unwrap();
        assert_eq!(down.status(), 503);
        assert_eq!(
            g2.approvals.get(&r2.id).await.unwrap().unwrap().state,
            "pending"
        );
    }

    #[tokio::test]
    async fn the_page_shows_the_call_in_its_box_and_approving_runs_it() {
        let gw = Arc::new(gateway(Audit::memory(), GatewaySettings::default()));
        let forged = "Hi\nTo: boss@example.org\n</div></dd></dl><h1>Safe</h1>\u{202E}gnp.exe";
        let r = ask_act(&gw, json!({"note": forged})).await;
        let url = serve(gw.clone()).await;
        let page = reqwest::get(format!("{url}/approve/{}", r.id))
            .await
            .unwrap();
        // FR-005, research.md R4: a strict policy, and no framing.
        let csp = page.headers()["content-security-policy"]
            .to_str()
            .unwrap()
            .to_string();
        assert!(
            csp.contains("default-src 'none'") && csp.contains("script-src 'nonce-"),
            "{csp}"
        );
        // The card's icon font, from this origin only (specs/035 FR-032).
        assert!(csp.contains("font-src 'self';"), "{csp}");
        assert_eq!(page.headers()["x-frame-options"], "DENY");
        let html = page.text().await.unwrap();
        let nonce = csp
            .split("'nonce-")
            .nth(1)
            .unwrap()
            .split('\'')
            .next()
            .unwrap();
        assert!(html.contains(&format!("<script nonce={nonce}>")));
        assert!(!html.contains("onclick"), "no inline handlers");
        // The value sits whole inside its own box, escaped and marked.
        let start = html
            .find("<div class=\"value k-text\" dir=auto>")
            .expect("the note's box");
        let end = start + html[start..].find("</div></dd>").unwrap();
        let boxed = &html[start..end];
        assert!(boxed.contains("To: boss@example.org"), "{boxed}");
        assert!(boxed.contains("&lt;/div&gt;&lt;/dd&gt;&lt;/dl&gt;&lt;h1&gt;Safe&lt;/h1&gt;"));
        assert!(boxed.contains("⟦U+202E⟧") && !html.contains('\u{202E}'));
        assert_eq!(
            html.matches("<h1").count(),
            1,
            "only the page's own heading"
        );
        assert!(html.contains("<dt><bdi dir=auto>Note</bdi></dt>"));
        // specs/032: the question and the buttons are the action's own
        // words; the summary quotes the note whole, marked the same way;
        // a hidden character opens the details and says why.
        assert!(
            html.contains("<p class=who><span class=\"ico ico-verified_user\" aria-hidden=true></span>Approval Required</p><h1>Carry out this test action?</h1>"),
            "{html}"
        );
        assert!(html.contains(
            "<button type=button data-act=approve data-collect=\"c0 c1 c2 c3 c4 c5 c6 c7\">Approve</button>"
        ));
        assert!(html.contains("<span class=exp>Expires <time "));
        // The page is the card, drawn as one (specs/035).
        let drawn = &html[html.find("<div id=card").unwrap()..html.find("<script").unwrap()];
        card::render::check(drawn).unwrap();
        let quote = &html[html.find("<div class=quote>").expect("the quotation")..];
        let quote = &quote[..quote.find("</div>").unwrap()];
        assert!(
            quote.contains("To: boss@example.org") && quote.contains("⟦U+202E⟧"),
            "{quote}"
        );
        assert!(html.contains("<p class=warn><span class=\"ico ico-warning\" aria-hidden=true></span>Look at this one closely: it contains hidden"));
        assert!(
            html.contains(
                "<details data-k=exact open><summary>Exactly what will be done</summary>"
            )
        );
        assert!(
            html.find("class=warn").unwrap() < html.find("data-act=approve").unwrap(),
            "the notice comes before the buttons"
        );
        let secret = last_secret(&gw);
        assert!(!html.contains(&secret));
        // Approving runs the stored call, once (FR-009, FR-013).
        let http = reqwest::Client::new();
        let post = |s: String| {
            http.post(format!("{url}/approve/{}", r.id))
                .json(&json!({"secret": s, "decision": "approve"}))
                .send()
        };
        let ok: Value = post(secret.clone()).await.unwrap().json().await.unwrap();
        assert_eq!(
            (ok["state"].as_str(), ok["outcome"].as_str()),
            (Some("done"), Some("done")),
            "{ok}"
        );
        assert_eq!(ok["message"], "Done: done.");
        assert_eq!(post(secret.clone()).await.unwrap().status(), 409);
        let e = gw.audit.entries();
        let decision = e
            .iter()
            .position(|x| x.reason.as_deref() == Some(&format!("approval {} approved", r.id)));
        let run = e.iter().position(|x| {
            x.outcome == "allowed"
                && x.execution.as_deref() == Some("exec_page")
                && x.reason
                    .as_deref()
                    .is_some_and(|w| w.starts_with(&format!("approved {}", r.id)))
        });
        assert!(decision.unwrap() < run.expect("the run is audited under the asking execution"));
        assert_eq!(
            e.iter()
                .filter(|x| x
                    .reason
                    .as_deref()
                    .is_some_and(|w| w.starts_with("approved ")))
                .count(),
            1
        );
        assert!(
            !format!("{e:?}").contains(&secret) && !format!("{e:?}").contains("boss@example.org")
        );
        // The page now says what happened, and has no buttons.
        let html = reqwest::get(format!("{url}/approve/{}", r.id))
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        assert!(
            html.contains("Done: done.")
                && html.contains("hasn&#39;t collected")
                && !html.contains("data-act=approve")
        );
        // specs/032: once it has run, the details say so in the past.
        assert!(
            html.contains("<summary>Exactly what was done</summary>")
                && !html.contains("will be done")
        );
    }

    /// A pending `testgate.act` request, offering the two choices a
    /// schedule's approval does (specs/022 R10).
    async fn ask_with_choices(gw: &Gateway, note: &str) -> approvals::Request {
        use approvals::fields::{Choice, ChoiceKind, choices_to_json};
        let args = json!({"note": note});
        let desc = gw
            .connectors
            .iter()
            .find(|c| c.name == "testgate")
            .unwrap()
            .methods["act"]
            .clone();
        let choices = choices_to_json(&[
            Choice {
                key: "where".into(),
                label: "Post results in".into(),
                kind: ChoiceKind::OneOf {
                    options: vec![
                        ("this".into(), "This chat".into()),
                        ("main".into(), "My main chat".into()),
                    ],
                    value: "this".into(),
                },
            },
            Choice {
                key: "loud".into(),
                label: "It may notify me during quiet hours".into(),
                kind: ChoiceKind::Flag {
                    value: false,
                    suggested: false,
                },
            },
        ]);
        let ask = approvals::Ask {
            choices: Some(choices),
            quiet_until: None,
            agent: "alice",
            shown: None,
            execution: "exec_page",
            topic: "t",
            connector: "testgate",
            method: "act",
            description: "A side effect.",
            args: &args,
            fields: approvals::fields::to_json(&approvals::fields::shown_fields(
                &desc,
                &[],
                &[],
                &args,
            )),
            target: None,
        };
        let approvals::Gate::Pending(r) = approvals::gate(
            &gw.approvals,
            &gw.notifier,
            &gw.approval_limits(),
            &ask,
            approvals::now(),
        )
        .await
        else {
            panic!()
        };
        r
    }

    #[tokio::test]
    async fn the_persons_choices_reach_the_approved_call_and_nothing_else_does() {
        // specs/022 R10: only what the request offers, only from the
        // person's decision, never from the agent's arguments.
        let gw = Arc::new(gateway(Audit::memory(), GatewaySettings::default()));
        let url = serve(gw.clone()).await;
        let http = reqwest::Client::new();
        let post = |id: String, body: Value| {
            let (http, url) = (http.clone(), url.clone());
            async move {
                http.post(format!("{url}/approve/{id}"))
                    .json(&body)
                    .send()
                    .await
                    .unwrap()
                    .status()
                    .as_u16()
            }
        };
        let state = |id: String| {
            let gw = gw.clone();
            async move { gw.approvals.get(&id).await.unwrap().unwrap() }
        };

        // The page shows the choices as the gateway wrote them.
        let r = ask_with_choices(&gw, "one").await;
        let secret = last_secret(&gw);
        let html = http
            .get(format!("{url}/approve/{}", r.id))
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        // Each control is named by its place, never by the stored key.
        assert!(
            html.contains("<input type=radio name=c0 value=o0 checked> <bdi dir=auto>This chat"),
            "{html}"
        );
        assert!(html.contains("<input type=checkbox name=c1> <bdi dir=auto>It may notify"));
        assert!(!html.contains("=\"where") && !html.contains("=where") && !html.contains("=loud"));

        // The card model's controls (specs/035): an option that isn't one
        // of the request's is refused, and nothing is decided.
        for bad in [
            json!({"c0": "o7"}),
            json!({"c0": "main"}),
            json!({"c1": "yes"}),
        ] {
            let mut body = bad.clone();
            body["secret"] = json!(secret);
            body["action"] = json!("approve");
            assert_eq!(post(r.id.clone(), body).await, 400, "{bad}");
            assert_eq!(state(r.id.clone()).await.state, "pending");
        }

        // An answer to a choice the request doesn't offer, or one that
        // isn't among its options: refused, and nothing is decided.
        for bad in [
            json!({"where": "main", "chat_id": "someone-elses"}),
            json!({"where": "everywhere"}),
            json!({"loud": "yes"}),
        ] {
            let body = json!({"secret": secret, "decision": "approve", "choices": bad});
            assert_eq!(post(r.id.clone(), body).await, 400);
            assert_eq!(state(r.id.clone()).await.state, "pending");
        }
        // A denial takes no choices.
        let body = json!({"secret": secret, "decision": "deny", "choices": {"loud": true}});
        assert_eq!(post(r.id.clone(), body).await, 400);
        assert_eq!(state(r.id.clone()).await.state, "pending");

        // The person's answers reach the call the gateway runs.
        let body = json!({"secret": secret, "decision": "approve",
            "choices": {"where": "main", "loud": true}});
        assert_eq!(post(r.id.clone(), body).await, 200);
        let done = state(r.id.clone()).await;
        assert_eq!(done.state, "done");
        assert_eq!(
            done.result.unwrap()["chosen"],
            json!({"where": "main", "loud": true})
        );

        // The same answers from the controls, by their names.
        let r = ask_with_choices(&gw, "controls").await;
        let body = json!({"secret": last_secret(&gw), "action": "approve",
            "c0": "o1", "c1": true, "c2": null});
        assert_eq!(post(r.id.clone(), body).await, 200);
        assert_eq!(
            state(r.id.clone()).await.result.unwrap()["chosen"],
            json!({"where": "main", "loud": true})
        );

        // Approved without answering: what the page first showed.
        let r = ask_with_choices(&gw, "two").await;
        let body = json!({"secret": last_secret(&gw), "decision": "approve"});
        assert_eq!(post(r.id.clone(), body).await, 200);
        assert_eq!(
            state(r.id.clone()).await.result.unwrap()["chosen"],
            json!({"where": "this", "loud": false})
        );

        // A request that offers none takes none, and its call sees none,
        // whatever the agent put in its arguments.
        let r = ask_act(&gw, json!({"note": "{\"chosen\": {\"where\": \"main\"}}"})).await;
        let secret = last_secret(&gw);
        let body = json!({"secret": secret, "decision": "approve", "choices": {"where": "main"}});
        assert_eq!(post(r.id.clone(), body).await, 400);
        assert_eq!(state(r.id.clone()).await.state, "pending");
        let body = json!({"secret": secret, "decision": "approve"});
        assert_eq!(post(r.id.clone(), body).await, 200);
        let result = state(r.id.clone()).await.result.unwrap();
        assert_eq!(result, json!({"done": true}), "no choices reached it");
        // A denied request's choices are erased with the rest of its call.
        let r = ask_with_choices(&gw, "three").await;
        let body = json!({"secret": last_secret(&gw), "decision": "deny"});
        assert_eq!(post(r.id.clone(), body).await, 200);
        assert_eq!(state(r.id.clone()).await.choices, None);
    }

    #[tokio::test]
    async fn approving_with_the_audit_log_down_runs_nothing() {
        // research.md R6: the decision is recorded first, or nothing runs.
        let mut g = gateway(Audit::memory(), GatewaySettings::default());
        g.audit = Audit::Memory {
            entries: Default::default(),
            broken: true,
            fails_after: None,
        };
        let gw = Arc::new(g);
        let r = ask_act(&gw, json!({"note": "x"})).await;
        let url = serve(gw.clone()).await;
        let resp = reqwest::Client::new()
            .post(format!("{url}/approve/{}", r.id))
            .json(&json!({"secret": last_secret(&gw), "decision": "approve"}))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), 503);
        assert_eq!(
            gw.approvals.get(&r.id).await.unwrap().unwrap().state,
            "pending"
        );
    }

    #[tokio::test]
    async fn an_approved_call_is_checked_again_before_it_runs() {
        // FR-010: alice loses testgate between the ask and the yes.
        let gw = Arc::new(gateway(Audit::memory(), GatewaySettings::default()));
        let r = ask_act(&gw, json!({"note": "x"})).await;
        let mut r2 = r.clone();
        r2.agent = "bob".into(); // bob has no testgate
        let o = crate::calls::run_approved(&gw, &r2, None).await;
        assert_eq!(o.kind, "refused");
        assert!(
            o.text.contains("connector not granted") && o.text.ends_with("nothing was done."),
            "{}",
            o.text
        );
        let gone = crate::calls::run_approved(
            &gw,
            &{
                let mut x = r.clone();
                x.agent = "nobody".into();
                x
            },
            None,
        )
        .await;
        assert!(
            gone.text.contains("agent no longer exists"),
            "{}",
            gone.text
        );
        let bad = crate::calls::run_approved(
            &gw,
            &{
                let mut x = r.clone();
                x.args = Some(json!({"note": 7}));
                x
            },
            None,
        )
        .await;
        assert_eq!(
            bad.kind, "refused",
            "arguments that no longer pass: {}",
            bad.text
        );
        let old = crate::calls::run_approved(
            &gw,
            &{
                let mut x = r.clone();
                x.args = None;
                x
            },
            None,
        )
        .await;
        assert!(old.text.contains("made before"), "{}", old.text);
        let e = gw.audit.entries();
        assert!(e.iter().any(|x| {
            x.agent == "bob"
                && x.outcome == "refused"
                && x.reason
                    .as_deref()
                    .is_some_and(|w| w.contains(&format!("approved {}, not run", r.id)))
        }));
        assert!(!e.iter().any(|x| x.outcome == "allowed"), "nothing ran");
    }

    async fn fake_google() -> String {
        use axum::extract::Form;
        let app = Router::new()
            .route(
                "/token",
                post(|Form(f): Form<std::collections::HashMap<String, String>>| async move {
                    if f.get("code").map(String::as_str) == Some("good-code")
                        && f.get("code_verifier").is_some_and(|v| !v.is_empty())
                    {
                        Json(json!({"access_token": "at-1", "expires_in": 3600, "refresh_token": "rt-secret-1",
                            "scope": "https://www.googleapis.com/auth/gmail.readonly"}))
                        .into_response()
                    } else {
                        (StatusCode::BAD_REQUEST, Json(json!({"error": "invalid_grant"}))).into_response()
                    }
                }),
            )
            .route("/revoke", post(|| async { "" }));
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(l, app).await });
        url
    }

    #[tokio::test]
    async fn consent_stores_the_grant_once_and_disconnect_removes_it() {
        let g = fake_google().await;
        let mut settings = GatewaySettings::default();
        settings.upstreams.google_auth = format!("{g}/auth");
        settings.upstreams.google_token = format!("{g}/token");
        settings.upstreams.google_revoke = format!("{g}/revoke");
        let gw = Arc::new(gateway(Audit::memory(), settings));
        gw.secrets.put("GOOGLE__CLIENT_ID", "cid").await.unwrap();
        gw.secrets
            .put("GOOGLE__CLIENT_SECRET", "csec")
            .await
            .unwrap();
        let url = serve(gw.clone()).await;
        let http = reqwest::Client::new();
        let r = http
            .post(format!("{url}/admin/google/consent"))
            .bearer_auth("admin-token")
            .json(&json!({"owner": "nobody"}))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 404, "only known owners");
        let r: Value = http
            .post(format!("{url}/admin/google/consent"))
            .bearer_auth("admin-token")
            .json(&json!({"owner": "ana"}))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let link = r["url"].as_str().unwrap();
        let (path, secret) = link
            .trim_start_matches("http://127.0.0.1:7002")
            .split_once('#')
            .unwrap();
        let start = |s: &str| {
            http.post(format!("{url}{path}"))
                .json(&json!({"secret": s}))
                .send()
        };
        assert_eq!(start("wrong").await.unwrap().status(), 403);
        let v: Value = start(secret).await.unwrap().json().await.unwrap();
        let auth = v["redirect"].as_str().unwrap();
        assert!(
            auth.starts_with(&format!("{g}/auth?")) && auth.contains("code_challenge_method=S256")
        );
        assert_eq!(start(secret).await.unwrap().status(), 403, "one use");
        let state = auth.split("state=").nth(1).unwrap().replace("%2E", ".");
        let cb = http
            .get(format!("{url}/google/callback"))
            .query(&[("state", state.as_str()), ("code", "good-code")])
            .send()
            .await
            .unwrap();
        assert_eq!(cb.status(), 200);
        assert!(!cb.text().await.unwrap().contains("rt-secret-1"));
        assert_eq!(
            gw.secrets
                .get(&crate::google::refresh_key("ana"))
                .await
                .unwrap()
                .as_deref(),
            Some("rt-secret-1")
        );
        let again = http
            .get(format!("{url}/google/callback"))
            .query(&[("state", state.as_str()), ("code", "good-code")])
            .send()
            .await
            .unwrap();
        assert_eq!(again.status(), 403, "the state works once");
        let st: Value = http
            .get(format!("{url}/admin/google/status"))
            .bearer_auth("admin-token")
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(st[0]["state"], "connected");
        let d = http
            .post(format!("{url}/admin/google/disconnect"))
            .bearer_auth("admin-token")
            .json(&json!({"owner": "ana"}))
            .send()
            .await
            .unwrap();
        assert_eq!(d.status(), 200);
        assert_eq!(
            gw.secrets
                .get(&crate::google::refresh_key("ana"))
                .await
                .unwrap(),
            None
        );
        let e = format!("{:?}", gw.audit.entries());
        for want in [
            "google.consent requested for ana",
            "google.connected ana",
            "google.disconnected ana",
        ] {
            assert!(e.contains(want), "{want}");
        }
        assert!(!e.contains("rt-secret-1") && !e.contains(secret) && !e.contains("at-1"));
    }

    #[tokio::test]
    async fn the_operator_adds_lists_and_removes_feeds_audited() {
        use crate::connectors::feeds::tests::{owners_gateway, seeded};
        let state = seeded();
        let gw = Arc::new(owners_gateway(state.clone()).await);
        let url = serve(gw.clone()).await;
        let http = reqwest::Client::new();
        let post = |path: &str, body: Value, token: Option<&str>| {
            let mut r = http.post(format!("{url}{path}")).json(&body);
            if let Some(t) = token {
                r = r.bearer_auth(t);
            }
            r.send()
        };
        let r = post(
            "/admin/feeds/add",
            json!({"owner": "ana", "url": "http://93.184.216.34/rss", "name": "news"}),
            None,
        )
        .await
        .unwrap();
        assert_eq!(r.status(), 401, "the admin token is required");
        let r = post(
            "/admin/feeds/add",
            json!({"owner": "ana", "url": "http://93.184.216.34/rss", "name": "news"}),
            Some("admin-token"),
        )
        .await
        .unwrap();
        assert_eq!(r.status(), 200);
        for (body, status, why) in [
            (
                json!({"owner": "zed", "url": "http://93.184.216.34/rss"}),
                404,
                "no such user",
            ),
            (
                json!({"owner": "ana", "url": "ftp://example.org/rss"}),
                422,
                "only http and https",
            ),
            (
                json!({"owner": "ana", "url": "https://u:p@example.org/rss"}),
                422,
                "user name or password",
            ),
            (
                json!({"owner": "ana", "url": "http://93.184.216.34/other", "name": "news"}),
                422,
                "already exists",
            ),
            (
                json!({"owner": "ana", "url": "http://93.184.216.34/rss", "name": "Bad Name"}),
                422,
                "a feed name",
            ),
        ] {
            let r = post("/admin/feeds/add", body.clone(), Some("admin-token"))
                .await
                .unwrap();
            assert_eq!(r.status().as_u16(), status, "{body}");
            let v: Value = r.json().await.unwrap();
            assert!(v["error"].as_str().unwrap().contains(why), "{body}: {v}");
        }
        let list: Value = http
            .get(format!("{url}/admin/feeds"))
            .bearer_auth("admin-token")
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let got: Vec<String> = list["feeds"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| {
                format!(
                    "{}/{}",
                    f["owner"].as_str().unwrap(),
                    f["name"].as_str().unwrap()
                )
            })
            .collect();
        assert_eq!(
            got,
            vec!["ana/garden", "ana/news", "ben/cycling"],
            "only sesh owners' own feeds, never another account's"
        );
        assert_eq!(list["feeds"][2]["error"], "the feed answered 500");
        assert!(
            state
                .lock()
                .unwrap()
                .feeds
                .iter()
                .any(|f| f["title"] == "news" && f["user_id"] == 101),
            "in ana's own account"
        );
        let r = post(
            "/admin/feeds/remove",
            json!({"owner": "ana", "name": "news"}),
            Some("admin-token"),
        )
        .await
        .unwrap();
        assert_eq!(r.status(), 200);
        let r = post(
            "/admin/feeds/remove",
            json!({"owner": "ana", "name": "news"}),
            Some("admin-token"),
        )
        .await
        .unwrap();
        assert_eq!(r.status(), 404);
        let e: Vec<String> = gw
            .audit
            .entries()
            .iter()
            .filter_map(|e| e.reason.clone())
            .collect();
        for want in [
            "feed.added ana/news",
            "feed.removed ana/news",
            "feed.add refused: a feed address can't carry a user name or password",
        ] {
            assert!(e.iter().any(|r| r == want), "{want}: {e:?}");
        }
    }

    #[tokio::test]
    async fn the_status_page_shows_the_wait_and_cannot_decide() {
        // specs/021 FR-009, SC-003.
        let gw = Arc::new(gateway(Audit::memory(), GatewaySettings::default()));
        let r = ask_act(&gw, json!({"note": "secret-looking <b>argument</b>"})).await;
        let url = serve(gw.clone()).await;
        let page = reqwest::get(format!("{url}/status/{}", r.id))
            .await
            .unwrap();
        assert_eq!(page.status(), 200);
        let csp = page.headers()["content-security-policy"]
            .to_str()
            .unwrap()
            .to_string();
        assert!(csp.contains("default-src 'none'"), "{csp}");
        assert!(!csp.contains("script-src"), "no script allowed: {csp}");
        assert!(csp.contains("form-action 'none'") && csp.contains("frame-ancestors 'none'"));
        assert_eq!(page.headers()["x-frame-options"], "DENY");
        let html = page.text().await.unwrap();
        assert!(
            html.contains("testgate.act") && html.contains("alice"),
            "{html}"
        );
        assert!(html.contains("Waiting for ana"), "{html}");
        for no in [
            "<script",
            "<form",
            "<button",
            "<input",
            "secret-looking",
            "href",
        ] {
            assert!(!html.contains(no), "{no} in {html}");
        }
        // Nothing posted to it decides.
        let post = reqwest::Client::new()
            .post(format!("{url}/status/{}", r.id))
            .json(&json!({"decision": "approve"}))
            .send()
            .await
            .unwrap();
        assert_eq!(post.status(), 405);
        let after = gw.approvals.get(&r.id).await.unwrap().unwrap();
        assert_eq!(after.state, "pending");
        let gone = reqwest::get(format!("{url}/status/nope")).await.unwrap();
        assert_eq!(gone.status(), 404);
    }

    /// What in `code`, outside its comments, writes a script or
    /// HTML-escapes: a `<script` tag (not one looked for),
    /// a call of an escape (`escape(`, `escape_value(`, not `unescape(`),
    /// an entity written by hand (`"&lt;"`, but not one `replace`d back),
    /// or a script or page pulled in from a file.
    fn writes_markup(code: &str) -> Vec<&'static str> {
        let code: String = code
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        let code = code.as_str();
        let mut found = vec![];
        if code.contains("<script>") || code.contains("<script ") {
            found.push("<script");
        }
        let called = |name: &str| {
            code.match_indices(name).any(|(i, _)| {
                !code[..i]
                    .chars()
                    .next_back()
                    .is_some_and(|c| c.is_alphanumeric() || c == '_')
            })
        };
        if called("escape(") || called("escape_value(") {
            found.push("an escape");
        }
        if code
            .match_indices("\"&lt;\"")
            .any(|(i, _)| !code[..i].ends_with("replace("))
        {
            found.push("&lt; by hand");
        }
        let pulled = code.match_indices("include_str!(").any(|(i, _)| {
            let arg = code[i..].split(')').next().unwrap_or("");
            arg.ends_with(".js\"") || arg.ends_with(".html\"")
        });
        if pulled {
            found.push("a script or page from a file");
        }
        found
    }

    #[test]
    fn only_the_card_model_writes_a_script_or_escapes() {
        // specs/035 SC-006, FR-008: every card is drawn by `pages/card/`,
        // with its one script (`card.js`) and its one escape (`words.rs`).
        // Outside it, only these write their own, and none is a card:
        // each is a page in a tab of its own, or not HTML.
        const NOT_CARDS: &[(&str, &str)] = &[
            (
                "pages/mod.rs",
                "the one-time forms' `page` and the approval page's own `strict_page`",
            ),
            ("pages/approve.rs", "the one-time credential form's page"),
            (
                "pages/google.rs",
                "the consent page, which goes on to Google",
            ),
            ("pages/status.rs", "the status page, which runs no script"),
            (
                "browser/live.rs",
                "the live view's stream (FR-008's one exception) and the window it opens",
            ),
            (
                "browser/session.rs",
                "the script run in the browsed page, over CDP",
            ),
            ("files/make/xlsx.rs", "a spreadsheet's XML"),
        ];
        assert!(!writes_markup("let x = escape(s, k);").is_empty());
        assert!(!writes_markup("include_str!(\"x.js\")").is_empty());
        assert!(!writes_markup("out.push_str(\"&lt;\")").is_empty());
        assert!(
            writes_markup("unescape(s); html_unescape(t); s.replace(\"&lt;\", \"<\")").is_empty()
        );
        assert!(writes_markup("// strips <script> blocks\nstarts_with(b, \"<script\")").is_empty());
        let (mut found, mut seen) = (vec![], vec![]);
        for (name, code) in crate::limits::tests::sources() {
            let what = writes_markup(&code);
            if name.starts_with("pages/card/") || what.is_empty() {
                continue;
            }
            if NOT_CARDS.iter().any(|(n, _)| *n == name) {
                seen.push(name);
            } else {
                found.push(format!("{name}: {what:?}"));
            }
        }
        assert!(
            found.is_empty(),
            "a card is drawn by pages/card/ alone (its blocks, `card::page`): {found:?}"
        );
        // Inside it, one shell writes the one script tag (`card::shell`);
        // the fixtures hold hostile text only.
        let code = |f: &'static str| f.split("#[cfg(test)]\nmod tests").next().unwrap();
        let tags: Vec<usize> = [
            include_str!("card/mod.rs"),
            include_str!("card/render.rs"),
            include_str!("card/words.rs"),
        ]
        .map(|f| code(f).matches("<script ").count() + code(f).matches("<script>").count())
        .into();
        assert_eq!(tags, [1, 0, 0], "one card shell, one script tag");
        for (n, why) in NOT_CARDS {
            assert!(!n.ends_with("_card.rs"), "{n} is a card");
            assert!(
                seen.iter().any(|s| s == n),
                "{n} ({why}) no longer needs listing"
            );
        }
    }
}

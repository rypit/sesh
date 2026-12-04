//! The live view (specs/010 research.md R6, ADR 0014): a small view-only
//! window in the chat message and a larger window to take over, both
//! served on the approvals listener. Frames and input pass through the
//! gateway; a grant is bound to one Open WebUI user and one agent, its
//! secret travels in the URL fragment and is stored hashed.

use crate::Gateway;
use crate::pages::card::words::{Line, Outside, Words};
use crate::pages::card::{Action, Block, Card, CardKind, Style, Target};
use axum::Router;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use serde_json::{Value, json};
use sesh_core::util::Locked;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct Grant {
    pub id: String,
    secret_sha256: String,
    pub agent: String,
    pub webui_user: String,
    last_used: Instant,
}

/// Live-view grants (data-model.md "Live view grant"), in memory: a
/// gateway restart ends every live view, which only means the window says
/// so.
#[derive(Default)]
pub struct Grants {
    map: Mutex<HashMap<String, Grant>>,
}

impl Grants {
    /// A grant for `webui_user` to watch `agent`'s browser; returns
    /// (id, secret). One live grant per (agent, user) is reused.
    pub fn issue(&self, agent: &str, webui_user: &str, ttl: Duration) -> (String, String) {
        let mut m = self.map.locked();
        m.retain(|_, g| g.last_used.elapsed() < ttl);
        let id = crate::approvals::new_id();
        let secret = crate::approvals::new_secret();
        m.insert(
            id.clone(),
            Grant {
                id: id.clone(),
                secret_sha256: crate::approvals::sha256_hex(&secret),
                agent: agent.into(),
                webui_user: webui_user.into(),
                last_used: Instant::now(),
            },
        );
        (id, secret)
    }

    /// The grant, if `secret` matches and it hasn't expired; marks it used.
    pub fn check(&self, id: &str, secret: &str, ttl: Duration) -> Option<Grant> {
        let mut m = self.map.locked();
        let g = m.get_mut(id)?;
        if g.last_used.elapsed() >= ttl {
            m.remove(id);
            return None;
        }
        if !crate::approvals::ct_eq(&crate::approvals::sha256_hex(secret), &g.secret_sha256) {
            return None;
        }
        g.last_used = Instant::now();
        Some(g.clone())
    }
}

pub fn router() -> Router<Arc<Gateway>> {
    Router::new()
        .route("/live/{id}", get(view_page))
        .route("/live/{id}/control", get(control_page))
        .route("/live/{id}/ws", get(ws))
        // The view is a card in a sandboxed frame: its calls back here
        // are cross-origin, as every card's (`pages::framed_calls`).
        .merge(
            Router::new()
                .route("/live/{id}/state", post(view_state))
                .layer(axum::middleware::from_fn(crate::pages::framed_calls)),
        )
}

/// A live page with the cards' policy (specs/035 FR-023): its one
/// script runs by a nonce made for this response, which replaces the
/// page's `{nonce}` marker. Who may frame it is said by
/// `pages::who_may_frame` alone.
fn html(body: String) -> Response {
    let nonce = sesh_core::util::random_hex(16).unwrap_or_default();
    let csp = format!(
        "default-src 'none'; script-src 'nonce-{nonce}'; style-src 'unsafe-inline'; img-src blob:; connect-src 'self' ws: wss:; base-uri 'none'; form-action 'none'"
    );
    (
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8".to_string()),
            (header::CONTENT_SECURITY_POLICY, csp),
            (header::REFERRER_POLICY, "no-referrer".to_string()),
            (header::CACHE_CONTROL, "no-store".to_string()),
        ],
        body.replace("{nonce}", &nonce),
    )
        .into_response()
}

/// The window the view opens: not a card, but with the cards' buttons.
fn control_html() -> String {
    CONTROL_HTML.replace("/*buttons*/", crate::pages::card::BUTTONS)
}

/// `GET /live/{id}`: the view's shell, a card (specs/035 Phase 7) with
/// its stream script.
async fn view_page(Path(_id): Path<String>) -> Response {
    crate::pages::card::live_page(LABEL, STREAM_JS)
}

const LABEL: Words = Words::new("Browser");

/// The view, as a card: whose browser it is, the picture the stream
/// fills, and "Open" for the larger window. `name` is the agent's display
/// name, which the operator set; until it is known, "the agent".
pub(crate) fn view_card(name: Option<&str>) -> Card {
    let head = match name {
        Some(n) => Line::from(Outside::new(n, 64)).then("'s browser"),
        None => Line::from("The agent's browser"),
    };
    Card::new(CardKind::Live, LABEL)
        .with(Block::Heading(head))
        .with(Block::Live)
        .with(Block::Note(Line::from(
            "Open it to watch closely or take over.",
        )))
        .with(Block::Buttons {
            actions: vec![Action {
                verb: "open",
                label: Words::new("Open"),
                style: Style::Main,
                // The stream script opens the window; nothing is posted.
                target: Target::Post {
                    path: "",
                    collect: &[],
                },
            }],
            expires: None,
        })
}

/// `POST /live/{id}/state` with the grant's secret: the view's card. A
/// wrong or expired grant gets the gateway's words and nothing else.
async fn view_state(
    State(gw): State<Arc<Gateway>>,
    Path(id): Path<String>,
    axum::Json(b): axum::Json<Value>,
) -> Response {
    let ttl = Duration::from_secs(gw.settings.browser.live_ttl_secs);
    let secret = b["secret"].as_str().unwrap_or("");
    let Some(grant) = gw.browser.live.check(&id, secret, ttl) else {
        return (
            StatusCode::FORBIDDEN,
            axum::Json(json!({"message": "This live view has expired"})),
        )
            .into_response();
    };
    let name = gw.agents.get(&grant.agent).map(|a| a.shown().to_string());
    let html = crate::pages::card::render::card(&view_card(name.as_deref()));
    axum::Json(json!({"html": html, "message": "Connecting…"})).into_response()
}

async fn control_page(Path(_id): Path<String>) -> Response {
    html(control_html())
}

async fn ws(
    State(gw): State<Arc<Gateway>>,
    Path(id): Path<String>,
    up: WebSocketUpgrade,
) -> Response {
    up.max_message_size(64 * 1024)
        .on_upgrade(move |socket| async move { serve(gw, id, socket).await })
}

async fn send_json(socket: &mut WebSocket, v: Value) -> bool {
    socket
        .send(Message::Text(v.to_string().into()))
        .await
        .is_ok()
}

/// The message that tells a window the agent's display name: one
/// bounded line, which the page writes as text.
fn name_message(shown: &str) -> Value {
    let name: String = shown.chars().filter(|c| !c.is_control()).take(64).collect();
    json!({"type": "name", "name": name})
}

/// Maps a key the person pressed to CDP's key event fields.
fn special_key(key: &str) -> Option<(&'static str, i64, Option<&'static str>)> {
    Some(match key {
        "Enter" => ("Enter", 13, Some("\r")),
        "Backspace" => ("Backspace", 8, None),
        "Tab" => ("Tab", 9, None),
        "Escape" => ("Escape", 27, None),
        "Delete" => ("Delete", 46, None),
        "ArrowLeft" => ("ArrowLeft", 37, None),
        "ArrowUp" => ("ArrowUp", 38, None),
        "ArrowRight" => ("ArrowRight", 39, None),
        "ArrowDown" => ("ArrowDown", 40, None),
        "Home" => ("Home", 36, None),
        "End" => ("End", 35, None),
        "PageUp" => ("PageUp", 33, None),
        "PageDown" => ("PageDown", 34, None),
        _ => return None,
    })
}

async fn serve(gw: Arc<Gateway>, id: String, mut socket: WebSocket) {
    let ttl = Duration::from_secs(gw.settings.browser.live_ttl_secs);
    // The first message carries the secret (from the URL fragment).
    let first = tokio::time::timeout(Duration::from_secs(10), socket.recv()).await;
    let hello: Value = match first {
        Ok(Some(Ok(Message::Text(t)))) => serde_json::from_str(&t).unwrap_or(Value::Null),
        _ => return,
    };
    let secret = hello["secret"].as_str().unwrap_or("");
    let control = hello["control"] == true;
    let Some(grant) = gw.browser.live.check(&id, secret, ttl) else {
        let _ = send_json(
            &mut socket,
            json!({"type": "error", "error": "this live view has expired"}),
        )
        .await;
        audit(&gw, "unknown", "live.refused", "expired or wrong secret").await;
        return;
    };
    // The agent's display name, for the window's words: only after the
    // grant is proved, and only to show.
    if let Some(a) = gw.agents.get(&grant.agent) {
        let _ = send_json(&mut socket, name_message(a.shown())).await;
    }
    let Some(s) = gw.browser.existing(&grant.agent).await else {
        let _ = send_json(&mut socket, json!({"type": "status", "state": "closed"})).await;
        return;
    };
    audit(
        &gw,
        &grant.agent,
        if control { "live.control" } else { "live.view" },
        &format!("Open WebUI user {}", grant.webui_user),
    )
    .await;
    if s.add_viewer().await.is_err() {
        return;
    }
    let mut frames = s.frames.subscribe();
    let first_frame = match s.last_frame() {
        Some(f) => Some(f.as_ref().clone()),
        None => s.screenshot().await.ok(),
    };
    if let Some(f) = first_frame {
        let _ = socket.send(Message::Binary(f.into())).await;
    }
    let status = |s: &super::session::Session| -> Value {
        match s.control() {
            super::session::Control::Agent => json!({"type": "status", "state": "agent"}),
            super::session::Control::Person { grant: g, .. } if g == grant.id => {
                json!({"type": "status", "state": "you"})
            }
            super::session::Control::Person { .. } => json!({"type": "status", "state": "person"}),
        }
    };
    let _ = send_json(&mut socket, status(&s)).await;
    let mut tick = tokio::time::interval(Duration::from_secs(2));
    loop {
        tokio::select! {
            f = frames.recv() => match f {
                Ok(f) => {
                    if socket.send(Message::Binary(f.as_ref().clone().into())).await.is_err() { break; }
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => break,
            },
            _ = tick.tick() => {
                if gw.browser.live.check(&id, secret, ttl).is_none() || s.is_closed() { break; }
                if !send_json(&mut socket, status(&s)).await { break; }
            }
            m = socket.recv() => {
                let Some(Ok(m)) = m else { break };
                let Message::Text(t) = m else { continue };
                if !control { continue; }
                let Ok(v) = serde_json::from_str::<Value>(&t) else { continue };
                handle_input(&gw, &s, &grant, &v).await;
                let _ = send_json(&mut socket, status(&s)).await;
            }
        }
    }
    s.remove_viewer().await;
    if control && s.hand_back(&grant.id) {
        audit(&gw, &grant.agent, "live.hand_back", "the window closed").await;
    }
}

/// Input from the control window, only while this grant is in control
/// (FR-010). Typed text is never logged or shown to the agent (FR-012).
async fn handle_input(gw: &Gateway, s: &super::session::Session, grant: &Grant, v: &Value) {
    let mine =
        matches!(s.control(), super::session::Control::Person { grant: g, .. } if g == grant.id);
    match v["type"].as_str().unwrap_or("") {
        "take" => {
            s.take_over(&grant.id);
            audit(
                gw,
                &grant.agent,
                "live.take_over",
                &format!("Open WebUI user {}", grant.webui_user),
            )
            .await;
        }
        "give" => {
            if s.hand_back(&grant.id) {
                audit(gw, &grant.agent, "live.hand_back", "handed back").await;
            }
        }
        _ if !mine => {}
        "click" | "scroll" => {
            let Ok((w, h)) = s.viewport().await else {
                return;
            };
            let x = v["fx"].as_f64().unwrap_or(0.0).clamp(0.0, 1.0) * w;
            let y = v["fy"].as_f64().unwrap_or(0.0).clamp(0.0, 1.0) * h;
            if v["type"] == "click" {
                let _ = s.click_at(x, y).await;
            } else {
                let _ = s
                    .scroll(x, y, v["dy"].as_f64().unwrap_or(0.0).clamp(-3000.0, 3000.0))
                    .await;
            }
        }
        "text" => {
            let t: String = v["text"]
                .as_str()
                .unwrap_or("")
                .chars()
                .take(1000)
                .collect();
            let _ = s.insert_text(&t).await;
        }
        "key" => {
            if let Some((key, code, text)) = special_key(v["key"].as_str().unwrap_or("")) {
                let _ = s.key_event(key, code, text).await;
            }
        }
        _ => {}
    }
}

async fn audit(gw: &Gateway, agent: &str, what: &str, reason: &str) {
    let _ = gw
        .audit
        .write(&crate::audit::Entry {
            agent: agent.into(),
            execution: None,
            connector: Some("browser".into()),
            method: Some(what.into()),
            args_summary: json!({}),
            outcome: "allowed",
            reason: Some(reason.into()),
            call_id: None,
        })
        .await;
}

/// The address of the live window for a grant (the embed's URL).
pub fn url(gw: &Gateway, id: &str, secret: &str) -> String {
    crate::pages::card::address(
        &gw.settings.approvals_base_url,
        crate::pages::card::CardKind::Live,
        id,
        secret,
    )
}

pub fn not_found() -> Response {
    StatusCode::NOT_FOUND.into_response()
}

/// The view's own script: its stream, and the window it opens.
pub(crate) const STREAM_JS: &str = include_str!("live_view.js");
const CONTROL_HTML: &str = include_str!("live_control.html");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grants_need_the_secret_and_expire() {
        let g = Grants::default();
        let ttl = Duration::from_secs(60);
        let (id, secret) = g.issue("house", "u1", ttl);
        assert_eq!(g.check(&id, &secret, ttl).unwrap().webui_user, "u1");
        assert!(g.check(&id, "wrong", ttl).is_none());
        assert!(g.check("made-up", &secret, ttl).is_none());
        assert!(g.check(&id, &secret, Duration::ZERO).is_none(), "expired");
        assert!(g.check(&id, &secret, ttl).is_none(), "and gone");
        let (id2, _) = g.issue("house", "u1", ttl);
        let m = g.map.lock().unwrap();
        assert!(
            !m[&id2].secret_sha256.is_empty() && m.values().all(|x| x.secret_sha256.len() == 64),
            "only hashes are stored"
        );
    }

    #[test]
    fn only_known_keys_are_sent_as_key_events() {
        assert_eq!(special_key("Enter"), Some(("Enter", 13, Some("\r"))));
        assert_eq!(special_key("a"), None, "printable keys arrive as text");
        assert_eq!(special_key("F12"), None);
    }

    /// specs/031 T015, specs/034 T006, specs/035 T037: the live view is
    /// a card like the others: the card's shell and script, its stream
    /// script before it, and its card drawn from blocks with "Open" the
    /// plain main button. Its window has the cards' buttons.
    #[tokio::test]
    async fn the_view_is_a_card_like_the_others() {
        use crate::pages::card::{CARD_JS, STYLE, render};
        let r = view_page(Path("abc".to_string())).await;
        let body = axum::body::to_bytes(r.into_body(), usize::MAX)
            .await
            .unwrap();
        let page = String::from_utf8(body.to_vec()).unwrap();
        assert!(page.contains(STYLE) && page.contains("<title>Browser</title>"));
        assert_eq!(page.matches("<script").count(), 1);
        assert!(page.contains(&format!("{STREAM_JS}{CARD_JS}</script>")));
        let card = render::card(&view_card(Some("max")));
        assert!(
            card.starts_with("<div id=card><p class=who><span class=\"ico ico-language\" aria-hidden=true></span>Browser</p><h1><bdi dir=auto>max</bdi>&#39;s browser</h1>"),
            "its label above its title, as the other cards: {card}"
        );
        assert!(
            card.contains("<div class=live><img id=live alt=\"\"></div>")
                && card.contains("<button type=button data-act=open>Open</button>"),
            "{card}"
        );
        render::check(&card).unwrap();
        assert!(render::card(&view_card(None)).contains("<h1>The agent&#39;s browser</h1>"));
        // The stream opens the window itself, before the card script can
        // post for "Open", and tells the chat the height as cards do.
        assert!(STREAM_JS.contains("button[data-act=open]") && STREAM_JS.contains(", true)"));
        assert!(STREAM_JS.contains("stopPropagation") && STREAM_JS.contains("tell()"));
        let window = control_html();
        assert!(window.contains(crate::pages::card::BUTTONS) && !window.contains("/*buttons*/"));
        assert!(
            window.contains("<button id=\"take\">")
                && window.contains("<button class=\"alt\" id=\"close\">"),
            "the cards' main and secondary buttons"
        );
        assert!(
            !window.contains("button.go") && !window.contains("class=\"go\""),
            "no button style of its own"
        );
    }

    /// The view's card is the grant's alone: its secret, or nothing.
    #[tokio::test]
    async fn the_views_card_needs_its_grant() {
        let gw = Arc::new(crate::calls::tests::gateway(
            crate::audit::Audit::memory(),
            sesh_core::GatewaySettings::default(),
        ));
        let (id, secret) = gw
            .browser
            .live
            .issue("alice", "u1", Duration::from_secs(60));
        let ask = |id: String, secret: &str| {
            view_state(
                State(gw.clone()),
                Path(id),
                axum::Json(json!({"secret": secret})),
            )
        };
        let got = |r: Response| async move {
            let status = r.status();
            let body = axum::body::to_bytes(r.into_body(), usize::MAX)
                .await
                .unwrap();
            (status, serde_json::from_slice::<Value>(&body).unwrap())
        };
        let (status, v) = got(ask(id.clone(), "wrong").await).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(v, json!({"message": "This live view has expired"}));
        let (status, v) = got(ask(id, &secret).await).await;
        assert_eq!(status, StatusCode::OK, "{v}");
        let html = v["html"].as_str().unwrap();
        assert!(
            html.contains(
                "<p class=who><span class=\"ico ico-language\" aria-hidden=true></span>Browser</p>"
            ) && html.contains("class=live")
        );
        assert_eq!(v["message"], "Connecting…");
    }

    /// specs/031 T017: the windows say the agent's display name, which
    /// the gateway sends once the grant is proved; it is written as
    /// text, and until it arrives the pages say "the agent".
    #[test]
    fn the_windows_name_the_agent_as_text() {
        assert_eq!(name_message("max"), json!({"type": "name", "name": "max"}));
        let long = name_message(&"x".repeat(500));
        assert_eq!(long["name"].as_str().unwrap().len(), 64);
        assert_eq!(name_message("a\u{0}b\nc")["name"], "abc");
        for p in [STREAM_JS, CONTROL_HTML] {
            assert!(p.contains("m.type === 'name'"), "the name is read");
            assert!(!p.contains("innerHTML") && !p.contains("outerHTML"));
            assert!(p.contains("'the agent'"), "the words until it comes");
            assert!(!p.contains("the agent is browsing"), "no fixed name");
        }
        // The view writes through the card script's `say`, as text.
        assert!(STREAM_JS.contains("say(") && !STREAM_JS.contains("textContent"));
        assert!(CONTROL_HTML.contains("textContent"));
    }

    /// specs/035 FR-023: the live view's page (and its window) carry the
    /// cards' policy: its one script runs by a nonce fresh on every
    /// response, nothing inline besides, and no base or form target.
    #[tokio::test]
    async fn the_view_carries_the_cards_policy_with_a_fresh_nonce() {
        async fn got(r: Response) -> (String, String) {
            let csp = r.headers()[header::CONTENT_SECURITY_POLICY]
                .to_str()
                .unwrap()
                .to_string();
            let body = axum::body::to_bytes(r.into_body(), usize::MAX)
                .await
                .unwrap();
            (csp, String::from_utf8(body.to_vec()).unwrap())
        }
        for page in ["view", "control"] {
            let page_of = || async {
                let p = Path("abc".to_string());
                got(if page == "view" {
                    view_page(p).await
                } else {
                    control_page(p).await
                })
                .await
            };
            let (csp, body) = page_of().await;
            // The view is a card (its shell writes the nonce unquoted).
            let quote = if page == "view" { "" } else { "\"" };
            let script = csp
                .split(';')
                .map(str::trim)
                .find(|d| d.starts_with("script-src"))
                .unwrap_or_default();
            let nonce = script
                .strip_prefix("script-src 'nonce-")
                .and_then(|n| n.strip_suffix('\''))
                .unwrap_or_else(|| panic!("{page}: {csp}"));
            assert!(nonce.len() >= 16, "{page}: {csp}");
            assert!(!script.contains("unsafe"), "{csp}");
            for d in [
                "default-src 'none'",
                "base-uri 'none'",
                "form-action 'none'",
            ] {
                assert!(csp.split(';').any(|x| x.trim() == d), "{page}: {d}: {csp}");
            }
            assert_eq!(body.matches("<script").count(), 1, "{page}");
            assert!(
                body.contains(&format!("<script nonce={quote}{nonce}{quote}>")),
                "{page}"
            );
            assert!(!body.contains("{nonce}"), "{page}: the marker is replaced");
            assert!(
                !csp.contains("frame-ancestors"),
                "who may frame is said in one place"
            );
            let (again, _) = page_of().await;
            assert_ne!(again, csp, "{page}: a fresh nonce on every response");
        }
    }

    #[test]
    fn pages_carry_no_secret_and_a_strict_policy() {
        for p in [STREAM_JS, CONTROL_HTML] {
            assert!(
                p.contains("location.hash"),
                "the secret comes from the fragment"
            );
            assert!(
                !p.contains("http://") && !p.contains("https://"),
                "no outside resources"
            );
        }
    }
}

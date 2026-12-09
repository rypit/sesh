//! The core tier for sessions (contract §7; ADR 0043 d12, d13): a test
//! feature that opens one, a screen faked at the seam, the live view's
//! card and socket served on a local port.

use super::*;
use crate::core::cards::routes::{Site, router};
use crate::core::cx::{Outcome, RunId};
use crate::core::declare::{
    Action, Does, Feature, Hooks, Schema, Searches, Surfaces, ToolIn, Words as W,
};
use crate::core::input::NoArgs;
use crate::core::testing::world::{START, World, world};
use futures_util::{SinkExt, StreamExt};
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio_tungstenite::tungstenite::Message as Ws;

/// A screen faked at the seam: one session at any address, its pictures
/// sent by the test, every input kept.
struct FakeScreen {
    pics: broadcast::Sender<Arc<Vec<u8>>>,
    inputs: Mutex<Vec<(String, Input)>>,
    watchers: AtomicUsize,
}

static SCREEN: std::sync::LazyLock<FakeScreen> = std::sync::LazyLock::new(|| FakeScreen {
    pics: broadcast::channel(8).0,
    inputs: Mutex::new(vec![]),
    watchers: AtomicUsize::new(0),
});

impl Screen for FakeScreen {
    fn watch<'a>(&'a self, at: &'a str) -> BoxFuture<'a, Option<Watching>> {
        Box::pin(async move {
            if at.starts_with("closed") {
                return None;
            }
            self.watchers.fetch_add(1, Ordering::SeqCst);
            Some(Watching {
                first: Some(b"first-picture".to_vec()),
                frames: self.pics.subscribe(),
            })
        })
    }

    fn unwatch<'a>(&'a self, _: &'a str) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            self.watchers.fetch_sub(1, Ordering::SeqCst);
        })
    }

    fn input<'a>(&'a self, at: &'a str, input: Input) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            self.inputs.lock().unwrap().push((at.to_string(), input));
        })
    }
}

static SESSION: Session = Session {
    at: "box-{agent}:9000",
    icon: Icon::Language,
    label: W::new("Workbench"),
    noun: W::new("workbench"),
    screen: &SCREEN_REF,
};

/// The screen as the declaration holds it.
struct ScreenRef;
static SCREEN_REF: ScreenRef = ScreenRef;
impl Screen for ScreenRef {
    fn watch<'a>(&'a self, at: &'a str) -> BoxFuture<'a, Option<Watching>> {
        SCREEN.watch(at)
    }
    fn unwatch<'a>(&'a self, at: &'a str) -> BoxFuture<'a, ()> {
        SCREEN.unwatch(at)
    }
    fn input<'a>(&'a self, at: &'a str, input: Input) -> BoxFuture<'a, ()> {
        SCREEN.input(at, input)
    }
}

/// Drives the session: waits for it, then says where it is and opens
/// its live view.
fn drive<'a>(cx: &'a mut Cx<'_>, _: NoArgs) -> BoxFuture<'a, Result<Outcome, Refusal>> {
    Box::pin(async move {
        let s = cx.session();
        s.wait().await?;
        Ok(Outcome::with(
            json!({"at": s.at()?, "egress": s.egress()?, "refused": s.refused()}),
            vec![s.opened()?],
        ))
    })
}

static BENCH: Feature = Feature {
    id: "bench",
    about: W::new("A workbench the agent drives."),
    actions: &[Action {
        id: "drive",
        about: W::new("Drives the workbench."),
        does: Does::Read,
        surfaces: Surfaces {
            tool: Some(ToolIn::AnyRun),
            command: None,
        },
        run: crate::typed!(drive),
    }],
    cards: &[],
    hooks: Hooks::NONE,
    schema: Schema::NONE,
    outside: &[],
    credentials: &[],
    purposes: &[],
    searchable: &[],
    searches: Searches::Own,
    files: None,
    shelf: false,
    deferred: &[],
    runs: None,
    settings: &[],
    session: Some(&SESSION),
    test_only: true,
    seed: None,
};

static REG: &[&Feature] = &[&BENCH];

async fn bench() -> World {
    world(REG, |s| {
        s.egress_at = "http://gw-box-{agent}:7004".into();
        s.session_wait = Duration::from_millis(300);
        s.takeover_max = Duration::from_secs(900);
    })
    .await
}

async fn drive_as(w: &World, agent: &str) -> Result<Outcome, Refused> {
    w.kernel
        .act(&w.agent(agent, 1), "bench", "drive", json!({}))
        .await
}

fn ana() -> Owner {
    Owner("ana".into())
}

#[tokio::test]
async fn a_session_is_the_agents_until_its_owner_takes_over_and_it_is_told_only_that() {
    // L-CRD-046, L-RUN-056 (the agent's calls wait, then fail, while the
    // person is in control), L-CNT-032 (told that they did, never what)
    let w = bench().await;
    let o = drive_as(&w, "a1").await.unwrap();
    assert_eq!(o.result["at"], "box-a1:9000");
    assert_eq!(o.result["egress"], "http://gw-box-a1:7004");
    assert!(
        o.told
            .iter()
            .any(|t| t.text() == effects::words::SESSION.text())
    );
    // Once a run: a second call says nothing more of it.
    let again = drive_as(&w, "a1").await.unwrap();
    assert!(again.told.is_empty(), "{:?}", again.told);
    // The egress port's refusals are the agent's own, handed out once.
    w.kernel.egress.note("a1", "10.0.0.1");
    w.kernel.egress.note("b1", "192.168.1.1");
    let o = drive_as(&w, "a1").await.unwrap();
    assert_eq!(o.result["refused"], json!(["10.0.0.1"]));
    assert_eq!(
        drive_as(&w, "a1").await.unwrap().result["refused"],
        json!([])
    );

    w.kernel.take_over_for_test("bench", "a1", "g1");
    let start = std::time::Instant::now();
    let e = drive_as(&w, "a1").await.unwrap_err();
    assert!(
        start.elapsed() >= Duration::from_millis(250),
        "it waited first"
    );
    assert_eq!(e.status, 409);
    assert!(e.message.contains("in control"), "{}", e.message);
    // Another agent's session is its own.
    drive_as(&w, "b1").await.unwrap();
    // Given back: the next call goes through, and says so once.
    assert!(w.kernel.live.give("bench", "a1", Some("g1")));
    w.kernel.session_given_back(&AgentId("a1".into()), "bench");
    let o = drive_as(&w, "a1").await.unwrap();
    let said: Vec<String> = o.notices.iter().map(|n| n.text()).collect();
    assert_eq!(
        said,
        vec![
            "Your owner took over the bench session and has given it back. Look again before you carry on."
                .to_string()
        ]
    );
    assert!(drive_as(&w, "a1").await.unwrap().notices.is_empty());
    // A takeover past its time is handed back by the next call.
    let w = world(REG, |s| {
        s.takeover_max = Duration::ZERO;
    })
    .await;
    w.kernel.take_over_for_test("bench", "a1", "g2");
    let o = drive_as(&w, "a1").await.unwrap();
    assert_eq!(o.notices.len(), 1, "{:?}", o.notices);
    assert!(drive_as(&w, "a1").await.unwrap().notices.is_empty());
}

#[tokio::test]
async fn a_handler_without_an_agent_or_a_session_has_none() {
    let w = bench().await;
    let o = w
        .kernel
        .act(&w.operator("ana").await, "bench", "drive", json!({}))
        .await;
    // The operator can't reach the tool; a person's card names no session.
    assert!(o.is_err());
}

/// The live view's card routes on a local port.
async fn serve(w: &World) -> String {
    let app = router(Site {
        kernel: w.kernel.clone(),
        origins: vec!["https://chat.example".into()],
        theme: None,
    });
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("127.0.0.1:{}", l.local_addr().unwrap().port());
    tokio::spawn(async move { axum::serve(l, app).await });
    base
}

async fn live_link(w: &World) -> CardLink {
    drive_as(w, "a1").await.unwrap();
    let d = w.kernel.deliveries(&ana(), RunId(1)).await;
    let d = d
        .iter()
        .find(|d| d.kind == effects::DeliveryKind::Session)
        .expect("the session was delivered");
    assert_eq!((d.feature.as_str(), d.key.as_str()), ("bench", "a1"));
    w.kernel
        .card_address(&ana(), Some(&AgentId("a1".into())), d)
        .await
        .expect("the live view")
}

use crate::core::cards::CardLink;
use crate::core::effects;

#[tokio::test]
async fn the_live_view_is_a_card_with_its_stream_opened_by_its_own_grant() {
    // L-CRD-043 (the reply gains the live view's card with its own
    // secret), L-CRD-006, L-CRD-007 (one script, the stream before the
    // card script; the policy), L-ISO-053, L-SEC-048 (its grant, bound to
    // the person, the agent and the session; 30 minutes after last use),
    // L-CRD-005 (its window is never framed)
    let w = bench().await;
    let base = serve(&w).await;
    let link = live_link(&w).await;
    assert!(link.path.starts_with("/c/core/live/"), "{}", link.path);
    let http = reqwest::Client::builder().no_proxy().build().unwrap();
    let shell = http
        .get(format!("http://{base}{}", link.path))
        .send()
        .await
        .unwrap();
    let csp = shell.headers()["content-security-policy"]
        .to_str()
        .unwrap()
        .to_string();
    assert!(
        csp.contains("frame-ancestors https://chat.example"),
        "{csp}"
    );
    assert!(csp.contains("img-src blob:") && csp.contains("default-src 'none'"));
    let page = shell.text().await.unwrap();
    assert_eq!(page.matches("<script").count(), 1);
    assert!(page.contains(&format!(
        "{STREAM_JS}{}</script>",
        crate::core::cards::model::CARD_JS
    )));
    assert!(!page.contains(&link.secret));
    // Its state: the agent's name as outside text, the picture, "Open".
    let state = |secret: &str| {
        http.post(format!("http://{base}{}/state", link.path))
            .json(&json!({"secret": secret}))
            .send()
    };
    let r = state(&link.secret).await.unwrap();
    assert_eq!(r.status(), 200);
    let v: Value = r.json().await.unwrap();
    let html = v["html"].as_str().unwrap();
    crate::core::cards::model::render::check(html).unwrap();
    assert!(
        html.contains("<bdi dir=auto>Robin</bdi>&#39;s workbench")
            && html.contains("<div class=live><img id=live alt=\"\"></div>")
            && html.contains("data-act=open"),
        "{html}"
    );
    assert_eq!(state("wrong").await.unwrap().status(), 403);
    // The window is never framed, and carries the cards' policy.
    let win = http
        .get(format!("http://{base}{}/control", link.path))
        .send()
        .await
        .unwrap();
    let csp = win.headers()["content-security-policy"]
        .to_str()
        .unwrap()
        .to_string();
    assert!(csp.contains("frame-ancestors 'none'"), "{csp}");
    assert_eq!(win.headers()["x-frame-options"], "DENY");
    let nonce = csp
        .split(';')
        .map(str::trim)
        .find_map(|d| d.strip_prefix("script-src 'nonce-"))
        .and_then(|n| n.strip_suffix('\''))
        .unwrap()
        .to_string();
    let body = win.text().await.unwrap();
    assert_eq!(body.matches("<script").count(), 1);
    assert!(body.contains(&format!("<script nonce=\"{nonce}\">")));
    for d in ["base-uri 'none'", "form-action 'none'"] {
        assert!(csp.contains(d), "{csp}");
    }
    assert!(!csp.contains("unsafe-eval") && !csp.contains("script-src 'unsafe"));
    // No other card's address has a window or a socket.
    let r = http
        .get(format!("http://{base}/c/bench/x/abc/control"))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 404);
    // Bound and sliding: each use moves it on; unused, it ends.
    let rows = w
        .db
        .admin_rows("SELECT owner, agent, about, expires_at FROM card_grants WHERE card = 'live'")
        .await;
    assert_eq!(rows[0].get::<_, String>(0), "ana");
    assert_eq!(rows[0].get::<_, String>(1), "a1");
    assert_eq!(rows[0].get::<_, String>(2), "bench");
    assert_eq!(rows[0].get::<_, i64>(3), START + 1800);
    w.clock.set(START + 1700);
    assert_eq!(state(&link.secret).await.unwrap().status(), 200);
    w.clock.set(START + 1700 + 1799);
    assert_eq!(state(&link.secret).await.unwrap().status(), 200);
    w.clock.set(START + 1700 + 1799 + 1801);
    assert_eq!(state(&link.secret).await.unwrap().status(), 403);
}

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn socket(base: &str, link: &CardLink, secret: &str, control: bool) -> Socket {
    let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://{base}{}/ws", link.path))
        .await
        .unwrap();
    ws.send(Ws::Text(
        json!({"secret": secret, "control": control})
            .to_string()
            .into(),
    ))
    .await
    .unwrap();
    ws
}

/// The next text message, as JSON, skipping pictures.
async fn next_text(ws: &mut Socket) -> Value {
    loop {
        let m = tokio::time::timeout(Duration::from_secs(5), ws.next())
            .await
            .expect("a message")
            .expect("open")
            .unwrap();
        if let Ws::Text(t) = m {
            return serde_json::from_str(&t).unwrap();
        }
    }
}

/// Waits until a message with `state` arrives.
async fn state_is(ws: &mut Socket, state: &str) {
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    loop {
        let v = next_text(ws).await;
        assert!(std::time::Instant::now() < deadline, "never {state}: {v}");
        if v["type"] == "status" && v["state"] == state {
            return;
        }
    }
}

#[tokio::test]
async fn only_the_larger_window_takes_over_and_its_input_is_audited_as_counts() {
    // L-CRD-045 (input only from the larger window, only while in
    // control), L-CRD-044 (the gateway's half: pictures reach the window),
    // L-CNT-033 (control returns when the window closes), L-AUD-031
    // (watching, taking over, input and giving back audited, never the
    // typed text), L-UNT-032 (the name as bounded text), L-ISO-053 (a
    // wrong secret gets the fixed answer)
    let w = bench().await;
    let base = serve(&w).await;
    let link = live_link(&w).await;
    let mut bad = socket(&base, &link, "wrong", true).await;
    assert_eq!(
        next_text(&mut bad).await,
        json!({"type": "error", "error": "This live view has expired"})
    );

    let mut view = socket(&base, &link, &link.secret, false).await;
    assert_eq!(
        next_text(&mut view).await,
        json!({"type": "name", "name": "Robin"})
    );
    let first = tokio::time::timeout(Duration::from_secs(5), view.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(first, Ws::Binary(b"first-picture".to_vec().into()));
    state_is(&mut view, "agent").await;
    SCREEN.pics.send(Arc::new(b"pic-2".to_vec())).unwrap();
    loop {
        let m = view.next().await.unwrap().unwrap();
        if m == Ws::Binary(b"pic-2".to_vec().into()) {
            break;
        }
    }
    // The small view can't act: not even take over.
    let typed = "secret typed by the person";
    for m in [
        json!({"type": "take"}),
        json!({"type": "text", "text": typed}),
    ] {
        view.send(Ws::Text(m.to_string().into())).await.unwrap();
    }
    state_is(&mut view, "agent").await;
    let mine = |w: &World| {
        let _ = w;
        SCREEN
            .inputs
            .lock()
            .unwrap()
            .iter()
            .filter(|(at, _)| at == "box-a1:9000")
            .count()
    };
    assert_eq!(mine(&w), 0);

    let mut win = socket(&base, &link, &link.secret, true).await;
    state_is(&mut win, "agent").await;
    // Input before taking over is dropped.
    win.send(Ws::Text(
        json!({"type": "click", "fx": 0.5, "fy": 0.5})
            .to_string()
            .into(),
    ))
    .await
    .unwrap();
    state_is(&mut win, "agent").await;
    assert_eq!(mine(&w), 0);
    win.send(Ws::Text(json!({"type": "take"}).to_string().into()))
        .await
        .unwrap();
    state_is(&mut win, "you").await;
    // The same person's small view says so too.
    state_is(&mut view, "you").await;
    for m in [
        json!({"type": "click", "fx": 2.0, "fy": -1.0}),
        json!({"type": "text", "text": typed}),
        json!({"type": "key", "key": "Enter"}),
        json!({"type": "key", "key": "F12"}),
        json!({"type": "scroll", "fx": 0.5, "fy": 0.5, "dy": 99999.0}),
    ] {
        win.send(Ws::Text(m.to_string().into())).await.unwrap();
        state_is(&mut win, "you").await;
    }
    let inputs = || -> Vec<Input> {
        SCREEN
            .inputs
            .lock()
            .unwrap()
            .iter()
            .filter(|(at, _)| at == "box-a1:9000")
            .map(|(_, i)| i.clone())
            .collect()
    };
    // The window's state message can be one sent before the last input
    // was passed on: wait for the fourth, which is the last that passes.
    for _ in 0..100 {
        if inputs().len() >= 4 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let got = inputs();
    assert_eq!(
        got,
        vec![
            Input::Click { fx: 1.0, fy: 0.0 },
            Input::Text(typed.into()),
            Input::Key(Key::Enter),
            Input::Scroll {
                fx: 0.5,
                fy: 0.5,
                dy: 3000.0
            },
        ]
    );
    // While the person is in control the agent waits, then is refused.
    assert_eq!(drive_as(&w, "a1").await.unwrap_err().status, 409);
    // The window closes: control returns, and the agent is told so.
    win.close(None).await.unwrap();
    drop(win);
    state_is(&mut view, "agent").await;
    let o = drive_as(&w, "a1").await.unwrap();
    assert_eq!(o.notices.len(), 1, "{:?}", o.notices);
    let said = o.notices[0].text();
    assert!(said.contains("took over") && !said.contains(typed));

    let rows = w.db.audit_rows().await;
    let live: Vec<&Value> = rows
        .iter()
        .filter(|r| r["action"].as_str().is_some_and(|a| a.starts_with("live.")))
        .collect();
    let actions: Vec<&str> = live.iter().map(|r| r["action"].as_str().unwrap()).collect();
    for a in [
        "live.view",
        "live.control",
        "live.take_over",
        "live.input",
        "live.hand_back",
    ] {
        assert!(actions.contains(&a), "{a}: {actions:?}");
    }
    let input = live.iter().find(|r| r["action"] == "live.input").unwrap();
    assert_eq!(input["args"]["text"], 1);
    assert_eq!(input["args"]["click"], 1);
    assert!(
        live.iter()
            .all(|r| r["owner"] == "ana" || r["outcome"] == "refused")
    );
    assert!(
        !json!(rows).to_string().contains(typed),
        "never the typed text"
    );
    drop(view);
}

#[test]
fn only_known_keys_pass_and_text_is_bounded_and_plain() {
    // L-OTH-016 (the live view's half): a fixed set of special keys;
    // printable keys arrive as text; anything else is dropped.
    assert_eq!(
        input_of(&json!({"type": "key", "key": "Enter"})),
        Some(Input::Key(Key::Enter))
    );
    for k in ["a", "F12", "Meta", ""] {
        assert_eq!(input_of(&json!({"type": "key", "key": k})), None, "{k}");
    }
    assert_eq!(Key::ALL.len(), 13);
    let long = "x".repeat(TEXT_MAX + 50);
    assert_eq!(
        input_of(&json!({"type": "text", "text": long})),
        Some(Input::Text("x".repeat(TEXT_MAX)))
    );
    assert_eq!(
        input_of(&json!({"type": "text", "text": "a\u{0}b\nc"})),
        Some(Input::Text("abc".into()))
    );
    assert_eq!(input_of(&json!({"type": "eval", "code": "1"})), None);
}

#[test]
fn the_windows_name_the_agent_as_text_and_hold_no_secret() {
    // L-UNT-032, L-SEC-048 (the pages reference no outside resource; the
    // secret comes from the fragment)
    assert_eq!(name_message("max"), json!({"type": "name", "name": "max"}));
    assert_eq!(
        name_message(&"x".repeat(500))["name"]
            .as_str()
            .unwrap()
            .len(),
        64
    );
    assert_eq!(name_message("a\u{0}b\nc")["name"], "abc");
    for p in [STREAM_JS, CONTROL_HTML] {
        assert!(p.contains("m.type === 'name'"), "the name is read");
        assert!(!p.contains("innerHTML") && !p.contains("outerHTML"));
        assert!(p.contains("'the agent'"), "the words until it comes");
        assert!(p.contains("location.hash"), "the secret from the fragment");
        assert!(!p.contains("http://") && !p.contains("https://"));
    }
    assert!(STREAM_JS.contains("say(") && !STREAM_JS.contains("textContent"));
    assert!(STREAM_JS.contains("button[data-act=open]") && STREAM_JS.contains("stopPropagation"));
    let page = CONTROL_HTML.replace("/*style*/", "");
    assert!(page.contains("<button id=\"take\">") && page.contains("id=\"give\""));
}

#[test]
fn the_live_views_card_draws_safely_with_any_name() {
    for h in crate::core::cards::model::hostile_texts() {
        let html = crate::core::cards::model::render::card(&draw(&SESSION, Some(&h)));
        crate::core::cards::model::render::check(&html).unwrap();
    }
    let html = crate::core::cards::model::render::card(&draw(&SESSION, None));
    assert!(html.contains("The agent&#39;s workbench"), "{html}");
}

//! The core tier for sessions (contract §7; ADR 0043 d12, d13): a test
//! feature that opens one, a screen faked at the seam, the live view's
//! card and socket served on a local port.

use super::*;
use crate::cards::routes::{Site, router};
use crate::cx::{Outcome, RunId};
use crate::declare::{Action, Does, Feature, Offers, Reaches, Surfaces, ToolIn, Words as W};
use crate::input::NoArgs;
use crate::testing::world::{A1, B1};
use crate::testing::world::{START, World, world};
use futures_util::{SinkExt, StreamExt};
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio_tungstenite::tungstenite::Message as Ws;

/// A screen faked at the seam: one session at any address, its pictures
/// and marks sent by the test, every input kept. It refuses to go to an
/// address that names the home network, in its own words.
struct FakeScreen {
    pics: broadcast::Sender<Arc<Vec<u8>>>,
    marks: broadcast::Sender<Mark>,
    inputs: Mutex<Vec<(String, Input)>>,
    watchers: AtomicUsize,
    /// The sessions handed back, by address, as the screen was told.
    back: Mutex<Vec<String>>,
    /// What a session says it is at its end, by address, where a test
    /// set it ([`DESK`] and [`JPEG`] otherwise), and each time it was
    /// asked, put away or asked for an address again.
    lasts: Mutex<HashMap<String, Option<Last>>>,
    asked: Mutex<Vec<String>>,
    closed: Mutex<Vec<String>>,
    agains: Mutex<Vec<(String, String)>>,
}

static SCREEN: std::sync::LazyLock<FakeScreen> = std::sync::LazyLock::new(|| FakeScreen {
    pics: broadcast::channel(8).0,
    marks: broadcast::channel(8).0,
    inputs: Mutex::new(vec![]),
    watchers: AtomicUsize::new(0),
    back: Mutex::new(vec![]),
    lasts: Mutex::new(HashMap::new()),
    asked: Mutex::new(vec![]),
    closed: Mutex::new(vec![]),
    agains: Mutex::new(vec![]),
});

/// Where the faked session is at its end, and its last picture: a
/// JPEG's first bytes and no more.
const DESK: &str = "https://bench.example/desk?drawer=2";
const JPEG: &[u8] = b"\xff\xd8\xff\xe0-the-last-picture";

/// Where the faked session says it is: outside text, hostile and long.
const PLACE: &str = "https://bench.example/a\u{0}<b>\n";
const NOT_THERE: W = W::new("The workbench can't go there.");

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
                place: Some(PLACE.into()),
                marks: self.marks.subscribe(),
            })
        })
    }

    fn unwatch<'a>(&'a self, _: &'a str) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            self.watchers.fetch_sub(1, Ordering::SeqCst);
        })
    }

    fn input<'a>(&'a self, at: &'a str, input: Input) -> BoxFuture<'a, Result<(), W>> {
        Box::pin(async move {
            let refused = matches!(&input, Input::Go(a) if a.contains("192.168."));
            self.inputs.lock().unwrap().push((at.to_string(), input));
            if refused { Err(NOT_THERE) } else { Ok(()) }
        })
    }

    fn handed_back<'a>(&'a self, at: &'a str) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            self.back.lock().unwrap().push(at.to_string());
        })
    }

    fn last<'a>(&'a self, at: &'a str) -> BoxFuture<'a, Option<Last>> {
        Box::pin(async move {
            self.asked.lock().unwrap().push(at.to_string());
            if at.starts_with("closed") {
                return None;
            }
            self.lasts
                .lock()
                .unwrap()
                .get(at)
                .cloned()
                .unwrap_or_else(|| {
                    Some(Last {
                        picture: Some(JPEG.to_vec()),
                        place: Some(DESK.into()),
                    })
                })
        })
    }

    fn close<'a>(&'a self, at: &'a str) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            self.closed.lock().unwrap().push(at.to_string());
        })
    }

    fn again<'a>(&'a self, at: &'a str, address: &'a str) -> BoxFuture<'a, Result<(), W>> {
        Box::pin(async move {
            self.agains
                .lock()
                .unwrap()
                .push((at.to_string(), address.to_string()));
            if address.contains("192.168.") {
                Err(NOT_THERE)
            } else {
                Ok(())
            }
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
    fn input<'a>(&'a self, at: &'a str, input: Input) -> BoxFuture<'a, Result<(), W>> {
        SCREEN.input(at, input)
    }
    fn handed_back<'a>(&'a self, at: &'a str) -> BoxFuture<'a, ()> {
        SCREEN.handed_back(at)
    }
    fn last<'a>(&'a self, at: &'a str) -> BoxFuture<'a, Option<Last>> {
        SCREEN.last(at)
    }
    fn close<'a>(&'a self, at: &'a str) -> BoxFuture<'a, ()> {
        SCREEN.close(at)
    }
    fn again<'a>(&'a self, at: &'a str, address: &'a str) -> BoxFuture<'a, Result<(), W>> {
        SCREEN.again(at, address)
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
            s.opened()?.into_iter().collect(),
        ))
    })
}

static BENCH: Feature = Feature {
    id: "bench",
    about: &W::new("A workbench the agent drives."),
    offers: Offers {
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
        ..Offers::NONE
    },
    reaches: Reaches {
        session: Some(&SESSION),
        ..Reaches::NONE
    },
    test_only: true,
    ..Feature::NONE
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

/// How many times the screen was told the session at `at` was handed
/// back.
fn handed_back(at: &str) -> usize {
    SCREEN
        .back
        .lock()
        .unwrap()
        .iter()
        .filter(|a| *a == at)
        .count()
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
    let o = drive_as(&w, A1).await.unwrap();
    assert_eq!(o.result["at"], format!("box-{A1}:9000"));
    assert_eq!(o.result["egress"], format!("http://gw-box-{A1}:7004"));
    assert!(
        o.told
            .iter()
            .any(|t| t.text() == effects::words::SESSION.text())
    );
    // Once a run: a second call says nothing more of it.
    let again = drive_as(&w, A1).await.unwrap();
    assert!(again.told.is_empty(), "{:?}", again.told);
    // The egress port's refusals are the agent's own, handed out once.
    w.kernel.egress.note(A1, "10.0.0.1");
    w.kernel.egress.note(B1, "192.168.1.1");
    let o = drive_as(&w, A1).await.unwrap();
    assert_eq!(o.result["refused"], json!(["10.0.0.1"]));
    assert_eq!(drive_as(&w, A1).await.unwrap().result["refused"], json!([]));

    w.kernel.take_over_for_test("bench", A1, "g1");
    let start = std::time::Instant::now();
    let e = drive_as(&w, A1).await.unwrap_err();
    assert!(
        start.elapsed() >= Duration::from_millis(250),
        "it waited first"
    );
    assert_eq!(e.status, 409);
    assert!(e.message.contains("in control"), "{}", e.message);
    // Another agent's session is its own.
    drive_as(&w, B1).await.unwrap();
    // Given back: the next call goes through, and says so once.
    assert!(w.kernel.live.give("bench", A1, Some("g1")));
    w.kernel.session_given_back(&AgentId(A1.into()), "bench");
    let o = drive_as(&w, A1).await.unwrap();
    let said: Vec<String> = o.notices.iter().map(|n| n.text()).collect();
    assert_eq!(
        said,
        vec![
            "Your owner took over the bench session and has given it back. Look again before you carry on."
                .to_string()
        ]
    );
    assert!(drive_as(&w, A1).await.unwrap().notices.is_empty());
    // A takeover past its time is handed back by the next call.
    let w = world(REG, |s| {
        s.takeover_max = Duration::ZERO;
    })
    .await;
    // The screen is told first, so what the person's input allowed ends
    // before the agent's call goes on (specs/074 FR-006).
    w.kernel.take_over_for_test("bench", B1, "g2");
    let before = handed_back(&format!("box-{B1}:9000"));
    let o = drive_as(&w, B1).await.unwrap();
    assert_eq!(o.notices.len(), 1, "{:?}", o.notices);
    assert_eq!(handed_back(&format!("box-{B1}:9000")), before + 1);
    assert!(drive_as(&w, B1).await.unwrap().notices.is_empty());
}

/// Drives the session as `agent` in its run `run`.
async fn drive_in(w: &World, agent: &str, run: i64) -> Result<Outcome, Refused> {
    w.kernel
        .act(&w.agent(agent, run), "bench", "drive", json!({}))
        .await
}

/// Ends `owner`'s `run` as the gateway does, so whoever waits is woken.
async fn end_run(w: &World, owner: &str, run: i64) {
    let k = w.kernel.clone();
    let moved = w
        .kernel
        .in_tx(&Owner(owner.into()), |rows| {
            Box::pin(async move {
                crate::runs::ending::end(
                    &k.reads,
                    &k.places,
                    &rows,
                    RunId(run),
                    &crate::runs::End::Finished,
                    None,
                    k.now(),
                )
                .await
            })
        })
        .await
        .unwrap();
    assert!(moved);
}

#[tokio::test]
async fn an_agents_session_is_one_runs_at_a_time() {
    // specs/117 FR-015 (ADR 0111 d7): several runs of an agent share its
    // one session, each for as long as it is in progress. (The world
    // keeps nine runs of each agent in progress.)
    let w = world(REG, |s| {
        s.egress_at = "http://gw-box-{agent}:7004".into();
        s.session_wait = Duration::from_millis(300);
        s.look_again = Duration::from_secs(600);
    })
    .await;
    // A run that used it finds it its own.
    drive_in(&w, A1, 1).await.unwrap();
    drive_in(&w, A1, 1).await.unwrap();
    // Another run of the agent, with that one still in progress, waits
    // and is then refused in the core's words; nothing is driven.
    let start = std::time::Instant::now();
    let e = drive_in(&w, A1, 2).await.unwrap_err();
    assert!(start.elapsed() >= Duration::from_millis(250), "it waited");
    assert_eq!(e.status, 409);
    assert_eq!(e.message, IN_USE.text());
    // Another agent's session is its own.
    drive_in(&w, B1, 1).await.unwrap();
    // The first run ends while another waits: that one is woken and
    // goes on, long before it would look again, and has the session.
    let w = world(REG, |s| {
        s.egress_at = "http://gw-box-{agent}:7004".into();
        s.session_wait = Duration::from_secs(30);
        s.look_again = Duration::from_secs(600);
    })
    .await;
    drive_in(&w, A1, 1).await.unwrap();
    let start = std::time::Instant::now();
    let (waited, ()) = tokio::join!(drive_in(&w, A1, 2), async {
        tokio::time::sleep(Duration::from_millis(200)).await;
        end_run(&w, "ana", 1).await;
    });
    waited.unwrap();
    assert!(start.elapsed() < Duration::from_secs(5), "it was not woken");
    drive_in(&w, A1, 2).await.unwrap();
    // A later run finds it free once that one has ended too, with
    // nothing to release it.
    end_run(&w, "ana", 2).await;
    let start = std::time::Instant::now();
    drive_in(&w, A1, 3).await.unwrap();
    assert!(start.elapsed() < Duration::from_secs(2));
    // While the person is in control every run waits on them first.
    w.kernel.take_over_for_test("bench", A1, "g1");
    let w2 = &w;
    let e = tokio::time::timeout(Duration::from_millis(400), drive_in(w2, A1, 3)).await;
    assert!(
        e.is_err(),
        "the holder's own call went on beside the person"
    );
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
    drive_as(w, A1).await.unwrap();
    let d = w.kernel.deliveries(&ana(), RunId(1)).await;
    let d = d
        .iter()
        .find(|d| d.kind == effects::DeliveryKind::Session)
        .expect("the session was delivered");
    // The delivery names the session (specs/126), never the agent.
    assert_eq!(d.feature, "bench");
    assert!(d.key.len() == 32 && d.key != A1, "{}", d.key);
    w.kernel
        .card_address(&ana(), Some(&AgentId(A1.into())), d)
        .await
        .expect("the live view")
}

/// The live view of the session `owner`'s `run` started.
async fn link_of(w: &World, owner: &str, agent: &str, run: i64) -> CardLink {
    let d = w.kernel.deliveries(&Owner(owner.into()), RunId(run)).await;
    let d = d
        .iter()
        .find(|d| d.kind == effects::DeliveryKind::Session)
        .expect("the session was delivered");
    w.kernel
        .card_address(&Owner(owner.into()), Some(&AgentId(agent.into())), d)
        .await
        .expect("the live view")
}

/// A card's state as its page asks for it: the status and the answer.
async fn state_of(base: &str, link: &CardLink) -> (u16, Value) {
    let r = reqwest::Client::builder()
        .no_proxy()
        .build()
        .unwrap()
        .post(format!("http://{base}{}/state", link.path))
        .json(&json!({"secret": link.secret}))
        .send()
        .await
        .unwrap();
    (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
}

/// What a live grant is about, by its id (the last part of its path).
async fn about_of(w: &World, link: &CardLink) -> String {
    let id = link.path.rsplit('/').next().unwrap().to_string();
    w.db.admin_rows(&format!("SELECT about FROM card_grants WHERE id = '{id}'"))
        .await[0]
        .get(0)
}

use crate::cards::CardLink;
use crate::effects;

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
        crate::cards::model::CARD_JS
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
    crate::cards::model::render::check(html).unwrap();
    assert!(
        html.contains("<bdi dir=auto>Robin</bdi>&#39;s workbench")
            && html.contains("<div class=live><img id=live alt=\"\"><span id=pointer class=pointer hidden></span></div>")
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
    let rows =
        w.db.admin_rows(
            "SELECT owner, agent::text, about, expires_at FROM card_grants WHERE card = 'live'",
        )
        .await;
    assert_eq!(rows[0].get::<_, String>(0), "ana");
    assert_eq!(rows[0].get::<_, String>(1), A1);
    let session = kept(&w).await[0].0.clone();
    assert_eq!(rows[0].get::<_, String>(2), format!("bench/{session}"));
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

/// Presses the small view's "Open": the status and what came back.
async fn press_open(base: &str, link: &CardLink) -> (u16, Value) {
    let r = reqwest::Client::builder()
        .no_proxy()
        .build()
        .unwrap()
        .post(format!("http://{base}{}/act", link.path))
        .json(&json!({"secret": link.secret, "action": "open"}))
        .send()
        .await
        .unwrap();
    (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
}

/// The larger window's own grant, as "Open" issues it: its address is
/// the window's, `…/control#<secret>`.
async fn control_link(base: &str, link: &CardLink) -> CardLink {
    let (s, v) = press_open(base, link).await;
    assert_eq!(s, 200, "{v}");
    let address = v["control"]["address"]
        .as_str()
        .expect("a window's address");
    let (path, secret) = address.split_once('#').unwrap();
    let path = path.strip_suffix("/control").expect("the window's page");
    assert!(path.starts_with("/c/core/live/"), "{path}");
    CardLink {
        path: path.into(),
        secret: secret.into(),
    }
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

/// The next message that isn't a status.
async fn next_mark(ws: &mut Socket) -> Value {
    loop {
        let v = next_text(ws).await;
        if v["type"] != "status" {
            return v;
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
async fn a_flood_of_refused_hellos_is_audited_once_a_minute_and_counted() {
    // #256 (CWE-770), L-AUD-032: a hello with a wrong secret, or for no
    // grant at all, needs nothing to send, and each one wrote an audit
    // row. A minute's first is audited on its own and the rest as one
    // count, as the agent port's failed logins are; each is still
    // refused with the fixed answer.
    let w = bench().await;
    let base = serve(&w).await;
    let link = live_link(&w).await;
    let none = CardLink {
        path: format!("{}x", link.path),
        secret: link.secret.clone(),
    };
    for n in 0..40 {
        let l = if n % 2 == 0 { &link } else { &none };
        let mut bad = socket(&base, l, "wrong", false).await;
        assert_eq!(
            next_text(&mut bad).await,
            json!({"type": "error", "error": "This live view has expired"})
        );
    }
    let refused = |rows: &[Value]| -> Vec<Value> {
        rows.iter()
            .filter(|r| r["action"] == "live.view" && r["outcome"] == "refused")
            .cloned()
            .collect()
    };
    let rows = refused(&w.db.audit_rows().await);
    assert_eq!(rows.len(), 1, "{rows:#?}");
    assert_eq!(rows[0]["reason"], HELLO_REFUSED);
    // The minute ends: its others are one row, with their count.
    let later = std::time::Instant::now() + Duration::from_secs(61);
    w.kernel.live_sweep(later).await;
    w.kernel.live_sweep(later).await;
    let rows = refused(&w.db.audit_rows().await);
    assert_eq!(rows.len(), 2, "{rows:#?}");
    assert_eq!(rows[1]["args"]["count"], 39, "{rows:#?}");
    // The right secret still opens it, and is audited as before.
    let mut view = socket(&base, &link, &link.secret, false).await;
    assert_eq!(next_text(&mut view).await["type"], "name");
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

    // The small view's grant is never the larger window's, whatever its
    // window says (specs/080 FR-003).
    let mut view = socket(&base, &link, &link.secret, true).await;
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
            .filter(|(at, _)| *at == format!("box-{A1}:9000"))
            .count()
    };
    assert_eq!(mine(&w), 0);

    // "Open" issues the larger window a grant of its own; a control
    // grant issues none.
    let control = control_link(&base, &link).await;
    assert_ne!(control.path, link.path);
    assert_eq!(press_open(&base, &control).await.0, 400);
    let mut win = socket(&base, &control, &control.secret, false).await;
    // Only the larger window is told where the session is, as bounded,
    // plain text.
    assert_eq!(
        next_text(&mut win).await,
        json!({"type": "name", "name": "Robin"})
    );
    assert_eq!(
        next_text(&mut win).await,
        json!({"type": "place", "place": "https://bench.example/a<b>"})
    );
    state_is(&mut win, "agent").await;
    // Input before taking over is dropped.
    win.send(Ws::Text(
        json!({"type": "down", "fx": 0.5, "fy": 0.5})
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
    let address = "https://shop.example/search?q=what+the+person+looked+for";
    for m in [
        json!({"type": "down", "fx": 2.0, "fy": -1.0, "button": "right", "count": 9, "shift": true}),
        json!({"type": "text", "text": typed}),
        json!({"type": "key", "key": "Enter", "command": true}),
        json!({"type": "key", "key": "F12"}),
        json!({"type": "scroll", "fx": 0.5, "fy": 0.5, "dx": -5.0, "dy": 99999.0}),
        json!({"type": "edit", "edit": "select_all"}),
        json!({"type": "edit", "edit": "close_tab"}),
        json!({"type": "back"}),
        json!({"type": "go", "address": address}),
    ] {
        win.send(Ws::Text(m.to_string().into())).await.unwrap();
        state_is(&mut win, "you").await;
    }
    // A move is passed on with no word back; a refused input is told to
    // the window that sent it, in the feature's words, and to no other.
    for m in [
        json!({"type": "move", "fx": 0.25, "fy": 0.75}),
        json!({"type": "go", "address": "http://192.168.1.1/admin"}),
    ] {
        win.send(Ws::Text(m.to_string().into())).await.unwrap();
    }
    assert_eq!(
        next_mark(&mut win).await,
        json!({"type": "refused", "error": "The workbench can't go there."})
    );
    state_is(&mut win, "you").await;
    let inputs = || -> Vec<Input> {
        SCREEN
            .inputs
            .lock()
            .unwrap()
            .iter()
            .filter(|(at, _)| *at == format!("box-{A1}:9000"))
            .map(|(_, i)| i.clone())
            .collect()
    };
    let got = inputs();
    assert_eq!(
        got,
        vec![
            Input::Down {
                fx: 1.0,
                fy: 0.0,
                button: Button::Right,
                count: 3,
                mods: Mods {
                    shift: true,
                    ..Mods::default()
                },
            },
            Input::Text(typed.into()),
            Input::Key {
                key: Key::Enter,
                mods: Mods {
                    command: true,
                    ..Mods::default()
                },
            },
            Input::Scroll {
                fx: 0.5,
                fy: 0.5,
                dx: -5.0,
                dy: 3000.0
            },
            Input::Edit(Edit::SelectAll),
            Input::Back,
            Input::Go(address.into()),
            Input::Move { fx: 0.25, fy: 0.75 },
            Input::Go("http://192.168.1.1/admin".into()),
        ]
    );
    // A mark reaches every window of the session: the pointer both, the
    // place only the larger one.
    SCREEN
        .marks
        .send(Mark::Pointer {
            fx: 0.4,
            fy: 7.0,
            click: true,
        })
        .unwrap();
    SCREEN
        .marks
        .send(Mark::Place("https://bench.example/next".into()))
        .unwrap();
    let pointer = json!({"type": "pointer", "fx": 0.4, "fy": 1.0, "click": true});
    assert_eq!(next_mark(&mut win).await, pointer);
    assert_eq!(
        next_mark(&mut win).await,
        json!({"type": "place", "place": "https://bench.example/next"})
    );
    assert_eq!(next_mark(&mut view).await, pointer);
    // While the person is in control the agent waits, then is refused.
    assert_eq!(drive_as(&w, A1).await.unwrap_err().status, 409);
    // The window closes: control returns, the screen is told (specs/074
    // FR-006), and the agent is told so.
    let before = handed_back(&format!("box-{A1}:9000"));
    win.close(None).await.unwrap();
    drop(win);
    state_is(&mut view, "agent").await;
    assert_eq!(handed_back(&format!("box-{A1}:9000")), before + 1);
    let o = drive_as(&w, A1).await.unwrap();
    assert_eq!(o.notices.len(), 1, "{:?}", o.notices);
    let said = o.notices[0].text();
    assert!(said.contains("took over") && !said.contains(typed));
    // A control grant is good for one window.
    let mut again = socket(&base, &control, &control.secret, false).await;
    assert_eq!(
        next_text(&mut again).await,
        json!({"type": "error", "error": "This live view has expired"})
    );

    let rows = w.db.audit_rows().await;
    let live: Vec<&Value> = rows
        .iter()
        .filter(|r| r["action"].as_str().is_some_and(|a| a.starts_with("live.")))
        .collect();
    let actions: Vec<&str> = live.iter().map(|r| r["action"].as_str().unwrap()).collect();
    for a in [
        "live.view",
        "live.open",
        "live.control",
        "live.take_over",
        "live.input",
        "live.hand_back",
    ] {
        assert!(actions.contains(&a), "{a}: {actions:?}");
    }
    let input = live.iter().find(|r| r["action"] == "live.input").unwrap();
    assert_eq!(
        input["args"],
        json!({"click": 1, "scroll": 1, "text": 1, "key": 1, "edit": 1, "go": 3, "refused": 1}),
        "counts by kind, and nothing else"
    );
    assert!(
        live.iter()
            .all(|r| r["owner"] == "ana" || r["outcome"] == "refused")
    );
    let logged = json!(rows).to_string();
    assert!(!logged.contains(typed), "never the typed text");
    for kept in ["shop.example", "looked+for", "192.168.1.1", "bench.example"] {
        assert!(!logged.contains(kept), "never where they went: {kept}");
    }
    drop(view);
}

#[tokio::test]
async fn a_takeover_is_not_made_without_its_audit_row_and_a_hand_back_always_is() {
    // specs/112 FR-019 (ADR 0107 d4, d5): taking over changes who drives,
    // so it has its row first; handing back is never refused, and a lost
    // row is counted.
    let w = bench().await;
    let base = serve(&w).await;
    let link = live_link(&w).await;
    let control = control_link(&base, &link).await;
    let mut win = socket(&base, &control, &control.secret, false).await;
    state_is(&mut win, "agent").await;
    let take = || Ws::Text(json!({"type": "take"}).to_string().into());
    let audit = |verb: &'static str| {
        let w = &w;
        async move {
            w.db.admin(&format!(
                "{verb} INSERT ON audit {} {}",
                if verb == "REVOKE" { "FROM" } else { "TO" },
                crate::testing::ROLE
            ))
            .await;
        }
    };
    audit("REVOKE").await;
    win.send(take()).await.unwrap();
    assert_eq!(
        next_mark(&mut win).await,
        json!({"type": "error", "error": "The audit log is unavailable; you have not taken over."})
    );
    state_is(&mut win, "agent").await;
    assert!(w.kernel.live.now("bench", A1).is_none(), "not taken over");
    // With its row, it is.
    audit("GRANT").await;
    win.send(take()).await.unwrap();
    state_is(&mut win, "you").await;
    // Handing back with the log down: handed back, the row counted lost.
    audit("REVOKE").await;
    let lost = w.kernel.audit.lost();
    win.send(Ws::Text(json!({"type": "give"}).to_string().into()))
        .await
        .unwrap();
    state_is(&mut win, "agent").await;
    assert!(w.kernel.live.now("bench", A1).is_none());
    assert!(w.kernel.audit.lost() > lost, "the lost row is counted");
}

#[test]
fn only_known_keys_pass_and_text_is_bounded_and_plain() {
    // L-OTH-016 (the live view's half): a fixed set of special keys;
    // printable keys arrive as text; anything else is dropped.
    assert_eq!(
        input_of(&json!({"type": "key", "key": "Enter"})),
        Some(Input::Key {
            key: Key::Enter,
            mods: Mods::default()
        })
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
fn the_persons_input_is_a_fixed_set() {
    // specs/049 FR-011 (ADR 0050 d4): pointer, wheel, keys with
    // modifiers, editing commands and where to go; anything else is
    // dropped, and every number and text is brought within its bounds.
    let all = Mods {
        shift: true,
        alt: true,
        command: true,
    };
    assert_eq!(
        input_of(&json!({"type": "move", "fx": 0.5, "fy": 1.5})),
        Some(Input::Move { fx: 0.5, fy: 1.0 })
    );
    assert_eq!(
        input_of(
            &json!({"type": "down", "fx": 0.1, "fy": 0.2, "button": "left", "count": 2,
            "shift": true, "alt": true, "command": true})
        ),
        Some(Input::Down {
            fx: 0.1,
            fy: 0.2,
            button: Button::Left,
            count: 2,
            mods: all
        })
    );
    // No button named is the left one; a count is 1 to 3; a modifier is
    // held only when the message says `true`.
    assert_eq!(
        input_of(&json!({"type": "up", "fx": 0.1, "fy": 0.2, "count": 0, "shift": "yes"})),
        Some(Input::Up {
            fx: 0.1,
            fy: 0.2,
            button: Button::Left,
            count: 1,
            mods: Mods::default()
        })
    );
    for b in ["middle", "back", ""] {
        assert_eq!(
            input_of(&json!({"type": "down", "fx": 0.1, "fy": 0.2, "button": b})),
            None,
            "{b}"
        );
    }
    assert_eq!(
        input_of(&json!({"type": "key", "key": "ArrowLeft", "shift": true})),
        Some(Input::Key {
            key: Key::ArrowLeft,
            mods: Mods {
                shift: true,
                ..Mods::default()
            }
        })
    );
    // A printable key is never a key, whatever is held with it: the
    // editing commands are a closed list.
    for k in ["w", "t", "l", "F12", "F5"] {
        assert_eq!(
            input_of(&json!({"type": "key", "key": k, "command": true})),
            None,
            "{k}"
        );
    }
    for e in Edit::ALL {
        assert_eq!(
            input_of(&json!({"type": "edit", "edit": e.name()})),
            Some(Input::Edit(e))
        );
    }
    assert_eq!(Edit::ALL.len(), 5);
    for e in ["paste", "close", "print", "save", "find", ""] {
        assert_eq!(input_of(&json!({"type": "edit", "edit": e})), None, "{e}");
    }
    assert_eq!(
        input_of(&json!({"type": "scroll", "fx": 0.5, "fy": 0.5, "dx": -99999.0})),
        Some(Input::Scroll {
            fx: 0.5,
            fy: 0.5,
            dx: -3000.0,
            dy: 0.0
        })
    );
    assert_eq!(input_of(&json!({"type": "back"})), Some(Input::Back));
    assert_eq!(input_of(&json!({"type": "forward"})), Some(Input::Forward));
    assert_eq!(input_of(&json!({"type": "reload"})), Some(Input::Reload));
    // An address is text until the feature has checked it: trimmed, on
    // one line, cut.
    assert_eq!(
        input_of(&json!({"type": "go", "address": "  example.org/a\u{0}\n "})),
        Some(Input::Go("example.org/a".into()))
    );
    let long = format!("https://example.org/{}", "x".repeat(ADDRESS_MAX));
    let Some(Input::Go(cut)) = input_of(&json!({"type": "go", "address": long})) else {
        panic!("an address");
    };
    assert_eq!(cut.chars().count(), ADDRESS_MAX);
    for empty in [
        json!({"type": "go", "address": "  "}),
        json!({"type": "go"}),
    ] {
        assert_eq!(input_of(&empty), None);
    }
    // The old single click is gone with the rest of what was.
    assert_eq!(
        input_of(&json!({"type": "click", "fx": 0.5, "fy": 0.5})),
        None
    );
}

#[test]
fn a_mark_is_numbers_or_bounded_text() {
    // specs/049 FR-015, FR-008: a point is brought within the picture;
    // an address is one bounded line; only the larger window is told it.
    assert_eq!(
        pointer_message(-1.0, f64::NAN, false),
        json!({"type": "pointer", "fx": 0.0, "fy": 0.0, "click": false})
    );
    assert_eq!(
        place_message("https://a.example/\u{7}x\ny"),
        json!({"type": "place", "place": "https://a.example/xy"})
    );
    assert_eq!(
        place_message(&"x".repeat(ADDRESS_MAX * 2))["place"]
            .as_str()
            .unwrap()
            .len(),
        ADDRESS_MAX
    );
    let place = Mark::Place("https://a.example/".into());
    assert_eq!(
        mark_message(&place, false),
        None,
        "the small view has no bar"
    );
    assert!(mark_message(&place, true).is_some());
    let point = Mark::Pointer {
        fx: 0.5,
        fy: 0.5,
        click: false,
    };
    assert!(mark_message(&point, false).is_some() && mark_message(&point, true).is_some());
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
    for h in crate::cards::model::hostile_texts() {
        let html = crate::cards::model::render::card(&draw(&SESSION, Some(&h)));
        crate::cards::model::render::check(&html).unwrap();
    }
    let html = crate::cards::model::render::card(&draw(&SESSION, None));
    assert!(html.contains("The agent&#39;s workbench"), "{html}");
}

#[test]
fn the_windows_draw_the_pointer_from_numbers_and_show_the_address_as_a_value() {
    // specs/049 FR-008, FR-011, FR-016, FR-020 (ADR 0050 d4, d6, d9): the
    // live view's two scripts, read as text.
    for p in [STREAM_JS, CONTROL_HTML] {
        assert!(p.contains("m.type === 'pointer'"), "the pointer is drawn");
        assert!(p.contains("!== 'number'"), "from numbers alone");
    }
    // The small view has no address bar and sends nothing but its hello.
    assert!(!STREAM_JS.contains("'place'"));
    assert_eq!(STREAM_JS.matches("ws.send(").count(), 1);
    // The address is only ever a field's value.
    assert!(CONTROL_HTML.contains("shown = m.place"));
    assert_eq!(CONTROL_HTML.matches("m.place").count(), 2);
    assert!(CONTROL_HTML.contains("addr.value = shown"));
    // What the window sends is what the core reads: every kind, every
    // special key, every editing command, each way to go.
    for kind in ["move", "down", "up", "scroll", "text", "key", "edit", "go"] {
        assert!(CONTROL_HTML.contains(&format!("type: '{kind}'")), "{kind}");
    }
    for k in Key::ALL {
        assert!(CONTROL_HTML.contains(&format!("'{}'", k.name())), "{k:?}");
    }
    for e in Edit::ALL {
        assert!(CONTROL_HTML.contains(&format!("'{}'", e.name())), "{e:?}");
    }
    for id in ["back", "forward", "reload"] {
        assert!(CONTROL_HTML.contains(&format!("<button class=\"alt\" id=\"{id}\"")));
        assert!(
            input_of(&json!({"type": id})).is_some(),
            "a button's id is its message"
        );
    }
    assert!(CONTROL_HTML.contains("send({ type: b.id })"));
    // A paste is the person's own text; nothing is written to their
    // clipboard.
    assert!(CONTROL_HTML.contains("clipboardData.getData('text')"));
    for out in ["setData", "writeText", "execCommand", "navigator.clipboard"] {
        assert!(!CONTROL_HTML.contains(out), "{out}");
    }
    assert!(CONTROL_HTML.contains("stays signed in"));
    // ...and the agent asks before it uses a site they were on (F10).
    assert!(CONTROL_HTML.contains("asks you before"));
}

#[tokio::test]
async fn a_live_grant_slides_with_use_but_not_past_its_cap() {
    // specs/080 FR-002 (ADR 0077 d2)
    let w = bench().await;
    let base = serve(&w).await;
    let link = live_link(&w).await;
    let http = reqwest::Client::builder().no_proxy().build().unwrap();
    let state = |at: i64| {
        w.clock.set(at);
        http.post(format!("http://{base}{}/state", link.path))
            .json(&json!({"secret": link.secret}))
            .send()
    };
    // Used every 25 minutes, it lives on until the cap, and no longer.
    let cap = START + 12 * 3600;
    let mut at = START;
    while at + 1500 < cap {
        at += 1500;
        assert_eq!(state(at).await.unwrap().status(), 200, "at {}", at - START);
    }
    let until: i64 =
        w.db.admin_rows("SELECT expires_at FROM card_grants WHERE card = 'live'")
            .await[0]
            .get(0);
    assert_eq!(until, cap, "the slide stops at the cap");
    assert_eq!(state(cap).await.unwrap().status(), 403);
    assert_eq!(LIVE_MAX_SECS, 12 * 3600);
}

// ---------------------------------------------------------------------------
// A session is a record with an end (specs/126, ADR 0119)

/// The sessions kept, oldest run first: id, owner, agent, feature, run,
/// chat, state, why.
#[allow(clippy::type_complexity)]
async fn kept(
    w: &World,
) -> Vec<(
    String,
    String,
    String,
    String,
    i64,
    Option<String>,
    String,
    Option<String>,
)> {
    w.db.admin_rows(
        "SELECT id, owner, agent::text, feature, run, chat, state, why FROM sessions \
         ORDER BY run, started_at, id",
    )
    .await
    .iter()
    .map(|r| {
        (
            r.get(0),
            r.get(1),
            r.get(2),
            r.get(3),
            r.get(4),
            r.get(5),
            r.get(6),
            r.get(7),
        )
    })
    .collect()
}

/// The session deliveries of `owner`'s `run`.
async fn session_keys(w: &World, owner: &str, run: i64) -> Vec<String> {
    w.kernel
        .deliveries(&Owner(owner.into()), RunId(run))
        .await
        .into_iter()
        .filter(|d| d.kind == effects::DeliveryKind::Session)
        .map(|d| d.key)
        .collect()
}

#[tokio::test]
async fn a_runs_first_use_starts_one_session_and_its_card_names_it() {
    // specs/126 FR-001, FR-006 (ADR 0119 d1, d2)
    let w = bench().await;
    drive_in(&w, A1, 1).await.unwrap();
    drive_in(&w, A1, 1).await.unwrap();
    let rows = kept(&w).await;
    assert_eq!(rows.len(), 1, "{rows:?}");
    let (id, owner, agent, feature, run, chat, state, why) = rows[0].clone();
    assert_eq!(
        (owner.as_str(), agent.as_str(), feature.as_str(), run),
        ("ana", A1, "bench", 1)
    );
    assert_eq!(chat.as_deref(), Some("chat-a1-1"));
    assert_eq!((state.as_str(), why), ("live", None));
    assert!(id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()));
    // The run's one delivery names the session, never the agent.
    assert_eq!(session_keys(&w, "ana", 1).await, vec![id.clone()]);
    // Another run's first call, the first run over, starts a second.
    end_run(&w, "ana", 1).await;
    drive_in(&w, A1, 2).await.unwrap();
    let rows = kept(&w).await;
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_eq!((rows[1].4, rows[1].6.as_str()), (2, "live"));
    assert_ne!(rows[1].0, id);
    assert_eq!(session_keys(&w, "ana", 2).await, vec![rows[1].0.clone()]);
    assert_eq!(session_keys(&w, "ana", 1).await, vec![id]);
    // Another owner reads none of them.
    let seen = w
        .kernel
        .in_tx(&Owner("ben".into()), |rows| {
            Box::pin(async move {
                rows.query("SELECT id FROM sessions", &[])
                    .await
                    .map(|r| r.len())
            })
        })
        .await
        .unwrap();
    assert_eq!(seen, 0);
}

#[tokio::test]
async fn a_cards_grant_names_its_session_and_opens_no_other() {
    // specs/126 FR-006, FR-011 (ADR 0119 d2): a live view's grant is
    // about one session, read under the grant's owner.
    let w = bench().await;
    let base = serve(&w).await;
    drive_in(&w, A1, 1).await.unwrap();
    let first = link_of(&w, "ana", A1, 1).await;
    end_run(&w, "ana", 1).await;
    drive_in(&w, A1, 2).await.unwrap();
    let second = link_of(&w, "ana", A1, 2).await;
    let rows = kept(&w).await;
    assert_eq!(about_of(&w, &first).await, format!("bench/{}", rows[0].0));
    assert_eq!(about_of(&w, &second).await, format!("bench/{}", rows[1].0));
    assert_eq!(state_of(&base, &first).await.0, 200);
    assert_eq!(state_of(&base, &second).await.0, 200);
    // The larger window's grant is about the same session.
    let window = control_link(&base, &second).await;
    assert_eq!(about_of(&w, &window).await, format!("bench/{}", rows[1].0));
    // A grant that names no session, another owner's session, or an
    // agent that isn't its owner's: ended, for the card and the socket.
    let none = "0".repeat(32);
    let theirs = rows[1].0.clone();
    for (owner, agent, about) in [
        ("ana", A1, format!("bench/{none}")),
        ("ana", A1, "bench".to_string()),
        ("ben", B1, format!("bench/{theirs}")),
        ("ana", B1, format!("bench/{theirs}")),
    ] {
        let bad = w
            .kernel
            .grant_card(
                &Owner(owner.into()),
                CORE,
                LIVE,
                Some(&about),
                Some(&AgentId(agent.into())),
                600,
                false,
            )
            .await
            .unwrap();
        let (status, said) = state_of(&base, &bad).await;
        assert_eq!(status, 404, "{owner} {agent} {about}: {said}");
        assert_eq!(said["message"], "This live view has ended.");
        let mut ws = socket(&base, &bad, &bad.secret, false).await;
        assert_eq!(next_text(&mut ws).await["type"], "error", "{about}");
    }
}

/// A world whose workbench is at an address of its own (`tag`), so what
/// the shared screen is told there is this test's alone.
async fn bench_at(tag: &str) -> World {
    let at = format!("{tag}-{{agent}}:9000");
    world(REG, move |s| {
        s.sessions.insert("bench".into(), at);
        s.egress_at = "http://gw-box-{agent}:7004".into();
        s.session_wait = Duration::from_millis(300);
    })
    .await
}

/// How often `list` holds `at`.
fn times(list: &Mutex<Vec<String>>, at: &str) -> usize {
    list.lock().unwrap().iter().filter(|a| *a == at).count()
}

/// The kept picture of `owner`'s session `id`, if one is on the volume.
async fn picture_of(w: &World, owner: &str, id: &str) -> Option<Vec<u8>> {
    w.kernel
        .seams
        .blobs
        .under(PICTURES)
        .load(owner, id)
        .await
        .unwrap()
}

/// What is kept of the sessions, oldest run first: site, address,
/// picture, ended_at.
async fn left(w: &World) -> Vec<(Option<String>, Option<String>, bool, Option<i64>)> {
    w.db.admin_rows(
        "SELECT site, address, picture, ended_at FROM sessions ORDER BY run, started_at, id",
    )
    .await
    .iter()
    .map(|r| (r.get(0), r.get(1), r.get(2), r.get(3)))
    .collect()
}

/// Ends `owner`'s `run` in the way `end` says.
async fn end_run_as(w: &World, owner: &str, run: i64, end: crate::runs::End) {
    let k = w.kernel.clone();
    w.kernel
        .in_tx(&Owner(owner.into()), |rows| {
            Box::pin(async move {
                crate::runs::ending::end(
                    &k.reads,
                    &k.places,
                    &rows,
                    RunId(run),
                    &end,
                    None,
                    k.now(),
                )
                .await
            })
        })
        .await
        .unwrap();
}

#[tokio::test]
async fn a_session_ends_with_its_run_and_keeps_where_it_was() {
    // specs/126 FR-002 to FR-004, SC-002 (ADR 0119 d3, d4): however its
    // run ended, the tender's next look ends the session and keeps the
    // screen's last picture, the site and the address.
    assert!(TEND <= Duration::from_secs(2), "SC-002's three seconds");
    let w = bench_at("ends").await;
    let at = format!("ends-{A1}:9000");
    for (run, end) in [
        (1, crate::runs::End::Finished),
        (2, crate::runs::End::Failed),
        (3, crate::runs::End::Cancelled),
    ] {
        drive_in(&w, A1, run).await.unwrap();
        w.kernel.sessions_tend().await;
        assert_eq!(kept(&w).await.last().unwrap().6, "live", "its run goes on");
        w.clock.set(START + 60 * run);
        end_run_as(&w, "ana", run, end).await;
        w.kernel.sessions_tend().await;
        let rows = kept(&w).await;
        let (id, state, why) = (
            rows[run as usize - 1].0.clone(),
            rows[run as usize - 1].6.clone(),
            rows[run as usize - 1].7.clone(),
        );
        assert_eq!(
            (state.as_str(), why.as_deref()),
            ("ended", Some("finished"))
        );
        let l = left(&w).await[run as usize - 1].clone();
        assert_eq!(
            l,
            (
                Some("bench.example".into()),
                Some(DESK.into()),
                true,
                Some(START + 60 * run)
            )
        );
        assert_eq!(picture_of(&w, "ana", &id).await.as_deref(), Some(JPEG));
        assert_eq!(times(&SCREEN.asked, &at), run as usize, "asked once an end");
        // Another look, later, changes nothing.
        w.clock.set(START + 60 * run + 30);
        w.kernel.sessions_tend().await;
        assert_eq!(left(&w).await[run as usize - 1].3, Some(START + 60 * run));
        assert_eq!(times(&SCREEN.asked, &at), run as usize);
    }
    // Each end is noted as the core's, with no site and no address.
    let rows = w.db.audit_rows().await;
    let ends: Vec<&Value> = rows.iter().filter(|r| r["action"] == "live.end").collect();
    assert_eq!(ends.len(), 3, "{rows:?}");
    assert!(
        ends.iter()
            .all(|r| r["owner"] == "ana" && r["feature"] == "bench" && r["reason"] == "finished")
    );
    let all = json!(rows).to_string();
    assert!(
        !all.contains("bench.example") && !all.contains("drawer"),
        "{all}"
    );
    // Nothing the agent is given afterwards holds what was kept.
    let o = drive_in(&w, A1, 4).await.unwrap();
    let given = format!("{} {:?} {:?}", o.result, o.told, o.notices);
    assert!(
        !given.contains("bench.example") && !given.contains("picture"),
        "{given}"
    );
    assert!(o.notices.is_empty());
}

#[tokio::test]
async fn only_a_bounded_picture_and_a_web_address_are_kept() {
    // specs/126 FR-004 (ADR 0119 d4): the screen's last is outside
    // content; what doesn't fit is not kept at all.
    /// What the screen said, and what is kept of it: the site, the
    /// address and whether a picture.
    type Case = (
        Option<Last>,
        Option<&'static str>,
        Option<&'static str>,
        bool,
    );
    let cases: Vec<Case> = vec![
        (None, None, None, false),
        (
            Some(Last {
                picture: Some(vec![0xff; PICTURE_MAX + 1]),
                place: Some("javascript:alert(1)".into()),
            }),
            None,
            None,
            false,
        ),
        (
            Some(Last {
                picture: Some(b"<svg onload=alert(1)>".to_vec()),
                place: Some(PLACE.into()),
            }),
            None,
            None,
            false,
        ),
        (
            Some(Last {
                picture: None,
                place: Some(format!("https://long.example/{}", "a".repeat(ADDRESS_MAX))),
            }),
            None,
            None,
            false,
        ),
        (
            Some(Last {
                picture: Some(JPEG.to_vec()),
                place: Some("http://127.0.0.1:8080/x".into()),
            }),
            Some("127.0.0.1"),
            Some("http://127.0.0.1:8080/x"),
            true,
        ),
        (
            Some(Last {
                picture: Some(JPEG.to_vec()),
                place: Some("about:blank".into()),
            }),
            None,
            None,
            true,
        ),
    ];
    for (n, (last, site, address, picture)) in cases.into_iter().enumerate() {
        let tag = format!("bounds{n}");
        let w = bench_at(&tag).await;
        SCREEN
            .lasts
            .lock()
            .unwrap()
            .insert(format!("{tag}-{A1}:9000"), last);
        drive_in(&w, A1, 1).await.unwrap();
        end_run(&w, "ana", 1).await;
        w.kernel.sessions_tend().await;
        let l = left(&w).await[0].clone();
        assert_eq!(
            (l.0.as_deref(), l.1.as_deref(), l.2),
            (site, address, picture),
            "case {n}"
        );
        let id = kept(&w).await[0].0.clone();
        assert_eq!(
            picture_of(&w, "ana", &id).await.is_some(),
            picture,
            "case {n}"
        );
    }
}

#[tokio::test]
async fn a_session_ends_once_and_before_other_work_takes_it() {
    // specs/126 FR-002 (ADR 0119 d3): the next run's first call ends
    // the earlier session before it goes on; two endings make one; the
    // gateway's start ends what was live; a run that is over gets none.
    let w = bench_at("once").await;
    let at = format!("once-{A1}:9000");
    drive_in(&w, A1, 1).await.unwrap();
    end_run(&w, "ana", 1).await;
    // No look in between: the second run's call ends the first's.
    drive_in(&w, A1, 2).await.unwrap();
    let rows = kept(&w).await;
    assert_eq!(
        (rows[0].6.as_str(), rows[0].7.as_deref(), rows[1].6.as_str()),
        ("ended", Some("finished"), "live")
    );
    assert!(left(&w).await[0].2, "its picture was taken first");
    assert_eq!(times(&SCREEN.asked, &at), 1);
    // Two endings of the live one at once: one wins, one picture.
    let id = rows[1].0.clone();
    let (a, b) = tokio::join!(
        w.kernel.session_end("bench", A1, &id, Why::Finished),
        w.kernel.session_end("bench", A1, &id, Why::Lost)
    );
    assert!(a ^ b, "{a} {b}");
    assert_eq!(times(&SCREEN.asked, &at), 2);
    assert!(!w.kernel.session_end("bench", A1, &id, Why::Finished).await);
    // A run in progress while the person is in control: its end hands
    // back first.
    drive_in(&w, A1, 3).await.unwrap();
    w.kernel.take_over_for_test("bench", A1, "g1");
    let before = handed_back(&at);
    end_run(&w, "ana", 3).await;
    w.kernel.sessions_tend().await;
    assert_eq!(handed_back(&at), before + 1);
    assert!(w.kernel.live.now("bench", A1).is_none());
    assert_eq!(kept(&w).await[2].6, "ended");
    // A call of a run that is over (an ask's stored call) drives the
    // session with no record of its own.
    let agent = AgentId(A1.into());
    let k = w.kernel.clone();
    w.kernel
        .in_tx(&ana(), |rows| {
            Box::pin(async move {
                Ok(k.session_wait("bench", &agent, Some(RunId(3)), &rows)
                    .await
                    .is_ok())
            })
        })
        .await
        .map(|went_on| assert!(went_on))
        .unwrap();
    assert_eq!(kept(&w).await.len(), 3);
    assert!(w.kernel.live.current("bench", A1).is_none());
    // The gateway starts again: what was live is ended, nothing kept.
    drive_in(&w, A1, 4).await.unwrap();
    w.kernel.recover().await.unwrap();
    let rows = kept(&w).await;
    assert_eq!(
        (rows[3].6.as_str(), rows[3].7.as_deref()),
        ("ended", Some("restarted"))
    );
    assert_eq!(left(&w).await[3].0, None);
    assert!(!left(&w).await[3].2);
}

/// Reads `ws` until it says its session ended: the last picture sent
/// before that, if any. The socket closes after it.
async fn until_ended(ws: &mut Socket) -> Option<Vec<u8>> {
    let mut picture = None;
    loop {
        let m = tokio::time::timeout(Duration::from_secs(5), ws.next())
            .await
            .expect("a message")
            .expect("open")
            .unwrap();
        match m {
            Ws::Binary(b) => picture = Some(b.to_vec()),
            Ws::Text(t) => {
                let v: Value = serde_json::from_str(&t).unwrap();
                assert_ne!(v["type"], "error", "{v}");
                if v["type"] == "ended" {
                    break;
                }
            }
            _ => {}
        }
    }
    let rest = tokio::time::timeout(Duration::from_secs(5), ws.next())
        .await
        .expect("the socket closes");
    assert!(
        matches!(rest, None | Some(Ok(Ws::Close(_))) | Some(Err(_))),
        "{rest:?}"
    );
    picture
}

/// The HTML of the card behind `link`.
async fn html_of(base: &str, link: &CardLink) -> String {
    let (status, v) = state_of(base, link).await;
    assert_eq!(status, 200, "{v}");
    let html = v["html"].as_str().unwrap().to_string();
    crate::cards::model::render::check(&html).unwrap();
    html
}

const FRAME: &str =
    "<div class=live><img id=live alt=\"\"><span id=pointer class=pointer hidden></span></div>";

#[tokio::test]
async fn an_ended_sessions_card_shows_where_it_ended() {
    // specs/126 FR-006 to FR-009, User Story 1 (ADR 0119 d5,
    // contracts/session-card.md): the card is drawn from the record; the
    // kept picture comes over the card's own socket.
    let w = bench_at("card").await;
    let base = serve(&w).await;
    drive_in(&w, A1, 1).await.unwrap();
    let link = link_of(&w, "ana", A1, 1).await;
    let live = html_of(&base, &link).await;
    assert!(
        live.contains("data-act=open") && live.contains(FRAME),
        "{live}"
    );
    // A window open while the session ends is told by itself: the kept
    // picture, then that it ended.
    let mut open = socket(&base, &link, &link.secret, false).await;
    state_is(&mut open, "agent").await;
    w.clock.set(START + 90);
    end_run(&w, "ana", 1).await;
    w.kernel.sessions_tend().await;
    assert_eq!(until_ended(&mut open).await.as_deref(), Some(JPEG));
    // The card now: the heading, the picture's frame, one line of the
    // gateway's words with the time and the site; nothing to open or
    // stop, and no address anywhere.
    let html = html_of(&base, &link).await;
    assert!(
        html.contains("<bdi dir=auto>Robin</bdi>&#39;s workbench") && html.contains(FRAME),
        "{html}"
    );
    assert!(
        html.contains("<p class=state>")
            && html.contains("Ended <time")
            && html.contains(" on bench.example</span></p>"),
        "{html}"
    );
    for gone in [
        "data-act=open",
        "data-act=stop",
        "desk",
        "drawer",
        "Open it to watch",
    ] {
        assert!(!html.contains(gone), "{gone}: {html}");
    }
    // Another opening of the chat (another device, another day) draws
    // the same card and gets the same picture.
    w.clock.set(START + 86_400);
    let later = link_of(&w, "ana", A1, 1).await;
    assert_ne!(later.path, link.path);
    // (The time's own words follow the day; the moment is the same.)
    let same = |h: &str| {
        h.contains("data-at=2027-01-15T08:01:30Z")
            && h.contains(" on bench.example</span></p>")
            && h.contains(FRAME)
            && h.matches("<button").count() == 1
            && h.contains(">Start again</button>")
    };
    assert!(same(&html), "{html}");
    let drawn = html_of(&base, &later).await;
    assert!(same(&drawn), "{drawn}");
    let mut ws = socket(&base, &later, &later.secret, false).await;
    assert_eq!(next_text(&mut ws).await["type"], "name");
    assert_eq!(until_ended(&mut ws).await.as_deref(), Some(JPEG));
    // Its larger window can't be opened.
    let (status, said) = press_open(&base, &later).await;
    assert_eq!((status, said["message"].as_str()), (404, Some(OVER)));
    // With its picture gone from the volume, the card still draws and
    // the socket sends none.
    let id = kept(&w).await[0].0.clone();
    w.kernel
        .seams
        .blobs
        .under(PICTURES)
        .drop_one("ana", &id)
        .await
        .unwrap();
    let mut ws = socket(&base, &later, &later.secret, false).await;
    assert_eq!(until_ended(&mut ws).await, None);
    assert!(same(&html_of(&base, &later).await));
}

#[tokio::test]
async fn each_card_shows_its_own_session_and_no_other() {
    // specs/126 SC-001, SC-003 (User Story 1, scenarios 1, 3 and 4):
    // three runs on three places; each card's site and picture are its
    // own after each end and when drawn again later.
    let w = bench_at("three").await;
    let base = serve(&w).await;
    let at = format!("three-{A1}:9000");
    let pic = |n: i64| [JPEG, format!("-{n}").as_bytes()].concat();
    let mut links = vec![];
    for run in 1..=3 {
        SCREEN.lasts.lock().unwrap().insert(
            at.clone(),
            Some(Last {
                picture: Some(pic(run)),
                place: Some(format!("https://site{run}.example/page")),
            }),
        );
        drive_in(&w, A1, run).await.unwrap();
        links.push(link_of(&w, "ana", A1, run).await);
        end_run(&w, "ana", run).await;
        w.kernel.sessions_tend().await;
        for (n, link) in links.iter().enumerate() {
            let n = n as i64 + 1;
            let html = html_of(&base, link).await;
            assert!(
                html.contains(&format!(" on site{n}.example</span></p>")),
                "{run}/{n}: {html}"
            );
            let mut ws = socket(&base, link, &link.secret, false).await;
            assert_eq!(until_ended(&mut ws).await, Some(pic(n)), "{run}/{n}");
        }
    }
    // Another chat's run of the same agent uses the session: no earlier
    // card changes while it is live there.
    drive_in(&w, A1, 4).await.unwrap();
    for (n, _) in links.iter().enumerate() {
        let n = n as i64 + 1;
        let again = link_of(&w, "ana", A1, n).await;
        assert!(
            html_of(&base, &again)
                .await
                .contains(&format!(" on site{n}.example</span></p>"))
        );
    }
    let live = link_of(&w, "ana", A1, 4).await;
    assert!(html_of(&base, &live).await.contains("data-act=open"));
}

#[tokio::test]
async fn an_ended_card_says_why_in_the_gateways_words() {
    // contracts/session-card.md: the ended card's line, by why; a
    // session whose screen has nothing open is ended as lost.
    let name = Some("Robin");
    let base = Kept {
        id: "0".repeat(32),
        owner: ana(),
        agent: AgentId(A1.into()),
        feature: "bench".into(),
        run: RunId(1),
        chat: None,
        live: false,
        why: Some(Why::Finished),
        persons: false,
        started_at: START,
        ended_at: Some(START + 60),
        site: None,
        address: None,
        picture: false,
    };
    let html = |k: &Kept| crate::cards::model::render::card(&draw_over(&SESSION, name, k));
    let bare = html(&base);
    assert!(
        bare.contains("Ended <time") && !bare.contains(" on "),
        "{bare}"
    );
    assert!(!bare.contains("<button"), "{bare}");
    let restarted = html(&Kept {
        why: Some(Why::Restarted),
        ..base.clone()
    });
    assert!(
        restarted.contains("Ended when sesh restarted</span></p>"),
        "{restarted}"
    );
    let lost = html(&Kept {
        why: Some(Why::Lost),
        ..base.clone()
    });
    assert!(
        lost.contains("Ended: the browser stopped</span></p>"),
        "{lost}"
    );
    // A site that is no host name is not shown at all.
    let hostile = html(&Kept {
        site: Some("<script>alert(1)</script>".into()),
        ..base.clone()
    });
    crate::cards::model::render::check(&hostile).unwrap();
    assert!(
        !hostile.contains("alert") && !hostile.contains(" on "),
        "{hostile}"
    );
    // Lost: the screen has nothing open when a window comes.
    let w = world(REG, |s| {
        s.sessions.insert("bench".into(), "closed-{agent}:1".into());
    })
    .await;
    let base = serve(&w).await;
    drive_in(&w, A1, 1).await.unwrap();
    let link = link_of(&w, "ana", A1, 1).await;
    let mut ws = socket(&base, &link, &link.secret, false).await;
    assert_eq!(until_ended(&mut ws).await, None);
    let rows = kept(&w).await;
    assert_eq!(
        (rows[0].6.as_str(), rows[0].7.as_deref()),
        ("ended", Some("lost"))
    );
    assert!(
        html_of(&base, &link)
            .await
            .contains("Ended: the browser stopped</span></p>")
    );
}

#[tokio::test]
async fn a_sessions_record_and_picture_go_with_its_chat_and_its_run() {
    // specs/126 FR-005 (ADR 0119 d8)
    let w = bench_at("goes").await;
    for run in 1..=3 {
        drive_in(&w, A1, run).await.unwrap();
        end_run(&w, "ana", run).await;
        w.kernel.sessions_tend().await;
    }
    let ids: Vec<String> = kept(&w).await.into_iter().map(|r| r.0).collect();
    for id in &ids {
        assert!(picture_of(&w, "ana", id).await.is_some());
    }
    // Its chat is deleted: that chat's alone.
    w.kernel.sessions_of_chat_gone(&ana(), "chat-a1-2").await;
    let left: Vec<String> = kept(&w).await.into_iter().map(|r| r.0).collect();
    assert_eq!(left, vec![ids[0].clone(), ids[2].clone()]);
    assert!(picture_of(&w, "ana", &ids[1]).await.is_none());
    assert!(picture_of(&w, "ana", &ids[0]).await.is_some());
    // Another owner can't remove one by naming its chat.
    w.kernel
        .sessions_of_chat_gone(&Owner("ben".into()), "chat-a1-1")
        .await;
    assert_eq!(kept(&w).await.len(), 2);
    // A chat deleted while its session is still live: the session's end
    // finds no record, and keeps no picture of it.
    drive_in(&w, A1, 4).await.unwrap();
    let live = kept(&w).await.into_iter().find(|r| r.4 == 4).unwrap().0;
    w.kernel.sessions_of_chat_gone(&ana(), "chat-a1-4").await;
    assert_eq!(kept(&w).await.len(), 2);
    end_run(&w, "ana", 4).await;
    w.kernel.sessions_tend().await;
    assert_eq!(kept(&w).await.len(), 2);
    assert!(picture_of(&w, "ana", &live).await.is_none(), "no orphan");
    // Its run is pruned (thirty days on): it goes with it.
    w.clock.set(START + 31 * 86_400);
    w.kernel.prune_runs().await.unwrap();
    assert!(kept(&w).await.is_empty(), "{:?}", kept(&w).await);
    assert!(picture_of(&w, "ana", &ids[0]).await.is_none());
    assert!(picture_of(&w, "ana", &ids[2]).await.is_none());
}

#[tokio::test]
async fn a_persons_oldest_pictures_go_past_the_limit() {
    // specs/126 FR-005: at most PICTURES_MAX pictures a person.
    let w = bench_at("limit").await;
    let old = "0".repeat(32);
    w.db.admin(&format!(
        "INSERT INTO sessions (id, owner, agent, feature, run, state, why, started_at, \
           ended_at, picture) \
         SELECT lpad(to_hex(n), 32, '0'), 'ana', '{A1}'::uuid, 'bench', 1, 'ended', \
           'finished', {START}, {START} - 1000 + n, true \
         FROM generate_series(0, {}) AS n",
        PICTURES_MAX - 1
    ))
    .await;
    let blobs = w.kernel.seams.blobs.under(PICTURES);
    blobs.save("ana", &old, JPEG.to_vec()).await.unwrap();
    drive_in(&w, A1, 1).await.unwrap();
    end_run(&w, "ana", 1).await;
    w.kernel.sessions_tend().await;
    let rows =
        w.db.admin_rows("SELECT count(*) FILTER (WHERE picture), count(*) FROM sessions")
            .await;
    assert_eq!(
        (rows[0].get::<_, i64>(0), rows[0].get::<_, i64>(1)),
        (PICTURES_MAX, PICTURES_MAX + 1)
    );
    let oldest =
        w.db.admin_rows(&format!("SELECT picture FROM sessions WHERE id = '{old}'"))
            .await;
    assert!(!oldest[0].get::<_, bool>(0), "the oldest lost its picture");
    assert!(blobs.load("ana", &old).await.unwrap().is_none());
}

#[test]
fn the_stream_knows_an_ended_session() {
    // specs/126 FR-008 (research R7): the card's script redraws on
    // `ended`, keeps its picture across a redraw, writes nothing over an
    // ended card, and opens the window only where "Open" is.
    for has in [
        "m.type === 'ended'",
        "load(",
        "MutationObserver",
        "button[data-act=open]",
    ] {
        assert!(STREAM_JS.contains(has), "{has}");
    }
    assert_eq!(STREAM_JS.matches("ws.send(").count(), 1);
    assert!(!STREAM_JS.contains("textContent") && !STREAM_JS.contains("innerHTML"));
    assert!(CONTROL_HTML.contains("This session has ended"));
    assert!(CONTROL_HTML.contains("'ended'"));
}

/// Presses `action` on the card behind `link`: the status and the answer.
async fn press(base: &str, link: &CardLink, action: &str) -> (u16, Value) {
    let r = reqwest::Client::builder()
        .no_proxy()
        .build()
        .unwrap()
        .post(format!("http://{base}{}/act", link.path))
        .json(&json!({"secret": link.secret, "action": action}))
        .send()
        .await
        .unwrap();
    (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
}

/// Lets the gateway write its audit log, or not.
async fn audit_log(w: &World, up: bool) {
    w.db.admin(&format!(
        "{} INSERT ON audit {} {}",
        if up { "GRANT" } else { "REVOKE" },
        if up { "TO" } else { "FROM" },
        crate::testing::ROLE
    ))
    .await;
}

#[tokio::test]
async fn the_person_stops_a_session_from_its_card() {
    // specs/126 User Story 2, FR-012, FR-013, SC-004 (ADR 0119 d6)
    let w = bench_at("stop").await;
    let base = serve(&w).await;
    let at = format!("stop-{A1}:9000");
    drive_in(&w, A1, 1).await.unwrap();
    let link = link_of(&w, "ana", A1, 1).await;
    let live = html_of(&base, &link).await;
    assert!(
        live.contains("data-act=open") && live.contains("data-act=stop"),
        "{live}"
    );
    assert!(live.contains(">Stop</button>"), "{live}");
    // Not without its audit row.
    audit_log(&w, false).await;
    let (status, said) = press(&base, &link, "stop").await;
    assert_eq!(status, 503, "{said}");
    assert_eq!(kept(&w).await[0].6, "live");
    assert_eq!(times(&SCREEN.closed, &at), 0);
    audit_log(&w, true).await;
    // One press: the last picture is taken, then the session put away.
    w.clock.set(START + 30);
    let (status, said) = press(&base, &link, "stop").await;
    assert_eq!(status, 200, "{said}");
    let html = said["html"].as_str().unwrap();
    assert!(
        html.contains("You stopped it <time") && html.contains(" on bench.example</span></p>"),
        "{html}"
    );
    assert!(
        !html.contains("data-act=open") && !html.contains("data-act=stop"),
        "{html}"
    );
    let rows = kept(&w).await;
    assert_eq!(
        (rows[0].6.as_str(), rows[0].7.as_deref()),
        ("ended", Some("stopped"))
    );
    assert_eq!(
        (times(&SCREEN.asked, &at), times(&SCREEN.closed, &at)),
        (1, 1)
    );
    assert_eq!(
        picture_of(&w, "ana", &rows[0].0).await.as_deref(),
        Some(JPEG)
    );
    // Audited as the person's, with no site or address; no second row
    // for the end.
    let log = w.db.audit_rows().await;
    let stops: Vec<&Value> = log.iter().filter(|r| r["action"] == "live.stop").collect();
    assert_eq!(stops.len(), 1, "{log:?}");
    assert_eq!(
        (&stops[0]["actor"], &stops[0]["owner"], &stops[0]["feature"]),
        (&json!("person"), &json!("ana"), &json!("bench"))
    );
    assert!(!log.iter().any(|r| r["action"] == "live.end"));
    assert!(!json!(log).to_string().contains("bench.example"));
    // A second press changes nothing.
    let (status, again) = press(&base, &link, "stop").await;
    assert_eq!(status, 200);
    assert!(again["html"].as_str().unwrap().contains("You stopped it"));
    assert_eq!(times(&SCREEN.closed, &at), 1);
    // The same run's next call is refused in the gateway's words, and
    // gets no new card; a later run starts a new session.
    let e = drive_in(&w, A1, 1).await.unwrap_err();
    assert_eq!(
        (e.status, e.message.as_str()),
        (409, STOPPED.text().as_str())
    );
    assert_eq!(session_keys(&w, "ana", 1).await.len(), 1);
    assert_eq!(kept(&w).await.len(), 1);
    drive_in(&w, A1, 2).await.unwrap();
    let rows = kept(&w).await;
    assert_eq!((rows.len(), rows[1].6.as_str()), (2, "live"));
    // In the larger window: its grant's `act` has no such button, its
    // socket's `stop` does it, handing control back first.
    let second = link_of(&w, "ana", A1, 2).await;
    let window = control_link(&base, &second).await;
    assert_eq!(press(&base, &window, "stop").await.0, 400);
    let mut win = socket(&base, &window, &window.secret, true).await;
    state_is(&mut win, "agent").await;
    win.send(Ws::Text(json!({"type": "take"}).to_string().into()))
        .await
        .unwrap();
    state_is(&mut win, "you").await;
    let before = handed_back(&at);
    win.send(Ws::Text(json!({"type": "stop"}).to_string().into()))
        .await
        .unwrap();
    assert_eq!(until_ended(&mut win).await.as_deref(), Some(JPEG));
    assert!(handed_back(&at) > before, "handed back first");
    assert!(w.kernel.live.now("bench", A1).is_none());
    let rows = kept(&w).await;
    assert_eq!(
        (rows[1].6.as_str(), rows[1].7.as_deref()),
        ("ended", Some("stopped"))
    );
    assert_eq!(times(&SCREEN.closed, &at), 2);
}

/// The card a press's `replace` answer leads to.
fn replaced(v: &Value) -> CardLink {
    let address = v["replace"]["address"].as_str().expect("a card's address");
    let (path, secret) = address.split_once('#').unwrap();
    assert!(path.starts_with("/c/core/live/"), "{path}");
    CardLink {
        path: path.into(),
        secret: secret.into(),
    }
}

#[tokio::test]
async fn the_person_starts_an_ended_session_again() {
    // specs/126 User Story 3, FR-014, FR-017, FR-018, SC-005 (ADR 0119 d7)
    let w = bench_at("again").await;
    let base = serve(&w).await;
    let at = format!("again-{A1}:9000");
    let agains = || {
        SCREEN
            .agains
            .lock()
            .unwrap()
            .iter()
            .filter(|(a, _)| *a == at)
            .map(|(_, address)| address.clone())
            .collect::<Vec<_>>()
    };
    drive_in(&w, A1, 1).await.unwrap();
    let first = link_of(&w, "ana", A1, 1).await;
    // Live: no such button.
    assert_eq!(press(&base, &first, "again").await.0, 400);
    end_run(&w, "ana", 1).await;
    w.kernel.sessions_tend().await;
    let ended = html_of(&base, &first).await;
    assert!(
        ended.contains("data-act=again") && ended.contains(">Start again</button>"),
        "{ended}"
    );
    // As the session left it: nothing is loaded again.
    let (status, said) = press(&base, &first, "again").await;
    assert_eq!(status, 200, "{said}");
    let card = replaced(&said);
    assert_ne!(card.path, first.path);
    assert!(agains().is_empty(), "{:?}", agains());
    let rows = kept(&w).await;
    assert_eq!(
        (rows.len(), rows[0].6.as_str(), rows[0].7.as_deref()),
        (1, "live", None)
    );
    let persons = w.db.admin_rows("SELECT persons FROM sessions").await;
    assert!(persons[0].get::<_, bool>(0));
    // The same session's card, live, with nobody driving; its larger
    // window takes over as any does (three presses: SC-005).
    let html = html_of(&base, &card).await;
    assert!(
        html.contains("data-act=open") && html.contains("data-act=stop"),
        "{html}"
    );
    let mut small = socket(&base, &card, &card.secret, false).await;
    state_is(&mut small, "idle").await;
    assert!(
        w.kernel.live.driven(A1),
        "what it reaches is counted, not named"
    );
    let window = control_link(&base, &card).await;
    let mut win = socket(&base, &window, &window.secret, true).await;
    win.send(Ws::Text(json!({"type": "take"}).to_string().into()))
        .await
        .unwrap();
    state_is(&mut win, "you").await;
    // While the person is in control of it, another card can't start.
    drop(small);
    // Its rows: an attempt and its outcome, the person's, no address.
    let log = w.db.audit_rows().await;
    let rows_again: Vec<&Value> = log.iter().filter(|r| r["action"] == "live.again").collect();
    assert_eq!(rows_again.len(), 2, "{log:?}");
    assert!(
        rows_again
            .iter()
            .all(|r| r["actor"] == "person" && r["owner"] == "ana")
    );
    assert!(!json!(log).to_string().contains("bench.example"));
    // Stopped by the person: ended as stopped, the session put away.
    win.send(Ws::Text(json!({"type": "stop"}).to_string().into()))
        .await
        .unwrap();
    until_ended(&mut win).await;
    let rows = kept(&w).await;
    assert_eq!(
        (rows[0].6.as_str(), rows[0].7.as_deref()),
        ("ended", Some("stopped"))
    );
    // Put away since: starting again opens the kept address.
    let (status, said) = press(&base, &card, "again").await;
    assert_eq!(status, 200, "{said}");
    assert_eq!(agains(), vec![DESK.to_string()]);
    let card = replaced(&said);
    // A run in progress has the session: the person's is ended first by
    // the run's call, and then no card can start again while it runs.
    drive_in(&w, A1, 2).await.unwrap();
    let rows = kept(&w).await;
    assert_eq!(
        (rows[0].6.as_str(), rows[0].7.as_deref(), rows[1].6.as_str()),
        ("ended", Some("finished"), "live")
    );
    assert_eq!(session_keys(&w, "ana", 2).await, vec![rows[1].0.clone()]);
    let (status, said) = press(&base, &card, "again").await;
    assert_eq!(status, 409, "{said}");
    assert_eq!(said["message"], "Your agent's browser is in use right now.");
    assert_eq!(kept(&w).await[1].6, "live", "the live one is untouched");
    assert_eq!(agains().len(), 1);
    // The run over, the person in control of nothing: it starts, on the
    // kept address (other work used the session since).
    end_run(&w, "ana", 2).await;
    let (status, said) = press(&base, &card, "again").await;
    assert_eq!(status, 200, "{said}");
    assert_eq!(agains().len(), 2);
    let rows = kept(&w).await;
    assert_eq!((rows[0].6.as_str(), rows[1].6.as_str()), ("live", "ended"));
    // Another of the person's cards started again ends this one first.
    let other = link_of(&w, "ana", A1, 2).await;
    let (status, said) = press(&base, &other, "again").await;
    assert_eq!(status, 200, "{said}");
    let rows = kept(&w).await;
    assert_eq!((rows[0].6.as_str(), rows[1].6.as_str()), ("ended", "live"));
    // Two presses at once on two ended cards: one session is live after.
    assert_eq!(press(&base, &other, "stop").await.0, 200);
    let (a, b) = tokio::join!(press(&base, &card, "again"), press(&base, &other, "again"));
    assert!(a.0 == 200 && b.0 == 200, "{a:?} {b:?}");
    let live = kept(&w).await.iter().filter(|r| r.6 == "live").count();
    assert_eq!(live, 1);
}

#[tokio::test]
async fn starting_again_is_refused_in_the_gateways_or_the_features_words() {
    // specs/126 FR-014, FR-017 (User Story 3, scenarios 6 and 8)
    let w = bench_at("refuse").await;
    let base = serve(&w).await;
    let at = format!("refuse-{A1}:9000");
    // No address kept: no button, and none by `act`.
    SCREEN.lasts.lock().unwrap().insert(
        at.clone(),
        Some(Last {
            picture: Some(JPEG.to_vec()),
            place: None,
        }),
    );
    drive_in(&w, A1, 1).await.unwrap();
    end_run(&w, "ana", 1).await;
    w.kernel.sessions_tend().await;
    let bare = link_of(&w, "ana", A1, 1).await;
    assert!(!html_of(&base, &bare).await.contains("<button"));
    assert_eq!(press(&base, &bare, "again").await.0, 400);
    // An address the feature refuses: its words, and nothing changes.
    SCREEN.lasts.lock().unwrap().insert(
        at.clone(),
        Some(Last {
            picture: None,
            place: Some("http://192.168.1.1/admin".into()),
        }),
    );
    drive_in(&w, A1, 2).await.unwrap();
    end_run(&w, "ana", 2).await;
    w.kernel.sessions_tend().await;
    // (Other work in between, so the kept address is opened.)
    drive_in(&w, A1, 3).await.unwrap();
    end_run(&w, "ana", 3).await;
    w.kernel.sessions_tend().await;
    let home = link_of(&w, "ana", A1, 2).await;
    let (status, said) = press(&base, &home, "again").await;
    assert_eq!(
        (status, said["message"].as_str()),
        (409, Some("The workbench can't go there."))
    );
    assert_eq!(kept(&w).await[1].6, "ended");
    assert!(w.kernel.live.current("bench", A1).is_none());
    let log = w.db.audit_rows().await;
    let outcomes: Vec<&Value> = log
        .iter()
        .filter(|r| r["action"] == "live.again")
        .map(|r| &r["outcome"])
        .collect();
    assert_eq!(
        outcomes,
        vec![&json!("attempted"), &json!("refused")],
        "{log:?}"
    );
    assert!(!json!(log).to_string().contains("192.168"));
    // With the audit log down, nothing is started.
    audit_log(&w, false).await;
    let third = link_of(&w, "ana", A1, 3).await;
    assert_eq!(press(&base, &third, "again").await.0, 503);
    assert_eq!(kept(&w).await[2].6, "ended");
    audit_log(&w, true).await;
    // While the person is in control of a live session, 409.
    drive_in(&w, A1, 4).await.unwrap();
    w.kernel.take_over_for_test("bench", A1, "g1");
    end_run(&w, "ana", 4).await;
    assert_eq!(press(&base, &third, "again").await.0, 409);
}

#[tokio::test]
async fn a_session_started_again_ends_when_nobody_watches_or_the_agent_takes_it() {
    // specs/126 FR-015, SC-006
    let w = world(REG, |s| {
        s.sessions
            .insert("bench".into(), "watch-{agent}:9000".into());
        s.session_wait = Duration::from_millis(300);
        s.session_unwatched = Duration::from_millis(400);
    })
    .await;
    let base = serve(&w).await;
    drive_in(&w, A1, 1).await.unwrap();
    let first = link_of(&w, "ana", A1, 1).await;
    // The person stops it; the stopped run can't use it.
    assert_eq!(press(&base, &first, "stop").await.0, 200);
    assert_eq!(drive_in(&w, A1, 1).await.unwrap_err().status, 409);
    // Started again and watched: it stays, however long.
    let card = replaced(&press(&base, &first, "again").await.1);
    let mut small = socket(&base, &card, &card.secret, false).await;
    state_is(&mut small, "idle").await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    w.kernel.sessions_tend().await;
    assert_eq!(kept(&w).await[0].6, "live");
    // Nobody watching for long enough: the tender's next look ends it.
    drop(small);
    tokio::time::sleep(Duration::from_millis(100)).await;
    w.kernel.sessions_tend().await;
    assert_eq!(kept(&w).await[0].6, "live", "not yet");
    tokio::time::sleep(Duration::from_millis(500)).await;
    w.kernel.sessions_tend().await;
    let rows = kept(&w).await;
    assert_eq!(
        (rows[0].6.as_str(), rows[0].7.as_deref()),
        ("ended", Some("unwatched"))
    );
    // Started again after a stop, the stopped run may use the session:
    // its call ends the person's and starts its own, with its own card.
    assert_eq!(press(&base, &card, "again").await.0, 200);
    w.clock.set(START + 60);
    drive_in(&w, A1, 1).await.unwrap();
    let rows = kept(&w).await;
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_eq!(
        (rows[0].6.as_str(), rows[0].7.as_deref(), rows[1].6.as_str()),
        ("ended", Some("finished"), "live")
    );
    assert_eq!(session_keys(&w, "ana", 1).await.len(), 2);
    assert!(!w.kernel.live.driven(A1));
}

#[tokio::test]
async fn a_page_is_as_a_session_left_it_only_if_the_screen_says_so() {
    // specs/126 FR-014: nothing is loaded again only where the page is
    // still where the session ended. A container that started again
    // since has nothing open, or is somewhere else: the kept address is
    // opened.
    let w = bench_at("left").await;
    let base = serve(&w).await;
    let at = format!("left-{A1}:9000");
    let agains = || {
        SCREEN
            .agains
            .lock()
            .unwrap()
            .iter()
            .filter(|(a, _)| *a == at)
            .count()
    };
    let ended = |run: i64| {
        let (w, base) = (&w, &base);
        async move {
            w.clock.set(START + 60 * run);
            drive_in(w, A1, run).await.unwrap();
            end_run(w, "ana", run).await;
            w.kernel.sessions_tend().await;
            let _ = base;
            link_of(w, "ana", A1, run).await
        }
    };
    // As it was left: nothing is loaded.
    let card = ended(1).await;
    let (status, said) = press(&base, &card, "again").await;
    assert_eq!(status, 200, "{said}");
    assert_eq!(agains(), 0);
    // Nothing is open there any more.
    let card = ended(2).await;
    SCREEN.lasts.lock().unwrap().insert(at.clone(), None);
    let (status, said) = press(&base, &card, "again").await;
    assert_eq!(status, 200, "{said}");
    assert_eq!(agains(), 1);
    // Somewhere else than where it ended.
    SCREEN.lasts.lock().unwrap().remove(&at);
    let card = ended(3).await;
    SCREEN.lasts.lock().unwrap().insert(
        at.clone(),
        Some(Last {
            picture: None,
            place: Some("https://elsewhere.example/".into()),
        }),
    );
    let (status, said) = press(&base, &card, "again").await;
    assert_eq!(status, 200, "{said}");
    assert_eq!(agains(), 2);
    SCREEN.lasts.lock().unwrap().remove(&at);
}

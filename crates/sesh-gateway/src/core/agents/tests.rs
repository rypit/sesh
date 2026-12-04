//! The core tier for the agent's surface (T008): the tools listed, the
//! executor's `/call` and its capability, `execute`'s reply, the status
//! page and the agent port's token check. Each test names the ledger
//! lines it checks.

use super::mcp::{Courtesy, Plain};
use super::*;
use crate::core::cx::{AgentId, Owner, RunId};
use crate::core::seams::executor::{Ran, Script};
use crate::core::testing::probe::PROBE;
use crate::core::testing::world::{World, world};
use futures_util::future::BoxFuture;
use std::net::IpAddr;
use std::sync::{Mutex, OnceLock, Weak};

static REG: &[&Feature] = &[&PROBE];

/// An executor that runs a script given as a JSON list of calls, each
/// sent back through `/call` with the execution's capability from
/// 127.0.0.1, after `delay`.
struct Loopback {
    surface: OnceLock<Weak<Surface>>,
    delay: Duration,
}

impl Executor for Loopback {
    fn run<'a>(&'a self, _agent: &'a str, s: &'a Script<'a>) -> BoxFuture<'a, Ran> {
        Box::pin(async move {
            tokio::time::sleep(self.delay).await;
            let Some(surface) = self.surface.get().and_then(Weak::upgrade) else {
                return Ran::Timeout;
            };
            let calls: Vec<Value> = serde_json::from_str(s.code).unwrap_or_default();
            let mut out = vec![];
            for c in calls {
                let r = surface
                    .call(
                        Some(IpAddr::from([127, 0, 0, 1])),
                        Some(s.capability),
                        false,
                        &c,
                    )
                    .await;
                out.push(json!({"status": r.status, "body": r.body}));
            }
            Ran::Completed {
                result: Value::Array(out),
                logs: json!([]),
            }
        })
    }

    fn host(&self, _agent: &str) -> Option<String> {
        Some("127.0.0.1".into())
    }
}

fn surface(w: &World, delay: Duration) -> Arc<Surface> {
    let ex = Arc::new(Loopback {
        surface: OnceLock::new(),
        delay,
    });
    let s = Arc::new(Surface::new(
        w.kernel.clone(),
        ex.clone(),
        Settings {
            status_base: "http://people.test".into(),
            ..Settings::default()
        },
    ));
    let _ = ex.surface.set(Arc::downgrade(&s));
    s
}

fn call(feature: &str, action: &str, args: Value) -> Value {
    json!({"connector": feature, "method": action, "args": args})
}

/// The `execute` reply's JSON, after its header line.
fn body(out: &str) -> Value {
    let (head, rest) = out.split_once('\n').expect("a header line");
    assert_eq!(head, UNTRUSTED_HEADER);
    serde_json::from_str(rest).expect("JSON after the header")
}

#[tokio::test]
async fn only_granted_tools_offered_in_this_kind_of_run_are_listed() {
    // L-ISO-010 (search and describe), L-OTH-009, L-ISO-021 (the list is
    // the registry's)
    let w = world(REG, |_| {}).await;
    let mut a1 = w.dir_agent("a1");
    a1.connectors.push("ghost".into());
    let chat = offered(REG, &a1, true);
    assert_eq!(chat.len(), 1, "an unknown name is offered to nobody");
    assert!(chat[0].methods.contains_key("pin"));
    assert!(chat[0].methods["remove"].requires_approval);
    let background = offered(REG, &a1, false);
    assert!(
        !background[0].methods.contains_key("pin"),
        "a chat-only change"
    );
    assert!(background[0].methods.contains_key("list"), "a read always");
    assert!(offered(REG, &w.dir_agent("a2"), true).is_empty());
    let hits = search(&chat, "items list");
    assert_eq!(hits[0]["path"], "probe.list");
    assert!(
        hits.as_array()
            .unwrap()
            .iter()
            .all(|h| h["path"].as_str().unwrap().starts_with("probe."))
    );
    let d = describe(&chat, "probe.add").unwrap();
    assert!(
        d.contains("add(input: { fail?: boolean; text: string })"),
        "{d}"
    );
    assert!(!d.contains("remove("));
    assert!(describe(&chat, "probe").unwrap().contains("remove("));
    assert!(describe(&chat, "ghost").is_none());
    assert!(describe(&chat, "probe.nope").is_none());
    assert!(describe(&[], "probe").is_none());
    assert!(cap_text("é".repeat(100), 51).contains("truncated"));
}

#[tokio::test]
async fn a_call_needs_its_executions_capability_from_its_agents_executor() {
    // L-ISO-009 (the capability's refusals), L-ISO-011, L-ISO-012,
    // L-ISO-013, L-AUD-009 (each refusal audited), L-SEC-006 (no
    // capability in the audit log)
    let w = world(REG, |_| {}).await;
    let s = Arc::new(Surface::new(
        w.kernel.clone(),
        Arc::new(Loopback {
            surface: OnceLock::new(),
            delay: Duration::ZERO,
        }),
        Settings {
            max_calls: 3,
            ..Settings::default()
        },
    ));
    let a1 = AgentId("a1".into());
    let cap = s
        .caps
        .issue(&a1, "exec_t", RunId(1), Duration::from_secs(30));
    let home = Some(IpAddr::from([127, 0, 0, 1]));
    let list = call("probe", "list", json!({}));
    assert_eq!(s.call(home, None, false, &list).await.status, 403);
    assert_eq!(s.call(home, Some("forged"), false, &list).await.status, 403);
    assert_eq!(
        s.call(home, Some(&cap), true, &list).await.status,
        403,
        "no agent token here"
    );
    let far = s
        .call(Some(IpAddr::from([10, 9, 9, 9])), Some(&cap), false, &list)
        .await;
    assert_eq!(far.status, 403);
    assert_eq!(s.call(None, Some(&cap), false, &list).await.status, 403);
    let ok = s.call(home, Some(&cap), false, &list).await;
    assert_eq!(ok.status, 200, "{:?}", ok.body);
    assert_eq!(ok.body["ok"], true);
    // A call is its run's: an entry in run 1's record.
    assert!(
        w.kernel
            .record(&Owner("ana".into()), RunId(1))
            .await
            .unwrap()
            .iter()
            .any(|e| e.action == "list")
    );
    // The capability's calls are counted, the two refused from elsewhere
    // too: three in all.
    assert_eq!(s.call(home, Some(&cap), false, &list).await.status, 429);
    s.caps.revoke(&cap);
    assert_eq!(s.call(home, Some(&cap), false, &list).await.status, 403);
    // An unknown action is 404, a bad argument 400, both audited.
    let cap = s
        .caps
        .issue(&a1, "exec_u", RunId(1), Duration::from_secs(30));
    assert_eq!(
        s.call(home, Some(&cap), false, &call("probe", "nope", json!({})))
            .await
            .status,
        404
    );
    assert_eq!(
        s.call(
            home,
            Some(&cap),
            false,
            &call("probe", "add", json!({"txt": 1}))
        )
        .await
        .status,
        400
    );
    let rows = w.db.audit_rows().await;
    for reason in [
        "missing capability",
        "invalid capability",
        "an agent's token on the executor port",
        "call from outside the agent's executor",
        "too many calls in one execution",
        "no such action",
    ] {
        assert!(
            rows.iter()
                .any(|r| r["reason"] == reason && r["outcome"] == "refused"),
            "{reason}: {rows:#?}"
        );
    }
    let all = json!(rows).to_string();
    assert!(!all.contains("10.9.9.9"), "no address in the audit log");
    assert!(!all.contains(&cap), "no capability in the audit log");
}

#[derive(Default)]
struct Pointed(Mutex<Vec<String>>, Mutex<Vec<String>>);

impl Courtesy for Pointed {
    fn waiting(&self, ask: &str, _call: &str) {
        self.0.lock().unwrap().push(ask.to_string());
    }
    fn settled(&self, ask: &str) {
        self.1.lock().unwrap().push(ask.to_string());
    }
}

#[tokio::test]
async fn execute_runs_in_the_run_in_progress_and_says_what_the_core_did() {
    // L-UNT-021, L-UNT-045, L-SEC-043, L-APR-033 (an ask is no error),
    // L-APR-035 (pointed at the status page while it waits)
    let w = world(REG, |s| s.hold = Duration::from_millis(50)).await;
    let s = surface(&w, Duration::ZERO);
    let a1 = AgentId("a1".into());
    let run = w.kernel.run_in_progress(&a1).await.unwrap();
    let script = json!([
        call("probe", "show", json!({"card": "items"})),
        call("probe", "remove", json!({"text": "milk"})),
    ])
    .to_string();
    let pointed = Pointed::default();
    let (err, out) = s
        .execute(&a1, &script, std::future::pending(), &pointed)
        .await;
    let b = body(&out);
    assert!(!err, "{out}");
    assert_eq!(b["status"], "completed");
    assert_eq!(b["result"][0]["status"], 200);
    let asked = &b["result"][1]["body"]["result"];
    assert_eq!(asked["asked"], true);
    // The core's words, never a card's address or an ask's secret.
    assert!(
        b["told"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t.as_str().unwrap().contains("Shown to the person"))
    );
    let (ask, secret) = w.channel.last();
    assert!(!out.contains(&secret) && !out.contains("/c/"), "{out}");
    assert_eq!(*pointed.0.lock().unwrap(), vec![ask.clone()]);
    // The calls were the run's in progress: its record and deliveries.
    let record = w.kernel.record(&Owner("ana".into()), run.id).await.unwrap();
    assert!(
        record.iter().any(|e| e.action == "show") && record.iter().any(|e| e.outcome == "asked")
    );
    let kinds: Vec<_> = w
        .kernel
        .deliveries(&Owner("ana".into()), run.id)
        .await
        .iter()
        .map(|d| d.kind)
        .collect();
    assert!(kinds.contains(&crate::core::effects::DeliveryKind::Ask));
    // Its notice comes in the next reply, once, and the ask settled.
    w.kernel
        .answer(&ask, &secret, crate::core::kernel::Answer::No)
        .await
        .unwrap();
    let pointed = Pointed::default();
    let (_, out) = s.execute(&a1, "[]", std::future::pending(), &pointed).await;
    let b = body(&out);
    assert!(
        b["notices"][0]
            .as_str()
            .unwrap()
            .contains("declined probe.remove"),
        "{out}"
    );
    assert!(pointed.1.lock().unwrap().contains(&ask));
    let (_, out) = s.execute(&a1, "[]", std::future::pending(), &Plain).await;
    assert!(body(&out).get("notices").is_none());
}

#[tokio::test]
async fn without_a_run_in_progress_nothing_runs() {
    // L-RUN-025 (an agent acts only in a run of its own in progress)
    let w = world(REG, |_| {}).await;
    let s = surface(&w, Duration::ZERO);
    w.db.admin(
        "UPDATE runs SET state = 'ended', end_state = 'finished', ended_at = 1 WHERE agent = 'a2'",
    )
    .await;
    let script = json!([call("probe", "list", json!({}))]).to_string();
    let (err, out) = s
        .execute(
            &AgentId("a2".into()),
            &script,
            std::future::pending(),
            &Plain,
        )
        .await;
    assert!(err);
    assert!(out.contains("no run in progress"));
}

#[tokio::test]
async fn a_cancelled_request_stops_waiting_at_once() {
    // L-APR-032 (cancelling the wait)
    let w = world(REG, |_| {}).await;
    let s = surface(&w, Duration::from_secs(30));
    let started = std::time::Instant::now();
    let (err, out) = s
        .execute(
            &AgentId("a1".into()),
            "[]",
            tokio::time::sleep(Duration::from_millis(50)),
            &Plain,
        )
        .await;
    assert!(err && out.contains("cancelled"));
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[tokio::test]
async fn the_status_page_says_who_waits_and_cannot_decide() {
    // L-APR-035 (the page an elicitation points at), L-APR-036
    let w = world(REG, |_| {}).await;
    w.kernel
        .act(
            &w.agent("a1", 1),
            "probe",
            "remove",
            json!({"text": "milk"}),
        )
        .await
        .unwrap();
    let (ask, secret) = w.channel.last();
    let app = axum::Router::new()
        .route("/status/{id}", axum::routing::get(status::status))
        .with_state(w.kernel.clone());
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, app).await });
    let http = reqwest::Client::builder().no_proxy().build().unwrap();
    let r = http
        .get(format!("{base}/status/{ask}"))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    assert!(
        r.headers()["content-security-policy"]
            .to_str()
            .unwrap()
            .contains("frame-ancestors 'none'")
    );
    let page = r.text().await.unwrap();
    assert!(
        page.contains("Robin (a1) is waiting for ana&#39;s answer to probe.remove: still waiting"),
        "{page}"
    );
    for never in [
        "<script",
        "<form",
        "<button",
        "<input",
        "<a ",
        "milk",
        secret.as_str(),
    ] {
        assert!(!page.contains(never), "{never} in {page}");
    }
    let r = http
        .post(format!("{base}/status/{ask}"))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 405);
    let rows =
        w.db.admin_rows(&format!("SELECT state FROM asks WHERE id = '{ask}'"))
            .await;
    assert_eq!(rows[0].get::<_, String>("state"), "pending");
    let r = http
        .get(format!("{base}/status/nope"))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 404);
}

#[tokio::test]
async fn the_agent_port_takes_a_known_token_and_limits_a_flood_of_bad_ones() {
    // L-ISO-014, L-ISO-016, L-AUD-032, L-AUD-033 (the port's half)
    let w = world(REG, |_| {}).await;
    let s = surface(&w, Duration::ZERO);
    let app = axum::Router::new()
        .route("/probe", axum::routing::get(|| async { "in" }))
        .layer(axum::middleware::from_fn_with_state(
            s.clone(),
            auth::require_agent,
        ));
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/probe", l.local_addr().unwrap());
    tokio::spawn(async move {
        axum::serve(
            l,
            app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
        )
        .await
    });
    let http = reqwest::Client::builder().no_proxy().build().unwrap();
    let get = |t: &'static str| {
        let http = http.clone();
        let base = base.clone();
        async move {
            let mut r = http.get(&base);
            if !t.is_empty() {
                r = r.bearer_auth(t);
            }
            r.send().await.unwrap().status().as_u16()
        }
    };
    assert_eq!(get("").await, 401);
    // Twenty failures a window from one source, then 429.
    for _ in 0..19 {
        assert_eq!(get("bad").await, 401);
    }
    assert_eq!(get("bad").await, 429);
    assert_eq!(get("tok-a1").await, 200, "a valid token is always served");
    let rows = w.db.audit_rows().await;
    assert_eq!(
        rows.iter()
            .filter(|r| r["reason"] == "missing token")
            .count(),
        1
    );
    assert!(
        !json!(rows).to_string().contains("bad\""),
        "no token in the audit log"
    );
    // A removed agent's token is refused at its next request.
    w.dir.change(|a, _| a.agents.retain(|x| x.name != "a1"));
    assert_ne!(get("tok-a1").await, 200);
}
